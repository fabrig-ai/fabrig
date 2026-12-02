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
            let Some(project) = asks_project(domain, *task) else { continue };
            let party = crate::route::page_reads::frame(domain, env, decision, sign_in).ok()?.party;
            let connector = jig_domain_contract::Connector(domain.config.forge_connector);
            let roster = super::project_roster(&mut domain.engine, env, connector, project)?;
            let mut owner = false;
            for member in &roster.members {
                if member.number == party
                    && member.kind == jig_domain_contract::settings::PartyKind::Person
                    && member.role == people::Role::Owner
                {
                    owner = true;
                    break;
                }
            }
            if !owner {
                return Some(people::Refusal::Unknown);
            }
        }
    }
    None
}

fn asks_project(domain: &Domain, task: u64) -> Option<u32> {
    for (_, row) in domain.forge.changes() {
        if let Some(ask) = row.owner_ask
            && ask.task == task
        {
            return Some(domain.forge.repository(row.repository)?.project);
        }
    }
    None
}

pub(in crate::route) fn saved(domain: &mut Domain, record: &core::Record) {
    let core::Record::Tasks(tasks::Stored::Ended(task)) = record else { return };
    let tasks::Party::Task(change) = task.requester else { return };
    let Some(row) = domain.forge.change(change) else { return };
    let Some(ask) = row.owner_ask else { return };
    if ask.task != task.number {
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
