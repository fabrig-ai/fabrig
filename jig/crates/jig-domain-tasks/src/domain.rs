//! Live task and finite-source ownership, step dispatch and retry scheduling
//! (domain/tasks/README.md, section 2 and domain/tasks/lifecycle.md and domain/tasks/README.md, section 5). Root supplies authorized events
//! and iteration time, routes outputs and owns durability/transport proofs.
//! A procedure keeps the transient inbox prefix offered to its current step;
//! restoring reoffers its durable unread inbox. Tasks never performs IO or keeps
//! full retained results or root shadows.
use crate::context::{Notice, notice};
use crate::{
    Active, Event, Fact, Limits, MakeOrigin, New, Party, Phase, Problem, Refusal, Request, Stored, TaskRecord,
};
use alloc::boxed::Box;
use skein_lib::{Deadlines, Env, Id, List, Map, Queue, ReplyTo, Rng, Slab, Time, Wall};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct Alarm {
    pub until: Wall,
    pub due: Time,
}

#[derive(Hash, Debug)]
pub(crate) struct Task {
    pub published: Option<Box<TaskRecord>>,
    pub record: TaskRecord,
    pub alarm: Option<Alarm>,
    // A stall still to route after the one requester notice has run.
    pub person_stall_clock: bool,
    pub grace_alarm: Option<Alarm>,
    pub holding_alarm: Option<Alarm>,
    pub procedure_offered: Option<ProcedureOffer>,
    // The step collecting connector holdings in the current decision, if any.
    pub procedure_holdings: Option<u64>,
    // Connector facts changed after the current step context was offered.
    pub procedure_woken: bool,
    // The park a timer interrupted, until an attempt hears news or takes a step.
    pub quiet_wake: Option<crate::NewsWait>,
    pub observed_hold: Option<crate::Hold>,
    pub observed_phase: Option<Phase>,
}

#[derive(Clone, Copy, Hash, Debug)]
pub(crate) struct ProcedureOffer {
    read: Option<u64>,
    hold: u64,
}

impl Task {
    /// Start a live row with no transient offers, alarms or published observations.
    pub(crate) fn new(record: TaskRecord) -> Self {
        Self {
            published: None,
            record,
            alarm: None,
            person_stall_clock: false,
            grace_alarm: None,
            holding_alarm: None,
            procedure_offered: None,
            procedure_holdings: None,
            procedure_woken: false,
            quiet_wake: None,
            observed_hold: None,
            observed_phase: None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Startup {
    Restoring,
    Checked,
    Ready,
    Failed,
}

/// Bounded live task arena, indexed waits, retry timers, finite period/pool ledgers,
/// configured charters and deterministic retry randomness. Keeps bounded retained stubs,
/// transport receipt, connector state or mutable root shadow ledger. (domain/tasks/README.md, sections 2 and 4 and domain/tasks/lifecycle.md and domain/tasks/README.md, section 5).
#[derive(Hash, Debug)]
pub struct Domain {
    pub(crate) budgets: jig_domain_contract::settings::Budgets,
    pub(crate) startup: Startup,
    pub(crate) subscription_capacity: u32,
    pub(crate) restore_failure: Option<crate::RestoreFailure>,
    pub(crate) waits: crate::waits::Index,
    pub(crate) circle_changes: crate::waits::CircleChanges,
    pub(crate) tasks: Slab<Task>,
    pub(crate) names: Map<u64, Id<Task>>,
    pub(crate) question_changes: List<u64>,
    pub(crate) question_owners: Map<u64, u64>,
    pub(crate) cards: Map<(u64, u64, u64), ()>, // (asker, question, card task)
    pub(crate) passed_questions: Map<(u64, u64), u64>, // (holder, question) -> asker
    pub(crate) stuck: crate::stuck::Index,
    pub(crate) question_ends: Map<u64, List<u64>>,
    pub(crate) closing_conversations: skein_lib::Set<u64>,
    pub(crate) answering_charters: Box<[u32]>,
    pub(crate) live_agents: u32,
    pub(crate) newest: u32,
    pub(crate) kept: crate::Kept,
    pub(crate) holders: Map<u32, u32>,
    pub(crate) project_charters: Map<u32, u64>,
    pub(crate) works: Map<u64, crate::WorkRecord>,
    pub(crate) project_charter_holders: Map<(u32, u64), u32>,
    pub(crate) stubs: Map<u64, crate::Stub>,
    pub(crate) alarms: Deadlines<u64>,
    pub(crate) grace_alarms: Deadlines<u64>,
    pub(crate) holding_alarms: Deadlines<u64>,
    pub(crate) holding_changes: skein_lib::Set<u64>,
    pub(crate) timers: Deadlines<u64>,
    pub(crate) cadences: Deadlines<u64>,
    pub(crate) timer_capacity: u32,
    // A due timer keeps room until its notice removes or rearms it.
    pub(crate) timer_subscriptions: u32,
    pub(crate) wakes: Deadlines<u64>,
    pub(crate) proposal_alarms: Deadlines<u64>,
    pub(crate) escalation_alarms: Deadlines<u64>,
    pub(crate) decision_holders: Map<(u64, crate::DecisionRef), ()>,
    pub(crate) hold_alarms: Deadlines<u64>,
    pub(crate) work_changes: Option<Map<u64, crate::work_moves::Change>>,
    pub(crate) holder_changes: Map<u64, crate::holds::HolderFacts>,
    pub(crate) delegate_moves: skein_lib::Set<u64>,
    pub(crate) hold_kinds: Map<crate::holds::KindKey, crate::HoldKind>,
    pub(crate) resource_access: Map<crate::holds::ResourceKey, crate::ResourceAccess>,
    pub(crate) resource_access_full: bool,
    pub(crate) resources: Map<crate::Name, crate::holds::Report>,
    pub(crate) report_order: u64,
    pub(crate) report_pins: Map<skein_lib::Token, skein_lib::Set<crate::Name>>,
    pub(crate) pools: Map<crate::Name, crate::PoolSlots>,
    pub(crate) next_pool: u64,
    pub(crate) writers: Map<crate::Name, crate::writers::LiveWriter>,
    pub(crate) next_writer: u64,
    pub(crate) funding: Map<crate::Funder, crate::FundingRecord>,
    pub(crate) placed: Map<u64, crate::PlacedHold>,
    pub(crate) person_proposals: Map<u64, crate::PersonProposal>,
    pub(crate) charters: Box<[crate::CharterModels]>,
    pub(crate) kept_starts: Box<[crate::KeptStart]>,
    procedure_takes: Box<[crate::ProcedureTakes]>,
    pub(crate) catalogue: Box<[crate::CatalogueModel]>,
    pub(crate) rng: Rng,
    facts: Queue<Fact>,
    lost: u64,
    pub(crate) room_refusals: Queue<crate::CapacityRefusal>,
    pub(crate) room_refusals_lost: u64,
    pub(crate) room_refusals_mark: u64,
}

/// One bounded live row projected for an authenticated tree or goal watch.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ViewTask {
    pub number: u64,
    pub project: u32,
    pub requester: Party,
    pub phase: u32,
    pub tracked: Option<u32>,
}

/// Stable codes carried by the views child; details stay in task history.
#[must_use]
pub fn view_phase(phase: &Phase) -> u32 {
    match phase {
        Phase::Waiting => 0,
        Phase::Active(_) => 1,
        Phase::Closing(_) => 2,
        Phase::Held { .. } => 3,
        Phase::Ended(_) => 4,
    }
}

impl Domain {
    /// First keyed fit failure (jig/docs/design/domain/engine/restart.md).
    #[must_use]
    pub fn restore_failure(&self) -> Option<crate::RestoreFailure> {
        self.restore_failure.clone()
    }

    /// Total live agent tasks, across settings revisions (domain/engine/settings.md, 3).
    #[must_use]
    pub const fn live_agent_tasks(&self) -> u32 {
        self.live_agents
    }

    /// Earliest armed monotonic task deadline; observing it expires nothing.
    #[must_use]
    pub fn next_deadline(&self) -> Option<Time> {
        let mut next: Option<Time> = None;
        for at in [
            self.alarms.next(),
            self.grace_alarms.next(),
            self.holding_alarms.next(),
            self.timers.next(),
            self.cadences.next(),
            self.wakes.next(),
            self.proposal_alarms.next(),
            self.escalation_alarms.next(),
            self.hold_alarms.next(),
        ]
        .into_iter()
        .flatten()
        {
            next = Some(match next {
                Some(previous) => previous.min(at),
                None => at,
            });
        }
        next
    }

    /// Inspect the bounded waiting escalation cohort before an atomic role edit.
    pub fn project_escalations(
        &self,
        limits: &Limits,
        project: u32,
    ) -> Result<Box<[crate::EscalationContext]>, Refusal> {
        crate::escalation::project_contexts(self, limits, project)
    }

    /// The first live agent tasks that cannot move to the latest prospective
    /// charter versions, without a stock return, plus the exact count omitted.
    #[must_use]
    pub fn incompatible_charters(&self, charters: &[crate::CharterModels], limit: u32) -> (Box<[u64]>, u32) {
        let mut tasks = List::with_capacity(limit);
        let mut more = 0_u32;
        for (number, _) in &self.names {
            let row = record(self, *number).expect("indexed live task");
            match row.phase {
                Phase::Ended(_) => continue,
                Phase::Waiting | Phase::Active(_) | Phase::Closing(_) | Phase::Held { .. } => {}
            }
            match row.executor() {
                crate::Executor::Agent { .. } => {}
                crate::Executor::Procedure { .. } | crate::Executor::Person(_) | crate::Executor::Job { .. } => {
                    continue;
                }
            }
            if !crate::settings_moves::may(row, u32::MAX, charters, None) {
                if tasks.room() != 0 {
                    tasks.push(*number).expect("bounded named tasks");
                } else {
                    more = more.checked_add(1).expect("bounded live tasks");
                }
            }
        }
        (tasks.into_boxed(), more)
    }

    /// Restored topic interests belonging to one connector, in task order.
    #[must_use]
    pub fn topic_interests(&self, connector: u16) -> Box<[jig_domain_contract::lifecycle::Interest]> {
        use jig_domain_contract::lifecycle::Interest;
        let mut interests = List::uncapped();
        for (task, id) in &self.names {
            let row = &self.tasks.get(*id).expect("name indexes live task").record;
            for binding in &row.subscriptions {
                match binding.kind {
                    crate::SubscriptionKind::Topic { connector: owner, topic } if connector == owner => {
                        interests
                            .push(Interest { task: *task, topic, subscription: binding.number })
                            .expect("bounded live task subscriptions");
                    }
                    crate::SubscriptionKind::Topic { .. }
                    | crate::SubscriptionKind::Task { .. }
                    | crate::SubscriptionKind::Timer { .. } => {}
                }
            }
        }
        interests.into_boxed()
    }

    /// Borrowed live projection copied into a bounded result for snapshot construction.
    #[must_use]
    pub fn view_tasks(&self) -> Box<[ViewTask]> {
        let mut rows = List::with_capacity(self.names.len());
        for (number, id) in &self.names {
            let row = &self.tasks.get(*id).expect("name indexes live task").record;
            rows.push(ViewTask {
                number: *number,
                project: row.project,
                requester: row.requester,
                phase: view_phase(&row.phase),
                tracked: row.tracked,
            })
            .expect("one row per live name");
        }
        rows.into_boxed()
    }

    /// Live task facts a settings edit can name, in task-number order.
    /// Deployment scope includes every project.
    #[must_use]
    pub fn settings_tasks(&self, scopes: &skein_lib::Set<u32>) -> Box<[jig_domain_contract::settings::Task]> {
        let all = scopes.contains(&0);
        let mut rows = List::with_capacity(self.names.len());
        for (_, &id) in &self.names {
            let row = &self.tasks.get(id).expect("name indexes live task").record;
            if all || scopes.contains(&row.project) {
                rows.push(task_fact(row)).expect("one row per live name");
            }
        }
        rows.into_boxed()
    }

    /// Create restoring state from validated `limits`, deterministic `seed`, unique configured
    /// charter versions bounded by `limits.charters * 2 + kept.versions`, and `efforts`, each
    /// configured model's effort names in declared order, by catalogue position, at most
    /// `MODELS` rows (domain/tasks/README.md, section 3). Panics on invalid/unrepresentable limits or
    /// malformed charter configuration; no task becomes active until `Restore`/`Check`/`Restored`
    /// completes.
    #[must_use]
    pub fn new(
        limits: &Limits,
        kept: crate::Kept,
        seed: u64,
        newest: u32,
        charters: Box<[crate::CharterModels]>,
        catalogue: Box<[crate::CatalogueModel]>,
    ) -> Domain {
        assert!(crate::valid(limits, kept), "task limits are valid");
        validate_charters(limits, kept, &charters, &catalogue);
        let timer_capacity = crate::limits::timer_capacity(limits).expect("timer room");
        Domain {
            budgets: jig_domain_contract::settings::Budgets::On,
            startup: Startup::Restoring,
            subscription_capacity: crate::subscriptions::kept_capacity(limits).expect("validated subscriptions"),
            restore_failure: None,
            waits: crate::waits::Index::new(limits),
            circle_changes: crate::waits::CircleChanges::new(limits),
            tasks: Slab::with_capacity(limits.tasks),
            names: Map::with_capacity(limits.tasks),
            question_changes: List::uncapped(),
            question_owners: Map::uncapped(),
            cards: Map::with_capacity(limits.tasks),
            passed_questions: Map::uncapped(),
            stuck: crate::stuck::Index::new(limits),
            question_ends: Map::uncapped(),
            closing_conversations: skein_lib::Set::with_capacity(limits.tasks),
            answering_charters: Box::new([]),
            live_agents: 0,
            newest,
            kept,
            holders: Map::with_capacity(kept.revisions.checked_add(1).expect("revision bound")),
            project_charters: Map::with_capacity(0),
            works: Map::with_capacity(limits.tasks),
            project_charter_holders: Map::with_capacity(limits.tasks.saturating_mul(2)),
            stubs: Map::with_capacity(crate::limits::stub_capacity(limits).expect("valid stub bound")),
            alarms: Deadlines::with_capacity(limits.tasks),
            grace_alarms: Deadlines::with_capacity(limits.tasks),
            holding_alarms: Deadlines::with_capacity(limits.tasks),
            holding_changes: skein_lib::Set::with_capacity(limits.tasks),
            timers: Deadlines::with_capacity(timer_capacity),
            cadences: Deadlines::with_capacity(limits.tasks),
            timer_capacity,
            timer_subscriptions: 0,
            wakes: Deadlines::with_capacity(limits.tasks),
            proposal_alarms: Deadlines::with_capacity(limits.tasks),
            escalation_alarms: Deadlines::with_capacity(limits.tasks),
            decision_holders: Map::uncapped(),
            hold_alarms: Deadlines::with_capacity(limits.tasks),
            work_changes: None,
            holder_changes: Map::uncapped(),
            delegate_moves: skein_lib::Set::with_capacity(u32::MAX),
            hold_kinds: Map::with_capacity(limits.hold_kinds),
            resource_access: Map::with_capacity(limits.resource_reports),
            resource_access_full: false,
            resources: Map::with_capacity(limits.resource_reports),
            report_order: 0,
            report_pins: Map::uncapped(),
            pools: Map::with_capacity(limits.pools),
            next_pool: 0,
            writers: Map::with_capacity(limits.tasks.checked_mul(limits.holdings).expect("writer room")),
            next_writer: 0,
            funding: Map::with_capacity(limits.funders),
            person_proposals: Map::with_capacity(limits.tasks),
            placed: Map::with_capacity(limits.placed_holds),
            charters,
            kept_starts: Box::new([]),
            procedure_takes: Box::new([]),
            catalogue,
            rng: Rng::new(seed),
            facts: Queue::with_capacity(limits.facts),
            lost: 0,
            room_refusals: Queue::with_capacity(limits.room_refusals),
            room_refusals_lost: 0,
            room_refusals_mark: 0,
        }
    }

    /// Configure procedures that start kept (jig/docs/design/domain/connectors-procedures.md, 1.1).
    pub fn set_procedure_takes(&mut self, takes: Box<[crate::ProcedureTakes]>) {
        self.procedure_takes = takes;
    }

    /// Configure the conversation charters that hold their own questions.
    pub fn set_answering_charters(&mut self, charters: Box<[u32]>) {
        self.answering_charters = charters;
    }

    /// An undeclared procedure reads both kinds.
    #[must_use]
    pub fn procedure_reads(&self, connector: u16, code: u32, question: bool) -> bool {
        for declaration in &self.procedure_takes {
            if declaration.connector == connector && declaration.code == code {
                return if question { declaration.questions } else { declaration.words };
            }
        }
        true
    }

    pub fn set_kept_starts(&mut self, starts: Box<[crate::KeptStart]>) {
        self.kept_starts = starts;
    }

    pub(crate) fn starts_kept(&self, executor: crate::Executor) -> bool {
        match executor {
            crate::Executor::Procedure { connector, code } => {
                for start in &self.kept_starts {
                    if start.connector == connector && start.code == code {
                        return true;
                    }
                }
                false
            }
            crate::Executor::Agent { .. } | crate::Executor::Person(_) | crate::Executor::Job { .. } => false,
        }
    }

    /// Dependencies do not delay a configured kept start (domain/connectors-procedures.md, 1.1).
    pub(crate) fn dependencies_ready(&self, row: &TaskRecord) -> bool {
        row.waiting_on.is_empty() || self.starts_kept(row.executor())
    }

    /// Borrow the configured charters and their models admitted by this task hub.
    #[must_use]
    pub fn charters(&self) -> &[crate::CharterModels] {
        &self.charters
    }

    /// Pure borrowed lookup of authentic period/pool accounting for root policy checks; returns
    /// `None` when absent. The table is bounded by `Limits::funders`; no readiness transition,
    /// allocation or output occurs and the root must not persist a second mutable ledger.
    #[must_use]
    pub fn funding(&self, funder: crate::Funder) -> Option<&crate::FundingRecord> {
        self.funding.get(&funder)
    }

    /// Borrow all authentic external ledgers; callers filter their project and period.
    #[must_use]
    pub const fn funding_records(&self) -> &Map<crate::Funder, crate::FundingRecord> {
        &self.funding
    }

    /// Borrow the retained pending person-origin proposals for a project census.
    #[must_use]
    pub const fn person_proposals(&self) -> &Map<u64, crate::PersonProposal> {
        &self.person_proposals
    }

    /// Pure remaining ledger slots for a root-administered period/pool pair.
    #[must_use]
    pub fn funding_room(&self) -> u32 {
        self.funding.capacity().saturating_sub(self.funding.len())
    }

    /// Current opaque executor identity for root procedure routing.
    #[must_use]
    pub fn executor(&self, task: u64) -> Option<crate::Executor> {
        Some(record(self, task)?.executor())
    }

    /// Stable tree root for a connector's task-scoped names.
    #[must_use]
    pub fn root(&self, task: u64) -> Option<u64> {
        Some(record(self, task)?.root)
    }

    /// Borrowed current task facts for a connector projection in the same root decision.
    #[must_use]
    pub fn task(&self, number: u64) -> Option<&TaskRecord> {
        record(self, number)
    }

    /// Install the kinds the parent checked at Link and return both durable rows, without
    /// republishing the task or changing its last-change wall (domain/engine/settings-store.md, 1).
    #[must_use]
    pub fn restore_delegation(&mut self, number: u64, kinds: Box<[crate::AuthorityExecutor]>) -> (Stored, Stored) {
        assert!(self.checked(), "bringing delegation follows the link check and precedes activation");
        let task = task_mut(self, number).expect("widened task is live");
        let published = task.published.as_mut().expect("restored task has a published row");
        published.authority.delegation.kinds.clone_from(&kinds);
        task.record.authority.delegation.kinds = kinds;
        (Stored::Live(Box::new(task.record.clone())), task.record.live_cold())
    }

    /// The park an uninterrupted timer activation can carry through its next park.
    #[must_use]
    pub fn quiet_wake(&self, number: u64) -> Option<crate::NewsWait> {
        let id = *self.names.get(&number)?;
        self.tasks.get(id)?.quiet_wake
    }

    /// A start or relay brought news, or the run took a step.
    pub fn break_quiet_wake(&mut self, number: u64, attempt: u64) {
        if let Some(task) = task_mut(self, number)
            && crate::run_attempt(&task.record.phase) == Some(attempt)
        {
            task.quiet_wake = None;
        }
    }

    /// The task's deadline, moved by closed suspensions and the open gap at `wall`
    /// (domain/engine/executors.md, 6.3). Authority and ancestor deadlines stay unchanged.
    #[must_use]
    pub fn deadline(&self, task: u64, wall: Wall) -> Option<Wall> {
        deadline(record(self, task)?, wall)
    }

    /// Worker and window of the task's open suspension (domain/engine/executors.md, 6.2).
    #[must_use]
    pub fn suspension(&self, task: u64) -> Option<crate::Suspension> {
        record(self, task)?.suspension()
    }

    /// Apply the deployment's committed enforcement mode; ledger rows are unchanged.
    pub fn set_budgets(&mut self, budgets: jig_domain_contract::settings::Budgets) {
        self.budgets = budgets;
    }

    /// Reservation a new requester must fund, including this task's live reservations
    /// but excluding spend already charged (domain/authority-budgets.md, 1).
    #[must_use]
    pub fn takeover_budget(&self, number: u64) -> Option<u64> {
        crate::funders::remaining(record(self, number)?.numbers)
    }

    /// Borrow an ended result reference still named by a live task; content is stored history.
    #[must_use]
    pub fn stub(&self, number: u64) -> Option<&crate::Stub> {
        self.stubs.get(&number)
    }

    /// The latest connector report for admission of this individual resource.
    #[must_use]
    pub fn resource_hold(&self, name: &crate::Name) -> Option<crate::HoldKind> {
        Some(self.resources.get(name)?.hold)
    }

    /// Task requesters from the given parent to its root, inclusive.
    #[must_use]
    pub fn parent_lineage(&self, parent: Option<u64>) -> Box<[u64]> {
        let Some(parent) = parent else { return Box::new([]) };
        let Some(mut row) = record(self, parent) else { return Box::new([]) };
        let count = row.depth.checked_add(1).expect("bounded tree depth");
        let mut lineage = List::with_capacity(count);
        for _ in 0..count {
            lineage.push(row.number).expect("one name per ancestor");
            match row.requester {
                Party::Task(parent) => row = record(self, parent).expect("ancestor of live task"),
                Party::Person(_) | Party::Deployment { .. } => break,
            }
        }
        lineage.into_boxed()
    }

    /// Current authentic holder of an opaque exclusive resource.
    #[must_use]
    pub fn holder(&self, resource: &crate::Name) -> Option<u64> {
        crate::holds::writer_holder(self, resource)
    }

    /// Held resources to tell their connector at restoration. Shared names are not held.
    #[must_use]
    pub fn standing_holds(&self, connector: u16) -> Box<[(u64, crate::Name)]> {
        crate::holds::standing(self, connector)
    }

    /// Pending write holdings to replay at restoration alongside the taken holds.
    #[must_use]
    pub fn restored_claims(&self, connector: u16) -> Box<[jig_domain_contract::resources::Ask]> {
        crate::holds::restored_claims(self, connector)
    }

    /// The connector's restored slots, including lost attempts awaiting fresh reads.
    #[must_use]
    pub fn standing_writers(&self, connector: u16) -> Box<[crate::WriterSlot]> {
        let mut slots = List::with_capacity(self.writers.len());
        for (resource, slot) in &self.writers {
            if resource.connector == connector {
                slots.push(slot.saved.clone()).expect("subset of the writer slots");
            }
        }
        slots.into_boxed()
    }

    /// Current authentic writer slot, including a lost attempt awaiting a fresh read.
    #[must_use]
    pub fn writer(&self, resource: &crate::Name) -> Option<&crate::WriterSlot> {
        Some(&self.writers.get(resource)?.saved)
    }

    /// Whether one held resource may admit this effect, without taking its slot.
    /// The core checks the complete set before asking for any slot.
    #[must_use]
    pub fn effect_writer_ready(&self, limits: &Limits, task: u64, resource: &crate::Name, entry: Option<u64>) -> bool {
        crate::writers::effect_ready(self, limits, task, resource, entry)
    }

    /// Lost resources of this fenced run, whose owning connector owes fresh reads.
    #[must_use]
    pub fn lost_writes(&self, task: u64, attempt: u64) -> Box<[crate::Name]> {
        let mut names = List::with_capacity(self.writers.capacity());
        for (name, slot) in &self.writers {
            if slot.saved.lost && slot.saved.writer == (crate::Writer::Run { task, attempt }) {
                names.push(name.clone()).expect("bounded lost writer names");
            }
        }
        names.into_boxed()
    }

    /// Current resource slots for a connector entry, including restored flights.
    #[must_use]
    pub fn effect_writers(&self, entry: u64) -> Box<[crate::Name]> {
        let mut names = List::with_capacity(self.writers.capacity());
        for (name, slot) in &self.writers {
            if slot.saved.writer == (crate::Writer::Effect { entry }) {
                names.push(name.clone()).expect("bounded writer names");
            }
        }
        names.into_boxed()
    }

    /// Current deployment-owned core recurring task identities for one project.
    #[must_use]
    pub fn recurring_tasks(&self, project: u32) -> Box<[u64]> {
        let mut numbers = List::with_capacity(self.names.capacity());
        for (number, _) in &self.names {
            let row = record(self, *number).expect("live name");
            if row.project == project && row.recurring().is_some() {
                numbers.push(*number).expect("one identity per task");
            }
        }
        numbers.into_boxed()
    }

    /// Live standing root agents and subscribed root procedures eligible for period renewal.
    #[must_use]
    pub fn standing_tasks(&self, project: u32) -> Box<[u64]> {
        let mut numbers = List::with_capacity(self.names.capacity());
        for (number, _) in &self.names {
            let row = record(self, *number).expect("live name");
            if row.project == project && crate::standing::eligible(row) {
                numbers.push(*number).expect("one identity per task");
            }
        }
        numbers.into_boxed()
    }

    /// Movable, person-requested tasks ended by standing, in task-number order.
    #[must_use]
    pub fn person_standing_tasks(&self, project: u32) -> Box<[u64]> {
        let mut numbers = List::with_capacity(self.names.len());
        for (number, id) in &self.names {
            let row = &self.tasks.get(*id).expect("name indexes live task").record;
            if row.project == project
                && row.flags.ended_by == crate::EndedBy::Standing
                && let Party::Person(_) = row.requester
                && crate::moving::mutable(&row.phase)
            {
                numbers.push(*number).expect("one identity per task");
            }
        }
        numbers.into_boxed()
    }

    /// Borrow a recurring task's durable template for root authority checks.
    #[must_use]
    pub fn recurring_template(&self, task: u64) -> Option<&crate::RecurringTemplate> {
        Some(&record(self, task)?.recurring()?.template)
    }

    pub(crate) fn is_gathering(&self, task: u64) -> bool {
        let Some(row) = record(self, task) else { return false };
        crate::gathering::executor(row.executor())
    }

    /// A gathering reports party delegates, while its tree includes the application's work too.
    #[must_use]
    pub fn live_delegate_count(&self, row: &TaskRecord) -> u32 {
        if !crate::gathering::executor(row.executor()) {
            return u32::try_from(row.delegates.len()).expect("live delegates bounded by u32");
        }
        let mut count = 0_u32;
        for &delegate in &row.delegates {
            if let Some(child) = record(self, delegate)
                && child.application_delegate
            {
                continue;
            }
            count = count.checked_add(1).expect("live delegates bounded by u32");
        }
        count
    }

    /// Next fenced step for a due procedure, or none when it is not ready to step.
    #[must_use]
    pub fn procedure_due(&self, task: u64) -> Option<(u16, u32, u64)> {
        let record = record(self, task)?;
        if record.phase != Phase::Active(Active::Due) {
            return None;
        }
        if record.recurring().is_some() || crate::gathering::executor(record.executor()) {
            return None;
        }
        match record.executor() {
            crate::Executor::Agent { .. } | crate::Executor::Person(_) | crate::Executor::Job { .. } => None,
            crate::Executor::Procedure { connector, code } => Some((connector, code, record.attempt.checked_add(1)?)),
        }
    }

    /// Whether the due step has been handed off, even if its inbox prefix was empty.
    #[must_use]
    pub fn procedure_pending(&self, task: u64) -> bool {
        let Some(offer) = self.procedure_offer(task) else { return false };
        let Some(row) = record(self, task) else { return false };
        self.procedure_due(task).is_some() && offer.hold == row.revisions.hold
    }

    /// Inbox prefix offered to the current procedure step; rebuilt from unread rows on restart.
    #[must_use]
    pub fn procedure_offered(&self, task: u64) -> Option<u64> {
        self.procedure_offer(task)?.read
    }

    /// Fence a second submission of a step while its batch collects holdings.
    pub fn begin_procedure_holdings(&mut self, task: u64, step: u64) {
        let task = task_mut(self, task).expect("the procedure step passed its due fence");
        assert!(task.procedure_holdings != Some(step), "one holdings flight per procedure step");
        task.procedure_holdings = Some(step);
    }

    /// Clear the step's fence when its last holdings answer arrives.
    pub fn end_procedure_holdings(&mut self, task: u64, step: u64) {
        if let Some(task) = task_mut(self, task)
            && task.procedure_holdings == Some(step)
        {
            task.procedure_holdings = None;
        }
    }

    fn procedure_offer(&self, task: u64) -> Option<ProcedureOffer> {
        self.tasks.get(*self.names.get(&task)?).expect("indexed task").procedure_offered
    }

    /// Borrowed current creation ceiling; no mutable task ledger is copied
    /// into the root or retained after this call's decision.
    #[must_use]
    pub fn delegation(&self, task: u64) -> Option<crate::DelegationContext> {
        let (record, deciding, tasks_left) = self.delegation_state(task)?;
        Some(crate::DelegationContext {
            project: record.project,
            requester: record.requester,
            deciding,
            authority: record.authority.clone(),
            numbers: record.numbers,
            tasks_left: tasks_left.unwrap_or(0),
        })
    }

    /// Borrow the row and its decision standing when its allotment covers the tasks already made.
    #[must_use]
    pub fn delegation_row(&self, task: u64) -> Option<(&TaskRecord, bool, u32)> {
        let (row, deciding, tasks_left) = self.delegation_state(task)?;
        Some((row, deciding, tasks_left?))
    }

    fn delegation_state(&self, task: u64) -> Option<(&TaskRecord, bool, Option<u32>)> {
        let record = record(self, task)?;
        // A party-funded work can take the tree over this task's own allotment.
        // Keep its context for calls, but do not let it decide for delegates.
        let tasks_left = crate::context::tasks_left(record);
        let deciding = tasks_left.is_some()
            && !crate::run::ends::pending(&[], record.flags).open()
            && !crate::run::ends::kept(self, task).blocks_claims()
            && match record.phase {
                Phase::Waiting | Phase::Active(_) => match record.executor() {
                    crate::Executor::Agent { .. } => true,
                    crate::Executor::Procedure { .. } | crate::Executor::Person(_) | crate::Executor::Job { .. } => {
                        false
                    }
                },
                Phase::Closing(_) | Phase::Held { .. } | Phase::Ended(_) => false,
            };
        Some((record, deciding, tasks_left))
    }

    /// Clone one bounded current proposal for a root authority and holder decision.
    #[must_use]
    pub fn proposal(&self, proposer: u64, number: u64) -> Option<crate::Proposal> {
        crate::proposals::context(self, proposer, number)
    }

    /// Whether this exact pending proposal was made by the proposer's result.
    #[must_use]
    pub fn result_proposal(&self, proposer: u64, number: u64) -> bool {
        match record(self, proposer) {
            Some(row) => match &row.proposal {
                Some(proposal) => row.result_proposal() && proposal.number == number,
                None => false,
            },
            None => false,
        }
    }

    /// Clone one pending person-origin goal proposal for the root's authority check.
    #[must_use]
    pub fn person_proposal(&self, proposer: u64, number: u64) -> Option<crate::PersonProposal> {
        let proposal = self.person_proposals.get(&number)?;
        if proposal.proposer == proposer { Some(proposal.clone()) } else { None }
    }

    /// Clone one bounded held decision context for root's current route.
    #[must_use]
    pub fn escalation(&self, task: u64) -> Option<Box<crate::EscalationContext>> {
        crate::escalation::context(self, task)
    }

    /// The oldest inbox word or pending decision numbered past `after` (domain/tasks/messages.md, 2).
    #[must_use]
    pub fn next_waiting(&self, task: u64, after: Option<u64>) -> Option<crate::Word> {
        crate::waiting::next(self, task, after)
    }

    /// Whether the selected restoration checks completed before activation (domain/engine/restart.md).
    #[must_use]
    pub fn checked(&self) -> bool {
        self.startup == Startup::Checked
    }

    #[must_use]
    pub(crate) fn ready(&self) -> bool {
        self.startup == Startup::Ready
    }

    /// Whether an existing task has a different requester and a mutable phase;
    /// authority and funding remain the parent's and move preflight's checks.
    #[must_use]
    pub fn takeover_state(&self, number: u64, person: u64) -> bool {
        crate::moving::state(self, number, person)
    }

    /// Reclaim retired live task slots at the parent's iteration reclaim point after outputs have
    /// been routed; emits no persistence or lifecycle output.
    pub fn reclaim(&mut self) {
        self.tasks.reclaim();
    }

    /// Remove one optional content-free observation from the bounded diagnostic queue; keeping or
    /// dropping facts changes no decision, durability barrier or reply.
    pub fn pop_fact(&mut self) -> Option<Fact> {
        self.facts.pop()
    }
}

/// Apply one root-issued event to `domain` using the iteration clocks and immutable limits in
/// `env`, then advance bounded dependency/closing cascades into an uncapped output queue.
/// Reply-bearing inputs produce one terminal reply; notifications may emit no output.
/// Root checks authority, fences exact transport replay and commits saves/erases with resulting
/// effects before external replies.
pub fn step(domain: &mut Domain, env: &Env<Limits>, event: Event, out: &mut Queue<Request>) {
    step_with_charters(domain, env, event, &[], false, out);
}

/// Admit an event with the core's resolved charter bindings, in its batch order.
pub fn step_with_charters(
    domain: &mut Domain,
    env: &Env<Limits>,
    event: Event,
    bindings: &[Option<crate::CharterBinding>],
    quiet_news_due: bool,
    out: &mut Queue<Request>,
) {
    step_with_facts(domain, env, event, bindings, quiet_news_due, (HoldingAdmission::NONE, None), out);
}

/// Apply a procedure decision with its candidate card number and resolved batch charters.
pub fn step_with_procedure_card(
    domain: &mut Domain,
    env: &Env<Limits>,
    event: Event,
    bindings: &[Option<crate::CharterBinding>],
    card_number: Option<u64>,
    out: &mut Queue<Request>,
) {
    step_with_facts(domain, env, event, bindings, false, (HoldingAdmission::NONE, card_number), out);
}

/// Facts the core supplies for a connector's deferral at the tasks entrance.
#[derive(Clone, Copy, Debug)]
pub struct HoldingAdmission {
    pub subscription: Option<u64>,
    pub reads_project: bool,
}

impl HoldingAdmission {
    const NONE: Self = Self { subscription: None, reads_project: false };
}

/// Apply a connector holding event with its resolved subscription facts.
pub fn step_with_holding_admission(
    domain: &mut Domain,
    env: &Env<Limits>,
    event: Event,
    admission: HoldingAdmission,
    out: &mut Queue<Request>,
) {
    step_with_facts(domain, env, event, &[], false, (admission, None), out);
}

#[expect(clippy::too_many_lines, reason = "the closed task event vocabulary dispatches to focused handlers")]
fn step_with_facts(
    domain: &mut Domain,
    env: &Env<Limits>,
    event: Event,
    bindings: &[Option<crate::CharterBinding>],
    quiet_news_due: bool,
    (holding_admission, card_number): (HoldingAdmission, Option<u64>),
    out: &mut Queue<Request>,
) {
    let output_start = out.len();
    let was_ready = domain.ready();
    let held = crate::settings::before(domain);
    match event {
        Event::CloseProject { project } => crate::close_project::close_project(domain, project, out),
        Event::MoveToNewest { from } => crate::settings_moves::move_tasks(domain, env, from, out),
        Event::ModelsMoved { moves, moving } => crate::settings_moves::models_moved(domain, env, moves, moving, out),
        Event::Charters { newest, charters, catalogue } => {
            validate_charters(&env.limits, domain.kept, &charters, &catalogue);
            domain.newest = newest;
            domain.charters = charters;
            domain.catalogue = catalogue;
        }
        Event::Compound { reply_to, by, project, operations, period, pool_budget, period_budget } => {
            crate::compound::compound(
                domain,
                env,
                crate::compound::Compound {
                    reply_to,
                    operations,
                    context: crate::CompoundContext { by, project, period, pool_budget, period_budget },
                    closing: None,
                },
                out,
            );
        }
        Event::CloseForPerson { reply_to, task, operations, context } => {
            crate::compound::compound(
                domain,
                env,
                crate::compound::Compound { reply_to, operations, context, closing: Some(task) },
                out,
            );
        }
        Event::ResourceAccess { project, name, access } => {
            crate::holds::access(domain, env, project, name, access, out);
        }
        Event::Resource { name, hold } => crate::holds::resource(domain, &env.limits, name, hold),
        Event::Kinds { connector, kinds } => crate::holds::kinds(domain, &env.limits, connector, &kinds),
        Event::Slots { pool, slots } => crate::holds::slots(domain, env, pool, slots, out),
        Event::AllocationGone { pool, task } => crate::holds::allocation_gone(domain, env, &pool, task, out),
        Event::WakeProcedure { task } => wake_procedure(domain, env, task, out),
        Event::ProposePerson { reply_to, proposal } => {
            crate::proposals::propose_person(domain, env, reply_to, proposal, out);
        }
        Event::WithdrawPersonProposal { reply_to, proposer, proposal } => {
            crate::person_proposals::withdraw(domain, env, reply_to, proposer, proposal, out);
        }
        Event::DecidePersonProposal { reply_to, proposer, proposal, by, message, decision, revision } => {
            crate::proposals::decide_person(
                domain,
                env,
                reply_to,
                crate::proposals::ProposalDeciding { proposer, number: proposal, by, message, decision },
                revision,
                out,
            );
        }
        Event::TickRecurring { task, period } => crate::recurring::tick(domain, env, task, period, out),
        Event::RenewStanding { task, period } => crate::standing::renew(domain, env, task, period, out),
        Event::RecurringBatch { task, period, numbers } => {
            crate::recurring::make_batch(domain, env, task, period, &numbers, bindings, out);
        }
        Event::CloserBatch { task, number } => crate::closer::make(domain, env, task, number, out),
        Event::Procedure { reply_to, task, step, read, decision, reads_project } => {
            crate::procedure::stepped(
                domain,
                env,
                reply_to,
                task,
                (step, read),
                decision,
                reads_project,
                (bindings, card_number),
                out,
            );
        }
        Event::TakeWords { task, through } => crate::inbox::take_words(domain, env, task, through, out),
        Event::TakePerson { reply_to, task, person } => {
            crate::person::take(domain, env, reply_to, task, person, out);
        }
        Event::HandBackPerson { reply_to, task, person } => {
            crate::person::hand_back(domain, env, reply_to, task, person, out);
        }
        Event::AnswerPerson { reply_to, task, person, result } => {
            crate::person::answer(domain, env, reply_to, task, person, result, out);
        }
        Event::Propose { reply_to, proposal } => {
            crate::proposals::propose(domain, env, reply_to, proposal, out);
        }
        Event::DecideSettingsProposal { reply_to, decision } => {
            crate::proposals::decide_settings(domain, env, reply_to, decision, out);
        }
        Event::DecideProposal { reply_to, proposer, proposal, message, by, decision } => {
            crate::proposals::decide(
                domain,
                env,
                reply_to,
                crate::proposals::ProposalDeciding { proposer, number: proposal, by, message, decision },
                out,
            );
        }
        Event::StalledProposal { proposer, proposal, from, revision, holder } => {
            let stalled = crate::proposals::Stalled { proposer, number: proposal };
            crate::proposals::stalled(domain, env, stalled, from, revision, holder, out);
        }
        Event::WithdrawProposal { reply_to, proposer, proposal } => {
            crate::proposals::withdraw(domain, env, reply_to, proposer, proposal, out);
        }
        Event::Conclude { reply_to, by, task } => crate::gathering::conclude(domain, env, reply_to, by, task, out),
        Event::Cancel { reply_to, by, operation } => {
            crate::control::cancel(domain, env, reply_to, by, operation, out);
        }
        Event::Fail { reply_to, by, operation } => {
            crate::control::fail(domain, env, reply_to, by, operation, out);
        }
        Event::Release { reply_to, by, operation } => {
            crate::control::release(domain, env, reply_to, by, operation, out);
        }
        Event::Measure { reply_to, by, task } => {
            crate::control::measure(domain, env, reply_to, by, task, out);
        }
        Event::Amend { reply_to, by, operation, places, reads_project } => {
            crate::control::amend(
                domain,
                env,
                reply_to,
                by,
                operation,
                &places,
                reads_project,
                crate::control::AmendmentOrigin::Ordinary,
                out,
            );
        }
        Event::AmendStanding { reply_to, by, operation, places, reads_project, binding } => {
            crate::control::amend(
                domain,
                env,
                reply_to,
                by,
                operation,
                &places,
                reads_project,
                crate::control::AmendmentOrigin::Standing(binding),
                out,
            );
        }
        Event::Move { reply_to, operation, person, period, pool_budget, period_budget } => {
            let funding = crate::moving::Funding { person, period, pool_budget, period_budget };
            crate::moving::apply(domain, env, reply_to, operation, funding, out);
        }
        Event::Subscribe { reply_to, task, subscription, reads_project } => {
            crate::subscriptions::subscribe(
                domain,
                env,
                reply_to,
                task,
                subscription,
                (crate::subscriptions::Admission::Own, reads_project),
                out,
            );
        }
        Event::SubscribeTopic { reply_to, task, subscription } => {
            crate::subscriptions::subscribe(
                domain,
                env,
                reply_to,
                task,
                subscription,
                (crate::subscriptions::Admission::Topic, false),
                out,
            );
        }
        Event::Unsubscribe { reply_to, task, subscription } => {
            crate::subscriptions::unsubscribe(domain, env, reply_to, task, subscription, out);
        }
        Event::ReadingLost { project, parties } => crate::subscriptions::reading_lost(domain, project, &parties, out),
        Event::Notice { task, word } => {
            if let crate::MessageKind::Cadence { turn } = word.kind {
                crate::cadence::notice(domain, env, task, turn, word, out);
            } else {
                crate::subscriptions::notice(domain, env, task, word, out);
            }
        }
        Event::Introduce { reply_to, by, left, right } => {
            crate::refs::introduce(domain, env, reply_to, by, left, right, out);
        }
        Event::RememberStub { stub } => crate::closing::remember_stub(domain, stub, out),
        Event::InspectEscalations { reply_to, project } => {
            let result = crate::escalation::project_contexts(domain, &env.limits, project);
            out.push(Request::EscalationsInspected { reply_to, result });
            return;
        }
        Event::RecheckEscalations { reply_to, project } => {
            let result = match crate::escalation::project_contexts(domain, &env.limits, project) {
                Ok(contexts) => {
                    for context in contexts {
                        out.push(Request::EscalationNeeded { context: Box::new(context) });
                    }
                    Ok(())
                }
                Err(refusal) => Err(refusal),
            };
            out.push(Request::EscalationsRechecked { reply_to, result });
            return;
        }
        Event::RoutedEscalation { task, revision, holder, entry } => {
            crate::escalation::routed(domain, env, task, revision, holder, entry, out);
        }
        Event::DecideEscalation { reply_to, task, revision, by, entry, decision } => {
            crate::escalation::decide(
                domain,
                env,
                reply_to,
                crate::escalation::Deciding { number: task, revision, by, entry, decision },
                out,
            );
        }
        Event::PeriodNext { project, period, next } => crate::periods::observe(domain, project, period, next, out),
        Event::OpenPeriod { reply_to, project, period, budget } => {
            crate::funders::open(domain, env, reply_to, project, period, budget, out);
        }
        Event::CarvePool { reply_to, project, person, period, budget } => {
            let carving = crate::funders::Carving { period, budget };
            crate::funders::carve(domain, env, reply_to, project, person, carving, out);
        }
        Event::ResizePool { reply_to, project, person, period, budget } => {
            crate::funders::resize_pool(domain, reply_to, project, person, period, budget, out);
        }
        Event::ResizePeriod { reply_to, project, period, budget } => {
            crate::funders::resize_period(domain, reply_to, project, period, budget, out);
        }
        Event::Make { reply_to, creator, maker, batch, places, reads_project } => {
            let owner = reply_to.into_token();
            make(
                domain,
                env,
                ReplyTo::new(owner),
                creator,
                MakeOrigin::Ordinary(maker),
                batch,
                &places,
                reads_project,
                bindings,
                out,
            );
            domain.unpin_reports(owner);
        }
        Event::MakeCard(act) => {
            let result = crate::cards::make(domain, env, act, out);
            out.push(Request::Card(result));
        }
        Event::MakeApplicationDelegate { reply_to, task, batch, reads_project } => {
            let owner = reply_to.into_token();
            make(
                domain,
                env,
                ReplyTo::new(owner),
                Party::Task(task),
                MakeOrigin::ApplicationDelegate,
                batch,
                &[],
                reads_project,
                bindings,
                out,
            );
            domain.unpin_reports(owner);
        }
        Event::MakeResultFollowups { reply_to, proposer, proposal, batch, reads_project } => {
            let owner = reply_to.into_token();
            make_result_followups(
                domain,
                env,
                ReplyTo::new(owner),
                proposer,
                proposal,
                batch,
                reads_project,
                bindings,
                out,
            );
            domain.unpin_reports(owner);
        }
        Event::Defer {
            reply_to,
            project,
            task,
            attempt,
            asker,
            question,
            until,
            words,
            at,
            bound,
            subscription,
            reads_project,
        } => {
            let act = crate::deferrals::Act {
                project,
                task,
                attempt,
                asker,
                question,
                until,
                words,
                at,
                bound,
                subscription,
                reads_project,
            };
            crate::deferrals::defer(domain, env, reply_to, act, out);
        }
        Event::Message { reply_to, project, operation } => {
            crate::inbox::message(domain, env, reply_to, project, operation, false, out);
        }
        Event::PersonQuestion { reply_to, project, task, person, word } => {
            crate::questions::person_question(domain, env, reply_to, (project, person), task, word, out);
        }
        Event::RecheckQuestionLinks { asker } => {
            crate::questions::holdings::escalation::recheck(domain, asker, env.wall);
        }
        Event::PassQuestion { asker, question, offer } => {
            crate::questions::pass(domain, env, asker, question, offer, out);
        }
        Event::AnswerOfferedQuestion { reply_to, project, asker, word } => {
            crate::questions::offered_answer(domain, env, reply_to, project, asker, word, out);
        }
        Event::PersonQuestionAnswer { reply_to, project, asked, person, question, word, notice } => {
            crate::questions::person_answer(
                domain,
                env,
                reply_to,
                crate::questions::Answering { project, recipient: asked, person, question, word, notice },
                out,
            );
        }
        Event::ApplicationQuestionAnswer { reply_to, project, asked, question, operation } => {
            crate::questions::application_answer(domain, env, reply_to, project, (asked, question), operation, out);
        }
        Event::Talk { reply_to, project, operation } => {
            crate::inbox::talk(domain, env, reply_to, project, operation, out);
        }
        Event::Leave { reply_to, project, task, party, maintainer } => {
            crate::inbox::leave(domain, env, reply_to, project, (task, party, maintainer), out);
        }
        Event::AuthorizedMessage { reply_to, project, operation } => {
            crate::inbox::message(domain, env, reply_to, project, operation, true, out);
        }
        Event::DelegateResult { task, word, wake } => {
            crate::inbox::delegate_result(domain, env, task, word, wake, out);
            crate::recurring::after_delegate(domain, env, task, out);
            crate::gathering::settle(domain, env, task, out);
        }
        Event::Prepare { reply_to, task } => crate::run::prepare(domain, env, reply_to, task, out),
        Event::Claim {
            reply_to,
            task,
            attempt,
            resumed,
            fresh,
            budget,
            account,
            writes,
            reasons,
            offered,
            session_end,
            sources,
        } => {
            crate::run::claim(
                domain,
                env,
                reply_to,
                crate::run::Claiming {
                    number: task,
                    attempt,
                    resumed,
                    fresh,
                    budget,
                    account,
                    writes,
                    reasons,
                    offered,
                    session_end,
                    sources,
                },
                out,
            );
        }
        Event::RunGuides { task, attempt, guides } => crate::attempts::report(domain, env, task, attempt, guides, out),
        Event::ReadAfresh { resource } => crate::writers::read_afresh(domain, env, &resource, out),
        Event::ChargeEffect { funder, maximum } => crate::funders::charge_effect(domain, env, funder, maximum, out),
        Event::EffectInFlight { reply_to, task, resource, entry } => {
            crate::writers::effect_in_flight(domain, env, reply_to, task, resource, entry, out);
        }
        Event::EffectSettled { resource, entry, task } => {
            crate::writers::effect_settled(domain, env, &resource, entry, task, out);
        }
        Event::RecordWords { reply_to, task, messages } => {
            crate::words::record(domain, env, reply_to, task, &messages, out);
        }
        Event::Turn {
            reply_to,
            task,
            attempt,
            turn,
            read,
            refused,
            offered,
            outstanding,
            holding_offers,
            cumulative,
        } => {
            crate::admission::turn(
                domain,
                env,
                reply_to,
                crate::admission::Turned {
                    number: task,
                    attempt,
                    turn,
                    read,
                    refusals: refused,
                    offered,
                    outstanding,
                    holding_offers,
                    cumulative,
                },
                out,
            );
        }
        Event::NowWritten { task, attempt, line } => {
            crate::activity::now_written(domain, env, task, attempt, &line, out);
        }
        Event::Started { task, attempt } => crate::run::started(domain, env, task, attempt, out),
        Event::Refusals { task, attempt, refused, offered } => {
            crate::admission::answer_refusals(domain, env, task, attempt, &refused, offered, out);
        }
        Event::Activation { reply_to, task, attempt, end, stopped, saved, cause, reads_project } => match cause {
            crate::Cause::Priced { cumulative } => {
                crate::admission::activation(
                    domain,
                    env,
                    reply_to,
                    crate::run::Ended { number: task, attempt, end, stopped, saved, park: false, quiet_news_due },
                    cumulative,
                    reads_project,
                    bindings,
                    out,
                );
            }
            crate::Cause::Parked { cumulative } => {
                let ended = crate::run::Ended {
                    number: task,
                    attempt,
                    end: crate::End::Parked,
                    stopped,
                    saved,
                    park: true,
                    quiet_news_due: false,
                };
                match cumulative {
                    Some(cumulative) => {
                        crate::admission::activation(domain, env, reply_to, ended, cumulative, false, &[], out);
                    }
                    None => crate::run::activation(domain, env, reply_to, ended, out),
                }
            }
            crate::Cause::Unpriced => match end {
                crate::End::FinishedWithFollowups { .. } => {
                    let job = match record(domain, task) {
                        Some(row) => crate::batch::matches_job(row.executor()),
                        None => false,
                    };
                    if job {
                        crate::run::activation(
                            domain,
                            env,
                            reply_to,
                            crate::run::Ended {
                                number: task,
                                attempt,
                                end,
                                stopped,
                                saved,
                                park: false,
                                quiet_news_due,
                            },
                            out,
                        );
                    } else {
                        refused(reply_to, Some(task), Refusal::Contract, out);
                    }
                }
                crate::End::Finished { .. }
                | crate::End::Exceeded(_)
                | crate::End::Parked
                | crate::End::Failed(_)
                | crate::End::FailedWithReason { .. }
                | crate::End::Refused
                | crate::End::RefusedWithReason { .. }
                | crate::End::Suspended(_)
                | crate::End::Recheck => {
                    crate::run::activation(
                        domain,
                        env,
                        reply_to,
                        crate::run::Ended { number: task, attempt, end, stopped, saved, park: false, quiet_news_due },
                        out,
                    );
                }
            },
        },
        Event::PreparationWaiting { task } => crate::run::preparation_waiting(domain, env, task, out),
        Event::PreparationPaused { task, reason } => crate::run::preparation_paused(domain, env, task, &reason, out),
        Event::PreparationCounted { task, class, reason } => {
            crate::run::preparation_counted(domain, env, task, class, &reason, out);
        }
        Event::Place { reply_to, hold } => crate::placed::place(domain, env, reply_to, hold, out),
        Event::Lift { reply_to, by, hold, revision, with_tasks } => crate::placed::lift(
            domain,
            env,
            reply_to,
            crate::placed::Lift { by, number: hold, revision, with_tasks },
            out,
        ),
        Event::ReleaseBudgetHolds => crate::control::release_budget_holds(domain, env, out),
        Event::HoldTask { task, why } => crate::run::hold(domain, env, task, why, out),
        Event::HoldFrom { task, why, source } => crate::run::hold_from(domain, env, task, why, Some(source), out),
        Event::EffectsSettled { task } => crate::closing::effects_settled(domain, env, task, out),
        Event::IdleBound { task, resource, bound } => {
            crate::holds::idle_bound(domain, env, task, &resource, bound, out);
        }
        Event::Retained { task, root, holding } => crate::holds::retained(domain, env, task, root, &holding, out),
        Event::Settled { task } => crate::closing::settled(domain, env, task, out),
        Event::QuestionOwedNotice { task, message } => crate::questions::owed(domain, env, task, message, out),
        Event::RecheckStuck => crate::stuck::review(domain, env, out),
        Event::Hold { connector, task, subject, generation, line, wakes } => {
            crate::connector_holdings::start(domain, env, task, connector, subject, generation, line, wakes, out);
        }
        Event::Settle { connector, task, subject, generation } => {
            crate::connector_holdings::settle(domain, env, task, connector, &subject, generation, out);
        }
        Event::DeferHolding { connector, task, subject, generation, attempt, until, words } => {
            crate::connector_holdings::defer(
                domain,
                env,
                crate::connector_holdings::Defer { connector, task, subject, generation, attempt, until, words },
                holding_admission,
                out,
            );
        }
        Event::DeferSubject { reply_to, task, subject, attempt, until, words, message } => {
            crate::connector_holdings::defer_subject(
                domain,
                env,
                reply_to,
                crate::connector_holdings::DeferSubject { task, subject, attempt, until, words, message },
                holding_admission,
                out,
            );
        }
        Event::HoldingEntries { task, entries } => {
            crate::questions::holdings::numbered(domain, env, task, &entries, out);
        }
        Event::NothingAwaitedNotice { task, message } => {
            crate::run::nothing_awaited_notice(domain, env, task, message, out);
        }
        Event::QuestionEndedNotice { task, notices } => crate::questions::ended(domain, env, task, &notices, out),
        Event::CancelQuestion { reply_to, task, question } => {
            crate::questions::cancel(domain, env, reply_to, task, question, out);
        }
        Event::PersonStallNotice { task, message, offer } => {
            crate::person::stalled(domain, env, task, message, offer, out);
        }
        Event::RearmPersonStall { task, may_pass } => crate::person::rearm(domain, env, task, may_pass),
        Event::MetNotice { task, dependency, removed, by, message } => {
            crate::wake::met(domain, env, task, (dependency, removed), by, message, out);
        }
        Event::Restore { record } => crate::stored::restore(domain, env, record, out),
        Event::Check => crate::stored::check(domain, env, out),
        Event::Restored => {
            let replay = domain.checked();
            if replay {
                crate::questions::holdings::restore_heard(domain, env);
            }
            crate::stored::restored(domain, env, out);
            if replay && domain.ready() {
                crate::proposals::rearm_all(domain, env);
                crate::escalation::rearm_all(domain, env);
                crate::decision_holdings::restored(domain, env, out);
                crate::stuck::restored(domain, &env.limits);
            }
        }
    }
    if domain.ready() {
        crate::holds::expire(domain, env, out);
        crate::questions::closing::apply(domain, env, out);
        crate::closing::progress(domain, env, out);
    }
    crate::questions::flush(domain, env, output_start, out);
    crate::questions::holdings::pace::refresh(domain, env);
    crate::settings::released(domain, held, out);
    crate::stuck::request_review(domain, out);
    crate::work_moves::terminals(domain, was_ready, output_start, out);
    crate::holds::flush_moves(domain, was_ready, output_start, out);
    crate::delegate_moves::flush(domain, was_ready, output_start, out);
}

/// The deadline that admission and wait records use, including time spent suspended.
#[must_use]
pub fn deadline(record: &TaskRecord, wall: Wall) -> Option<Wall> {
    moved_deadline(record, record.authority.budget.deadline, wall)
}

pub(crate) fn moved_deadline(record: &TaskRecord, deadline: Option<Wall>, wall: Wall) -> Option<Wall> {
    let deadline = deadline?;
    let Some(run) = record.run() else { return Some(deadline) };
    let age = match run.suspension {
        Some(suspension) => wall.as_nanos().saturating_sub(suspension.since.as_nanos()),
        None => 0,
    };
    Some(Wall::from_nanos(deadline.as_nanos().saturating_add(run.suspended).saturating_add(age)))
}

/// Expire at most one due retry deadline using `env.now` after successful restoration, then advance
/// bounded closing/readiness cascades into an uncapped output queue. The caller drives later
/// iterations while due; wall correction does not reproject an already armed deadline.
pub fn fire(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let output_start = out.len();
    if !domain.ready() {
        return;
    }
    let held = crate::settings::before(domain);
    crate::proposals::fire(domain, env, out);
    crate::escalation::fire(domain, env, out);
    crate::questions::holdings::pace::fire(domain, env, out);
    crate::grace::fire(domain, env, out);
    crate::subscriptions::timer_due(domain, env, out);
    crate::cadence::fire(domain, env, out);
    crate::wake::fire(domain, env, out);
    crate::holds::expire(domain, env, out);
    if let Some(number) = domain.alarms.expire(env.now)
        && let Some(row) = record(domain, number)
    {
        let question = crate::run::ends::own_question(row);
        let task = task_mut(domain, number).expect("expiry names a live task");
        match task.record.phase {
            Phase::Active(Active::Due | Active::Idle) if crate::person::deadline(task).is_some() => {
                out.push(Request::PersonStallDue { task: number });
            }
            Phase::Active(Active::Due) if task.record.suspension().is_some() => {
                task.alarm = None;
                activate(domain, number, out);
            }
            Phase::Active(Active::BackingOff { .. }) => {
                task.record.phase = crate::run::ends::for_question(&task.record, question)
                    .amended(task.record.executor(), Phase::Active(Active::Due));
                let due = task.record.phase == Phase::Active(Active::Due);
                publish(domain, env, number, out);
                if due {
                    activate(domain, number, out);
                }
            }
            Phase::Waiting
            | Phase::Active(
                Active::Idle | Active::Due | Active::Preparing | Active::Claimed { .. } | Active::Running { .. },
            )
            | Phase::Closing(_)
            | Phase::Held { .. }
            | Phase::Ended(_) => {}
        }
    }
    crate::questions::closing::apply(domain, env, out);
    crate::closing::progress(domain, env, out);
    crate::questions::flush(domain, env, output_start, out);
    crate::questions::holdings::pace::refresh(domain, env);
    crate::settings::released(domain, held, out);
    crate::stuck::request_review(domain, out);
    crate::work_moves::terminals(domain, true, output_start, out);
    crate::holds::flush_moves(domain, true, output_start, out);
    crate::delegate_moves::flush(domain, true, output_start, out);
}

/// Changed connector facts wake an idle procedure or survive its pending step.
pub(crate) fn wake_procedure(domain: &mut Domain, env: &Env<Limits>, task: u64, out: &mut Queue<Request>) {
    let Some(row) = record(domain, task) else { return };
    if crate::gathering::executor(row.executor()) {
        return;
    }
    match row.executor() {
        crate::Executor::Procedure { .. } => {}
        crate::Executor::Agent { .. } | crate::Executor::Person(_) | crate::Executor::Job { .. } => return,
    }
    let wake = row.phase == Phase::Active(Active::Idle);
    if row.phase == Phase::Active(Active::Due) {
        task_mut(domain, task).expect("live procedure").procedure_woken = true;
    }
    if wake {
        let row = &mut task_mut(domain, task).expect("live procedure").record;
        row.due_reason = crate::Why::Changed;
        row.phase = Phase::Active(Active::Due);
        publish(domain, env, task, out);
        activate(domain, task, out);
    }
}

pub(crate) fn record(domain: &Domain, number: u64) -> Option<&TaskRecord> {
    Some(&domain.tasks.get(*domain.names.get(&number)?).expect("name indexes live task").record)
}

pub(crate) fn task_mut(domain: &mut Domain, number: u64) -> Option<&mut Task> {
    let id = *domain.names.get(&number)?;
    Some(domain.tasks.get_mut(id).expect("name indexes live task"))
}

pub(crate) fn snapshot(domain: &Domain, capacity: u32) -> List<u64> {
    let mut numbers = List::with_capacity(capacity);
    for (number, _) in &domain.names {
        numbers.push(*number).expect("one snapshot entry per live name");
    }
    numbers
}

pub(crate) fn fact(domain: &mut Domain, observation: Fact) {
    if domain.facts.try_push(observation).is_err() {
        domain.lost = domain.lost.saturating_add(1);
    }
}

pub(crate) fn refused(to: ReplyTo, task: Option<u64>, why: Refusal, out: &mut Queue<Request>) {
    out.push(Request::Refused {
        reply_to: to,
        problem: Problem { task, why, blocked_by: None, recipe: None, capacity: None, deferral: None },
    });
}

pub(crate) fn entrance(domain: &Domain, to: ReplyTo, number: u64) -> Result<ReplyTo, (ReplyTo, Refusal)> {
    if !domain.ready() {
        return Err((to, Refusal::NotReady));
    }
    if !domain.names.contains_key(&number) {
        return Err((to, Refusal::Unknown));
    }
    Ok(to)
}

pub(crate) fn activate(domain: &Domain, number: u64, out: &mut Queue<Request>) {
    if let Some(context) = domain.run_context(number) {
        out.push(Request::Activate { context });
    }
}

impl Domain {
    /// Fence the inbox at the procedure's hand-off (domain/tasks/lifecycle.md, 3).
    pub fn offer_procedure(&mut self, context: &crate::RunContext) {
        assert!(self.procedure_due(context.task).is_some(), "only a due procedure can be offered");
        let task = task_mut(self, context.task).expect("offered procedure is live");
        let read = match context.inbox.last() {
            Some(word) => Some(word.number),
            None => None,
        };
        task.procedure_offered = Some(ProcedureOffer { read, hold: task.record.revisions.hold });
        task.procedure_woken = false;
    }

    /// The newest word a run of this task reads: its own inbox's and the proposals and
    /// escalations waiting on it, which never enter that inbox. A preparation's context
    /// carries it as `last_message`, and stays current while it is unchanged.
    #[must_use]
    pub fn run_message(&self, number: u64) -> Option<u64> {
        let task = record(self, number)?;
        let mut last = task.last_message;
        for word in &task.inbox {
            last = last.max(word.number);
        }
        for word in crate::decision_holdings::project(self, number, false) {
            last = last.max(word.number);
        }
        for word in crate::questions::waiting_for(self, number) {
            last = last.max(word.number);
        }
        for holding in task.connector_holdings() {
            last = last.max(holding.entry.unwrap_or(0)).max(holding.state.reminder.unwrap_or(0));
            if let Some(deferral) = &holding.state.deferral {
                last = last.max(deferral.met.unwrap_or(0));
            }
        }
        Some(last)
    }

    /// Whether this maximum can be recorded and eventually posted to the period.
    /// Funding permission is a separate check, including when there is no spend enforcement.
    #[must_use]
    pub fn effect_charge_fits(&self, funder: crate::Funder, maximum: u64) -> bool {
        if maximum == 0 {
            return true;
        }
        match funder {
            crate::Funder::Task(number) => crate::funders::representable(self, number, maximum),
            crate::Funder::Pool { project, period, .. }
            | crate::Funder::Period { project, period }
            | crate::Funder::Recurring { project, period, .. } => {
                crate::funders::period_charge_fits(self, crate::funders::Period { project, period }, maximum)
            }
        }
    }

    /// Financial numbers a run can claim (jig/docs/design/domain/tasks/lifecycle-endings.md, 3).
    /// Before a run, a closer funded by this task yields its unused reservation on claim;
    /// this projects that release and returns `None` if the balance cannot be read.
    /// A closer funded elsewhere does not change the task's numbers.
    #[must_use]
    pub fn claim_numbers(&self, number: u64) -> Option<crate::Numbers> {
        crate::closer::claim_numbers(self, number)
    }
}

fn task_fact(row: &TaskRecord) -> jig_domain_contract::settings::Task {
    jig_domain_contract::settings::Task {
        number: row.number,
        project: row.project,
        requester: row.requester,
        label: row.label,
        phase: row.phase.clone(),
        executor: row.executor(),
    }
}

fn milestone(
    domain: &mut Domain,
    env: &Env<Limits>,
    number: u64,
    sources: Option<crate::ClaimSources>,
    out: &mut Queue<Request>,
) {
    let row = record(domain, number).expect("milestone task live");
    let starts_kept = domain.starts_kept(row.executor());
    let actor = if let Phase::Held { why, .. } = row.phase { crate::timeline::hold_actor(domain, why) } else { None };
    let task = task_mut(domain, number).expect("milestone task is live");
    if task.observed_phase.as_ref() == Some(&task.record.phase) {
        return;
    }
    let public_hold = match (&task.observed_phase, &task.record.phase) {
        (Some(Phase::Held { why: previous, .. }), Phase::Held { why, .. }) if previous == why => None,
        (_, Phase::Held { why, .. }) => Some(*why),
        (_, Phase::Waiting | Phase::Active(_) | Phase::Closing(_) | Phase::Ended(_)) => None,
    };
    if let Some(why) = public_hold {
        crate::timeline::own(&mut task.record, env.wall, crate::timeline::TimelineKind::Held { actor, why }, out);
    }
    let initial = task.observed_phase.is_none();
    task.record.held_since = match (&task.observed_phase, &task.record.phase) {
        (Some(Phase::Held { why: previous, .. }), Phase::Held { why, .. }) if previous == why => {
            Some(task.record.held_since.unwrap_or(task.record.phase_since))
        }
        (_, Phase::Held { .. }) => Some(env.wall),
        (_, Phase::Waiting | Phase::Active(_) | Phase::Closing(_) | Phase::Ended(_)) => None,
    };
    task.record.phase_since = env.wall;
    let previous_held = match &task.observed_phase {
        Some(Phase::Held { .. }) => true,
        Some(Phase::Waiting | Phase::Active(_) | Phase::Closing(_) | Phase::Ended(_)) | None => false,
    };
    if !initial && task.record.phase == Phase::Waiting && !previous_held {
        task.record.due_reason = crate::Why::Ready;
    }
    if task.record.phase == Phase::Active(Active::Due) {
        task.record.due_reason = match task.observed_phase.as_ref() {
            Some(Phase::Held { .. } | Phase::Waiting) if task.record.due_reason == crate::Why::Measured => {
                crate::Why::Measured
            }
            Some(Phase::Waiting)
                if task.record.due_reason == crate::Why::Made
                    && (task.record.dependencies.is_empty() || starts_kept) =>
            {
                crate::Why::Made
            }
            Some(Phase::Waiting) if task.record.due_reason != crate::Why::Released => crate::Why::Ready,
            Some(Phase::Held { .. }) => crate::Why::Released,
            Some(Phase::Active(Active::BackingOff { .. })) => crate::Why::Retry { tries: task.record.tries() },
            Some(
                Phase::Waiting
                | Phase::Closing(_)
                | Phase::Ended(_)
                | Phase::Active(
                    Active::Idle | Active::Due | Active::Preparing | Active::Claimed { .. } | Active::Running { .. },
                ),
            )
            | None => task.record.due_reason,
        };
    }
    task.record.milestone = task.record.milestone.checked_add(1).expect("task history position fits");
    task.observed_phase = Some(task.record.phase.clone());
    let position = task.record.milestone;
    let held = match task.record.phase {
        Phase::Held { .. } => true,
        Phase::Waiting | Phase::Active(_) | Phase::Closing(_) | Phase::Ended(_) => false,
    };
    if held {
        task.record.hold = position;
    }
    if initial || held {
        crate::activity::append(&mut task.record, env.wall, crate::Line::Milestone { position }, out);
    }
    if let Phase::Held { was, why, source } = &task.record.phase {
        out.push(Request::Save {
            record: Stored::Hold(crate::HoldRow {
                task: number,
                position,
                held: crate::Held { was: was.clone(), why: *why, source: source.clone() },
                at: env.wall,
            }),
        });
    }
    crate::attempts::changed(&mut task.record, env.wall, sources, out);
}

pub(crate) fn publish(domain: &mut Domain, env: &Env<Limits>, number: u64, out: &mut Queue<Request>) {
    publish_claim(domain, env, number, None, out);
}

pub(crate) fn publish_claim(
    domain: &mut Domain,
    env: &Env<Limits>,
    number: u64,
    sources: Option<crate::ClaimSources>,
    out: &mut Queue<Request>,
) {
    crate::questions::published(domain, number);
    crate::placed::enforce(&mut task_mut(domain, number).expect("published task live").record);
    crate::room::refresh(domain, number);
    crate::settings::publish(domain, number);
    crate::waits::refresh(domain, number);
    crate::proposals::withdraw_on_close(domain, env, number, out);
    crate::inbox::keep_refusals(domain, number, &[]);
    let task = task_mut(domain, number).expect("published task is live");
    let phase = &task.record.phase;
    let (released, closing) = match &task.observed_phase {
        Some(before) => (
            crate::context::released(before, phase),
            crate::context::closing(before).is_none() && crate::context::closing(phase).is_some(),
        ),
        None => (false, false),
    };
    let source_changed = match &task.record.phase {
        Phase::Held { source, .. } => match &task.observed_phase {
            Some(Phase::Held { source: previous, .. }) => source != previous,
            Some(Phase::Waiting | Phase::Active(_) | Phase::Closing(_) | Phase::Ended(_)) | None => false,
        },
        Phase::Waiting | Phase::Active(_) | Phase::Closing(_) | Phase::Ended(_) => false,
    };
    if closing {
        domain.cadences.cancel(number);
    }
    milestone(domain, env, number, sources, out);
    let question = crate::run::ends::question_at(domain, number);
    let task = task_mut(domain, number).expect("published task is live");
    crate::person::waiting(&mut task.record, env);
    let held = match task.record.phase {
        Phase::Held { why, .. } => Some(why),
        Phase::Waiting | Phase::Active(_) | Phase::Closing(_) | Phase::Ended(_) => None,
    };
    let became_held = held.is_some() && (task.observed_hold != held || source_changed);
    let held_placement_moved = match &task.published {
        Some(before) => held.is_some() && before.placed != task.record.placed,
        None => false,
    };
    let unavailable = crate::run::ends::for_question(&task.record, question).blocks_claims()
        || match task.record.phase {
            Phase::Held { .. } | Phase::Closing(_) | Phase::Ended(_) => true,
            Phase::Waiting | Phase::Active(_) => false,
        };
    if became_held {
        task.record.revisions.hold = task.record.revisions.hold.checked_add(1).expect("hold revision room");
        task.record.escalation = crate::Escalation::Unheld { revision: task.record.revisions.hold };
    }
    task.observed_hold = held;
    let escalation = crate::escalation::begin(&mut task.record);
    schedule_alarm(domain, env, number);
    save_live(domain, env, number, out);
    if released {
        notice(domain, number, Notice::Released, out);
    }
    if closing {
        notice(domain, number, Notice::Closing, out);
    }
    if became_held || held_placement_moved {
        notice(domain, number, Notice::Held, out);
    }
    crate::grace::schedule(domain, env, number);
    crate::escalation::schedule(domain, env, number);
    if escalation {
        out.push(Request::EscalationNeeded {
            context: crate::escalation::context(domain, number).expect("new held person context"),
        });
    }
    if became_held {
        let revision = record(domain, number).expect("held task").revisions.hold;
        crate::subscriptions::notify_state(domain, number, crate::NoticeState::Held { revision }, &[], out);
    }
    if unavailable {
        crate::decision_holdings::unavailable(domain, number, out);
    }
}

pub(crate) fn schedule_alarm(domain: &mut Domain, env: &Env<Limits>, number: u64) {
    let task = task_mut(domain, number).expect("scheduled task is live");
    let person_deadline = crate::person::deadline(task);
    let until = match task.record.phase {
        Phase::Active(Active::Due | Active::Idle) if person_deadline.is_some() => person_deadline,
        Phase::Active(Active::Due) => match task.record.suspension() {
            Some(suspension) if suspension.until > env.wall => Some(suspension.until),
            Some(_) | None => None,
        },
        Phase::Active(Active::BackingOff { until }) => Some(until),
        Phase::Waiting
        | Phase::Active(Active::Idle | Active::Preparing | Active::Claimed { .. } | Active::Running { .. })
        | Phase::Closing(_)
        | Phase::Held { .. }
        | Phase::Ended(_) => None,
    };
    let alarm = match until {
        Some(until) => match task.alarm {
            Some(old) if old.until == until => Some(old),
            Some(_) | None => Some(Alarm {
                until,
                due: env.now.saturating_add(skein_lib::Duration::from_nanos(
                    until.as_nanos().saturating_sub(env.wall.as_nanos()),
                )),
            }),
        },
        None => None,
    };
    task.alarm = alarm;
    match alarm {
        Some(alarm) => {
            let armed = domain.alarms.arm(number, alarm.due);
            assert!(armed.is_ok(), "one alarm per live task");
        }
        None => {
            domain.alarms.cancel(number);
        }
    }
}

pub(crate) fn save_live(domain: &mut Domain, env: &Env<Limits>, number: u64, out: &mut Queue<Request>) {
    crate::timeline::prune(&mut task_mut(domain, number).expect("published task live").record);
    crate::decision_holdings::published(domain, env, number);
    crate::questions::index(domain, number);
    crate::questions::holdings::pace::published(domain, number);
    crate::stuck::refresh(domain, number);
    let id = *domain.names.get(&number).expect("published task is named");
    let task = domain.tasks.get_mut(id).expect("published task is live");
    crate::holds::observe_move(&mut domain.holder_changes, task);
    if let Some(changes) = &mut domain.work_changes {
        crate::work_moves::saved(changes, task.published.as_deref(), &task.record);
    }
    let moved = crate::delegate_moves::moved_requester(task);
    save_cold(task, out);
    crate::account_holds::changed(task, out);
    crate::changed::observe(task, env.wall);
    out.push(Request::Save { record: Stored::Live(Box::new(task.record.clone())) });
    if let Some(requester) = moved {
        crate::delegate_moves::remember(domain, requester);
    }
}

/// Compare before observe replaces the last published record (protocol/store/parts.md, 2).
pub(crate) fn save_cold(task: &Task, out: &mut Queue<Request>) {
    let changed = match task.published.as_deref() {
        None => true,
        Some(previous) => {
            previous.spec != task.record.spec
                || previous.contract != task.record.contract
                || previous.authority != task.record.authority
                || previous.instructions() != task.record.instructions()
        }
    };
    if changed {
        out.push(Request::Save { record: task.record.live_cold() });
    }
}

impl Domain {
    /// Record the deployment's authorship of an admitted standing creation.
    pub fn record_standing_made(&mut self, wall: Wall, number: u64, name: Option<Box<[u8]>>, out: &mut Queue<Request>) {
        let project = record(self, number).expect("admitted standing creation").project;
        crate::control::history(self, number, wall, Party::Deployment { project }, crate::Change::Made, &[], out);
        let task = task_mut(self, number).expect("admitted standing creation");
        task.record.name = name;
        crate::changed::observe(task, wall);
        out.push(Request::Save { record: Stored::Live(Box::new(task.record.clone())) });
    }
}

#[expect(clippy::too_many_arguments, reason = "make keeps its creator and the party behind delegation separate")]
pub(crate) fn make(
    domain: &mut Domain,
    env: &Env<Limits>,
    to: ReplyTo,
    creator: Party,
    origin: MakeOrigin,
    batch: Box<[New]>,
    places: &[crate::DependencyPlace],
    reads_project: bool,
    bindings: &[Option<crate::CharterBinding>],
    out: &mut Queue<Request>,
) {
    if let Err(problem) =
        domain.check_make_with_charters(&env.limits, creator, origin, &batch, places, reads_project, bindings)
    {
        return crate::capacity::refused(domain, env, to, problem, out);
    }
    let numbers = make_admitted(domain, env, creator, origin, batch, bindings, out);
    if let Some(person) = origin.party() {
        for &number in &numbers {
            crate::control::history(domain, number, env.wall, Party::Person(person), crate::Change::Made, &[], out);
            publish(domain, env, number, out);
        }
    }
    for row in places {
        if row.status == crate::Status::Done {
            crate::closing::remember_stub(
                domain,
                crate::Stub { task: row.number, phase: row.status, result: skein_lib::Token::new(row.number) },
                out,
            );
        }
    }
    out.push(Request::Made { reply_to: to, tasks: numbers });
}

#[expect(
    clippy::too_many_arguments,
    reason = "result follow-ups carry the proposal fence and the core's current reading judgment"
)]
fn make_result_followups(
    domain: &mut Domain,
    env: &Env<Limits>,
    to: ReplyTo,
    proposer: u64,
    proposal: u64,
    batch: Box<[New]>,
    reads_project: bool,
    bindings: &[Option<crate::CharterBinding>],
    out: &mut Queue<Request>,
) {
    if !domain.ready() {
        return refused(to, Some(proposer), Refusal::NotReady, out);
    }
    if let Err(problem) = crate::batch::check_result_followups(
        domain,
        &env.limits,
        Party::Task(proposer),
        proposal,
        &batch,
        reads_project,
        bindings,
    ) {
        return crate::capacity::refused(domain, env, to, problem, out);
    }
    remember_result_followups(domain, &env.limits, proposer, &batch);
    let numbers = make_admitted(domain, env, Party::Task(proposer), MakeOrigin::Ordinary(None), batch, bindings, out);
    out.push(Request::Made { reply_to: to, tasks: numbers });
}

/// Retain the exact preflighted result batch before construction publishes its creator.
pub(crate) fn remember_result_followups(domain: &mut Domain, limits: &Limits, number: u64, batch: &[New]) {
    let mut identities = List::with_capacity(limits.batch);
    for member in batch {
        identities.push(member.number).expect("admitted result batch");
    }
    let row = &mut task_mut(domain, number).expect("admitted result creator").record;
    let agent = row.agent_mut().expect("result follow-ups admit an agent");
    assert!(agent.result_followups.is_empty(), "one admitted result batch");
    agent.result_followups = identities.into_boxed();
}

/// Construct a whole batch after its entrance and funding were preflighted in this decision.
#[expect(clippy::too_many_lines, reason = "one whole admitted batch constructs every durable member")]
pub(crate) fn make_admitted(
    domain: &mut Domain,
    env: &Env<Limits>,
    creator: Party,
    origin: MakeOrigin,
    batch: Box<[New]>,
    bindings: &[Option<crate::CharterBinding>],
    out: &mut Queue<Request>,
) -> Box<[u64]> {
    if let Some(row) = crate::closer::with_work(domain, &env.limits, creator, &batch, env.wall)
        .expect("closer's dependency projection admitted")
    {
        let number = row.number;
        task_mut(domain, number).expect("live closer").record = row;
        publish(domain, env, number, out);
    }
    crate::funders::reserve(domain, env, &batch, out);
    let parent = match creator {
        Party::Task(number) => Some(number),
        Party::Person(_) | Party::Deployment { .. } => None,
    };
    let card = match origin {
        MakeOrigin::Card(link) => Some(link),
        MakeOrigin::ApplicationDelegate | MakeOrigin::Ordinary(_) | MakeOrigin::ProcedureCard { .. } => None,
    };
    let application_delegate = match origin {
        MakeOrigin::ApplicationDelegate | MakeOrigin::Card(_) => true,
        MakeOrigin::Ordinary(Some(_)) => false,
        MakeOrigin::Ordinary(None) | MakeOrigin::ProcedureCard { .. } => match parent {
            Some(number) => domain.is_gathering(number),
            None => false,
        },
    };
    let closer = match parent {
        Some(number) => record(domain, number).expect("creator admitted").closer,
        None => None,
    };
    if let Some(number) = parent {
        match origin {
            MakeOrigin::ProcedureCard { number: card } => {
                // The card is not a member of the create, including in its bounded timeline entry.
                let (last, members) = batch.split_last().expect("the step appends its card");
                assert!(last.number == card, "card follows the create");
                crate::timeline::delegated(domain, env.wall, number, members, closer, out);
                crate::timeline::delegated(domain, env.wall, number, core::slice::from_ref(last), closer, out);
            }
            MakeOrigin::Ordinary(_) | MakeOrigin::ApplicationDelegate | MakeOrigin::Card(_) => {
                crate::timeline::delegated(domain, env.wall, number, &batch, closer, out);
            }
        }
    }
    let inherited_work = match parent {
        Some(number) => record(domain, number).expect("creator admitted").work,
        None => 0,
    };
    let (root, depth) = match parent {
        Some(number) => {
            let parent = record(domain, number).expect("creator admitted");
            (Some(parent.root), parent.depth.checked_add(1).expect("depth admitted"))
        }
        None => (None, 0),
    };
    let size = u32::try_from(batch.len()).expect("admitted creation size");
    let mut numbers = List::with_capacity(size);
    for new in &batch {
        numbers.push(new.number).expect("batch admitted");
    }
    let count = numbers.len();
    let mut handed = List::with_capacity(size);
    if let Some(number) = parent {
        let creator = record(domain, number).expect("creator admitted");
        let creator_holds = creator.holds_taken;
        let held = creator.holdings.clone();
        let mut remaining =
            List::with_capacity(env.limits.tasks.checked_mul(env.limits.holdings).expect("bounded live holds"));
        for holding in &held {
            let mut to = None;
            for new in &batch {
                if !creator_holds {
                    break;
                }
                for wanted in &new.holdings {
                    if crate::holds::same(wanted, holding) {
                        to = Some(new.number);
                        break;
                    }
                }
                if to.is_some() {
                    break;
                }
            }
            match to {
                Some(child) => {
                    crate::holds::released(domain, number, holding, out);
                    let mut known = false;
                    for existing in &handed {
                        if *existing == child {
                            known = true;
                            break;
                        }
                    }
                    if !known {
                        handed.push(child).expect("one handed recipient per batch member");
                    }
                }
                None => remaining.push(holding.clone()).expect("retained held set fits"),
            }
        }
        task_mut(domain, number).expect("creator admitted").record.holdings = remaining.into_boxed();
        let old = task_mut(domain, number).expect("creator admitted");
        crate::recipes::record_made(&env.limits, &mut old.record, &batch);
        old.record.delegates = append(env.limits.delegates, &old.record.delegates, &batch);
        let root_number = root.expect("task creator has a tree root");
        let source_period = crate::funders::tree_period(domain, number).expect("admitted creator has a tree period");
        let current_period = crate::funders::original_period(domain, root_number).expect("live root has a period");
        let archived = if source_period == current_period {
            None
        } else {
            Some(crate::Funder::Recurring {
                project: source_period.project,
                task: root_number,
                period: source_period.period,
            })
        };
        // Count each made task in its own period, so a standing root's old
        // delegates retain their old allotment after that root renews.
        let mut ancestor = Some(number);
        for _ in 0..env.limits.tasks {
            let Some(number) = ancestor else {
                break;
            };
            let task = task_mut(domain, number).expect("all ancestors of live task are live");
            if number != root_number || archived.is_none() {
                task.record.made = task.record.made.checked_add(count).expect("tree count admitted");
            }
            ancestor = match task.record.requester {
                Party::Task(parent) => Some(parent),
                Party::Person(_) | Party::Deployment { .. } => None,
            };
            publish(domain, env, number, out);
        }
        let ledger = match archived {
            Some(funder) => Some(funder),
            None => {
                if record(domain, root_number).expect("live root").recurring().is_some() {
                    Some(crate::Funder::Recurring {
                        project: current_period.project,
                        task: root_number,
                        period: current_period.period,
                    })
                } else {
                    None
                }
            }
        };
        if let Some(funder) = ledger {
            let ledger = domain.funding.get_mut(&funder).expect("period tree allotment admitted");
            ledger.made = ledger.made.checked_add(count).expect("period tree count admitted");
            crate::funders::save_funding(domain, funder, out);
        }
    }
    for (at, new) in batch.into_iter().enumerate() {
        let number = new.number;
        let application_delegate = match origin {
            MakeOrigin::ProcedureCard { number: card } => application_delegate || number == card,
            MakeOrigin::Ordinary(_) | MakeOrigin::ApplicationDelegate | MakeOrigin::Card(_) => application_delegate,
        };
        let mut waiting = List::with_capacity(env.limits.dependencies);
        for dependency in &new.dependencies {
            if domain.names.contains_key(dependency) || numbers.as_slice().contains(dependency) {
                waiting.push(*dependency).expect("admitted pending dependencies");
            }
        }
        let inherited = if new.recipes.is_some() { None } else { domain.works.get(&inherited_work) };
        let charters = match inherited {
            Some(work) => work.charters,
            None => domain.newest_project_charters(new.project),
        };
        let work = if let Some(recipes) = new.recipes {
            let start = new.recipe.as_ref().expect("a work root names its recipe").clone();
            crate::recipes::make(domain, number, new.project, charters, start, recipes, out);
            number
        } else {
            inherited_work
        };
        let mut part = crate::ExecutorPart::new(crate::bound_executor(new.executor, bindings, at));
        match &mut part {
            crate::ExecutorPart::Agent(agent) => {
                agent.scope = match bindings.get(at) {
                    Some(Some(binding)) => Some(binding.scope.clone()),
                    Some(None) | None => None,
                };
                agent.llm = crate::LlmChoice::normalized(new.llm);
                agent.effort_names = match &agent.llm {
                    Some(choice) => Some(crate::llm::bind(domain, choice)),
                    None => None,
                };
                agent.cadence = match new.cadence {
                    Some(cadence) => Some(crate::CadenceState { cadence, last_turn: env.wall }),
                    None => None,
                };
            }
            crate::ExecutorPart::Procedure(_) | crate::ExecutorPart::Person(_) | crate::ExecutorPart::Job(_) => {}
        }
        if let Some(mut template) = new.recurring {
            for member in &mut template.batch {
                member.llm = crate::LlmChoice::normalized(member.llm.take());
            }
            let crate::ExecutorPart::Procedure(procedure) = &mut part else {
                unreachable!("recurring template was admitted for a procedure");
            };
            procedure.recurring = Some(Box::new(crate::RecurringState {
                template: *template,
                last_batch: Box::new([]),
                last_period: 0,
                pending_period: None,
            }));
        }
        let task = Task::new(TaskRecord {
            name: None,
            work,
            recipe: new.recipe,
            kept_recipes: None,
            recipe_counts: Box::new([]),
            application_delegate,
            card,
            closer: None,
            purpose: crate::TaskPurpose::from_closer_marker(closer == Some(number)),
            asked_requester: false,
            placed: None,
            settings: crate::SettingsRevision { task: domain.newest, run: None },
            charters,
            label: new.label,
            flags: new.flags,
            last_activity: env.wall,
            ended_below: crate::Endings::ZERO,
            ended_delegates: crate::Endings::ZERO,
            ordinary_endings: None,
            timeline: Some(crate::timeline::TimelineProgress::new()),
            question_lines: Box::new([]),
            hold: 0,
            proposal_rows: Box::new([]),
            grace: None,
            created_at: env.wall,
            changed: env.wall,
            phase_since: env.wall,
            held_since: None,
            ended_at: None,
            revision: 0,
            revisions: crate::Revisions { hold: 0, spec: 0, person: 0 },
            milestone: 0,
            activity: 0,
            due_reason: crate::Why::Made,
            result_position: 0,
            escalation: crate::Escalation::Unheld { revision: 0 },
            proposal: None,
            number,
            project: new.project,
            requester: creator,
            root: root.unwrap_or(number),
            depth,
            part,
            tracked: new.tracked,
            spec: new.spec,
            contract: new.contract,
            authority: new.authority,
            numbers: new.numbers,
            funder: new.funder,
            waiting_on: waiting.into_boxed(),
            holdings: new.holdings,
            holds_taken: false,
            hold_wait_since: None,
            hold_bound_since: None,
            dependencies: new.dependencies,
            added: Box::new([]),
            delegates: Box::new([]),
            references: Box::new([]),
            questions: Box::new([]),
            notice_credits: Box::new([]),
            subscriptions: Box::new([]),
            wake: new.wake,
            wake_mark: new.wake_mark && parent.is_some() && origin.party().is_none(),
            last_message: 0,
            inbox: Box::new([]),
            made: 1,
            attempt: 0,
            phase: Phase::Waiting,
        });
        match task.record.executor() {
            crate::Executor::Agent { .. } => {
                domain.live_agents = domain.live_agents.checked_add(1).expect("bounded live agents");
            }
            crate::Executor::Person(_) | crate::Executor::Procedure { .. } | crate::Executor::Job { .. } => {}
        }
        crate::project_charters::hold(domain, &task.record);
        let id = domain.tasks.insert(task).expect("batch slab room admitted");
        let indexed = domain.names.insert(number, id);
        assert!(indexed == Ok(None), "batch names admitted");
        if let Some(card) = card {
            crate::cards::index(domain, number, card);
        }
        crate::cadence::arm(domain, env, number);
        let mut inherited = false;
        for child in &handed {
            if *child == number {
                inherited = true;
                break;
            }
        }
        if inherited {
            crate::holds::take(domain, number, out);
            task_mut(domain, number).expect("handed child live").record.phase = Phase::Active(Active::Due);
        }
        let held = crate::placed::covering(domain, &crate::compound::Staged::new(0), number, None);
        task_mut(domain, number).expect("new task").record.placed = held;
        if let Some(hold) = held {
            fact(domain, Fact::Held { task: number, why: crate::Hold::Placed { hold } });
        }
        notice(domain, number, Notice::Made, out);
        publish(domain, env, number, out);
        if let Some(requester) = parent {
            out.push(Request::Save { record: Stored::Delegate(crate::Edge { requester, task: number }) });
        }
        fact(domain, Fact::Made { task: number, requester: creator });
        if inherited && held.is_none() {
            activate(domain, number, out);
        }
    }
    for &task in &numbers {
        crate::holds::claim(domain, task, out);
    }
    numbers.into_boxed()
}

fn append(capacity: u32, old: &[u64], batch: &[New]) -> Box<[u64]> {
    let mut numbers = List::with_capacity(capacity);
    for number in old {
        numbers.push(*number).expect("existing numbers admitted");
    }
    for new in batch {
        numbers.push(new.number).expect("new numbers admitted");
    }
    numbers.into_boxed()
}

fn validate_charters(
    limits: &Limits,
    kept: crate::Kept,
    charters: &[crate::CharterModels],
    catalogue: &[crate::CatalogueModel],
) {
    assert!(
        charters.len()
            <= skein_lib::length::usize_of(crate::limits::charter_capacity(limits, kept).expect("version bound")),
        "charter versions fit"
    );
    let models = skein_lib::length::usize_of(crate::MODELS);
    assert!(catalogue.len() <= models, "configured models fit");
    for model in catalogue {
        assert!(model.name.len() <= skein_lib::length::usize_of(crate::MODEL_NAME_BYTES), "configured model name fits");
    }
    for (at, charter) in charters.iter().enumerate() {
        for earlier in charters.iter().take(at) {
            assert!(
                earlier.number != charter.number || earlier.revision != charter.revision,
                "charter versions are unique"
            );
        }
        let first = charter.models.as_deref().unwrap_or(&[]);
        let count = first.len().checked_add(charter.extra.len()).expect("bounded charter models");
        assert!(count <= models, "a charter's models fit");
        assert!(count == charter.efforts.len(), "effort declarations align with offered models");
        for (index, model) in first.iter().chain(&charter.extra).enumerate() {
            assert!(usize::from(*model) < catalogue.len(), "a charter's models are configured");
            for earlier in first.iter().chain(&charter.extra).take(index) {
                assert!(earlier != model, "a charter lists each offered model once");
            }
        }
        if let Some(later) = &charter.later {
            assert!(!charter.resumes && charter.models.is_some(), "a later order can be taken");
            assert!(later.len() <= models, "the later order fits");
            for (index, model) in later.iter().enumerate() {
                assert!(charter.efforts_for(*model).is_some(), "later models are offered");
                for earlier in later.iter().take(index) {
                    assert!(earlier != model, "the later order lists each model once");
                }
            }
        }
    }
}

impl Domain {
    /// The person conversation served by a directly requested delegate (domain/tasks/README.md, 2, and domain/tasks/messages.md, 1).
    #[must_use]
    pub fn served_chat(&self, task: u64) -> Option<u64> {
        let row = self.task(task)?;
        let chat = match row.requester {
            Party::Task(chat) => chat,
            Party::Person(_) | Party::Deployment { .. } => return None,
        };
        let row = self.task(chat)?;
        match row.requester {
            Party::Person(_) if row.flags.conversation => Some(chat),
            Party::Person(_) | Party::Task(_) | Party::Deployment { .. } => None,
        }
    }
}
