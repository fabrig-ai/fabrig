//! A task's live decision for its person (temper/docs/design/domain/forge/attention.md, 5–6).
use super::{CallAnswer, CallKey, Decision, Domain, Env, Limits, ReplyTo, Work, decide_call, forge};
use jig_domain_contract::ops::Parameter;
use jig_domain_tasks as tasks;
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
) {
    let tasks = &domain.engine.core().tasks;
    if let Some(party) = person(domain, key.task)
        && let Some(context) = tasks.delegation(key.task)
    {
        let work_classes = match work_classes(tasks, key.task) {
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
            always: always(domain, key.task),
            work_classes,
            call,
        }));
    } else {
        decide_call(domain, &env.limits, decision, to, key, CallAnswer::Decided { took: None, reach: None });
    }
}

fn work_classes(tasks: &tasks::Domain, task: u64) -> Result<Option<Classes>, crate::WorkClassesDiagnostic> {
    let (Some(row), Some(recipes)) = (tasks.task(task), tasks.work(task)) else { return Ok(None) };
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
    Err(crate::WorkClassesDiagnostic { work: row.work, way: recipes.name.clone(), why })
}

/// HOW is render-only: the caller's current route, not part of the saved judgement
/// (temper/docs/design/domain/agent/tools.md, HOW names the one way its caller can ask).
pub(crate) fn how(domain: &Domain, task: u64) -> super::AskHow {
    let Some(row) = domain.engine.core().tasks.task(task) else { return super::AskHow::None };
    match row.requester {
        tasks::Party::Task(_) => {
            if let Some(context) = domain.engine.core().tasks.delegation(task)
                && context.authority.tools.0 & domain.engine.core().settings.tools.message.0 != 0
            {
                return super::AskHow::Message;
            }
        }
        tasks::Party::Person(person) => {
            if let tasks::Executor::Agent { charter } = row.executor
                && let Some(charter) = domain.engine.core().charter(charter)
                && charter.policy.tools.0 & domain.engine.core().settings.tools.delegate.0 != 0
            {
                return super::AskHow::Person(person);
            }
        }
        tasks::Party::Deployment { .. } => {}
    }
    super::AskHow::None
}

pub(crate) fn person(domain: &Domain, task: u64) -> Option<u64> {
    let tasks = &domain.engine.core().tasks;
    let row = tasks.task(task)?;
    match row.requester {
        tasks::Party::Person(person) => Some(person),
        tasks::Party::Deployment { .. } => None,
        tasks::Party::Task(requester) => {
            let parent = tasks.task(requester)?;
            if tasks::gathering::executor(parent.executor) {
                return match parent.requester {
                    tasks::Party::Person(person) => Some(person),
                    tasks::Party::Task(_) | tasks::Party::Deployment { .. } => None,
                };
            }
            if let Some(person) = change_person(domain, row, requester, parent) {
                return Some(person);
            }
            let chat = tasks.task(tasks.served_chat(task)?)?;
            match chat.requester {
                tasks::Party::Person(person) => Some(person),
                tasks::Party::Task(_) | tasks::Party::Deployment { .. } => None,
            }
        }
    }
}

/// Producers, repairs and resolutions deliver a change; reviews deliver a verdict.
fn change_person(domain: &Domain, builder: &tasks::TaskRecord, change: u64, parent: &tasks::TaskRecord) -> Option<u64> {
    let connector = match builder.contract {
        tasks::Contract::Change { connector, kind: 2, .. } => connector,
        tasks::Contract::Change { .. }
        | tasks::Contract::Job { .. }
        | tasks::Contract::Approval { .. }
        | tasks::Contract::Report { .. }
        | tasks::Contract::Verdict { .. } => return None,
    };
    let procedure = tasks::Executor::Procedure { connector, code: super::forge_route::CHANGE_CODE };
    if connector != domain.config.forge_connector || parent.executor != procedure {
        return None;
    }
    let person = match parent.requester {
        tasks::Party::Person(person) => person,
        tasks::Party::Task(_) | tasks::Party::Deployment { .. } => return None,
    };
    // A repository revision identifies a project way; stock recipes keep zero.
    (domain.engine.core().tasks.work(change)?.revision != 0).then_some(person)
}

pub(super) fn always(domain: &Domain, task: u64) -> bool {
    let Some(row) = domain.engine.core().tasks.task(task) else { return false };
    let words = row.spec.words.as_ref();
    words == b"Asks: always"
        || words.starts_with(b"Asks: always\n")
        || words.ends_with(b"\nAsks: always")
        || skein_lib::bytes::find(words, b"\nAsks: always\n").is_some()
}
