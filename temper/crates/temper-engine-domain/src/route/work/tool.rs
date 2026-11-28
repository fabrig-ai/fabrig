//! A run uses its work's recipes, or a standing role starts its command's default way
//! (temper/docs/design/domain/ways/README.md, 6 and 10).
use super::{
    Command, Decision, Domain, Env, Limits, Prepared, Refusal, Requester, Start, WorkValues, core, offers, people,
    tasks,
};
use crate::route::forge_route::ChangeRefused;
use alloc::boxed::Box;
use skein_lib::bytes;

pub(in crate::route) const OUTSIDE: &[u8] = b"recipe: this task has no work with a way";
pub(in crate::route) const ROLE_GRANT: &[u8] =
    b"a standing role asks its person for what its grant doesn't give; omit recipe, producer, llm and questions";

pub(in crate::route) fn role(domain: &Domain, task: u64, project: u32) -> bool {
    let Some(row) = domain.tasks().task(task) else { return false };
    if row.flags.ended_by != tasks::EndedBy::Standing {
        return false;
    }
    let Some(home) = domain.forge.home(project) else { return false };
    let Some(revision) = domain.forge.temper_revision(project) else { return false };
    revision.home == home.provider
        && revision.number != 0
        && revision.commit.is_some()
        && offers::file(revision, offers::WAYS_TOML).is_some()
}

pub(in crate::route) fn creation(project: u32, command: Command, words: Box<[u8]>) -> Start {
    Start {
        project,
        command,
        way: None,
        words,
        repository: None,
        milestone: None,
        after: Box::new([]),
        values: WorkValues::EMPTY,
        llm: None,
    }
}

pub(in crate::route) fn start(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    task: u64,
    call: Start,
    spend: u64,
) -> Result<core::Delegate, ChangeRefused> {
    match super::start(domain, env, decision, Requester::Task(task), call) {
        Ok(Prepared::Task { mut delegate, description }) => {
            assert!(description.ignored.is_empty(), "a standing role sets no way values");
            // A given budget uses the tool's ordinary allocation, not a way value
            // chosen by the role. A recipe's own amount is left to jig's admission.
            if let people::Budget::AsAllowed { cap } = delegate.budget {
                delegate.authority.budget.spend = spend.min(cap.unwrap_or(u64::MAX));
                delegate.budget = people::Budget::Named;
            }
            Ok(*delegate)
        }
        Ok(Prepared::Party { .. }) => unreachable!("a role starts its own task"),
        Err(why) => Err(refused(why)),
    }
}

pub(in crate::route) fn refused(why: Refusal) -> ChangeRefused {
    ChangeRefused::Words(match why {
        Refusal::NotOffered(words) | Refusal::NotFitting(words) | Refusal::Approval(words) | Refusal::Words(words) => {
            words
        }
        Refusal::Unread => b"the project's way has not been read yet".as_slice().into(),
        Refusal::Unresolved(why) => super::unresolved(why),
        Refusal::Damaged { fault, .. } => bytes::concat(&[b"the way does not resolve: ", &offers::fault_words(&fault)]),
        Refusal::Core(_) => b"this task cannot start work in the project".as_slice().into(),
    })
}

pub(in crate::route) fn charter_number(domain: &Domain, task: u64, reference: &tasks::CharterRef) -> Option<u32> {
    let row = domain.tasks().task(task)?;
    let core = domain.engine.core();
    let revision = domain.tasks().work_charters(task).unwrap_or(core.project_charters(row.project));
    let settings = super::members::settings(core, row.project, revision, reference)?;
    core.charter_named(settings)
}
