use crate::{Service, Worker, WorkerRuntime};
use alloc::collections::BTreeMap;
use skein_io::kernel::{Complete, Done, Error, Exit, Fd, Op, OpenHow};
use skein_lib::{List, Queue, Time, Wall};

// The scripted box story uses 128-byte lines and captures fewer bytes than one line.
pub const BOX_BYTES: u32 = 128;

pub struct SystemStand {
    pub service: Service,
    pub kernel: Kernel,
}
impl SystemStand {
    pub fn turn(&mut self) {
        crate::iterate(&mut self.service, Time::ZERO, Wall::EPOCH);
        self.kernel.answer(&mut self.service);
        discard_drafter_notes(&mut self.service);
    }
}

/// The operator reads the migration report independently of the pipe events.
pub fn discard_drafter_notes(service: &mut Service) {
    let notes = service.notes();
    for _ in 0..notes.len() {
        let note = notes.pop().expect("counted note");
        if let crate::Note::Engine(crate::EngineNote::DrafterNotes { .. }) = note {
            continue;
        }
        notes.push(note);
    }
}

/// The fixture simulates an operator reading the fence diagnostic before work.
pub fn read_unavailable_fence(service: &mut Service) {
    assert_eq!(
        service.notes().pop(),
        Some(crate::Note::Worker(crate::worker_alone::Note::FenceUnavailable {
            why: b"stock fence not prepared".as_slice().into(),
        }))
    );
}

pub fn one_process() -> SystemStand {
    one_process_under_box(false)
}
pub fn one_process_under_box(under_box: bool) -> SystemStand {
    let mut settings = super::worker_settings();
    settings.jig.limits.as_mut().expect("checked worker limits").core.tasks.run_inbox = 2;
    let agent = super::worker_agent();
    let limits = super::worker_limits();
    let worker = Worker::new(
        &settings,
        &agent,
        &limits,
        &super::worker_files(),
        WorkerRuntime {
            reach: Err(b"stock fence not prepared".as_slice().into()),
            root: Fd::new(9),
            path: b"/worker".as_slice().into(),
            agent: super::pinned_agent(settings.jig.agent.as_ref().expect("checked worker agent")),
        },
        7,
        temper_worker_service_fixtures::schemas(),
    )
    .unwrap();
    let mut service = super::start_with_worker(&[(1, 100)], None, Some(worker), under_box, under_box);
    read_unavailable_fence(&mut service);
    SystemStand { service, kernel: Kernel::new() }
}
pub fn until_hosting(stand: &mut SystemStand) {
    for _ in 0_u16..256 {
        // Occupy this turn's root input so the arriving hello stays visible.
        stand.service.engine_component().input(temper_engine_domain::Event::Resume);
        stand.turn();
        if hello(&stand.service).is_some() {
            read_copy_probe(&mut stand.service);
            return;
        }
    }
    panic!("the worker's hello reaches the engine");
}
// The operator reads the copy mode at startup, returning credit without consuming later diagnostics.
fn read_copy_probe(service: &mut Service) {
    let notes = service.notes();
    let mut read = false;
    for _ in 0..notes.len() {
        let note = notes.pop().expect("counted note");
        if let crate::Note::Worker(crate::worker_alone::Note::CopiesByBytes { why }) = note {
            assert_eq!(why.as_ref(), b"no cp on this machine");
            assert!(!read, "one copy probe per start");
            read = true;
        } else {
            notes.push(note);
        }
    }
    assert!(read, "the copy probe is reported before the hello");
}

pub fn hello(service: &Service) -> Option<(skein_lib::Token, &jig_domain_link::Hello)> {
    for event in service.engine.as_ref().expect("engine").observations() {
        if let temper_engine_domain::Event::Worker(temper_engine_domain::WorkerInput::Link {
            channel,
            link: temper_engine_domain::Link::Hello { hello, .. },
        }) = event
        {
            return Some((*channel, hello));
        }
    }
    None
}

pub struct Kernel {
    pub next: i32,
    pub pipes: BTreeMap<Fd, (Box<[u8]>, usize)>,
    pub unusable: bool,
    pub spawned: u32,
    pub files: u32,
    pub probe: Option<Fd>,
    pub root_closed: bool,
    pub closed: List<Fd>,
    pub box_writes: u32,
    pub box_answers: Queue<u8>,
    pub box_written: List<u8>,
    pub box_read_cancelled: bool,
}
impl Kernel {
    pub fn new() -> Self {
        Self {
            next: 20,
            pipes: BTreeMap::new(),
            unusable: false,
            spawned: 0,
            files: 0,
            probe: None,
            root_closed: false,
            closed: List::with_capacity(256),
            box_writes: 0,
            box_answers: Queue::with_capacity(BOX_BYTES),
            box_written: List::with_capacity(BOX_BYTES),
            box_read_cancelled: false,
        }
    }
    fn descriptor(&mut self) -> Fd {
        self.next = self.next.checked_add(1).unwrap();
        Fd::new(self.next)
    }
    fn spawn(&mut self, spawn: &mut skein_io::kernel::Spawn) -> Result<Done, Error> {
        assert_eq!(&*spawn.program, b"/usr/bin/git");
        assert_eq!(spawn.args.last().unwrap().as_ref(), b"version");
        self.spawned = self.spawned.checked_add(1).unwrap();
        if self.unusable {
            Err(Error::NotFound)
        } else {
            for pipe in &mut spawn.pipes {
                let fd = self.descriptor();
                pipe.parent = Some(fd);
                let bytes = match pipe.child {
                    0 | 2 => b"".as_slice(),
                    1 => b"git version 2.53.0\n",
                    _ => panic!("standard pipe"),
                };
                self.pipes.insert(fd, (bytes.into(), 0));
            }
            let pidfd = self.descriptor();
            let sender = skein_io::kernel::Sender::new(u64::try_from(self.next).unwrap());
            Ok(Done::Spawned { pidfd, sender })
        }
    }
    fn box_read(&mut self, buf: &mut [u8]) -> Done {
        let count = buf.len().min(usize::try_from(self.box_answers.len()).unwrap());
        for target in buf.iter_mut().take(count) {
            *target = self.box_answers.pop().unwrap();
        }
        Done::Count(u32::try_from(count).unwrap())
    }
    #[expect(clippy::too_many_lines, reason = "the scripted kernel routes worker startup and the box's pipes")]
    pub fn answer(&mut self, service: &mut Service) {
        for _ in 0..service.submissions().len() {
            let mut submit = service.submissions().pop().unwrap();
            let result = match &mut submit.kind {
                Op::Socket { .. } => Ok(Done::Fd(self.descriptor())),
                Op::Bind { addr, .. } => Ok(Done::Bound(*addr)),
                Op::Listen { .. } | Op::MakeDirectory { .. } => Ok(Done::Nothing),
                Op::Close { fd } => {
                    self.root_closed |= *fd == Fd::new(9);
                    if self.probe == Some(*fd) {
                        self.probe = None;
                    }
                    self.closed.push(*fd).unwrap();
                    self.pipes.remove(fd);
                    Ok(Done::Nothing)
                }
                Op::Accept { .. } | Op::Connect { .. } => {
                    service.submissions().push(submit);
                    continue;
                }
                Op::Open { path, .. } if path.as_ref() == b"caches" => Err(Error::NotFound),
                Op::Open { root, path, how } if path.as_ref() == b"warming/probe" => {
                    assert_eq!(*root, Fd::new(9));
                    assert_eq!(*how, OpenHow::CreateNoFollow { mode: Some(0o600) });
                    let fd = self.descriptor();
                    assert!(self.probe.replace(fd).is_none(), "one probe file");
                    self.files = self.files.checked_add(1).unwrap();
                    Ok(Done::Fd(fd))
                }
                Op::Write { fd, bytes, from: 0, at: 0 } if self.probe == Some(*fd) => {
                    assert_eq!(bytes.as_ref(), &[0]);
                    self.files = self.files.checked_add(1).unwrap();
                    Ok(Done::Count(1))
                }
                Op::Open { path, .. } => {
                    assert!(
                        path.as_ref() == b"trash"
                            || path.as_ref() == b"workspaces"
                            || path.as_ref() == b"gitdirs"
                            || path.as_ref() == b"stores"
                            || path.as_ref() == b"making"
                            || path.as_ref() == b"kept"
                            || path.as_ref() == b"warming"
                            || path.as_ref() == b"bases",
                        "layout opens {path:?}"
                    );
                    self.files = self.files.checked_add(1).unwrap();
                    Ok(Done::Fd(self.descriptor()))
                }
                Op::Rename { from, no_replace, .. } => {
                    assert!(*no_replace, "layout never replaces a trash entry");
                    self.files = self.files.checked_add(1).unwrap();
                    // The root is empty at boot. The worker creates the probe but has no cp.
                    match from.as_ref() {
                        b"probe" => Ok(Done::Nothing),
                        b"workspaces" | b"gitdirs" | b"home" | b"making" | b"warming" | b"probe-clone" => {
                            Err(Error::NotFound)
                        }
                        other => panic!("layout moves {other:?}"),
                    }
                }
                Op::List { .. } => {
                    self.files = self.files.checked_add(1).unwrap();
                    Ok(Done::Count(0))
                }
                Op::Spawn { spawn } => self.spawn(spawn),
                Op::PipeRead { fd, buf } if *fd == Fd::new(4) => {
                    if self.box_answers.is_empty() {
                        // The box has written nothing; io's bounded read remains in flight.
                        service.submissions().push(submit);
                        continue;
                    }
                    Ok(self.box_read(buf))
                }
                Op::PipeWrite { fd, bytes, from } if *fd == Fd::new(3) => {
                    self.box_writes = self.box_writes.checked_add(1).unwrap();
                    let written = bytes.get(usize::try_from(*from).unwrap()..).unwrap();
                    for byte in written {
                        self.box_written.push(*byte).unwrap();
                    }
                    let left = written.len();
                    Ok(Done::Count(u32::try_from(left).unwrap()))
                }
                Op::PipeRead { fd, buf } => {
                    let (bytes, at) = self.pipes.get_mut(fd).expect("spawned pipe");
                    let n = buf.len().min(bytes.len().checked_sub(*at).unwrap());
                    let end = at.checked_add(n).unwrap();
                    for (target, source) in buf.iter_mut().zip(bytes.get(*at..end).unwrap()) {
                        *target = *source;
                    }
                    *at = end;
                    Ok(Done::Count(u32::try_from(n).unwrap()))
                }
                Op::Wait { .. } => Ok(Done::Exit(Exit::Code(0))),
                Op::ReapWithUsage { .. } => Ok(Done::ChildUsage(skein_io::kernel::Resources::ZERO)),
                Op::Signal { signal, to, .. } => {
                    assert_eq!(*signal, skein_io::kernel::Signal::Kill);
                    assert_eq!(*to, skein_io::kernel::Target::Group);
                    Ok(Done::Nothing)
                }
                Op::Cancel { target } => {
                    for _ in 0..service.submissions().len() {
                        let held = service.submissions().pop().unwrap();
                        if held.op == *target {
                            if let Op::PipeRead { fd, .. } = &held.kind {
                                self.box_read_cancelled |= *fd == Fd::new(4);
                            }
                            service.completions().push(Complete {
                                op: held.op,
                                kind: held.kind,
                                result: Err(Error::Cancelled),
                            });
                        } else {
                            service.submissions().push(held);
                        }
                    }
                    Ok(Done::Nothing)
                }
                other @ (Op::HardLink { .. }
                | Op::ReadLink { .. }
                | Op::Lock { .. }
                | Op::Recv { .. }
                | Op::Send { .. }
                | Op::Shutdown { .. }
                | Op::Read { .. }
                | Op::Write { .. }
                | Op::Append { .. }
                | Op::Truncate { .. }
                | Op::Sync { .. }
                | Op::Stat { .. }
                | Op::Remove { .. }
                | Op::Usage
                | Op::Window { .. }
                | Op::ReadSignal { .. }
                | Op::PipeWrite { .. }) => panic!("unexpected kernel record {other:?}"),
            };
            service.completions().push(Complete { op: submit.op, kind: submit.kind, result });
        }
    }
}
