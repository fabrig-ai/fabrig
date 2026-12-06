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
                offer: Some(offer_to(chat.number, env.wall)),
                ..credit
            }]);
        }
        Ticket::OfferedPastConversation => {
            chat.question_lines = Box::new([heard]);
            asker.questions =
                Box::new([tasks::QuestionCredit { offer: Some(offer_to(other.number, env.wall)), ..credit }]);
        }
        Ticket::Missing => {}
    }
    let has_credit = !asker.questions.is_empty();
    let position = asker.activity;
    fixtures::restore(&mut engine.core, &env.limits, Box::new([root, chat, other, asker]));
    if has_credit {
        assert!(engine.core.remember_question(&tasks::ActivityLine {
            task: ASKER,
            position,
            at: env.wall,
            line: tasks::Line::Words {
                message: QUESTION,
                by: tasks::Party::Task(ASKER),
                kind: tasks::MessageKind::Question,
                words: b"Where should I look?\n\nHere or there?".as_slice().into(),
            },
        }));
    }
    (engine, env, attempt)
}

fn offer_to(task: u64, wall: Wall) -> tasks::QuestionOffer {
    tasks::QuestionOffer {
        holder: tasks::EscalationHolder::Task(task),
        since: wall,
        relay: Some(tasks::QuestionRelay { entry: QUESTION + 1, words: Box::from(&b"Where?"[..]) }),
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
