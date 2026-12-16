//! Ordinary test harness; jig owns all store formats and durability.
use jig_protocol_store::{self as protocol, Event, Request, SecretOwner, Secrets};
use skein_io::{
    file,
    file_layer::{FileIo, Limits, step},
    kernel::{Complete, Exit, Op, Submit},
};
use skein_lib::{Env, Queue, Secret, Time, Token, Wall};
use std::{
    collections::{BTreeSet, VecDeque},
    path::Path,
};

type Rows = Vec<(u64, Box<[u8]>)>;
const OWNER: Token = Token::new(1);
const CLOSE: Token = Token::new(u64::MAX);
const MASK: u64 = (1 << 60) - 1;
const ROOM: u32 = 128;
const OPERATIONS: u32 = 64;

pub(super) fn run(data: &Path, records: &[(u64, Box<[u8]>)], load: bool) -> Result<Rows, String> {
    run_with(data, records, load, Vec::new())
}

pub(super) fn run_with(
    data: &Path,
    records: &[(u64, Box<[u8]>)],
    load: bool,
    writes: Vec<protocol::Write>,
) -> Result<Rows, String> {
    run_configured(
        data,
        records,
        load,
        writes,
        &jig_protocol_config_fixtures::small(),
        &temper_limits_fixtures::small(),
    )
}

fn prepared_schemas() -> &'static [skein_codec::schema::Schema] {
    static SCHEMAS: std::sync::OnceLock<Box<[skein_codec::schema::Schema]>> = std::sync::OnceLock::new();
    SCHEMAS.get_or_init(temper_engine_service_vocabulary::store::prepare_schemas)
}

pub(super) fn run_configured(
    data: &Path,
    records: &[(u64, Box<[u8]>)],
    load: bool,
    writes: Vec<protocol::Write>,
    jig: &jig_protocol_config::Limits,
    own: &temper_engine_service_vocabulary::limits::Limits,
) -> Result<Rows, String> {
    let root = temper_engine_service_vocabulary::limits::engine(jig, own).ok_or("fixture engine limits")?;
    let checked = temper_engine_service_vocabulary::store::limits(&root, &root.forge, &jig.store)
        .ok_or("fixture store limits")?;
    let limits = *checked.limits();
    if records.iter().any(|(_, value)| value.len() > usize::try_from(limits.secrets.value).expect("store value bound"))
    {
        return Err("fixture record exceeds the secrets store value bound".into());
    }
    let application =
        temper_protocol_store::application(&root.forge, root.tasks.spec_bytes).ok_or("fixture application sizes")?;
    // The caller supplies an existing private data directory, just as start does.
    let fd = skein_shell::open_root(data).map_err(|why| format!("data directory: errno {why}"))?;
    let mut kernel = match skein_shell::Kernel::open(skein_shell::Config { operations: OPERATIONS }) {
        Ok(kernel) => kernel,
        Err(why) => {
            skein_shell::keeper::close_keeper_fd(fd);
            return Err(why.to_string());
        }
    };
    let mut drivers: [Driver; 4] = std::array::from_fn(|_| Driver {
        io: FileIo::with_limits(&file_limits(&limits)).with_effective_user(skein_shell::effective_user()),
        events: Queue::with_capacity(ROOM),
        handles: BTreeSet::new(),
    });
    let token = drivers[0].io.adopt_root(fd).expect("data root slot");
    drivers[0].handles.insert(token);
    for driver in &mut drivers[1..] {
        let cloned = skein_shell::open_root(data).expect("fixture data root reopens");
        let cloned_token = driver.io.adopt_root(cloned).expect("data root slot");
        assert_eq!(cloned_token, token);
        driver.handles.insert(cloned_token);
    }
    let [store, secrets, transcripts, checkpoints] = &mut drivers;
    let seeded = protocol::seed([&mut store.io, &mut secrets.io, &mut transcripts.io, &mut checkpoints.io], 0);
    let mut component = protocol::Store::on_directory(&checked, application, &[], seeded);
    assert!(component.wires(&temper_engine_service_vocabulary::store::WIRES));
    component.owner_sets(temper_engine_service_vocabulary::store::OWNER_SETS);
    component.prepared_schemas(prepared_schemas());
    let mut host = StoreHost {
        store: component,
        limits,
        drivers,
        above: Queue::with_capacity(ROOM),
        below: protocol::Below {
            store: Queue::with_capacity(ROOM),
            secrets: Queue::with_capacity(ROOM),
            transcripts: Queue::with_capacity(ROOM),
            checkpoints: Queue::uncapped(),
        },
        completions: Queue::with_capacity(OPERATIONS),
        submissions: Queue::with_capacity(OPERATIONS),
        request: Some(Request::Open {
            purpose: jig_protocol_store::Purpose::Serve,
            owner: OWNER,
            root: protocol::Root { token, fd },
            installation: [0; 16],
        }),
        records: records.iter().cloned().collect(),
        writes,
        rows: Vec::new(),
        load,
        last: 0,
        closing: false,
        error: None,
    };
    skein_shell::drive(&mut kernel, &skein_shell::Clock::new(), &mut host);
    match host.error {
        Some(why) => Err(why),
        None => Ok(host.rows),
    }
}
fn file_limits(limits: &protocol::Limits) -> Limits {
    let read = limits.store.chunk.max(limits.core.resume_bytes);
    Limits { files: limits.files + 4, read, entries: 32, whole: read, timeout: limits.store.deadline }
}
struct Driver {
    io: FileIo,
    events: Queue<file::Event>,
    handles: BTreeSet<Token>,
}
struct StoreHost {
    store: protocol::Store,
    limits: protocol::Limits,
    drivers: [Driver; 4],
    above: Queue<Event>,
    below: protocol::Below,
    completions: Queue<Complete>,
    submissions: Queue<Submit>,
    request: Option<Request>,
    records: VecDeque<(u64, Box<[u8]>)>,
    writes: Vec<protocol::Write>,
    rows: Rows,
    load: bool,
    last: u64,
    closing: bool,
    error: Option<String>,
}
impl StoreHost {
    fn header(&mut self) {
        self.request = Some(Request::Get {
            owner: OWNER,
            key: protocol::Get::Jig(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Deployment)),
        });
    }
    fn mark(&mut self, mut header: jig_domain_core::Deployment) {
        header.commits = self.last + 1;
        let number = header.commits;
        let mut writes = std::mem::take(&mut self.writes);
        writes.extend([
            protocol::Write::Save(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Deployment(header))),
            protocol::Write::Wires,
        ]);
        self.request = Some(Request::Commit { number, writes: writes.into() });
    }
    fn next(&mut self) {
        if let Some((number, value)) = self.records.pop_front() {
            self.request = Some(Request::Secrets {
                owner: OWNER,
                request: Secrets::Keep {
                    owner: SecretOwner::Application,
                    number,
                    value: protocol::SecretValue::Application(Secret::new(value)),
                },
            });
        } else if self.load {
            self.request = Some(Request::Secrets {
                owner: OWNER,
                request: Secrets::Load { owner: SecretOwner::Application, after: None },
            });
        } else {
            self.closing = true;
        }
    }
    fn answer(&mut self, event: Event) {
        match event {
            // This fixture writer does not consume the census (jig jig/docs/design/protocol/store/growth.md, 1.3).
            Event::Census { .. } => {}
            Event::Opened { last, pending, .. } => {
                self.last = last;
                if pending {
                    self.request = Some(Request::Switch { owner: OWNER });
                } else {
                    self.header();
                }
            }
            Event::Switched { .. } => self.header(),
            Event::Got { row, .. } => {
                let header = match row {
                    Some(protocol::Row::Jig(jig_domain_core::Record::Core(
                        jig_domain_core::CoreRecord::Deployment(header),
                    ))) => header,
                    None => jig_domain_core::Deployment {
                        id: [1; 16],
                        restart_wait_ms: None,
                        wait_floors: None,
                        budgets: jig_domain_core::settings::Budgets::On,
                        tasks: 0,
                        people: 0,
                        sign_ins: 0,
                        messages: 0,
                        runs: 0,
                        calls: 0,
                        connector_rows: 0,
                        applications: 0,
                        commits: 0,
                        projects: 0,
                    },
                    other => {
                        self.error = Some(format!("fixture header: {other:?}"));
                        self.closing = true;
                        return;
                    }
                };
                self.mark(header);
            }
            Event::Committed { .. } | Event::Kept { .. } => self.next(),
            Event::SecretsLoaded { rows, next, .. } => {
                for row in rows {
                    if let protocol::SecretValue::Application(value) = row.value {
                        self.rows.push((row.number, value.expose().into()));
                    }
                }
                if let Some(after) = next {
                    self.request = Some(Request::Secrets {
                        owner: OWNER,
                        request: Secrets::Load { owner: SecretOwner::Application, after: Some(after) },
                    });
                } else {
                    self.closing = true;
                }
            }
            other => {
                self.error = Some(format!("fixture store: {other:?}"));
                self.closing = true;
            }
        }
    }
    fn publish(&mut self, index: usize, submitted: &mut Queue<Submit>) {
        let prefix = (u64::try_from(index).expect("four drivers") + 8) << 60;
        while let Some(mut submit) = submitted.pop() {
            submit.op = Token::new(submit.op.raw() | prefix);
            if let Op::Cancel { target } = &mut submit.kind {
                *target = Token::new(target.raw() | prefix);
            }
            self.submissions.push(submit);
        }
    }
    fn queue(&mut self, index: usize) -> &mut Queue<file::Request> {
        match index {
            0 => &mut self.below.store,
            1 => &mut self.below.secrets,
            2 => &mut self.below.transcripts,
            3 => &mut self.below.checkpoints,
            _ => unreachable!(),
        }
    }
}
impl skein_shell::Host for StoreHost {
    fn iterate(&mut self, now: Time, wall: Wall) {
        let env = Env { now, wall, limits: self.limits };
        let file_env = env.with(file_limits(&self.limits));
        while let Some(mut complete) = self.completions.pop() {
            let index = usize::try_from((complete.op.raw() >> 60) - 8).expect("four driver prefixes");
            complete.op = Token::new(complete.op.raw() & MASK);
            if let Op::Cancel { target } = &mut complete.kind {
                *target = Token::new(target.raw() & MASK);
            }
            let mut submitted = Queue::with_capacity(4);
            let driver = &mut self.drivers[index];
            step::up(&mut driver.io, &file_env, complete, &mut driver.events, &mut submitted);
            self.publish(index, &mut submitted);
        }
        for index in 0..4 {
            while let Some(event) = self.drivers[index].events.pop() {
                if event.owner() == CLOSE {
                    continue;
                }
                let fd = if let file::Event::Opened { file, .. } = &event {
                    self.drivers[index].handles.insert(*file);
                    self.drivers[index].io.descriptor(*file)
                } else {
                    None
                };
                if !self.closing {
                    let arrived = protocol::Arrived { event, fd };
                    let io = match index {
                        0 => protocol::Io::Store(arrived),
                        1 => protocol::Io::Secrets(arrived),
                        2 => protocol::Io::Transcripts(arrived),
                        3 => protocol::Io::Checkpoints(arrived),
                        _ => unreachable!(),
                    };
                    protocol::up(&mut self.store, &env, io, &mut self.above, &mut self.below);
                }
            }
        }
        while let Some(event) = self.above.pop() {
            self.answer(event);
        }
        if !self.closing {
            if let Some(request) = self.request.take() {
                protocol::down(&mut self.store, &env, request, &mut self.above, &mut self.below);
            }
            protocol::fire(&mut self.store, &env, &mut self.above, &mut self.below);
        }
        for index in 0..4 {
            let mut submitted = Queue::with_capacity(4);
            step::expire(&mut self.drivers[index].io, &file_env, &mut submitted);
            if self.drivers[index].io.takes() {
                let request = if self.closing {
                    while self.queue(index).pop().is_some() {}
                    // The data root closes after its child drivers, as in temper's start.
                    if index == 0 && self.drivers[1..].iter().any(|d| !d.handles.is_empty() || !d.io.takes()) {
                        None
                    } else {
                        self.drivers[index].handles.pop_last().map(|file| file::Request::Close { owner: CLOSE, file })
                    }
                } else {
                    self.queue(index).pop()
                };
                if let Some(request) = request {
                    if let file::Request::Close { file, .. } = &request {
                        self.drivers[index].handles.remove(file);
                    }
                    let driver = &mut self.drivers[index];
                    step::down(&mut driver.io, &file_env, request, &mut driver.events, &mut submitted);
                }
            }
            self.publish(index, &mut submitted);
        }
    }
    fn completions(&mut self) -> &mut Queue<Complete> {
        &mut self.completions
    }
    fn submissions(&mut self) -> &mut Queue<Submit> {
        &mut self.submissions
    }
    fn work_pending(&self, _now: Time) -> bool {
        self.request.is_some()
            || !self.above.is_empty()
            || self.drivers.iter().enumerate().any(|(i, d)| {
                !d.events.is_empty()
                    || d.io.takes()
                        && (if self.closing {
                            !d.handles.is_empty()
                        } else {
                            match i {
                                0 => !self.below.store.is_empty(),
                                1 => !self.below.secrets.is_empty(),
                                2 => !self.below.transcripts.is_empty(),
                                _ => !self.below.checkpoints.is_empty(),
                            }
                        })
            })
    }
    fn next_mechanism_deadline(&self) -> Option<Time> {
        self.drivers.iter().filter_map(|d| d.io.next_deadline()).min()
    }
    fn next_policy_deadline(&self) -> Option<Time> {
        None
    }
    fn is_empty(&self) -> bool {
        self.closing
            && self.drivers.iter().all(|d| d.handles.is_empty() && d.io.takes() && d.events.is_empty())
            && self.submissions.is_empty()
            && self.completions.is_empty()
    }
    fn operations(&self) -> u32 {
        OPERATIONS
    }
    fn exit(&self) -> Option<Exit> {
        self.is_empty().then_some(Exit::Code(u8::from(self.error.is_some())))
    }
}
