//! A task's live decision for its person (temper/docs/design/domain/forge/attention.md, 5–6).
use super::{CallAnswer, CallKey, Decision, Domain, Env, Limits, ReplyTo, Work, decide_call, forge};
use jig_domain_contract::ops::Parameter;
use jig_domain_core_vocabulary::tasks;
use temper_protocol_reaches::Classes;

/// Text parameter of the work's recipes (temper/docs/design/domain/ways/README.md, 6).
const WORK_CLASSES: u32 = 1;

pub(crate) fn call(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    to: ReplyTo,
    key: CallKey,
    call: forge::DecidedCall,
    context: &tasks::RunContext,
) {
    if let Some(party) = person(domain.config.forge_connector, context) {
        let work_classes = match work_classes(context) {
            Ok(classes) => classes,
            Err(note) => {
                super::diagnostics::emit(domain, crate::Fact::WorkClassesUnreadable(note));
                None
            }
        };
        domain.work.push(Work::Forge(forge::Event::Decided {
            to,
            key: crate::translate::named_call(key),
            party,
            project: context.project,
            task: key.task,
            always: always(&context.spec.words),
            work_classes,
            call,
        }));
    } else {
        decide_call(domain, env, decision, to, key, CallAnswer::Decided { took: None, reach: None });
    }
}

fn work_classes(row: &tasks::RunContext) -> Result<Option<Classes>, crate::WorkClassesDiagnostic> {
    let (Some(work), Some(recipes)) = (row.work_root, row.recipes.as_deref()) else { return Ok(None) };
    let mut why = "missing classes text";
    for parameter in &recipes.parameters {
        if let Parameter::Bytes { name: WORK_CLASSES, value } = parameter {
            match temper_protocol_temper_dir::read_classes(value) {
                Ok(classes) => return Ok(Some(classes)),
                Err(_) => why = "invalid classes text",
            }
            break;
        }
    }
    Err(crate::WorkClassesDiagnostic { work, way: recipes.name.clone(), why })
}

pub(crate) fn person(forge: u16, row: &tasks::RunContext) -> Option<u64> {
    match row.requester {
        tasks::Party::Person(person) => Some(person),
        tasks::Party::Deployment { .. } => None,
        tasks::Party::Task(_) => {
            let parent = row.lineage.first()?;
            if tasks::gathering::executor(parent.executor) {
                return requesting_person(parent.requester);
            }
            let change = tasks::Executor::Procedure { connector: forge, code: super::forge_route::CHANGE_CODE };
            if parent.executor == change {
                return change_person(row, parent);
            }
            requesting_person(row.served_chat?.requester)
        }
    }
}

fn requesting_person(requester: tasks::Party) -> Option<u64> {
    match requester {
        tasks::Party::Person(person) => Some(person),
        tasks::Party::Task(_) | tasks::Party::Deployment { .. } => None,
    }
}

/// Producers, repairs and resolutions deliver a change; reviews deliver a verdict.
fn change_person(builder: &tasks::RunContext, parent: &jig_domain_contract::ops::AncestorContext) -> Option<u64> {
    let tasks::Contract::Change { connector, kind: 2, .. } = builder.contract else { return None };
    if parent.executor == (tasks::Executor::Procedure { connector, code: super::forge_route::CHANGE_CODE })
        && parent.work.as_ref()?.revision != 0
    {
        requesting_person(parent.requester)
    } else {
        None
    }
}

#[cfg(test)]
mod tests;

pub(super) fn always(words: &[u8]) -> bool {
    words == b"Asks: always"
        || words.starts_with(b"Asks: always\n")
        || words.ends_with(b"\nAsks: always")
        || skein_lib::bytes::find(words, b"\nAsks: always\n").is_some()
}
