//! Decide whose question a copy chat may answer (temper/docs/design/domain/copies/following.md, 4).
use alloc::boxed::Box;
use jig_domain_core::{self as core, CallKey};
use jig_domain_tasks as tasks;
use temper_engine_domain_forge as forge;
use temper_engine_domain_room::COPY_CHAT_CHARTER;

#[must_use]
pub fn denied(core: &core::Core, forge: &forge::Domain, key: CallKey, answers: Option<u64>) -> Option<core::CallPart> {
    if let Some(row) = core.tasks.task(key.task)
        && row.executor == (tasks::Executor::Agent { charter: COPY_CHAT_CHARTER })
        && forge.copy(key.task).is_some()
        && let Some(charter) = core.charter(COPY_CHAT_CHARTER)
    {
        let tools = charter.policy.tools.0;
        if answers.is_some()
            && tools & core.settings.tools.message.0 != 0
            && let Some(context) = core.tasks.delegation(key.task)
            && context.authority.tools.0 & core.settings.tools.message.0 != 0
        {
            return None;
        }
        if tools & core.settings.tools.control.0 == 0 {
            return Some(core::CallPart::ToolDenied {
                answer: jig_domain_authority::Answer::Refuse,
                findings: Box::new([jig_domain_authority::Finding::Tool]),
            });
        }
    }
    core.authorize_tool(key, core::ToolKind::Control)
}

pub fn chat_question(
    core: &core::Core,
    forge: &forge::Domain,
    depth: u32,
    chat: u64,
    question: u64,
) -> Result<(u64, u32, forge::DecisionAnswer), forge::DecidedFeedback> {
    use forge::DecidedFeedback as Feedback;
    let copy = forge.copy(chat).ok_or(Feedback::NotCopy)?;
    let row = core.tasks.task(chat).ok_or(Feedback::NotCopy)?;
    if forge::copy_closed(&row.phase, row.grace.is_some()) {
        return Err(Feedback::NotOpen(question));
    }
    let party = core.conversation_requester(row).ok_or(Feedback::NotCopy)?;
    let project = row.project;
    let ticket = core.tasks.question_ticket(chat, question).ok_or(Feedback::NotOpen(question))?;
    if ticket.asked != chat || ticket.by.is_some() || core.people.question_person(chat, question) != Some(party) {
        return Err(Feedback::NotOpen(question));
    }
    let asker = ticket.asker;
    if !of_work(&core.tasks, depth, copy, asker) {
        return Err(Feedback::NotWork(question));
    }
    if forge.judged_question(project, chat, question) {
        return Err(Feedback::AlreadyJudged(question));
    }
    let head = forge.question_head(asker);
    Ok((party, project, forge::DecisionAnswer { asker, question, head }))
}

fn of_work(tasks: &tasks::Domain, depth: u32, copy: &forge::CopyRecord, mut task: u64) -> bool {
    for _ in 0..=depth {
        if copy.started(task) {
            return true;
        }
        let Some(row) = tasks.task(task) else { break };
        match row.requester {
            tasks::Party::Task(parent) => task = parent,
            tasks::Party::Person(_) | tasks::Party::Deployment { .. } => break,
        }
    }
    false
}

#[must_use]
pub fn person(tasks: &tasks::Domain, forge_connector: u16, task: u64) -> Option<u64> {
    let row = tasks.task(task)?;
    match row.requester {
        tasks::Party::Person(person) => Some(person),
        tasks::Party::Deployment { .. } => None,
        tasks::Party::Task(requester) => {
            let parent = tasks.task(requester)?;
            if tasks::gathering::executor(parent.executor) {
                return match parent.requester {
                    tasks::Party::Person(person) => Some(person),
                    tasks::Party::Task(_) => chat_person(tasks, requester),
                    tasks::Party::Deployment { .. } => None,
                };
            }
            if let Some(person) = change_person(tasks, forge_connector, row, requester, parent) {
                return Some(person);
            }
            chat_person(tasks, task)
        }
    }
}

fn chat_person(tasks: &tasks::Domain, served: u64) -> Option<u64> {
    let chat = tasks.task(tasks.served_chat(served)?)?;
    match chat.requester {
        tasks::Party::Person(person) => Some(person),
        tasks::Party::Task(_) | tasks::Party::Deployment { .. } => None,
    }
}

/// Producers, repairs and resolutions deliver a change; reviews deliver a verdict.
fn change_person(
    tasks: &tasks::Domain,
    forge_connector: u16,
    builder: &tasks::TaskRecord,
    change: u64,
    parent: &tasks::TaskRecord,
) -> Option<u64> {
    let connector = match builder.contract {
        tasks::Contract::Change { connector, kind: 2, .. } => connector,
        tasks::Contract::Change { .. }
        | tasks::Contract::Job { .. }
        | tasks::Contract::Approval { .. }
        | tasks::Contract::Report { .. }
        | tasks::Contract::Verdict { .. } => return None,
    };
    let procedure = tasks::Executor::Procedure { connector, code: crate::CHANGE_CODE };
    if connector != forge_connector || parent.executor != procedure {
        return None;
    }
    let person = match parent.requester {
        tasks::Party::Person(person) => person,
        tasks::Party::Task(_) | tasks::Party::Deployment { .. } => return None,
    };
    // A repository revision identifies a project way; stock recipes keep zero.
    (tasks.work(change)?.revision != 0).then_some(person)
}
