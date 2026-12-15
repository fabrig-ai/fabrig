//! The root's person screen and translation of jig's admitted answers
//! (temper/docs/design/domain/forge/temper-dir.md, 5.2–5.3).
use jig_domain_contract::ops::{Act, Actor, Op};
use jig_domain_core as core;
use jig_domain_core_vocabulary::people;
use jig_domain_core_vocabulary::tasks;
use skein_lib::Env;
use temper_engine_domain_forge as forge;

use crate::{Domain, Limits, Work};

/// Refuse like jig when a person task isn't addressed to the party. Jig still
/// authenticates the act and checks the address, revision and approval state.
pub(in crate::route) fn refusal(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut crate::Decision,
    act: &Act,
) -> Option<people::Refusal> {
    let Actor::Party { sign_in, .. } = act.by else { return None };
    for op in &act.ops {
        if let Op::TakePerson { task } | Op::AnswerPerson { task, .. } = op {
            let Some((project, change, key)) = ask_address(domain, *task) else { continue };
            let role = if let Some(key) = key { key.role } else { people::Role::Owner.number() };
            let party = crate::route::page_reads::frame(domain, env, decision, sign_in).ok()?.party;
            let connector = jig_domain_contract::Connector(domain.config.forge_connector);
            let roster = super::project_roster(&mut domain.engine, env, connector, project)?;
            let mut eligible = false;
            for member in &roster.members {
                if member.number == party
                    && member.kind == jig_domain_contract::settings::PartyKind::Person
                    && member.role.number() == role
                {
                    eligible = true;
                    break;
                }
            }
            if !eligible {
                return Some(people::Refusal::Unknown);
            }
            if let Some(key) = key
                && let Some(row) = domain.forge.change(change)
                && let Some(head) = row.change.last_head
                && let Some(approvals) = &row.direct_approvals
                && approvals.approved(key, head, party)
            {
                return Some(people::Refusal::Recipe {
                    words: b"you have approved this head already".as_slice().into(),
                });
            }
        }
    }
    None
}

fn ask_address(domain: &Domain, task: u64) -> Option<(u32, u64, Option<forge::ApprovalKey>)> {
    for (_, row) in domain.forge.changes() {
        if let Some(ask) = row.owner_ask
            && ask.task == task
        {
            return Some((domain.forge.repository(row.repository)?.project, row.task, None));
        }
        if let Some(approvals) = &row.direct_approvals
            && let Some(entry) = approvals.asked(task)
        {
            return Some((domain.forge.repository(row.repository)?.project, row.task, Some(entry.key)));
        }
    }
    None
}

pub(in crate::route) fn saved(domain: &mut Domain, record: &core::Record) {
    let core::Record::Tasks(tasks::Stored::Ended(task)) = record else { return };
    let tasks::Party::Task(change) = task.requester else { return };
    let Some(row) = domain.forge.change(change) else { return };
    let ask = if let Some(ask) = row.owner_ask
        && ask.task == task.number
    {
        ask
    } else if let Some(approvals) = &row.direct_approvals
        && let Some(entry) = approvals.asked(task.number)
    {
        entry.ask
    } else {
        return;
    };
    if row.change.last_head != Some(ask.head) {
        return;
    }
    let tasks::Phase::Ended(end) = &task.phase else { return };
    let end = match end {
        tasks::Ending::Done(result) => {
            let tasks::TaskResult::Approved { .. } = result else { return };
            let Some(answer) = task.person_answer() else { return };
            forge::OwnerAskEnd::Approved { by: answer.by, at: answer.at }
        }
        tasks::Ending::Failed { reason } => {
            if task.person_answer().is_none() {
                return;
            }
            forge::OwnerAskEnd::Declined { words: reason.clone() }
        }
        tasks::Ending::Cancelled { .. } => forge::OwnerAskEnd::Cancelled,
    };
    domain.work.push(Work::Forge(forge::Event::OwnerAskEnded { change, task: task.number, end }));
}
