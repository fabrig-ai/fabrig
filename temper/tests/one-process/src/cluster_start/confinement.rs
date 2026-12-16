//! Owner edits reach new agent spawns over both channels (temper/docs/design/domain/worker/reach.md, 12).
use super::{ENGINE, Process, Taking, WORKERS, add_agents_setting, seed_workers};
use crate::{
    ctl::{self, Caller, Command},
    fixtures,
    referee::Store,
    stories,
    testing::{Disk, USER},
    world::{self, HarnessProcess, ServiceObserver, Story},
};
use serde_json::{Value, json};
use skein_io::kernel::{Complete, Exit, Fd, Rights, Spawn, Submit};
use skein_lib::{Queue, Time, Token, Wall};
use skein_shell::Host;
use skein_world::{Inherited, StartupRoot};
use std::{cell::RefCell, rc::Rc};
use temper_playground::{
    documents::{self, Configuration},
    machine::{self, Machine, SignalHost},
    programs::{self, Harness},
    service::{Observe, ServiceHost},
};
use temper_worker_service::{ReachRuntime, WorkerRuntime, worker_alone};

const READ: &[&[u8]] = &[b"settings", b"show", b"run-confinement", b"--json"];
const WORDS: &[u8] = b"Hello";
const RUNS: [(u32, bool); 4] = [(1, false), (1, true), (2, false), (1, false)];

struct Confinement;
type Proc = programs::Process<Confinement>;
impl Harness for Confinement {
    type Service = ServiceObserver;
    type Process = Local;
}

enum Local {
    World(HarnessProcess),
    Socket(Box<Process>),
}

impl Local {
    fn host(&self) -> &dyn Host {
        match self {
            Self::World(host) => host,
            Self::Socket(host) => host.as_ref(),
        }
    }
    fn host_mut(&mut self) -> &mut dyn Host {
        match self {
            Self::World(host) => host,
            Self::Socket(host) => host.as_mut(),
        }
    }
}
impl Host for Local {
    fn iterate(&mut self, now: Time, wall: Wall) {
        self.host_mut().iterate(now, wall);
    }
    fn completions(&mut self) -> &mut Queue<Complete> {
        self.host_mut().completions()
    }
    fn submissions(&mut self) -> &mut Queue<Submit> {
        self.host_mut().submissions()
    }
    fn work_pending(&self, now: Time) -> bool {
        self.host().work_pending(now)
    }
    fn next_mechanism_deadline(&self) -> Option<Time> {
        self.host().next_mechanism_deadline()
    }
    fn next_policy_deadline(&self) -> Option<Time> {
        self.host().next_policy_deadline()
    }
    fn is_empty(&self) -> bool {
        self.host().is_empty()
    }
    fn operations(&self) -> u32 {
        self.host().operations()
    }
}

// The simulator plays a fixture filesystem rather than enforcing the fence.
// This callback gets the unmodified Spawn from the kernel boundary.
thread_local! {
    static SPAWNS: RefCell<Vec<bool>> = const { RefCell::new(Vec::new()) };
    static ENGINE_START: RefCell<Option<(bool, temper_service::startup::CheckedStart)>> = const { RefCell::new(None) };
}

fn agent(spawn: &Spawn, inherited: &Inherited) -> Proc {
    let reached = spawn.reach.is_some();
    if let Some(reach) = &spawn.reach {
        let disk = programs::parameters().disk;
        let mut disk = disk.borrow_mut();
        let root = disk.reopen_root(1);
        let workspaces = disk.open(root, b"workspaces", skein_fake_machine::How::Directory).expect("workspace root");
        let entries = disk.list(workspaces, 1, 4096).expect("workspace listing");
        disk.close(workspaces);
        disk.close(root);
        assert!(entries.is_empty(), "the mode-only assignment made no workspace");
        assert!(spawn.dir.starts_with(b"scratch/run-") && spawn.dir.ends_with(b"/scratch"), "confined cwd");
        assert!(reach.rules.iter().any(|rule| rule.path == spawn.dir && rule.rights == Rights::FULL));
        assert!(
            !reach.rules.iter().any(|rule| rule.path.starts_with(b"workspaces/") || rule.path.starts_with(b"gitdirs/")),
            "mode alone must not grant a workspace"
        );
    } else {
        assert!(!spawn.dir.starts_with(b"scratch/run-"), "plain launches don't use fence scratch");
    }
    SPAWNS.with(|spawns| spawns.borrow_mut().push(reached));
    programs::agent::<Confinement>(spawn, inherited)
}

fn root(inherited: &Inherited, named: &[u8]) -> Fd {
    inherited.roots.iter().find(|(name, _)| name.as_ref() == named).expect("inherited fixture root").1
}

fn runtime(inherited: &Inherited) -> WorkerRuntime {
    WorkerRuntime {
        root: root(inherited, b"worker"),
        path: b"/worker".as_slice().into(),
        agent: documents::pinned_agent(),
        // Supply successful local preparation, as the worker worlds exercise
        // the stock grants and the readiness failure cases separately.
        reach: Ok(ReachRuntime {
            machine: root(inherited, b"machine"),
            paths: Box::new([b"/usr".as_slice().into()]),
            program: None,
            protected: Box::new([b"/worker".as_slice().into()]),
            extra: Box::new([]),
            outside_path: Box::new([]),
        }),
    }
}

fn socket(inherited: &Inherited) -> Proc {
    let mut taking = Taking::new(WORKERS[0].1, root(inherited, b"worker"), fixtures::SEED);
    taking.startup.as_mut().expect("worker startup").runtime = runtime(inherited);
    taking.fetch.adopt_signals(inherited.signal).expect("figures signal source");
    Proc::Other(Local::Socket(Box::new(Process::Taking(Box::new(taking)))))
}

fn service(inherited: &Inherited) -> Proc {
    let (remote, part) = ENGINE_START.with(|start| start.borrow_mut().take()).expect("one engine start");
    let state = root(inherited, b"state");
    let mut service = temper_service::startup::from_checked(
        part,
        &fixtures::files(),
        (!remote).then(documents::agent).as_ref(),
        &fixtures::seeds(),
        None,
        (!remote).then(|| runtime(inherited)),
        None,
        None,
        Box::new([]),
    )
    .unwrap_or_else(|why| panic!("{}", String::from_utf8_lossy(&temper_service::startup::lines(&why))));
    service.prepared_schemas(programs::prepared_schemas());
    service.adopt_store(state, USER).expect("store");
    service.adopt_signals(inherited.signal).expect("engine signal");
    Proc::Service(Box::new(ServiceHost::new(
        service,
        ServiceObserver::started(state, inherited),
        programs::parameters(),
    )))
}

fn checked(document: &mut Configuration, socket: bool) -> temper_service::startup::CheckedStart {
    let mut given = documents::given(document);
    if socket {
        add_agents_setting(document, &mut given);
    }
    let agent = documents::agent();
    let projects = documents::settings::configuration(document).projects;
    document.as_object_mut().expect("deployment document").remove("world_settings");
    let mut checked = temper_service::startup::checked_start_with_limits(
        &serde_json::to_vec(&document.document).expect("deployment bytes"),
        &jig_protocol_config::Directories::working(),
        &fixtures::files(),
        (!socket).then_some(&agent),
        &fixtures::seeds(),
        documents::forges(),
        None,
        &given,
        Some(b"/usr/bin/git"),
        &document.jig,
        &document.limits,
        programs::prepared_schemas(),
    )
    .unwrap_or_else(|why| panic!("{}", String::from_utf8_lossy(&temper_service::startup::lines(&why))));
    documents::settings::seed_projects(&mut checked.engine_mut().jig, projects);
    checked
}

#[derive(Debug)]
enum Stage {
    Link,
    Read,
    Edit(u64),
    Start,
    Close,
    Drain,
    Done,
}
struct Judge {
    socket: bool,
    controls: skein_world::Controls,
    stage: Stage,
    target: usize,
    answered: usize,
    run: usize,
    saw_channel: Option<Token>,
    deadline: Time,
    wake: Option<Time>,
}
impl Judge {
    fn queue(&mut self, caller: &mut Caller, stage: Stage, commands: impl IntoIterator<Item = Command>) {
        assert!(caller.commands.is_empty());
        caller.commands.extend(commands);
        self.target = caller.answers.len() + caller.commands.len();
        self.stage = stage;
    }

    fn sign_in(&mut self, caller: &mut Caller, link: &[u8]) {
        self.queue(
            caller,
            Stage::Read,
            [
                Command::sign_in(link),
                Command::new(&[
                    b"account",
                    b"add-key",
                    b"1",
                    b"/setup/llm.key",
                    b"--deployment",
                    b"--key",
                    b"reach-account",
                ]),
                Command::new(&[b"account", b"list", b"--until", b"usable"]),
                Command::new(READ),
            ],
        );
    }

    fn close_chat(&mut self, caller: &mut Caller) {
        let task =
            answer(caller)["outcome"]["done"]["document"]["created"]["first"].as_u64().expect("chat task").to_string();
        self.queue(
            caller,
            Stage::Close,
            [
                Command::new(&[b"task", b"show", task.as_bytes(), b"--until", b"replied"]),
                Command::new(&[b"chat", b"close", task.as_bytes(), b"--key", format!("close-{}", self.run).as_bytes()]),
                Command::new(&[b"task", b"show", task.as_bytes(), b"--until", b"ended"]),
            ],
        );
    }

    fn start(&mut self, caller: &mut Caller) {
        let project = RUNS[self.run].0.to_string();
        let key = format!("reach-chat-{}", self.run);
        self.queue(
            caller,
            Stage::Start,
            [Command::new(&[
                b"chat",
                b"start",
                b"--template",
                b"ask-temper",
                b"--project",
                project.as_bytes(),
                WORDS,
                b"--key",
                key.as_bytes(),
                b"--json",
            ])],
        );
    }

    fn check(caller: &Caller, enabled: bool) -> u64 {
        let read = answer(caller);
        assert_eq!(read["setting"], json!({"kind":"run-confinement"}));
        assert_eq!(read["value"], if enabled { json!([1]) } else { json!([]) });
        assert_eq!(read["inactive"], json!([]));
        read["revision"].as_u64().expect("settings revision")
    }

    fn edit(&mut self, caller: &mut Caller, revision: u64, enable: bool) {
        let projects: &[u32] = if enable { &[1] } else { &[] };
        let key = if enable { b"enable".as_slice() } else { b"disable" };
        let mut apply =
            Command::new(&[b"settings", b"apply", b"-", b"--against", revision.to_string().as_bytes(), b"--key", key]);
        apply.input = json!({"items":[{"setting":answer(caller)["setting"],"set":projects}]})
            .to_string()
            .into_bytes()
            .into_boxed_slice();
        self.queue(caller, Stage::Edit(revision), [apply, Command::new(READ)]);
    }
}
fn answer(caller: &Caller) -> Value {
    serde_json::from_slice(&caller.answers.last().expect("ctl answer").output).expect("ctl JSON")
}

impl skein_world::Referee<Proc> for Judge {
    fn act(&mut self, now: Time, procs: &mut [Proc]) {
        let [
            Proc::Service(engine),
            Proc::Other(Local::World(HarnessProcess::Calls(caller))),
            Proc::Peer(peer),
            rest @ ..,
        ] = procs
        else {
            panic!("engine, caller and provider");
        };
        let socket = rest.iter_mut().find_map(|proc| match proc {
            Proc::Other(Local::Socket(process)) => Some(process.as_mut()),
            _ => None,
        });
        self.wake = None;
        if matches!(self.stage, Stage::Drain | Stage::Done) {
            if matches!(self.stage, Stage::Drain) && engine.is_empty() {
                peer.shutdown();
                self.stage = Stage::Done;
            }
            return;
        }
        assert!(engine.service.end().is_none(), "engine alive through both edits: {:?}", engine.service.end());
        if self.socket
            && let Some(channel) = engine.service.engine_domain().and_then(|domain| domain.worker_channel(0))
        {
            let first = *self.saw_channel.get_or_insert(channel);
            assert_eq!(channel, first, "no second worker link");
        }
        for reply in &caller.answers[self.answered..] {
            assert_eq!(
                reply.exit,
                Exit::Code(0),
                "{:?}: {} {}",
                self.stage,
                String::from_utf8_lossy(&reply.output),
                String::from_utf8_lossy(&reply.error)
            );
            self.answered += 1;
            self.deadline = now.saturating_add(temper_client_shell_cli::limits::DEADLINE);
        }
        if self.answered != self.target {
            return;
        }
        match self.stage {
            Stage::Link => {
                if let Some(link) = engine.service.links().pop() {
                    self.sign_in(caller, &link);
                }
            }
            Stage::Read if self.run == 0 => {
                Self::check(caller, false);
                self.start(caller);
            }
            Stage::Read => {
                let enable = self.run == 1;
                let revision = Self::check(caller, !enable);
                self.edit(caller, revision, enable);
            }
            Stage::Edit(prior) => {
                assert_eq!(Self::check(caller, self.run == 1), prior + 1);
                self.start(caller);
            }
            Stage::Start => self.close_chat(caller),
            Stage::Close => {
                SPAWNS.with(|spawns| {
                    let expected: Vec<_> = RUNS[..=self.run].iter().map(|(_, reached)| *reached).collect();
                    assert_eq!(*spawns.borrow(), expected, "agent launch modes through start {}", self.run + 1);
                });
                self.run += 1;
                match self.run {
                    1 | 3 => self.queue(caller, Stage::Read, [Command::new(READ)]),
                    2 => self.start(caller),
                    _ => {
                        if self.socket {
                            let Some(Process::Worker(worker)) = socket else { panic!("socket worker is still up") };
                            assert_eq!(worker.linked, 1, "the worker linked only once");
                            assert!(self.saw_channel.is_some());
                            worker.service.shutdown();
                        }
                        caller.closed = true;
                        self.controls.signal(0, skein_io::kernel::ServiceSignal::Terminate);
                        self.stage = Stage::Drain;
                    }
                }
            }
            Stage::Drain | Stage::Done => unreachable!("drain already handled"),
        }
    }
    fn watch(&mut self, _: Time, procs: &[Proc]) -> Result<(), String> {
        let Proc::Service(service) = &procs[0] else { return Err("engine first".into()) };
        service.observer.finding.clone().map_or(Ok(()), Err)
    }
    fn idle(&mut self, now: Time, procs: &[Proc], _: bool) {
        if matches!(self.stage, Stage::Drain) && procs[0].is_empty() {
            self.wake = Some(now);
        }
    }
    fn next_deadline(&self) -> Option<Time> {
        self.wake.or_else(|| (!self.passed()).then_some(self.deadline))
    }
    fn overdue(&self, now: Time) -> Option<String> {
        (!self.passed() && now >= self.deadline)
            .then(|| format!("confinement: {:?}, run {}, {} answers", self.stage, self.run + 1, self.answered))
    }
    fn passed(&self) -> bool {
        matches!(self.stage, Stage::Done)
    }
}

fn run(remote: bool) {
    let scenario = Story::Chat { words: WORDS };
    stories::set(scenario);
    stories::setup_settings(world::Phase::Story);
    world::lower_store(Some(Rc::new(RefCell::new(Store::new()))));
    SPAWNS.with(|spawns| spawns.borrow_mut().clear());
    let mut document = fixtures::world_document();
    let mut other = document["world_settings"]["policies"][0].clone();
    other["number"] = 2.into();
    other["name"] = "other".into();
    document["world_settings"]["policies"].as_array_mut().expect("policies").push(other);
    document.jig_over_all([("people.projects", 3), ("people.holdings", 3), ("people.initial_owners", 3)]);
    if remote {
        document["engine"]["hosts"]["listener"] = json!([{"socket":ENGINE}]);
        document["workers"] = json!([]);
    }
    let mut part = checked(&mut document, remote);
    let mut disk = Disk::new(machine::fresh());
    machine::setup(&mut disk.machine);
    if remote {
        seed_workers(&mut disk, part.engine_mut(), &fixtures::seeds(), &WORKERS[..1]);
    }
    let caller_root = disk.machine.reopen_root(2);
    let machine = Machine::new(disk.machine);
    ENGINE_START.with(|start| *start.borrow_mut() = Some((remote, part)));
    let parameters = world::parameters(&machine, stories::forge(scenario));
    let outcome = programs::with(parameters, || {
        let mut simulation = skein_world::World::new_controlled(
            fixtures::SEED,
            skein_sim::Config::calm(),
            skein_world::Memory::Unchecked,
            |controls| Judge {
                socket: remote,
                controls,
                stage: Stage::Link,
                target: 0,
                answered: 0,
                run: 0,
                saw_channel: None,
                wake: None,
                deadline: Time::ZERO.saturating_add(temper_client_shell_cli::limits::DEADLINE),
            },
        )
        .with_machine(machine);
        for (mut program, roots) in programs::programs::<Confinement>() {
            if program.program.as_ref() == documents::PINNED_AGENT_PROGRAM {
                program.make = agent;
            }
            simulation.host_roots(program, roots);
        }
        simulation.host_roots(
            ctl::program(|spawn, inherited| {
                Proc::Other(Local::World(HarnessProcess::Ctl(Box::new(ctl::host(spawn, inherited)))))
            }),
            ctl::roots,
        );
        let worker_roots = || {
            [b"worker".as_slice(), b"machine"]
                .into_iter()
                .map(|name| StartupRoot { name: name.into(), path: b"worker".as_slice().into() })
        };
        let mut engine_roots = vec![StartupRoot { name: b"state".as_slice().into(), path: b"state".as_slice().into() }];
        if !remote {
            engine_roots.extend(worker_roots());
        }
        simulation.spawn_restartable(engine_roots, service);
        simulation.spawn_root(skein_sim::Handle::new(caller_root.raw()), |root| {
            Proc::Other(Local::World(HarnessProcess::Calls(Box::new(Caller::scripted(root)))))
        });
        simulation.spawn(|| Proc::Peer(Box::new(SignalHost::new(fixtures::read_then_wait_provider(), None))));
        if remote {
            simulation.spawn_restartable(worker_roots().collect(), socket);
        }
        simulation.run()
    });
    assert!(outcome.procs.iter().all(Host::is_empty), "all composed hosts drain");
    assert_eq!(outcome.procs[0].exit(), Some(Exit::Code(0)), "engine drained");
    if remote {
        let Proc::Other(Local::Socket(worker)) = &outcome.procs[3] else { panic!("socket host") };
        let Process::Worker(worker) = worker.as_ref() else { panic!("worker started") };
        assert_eq!(worker.service.end(), Some(&worker_alone::End::Drained));
    }
    world::lower_store(None);
}

/// The box claims, encodes and admits new attempts after each owner edit.
pub fn in_process_confinement() {
    run(false);
}

/// The engine and the same socket worker exchange new assignments after each owner edit.
pub fn socket_confinement() {
    run(true);
}
