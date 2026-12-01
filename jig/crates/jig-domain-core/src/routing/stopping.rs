//! Admission while the engine drains (domain/engine/restart.md, 5).
use crate::engine::application;
use crate::engine::host::Hosting;
use crate::engine::hosts::HostWork;
use crate::engine::party::{In as PartyIn, Out as PartyOut};
use crate::engine::{Peer, Request};
use crate::{CallHolder, CallKey, Core, CoreEvent, Limits, Output, effects::projections, routing, vocabulary::Work};
use jig_domain_fleet as fleet;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_domain_views as views;
use skein_lib::{Env, List, Queue, ReplyTo, Token};

impl Core {
    /// Whether the root has told the core to settle before its stop.
    #[must_use]
    pub fn settling(&self) -> bool {
        self.settling
    }

    /// Whether new work is refused while the service drains.
    #[must_use]
    pub fn stopping(&self) -> bool {
        self.stopping
    }
}

/// Settle each agent claim on a host in this process as interrupted, then
/// refuse what would commit (jig/docs/design/domain/engine/restart.md, 5).
pub(crate) fn start(core: &mut Core, env: &Env<Limits>, work: &mut Queue<Work>) -> Queue<Output> {
    let mut claims = List::with_capacity(core.proofs.len());
    for (&task, proof) in &core.proofs {
        if !core.start_opened()
            || (!core.workers_in_process && proof.host != fleet::HostKind::Engine)
            || core.unreported_restored.contains_key(&task)
            || core.restoring_proofs.contains_key(&task)
        {
            continue;
        }
        let Some(record) = core.tasks.task(task) else { continue };
        let agent = match record.executor {
            tasks::Executor::Agent { .. } => true,
            tasks::Executor::Job { .. } | tasks::Executor::Procedure { .. } | tasks::Executor::Person(_) => false,
        };
        if agent && tasks::run_attempt(&record.phase) == Some(proof.attempt) {
            claims.push((Token::new(task), Token::new(proof.attempt))).expect("at most one claim per proof");
        }
    }
    let mut out = Queue::uncapped();
    for &(run, attempt) in &claims {
        let mut forgotten = super::children::route_fleet(core, env, work, fleet::Event::Interrupt { run, attempt });
        for _ in 0..forgotten.len() {
            out.push(forgotten.pop().expect("interrupted fleet output count"));
        }
        core.remember_unpriced_terminal(run, attempt, tasks::End::Recheck);
        out.push(Output::Host(HostWork::DropAssignment { task: run.raw() }));
        let token = core.internal(super::flight::Internal::Acknowledge);
        super::children::append_tasks(
            core,
            env,
            tasks::Event::Activation {
                reads_project: false,
                reply_to: ReplyTo::new(token),
                task: run.raw(),
                attempt: attempt.raw(),
                cause: tasks::Cause::Unpriced,
                end: tasks::End::Recheck,
                saved: None,
            },
            &mut out,
        );
    }
    assert!(work.is_empty(), "forgetting an attempt starts no sibling work");
    let wait = env.limits.fleet.restart_wait;
    if core.settling && !core.workers_in_process && wait != skein_lib::Duration::ZERO {
        let kept = core.counters.deployment.restart_wait_ms.unwrap_or(0);
        core.counters.deployment.restart_wait_ms = Some(kept.max(wait.as_millis()));
        core.counters.header = crate::numbers::Header::Dirty;
        core.restart_said = true;
        out.push(Output::Port(Request::Held(Peer::Application(application::Out::Restarting { wait }))));
    }
    core.stopping = true;
    crate::start::port::stop(core);
    if let Some(owner) = crate::loads::discard_waiting(core) {
        let event = jig_domain_notes::Event::LoadFailed { owner };
        let mut notes = super::effect::note::route_notes(core, env, work, event);
        for _ in 0..notes.len() {
            out.push(notes.pop().expect("notes stop outputs"));
        }
    }
    core.draining = Some(true);
    if !core.start_opened() {
        drained(core, &mut out);
    }
    out
}

pub(crate) fn interrupted(core: &Core, run: Token, attempt: Token) -> bool {
    if !core.stopping {
        return false;
    }
    let Some(proof) = core.proofs.get(&run.raw()) else { return false };
    if !core.workers_in_process && proof.host != fleet::HostKind::Engine {
        return false;
    }
    match core.committed_terminal(run.raw(), attempt.raw()) {
        Some(terminal) => terminal.end == tasks::End::Recheck,
        None => false,
    }
}

pub(crate) fn empty() -> Queue<Output> {
    answer(None)
}
fn answer(value: Option<Output>) -> Queue<Output> {
    let mut out = Queue::uncapped();
    if let Some(value) = value {
        out.push(value);
    }
    out
}
fn party(to: ReplyTo) -> Queue<Output> {
    answer(Some(Output::Port(Request::Held(Peer::Party(PartyOut::Reply {
        to,
        reply: people::Reply::Again(people::Again::NotReady),
    })))))
}
fn watch(watcher: Token) -> Queue<Output> {
    answer(Some(Output::Port(Request::Held(Peer::Party(PartyOut::WatchEnded { watcher, why: views::End::Stopping })))))
}
pub(super) fn call(to: ReplyTo) -> Queue<Output> {
    answer(Some(Output::Host(HostWork::CallBusy { to })))
}

pub(super) fn continued_call(core: &mut Core, to: ReplyTo, key: CallKey) -> Queue<Output> {
    if core.pending_calls.get(&key) == Some(&CallHolder::Application) {
        core.release_pending_call(key);
    }
    call(to)
}

pub(super) fn gate(core: &mut Core, event: CoreEvent) -> Result<CoreEvent, Queue<Output>> {
    if !core.stopping {
        return Ok(event);
    }
    match event {
        CoreEvent::Party(
            PartyIn::SignIn { reply_to, .. } | PartyIn::Whose { reply_to, .. } | PartyIn::SignOut { reply_to, .. },
        ) => Err(party(reply_to)),
        CoreEvent::Application(input) => application_gate(input),
        CoreEvent::People(event) => Ok(CoreEvent::People(people_gate(event)?)),
        CoreEvent::Party(PartyIn::Watch { watcher, .. } | PartyIn::WatchRun { watcher, .. }) => Err(watch(watcher)),
        CoreEvent::Hosting(Hosting::Decided { to, key, .. }) => Err(continued_call(core, to, key)),
        CoreEvent::Read { reader: crate::reads::Reader::Run { to, .. }, .. }
        | CoreEvent::Party(PartyIn::Read { reader: crate::reads::Reader::Run { to, .. }, .. })
        | CoreEvent::Hosting(Hosting::Read { reader: crate::reads::Reader::Run { to, .. }, .. }) => Err(call(to)),
        CoreEvent::Fleet(event) => Ok(CoreEvent::Fleet(fleet_gate(event)?)),
        event @ (CoreEvent::Act { .. }
        | CoreEvent::Read {
            reader: crate::reads::Reader::Party { .. } | crate::reads::Reader::Application { .. },
            ..
        }
        | CoreEvent::Party(
            PartyIn::Act { .. }
            | PartyIn::Read {
                reader: crate::reads::Reader::Party { .. } | crate::reads::Reader::Application { .. }, ..
            }
            | PartyIn::ReadFacts { .. }
            | PartyIn::WatchTaskForApplication { .. }
            | PartyIn::UnwatchTaskForApplication { .. }
            | PartyIn::PublicRead { .. }
            | PartyIn::Unwatch { .. }
            | PartyIn::Delivered { .. }
            | PartyIn::StreamDelivered { .. },
        )
        | CoreEvent::PublicResume { .. }
        | CoreEvent::EffectStart { .. }
        | CoreEvent::Hosting(
            Hosting::Act { .. }
            | Hosting::ApplicationAnswer { .. }
            | Hosting::Read { .. }
            | Hosting::Subscribe { .. }
            | Hosting::Assembled(_)
            | Hosting::Answered { .. }
            | Hosting::Rendered { .. }
            | Hosting::Asked { .. }
            | Hosting::RecallLoadedNote { .. }
            | Hosting::ConnectorDecided { .. },
        )
        | CoreEvent::RunCall { .. }
        | CoreEvent::RunInput { .. }
        | CoreEvent::RunText { .. }
        | CoreEvent::Tasks(_)
        | CoreEvent::Account(_)
        | CoreEvent::Notes(_)
        | CoreEvent::StoreLoaded { .. }
        | CoreEvent::StoreFill { .. }
        | CoreEvent::StoreCensus(_)
        | CoreEvent::Connector(..)) => Ok(event),
    }
}

pub(super) fn gate_work(core: &Core, work: Work) -> Result<Work, Queue<Output>> {
    match work {
        Work::People(event) if core.stopping => Ok(Work::People(people_gate(event)?)),
        Work::Fleet(event) if core.stopping => Ok(Work::Fleet(fleet_gate(event)?)),
        Work::PlanPreparation { .. }
        | Work::StartBrief { .. }
        | Work::BriefNotes { .. }
        | Work::PreparationFailed { .. }
        | Work::WorkspaceReady { .. }
            if core.stopping || core.settling =>
        {
            Err(empty())
        }
        work @ (Work::People(_)
        | Work::Fleet(_)
        | Work::Tasks(_)
        | Work::Account(_)
        | Work::Notes(_)
        | Work::EffectStart { .. }
        | Work::Answer { .. }
        | Work::ObserveFundingPeriod { .. }
        | Work::MoveStanding { .. }
        | Work::Connector(..)
        | Work::Activate(_)
        | Work::Resources(_)
        | Work::Forget { .. }
        | Work::PlanPreparation { .. }
        | Work::StartBrief { .. }
        | Work::BriefNotes { .. }
        | Work::PreparationFailed { .. }
        | Work::WorkspaceReady { .. }) => Ok(work),
    }
}

fn fleet_gate(event: fleet::Event) -> Result<fleet::Event, Queue<Output>> {
    if let fleet::Event::Hello { worker: 0, channel, .. } = event {
        return Err(answer(Some(Output::Host(HostWork::Refuse { channel, hello: None }))));
    }
    Ok(event)
}

fn application_gate(input: application::In) -> Result<CoreEvent, Queue<Output>> {
    use application::In;
    match input {
        In::Status { .. } | In::EntranceJudged { .. } => unreachable!("local port exchanges do not advance work"),
        In::MoveRecipes { root, .. } => {
            Err(answer(Some(Output::Port(Request::Now(Peer::Application(application::Out::RecipesMoved {
                root,
                result: Err(tasks::MoveRefusal::Unknown),
            }))))))
        }
        In::Charters { set, .. } => Err(crate::settings::project_sets::refused(
            set.project,
            set.revision,
            crate::ProjectChartersFault::Stopping,
        )),
        In::Stopping | In::StartRecurring { .. } | In::Period { .. } => Err(empty()),
        input @ (In::Settling | In::Act { .. } | In::PersonTask { .. } | In::Index { .. } | In::Recall { .. }) => {
            Ok(CoreEvent::Application(input))
        }
    }
}

fn people_gate(event: people::Event) -> Result<people::Event, Queue<Output>> {
    match event {
        people::Event::Whose { reply_to, .. } | people::Event::SignOut { reply_to, .. } => Err(party(reply_to)),
        people::Event::ConversationSeen { .. } => Err(empty()),
        event @ (people::Event::ChatState { .. }
        | people::Event::Act { .. }
        | people::Event::MoveChat { .. }
        | people::Event::Deleting { .. }
        | people::Event::CloseProject { .. }
        | people::Event::ForgetProject { .. }
        | people::Event::Forget { .. }
        | people::Event::MakeService { .. }
        | people::Event::ReissueService { .. }
        | people::Event::Seed { .. }
        | people::Event::Waiting { .. }
        | people::Event::ApplyRoles { .. }
        | people::Event::SignedIn { .. }
        | people::Event::Roles { .. }
        | people::Event::Decided { .. }
        | people::Event::Restore { .. }) => Ok(event),
    }
}
/// The journal holds this terminal behind every earlier commit.
pub(crate) fn drained(core: &mut Core, out: &mut Queue<Output>) {
    if core.draining == Some(true) && (core.watch_flights() == 0) {
        core.draining = Some(false);
        out.push(Output::Port(Request::Held(Peer::Application(application::Out::Drained))));
    }
}

impl Core {
    /// Reclaim retired child slots at the application's iteration boundary.
    pub(crate) fn reclaim(&mut self) {
        self.tasks.reclaim();
        self.people.reclaim();
        self.fleet.reclaim();
        self.views.reclaim();
        self.view_names.reclaim();
        self.loads.reclaim();
        crate::reads::parts::retry::reclaimed(self);
    }

    /// Discard expendable child observations without changing a decision.
    pub fn drain_facts(&mut self, limits: &Limits) {
        for _ in 0..limits.tasks.facts {
            let _fact = self.tasks.pop_fact();
        }
        for _ in 0..limits.people.facts {
            let _fact = self.people.pop_fact();
        }
        for _ in 0..limits.fleet.facts {
            let _fact = self.fleet.pop_fact();
        }
        for _ in 0..limits.accounts.facts {
            let _fact = self.accounts.pop_fact();
        }
        for _ in 0..limits.views.facts {
            let _fact = self.views.pop_fact();
        }
    }

    /// Pure, allocation-free finishing derivation (domain/root.md, section 3).
    /// Child-held waits and future alarms alone owe no finishing. Before
    /// omitting a closure the root must also check its current-clock timers.
    #[must_use]
    pub fn finish_owed(&self) -> bool {
        self.counters.dirty()
            || (self.draining == Some(true) && self.watch_flights() == 0)
            || !self.changed_views.is_empty()
            || !self.changed_watches.is_empty()
            || self.application_watches.owed(self.stopping)
            || projections::owed(self)
            || self.charter_holders.owed()
            || routing::view::marks::retention_owed(self)
            || routing::view::marks::endings_owed(self)
    }

    /// Idle fence including journal, routing and finishing (domain/root.md,
    /// section 3). A host may still hold a live attempt. False can mean a child
    /// awaits input; use `finish_owed` for closure after checking due timers.
    #[must_use]
    pub fn quiescent(&self, journal_idle: bool) -> bool {
        self.counters.quiescent(journal_idle)
            && self.loads.is_empty()
            && self.dependency_results.is_empty()
            && self.pending_calls.is_empty()
            && self.pending_note_briefs.is_empty()
            && self.ending_positions.is_empty()
            && self.flights_idle()
            && self.relaying.is_empty()
            && self.adopted.is_empty()
            && self.due.is_empty()
            && self.replaced.is_empty()
            && self.contexts.is_empty()
            && self.workspace_credentials.is_empty()
            && self.preparation_attempts.is_empty()
            && self.brief_workspaces.is_empty()
            && self.brief_sections.is_empty()
            && self.transcripts.is_empty()
            && self.restoring_proofs.is_empty()
            && self.unreported_restored.is_empty()
            && self.brief.is_idle()
            && !self.fleet.is_ready()
            && self.fleet.turns() == 0
            && self.fleet.calls() == 0
            && self.fleet.next_deadline().is_none()
            && !self.accounts.waiting()
            && !self.finish_owed()
    }
}
