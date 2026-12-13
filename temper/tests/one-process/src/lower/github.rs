//! Installation scope through the simulated service and authenticated git route (temper/docs/design/testing/real-loop.md and temper/docs/design/testing/tiers.md, 1.5).
use crate::{
    ctl::{Caller, Command},
    fixtures,
    referee::{self, Store},
    stories,
    world::{self, HarnessProcess, OneProcess, Proc, Story},
};
use serde_json::json;
use skein_fake_forge_domain::{self as domain, api};
use skein_fake_forge_github as layer;
use skein_fake_peers::forge::{Forge, Peer};
use skein_io::kernel::Exit;
use skein_lib::{Duration, List, Secret, Time};
use skein_shell::Host;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use temper_github_app::APP;
use temper_playground::{
    machine::{Machine, SignalHost},
    programs,
};
mod manifest;
pub use manifest::{manifest_picker, manifest_push};

const ACME: u64 = 10;
const UMBRA: u64 = 20;
const REPOSITORY: u32 = 2;
const GIT_RECORDS: u32 = 128;
#[derive(Clone, Copy, Debug)]
pub enum Scenario {
    Uninstalled,
    ReadOnly,
    Delivered,
}
thread_local! {
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static WAITING: Cell<bool> = const { Cell::new(false) };
}
pub(crate) fn waiting() -> bool {
    active() && WAITING.with(Cell::get)
}
pub(crate) fn active() -> bool {
    ACTIVE.with(Cell::get)
}
pub(crate) fn configure(value: &mut temper_playground::documents::Configuration) {
    if !active() {
        return;
    }
    value["application"]["test"]["github"] = json!({"api":{"socket":fixtures::FORGE.to_string()},"transport":"plaintext","remote":format!("http://{}",fixtures::FORGE),"web":format!("http://{}",fixtures::FORGE)});
    manifest::configure(value);
    // Copy and change preparation name installation-scoped repository refs.
    value.jig_over_all([("notes.scopes", 32), ("tasks.authority_segments", 8), ("people.amendment_bytes", 4096)]);
    if waiting() {
        value.jig_over_all([
            ("tasks.authority_bytes", 2048),
            ("people.amendment_bytes", 4096),
            ("tasks.result_bytes", 512),
            ("people.inbox_tasks", 16),
        ]);
    }
    for project in value["world_settings"]["policies"].as_array_mut().expect("policies") {
        for pointer in ["/policy/ceiling/grants", "/policy/roles/0/authority/grants"] {
            for grant in project.pointer_mut(pointer).expect("grants").as_array_mut().expect("grants") {
                grant["pattern"]["segments"] = json!(["forge"]);
                grant["pattern"]["value"] = fixtures::FORGE.to_string().into();
            }
        }
    }
}
pub(crate) fn protocol() -> skein_fake_forge_forgejo::Limits {
    let mut wire = fixtures::forge_limits();
    wire.http.body = 32768;
    wire.documents.json.string = 32768;
    wire.documents.json.length = 32768;
    wire.documents.writer.length = 32768;
    wire.documents.body_bytes = 32768;
    wire
}
fn config_layer() -> layer::Config {
    let mut accounts = List::with_capacity(2);
    let mut repositories = List::with_capacity(2);
    for (login, id, name, repository) in [("acme", ACME, "app", REPOSITORY), ("umbra", UMBRA, "tool", 3)] {
        accounts
            .push(layer::service::Account { login: login.as_bytes().into(), id, organization: true })
            .expect("two accounts");
        repositories
            .push(layer::service::Row {
                id: repository,
                owner: login.as_bytes().into(),
                owner_id: id,
                organization: true,
                name: name.as_bytes().into(),
                private: true,
            })
            .expect("two repositories");
    }
    let mut permissions = List::with_capacity(16);
    for (name, access) in skein_forge::github::setup::PERMISSIONS {
        permissions
            .push(skein_forge::github::document::Permission { name: (*name).into(), access })
            .expect("App permissions");
    }
    let mut events = List::with_capacity(16);
    for event in skein_forge::github::setup::EVENTS {
        events.push((*event).into()).expect("App events");
    }
    layer::Config {
        deliveries: layer::delivery::Config {
            log_min: Duration::from_millis(10),
            log_max: Duration::from_millis(50),
            ..layer::delivery::Config::standard()
        },
        rate_quota: 5000,
        rate_window: Duration::from_secs(3600),
        token_life: layer::installations::TOKEN_LIFE,
        base: b"http://127.0.0.1".as_slice().into(),
        blob: b"http://127.0.0.1".as_slice().into(),
        third_origin: None,
        blob_redirect: None,
        app: layer::app::App {
            id: APP.id,
            slug: APP.slug.as_bytes().into(),
            owner: ACME,
            permissions: permissions.into_boxed(),
            events: events.into_boxed(),
            key: layer::keys::KEYS[APP.key],
            webhook: Secret::new(b"fake-webhook".as_slice().into()),
        },
        app_facts: layer::service::AppFacts::Complete,
        bot: APP.bot,
        shown: layer::service::Shown::Ruleset,
        ruleset_id: 1,
        pull_requests_only: false,
        required_signatures: false,
        hook: b"https://temper-test.invalid/".as_slice().into(),
        repositories,
        accounts,
        person: b"acme".as_slice().into(),
        tokens: List::with_capacity(0),
        faults: layer::Faults { reset: 0, drop: 0, server_error: 0 },
    }
}
pub(crate) fn peer() -> (Rc<RefCell<Forge>>, Peer) {
    peer_options(layer::installations::TOKEN_LIFE, false)
}
pub(crate) fn peer_with_ci(life: Duration) -> (Rc<RefCell<Forge>>, Peer) {
    peer_options(life, true)
}
fn peer_options(life: Duration, ci: bool) -> (Rc<RefCell<Forge>>, Peer) {
    peer_with_readme(life, ci, b"Scope fixture\n")
}
fn peer_with_readme(life: Duration, ci: bool, readme: &[u8]) -> (Rc<RefCell<Forge>>, Peer) {
    let wire = protocol();
    let mut config = temper_worker_checkout_world::hosted::config();
    config.pull_base_at_push = true;
    config.limits.files = 4;
    config.limits.content_bytes = 1024;
    config.limits.calls = wire.calls;
    config.limits.title_bytes = 512;
    config.limits.body_bytes = 2048;
    assert!(skein_fake_forge_http::git::fits(&wire.git(), &config.limits));
    let mut domain = domain::Domain::new(&config, fixtures::SEED);
    for (id, name) in [(REPOSITORY, b"acme/app".as_slice()), (3, b"umbra/tool".as_slice())] {
        domain::repository(
            &mut domain,
            &config,
            api::Setup {
                id,
                name: name.into(),
                default: b"main".as_slice().into(),
                tree: Box::new([
                    api::File { path: b"README.md".as_slice().into(), content: readme.into() },
                    api::File { path: b"conflict.txt".as_slice().into(), content: b"base\n".as_slice().into() },
                ]),
                workflows: Box::default(),
                labels: Box::default(),
                protection: None,
                hooked: false,
                checks: api::Checks {
                    sequence: None,
                    head_pace: Box::new([]),
                    cues: Box::default(),
                    contexts: if ci { Box::new([b"ci".as_slice().into()]) } else { Box::default() },
                    latency_min: Duration::ZERO,
                    latency_max: Duration::ZERO,
                    silent: 0,
                    passes: 1000,
                    reruns: 0,
                    cue: None,
                },
            },
        );
    }
    domain::grant(&mut domain, b"acme/app", APP.bot, api::Permission::Admin);
    let forge = Rc::new(RefCell::new(Forge::new(domain, config)));
    let limits = layer::Limits {
        deliveries: layer::delivery::Limits { entries: 64, payload_bytes: wire.documents.body_bytes },
        http: wire.http,
        github: skein_forge::github::limits::Limits {
            json: wire.documents.json,
            writer: wire.documents.writer,
            string_bytes: wire.documents.string_bytes,
            body_bytes: wire.documents.body_bytes,
            inner: wire.documents.inner,
            target_bytes: wire.documents.target_bytes,
        },
        installations: layer::installations::Limits { installations: 8, tokens: 32, listed: 8 },
        pages: layer::pages::Limits { states: 8, manifest_bytes: 8192 },
        page: 32,
        body: wire.documents.body_bytes,
        response: wire.documents.body_bytes,
        blob_records: 16,
        git_records: GIT_RECORDS,
    };
    let mut hosted = fixtures::peer_limits();
    hosted.connections = wire.calls + 3;
    let mut github = config_layer();
    github.token_life = life;
    let mut peer = Peer::github(
        fixtures::FORGE,
        ([127, 0, 0, 1], 3001).into(),
        hosted,
        github,
        limits,
        forge.clone(),
        fixtures::SEED,
    )
    .expect("GitHub peer");
    peer.github_layer_mut()
        .expect("GitHub")
        .set_setup_url(Some(format!("http://{}/forges/1/github/setup", fixtures::CLIENTS).into_bytes().into()))
        .expect("setup redirect");
    while forge.borrow_mut().domain.pop_observation().is_some() {}
    (forge, peer)
}
fn adopt(owner: &[u8], name: &[u8], key: &[u8]) -> Command {
    Command::new(&[
        b"repository",
        b"adopt",
        b"--project",
        b"1",
        b"--owner",
        owner,
        b"--name",
        name,
        b"--landing",
        b"main",
        b"--key",
        key,
        b"--json",
    ])
}
fn commands(caller: &mut Caller, link: Box<[u8]>, scenario: Scenario) -> usize {
    let mut sign_in = Command::new(&[b"sign-in", b"-"]);
    sign_in.input = link;
    caller.commands.push_back(sign_in);
    caller.commands.push_back(Command::new(&[
        b"forge",
        b"connect",
        b"github-app",
        b"4242",
        b"/setup/app.pem",
        b"--key",
        b"scope-app",
    ]));
    caller.commands.push_back(Command::new(&[b"forge", b"list", b"--until", b"connected:1", b"--json"]));
    caller.commands.push_back(adopt(b"umbra", b"tool", b"before-install"));
    if matches!(scenario, Scenario::Uninstalled) {
        return 4;
    }
    caller.commands.push_back(Command::new(&[b"forge", b"install", b"1", b"--key", b"scope-install"]));
    caller.commands.push_back(Command::browse(4));
    caller.commands.push_back(Command::new(&[b"forge", b"list", b"--until", b"settled", b"--json"]));
    caller.commands.push_back(adopt(b"acme", b"app", b"valid-install"));
    caller.commands.push_back(adopt(b"umbra", b"tool", b"after-install"));
    caller.commands.push_back(Command::new(&[
        b"account",
        b"add-key",
        b"1",
        b"/setup/llm.key",
        b"--deployment",
        b"--key",
        b"scope-account",
    ]));
    caller.commands.push_back(Command::new(&[b"account", b"list", b"--until", b"usable"]));
    let start: &[&[u8]] = if matches!(scenario, Scenario::Delivered) {
        &[
            b"work",
            b"start",
            b"--project",
            b"1",
            b"--way",
            b"change",
            b"--as-allowed",
            b"--key",
            b"scope-change",
            b"@edit Fix the adopted repository",
        ]
    } else {
        &[b"chat", b"start", b"--project", b"1", b"--key", b"scope-chat", b"Read the README"]
    };
    caller.commands.push_back(Command::new(start));
    12
}
#[expect(clippy::struct_excessive_bools, reason = "stop, service end, handoff and read observations are independent")]
struct Judge {
    finding: Option<String>,
    controls: skein_world::Controls,
    scenario: Scenario,
    store: Rc<RefCell<Store>>,
    forge: Rc<RefCell<Forge>>,
    answers: usize,
    context_cursor: usize,
    calls: usize,
    stopping: bool,
    ended: bool,
    handed: bool,
    changed: Vec<u64>,
    read: bool,
    moves: usize,
    copy_refs: std::collections::BTreeSet<Box<[u8]>>,
    base: Option<u64>,
}
impl Judge {
    #[expect(clippy::too_many_lines, reason = "the ordered referee checks return their findings at each step")]
    fn act_checked(&mut self, _now: Time, procs: &mut [Proc]) -> Result<(), String> {
        let (first, other) = procs.split_at_mut(1);
        let Proc::Service(service) = &mut first[0] else { return Err(String::from("service first")) };
        while let Some(note) = service.service.notes().pop() {
            match note {
                temper_service::Note::Worker(temper_service::worker_alone::Note::Unprepared { detail, .. }) => {
                    eprintln!("GitHub checkout not prepared: {}", String::from_utf8_lossy(&detail));
                }
                temper_service::Note::Engine(temper_service::EngineNote::RunRefused(_)) => eprintln!("{note:?}"),
                _ => {}
            }
        }
        let Proc::Other(HarnessProcess::Calls(caller)) = &mut other[0] else {
            return Err(String::from("caller second"));
        };
        if !self.handed
            && let Some(link) = service.service.links().pop()
        {
            self.base = self.forge.borrow().domain.branch(b"acme/app", b"main");
            self.calls = commands(caller, link, self.scenario);
            self.handed = true;
        }
        let peer = other
            .iter()
            .find_map(|proc| if let Proc::Forge(peer) = proc { Some(peer) } else { None })
            .ok_or_else(|| String::from("GitHub peer"))?;
        let git = peer.git_calls().ok_or_else(|| String::from("git observer"))?;
        if !(git.iter().all(|call| call.status == 200 || (!call.writes && call.status == 404))) {
            return Err(format!("authenticated git calls: {git:?}"));
        }
        let installed = peer.github_layer().ok_or_else(|| String::from("GitHub"))?.installations();
        let Proc::Other(HarnessProcess::Calls(caller)) = &other[0] else { return Err(String::from("unreachable")) };
        for (index, answer) in caller.answers.iter().enumerate().skip(self.answers) {
            let refused = index == 3 || index == 8;
            if answer.exit != Exit::Code(if refused { 2 } else { 0 }) {
                return Err(format!(
                    "GitHub call {index} accepted/refused as scripted: {}",
                    String::from_utf8_lossy(&answer.error)
                ));
            }
            if refused {
                let public = [&answer.output[..], &answer.error].concat();
                if !(String::from_utf8_lossy(&public).to_ascii_lowercase().replace('_', "").contains("noaccess")) {
                    return Err(String::from("installation refusal"));
                }
                if !(git.is_empty()) {
                    return Err(String::from("adoption refusal starts no git request"));
                }
                if !(self.changed.is_empty()) {
                    return Err(String::from("adoption refusal moves no branch"));
                }
                if installed.iter().any(|row| row.account == UMBRA) {
                    return Err(String::from("no other-account installation"));
                }
            }
        }
        self.answers = caller.answers.len();
        if !self.handed || self.answers != self.calls {
            return Ok(());
        }
        let complete = match self.scenario {
            Scenario::Uninstalled => {
                match (&(installed.minted()), &(0)) {
                    (left, right) if left != right => {
                        let finding = String::from("uninstalled adoption mints no token");
                        return Err(format!("{finding}\n left: {left:?}\nright: {right:?}"));
                    }
                    _ => {}
                }
                match (&(installed.iter().count()), &(0)) {
                    (left, right) if left != right => {
                        let finding = String::from("assertion `left == right` failed");
                        return Err(format!("{finding}\n left: {left:?}\nright: {right:?}"));
                    }
                    _ => {}
                }
                true
            }
            Scenario::ReadOnly => referee::chat_waited(&self.store.borrow()),
            Scenario::Delivered => !self.changed.is_empty(),
        };
        if complete && !self.stopping {
            if !matches!(self.scenario, Scenario::Uninstalled) {
                match (&(installed.iter().map(|row| (row.id, row.account)).collect::<Vec<_>>()), &([(1, ACME)])) {
                    (left, right) if left != right => {
                        let finding = String::from("assertion `left == right` failed");
                        return Err(format!("{finding}\n left: {left:?}\nright: {right:?}"));
                    }
                    _ => {}
                }
                if git.is_empty() {
                    return Err(String::from("authenticated checkout was exercised"));
                }
                if matches!(self.scenario, Scenario::ReadOnly) {
                    if self.copy_refs.len() != 2 || self.forge.borrow().domain.branch(b"acme/app", b"main") != self.base
                    {
                        return Err(String::from(
                            "only the copy and offer refs are initialized at main's untouched head",
                        ));
                    }
                    if !(self.read) {
                        return Err(String::from("the agent read the installed README"));
                    }
                    match (&(self.moves), &(0)) {
                        (left, right) if left != right => {
                            let finding = String::from("assertion `left == right` failed");
                            return Err(format!("{finding}\n left: {left:?}\nright: {right:?}"));
                        }
                        _ => {}
                    }
                }
                if matches!(self.scenario, Scenario::Delivered) {
                    match (&(self.changed.len()), &(1)) {
                        (left, right) if left != right => {
                            let finding = String::from("one branch holds the delivered edit");
                            return Err(format!("{finding}\n left: {left:?}\nright: {right:?}"));
                        }
                        _ => {}
                    }
                }
                for request in git {
                    let minted =
                        request.minted.ok_or_else(|| String::from("every git request has an installation token"))?;
                    match (&(minted.installation), &(1)) {
                        (left, right) if left != right => {
                            let finding = String::from("assertion `left == right` failed");
                            return Err(format!("{finding}\n left: {left:?}\nright: {right:?}"));
                        }
                        _ => {}
                    }
                    if (request.status != 200) && (request.writes && request.status == 404) {
                        return Err(format!(
                            "assertion failed: {}",
                            stringify!(request.status == 200 || (!request.writes && request.status == 404))
                        ));
                    }
                    if (matches!(self.scenario, Scenario::ReadOnly)) && (request.writes) {
                        return Err(format!("assertion failed: {}", stringify!(!request.writes)));
                    }
                }
                if (matches!(self.scenario, Scenario::Delivered)) && (!(git.iter().any(|request| request.writes))) {
                    return Err(format!("assertion failed: {}", stringify!(git.iter().any(|request| request.writes))));
                }
            }
            let Proc::Other(HarnessProcess::Calls(caller)) = &mut other[0] else {
                return Err(String::from("unreachable"));
            };
            caller.closed = true;
            self.controls.signal(0, skein_io::kernel::ServiceSignal::Terminate);
            for proc in other {
                referee::shutdown_peer(proc);
            }
            self.stopping = true;
        }

        Ok(())
    }
}
impl skein_world::Referee<Proc> for Judge {
    fn act(&mut self, now: Time, procs: &mut [Proc]) {
        if self.finding.is_none() {
            self.finding = self.act_checked(now, procs).err();
        }
    }
    fn watch(&mut self, _now: Time, procs: &[Proc]) -> Result<(), String> {
        if let Some(why) = &self.finding {
            return Err(why.clone());
        }
        for proc in procs {
            if let Proc::Service(service) = proc
                && let Some(why) = &service.observer.finding
            {
                return Err(why.clone());
            }
        }

        self.ended = procs.iter().any(|proc| matches!(proc, Proc::Service(service) if service.service.end().is_some()));
        for proc in procs {
            if let Proc::Peer(peer) = proc {
                let observations = peer.observations();
                let added = observations
                    .get(self.context_cursor..)
                    .ok_or_else(|| String::from("LLM observations are a prefix"))?;
                self.read |= added.iter().any(|seen| {
                let skein_fake_peers::llm::Observation::Query { query, .. } = seen else { return false };
                query.messages.iter().flat_map(|message| message.parts.iter()).any(|part| matches!(part, skein_fake_llm_domain::api::Part::ToolOutput { output, is_error: false, .. } if output.windows(b"Scope fixture".len()).any(|bytes| bytes == b"Scope fixture")))
            });
                self.context_cursor = observations.len();
            }
        }

        let mut forge = self.forge.borrow_mut();
        while let Some(observed) = forge.domain.pop_observation() {
            if let domain::Observation::Moved { repository, branch, from, to, .. } = observed {
                // A read-only turn initializes the copy's own refs at the unchanged base.
                // Any later movement or any other write is still a failure.
                if matches!(self.scenario, Scenario::ReadOnly)
                    && repository.as_ref() == b"acme/app"
                    && from.is_none()
                    && self.base == Some(to)
                    && matches!(branch.as_ref(), b"temper/1/p1" | b"temper/1/o1")
                    && self.copy_refs.insert(branch.clone())
                {
                    continue;
                }
                self.moves += 1;
                match (&(branch.as_ref()), &(b"main")) {
                    (left, right) if left == right => {
                        let finding = String::from("assertion `left == right` failed");
                        return Err(format!("{finding}\n left: {left:?}\nright: {right:?}"));
                    }
                    _ => {}
                }
                let object = forge.domain.object(to).ok_or_else(|| String::from("pushed object"))?;
                if object
                    .tree
                    .iter()
                    .any(|(path, content)| path.as_ref() == b"conflict.txt" && content.as_ref() == b"fixed\n")
                {
                    match (&(repository.as_ref()), &(b"acme/app")) {
                        (left, right) if left != right => {
                            let finding = String::from("assertion `left == right` failed");
                            return Err(format!("{finding}\n left: {left:?}\nright: {right:?}"));
                        }
                        _ => {}
                    }
                    self.changed.push(to);
                }
            }
        }

        Ok(())
    }
    fn next_deadline(&self) -> Option<Time> {
        (!self.stopping).then_some(Time::from_nanos(10_000_000_000))
    }
    fn overdue(&self, now: Time) -> Option<String> {
        (!self.stopping && now >= Time::from_nanos(10_000_000_000)).then(|| {
            format!(
                "GitHub {:?}: {} of {} calls, {} changed branches; tasks {:?}; agents {:?}",
                self.scenario,
                self.answers,
                self.calls,
                self.changed.len(),
                self.store
                    .borrow()
                    .rows
                    .values()
                    .filter_map(|row| match row {
                        temper_engine_domain::Record::Core(jig_domain_core::Record::Tasks(
                            jig_domain_tasks::Stored::Live(task),
                        )) => Some((task.number, &task.phase)),
                        temper_engine_domain::Record::Core(_) | temper_engine_domain::Record::Forge { .. } => None,
                    })
                    .collect::<Vec<_>>(),
                self.store.borrow().agent_records
            )
        })
    }
    fn passed(&self) -> bool {
        self.finding.is_none() && (self.stopping && self.ended)
    }
}
/// Exercise installation scope, checkout and the authenticated git route on simulated sockets/files.
pub fn run(scenario: Scenario) {
    ACTIVE.with(|active| active.set(true));
    WAITING.with(|waiting| waiting.set(matches!(scenario, Scenario::ReadOnly)));
    stories::set(Story::Adopt);
    stories::setup_settings(world::Phase::Story);
    let store = Rc::new(RefCell::new(Store::new()));
    world::lower_store(Some(store.clone()));
    let (forge, peer) = peer();
    let transport = temper_fake_git_hosted::Typed::new(forge.clone(), &stories::forge_table());
    let mut disk = temper_playground::machine::fresh();
    let pem = layer::keys::pem(layer::keys::KEYS[APP.key]).expect("fake App PEM");
    let setup = disk.lay(&[
        skein_fake_machine::Item::file(b"app.pem", &pem).mode(0o600),
        skein_fake_machine::Item::file(b"llm.key", fixtures::LLM_TOKEN).mode(0o600),
    ]);
    disk.close(setup);
    let client = disk.reopen_root(2);
    let machine = Machine::new(disk);
    let mut parameters = world::parameters(&machine, transport.clone());
    if matches!(scenario, Scenario::ReadOnly) {
        // Mount the copy and its documents normally, while Git uses the authenticated HTTP peer.
        parameters.route = Some(protocol().git());
    }
    let outcome = programs::with(parameters, || {
        let mut world = skein_world::World::new_controlled(
            fixtures::SEED,
            skein_sim::Config::calm(),
            skein_world::Memory::Unchecked,
            |controls| Judge {
                finding: None,
                controls,
                scenario,
                store,
                forge,
                answers: 0,
                context_cursor: 0,
                calls: 0,
                stopping: false,
                ended: false,
                handed: false,
                changed: Vec::new(),
                read: false,
                moves: 0,
                copy_refs: std::collections::BTreeSet::new(),
                base: None,
            },
        )
        .with_machine(machine);
        for (program, roots) in programs::programs::<OneProcess>() {
            world.host_roots(program, roots);
        }
        world.host_roots(
            crate::ctl::program(|spawn, inherited| {
                Proc::Other(HarnessProcess::Ctl(Box::new(crate::ctl::host(spawn, inherited))))
            }),
            crate::ctl::roots,
        );
        world.spawn_restartable(programs::service_roots(), programs::service::<OneProcess>);
        world.spawn_root(skein_sim::Handle::new(client.raw()), |root| {
            Proc::Other(HarnessProcess::Calls(Box::new(Caller::scripted(root))))
        });
        world.spawn(|| Proc::Forge(Box::new(SignalHost::new(peer, None))));
        world.spawn(|| {
            Proc::Peer(Box::new(SignalHost::new(
                if matches!(scenario, Scenario::ReadOnly) {
                    fixtures::read_then_wait_provider()
                } else {
                    stories::repository_provider(Story::Adopt)
                },
                None,
            )))
        });
        world.run()
    });
    assert!(outcome.procs.iter().all(Host::is_empty), "GitHub processes drain");
    if matches!(scenario, Scenario::Uninstalled) {
        let worker = outcome.machine.0.borrow_mut().reopen_root(1);
        for directory in [b"workspaces".as_slice(), b"trash", b"home"] {
            let dir = outcome
                .machine
                .0
                .borrow_mut()
                .open(worker, directory, skein_fake_machine::How::Directory)
                .expect("worker scaffold");
            assert!(
                outcome.machine.0.borrow_mut().list(dir, 16, 4096).expect("worker entries").is_empty(),
                "refusal leaves no checkout files"
            );
            outcome.machine.0.borrow_mut().close(dir);
        }
        outcome.machine.0.borrow_mut().close(worker);
    }
    world::lower_store(None);
    ACTIVE.with(|active| active.set(false));
}

pub(crate) fn set_active(active: bool) {
    ACTIVE.with(|slot| slot.set(active));
}
