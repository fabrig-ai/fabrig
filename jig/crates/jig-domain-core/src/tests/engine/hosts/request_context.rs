//! Decoded requests carry fresh connector facts at take-up.
use super::*;
use jig_domain_contract::{Ask, requests};

fn staged_call(attempt: Token, named_tasks: Box<[u64]>) -> host::In {
    call_naming(attempt, named_tasks, None)
}

fn call_naming(attempt: Token, named_tasks: Box<[u64]>, answers: Option<u64>) -> host::In {
    call(
        attempt,
        b"facts",
        false,
        host::Decoded::Staged {
            completion: 1,
            position: 0,
            connector: CONNECTOR,
            owner: OWNER,
            recorded: answers.is_some(),
            checks: Box::new([]),
            named_tasks,
            answers,
        },
    )
}

#[test]
fn a_call_names_live_and_unknown_tasks_in_order() {
    const LIVE: u64 = 5;
    const UNKNOWN: u64 = 9;
    let (mut engine, mut env, attempt) = assigned();
    env.limits.tasks.references = 2;
    let row = tests::new_row(&engine.core, LIVE, tasks::Funder::Task(1), None);
    fixtures::make_batch(&mut engine.core, &env.limits, tasks::Party::Task(1), Box::new([row]));
    let expected = engine.core.tasks.run_context(LIVE).expect("named live task");
    let handed_down = engine.core.handed_down(LIVE);
    let out = host(&mut engine, &env, FIRST, staged_call(attempt, Box::new([LIVE, UNKNOWN]))).into_boxed();
    let [Request::Ask(CONNECTOR, Ask::Requests(requests::Ask::Call { named_tasks, answering, .. }))] = out.as_ref()
    else {
        panic!("one connector take-up: {out:?}");
    };
    assert_eq!(
        named_tasks.as_ref(),
        &[
            requests::NamedTask { task: LIVE, context: Some(expected), handed_down, live_conversation_requester: None },
            requests::NamedTask { task: UNKNOWN, context: None, handed_down: None, live_conversation_requester: None },
        ]
    );
    assert_eq!(*answering, None, "no question named");
}

const QUESTION: u64 = 11;
const ROOT: u64 = 1;
const OTHER_TASK: u64 = 3;
const ASKER: u64 = 4;
const REQUESTER: u64 = 1;
const OTHER_PERSON: u64 = 2;

#[derive(Debug)]
enum Ticket {
    Open,
    Answered,
    AskedElsewhere,
    AnotherPersonsCredit,
    OfferedToConversation,
    OfferedPastConversation,
    AskerEnded,
    Missing,
}

fn assigned_chat(ticket: &Ticket) -> (Engine, Env<Limits>, Token) {
    let (mut engine, env, attempt) = assigned();
    let root = engine.core.tasks.task(ROOT).unwrap().clone();
    let mut chat = engine.core.tasks.task(RUN.raw()).unwrap().clone();
    let mut other = engine.core.tasks.task(OTHER_TASK).unwrap().clone();
    let mut asker = engine.core.tasks.task(ASKER).unwrap().clone();
    chat.flags.conversation = true;
    chat.requester = tasks::Party::Person(REQUESTER);
    let first = tasks::QuestionAnswerer::Person(REQUESTER);
    let line = chat.activity;
    let heard = tasks::QuestionLine { message: QUESTION, line, answer: None, resolution: None, holding: None };
    let credit = tasks::QuestionCredit {
        number: QUESTION,
        asked: tasks::Party::Task(RUN.raw()),
        answerer: tasks::Party::Person(REQUESTER),
        line: asker.activity,
        offer: None,
        passed: None,
    };
    match ticket {
        Ticket::Open => {
            chat.question_lines = Box::new([heard]);
            asker.questions = Box::new([credit]);
        }
        Ticket::Answered => {
            chat.question_lines = Box::new([tasks::QuestionLine {
                answer: Some(tasks::AnswerLine { task: ASKER, position: asker.activity }),
                resolution: Some(tasks::QuestionResolution { by: first, first, holder: None, notice: None }),
                ..heard
            }]);
        }
        Ticket::AskedElsewhere => {
            // Lookups may resolve by the asker as well as by the original addressee.
            chat.questions = Box::new([tasks::QuestionCredit { asked: tasks::Party::Task(other.number), ..credit }]);
        }
        Ticket::AnotherPersonsCredit => {
            chat.question_lines = Box::new([heard]);
            asker.questions =
                Box::new([tasks::QuestionCredit { answerer: tasks::Party::Person(OTHER_PERSON), ..credit }]);
        }
        Ticket::OfferedToConversation => {
            other.question_lines = Box::new([heard]);
            asker.questions = Box::new([tasks::QuestionCredit {
                asked: tasks::Party::Task(other.number),
                answerer: tasks::Party::Task(other.number),
                offer: Some(offer_to(chat.number, env.wall, QUESTION + 1)),
                ..credit
            }]);
        }
        Ticket::OfferedPastConversation => {
            chat.question_lines = Box::new([heard]);
            asker.questions = Box::new([tasks::QuestionCredit {
                offer: Some(offer_to(other.number, env.wall, QUESTION + 1)),
                ..credit
            }]);
        }
        Ticket::AskerEnded => {
            // No live asker still owns the credit, even if the addressee names the question.
            chat.question_lines = Box::new([heard]);
            fixtures::restore(&mut engine.core, &env.limits, Box::new([root, chat, other]));
            return (engine, env, attempt);
        }
        Ticket::Missing => {}
    }
    let author = if chat.questions.is_empty() { &asker } else { &chat };
    let activity = match author.questions.first() {
        Some(question) => Some((author.number, question.line)),
        None => None,
    };
    fixtures::restore(&mut engine.core, &env.limits, Box::new([root, chat, other, asker]));
    if let Some((asker, position)) = activity {
        remember_question(&mut engine, &env, asker, position, QUESTION);
    }
    (engine, env, attempt)
}

fn remember_question(engine: &mut Engine, env: &Env<Limits>, asker: u64, position: u64, number: u64) {
    assert!(engine.core.remember_question(&tasks::ActivityLine {
        task: asker,
        position,
        at: env.wall,
        line: tasks::Line::Words {
            message: number,
            by: tasks::Party::Task(asker),
            kind: tasks::MessageKind::Question,
            words: b"Where should I look?\n\nHere or there?".as_slice().into(),
        },
    }));
}

fn offer_to(task: u64, wall: Wall, entry: u64) -> tasks::QuestionOffer {
    tasks::QuestionOffer {
        holder: tasks::EscalationHolder::Task(task),
        since: wall,
        relay: Some(tasks::QuestionRelay { entry, words: Box::from(&b"Where?"[..]) }),
        holding: None,
        context: None,
    }
}

fn named_question(engine: &mut Engine, env: &Env<Limits>, attempt: Token) -> Box<[Request]> {
    host(engine, env, FIRST, call_naming(attempt, Box::new([]), Some(QUESTION))).into_boxed()
}

fn assert_asking_task(answering: Option<&requests::Answering>) {
    let Some(requests::Answering { question, asker: Some(asker), words }) = answering else {
        panic!("an open question and its asking task: {answering:?}");
    };
    assert_eq!((*question, asker.task), (QUESTION, ASKER));
    assert_eq!(words.as_deref(), Some(b"Where should I look?\n\nHere or there?".as_slice()));
}

#[test]
fn a_fresh_call_carries_the_open_questions_asking_task() {
    let (mut engine, env, attempt) = assigned_chat(&Ticket::Open);
    let out = named_question(&mut engine, &env, attempt);
    let [
        Request::Ask(
            CONNECTOR,
            Ask::Requests(requests::Ask::Call { disposition: requests::Disposition::Fresh, answering, .. }),
        ),
    ] = out.as_ref()
    else {
        panic!("one fresh connector take-up: {out:?}");
    };
    assert_asking_task(answering.as_ref());
}

#[test]
fn a_decided_call_also_carries_the_open_questions_asking_task() {
    let (mut engine, env, attempt) = assigned_chat(&Ticket::Open);
    engine.core.calls.seed_decision(call_key(attempt), crate::CallPart::Controlled);
    let out = named_question(&mut engine, &env, attempt);
    let [
        Request::AskDecided(
            CONNECTOR,
            requests::Ask::Call { disposition: requests::Disposition::Decided, answering, .. },
            _,
        ),
    ] = out.as_ref()
    else {
        panic!("one decided connector take-up: {out:?}");
    };
    assert_asking_task(answering.as_ref());
}

#[test]
fn a_call_naming_an_unavailable_question_still_goes_to_its_connector() {
    for ticket in [Ticket::Answered, Ticket::AskedElsewhere, Ticket::AnotherPersonsCredit, Ticket::Missing] {
        let (mut engine, env, attempt) = assigned_chat(&ticket);
        let out = named_question(&mut engine, &env, attempt);
        let [Request::Ask(CONNECTOR, Ask::Requests(requests::Ask::Call { answering, .. }))] = out.as_ref() else {
            panic!("one connector take-up for {ticket:?}: {out:?}");
        };
        assert_eq!(
            *answering,
            Some(requests::Answering { question: QUESTION, asker: None, words: None }),
            "{ticket:?}"
        );
    }
}

#[test]
fn a_call_gets_the_asker_as_first_holder_or_current_offer_holder() {
    for ticket in [Ticket::OfferedToConversation, Ticket::OfferedPastConversation] {
        let (mut engine, env, attempt) = assigned_chat(&ticket);
        let out = named_question(&mut engine, &env, attempt);
        let [Request::Ask(CONNECTOR, Ask::Requests(requests::Ask::Call { answering, .. }))] = out.as_ref() else {
            panic!("one connector take-up for {ticket:?}: {out:?}");
        };
        assert_asking_task(answering.as_ref());
    }
}

fn open_questions(engine: &mut Engine, env: &Env<Limits>, task: u64) -> Box<[application::AnswerableQuestion]> {
    let reply = Token::new(32);
    let mut out = step(
        engine,
        env,
        Event::Party(engine::party::In::ReadFacts {
            reply: ReplyTo::new(reply),
            read: application::Read::OpenQuestions { task },
        }),
    );
    let Some(Request::Held(Peer::Application(application::Out::Facts {
        reply: to,
        facts: application::Facts::OpenQuestions(questions),
    }))) = out.pop()
    else {
        panic!("an open questions reply");
    };
    assert_eq!(to.into_token(), reply);
    assert!(out.is_empty(), "the read advances no work");
    questions
}

#[test]
fn open_question_facts_agree_with_the_asker_of_a_host_call() {
    for (ticket, expected) in [
        (Ticket::Open, Some(ASKER)),
        (Ticket::OfferedToConversation, Some(ASKER)),
        (Ticket::OfferedPastConversation, Some(ASKER)),
        (Ticket::Answered, None),
        (Ticket::AskerEnded, None),
        (Ticket::AskedElsewhere, None),
        (Ticket::AnotherPersonsCredit, None),
    ] {
        let (mut engine, env, attempt) = assigned_chat(&ticket);
        engine.core.lifecycle.set_opened_for_test(true);
        let questions = open_questions(&mut engine, &env, RUN.raw());
        let out = named_question(&mut engine, &env, attempt);
        let [Request::Ask(CONNECTOR, Ask::Requests(requests::Ask::Call { answering: Some(answering), .. }))] =
            out.as_ref()
        else {
            panic!("one connector take-up for {ticket:?}: {out:?}");
        };
        if let Some(context) = &answering.asker {
            assert_eq!(Some(context.task), expected, "call for {ticket:?}");
            assert_eq!(
                questions.as_ref(),
                &[application::AnswerableQuestion { number: QUESTION, asker: context.task }],
                "facts for {ticket:?}",
            );
        } else {
            assert_eq!(None, expected, "call for {ticket:?}");
            assert!(questions.is_empty(), "facts for {ticket:?}");
        }
    }
}

#[test]
fn open_question_facts_list_a_heard_pass_and_a_direct_question_oldest_first_once_open() {
    const NEWER: u64 = QUESTION + 2;
    let (mut engine, env, _) = assigned_chat(&Ticket::Open);
    let mut root = engine.core.tasks.task(ROOT).unwrap().clone();
    let chat = engine.core.tasks.task(RUN.raw()).unwrap().clone();
    let mut other = engine.core.tasks.task(OTHER_TASK).unwrap().clone();
    let asker = engine.core.tasks.task(ASKER).unwrap().clone();
    let mut offer = offer_to(RUN.raw(), env.wall, NEWER + 1);
    offer.holding = Some(tasks::HoldingState { heard: Some(tasks::Heard::UNDATED), ..tasks::HoldingState::EMPTY });
    root.question_lines = Box::new([tasks::QuestionLine {
        message: NEWER,
        line: root.activity,
        answer: None,
        resolution: None,
        holding: None,
    }]);
    let position = other.activity;
    other.questions = Box::new([tasks::QuestionCredit {
        number: NEWER,
        asked: tasks::Party::Task(ROOT),
        answerer: tasks::Party::Task(ROOT),
        line: position,
        offer: Some(offer),
        passed: None,
    }]);
    fixtures::restore(&mut engine.core, &env.limits, Box::new([root, chat, other, asker]));
    remember_question(&mut engine, &env, OTHER_TASK, position, NEWER);

    engine.core.lifecycle.set_opened_for_test(false);
    assert!(open_questions(&mut engine, &env, RUN.raw()).is_empty());
    engine.core.lifecycle.set_opened_for_test(true);
    assert!(open_questions(&mut engine, &env, ROOT).is_empty(), "the root is not a conversation");
    assert!(open_questions(&mut engine, &env, u64::MAX).is_empty(), "an unknown task has no questions");
    let questions = open_questions(&mut engine, &env, RUN.raw());
    assert_eq!(
        questions.as_ref(),
        &[
            application::AnswerableQuestion { number: QUESTION, asker: ASKER },
            application::AnswerableQuestion { number: NEWER, asker: OTHER_TASK },
        ],
    );
}

#[test]
fn an_oversized_call_task_list_is_refused_and_dropped() {
    const NO_REFERENCES: u32 = 0;
    const ONE_REFERENCE: u32 = 1;
    const UNKNOWN: u64 = 9;
    for (references, tasks) in
        [(NO_REFERENCES, [RUN.raw()].as_slice()), (ONE_REFERENCE, [RUN.raw(), UNKNOWN].as_slice())]
    {
        let (mut engine, mut env, attempt) = assigned();
        env.limits.tasks.references = references;
        let out = host(&mut engine, &env, FIRST, staged_call(attempt, tasks.into())).into_boxed();
        let [
            Request::Ask(CONNECTOR, Ask::Requests(requests::Ask::Drop { owner: OWNER })),
            Request::Now(Peer::Host(
                FIRST,
                Down::Relayed {
                    answer: Some(SettledCall { answer: SettledAnswer::Host { error: true, body }, .. }),
                    ..
                },
            )),
        ] = out.as_ref()
        else {
            panic!("oversized staged call must not be taken up with {references} references: {out:?}");
        };
        assert_eq!(body.as_ref(), b"too many named tasks");
    }
}

#[test]
fn a_decoded_ask_names_the_live_task_at_take_up() {
    let (mut engine, env, attempt) = assigned();
    let input = ask(
        attempt,
        host::Asked::Staged {
            connector: CONNECTOR,
            owner: OWNER,
            named_tasks: Box::new([RUN.raw()]),
            workspace: false,
        },
    );
    let out = host(&mut engine, &env, FIRST, input).into_boxed();
    let [Request::Ask(CONNECTOR, Ask::Requests(requests::Ask::Asked { named_tasks, caller, .. }))] = out.as_ref()
    else {
        panic!("one take-up: {out:?}");
    };
    assert_eq!(
        named_tasks.as_ref(),
        &[requests::NamedTask {
            task: RUN.raw(),
            context: Some(caller.context.clone()),
            handed_down: Some(caller.delegation.clone()),
            live_conversation_requester: None
        }]
    );
}

#[test]
fn the_caller_gets_its_projects_tail_priority() {
    for (tracked, other, expected) in [(None, None, 0), (Some(0), Some(4), 5), (Some(0), Some(u32::MAX), u32::MAX)] {
        let (mut engine, env, attempt) = assigned();
        let mut root = engine.core.tasks.task(1).expect("caller's project root").clone();
        let mut caller = engine.core.tasks.task(RUN.raw()).expect("caller").clone();
        let third = engine.core.tasks.task(3).expect("third task").clone();
        let fourth = engine.core.tasks.task(4).expect("fourth task").clone();
        root.tracked = other;
        caller.tracked = tracked;
        fixtures::restore(&mut engine.core, &env.limits, Box::new([root, caller, third, fourth]));
        let out = host(&mut engine, &env, FIRST, staged_call(attempt, Box::new([]))).into_boxed();
        let [Request::Ask(CONNECTOR, Ask::Requests(requests::Ask::Call { caller, .. }))] = out.as_ref() else {
            panic!("one connector take-up: {out:?}");
        };
        assert_eq!(caller.tail_priority, expected, "priorities {tracked:?} and {other:?}");
    }
}

#[test]
fn a_surviving_attempts_ask_carries_requested_workspace_inputs() {
    let (mut engine, env, attempt) = assigned();
    let expected = crate::routing::run::briefs::reattached(&engine.core, &env, RUN.raw(), attempt.raw())
        .expect("live workspace inputs");
    let out = host(
        &mut engine,
        &env,
        FIRST,
        ask(
            attempt,
            host::Asked::Staged { connector: CONNECTOR, owner: OWNER, named_tasks: Box::new([]), workspace: true },
        ),
    )
    .into_boxed();
    let [Request::Ask(CONNECTOR, Ask::Requests(requests::Ask::Asked { workspace: Some(found), .. }))] = out.as_ref()
    else {
        panic!("the admitted ask carries the surviving attempt's preparation: {out:?}");
    };
    assert_eq!(found.as_ref(), &expected);
    assert_eq!((found.task, found.attempt), (RUN.raw(), attempt.raw()));
    assert!(found.workspace_policy.is_some(), "an agent's workspace policy reaches the connector");
}
