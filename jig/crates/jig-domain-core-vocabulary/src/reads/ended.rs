//! The single index serving a task query's ended group (protocol/store/loads.md, 3).
use crate::{
    Key,
    documents::{PhaseClass, TaskQuery},
};
use jig_domain_tasks as tasks;

/// The index selected by the query's keys, in priority order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EndedPart {
    ByParty { party: u64, label: Option<u32> },
    Delegates { requester: u64 },
    WorkByProject { project: u32 },
    TrackedByProject { project: u32 },
    ByProject { project: u32, label: Option<u32> },
    None,
}
/// Choose one ended index; a live-only query has no ended part.
#[must_use]
pub fn ended_part(query: &TaskQuery) -> EndedPart {
    if let Some(phase) = query.phase
        && phase != PhaseClass::Ended
    {
        return EndedPart::None;
    }
    match (query.requester, query.parent) {
        (Some(tasks::Party::Person(party)), _) => EndedPart::ByParty { party, label: query.label },
        (Some(tasks::Party::Task(task)), _) | (None, Some(task)) => EndedPart::Delegates { requester: task },
        (Some(tasks::Party::Deployment { .. }), _) => EndedPart::None,
        (None, None) => match query.project {
            Some(project) if query.work_roots => EndedPart::WorkByProject { project },
            Some(project) if query.tracked == Some(true) => EndedPart::TrackedByProject { project },
            Some(project) => EndedPart::ByProject { project, label: query.label },
            None => EndedPart::None,
        },
    }
}
/// Validate an examined position against the chosen prefix.
#[must_use]
pub fn position(query: &TaskQuery, key: &Key) -> bool {
    // A label-keyed range includes the label in its prefix only when requested.
    let prefix = match key {
        Key::Tasks(tasks::Key::EndedByParty { party, label, .. }) => {
            EndedPart::ByParty { party: *party, label: query.label.and(Some(*label)) }
        }
        Key::Tasks(tasks::Key::EndedDelegate { requester, .. }) => EndedPart::Delegates { requester: *requester },
        Key::Tasks(tasks::Key::EndedByProject { project, label, .. }) => {
            EndedPart::ByProject { project: *project, label: query.label.and(Some(*label)) }
        }
        Key::Tasks(tasks::Key::EndedWorkByProject { project, .. }) => EndedPart::WorkByProject { project: *project },
        Key::Tasks(tasks::Key::EndedTrackedByProject { project, .. }) => {
            EndedPart::TrackedByProject { project: *project }
        }
        Key::Tasks(
            tasks::Key::Live(_)
            | tasks::Key::Ended(_)
            | tasks::Key::Summary(_)
            | tasks::Key::Retention { .. }
            | tasks::Key::Work(_)
            | tasks::Key::LiveCold(_)
            | tasks::Key::Stub(_)
            | tasks::Key::Ledger(_)
            | tasks::Key::ClosedLedger(_)
            | tasks::Key::DecidedProposal(_)
            | tasks::Key::Writer(_)
            | tasks::Key::Pool(_)
            | tasks::Key::PersonProposal(_)
            | tasks::Key::PlacedHold(_)
            | tasks::Key::History { .. }
            | tasks::Key::Attempt { .. }
            | tasks::Key::Timeline { .. }
            | tasks::Key::Hold { .. }
            | tasks::Key::Activity { .. }
            | tasks::Key::Update { .. }
            | tasks::Key::Result { .. }
            | tasks::Key::Delegate { .. },
        )
        | Key::Core(_)
        | Key::People(_)
        | Key::Notes(_)
        | Key::Accounts(_) => return false,
    };
    prefix == ended_part(query)
}
