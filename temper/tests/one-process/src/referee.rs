//! Outside conformance over actual bytes and independently decoded durable records.
//! The stock chat ceiling includes the delegation brought at start (temper/docs/design/protocol/configuration/stock.md, 2).
use crate::world::HarnessProcess;
pub(crate) mod durable;
pub(crate) use durable::{Capture, Store};
mod agent;
pub(crate) mod client;
pub(crate) mod forge;
pub mod restart;
pub mod secrets;
mod stopped;
use crate::world::Proc;
/// Hosted process records used by the composition regressions.
pub(crate) use agent::Record as AgentRecord;
pub(crate) use agent::{RunFrame, Wire};
use jig_conformance::referee as rules;
use jig_domain_core as core;
use skein_lib::Time;
use skein_shell::Host;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    rc::Rc,
};
use temper_engine_domain as root;
#[derive(Default)]
pub(crate) struct Run {
    pub(crate) restart_faults: Option<Rc<RefCell<crate::restarts::Injector>>>,
    pub(crate) forge: Option<temper_fake_git_hosted::Typed>,
    pub(crate) disk: Option<Rc<RefCell<skein_fake_machine::Machine>>>,
    rules: Option<Rc<RefCell<rules::Referee>>>,
    pub(crate) rows: BTreeMap<root::Key, root::Record>,
    pub(crate) applied: u64,
    pub(crate) restarts: u32,
    pub(crate) drained: bool,
    pub(crate) settled: u32,
    pub(crate) stopped: Option<crate::world::Stopped>,
    pub(crate) answers: BTreeMap<[u8; 16], temper_client_domain::forge::Answer>,
    applications: BTreeMap<[u8; 16], u32>,
    pub(crate) pending_adoption: bool,
    pub(crate) window: Option<(u32, u32)>,
    window_start: Option<u32>,
    saved: BTreeSet<[u8; 16]>,
    pending_keys: BTreeSet<[u8; 16]>,
}
#[expect(clippy::struct_excessive_bools, reason = "sign-in, receipt and service-end observations are independent")]
pub(crate) struct Referee {
    finding: Option<String>,
    controls: skein_world::Controls,
    pub(crate) store: Rc<RefCell<Store>>,
    rules: Rc<RefCell<rules::Referee>>,
    run: Rc<RefCell<Run>>,
    restart_faults: Option<Rc<RefCell<crate::restarts::Injector>>>,
    phase: crate::world::Phase,
    attached: Option<()>,
    cold: Option<()>,
    acknowledged: restart::Records,
    uncertain: Option<restart::Records>,
    applied: u64,
    settled_at: Option<u64>,
    adopted: u32,
    commit_seen: usize,
    agent_seen: usize,
    client_seen: usize,
    saved_seen: Option<usize>,
    window_at: Option<u64>,
    held_at: Option<(u64, bool)>,
    client_life: u32,
    party: Option<u64>,
    handed: bool,
    signed_in: bool,
    released: bool,
    done: Option<()>,
    drained: Option<()>,
    ended: bool,
    hold_released: bool,
    forge: Rc<RefCell<forge::Forge>>,
    landing_at_cut: Option<client::Landing>,
    story: crate::world::Story,
}
fn chat_scope() -> rules::Scope {
    let mut scope = rules::Scope {
        budget: 100,
        executors: BTreeSet::from([(0, 1)]),
        descendants: 8,
        depth: 8,
        ..rules::Scope::default()
    };
    if crate::stories::uses_stock() {
        // Startup brings the copy-chat and written-change executors to the seed's delegating authorities.
        scope.executors.extend([(0, 17), (3, 5), (3, 6), (3, 7)]);
    }
    scope
}

impl Referee {
    fn story_deadline(&self) -> Time {
        Time::from_nanos(if self.story.is_playground() {
            // The paced story takes 44.8 simulated seconds in the playground world
            // (temper/docs/design/testing/checks.md, 1).
            60_000_000_000
        } else {
            10_000_000_000
        })
    }
    pub(crate) fn new(
        controls: skein_world::Controls,
        store: Rc<RefCell<Store>>,
        scenario: crate::world::Story,
        forge: Rc<RefCell<forge::Forge>>,
        run: Rc<RefCell<Run>>,
        phase: crate::world::Phase,
    ) -> Self {
        let mut scope = chat_scope();
        let mut implications = BTreeSet::new();
        if matches!(
            scenario,
            crate::world::Story::Adoption
                | crate::world::Story::Adopt
                | crate::world::Story::Merge
                | crate::world::Story::HeldChange
                | crate::world::Story::CodingAtStop
        ) {
            scope.tools = 3;
            scope.depth = 3;
            if crate::stories::repository_walk() {
                scope.budget = crate::stories::WORK_ALLOWANCE;
            }
            scope.executors.insert((1, 2));
            for kind in crate::stories::grant_kinds() {
                scope.grants.push(rules::Grant {
                    connector: 1,
                    kind,
                    pattern: rules::Pattern {
                        base: vec![b"forge".to_vec(), b"127.0.0.1:3000".to_vec()],
                        terminal: b"acme".to_vec(),
                        open: true,
                    },
                });
            }
            implications.extend([(1, 3, 1), (1, 3, 2)]);
        }
        let mut policy = rules::Policy {
            deployment: scope.clone(),
            projects: BTreeMap::from([(1, scope.clone())]),
            people: BTreeMap::from([((1, 1), scope)]),
            projections: BTreeMap::new(),
            effect_accepters: BTreeSet::new(),
            requirements: Vec::new(),
            implications,
            kinds: BTreeMap::new(),
            owned: Vec::new(),
            participating: BTreeSet::new(),
            mechanics: BTreeSet::new(),
            delivery_bound: 10_000_000_000,
            uncertainty_bound: 10_000_000_000,
            story_steps: 100_000,
        };
        if scenario.is_playground() || scenario.is_copy_chat() {
            let given = if scenario.is_playground() {
                temper_playground::documents::given(&temper_playground::stories::A.configuration())
            } else {
                crate::stories::given(&crate::fixtures::document())
            };
            let temper_service::stock::Given::Own { jig, .. } = given else {
                panic!("the composition supplies stock defaults")
            };
            let project = &jig.policies.get(&1).expect("stock project policy").policy;
            let owner = project.roles.iter().find(|role| role.number == 0).expect("project owner role");
            policy.deployment = jig_conformance::core::scope(&jig.rules.ceiling);
            policy.projects = BTreeMap::from([(1, jig_conformance::core::scope(&project.ceiling))]);
            policy.people = BTreeMap::from([((1, 1), jig_conformance::core::scope(&owner.authority))]);
        }
        let rules = run.borrow().rules.clone().unwrap_or_else(|| Rc::new(RefCell::new(rules::Referee::new(policy))));
        let applied = run.borrow().applied;
        let adopted = crate::stories::adopted(&store.borrow().rows);
        let acknowledged = restart::forge(&run.borrow().rows);
        run.borrow_mut().rules = Some(rules.clone());
        // The injector is fixed for a phase; ordinary iterations need no Run borrow.
        let restart_faults = run.borrow().restart_faults.clone();
        Self {
            finding: None,
            controls,
            store,
            rules,
            run,
            restart_faults,
            phase,
            attached: None,
            cold: (applied > 0).then_some(()),
            acknowledged,
            uncertain: None,
            applied,
            settled_at: None,
            adopted,
            commit_seen: 0,
            agent_seen: 0,
            client_seen: 0,
            saved_seen: None,
            window_at: None,
            held_at: None,
            client_life: 0,
            party: None,
            handed: false,
            signed_in: false,
            released: false,
            done: None,
            drained: None,
            ended: false,
            hold_released: false,
            forge,
            landing_at_cut: None,
            story: scenario,
        }
    }
    fn stopping(&mut self, wire: &Wire) -> Result<(), String> {
        if matches!(self.phase, crate::world::Phase::Story | crate::world::Phase::Drain)
            && self.story.is_copy_chat()
            && self.story.reads_then_waits()
        {
            stopped::copy_read(&self.store.borrow(), wire)?;
        }
        match self.phase {
            crate::world::Phase::Drain => {
                let mut stopped = stopped::at_signal(self.story, &self.store.borrow())?;
                stopped.saved_head[0] = self.forge.borrow().saved_head(stopped.task);
                self.run.borrow_mut().stopped = Some(stopped);
            }
            crate::world::Phase::Restart => {
                let mut run = self.run.borrow_mut();
                let disk = run.disk.clone().ok_or_else(|| String::from("world disk"))?;
                let stopped = run.stopped.as_mut().ok_or_else(|| String::from("stopped run"))?;
                stopped::at_restart(stopped, &self.store.borrow(), self.story)?;
                stopped.saved_head[1] = self.forge.borrow().saved_head(stopped.task);
                stopped::checkout(stopped, &mut disk.borrow_mut(), self.story)?;
            }
            _ => {}
        }

        Ok(())
    }
    fn observe_drain(&mut self, now: Time, service: &crate::world::ServiceHost) -> Result<(), String> {
        if self.done.is_some() && self.drained.is_none() && service.is_empty() {
            Self::check_roots(&service.service)?;
            if !(self.store.borrow().pending.is_empty()) {
                return Err(String::from("drain settles commits"));
            }
            self.say(now, rules::Observed::Drained { at: self.applied })?;
            self.drained = Some(());
            self.run.borrow_mut().drained = true;
            if matches!(self.phase, crate::world::Phase::Restart) {
                stopped::after_drain(
                    self.run.borrow_mut().stopped.as_mut().ok_or_else(|| String::from("stopped run"))?,
                    &self.store.borrow(),
                )?;
            }
            if matches!(self.phase, crate::world::Phase::Drain) {
                let mut run = self.run.borrow_mut();
                if let Some(stopped) = run.stopped.as_mut() {
                    let store = self.store.borrow();
                    stopped.interrupted = stopped::interrupted(stopped, &store)?;
                    if matches!(self.story, crate::world::Story::CodingAtStop) {
                        stopped::due_after_stop(stopped, &store)?;
                    }
                }
            }
        }

        Ok(())
    }
    fn stop_peers(&mut self, other: &mut [Proc]) -> Result<(), String> {
        if self.done.is_some() {
            let agents_ended = other.iter().all(|proc| !matches!(proc, Proc::Agent(agent) if !agent.is_empty()));
            for proc in other {
                if (matches!(self.story, crate::world::Story::CodingAtStop)
                    || self.story.is_copy_chat() && matches!(self.phase, crate::world::Phase::Drain))
                    && !self.hold_released
                    && agents_ended
                    && let Proc::Peer(peer) = proc
                {
                    self.hold_released = true;
                    peer.release(crate::stories::STOP_HOLD).map_err(|why| format!("stop hold release: {why:?}"))?;
                }
                shutdown_peer(proc);
            }
        }

        Ok(())
    }
    fn say(&mut self, now: Time, event: rules::Observed) -> Result<(), String> {
        self.rules
            .borrow_mut()
            .observe(now.as_nanos(), event)
            .map_err(|why| format!("one-process conformance over bytes and durable rows: {why:?}"))?;

        Ok(())
    }
    fn adoption_window(&mut self, service: &crate::world::ServiceHost) {
        if let Some(saved) = crate::world::saved_adoptions(&mut self.saved_seen) {
            let mut run = self.run.borrow_mut();
            if !saved.is_empty() && run.window_start.is_none() {
                run.window_start = Some(service.observer.submitted);
            }
            run.saved = saved;
        }
        let start = {
            let run = self.run.borrow();
            if run.window.is_some() {
                return;
            }
            run.window_start
        };
        let Some(start) = start else { return };
        let store = self.store.borrow();
        // Only a durable commit changes the application rows that close the window.
        if self.window_at == Some(store.applied) {
            return;
        }
        self.window_at = Some(store.applied);
        if store.rows.values().any(|row| matches!(row,
            root::Record::Forge { row } if matches!(row.as_ref(), temper_engine_domain_forge::Stored::Application { .. })
        )) {
            self.run.borrow_mut().window = Some((start, service.observer.before_iteration));
        }
    }
    pub(crate) fn check_roots(service: &temper_service::Service) -> Result<(), String> {
        let mut text = String::new();
        write!(&mut text, "{:?}", secrets::Roots(service)).map_err(|why| format!("root formatting: {why:?}"))?;
        secrets::check(text.as_bytes(), "root")?;

        Ok(())
    }
}
pub(crate) fn answered_chats(store: &Store) -> u32 {
    use jig_domain_tasks::{Active, End, Phase, Stored};
    let count = store
        .rows
        .values()
        .filter(|record| {
            let root::Record::Core(core::Record::Core(core::CoreRecord::Terminal(terminal))) = record else {
                return false;
            };
            terminal.end == End::Parked
                && matches!(
                    store.rows.get(&root::Key::Core(core::Key::Tasks(jig_domain_tasks::Key::Live(terminal.task)))),
                    Some(root::Record::Core(core::Record::Tasks(Stored::Live(chat))))
                        if chat.flags.conversation && chat.phase == Phase::Active(Active::Idle)
                )
        })
        .count();
    u32::try_from(count).expect("fixture chats")
}
pub(crate) fn chat_waited(store: &Store) -> bool {
    store.rows.values().any(|row| {
        matches!(row,
            root::Record::Core(core::Record::Tasks(jig_domain_tasks::Stored::Live(task)))
                if task.number == 1 && task.phase == jig_domain_tasks::Phase::Active(jig_domain_tasks::Active::Idle)
        )
    }) && snapshot(&store.rows).receipts.contains(&rules::Receipt::Turn(1, 1, 2))
}
fn snapshot(rows: &BTreeMap<root::Key, root::Record>) -> rules::Snapshot {
    let records = rows
        .iter()
        .filter_map(|(key, record)| match (key, record) {
            (root::Key::Core(key), root::Record::Core(record)) => Some((key.clone(), record)),
            _ => None,
        })
        .collect();
    let mut snapshot = rules::Snapshot::default();
    for row in rows.values() {
        match row {
            root::Record::Core(core::Record::Core(core::CoreRecord::Settings(core::settings::Record::Revision {
                revision,
                history: false,
            }))) => {
                snapshot.newest = snapshot.newest.max(revision.head.number);
            }
            root::Record::Core(core::Record::Tasks(
                jig_domain_tasks::Stored::Live(task) | jig_domain_tasks::Stored::Ended(task),
            )) => {
                snapshot.tasks.insert(task.number, jig_conformance::core::task(task, &records).into());
                // Accepting a copy offer starts a work root funded and authorized by
                // the accepting person. The offering chat remains the requester and
                // receives the results.
                if task.work == task.number
                    && let jig_domain_tasks::Party::Task(_) = task.requester
                    && let jig_domain_tasks::Funder::Pool { person, .. } = task.funder
                {
                    snapshot.party_work.insert(task.number, person);
                }
                snapshot.receipts.insert(rules::Receipt::Task(task.number));
                if matches!(task.phase, jig_domain_tasks::Phase::Ended(_)) {
                    snapshot.receipts.insert(rules::Receipt::Ended(task.number));
                }
                for word in &task.inbox {
                    snapshot.receipts.insert(rules::Receipt::Word(task.number, word.number));
                }
            }
            root::Record::Core(core::Record::Core(core::CoreRecord::RunProof(proof))) => {
                snapshot.receipts.insert(rules::Receipt::Claim(proof.task, proof.attempt));
            }
            root::Record::Core(core::Record::Core(core::CoreRecord::Turn(turn))) => {
                snapshot.receipts.insert(rules::Receipt::Turn(turn.task, turn.attempt, turn.turn));
            }
            root::Record::Core(core::Record::Core(core::CoreRecord::Terminal(end))) => {
                snapshot.receipts.insert(rules::Receipt::Terminal(end.task, end.attempt));
            }
            root::Record::Core(core::Record::People(jig_domain_people::Stored::SignIn { number, .. })) => {
                snapshot.receipts.insert(rules::Receipt::SignIn(*number));
            }
            root::Record::Core(core::Record::People(jig_domain_people::Stored::Answer { key, .. })) => {
                snapshot.receipts.insert(rules::Receipt::Party(key.person, key.key));
            }
            _ => {}
        }
    }
    snapshot
}
impl Referee {
    fn change_held(&mut self) -> bool {
        let store = self.store.borrow();
        if let Some((at, held)) = self.held_at
            && at == store.applied
        {
            return held;
        }
        // This predicate reads only durable rows, which change at a commit.
        let held = crate::stories::change_held(&store.rows);
        self.held_at = Some((store.applied, held));
        held
    }
    fn landing_recovered(&mut self, other: &[Proc]) -> Result<bool, String> {
        use crate::stories::recovery;
        let Some(landing) = other.iter().find_map(|proc| match proc {
            Proc::Other(HarnessProcess::Client(person)) if person.is_empty() => person.wire.landing().copied(),
            _ => None,
        }) else {
            return Ok(false);
        };
        if let Some(before) = self.landing_at_cut {
            if self.cold.is_some() || self.run.borrow().restarts == 0 {
                return Ok(false);
            }
            if landing != before {
                return Err(format!("the saved sign-in found a different landing: {landing:?}, was {before:?}"));
            }
            return Ok(true);
        }
        if !self.forge.borrow().complete() {
            return Ok(false);
        }
        recovery::check_landing(landing, &self.forge.borrow_mut().take_ledger())?;
        recovery::keep_forge(other)?;
        self.landing_at_cut = Some(landing);
        // The first watch after the cut precedes attachment of the new service.
        self.agent_seen = 0;
        self.controls.cut(0, skein_world::Cut::PowerLoss);
        Ok(false)
    }
    fn phase_complete(&mut self, service: &crate::world::ServiceHost, other: &[Proc]) -> Result<bool, String> {
        Ok({
            match self.phase {
                #[cfg(test)]
                crate::world::Phase::Committed => self.store.borrow().applied > 0,
                crate::world::Phase::Refused => return Err(String::from("refused starts send no shutdown signal")),
                crate::world::Phase::SignIn => other
                    .iter()
                    .any(|proc| matches!(proc, Proc::Other(HarnessProcess::Client(person)) if person.signed_in > 0)),
                crate::world::Phase::CtlAdopt => forge_caller(other).is_some_and(Host::is_empty),
                crate::world::Phase::ForgeReceipt => {
                    forge::Forge::hooks_complete(other) && service.observer.hook_answered()
                }
                crate::world::Phase::LandedRestart => self.landing_recovered(other)?,
                crate::world::Phase::Drain => stopped::ready(self.story, &self.store.borrow(), other)?,
                crate::world::Phase::Restart => {
                    self.cold.is_none()
                        && (self.run.borrow().settled > 0
                            || self
                                .run
                                .borrow()
                                .stopped
                                .as_ref()
                                .is_some_and(|stopped| stopped::next(stopped, &self.store.borrow()).is_some()))
                }
                crate::world::Phase::Fault { .. } => {
                    self.run.borrow().restarts > 0 && self.cold.is_none() && self.adopted > 0
                }
                crate::world::Phase::Story => match self.story {
                    crate::world::Story::NoWelcome | crate::world::Story::ModelsList => other
                        .iter()
                        .any(|proc| matches!(proc, Proc::Other(HarnessProcess::Client(person)) if person.finished)),
                    crate::world::Story::Chat { .. } | crate::world::Story::CopyChat { read_then_wait: false, .. } => {
                        answered_chats(&self.store.borrow()) > 0
                    }
                    crate::world::Story::PlaygroundReply => {
                        crate::world::playground_answers() == 1 && answered_chats(&self.store.borrow()) == 1
                    }
                    crate::world::Story::ChatReadThenWait { .. }
                    | crate::world::Story::CopyChat { read_then_wait: true, .. } => chat_waited(&self.store.borrow()),
                    crate::world::Story::Adoption => self.adopted > 0,
                    crate::world::Story::Adopt => {
                        let forge = self.forge.borrow();
                        forge.complete() && forge::Forge::hooks_complete(other)
                    }
                    crate::world::Story::Merge | crate::world::Story::PlaygroundA => self.forge.borrow().complete(),
                    crate::world::Story::HeldChange => self.change_held(),
                    crate::world::Story::CodingAtStop => return Err(String::from("stop story uses drain and restart")),
                },
            }
        })
    }
}
impl Referee {
    fn hand_link(&mut self, service: &mut crate::world::ServiceHost, other: &mut [Proc]) {
        // The signed-in caller connects the forge before the person's repository story.
        if !self.handed
            && let Some(link) = service.service.links().pop()
        {
            crate::oracle::linked(&link);
            for proc in other.iter_mut() {
                match proc {
                    Proc::Other(HarnessProcess::Client(person)) if person.signed_in == 0 => person.sign_in(&link),
                    Proc::Other(HarnessProcess::Calls(caller))
                        if matches!(self.phase, crate::world::Phase::CtlAdopt | crate::world::Phase::ForgeReceipt) =>
                    {
                        caller.setup_forge(&link, matches!(self.phase, crate::world::Phase::CtlAdopt));
                    }
                    _ => {}
                }
            }
            self.handed = true;
        }
    }

    fn drive_hook(&self, now: Time, service: &mut crate::world::ServiceHost, other: &[Proc]) -> Result<(), String> {
        if matches!(self.phase, crate::world::Phase::ForgeReceipt)
            && let Some(caller) = forge_caller(other)
            && caller.is_empty()
        {
            if let Some(answer) = caller.answers.iter().find(|answer| answer.exit != skein_io::kernel::Exit::Code(0)) {
                return Err(format!("ctl forge setup: {answer:?}"));
            }
            service.observer.record_hooks();
            self.forge.borrow_mut().push_hook(now)?;
        }
        Ok(())
    }

    fn act_checked(&mut self, now: Time, procs: &mut [Proc]) -> Result<(), String> {
        let (service, other) = procs.split_at_mut(1);
        let Proc::Service(service) = &mut service[0] else { return Err(String::from("service first")) };
        if let Some(bound) = service.observer.hooks {
            self.forge.borrow_mut().hand_hooks(bound);
        }
        if !service.observer.attached {
            service.observer.attached = true;
            if self.attached.is_some() || self.cold.is_some() {
                let pending_keys = {
                    let run = self.run.borrow();
                    run.saved.iter().filter(|key| !run.answers.contains_key(*key)).copied().collect::<BTreeSet<_>>()
                };
                self.run.borrow_mut().pending_adoption = !pending_keys.is_empty();
                self.run.borrow_mut().pending_keys = pending_keys;
                self.acknowledged = restart::forge(&self.run.borrow().rows);
                self.uncertain = self
                    .store
                    .borrow()
                    .pending
                    .front()
                    .map(|pending| restart::next(&self.run.borrow().rows, &pending.writes));
                self.say(now, rules::Observed::Restart)?;
                self.store.borrow_mut().recovering();
                self.settled_at = None;
                self.held_at = None;
                self.adopted = 0;
                self.cold = Some(());
                self.handed = false;
                self.agent_seen = 0;
                self.run.borrow_mut().restarts += 1;
            } else if let crate::world::Phase::Fault { before, .. } = self.phase {
                service.observer.cut_before = Some(before);
            }
            self.attached = Some(());
        }
        self.hand_link(service, other);
        let done = other.iter().all(|proc| match proc {
            Proc::Other(HarnessProcess::Client(person)) => person.is_empty(),
            Proc::Service(_)
            | Proc::Agent(_)
            | Proc::List(_)
            | Proc::Peer(_)
            | Proc::Issuer(_)
            | Proc::GitRoute(_)
            | Proc::Git(_)
            | Proc::Shell(_)
            | Proc::Forge(_)
            | Proc::Visitor(_)
            | Proc::Other(
                HarnessProcess::Ctl(_)
                | HarnessProcess::Calls(_)
                | HarnessProcess::Line(_)
                | HarnessProcess::ProgramSource(_)
                | HarnessProcess::Push(_),
            ) => true,
        });
        if self.adopted > 0 {
            self.forge.borrow_mut().adopted();
        }
        if matches!(self.phase, crate::world::Phase::Refused) {
            if service.service.end().is_some() {
                self.done = Some(());
                for proc in other {
                    shutdown_peer(proc);
                }
            }
            return Ok(());
        }
        self.drive_hook(now, service, other)?;
        if let Some(injector) = &self.restart_faults
            && service.service.engine_domain().is_some_and(temper_engine_domain::Domain::ready)
        {
            injector.borrow_mut().opening(now);
        }
        let mut complete = self.phase_complete(service, other)?;
        if complete
            && matches!(self.phase, crate::world::Phase::Drain)
            && let Some(injector) = &self.restart_faults
        {
            complete = injector.borrow_mut().ready();
        }
        if self.done.is_none()
            && (done || !matches!(self.phase, crate::world::Phase::Story | crate::world::Phase::Fault { .. }))
            && complete
            && crate::oracle::readback(other)?
        {
            for proc in other.iter_mut() {
                if let Proc::Other(HarnessProcess::Client(person)) = proc {
                    person.finish();
                }
            }
            self.stopping(&service.observer.wire)?;
            if !matches!(self.phase, crate::world::Phase::Drain) || self.restart_faults.is_none() {
                self.controls.signal(0, skein_io::kernel::ServiceSignal::Terminate);
            }
            self.done = Some(());
        }
        self.stop_peers(other)?;

        Ok(())
    }
}
impl skein_world::Referee<Proc> for Referee {
    fn act(&mut self, now: Time, procs: &mut [Proc]) {
        if self.finding.is_none() {
            self.finding = self.act_checked(now, procs).err();
        }
    }
    #[expect(clippy::too_many_lines, reason = "durable commits and their outside receipts are observed in order")]
    fn watch(&mut self, now: Time, procs: &[Proc]) -> Result<(), String> {
        crate::store_check::check()?;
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

        self.forge.borrow_mut().observe(procs)?;
        if self.landing_at_cut.is_some() {
            crate::stories::recovery::no_writes(&self.forge.borrow_mut().take_ledger())?;
        }
        let Proc::Service(service) = &procs[0] else { return Err(String::from("service first")) };
        self.adoption_window(service);
        // Each service incarnation owns its commit vector. Check every new
        // commit once, without revisiting the prefix on each process's turn.
        if !service.observer.attached {
            self.commit_seen = 0;
        }
        for commit in &service.observer.commits[self.commit_seen..] {
            if commit.number <= self.applied {
                continue;
            }
            let mut run = self.run.borrow_mut();
            for write in &commit.writes {
                restart::apply(&mut run.rows, write);
            }
            self.rules
                .borrow_mut()
                .observe(
                    now.as_nanos(),
                    rules::Observed::Durable { number: commit.number, snapshot: snapshot(&run.rows) },
                )
                .map_err(|why| format!("durable conformance: {why:?}"))?;
            // A result in its requester's durable inbox has reached that task
            // (temper/docs/design/testing/tiers.md, 1.5).
            for row in run.rows.values() {
                if let root::Record::Core(core::Record::Tasks(
                    jig_domain_tasks::Stored::Live(task) | jig_domain_tasks::Stored::Ended(task),
                )) = row
                {
                    for word in &task.inbox {
                        if matches!(word.kind, jig_domain_tasks::MessageKind::Result(_))
                            && let jig_domain_tasks::Party::Task(child) = word.from
                        {
                            self.rules
                                .borrow_mut()
                                .observe(
                                    now.as_nanos(),
                                    rules::Observed::Result { task: child, to: rules::Source::Task(task.number) },
                                )
                                .map_err(|why| format!("durable result reached its requester: {why:?}"))?;
                        }
                    }
                }
            }
            self.applied = commit.number;
            run.applied = self.applied;
        }
        self.commit_seen = service.observer.commits.len();
        let restored = self.store.borrow_mut().restored.take();
        if self.cold.is_some()
            && let Some(rows) = restored
        {
            restart::check(&self.acknowledged, self.uncertain.as_ref(), &restart::forge(&rows))
                .map_err(|why| format!("restart recovered a whole forge commit: {why:?}"))?;
            let receipts = snapshot(&rows).receipts;
            self.say(now, rules::Observed::ColdStore { receipts })?;
            self.cold = None;
        }
        // Only durable commits change these rows. Preserve the check at each
        // observation without scanning the same map again between commits.
        let store = self.store.borrow();
        if self.settled_at != Some(store.applied) {
            self.run.borrow_mut().settled = settled(&store)?;
            self.adopted = crate::stories::adopted(&store.rows);
            self.settled_at = Some(store.applied);
        }
        drop(store);
        for event in &service.observer.wire.events[self.agent_seen..] {
            self.say(now, event.clone())?;
        }
        self.agent_seen = service.observer.wire.events.len();
        for proc in procs {
            if let Proc::Other(HarnessProcess::Client(person)) = proc {
                if person.life != self.client_life {
                    self.client_life = person.life;
                    self.client_seen = 0;
                }
                for event in &person.wire.received[self.client_seen..] {
                    match event {
                        client::Received::ApplicationSent { key } => {
                            *self.run.borrow_mut().applications.entry(*key).or_default() += 1;
                        }
                        client::Received::Application { key, answer } => {
                            if !(matches!(answer, temper_client_domain::forge::Answer::Adopted(_))) {
                                return Err(format!("adoption succeeded: {answer:?}"));
                            }
                            if let Some(old) = self.run.borrow_mut().answers.insert(*key, answer.clone()) {
                                match (&(&old), &(answer)) {
                                    (left, right) if left != right => {
                                        let finding = String::from("one outcome per adoption key");
                                        return Err(format!("{finding}\n left: {left:?}\nright: {right:?}"));
                                    }
                                    _ => {}
                                }
                            }
                        }
                        client::Received::Started { .. }
                        | client::Received::SignedIn(_)
                        | client::Received::Answer { .. }
                        | client::Received::Delivery(_)
                        | client::Received::Read(_) => {}
                    }
                    if let client::Received::SignedIn(party) = event {
                        self.party = Some(*party);
                        self.signed_in = true;
                    }
                    let requires = client_receipts(event, &self.store.borrow(), self.party)?;
                    self.released |= requires
                        .iter()
                        .any(|receipt| matches!(receipt, rules::Receipt::Turn(..) | rules::Receipt::Terminal(..)));
                    if !requires.is_empty() {
                        self.say(now, rules::Observed::Released { requires })?;
                    }
                }
                self.client_seen = person.wire.received.len();
            }
        }
        // Serve's stop includes supervised agent cancellation. Only its recorded
        // end leaves teardown waiting on IO alone (protocol/service-process.md, 1).
        self.ended = service.service.end().is_some();
        self.observe_drain(now, service)?;
        self.say(now, rules::Observed::Tick)?;

        Ok(())
    }
    fn next_deadline(&self) -> Option<Time> {
        if self.restart_faults.as_ref().is_some_and(|injector| injector.borrow().waiting()) {
            return Some(Time::ZERO);
        }
        if matches!(self.story, crate::world::Story::HeldChange) && matches!(self.phase, crate::world::Phase::SignIn) {
            return None;
        }
        self.done.is_none().then_some(self.story_deadline())
    }
    fn overdue(&self, now: Time) -> Option<String> {
        (self.done.is_none() && now >= self.story_deadline()).then(|| {
            format!(
                "story not complete: link {}, signed in {}, answered chats {}, tasks {:?}, agents {:?}, forge {:?}",
                self.handed,
                self.signed_in,
                answered_chats(&self.store.borrow()),
                self.store
                    .borrow()
                    .rows
                    .values()
                    .filter(|row| matches!(
                        row,
                        root::Record::Core(core::Record::Tasks(_) | core::Record::Core(core::CoreRecord::Call(_)))
                    ))
                    .collect::<Vec<_>>(),
                self.store.borrow().agent_records,
                self.store
                    .borrow()
                    .rows
                    .values()
                    .filter(|row| matches!(row, root::Record::Forge { .. }))
                    .collect::<Vec<_>>()
            )
        })
    }
    fn passed(&self) -> bool {
        let no_client = match self.phase {
            #[cfg(test)]
            crate::world::Phase::Committed => true,
            crate::world::Phase::Restart
            | crate::world::Phase::Refused
            | crate::world::Phase::ForgeReceipt
            | crate::world::Phase::CtlAdopt => true,
            _ => false,
        };
        self.finding.is_none()
            && (self.done.is_some()
                && self.ended
                && (no_client
                    || self.signed_in
                        && (self.released
                            || !matches!(self.phase, crate::world::Phase::Story)
                            || matches!(
                                self.story,
                                crate::world::Story::Adoption
                                    | crate::world::Story::NoWelcome
                                    | crate::world::Story::ModelsList
                                    | crate::world::Story::Adopt
                                    | crate::world::Story::Merge
                                    | crate::world::Story::HeldChange
                                    | crate::world::Story::CodingAtStop
                            ))))
    }
}
pub(crate) fn require_replayed(run: &Run, store: &Store) {
    assert_eq!(
        run.answers.keys().copied().collect::<BTreeSet<_>>(),
        run.pending_keys,
        "original pending keys answered"
    );
    assert_eq!(run.answers.len(), 1, "original adoption answered once");
    assert_eq!(
        store
            .rows
            .values()
            .filter(|row| matches!(row,
                root::Record::Forge { row } if matches!(row.as_ref(),
                    temper_engine_domain_forge::Stored::Application {
                        outcome: temper_engine_domain_forge::ApplicationOutcome::Adopted(_), ..
                    })
            ))
            .count(),
        1,
        "one durable adoption outcome"
    );
}
fn settled(store: &Store) -> Result<u32, String> {
    Ok({
        u32::try_from(
            store
                .rows
                .values()
                .filter(|row| {
                    matches!(row,
                        root::Record::Core(core::Record::Core(core::CoreRecord::Terminal(terminal)))
                            if matches!(terminal.end, jig_domain_tasks::End::Failed(jig_domain_tasks::Class::Lost))
                    )
                })
                .count(),
        )
        .map_err(|why| format!("settled claims: {why:?}"))?
    })
}
fn client_receipts(event: &client::Received, store: &Store, party: Option<u64>) -> Result<Vec<rules::Receipt>, String> {
    Ok({
        use jig_client::contract as c;
        match event {
            client::Received::SignedIn(party) => {
                let receipts: Vec<_> = store
                    .rows
                    .values()
                    .filter_map(|row| match row {
                        root::Record::Core(core::Record::People(jig_domain_people::Stored::SignIn {
                            number,
                            person,
                            ..
                        })) if person == party => Some(rules::Receipt::SignIn(*number)),
                        _ => None,
                    })
                    .collect();
                if receipts.is_empty() {
                    return Err(String::from("sign-in bytes follow a durable sign-in"));
                }
                receipts
            }
            client::Received::Answer { key, answer } => {
                if matches!(answer, c::Answer::Done(c::Outcome::Document(c::DocumentOutcome::MarkedSeen { .. }))) {
                    return Ok(Vec::new()); // A seen watermark has no kept request answer.
                }
                let mut receipts =
                    vec![rules::Receipt::Party(party.ok_or_else(|| String::from("signed-in request"))?, *key)];
                if let c::Answer::Done(c::Outcome::Document(c::DocumentOutcome::Created { first, last, .. })) = answer {
                    receipts.extend((*first..=*last).map(rules::Receipt::Task));
                }
                receipts
            }
            client::Received::Delivery(c::Delivery::RunState(run)) if run.committed_turn > 0 => {
                vec![rules::Receipt::Turn(
                    run.task,
                    run.attempt.ok_or_else(|| String::from("committed attempt"))?,
                    run.committed_turn,
                )]
            }
            client::Received::Delivery(c::Delivery::Task(task)) | client::Received::Read(c::ReadValue::Task(task))
                if task.chip.phase == c::Phase::Idle =>
            {
                store
                    .rows
                    .values()
                    .filter_map(|row| match row {
                        root::Record::Core(core::Record::Core(core::CoreRecord::Terminal(terminal)))
                            if terminal.task == task.chip.task && terminal.end == jig_domain_tasks::End::Parked =>
                        {
                            Some(rules::Receipt::Terminal(terminal.task, terminal.attempt))
                        }
                        _ => None,
                    })
                    .collect()
            }
            client::Received::Read(c::ReadValue::Ended(value)) => {
                let c::EndedValue::Task { document, result } = &value.value else { return Ok(Vec::new()) };
                let details = &document.chip.details.details;
                match (&(result.task.task), &(document.chip.task)) {
                    (left, right) if left != right => {
                        let finding = String::from("result belongs to its task");
                        return Err(format!("{finding}\n left: {left:?}\nright: {right:?}"));
                    }
                    _ => {}
                }
                let mut receipts = vec![rules::Receipt::Ended(document.chip.task)];
                // Procedures finish in task history; only agents have a run terminal.
                if matches!(document.chip.executor, c::ChipExecutor::Agent { .. }) {
                    receipts.push(rules::Receipt::Terminal(
                        document.chip.task,
                        details.attempt.ok_or_else(|| String::from("finished attempt"))?,
                    ));
                }
                receipts
            }
            client::Received::Read(c::ReadValue::Activity(page)) => page
                .rows
                .iter()
                .filter_map(|row| {
                    row.committed_turn().map(|turn| rules::Receipt::Turn(row.source.task, turn.attempt, turn.number))
                })
                .collect(),
            client::Received::Application { key, .. } | client::Received::Started { key } => {
                vec![rules::Receipt::Party(party.ok_or_else(|| String::from("signed-in forge request"))?, *key)]
            }
            client::Received::ApplicationSent { .. } | client::Received::Delivery(_) | client::Received::Read(_) => {
                Vec::new()
            }
        }
    })
}

pub(crate) fn forge_caller(procs: &[Proc]) -> Option<&crate::ctl::Caller> {
    procs.iter().find_map(|proc| match proc {
        Proc::Other(HarnessProcess::Calls(caller)) => Some(caller.as_ref()),
        _ => None,
    })
}

pub(crate) fn shutdown_peer(proc: &mut Proc) {
    match proc {
        Proc::Peer(peer) => peer.shutdown(),
        Proc::Issuer(issuer) => issuer.shutdown(),
        Proc::Forge(forge) => forge.shutdown(),
        Proc::Other(HarnessProcess::Push(push)) => push.shutdown(),
        Proc::Service(_)
        | Proc::Agent(_)
        | Proc::List(_)
        | Proc::GitRoute(_)
        | Proc::Git(_)
        | Proc::Shell(_)
        | Proc::Visitor(_)
        | Proc::Other(
            HarnessProcess::Client(_)
            | HarnessProcess::Ctl(_)
            | HarnessProcess::Calls(_)
            | HarnessProcess::Line(_)
            | HarnessProcess::ProgramSource(_),
        ) => {}
    }
}
