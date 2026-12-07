//! Current object judgments at the one authenticated keyed entrance.
use crate::{
    Core, Limits,
    acts::{Act, Admission, admit, standing},
    documents,
};
use jig_domain_contract::ops::{Batch, MessageKind, NotePlace, Op, Proposed};
use jig_domain_people as people;

#[expect(
    clippy::too_many_lines,
    reason = "one exhaustive keyed entrance uses concrete matches and preserves live dispatch precedence"
)]
pub(crate) fn request(
    core: &Core,
    limits: &Limits,
    person: u64,
    project: u32,
    role: Option<people::Role>,
    op: &Op,
    decision: skein_lib::Wall,
) -> Result<(), people::Refusal> {
    if let Op::Release { task, again, .. } = op
        && let Some(row) = core.tasks.task(*task)
        && row.project == project
    {
        crate::settings::revisions::release_run(row, *again)?;
    }
    let (act, subject) = match op {
        // An account request's check is its holder's, which people made (domain/authority-checks.md, 1.4).
        Op::Restore { .. }
        | Op::Lift { .. }
        | Op::Measure { .. }
        | Op::Propose { proposed: Proposed::Settings { .. }, .. }
        | Op::ChangeSettings { .. }
        | Op::PauseWorker { .. }
        | Op::MoveToNewest { .. }
        | Op::SetBudgets { .. }
        | Op::MakeProject { .. }
        | Op::ReissueService { .. }
        | Op::Application { .. }
        | Op::Withdraw { .. }
        | Op::AccountSignIn { .. }
        | Op::AccountSignOut { .. }
        | Op::AccountChange { .. }
        | Op::Conclude { .. } => return Ok(()),
        Op::Create { .. }
        | Op::Delegate { .. }
        | Op::Propose { proposed: Proposed::Batch(Batch::People(_)) | Proposed::Amend { .. }, .. } => {
            return standing::role(core, project, role, Act::Amend);
        }
        Op::Talk { task, .. } => (Act::Talk, documents::Subject::Task { task: *task }),
        Op::Leave { task, .. } => (Act::Leave, documents::Subject::Task { task: *task }),
        Op::Message { task, kind: MessageKind::Words, .. } => (Act::Message, documents::Subject::Task { task: *task }),
        Op::Message { task, kind: MessageKind::Answer { question }, .. } => {
            (Act::Answer, documents::Subject::Question { task: *task, message: *question })
        }
        Op::TakePerson { task, .. } => (Act::Take, documents::Subject::PersonTask { task: *task }),
        Op::HandBackPerson { task, .. } => (Act::HandBack, documents::Subject::PersonTask { task: *task }),
        Op::AnswerPerson { task, .. } => (Act::Answer, documents::Subject::PersonTask { task: *task }),
        Op::DecideProposal { proposer, proposal, decision, running, .. } => {
            let settings = match proposer {
                people::Proposer::Party(person) => match core.tasks.person_proposal(*person, *proposal) {
                    Some(row) => Some(row.action.is_settings()),
                    None => None,
                },
                people::Proposer::Task(task) => match core.tasks.proposal(*task, *proposal) {
                    Some(row) => Some(match row.action {
                        jig_domain_tasks::ProposalAction::Settings { .. } => true,
                        jig_domain_tasks::ProposalAction::Batch(_)
                        | jig_domain_tasks::ProposalAction::Effect { .. }
                        | jig_domain_tasks::ProposalAction::ProcedureEffect { .. }
                        | jig_domain_tasks::ProposalAction::Amend { .. }
                        | jig_domain_tasks::ProposalAction::Widen { .. }
                        | jig_domain_tasks::ProposalAction::Release { .. }
                        | jig_domain_tasks::ProposalAction::ReleasePlaced { .. } => false,
                    }),
                    None => None,
                },
            };
            if let Some(settings) = settings
                && running.is_some() != (settings && *decision == people::ProposalDecision::Accept)
            {
                return Err(people::Refusal::NotWellFormed { at: 0, why: people::Malformed::Running });
            }

            let act = match decision {
                people::ProposalDecision::Accept => Act::Accept,
                people::ProposalDecision::Reject { .. } => Act::Reject,
                people::ProposalDecision::Pass => Act::PassUp,
            };
            (act, documents::Subject::Proposal { proposer: *proposer, number: *proposal })
        }
        Op::DecideEscalation { task, decision, .. } => {
            let act = match decision {
                people::EscalationDecision::Release => Act::Release,
                people::EscalationDecision::Reject { .. } => Act::LeaveHeld,
                people::EscalationDecision::Pass => Act::PassUp,
            };
            (act, documents::Subject::Escalation { task: *task })
        }
        Op::Release { task, .. } => (Act::Release, documents::Subject::Task { task: *task }),
        // Full draft judges are called by their request routes. Constructing
        // receiving-bound facts here would make a document's display limits
        // decide otherwise valid engine requests.
        Op::Amend { task, .. } => {
            standing::role(core, project, role, Act::Amend)?;
            super::bounds::amend_preflight(core, limits, person, *task, role)?;
            let row = core.tasks.task(*task).expect("amend preflight found the task");
            return super::objects::mutable(row);
        }
        Op::Stop { task, .. } => (Act::Stop, documents::Subject::Task { task: *task }),
        Op::Cancel { task, .. } => (Act::Cancel, documents::Subject::Task { task: *task }),
        Op::Move { task, .. } => (Act::Move, documents::Subject::Task { task: *task }),
        Op::Seen { seen } => match seen {
            people::Seen::Results { .. } => (
                Act::Seen,
                documents::Subject::Inbox { party: person, project: None, parts: skein_lib::List::with_capacity(0) },
            ),
            people::Seen::Conversation { task, .. } => (Act::Seen, documents::Subject::Task { task: *task }),
            // The words route checks its current recipient, not the task's conversation owner.
            people::Seen::Words { .. } => return Ok(()),
        },
        Op::EditNote { place, change, .. } => {
            let NotePlace::People(scope) = place.as_ref() else { return Err(people::Refusal::NotOffered) };
            return super::note(
                core,
                person,
                project,
                scope,
                match &**change {
                    people::NoteChange::Correct { .. } => Act::EditNote,
                    people::NoteChange::Delete { .. } => Act::DeleteNote,
                },
            );
        }
        Op::Adopt { .. } => (Act::Adopt, documents::Subject::Project { project }),
        Op::RemoveProject { .. } | Op::SetVisibility { .. } => {
            return Err(people::Refusal::NotOffered);
        }
        Op::Rename { .. } => (Act::Rename, documents::Subject::Project { project }),
        Op::ChangePolicy { .. } => (Act::ChangePolicy, documents::Subject::Project { project }),
        Op::SetRoles { .. } => (Act::SetRoles, documents::Subject::Project { project }),
        Op::MakeService { .. } => (Act::MakeService, documents::Subject::Project { project }),
        Op::SetPool { .. } => (Act::SetPool, documents::Subject::Project { project }),
        Op::Propose {
            proposed: Proposed::Batch(Batch::Tasks(_)) | Proposed::Goal { .. } | Proposed::Task(_), ..
        }
        | Op::AskAbove { .. }
        | Op::Message { .. }
        | Op::Introduce { .. }
        | Op::MarkRead { .. }
        | Op::Defer { .. }
        | Op::DeferHolding { .. }
        | Op::Subscribe { .. }
        | Op::Unsubscribe { .. }
        | Op::Note { .. }
        | Op::NoteLines { .. }
        | Op::AddKey { .. }
        | Op::RemoveAccount { .. }
        | Op::MakeStanding { .. }
        | Op::AmendStanding { .. }
        | Op::Close { .. } => return Err(people::Refusal::NotOffered),
    };
    match op {
        // The person-task entrance compares the named revision before phase
        // eligibility, and preserves the ended-task lookup.
        Op::AnswerPerson { .. } => return Ok(()),
        Op::DecideProposal { proposer, proposal, .. } => {
            let present = match proposer {
                people::Proposer::Party(number) => core.tasks.person_proposal(*number, *proposal).is_some(),
                people::Proposer::Task(number) => core.tasks.proposal(*number, *proposal).is_some(),
            };
            if !present {
                return Ok(());
            }
        }
        Op::DecideEscalation { task, revision, .. } => {
            let Some(context) = core.tasks.escalation(*task) else {
                return Ok(());
            };
            match context.escalation {
                jig_domain_tasks::Escalation::Waiting { revision: now, .. } if now == *revision => {}
                jig_domain_tasks::Escalation::Waiting { .. }
                | jig_domain_tasks::Escalation::Unheld { .. }
                | jig_domain_tasks::Escalation::Routing { .. }
                | jig_domain_tasks::Escalation::Rejected { .. } => return Ok(()),
            }
        }
        Op::Restore { .. }
        | Op::Application { .. }
        | Op::Talk { .. }
        | Op::Leave { .. }
        | Op::AskAbove { .. }
        | Op::Message { .. }
        | Op::TakePerson { .. }
        | Op::HandBackPerson { .. }
        | Op::Lift { .. }
        | Op::Measure { .. }
        | Op::Release { .. }
        | Op::Amend { .. }
        | Op::Stop { .. }
        | Op::Conclude { .. }
        | Op::Cancel { .. }
        | Op::Move { .. }
        | Op::Create { .. }
        | Op::Delegate { .. }
        | Op::Propose { .. }
        | Op::Withdraw { .. }
        | Op::Seen { .. }
        | Op::EditNote { .. }
        | Op::Adopt { .. }
        | Op::RemoveProject { .. }
        | Op::SetVisibility { .. }
        | Op::Rename { .. }
        | Op::MakeProject { .. }
        | Op::ReissueService { .. }
        | Op::ChangeSettings { .. }
        | Op::PauseWorker { .. }
        | Op::MoveToNewest { .. }
        | Op::SetBudgets { .. }
        | Op::ChangePolicy { .. }
        | Op::SetRoles { .. }
        | Op::MakeService { .. }
        | Op::SetPool { .. }
        | Op::AccountSignIn { .. }
        | Op::AccountSignOut { .. }
        | Op::AccountChange { .. }
        | Op::Introduce { .. }
        | Op::MarkRead { .. }
        | Op::Defer { .. }
        | Op::DeferHolding { .. }
        | Op::Subscribe { .. }
        | Op::Unsubscribe { .. }
        | Op::Note { .. }
        | Op::NoteLines { .. }
        | Op::AddKey { .. }
        | Op::RemoveAccount { .. }
        | Op::MakeStanding { .. }
        | Op::AmendStanding { .. }
        | Op::Close { .. } => {}
    }
    match &subject {
        documents::Subject::PersonTask { task } => {
            if core.tasks.task(*task).is_none() {
                return Ok(());
            }
        }
        documents::Subject::Task { task } if act == Act::Seen && core.tasks.task(*task).is_none() => return Ok(()),
        documents::Subject::Task { .. }
        | documents::Subject::Application { .. }
        | documents::Subject::Frame { .. }
        | documents::Subject::Tree { .. }
        | documents::Subject::Chips { .. }
        | documents::Subject::Inbox { .. }
        | documents::Subject::Terminal { .. }
        | documents::Subject::Accounts { .. }
        | documents::Subject::Query { .. }
        | documents::Subject::Summary { .. }
        | documents::Subject::Run { .. }
        | documents::Subject::Settings
        | documents::Subject::Deployment
        | documents::Subject::Proposal { .. }
        | documents::Subject::Escalation { .. }
        | documents::Subject::Question { .. }
        | documents::Subject::Result { .. }
        | documents::Subject::Project { .. }
        | documents::Subject::Note { .. } => {}
    }
    match admit(core, limits, person, act, &subject, decision) {
        Admission::Allowed | Admission::Proposed { .. } | Admission::Bounded { .. } => Ok(()),
        // The child emits the same refusal with its exact observed delegate
        // identities. Preserve that capacity observation at its owner.
        Admission::Refused(people::Refusal::Limit { which: people::LimitKind::LiveDelegates })
            if act == Act::Answer =>
        {
            Ok(())
        }
        Admission::Refused(why) => Err(why),
    }
}
