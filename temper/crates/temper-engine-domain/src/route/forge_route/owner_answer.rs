//! The root's person screen and translation of jig's admitted answers
//! (temper/docs/design/domain/forge/temper-dir.md, 5.2–5.3).
use jig_domain_contract::ops::{Act, Actor, Op};
use jig_domain_core as core;
use jig_domain_core_vocabulary::people as people;
use jig_domain_core_vocabulary::tasks as tasks;
use skein_lib::Env;
use temper_engine_domain_forge as forge;

use crate::{Domain, Limits, Work};

fn person_owner(domain: &Domain, row: &forge::ChangeRow, party: u64) -> bool {
    let Some(repository) = domain.forge.repository(row.repository) else { return false };
    let people = &domain.core().people;
    people.kind(party) == Some(people::Kind::Person)
        && people.role(party, repository.project) == Some(people::Role::Owner)
}

/// Refuse like jig when a person task isn't addressed to the party. Jig still
/// authenticates the act and checks the address, revision and approval state.
pub(in crate::route) fn refusal(domain: &Domain, env: &Env<Limits>, act: &Act) -> Option<people::Refusal> {
    let Actor::Party { sign_in, .. } = act.by else { return None };
    for op in &act.ops {
        if let Op::TakePerson { task } | Op::AnswerPerson { task, .. } = op {
            for (_, row) in domain.forge.changes() {
                if let Some(ask) = row.owner_ask
                    && ask.task == *task
                {
                    let party = crate::route::kinds::read_party(domain, env, sign_in)?;
                    if !person_owner(domain, row, party) {
                        return Some(people::Refusal::Unknown);
                    }
                    break;
                }
            }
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
            let Some(answer) = task.person_answer else { return };
            forge::OwnerAskEnd::Approved { by: answer.by, at: answer.at }
        }
        tasks::Ending::Failed { reason } => {
            if task.person_answer.is_none() {
                return;
            }
            forge::OwnerAskEnd::Declined { words: reason.clone() }
        }
        tasks::Ending::Cancelled { .. } => forge::OwnerAskEnd::Cancelled,
    };
    domain.work.push(Work::Forge(forge::Event::OwnerAskEnded { change, task: task.number, end }));
}

/// A stored sign-off says who answered, not what that person's role is now.
pub(super) fn eligible(domain: &Domain, row: &forge::ChangeRow) -> Option<forge::SignOff> {
    let signed = row.owner_signed?;
    if person_owner(domain, row, signed.person) { Some(signed) } else { None }
}
