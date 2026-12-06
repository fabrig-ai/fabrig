//! The task named by a refused load's range (temper/docs/design/protocol/service-routing.md, 1).
use jig_domain_core::people::{Key as PeopleKey, Proposer};
use jig_domain_core::tasks::{Key as TaskKey, RetentionStage};
use jig_domain_core::{CoreKey, Key, ProjectionKey, reads::Scope};
use temper_engine_domain::{CoreRange, Range};

pub(super) fn read(scope: &Scope) -> Option<u64> {
    match scope {
        Scope::TaskOwnRows { task }
        | Scope::TaskRows { task }
        | Scope::TaskText { task, .. }
        | Scope::Task { task }
        | Scope::Escalation { task }
        | Scope::Question { task, .. }
        | Scope::PersonTask { task }
        | Scope::Result { task }
        | Scope::Reply { task, .. }
        | Scope::Turn { task, .. }
        | Scope::EndedDelegates { task }
        | Scope::History { task, .. }
        | Scope::Timeline { task }
        | Scope::Activity { task } => Some(*task),
        Scope::Proposal { proposer, .. } => proposer_task(*proposer),
        Scope::ScopedNotes { scope, .. } => note_scope(scope),
        Scope::EndedTasks
        | Scope::TaskSummaries
        | Scope::Retention { .. }
        | Scope::ErasureKeys { .. }
        | Scope::ProposalRemains { .. }
        | Scope::SettingsHistory { .. }
        | Scope::Tasks { .. }
        | Scope::Inbox { .. }
        | Scope::Notes { .. }
        | Scope::Spend { .. } => None,
    }
}

pub(super) fn page(range: &Range) -> Option<u64> {
    match range {
        Range::Core(
            CoreRange::TaskResult { task } | CoreRange::RequesterWord { task, .. } | CoreRange::Turns { task, .. },
        ) => Some(*task),
        Range::Core(CoreRange::ApplicationNotes(range)) => notes(range),
        Range::Core(
            CoreRange::Calls
            | CoreRange::Deployment
            | CoreRange::Settings
            | CoreRange::Accounts
            | CoreRange::Tasks
            | CoreRange::RunProofs
            | CoreRange::People
            | CoreRange::Sweep,
        )
        | Range::Census(_)
        | Range::Forge
        | Range::History(_)
        | Range::HandedPiece { .. } => None,
    }
}

pub(super) fn notes(range: &jig_domain_core::notes::Range) -> Option<u64> {
    match range {
        jig_domain_core::notes::Range::Lines { scope, .. } => note_scope(scope),
        jig_domain_core::notes::Range::Entry { .. }
        | jig_domain_core::notes::Range::Project { .. }
        | jig_domain_core::notes::Range::Goals { .. } => None,
    }
}

fn note_scope(scope: &jig_domain_core::notes::Scope) -> Option<u64> {
    match scope {
        jig_domain_core::notes::Scope::Goal { goal, .. } => Some(*goal),
        jig_domain_core::notes::Scope::Deployment
        | jig_domain_core::notes::Scope::Project { .. }
        | jig_domain_core::notes::Scope::Resources { .. }
        | jig_domain_core::notes::Scope::Party { .. } => None,
    }
}

pub(super) fn key(key: &Key) -> Option<u64> {
    match key {
        Key::Core(key) => core_key(key),
        Key::Tasks(key) => task_key(key),
        Key::People(PeopleKey::ReadConversation { task, .. } | PeopleKey::EndedRead { task, .. }) => Some(*task),
        Key::People(
            PeopleKey::Person(_)
            | PeopleKey::ReadResults { .. }
            | PeopleKey::SignIn(_)
            | PeopleKey::Roles(_)
            | PeopleKey::Policy(_)
            | PeopleKey::Answer(_)
            | PeopleKey::Acted(_)
            | PeopleKey::Deletion(_)
            | PeopleKey::Public(_)
            | PeopleKey::Deleted(_),
        )
        | Key::Accounts(_)
        | Key::Notes(jig_domain_core::notes::Key::Entry { .. }) => None,
        Key::Notes(jig_domain_core::notes::Key::Line { scope, .. }) => note_scope(scope),
    }
}

fn core_key(key: &CoreKey) -> Option<u64> {
    match key {
        CoreKey::RunProof(task)
        | CoreKey::Turn { task, .. }
        | CoreKey::Terminal { task, .. }
        | CoreKey::EscalationDecision { task, .. }
        | CoreKey::Projection(
            ProjectionKey::Goal(task)
            | ProjectionKey::GoalWords(task)
            | ProjectionKey::Task { task, .. }
            | ProjectionKey::Lifecycle { task, .. }
            | ProjectionKey::Revision { task, .. }
            | ProjectionKey::TaskWords { task, .. },
        ) => Some(*task),
        CoreKey::Call(key) => Some(key.task),
        CoreKey::Part(key) => Some(key.task),
        CoreKey::ProposalDecision { proposer, .. } => proposer_task(*proposer),
        CoreKey::Settings(_) | CoreKey::Deployment => None,
    }
}

fn task_key(key: &TaskKey) -> Option<u64> {
    match key {
        TaskKey::Live(task)
        | TaskKey::Stub(task)
        | TaskKey::Ended(task)
        | TaskKey::History { task, .. }
        | TaskKey::Timeline { task, .. }
        | TaskKey::TimelineIndex { address: task, .. }
        | TaskKey::TimelineSeal(task)
        | TaskKey::Activity { task, .. }
        | TaskKey::EndedDelegate { task, .. }
        | TaskKey::Delegate { task, .. }
        | TaskKey::EndedByParty { task, .. }
        | TaskKey::EndedByProject { task, .. }
        | TaskKey::EndedWorkByProject { task, .. }
        | TaskKey::Attempt { task, .. }
        | TaskKey::Hold { task, .. }
        | TaskKey::LiveCold(task)
        | TaskKey::Work(task)
        | TaskKey::Summary(task)
        | TaskKey::Retention {
            stage: RetentionStage::Turns | RetentionStage::Record | RetentionStage::Summary | RetentionStage::Forgotten,
            number: task,
            ..
        } => Some(*task),
        TaskKey::Update { task, .. } => Some(task.value()),
        TaskKey::Ledger(_)
        | TaskKey::Writer(_)
        | TaskKey::Pool(_)
        | TaskKey::PersonProposal(_)
        | TaskKey::ClosedLedger(_)
        | TaskKey::DecidedProposal(_)
        | TaskKey::Result { .. }
        | TaskKey::PlacedHold(_)
        | TaskKey::Retention { stage: RetentionStage::Proposal, .. } => None,
    }
}

fn proposer_task(proposer: Proposer) -> Option<u64> {
    match proposer {
        Proposer::Task(task) => Some(task),
        Proposer::Party(_) => None,
    }
}
