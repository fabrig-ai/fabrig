//! A task's live decision for its person (temper/docs/design/domain/forge/attention.md, 5–6).
use super::{CallAnswer, CallKey, Decision, Domain, Env, Limits, ReplyTo, Work, decide_call, forge};
use alloc::boxed::Box;
use jig_domain_contract::ops::Parameter;
use jig_domain_core_vocabulary::tasks;
use temper_engine_domain_translate::copy_decisions;
use temper_protocol_reaches::Classes;

/// Text parameter of the work's recipes (temper/docs/design/domain/ways/README.md, 6).
const WORK_CLASSES: u32 = 1;

#[expect(clippy::too_many_arguments, reason = "the staged question's facts accompany the named call")]
pub(crate) fn call(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    to: ReplyTo,
    key: CallKey,
    call: forge::DecidedCall,
    context: &tasks::RunContext,
    answering: Option<&jig_domain_contract::requests::Answering>,
) {
    let mut question = None;
    let mut classes_from = context;
    let mut force = always(&context.spec.words);
    let party = if call.answers.is_some() {
        let answering = answering.expect("jig judges the staged question with the call");
        match copy_decisions::chat_question(&domain.forge, context, answering) {
            Ok((party, asker, answer)) => {
                force |= always(&asker.spec.words);
                classes_from = asker;
                let words = answering.words.as_deref().expect("admitted question carries its words");
                question = Some((answer, words.into()));
                Some(party)
            }
            Err(feedback) => {
                decide_call(
                    domain,
                    env,
                    decision,
                    to,
                    key,
                    CallAnswer::Decided { took: None, reach: None, feedback: Some(feedback) },
                );
                return;
            }
        }
    } else {
        caller_person(domain.config.forge_connector, context, Some(&domain.forge))
    };
    let Some(party) = party else {
        decide_call(domain, env, decision, to, key, CallAnswer::Decided { took: None, reach: None, feedback: None });
        return;
    };
    let work_classes = match work_classes(classes_from) {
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
        always: force,
        work_classes,
        answering: question,
        call,
    }));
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
    match question {
        Some(QuestionDecision::Answer { asker, question, words }) => {
            let right = to.into_token();
            let project = super::call_project(domain, key, right).expect("the admitted call's project");
            let input = super::core::engine::host::Hosting::ApplicationAnswer {
                to: ReplyTo::new(right),
                key,
                project,
                asker,
                question,
                words,
            };
            let routed = super::forge_route::step_engine(domain, env, super::core::Event::Hosting(input));
            if let Some(part) = written_part(&routed, key) {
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
        Some(QuestionDecision::Ask { asker, question, words }) => {
            card(domain, env, decision, to, key, reach.expect("a judged ask has reach"), asker, question, words);
            return;
        }
        None => {}
    }
    decide_call(domain, env, decision, to, key, CallAnswer::Decided { took, reach, feedback: None });
}

#[expect(clippy::too_many_arguments, reason = "the named request and its card cross together")]
fn card(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    to: ReplyTo,
    key: CallKey,
    reach: temper_protocol_reaches::Reach,
    asker: u64,
    question: u64,
    words: Box<[u8]>,
) {
    use super::core::CallPart;
    use forge::DecidedFeedback as Feedback;
    let right = to.into_token();
    let project = super::call_project(domain, key, right).expect("the admitted call's project");
    let input = super::core::engine::host::Hosting::ApplicationCard {
        to: ReplyTo::new(right),
        key,
        project,
        asker,
        question,
        words,
    };
    let routed = super::forge_route::step_engine(domain, env, super::core::Event::Hosting(input));
    let part = written_part(&routed, key);
    let feedback = if let Some(CallPart::Carded { asker, question, task }) = part {
        let row = forge::ChatCard { chat: key.task, card: *task, asker: *asker, question: *question, reach };
        domain.forge.keep_chat_card(row);
        super::save(
            decision,
            &env.limits,
            super::Write::Save(super::Record::Forge { row: Box::new(forge::Stored::ChatCard(row)) }),
        );
        super::copy_marks::work_changed(domain, row.chat);
        Some(Feedback::Carded { question: *question, task: *task })
    } else if let Some(CallPart::CardRefused { question, why }) = part {
        Some(Feedback::Uncarded { question: *question, why: card_why(*why) })
    } else {
        None
    };
    if let Some(feedback) = feedback {
        let answer = CallAnswer::Decided { took: None, reach: Some(reach), feedback: Some(feedback) };
        assert!(super::keep_connector_answer(domain, key, answer) == Ok(None), "reserved named decision payload");
    }
    super::route_engine_requests(domain, env, decision, routed);
}

fn card_why(why: super::core::CardRefusal) -> forge::CardWhy {
    use super::core::CardRefusal;
    use forge::CardWhy;
    match why {
        CardRefusal::NoPerson => CardWhy::NoPerson,
        CardRefusal::Closing => CardWhy::Closing,
        CardRefusal::Held => CardWhy::Held,
        CardRefusal::NotOpen => CardWhy::NotOpen,
        CardRefusal::NotHeld => CardWhy::NotHeld,
        CardRefusal::Linked { .. } => CardWhy::Linked,
        CardRefusal::Room => CardWhy::Room,
    }
}

fn written_part(outputs: &skein_lib::Queue<super::core::Request>, key: CallKey) -> Option<&super::core::CallPart> {
    for output in outputs {
        if let super::core::Request::Write(super::store::Write::Save(super::core::Record::Core(
            super::core::CoreRecord::Call(row),
        ))) = output
            && row.key == key
        {
            return Some(&row.part);
        }
    }
    None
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

pub(crate) fn person(connector: u16, row: &tasks::RunContext) -> Option<u64> {
    caller_person(connector, row, None)
}

/// The copy route belongs to `decided`, not the other tools using the caller's person.
fn caller_person(connector: u16, row: &tasks::RunContext, copies: Option<&forge::Domain>) -> Option<u64> {
    match row.requester {
        tasks::Party::Person(person) => Some(person),
        tasks::Party::Deployment { .. } => None,
        tasks::Party::Task(_) => {
            let parent = row.lineage.first()?;
            if tasks::gathering::executor(parent.executor) {
                return match parent.requester {
                    tasks::Party::Person(person) => Some(person),
                    tasks::Party::Task(chat) => {
                        let ancestor = row.lineage.get(1)?;
                        if ancestor.task == chat && ancestor.flags.conversation {
                            requesting_person(ancestor.requester)
                        } else {
                            None
                        }
                    }
                    tasks::Party::Deployment { .. } => None,
                };
            }
            let change = tasks::Executor::Procedure { connector, code: super::forge_route::CHANGE_CODE };
            if parent.executor == change {
                return change_person(row, parent, copies);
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
fn change_person(
    builder: &tasks::RunContext,
    parent: &jig_domain_contract::ops::AncestorContext,
    copies: Option<&forge::Domain>,
) -> Option<u64> {
    let tasks::Contract::Change { connector, kind: 2, .. } = builder.contract else { return None };
    if parent.executor != (tasks::Executor::Procedure { connector, code: super::forge_route::CHANGE_CODE })
        || parent.work.as_ref()?.revision == 0
    {
        return None;
    }
    match parent.requester {
        tasks::Party::Person(person) => Some(person),
        tasks::Party::Task(task) => {
            let chat = builder.served_chat?;
            if chat.task != task {
                return None;
            }
            copies?.copy(task)?;
            requesting_person(chat.requester)
        }
        tasks::Party::Deployment { .. } => None,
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
