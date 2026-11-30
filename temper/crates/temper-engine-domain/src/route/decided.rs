//! A task's live decision for its person (temper/docs/design/domain/forge/attention.md, 5–6).
use super::{CallAnswer, CallKey, Decision, Domain, Env, Limits, ReplyTo, Work, decide_call, forge};
use alloc::boxed::Box;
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
    // With no answers member the ordinary decision still uses the caller's own context.
    let (party, project, asker, answered) = match call.answers {
        Some(question) => match chat_question(domain, env.limits.tasks.depth, key.task, question) {
            Ok((party, project, answered)) => (party, project, answered.asker, Some(answered)),
            Err(feedback) => {
                decide_call(
                    domain,
                    &env.limits,
                    decision,
                    to,
                    key,
                    CallAnswer::Decided { took: None, reach: None, feedback: Some(feedback) },
                );
                return;
            }
        },
        None => {
            let (Some(party), Some(context)) = (person(domain, key.task), tasks.delegation(key.task)) else {
                decide_call(
                    domain,
                    &env.limits,
                    decision,
                    to,
                    key,
                    CallAnswer::Decided { took: None, reach: None, feedback: None },
                );
                return;
            };
            (party, context.project, key.task, None)
        }
    };
    let work_classes = match work_classes(tasks, asker) {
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
        project,
        task: key.task,
        always: always(domain, key.task) || (answered.is_some() && always(domain, asker)),
        work_classes,
        answered,
        call,
    }));
}

/// The stock copy chat's Message grant admits just the question form of this tool.
pub(super) fn denied(domain: &Domain, key: CallKey, answers: Option<u64>) -> Option<super::core::CallPart> {
    let core = domain.engine.core();
    if let Some(row) = core.tasks.task(key.task)
        && row.executor == (tasks::Executor::Agent { charter: 17 })
        && domain.forge.copy(key.task).is_some()
        && let Some(charter) = core.charter(17)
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
            return Some(super::core::CallPart::ToolDenied {
                answer: jig_domain_authority::Answer::Refuse,
                findings: Box::new([jig_domain_authority::Finding::Tool]),
            });
        }
    }
    core.authorize_tool(key, super::core::ToolKind::Control)
}

fn chat_question(
    domain: &Domain,
    depth: u32,
    chat: u64,
    question: u64,
) -> Result<(u64, u32, forge::DecisionAnswer), forge::DecidedFeedback> {
    use forge::DecidedFeedback as Feedback;
    let core = domain.engine.core();
    let copy = domain.forge.copy(chat).ok_or(Feedback::NotCopy)?;
    let row = core.tasks.task(chat).ok_or(Feedback::NotCopy)?;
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
    if domain.forge.judged_question(project, chat, question) {
        return Err(Feedback::AlreadyJudged(question));
    }
    let head = domain.forge.question_head(asker);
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

/// Settle the admitted question before routing jig's writes. Its part is jig's own; the
/// complementary decided payload is saved with it and supplies the reply on replay.
#[expect(clippy::too_many_arguments, reason = "the named request and its judgement are routed together")]
pub(super) fn judged(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    to: ReplyTo,
    key: CallKey,
    took: Option<Box<[u8]>>,
    reach: Option<temper_protocol_reaches::Reach>,
    question: Option<forge::QuestionDecision>,
) {
    use forge::{DecidedFeedback as Feedback, QuestionDecision};
    let feedback = match question {
        Some(QuestionDecision::Answer { asker, question, words }) => {
            let token = to.into_token();
            if let Some(answer) = domain.engine.core().run_answer(key, ReplyTo::new(token), asker, question, words) {
                let routed = super::forge_route::step_engine(domain, env, super::In::Hosting(answer));
                if let Some(super::core::CallReplay::Core(part)) = domain.engine.core().replay_call(key) {
                    let feedback = if let super::core::CallPart::Sent { .. } = part {
                        Feedback::Answered { asker, question }
                    } else if let super::core::CallPart::MessageRefused(problem) = part
                        && let tasks::Refusal::QuestionAnswered { .. } = problem.why
                    {
                        Feedback::Meanwhile(question)
                    } else {
                        Feedback::NotSent(question)
                    };
                    let answer = CallAnswer::Decided { took, reach, feedback: Some(feedback) };
                    assert!(
                        super::keep_connector_answer(domain, key, answer) == Ok(None),
                        "reserved named decision payload"
                    );
                }
                super::route_engine_requests(domain, env, decision, routed);
                return;
            }
            decide_call(
                domain,
                &env.limits,
                decision,
                ReplyTo::new(token),
                key,
                CallAnswer::Decided { took, reach, feedback: Some(Feedback::NotSent(question)) },
            );
            return;
        }
        Some(QuestionDecision::Suggest { question, choice }) => Some(Feedback::Suggested { question, choice }),
        None => None,
    };
    decide_call(domain, &env.limits, decision, to, key, CallAnswer::Decided { took, reach, feedback });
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
                    tasks::Party::Task(_) => chat_person(tasks, requester),
                    tasks::Party::Deployment { .. } => None,
                };
            }
            if let Some(person) = change_person(domain, row, requester, parent) {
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

fn always(domain: &Domain, task: u64) -> bool {
    let Some(row) = domain.engine.core().tasks.task(task) else { return false };
    let words = row.spec.words.as_ref();
    words == b"Asks: always"
        || words.starts_with(b"Asks: always\n")
        || words.ends_with(b"\nAsks: always")
        || skein_lib::bytes::find(words, b"\nAsks: always\n").is_some()
}
