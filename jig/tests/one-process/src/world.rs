//! A single Service owns both layers; the world owns its external parties and machine.
use crate::world_signals::SignalHost;
use crate::{
    Script, fixtures,
    referee::{Referee as Judge, Scenario},
};
use jig_channel_kit::{
    fixtures as channel,
    world::store::{Capture, Store},
};
use jig_client_protocol_kit::native::NativeClient;
use skein_io::kernel::{Complete, Submit};
use skein_lib::{List, Queue, Time, Wall};
use skein_shell::{Delegate, Host};
use skein_world::{Inherited, Memory};
use std::{cell::RefCell, rc::Rc};

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub seed: u64,
    pub config: skein_sim::Config,
    pub chat: fixtures::Chat,
}
#[derive(Debug)]
pub struct Outcome {
    pub verdict: skein_world::domain::Verdict,
    pub chat: Option<crate::referee::ChatOutcome>,
    pub chats_made: u32,
    pub runs_answered: u32,
    pub drained: bool,
    pub restarts: u32,
    pub claims_settled_at_restart: u32,
    pub first_turn_survived_cut: bool,
    pub claims_interrupted_at_stop: u32,
    pub lost_tries: u32,
    pub mark_gate_checked: bool,
}
pub(super) struct ServiceHost {
    pub(super) service: jig_test_service::Service,
    capture: Capture,
    pub(super) store: Rc<RefCell<Store>>,
    pub(super) attached: bool,
    pub(super) wire: crate::referee::agent::Wire,
    pub(super) commits: Vec<jig_channel_kit::world::store::Commit>,
    pub(super) draining_after: Option<usize>,
    pub(super) hold_mark: bool,
    pub(super) held_mark: Vec<Complete>,
    pub(super) mark_gate_checked: bool,
    pub(super) early_connections: u32,
    codec: jig_protocol_store::codec::View,
    connector: jig_test_connector::Limits,
}
impl Host for ServiceHost {
    fn iterate(&mut self, now: Time, wall: Wall) {
        if !self.hold_mark {
            for complete in self.held_mark.drain(..) {
                self.service.completions().push(complete);
            }
        } else if self.service.account_startup(0, 1, now).is_some_and(|state| state.pending_mark.is_some()) {
            for _ in 0..self.service.completions().len() {
                let complete = self.service.completions().pop().expect("completion count");
                if matches!(complete.kind, skein_io::kernel::Op::Sync { .. }) {
                    self.held_mark.push(complete);
                } else {
                    self.service.completions().push(complete);
                }
            }
        }
        for complete in self.service.completions().iter() {
            self.capture.complete(complete);
        }
        let mut store = self.store.borrow_mut();
        let commits =
            store.observe(&mut self.capture.events, &self.codec, crate::fixtures::store_names(), &self.connector);
        self.wire.committed(&store, commits.iter().flat_map(|commit| &commit.writes));
        drop(store);
        self.commits.extend(commits);
        for complete in self.service.completions().iter() {
            self.wire.complete(complete);
        }
        jig_test_service::iterate(&mut self.service, now, wall);
        for submit in self.service.submissions().iter() {
            self.capture.pending(&submit.kind);
            if self.hold_mark && matches!(submit.kind, skein_io::kernel::Op::Connect { .. }) {
                self.early_connections += 1;
            }
        }
    }
    fn completions(&mut self) -> &mut Queue<Complete> {
        self.service.completions()
    }
    fn submissions(&mut self) -> &mut Queue<Submit> {
        self.service.submissions()
    }
    fn work_pending(&self, now: Time) -> bool {
        self.service.work_pending(now)
    }
    fn next_mechanism_deadline(&self) -> Option<Time> {
        self.service.next_deadline()
    }
    fn next_policy_deadline(&self) -> Option<Time> {
        self.service.next_policy_deadline()
    }
    fn is_empty(&self) -> bool {
        self.service.is_empty()
    }
    fn operations(&self) -> u32 {
        self.service.operations()
    }
}
pub(super) enum Proc {
    Service(Box<ServiceHost>),
    Client(Box<SignalHost<NativeClient>>),
    Agent { host: Box<skein_world::PipeHost<smith_agent_shell::Agent>> },
    Peer(Box<SignalHost<skein_fake_peers::llm::Peer>>),
}
impl Delegate for Proc {
    fn host(&self) -> &dyn Host {
        match self {
            Self::Service(host) => host.as_ref(),
            Self::Client(host) => host.as_ref(),
            Self::Agent { host, .. } => host.as_ref(),
            Self::Peer(host) => host.as_ref(),
        }
    }

    fn host_mut(&mut self) -> &mut dyn Host {
        match self {
            Self::Service(host) => host.as_mut(),
            Self::Client(host) => host.as_mut(),
            Self::Agent { host, .. } => host.as_mut(),
            Self::Peer(host) => host.as_mut(),
        }
    }
}
fn service(inherited: &Inherited) -> Proc {
    service_chat(inherited, fixtures::Chat::Finite)
}
fn open_service(inherited: &Inherited) -> Proc {
    service_chat(inherited, fixtures::Chat::OpenText)
}
fn drawn_service(inherited: &Inherited) -> Proc {
    service_chat(inherited, fixtures::Chat::Drawn)
}
fn park_service(inherited: &Inherited) -> Proc {
    service_chat(inherited, fixtures::Chat::DelegateWait)
}
fn service_factory(chat: fixtures::Chat) -> fn(&Inherited) -> Proc {
    match chat {
        fixtures::Chat::Drawn => drawn_service,
        fixtures::Chat::DelegateWait => park_service,
        fixtures::Chat::OpenText => open_service,
        fixtures::Chat::Finite | fixtures::Chat::FiniteText => service,
    }
}
fn service_chat(inherited: &Inherited, chat: fixtures::Chat) -> Proc {
    let root = inherited.roots.iter().find(|(name, _)| name.as_ref() == b"state").expect("store root").1;
    let worker = inherited.roots.iter().find(|(name, _)| name.as_ref() == b"worker").expect("worker root").1;
    let agent = match chat {
        fixtures::Chat::Drawn => fixtures::drawn::worker_agent(),
        fixtures::Chat::DelegateWait => fixtures::park::worker_agent(),
        fixtures::Chat::Finite | fixtures::Chat::OpenText | fixtures::Chat::FiniteText => channel::agent(),
    };
    let mut host =
        start_service_with_agent(root, worker, Some(inherited.signal), fixtures::prepared(chat), None, &agent);
    if chat == fixtures::Chat::Drawn {
        let mut limits = fixtures::store_limits().root.engine;
        limits.tasks.result_bytes = jig_domain_tasks::REPORT_FLOOR;
        host.codec = jig_protocol_store::codec::limits(&limits).expect("drawn chat fixture codecs");
    }
    if chat == fixtures::Chat::DelegateWait {
        host.wire = crate::referee::agent::Wire::for_park();
    }
    Proc::Service(Box::new(host))
}
pub(super) fn start_service(
    root: skein_io::kernel::Fd,
    worker: skein_io::kernel::Fd,
    signal: Option<skein_io::kernel::Fd>,
    prepared: &jig_test_service::Prepared,
    accounts: Option<jig_test_service::AccountsRuntime>,
) -> ServiceHost {
    start_service_with_agent(root, worker, signal, prepared, accounts, &channel::agent())
}
fn start_service_with_agent(
    root: skein_io::kernel::Fd,
    worker: skein_io::kernel::Fd,
    signal: Option<skein_io::kernel::Fd>,
    prepared: &jig_test_service::Prepared,
    accounts: Option<jig_test_service::AccountsRuntime>,
    agent: &jig_test_service::Agent,
) -> ServiceHost {
    let mut roots = List::with_capacity(1);
    roots.push(worker).expect("worker root");
    let mut service = prepared
        .startup_with_workers(
            &fixtures::files(),
            Some(agent),
            &channel::seeds(),
            accounts,
            Some(jig_test_service::WorkerRuntime { roots }),
            channel::workers(),
        )
        .expect("one-process startup");
    service.adopt_store(root, 1000).expect("actual deployment store");
    if let Some(signal) = signal {
        service.adopt_signals(signal).expect("service signals");
    }
    let mut capture = Capture::default();
    capture.root(root);
    let limits = fixtures::store_limits();
    let codec = jig_protocol_store::codec::limits(&limits.root.engine).expect("admitted fixture codecs");
    ServiceHost {
        service,
        capture,
        store: Rc::new(RefCell::new(Store::new())),
        attached: false,
        wire: crate::referee::agent::Wire::default(),
        commits: Vec::new(),
        draining_after: None,
        hold_mark: false,
        held_mark: Vec::new(),
        mark_gate_checked: false,
        early_connections: 0,
        codec,
        connector: limits.root.connector,
    }
}
pub(super) fn agent(spawn: &skein_io::kernel::Spawn, inherited: &Inherited) -> Proc {
    agent_with(spawn, inherited, channel::agent_configuration())
}
fn drawn_agent(spawn: &skein_io::kernel::Spawn, inherited: &Inherited) -> Proc {
    agent_with(spawn, inherited, fixtures::drawn::agent_configuration())
}
fn agent_with(
    spawn: &skein_io::kernel::Spawn,
    inherited: &Inherited,
    configuration: smith_agent_service::Config,
) -> Proc {
    let stderr = inherited.pipes.iter().find(|(child, _)| *child == 2).expect("agent stderr").1;
    let (errors, capture) = smith_agent_process_world::AgentErrors::pipe(stderr);
    let host = smith_agent_process_world::configured(configuration, fixtures::SEED, inherited, errors, spawn);
    Proc::Agent { host: Box::new(capture.host(host)) }
}
pub(super) struct Machine(pub(super) skein_fake_machine::Machine);
impl skein_world::Machine for Machine {
    fn cut(&mut self, cut: skein_world::Cut, held: &[skein_sim::Handle], seed: u64) {
        match cut {
            skein_world::Cut::Kill => {
                for handle in held {
                    self.0.close(skein_fake_machine::Opened::new(handle.raw()));
                }
            }
            skein_world::Cut::PowerLoss => self.0.crash(seed),
        }
    }
    fn open_root(&mut self, path: &[u8]) -> Result<skein_sim::Handle, skein_io::kernel::Error> {
        let index = match path {
            b"state" => 0,
            b"agent-root" => 1,
            b"client" => 2,
            _ => return Err(skein_io::kernel::Error::NotFound),
        };
        Ok(skein_sim::Handle::new(self.0.reopen_root(index).raw()))
    }
    fn close_root(&mut self, root: skein_sim::Handle) {
        self.0.close(skein_fake_machine::Opened::new(root.raw()));
    }
    fn step(&mut self, call: skein_sim::Call, answers: &mut Queue<skein_sim::Answer>) {
        skein_fake_machine::step(&mut self.0, call, answers);
    }
}
#[must_use]
pub fn run(settings: Settings, people: Box<[Script]>) -> Outcome {
    run_phase(settings, people, machine(), Store::new(), crate::referee::conformance(settings.chat), Scenario::Answer).0
}
#[must_use]
pub fn drain_mid_run(settings: Settings, restart: bool) -> Outcome {
    let (mut outcome, machine, store, reference) = run_phase(
        settings,
        Box::new([Script::start_chat(b"Hello")]),
        machine(),
        Store::new(),
        crate::referee::conformance(settings.chat),
        Scenario::MidRun,
    );
    if restart {
        let (restarted, _, _, _) = run_phase(settings, Box::new([]), machine, store, reference, Scenario::Restart);
        outcome.claims_settled_at_restart = restarted.claims_settled_at_restart;
        outcome.lost_tries = restarted.lost_tries;
        outcome.drained &= restarted.drained;
    }
    outcome
}
#[must_use]
pub fn crash(settings: Settings, cut: skein_world::Cut, before: u32) -> Outcome {
    let (mut outcome, _, store, _) = run_phase(
        settings,
        Box::new([]),
        machine(),
        Store::new(),
        crate::referee::conformance(settings.chat),
        Scenario::Fault { cut, before },
    );
    outcome.first_turn_survived_cut = crate::referee::has_first_turn(&store);
    outcome
}
/// Restore a real saved source with the service's mark acknowledgement held.
#[must_use]
pub fn accounts_mark_gate(settings: Settings) -> Outcome {
    let (_, machine, store, reference) = run_phase(
        settings,
        fixtures::one_person_chat(b"Hello"),
        machine(),
        Store::new(),
        crate::referee::conformance(settings.chat),
        Scenario::Answer,
    );
    run_phase(settings, Box::new([]), machine, store, reference, Scenario::MarkGate).0
}

fn client(inherited: &Inherited) -> Proc {
    let root = inherited.roots.first().expect("client root").1;
    let client = fixtures::client(fixtures::Chat::Finite, root, fixtures::SEED, Script::start_chat(b"Hello"));
    Proc::Client(Box::new(SignalHost::new(client, Some(inherited.signal))))
}
fn peer(inherited: &Inherited) -> Proc {
    Proc::Peer(Box::new(SignalHost::new(
        fixtures::provider(fixtures::Chat::Finite, fixtures::SEED),
        Some(inherited.signal),
    )))
}
pub(super) fn machine() -> skein_fake_machine::Machine {
    let mut machine = skein_fake_machine::Machine::for_user(1000);
    for _ in 0..3 {
        let _root = machine.lay(&[]);
    }
    machine
}
fn run_phase(
    settings: Settings,
    people: Box<[Script]>,
    mut machine: skein_fake_machine::Machine,
    durable_observer: Store,
    reference: Rc<RefCell<jig_conformance::referee::Referee>>,
    scenario: Scenario,
) -> (Outcome, skein_fake_machine::Machine, Store, Rc<RefCell<jig_conformance::referee::Referee>>) {
    let client_root = machine.reopen_root(2);
    let restarts = Rc::new(RefCell::new(0));
    let chat_outcome = Rc::new(RefCell::new(None));
    let mut world = skein_world::World::new_controlled(settings.seed, settings.config, Memory::Unchecked, |controls| {
        Judge::new(
            scenario,
            controls,
            durable_observer,
            reference.clone(),
            restarts.clone(),
            settings.chat,
            chat_outcome.clone(),
        )
    })
    .with_machine(Machine(machine));
    world.host(skein_world::HostedProgram {
        program: b"agent-program".as_slice().into(),
        make: if settings.chat == fixtures::Chat::Drawn { drawn_agent } else { agent },
        instances: 1,
        operations: smith_agent_process_world::limits().routes.checked_add(2).expect("agent operations"),
    });
    world.spawn_restartable(
        vec![
            skein_world::StartupRoot { name: b"state".as_slice().into(), path: b"state".as_slice().into() },
            skein_world::StartupRoot { name: b"worker".as_slice().into(), path: b"agent-root".as_slice().into() },
        ],
        service_factory(settings.chat),
    );
    if let Scenario::Fault { cut, before } = scenario {
        world.spawn_restartable(
            vec![skein_world::StartupRoot { name: b"private".as_slice().into(), path: b"client".as_slice().into() }],
            client,
        );
        world.spawn_restartable(vec![], peer);
        world.cut(0, before, cut);
    } else {
        for script in people {
            world.spawn_root(skein_sim::Handle::new(client_root.raw()), |root| {
                let client = fixtures::client(settings.chat, root, settings.seed, script);
                Proc::Client(Box::new(SignalHost::new(client, None)))
            });
        }
        world.spawn(|| Proc::Peer(Box::new(SignalHost::new(fixtures::provider(settings.chat, settings.seed), None))));
    }
    let mut outcome = world.run();
    let chats_made = outcome
        .procs
        .iter()
        .filter_map(|proc| match proc {
            Proc::Client(client) => Some(client.chats_made),
            Proc::Service(_) | Proc::Agent { .. } | Proc::Peer(_) => None,
        })
        .sum();
    let (claims_interrupted_at_stop, lost_tries) = stop_evidence(&outcome.procs);
    let result = Outcome {
        claims_interrupted_at_stop,
        lost_tries,
        verdict: skein_world::domain::Verdict::Passed,
        chat: chat_outcome.borrow().clone(),
        mark_gate_checked: outcome.procs.iter().any(|proc| match proc {
            Proc::Service(service) => service.mark_gate_checked,
            Proc::Client(_) | Proc::Agent { .. } | Proc::Peer(_) => false,
        }),
        chats_made,
        restarts: *restarts.borrow(),
        runs_answered: outcome
            .procs
            .iter()
            .find_map(|proc| match proc {
                Proc::Service(service) => Some(crate::referee::terminals(&service.store.borrow())),
                Proc::Client(_) | Proc::Agent { .. } | Proc::Peer(_) => None,
            })
            .expect("one service"),
        drained: outcome.procs.iter().all(Host::is_empty)
            && outcome.procs.iter().all(|proc| match proc {
                Proc::Service(service) => service.store.borrow().pending.is_empty(),
                Proc::Client(_) | Proc::Agent { .. } | Proc::Peer(_) => true,
            }),
        first_turn_survived_cut: false,
        claims_settled_at_restart: outcome
            .procs
            .iter()
            .find_map(|proc| match proc {
                Proc::Service(service) => Some(crate::referee::settled(&service.store.borrow())),
                Proc::Client(_) | Proc::Agent { .. } | Proc::Peer(_) => None,
            })
            .expect("one service"),
    };
    let store = outcome
        .procs
        .iter_mut()
        .find_map(|proc| match proc {
            Proc::Service(service) => Some(std::mem::take(&mut *service.store.borrow_mut())),
            Proc::Client(_) | Proc::Agent { .. } | Proc::Peer(_) => None,
        })
        .expect("one service observer");
    (result, std::mem::replace(&mut outcome.machine.0, skein_fake_machine::Machine::for_user(1000)), store, reference)
}

fn interrupted_at_stop(service: &ServiceHost) -> u32 {
    let Some(from) = service.draining_after else { return 0 };
    service.commits.iter().skip(from).flat_map(|commit| &commit.writes).filter(|write| matches!(write,
        jig_test_domain::Write::Save(jig_test_domain::Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Terminal(terminal))))
        if terminal.end == jig_domain_tasks::End::Recheck)).count().try_into().expect("drain terminals")
}

fn stop_evidence(procs: &[Proc]) -> (u32, u32) {
    procs
        .iter()
        .find_map(|proc| match proc {
            Proc::Service(service) => {
                Some((interrupted_at_stop(service), crate::referee::lost_tries(&service.store.borrow())))
            }
            Proc::Client(_) | Proc::Agent { .. } | Proc::Peer(_) => None,
        })
        .expect("one service")
}
