//! Choose the reader once, before a task's words or question are admitted (jig/docs/design/domain/tasks/messages.md, 5).
use crate::Core;
use alloc::boxed::Box;
use jig_domain_tasks as tasks;
use skein_lib::List;

pub(crate) fn with_builtin_procedures(configured: Box<[tasks::ProcedureTakes]>) -> Box<[tasks::ProcedureTakes]> {
    let room = u32::try_from(configured.len()).expect("procedure declarations counted").saturating_add(2);
    let mut takes = List::with_capacity(room);
    for code in [1, crate::GATHERING] {
        takes
            .push(tasks::ProcedureTakes { connector: crate::RECURRING, code, words: false, questions: false })
            .expect("room for both core procedures");
    }
    for take in configured {
        takes.push(take).expect("room for the configuration");
    }
    takes.into_boxed()
}

pub(crate) fn reads(core: &Core, row: &tasks::TaskRecord, question: bool) -> bool {
    match row.executor() {
        tasks::Executor::Agent { .. } => {
            question
                || crate::routing::run::parts::offered_kinds(
                    core.charter_of(row.number),
                    crate::routing::run::parts::project_words(core, row.number),
                    row.instructions().is_some(),
                    tasks::Reasons::ALL,
                    row.flags.ended_by == tasks::EndedBy::Standing,
                )
                .meets(tasks::Reasons::WORDS)
        }
        tasks::Executor::Procedure { connector, code } => core.tasks.procedure_reads(connector, code, question),
        tasks::Executor::Job { .. } => false,
        tasks::Executor::Person(_) => true,
    }
}

pub(crate) fn reader(core: &Core, task: u64, passed: tasks::Passed) -> tasks::Party {
    if passed.requester {
        let requester = core.tasks.task(task).expect("the holding task is live").requester;
        match requester {
            tasks::Party::Person(_) => requester,
            tasks::Party::Task(_) | tasks::Party::Deployment { .. } => unreachable!("a marked person recipient"),
        }
    } else {
        tasks::Party::Task(task)
    }
}

pub(crate) fn route(
    core: &Core,
    depth: u32,
    project: u32,
    operation: &mut tasks::Message,
) -> Result<(), tasks::Refusal> {
    let question = operation.word.kind == tasks::MessageKind::Question;
    if !question && operation.word.kind != tasks::MessageKind::Words {
        return Ok(());
    }
    let tasks::Party::Task(sender) = operation.word.from else { return Ok(()) };
    let addressed = operation.task;
    let unread = tasks::Refusal::Unread { question };
    let Some(first) = core.tasks.task(addressed) else { return Err(unread) };
    if addressed != sender && (first.project != project || !core.tasks.message_reference(sender, addressed)) {
        // Leave an unauthorized message to the ordinary entrance; it must not see an ancestor.
        return Ok(());
    }
    let mut task = addressed;
    for _ in 0..=depth {
        if task == sender {
            break;
        }
        let Some(row) = core.tasks.task(task) else { break };
        if reads(core, row, question) {
            if task != addressed {
                operation.task = task;
                operation.word.passed = Some(tasks::Passed { task: addressed, requester: false });
            }
            return Ok(());
        }
        match row.requester {
            tasks::Party::Task(requester) => task = requester,
            tasks::Party::Person(_) => {
                operation.task = task;
                operation.word.passed = Some(tasks::Passed { task: addressed, requester: true });
                return Ok(());
            }
            tasks::Party::Deployment { .. } => break,
        }
    }
    Err(unread)
}
