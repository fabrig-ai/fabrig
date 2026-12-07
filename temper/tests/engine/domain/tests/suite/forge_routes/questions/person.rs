//! A person's change asks them (temper/docs/design/domain/forge/change/questions.md, 1).
use super::{replies, row, wait_answer};
use crate::forge_routes::{World, engine, forge_top, live_task, milestones, people, reviews, tasks, ways};
use jig_domain_contract::{ops::Op, requests::ApplicationScope};
use temper_client_protocol_wire::v1 as wire;
use temper_engine_domain_forge_change::Route;

// The stock change funds both the producer and its gates.
const BUDGET: u64 = 95_000;
const WAY: &[u8] = b"change";
const PERSON: u64 = 1;
const PROJECT: u32 = 1;
const START: u8 = 101;
const ASK: u64 = 1;
const RESPOND: u8 = 102;
const QUESTION: &str = "Question: Which file?\nChoice: a (recommended)\nChoice: b";
const ANSWER: &[u8] = b"Use b";

fn start() -> (World, u64, engine::Assignment) {
    let mut world = ways::world();
    let mut request = ways::start_request(BUDGET, b"Improve the example");
    request.way = Some(WAY.into());
    let outcome = ways::application(&mut world, START, wire::Request::StartWork(request));
    let forge_top::WorkOutcome::Started { task, source, .. } = outcome else { panic!("start: {outcome:?}") };
    assert!(source.starts_with(b"stock at temper-engine "), "expected stock, got {source:?}");
    let producer = reviews::producer_for(&mut world, task);
    (world, task, producer)
}

fn ask(world: &mut World, change: u64, producer: &engine::Assignment) -> (u64, u64) {
    let question = world.producer_question(producer, ASK, QUESTION.as_bytes());
    let person_task = ways::until(world, "the change's person task", |world| {
        live_task(world, change)
            .delegates
            .iter()
            .copied()
            .find(|&child| matches!(live_task(world, child).executor(), tasks::Executor::Person(_)))
    });
    (question, person_task)
}

fn respond(world: &mut World, op: Op) -> people::Outcome {
    milestones::ask(world, RESPOND, people::PartyIntent::one(ApplicationScope::Project(PROJECT), op))
}

fn assert_answer(mut world: World, change: u64, producer: u64, question: u64, expected: &[u8]) {
    wait_answer(&mut world, producer, change);
    let replies = replies(&world, producer, change);
    let [answer] = replies.as_slice() else { panic!("expected one answer, got {replies:?}") };
    assert_eq!((&answer.kind, answer.words.as_ref()), (&tasks::MessageKind::Answer { question }, expected));
    world.close();
}

#[test]
fn a_persons_change_relays_their_answer_to_its_producer() {
    let (mut world, change, producer) = start();
    assert_eq!(live_task(&world, change).requester, tasks::Party::Person(PERSON));
    assert_eq!(row(&world, change).questions.route, Route::Up);
    assert_ne!(live_task(&world, producer.task).authority.tools.0 & jig_domain_core::ToolFamilies::JIG.message.0, 0);
    let (question, task) = ask(&mut world, change, &producer);
    let card = live_task(&world, task);
    assert_eq!(card.requester, tasks::Party::Task(change));
    assert_eq!(card.executor(), tasks::Executor::Person(tasks::PersonAddress::Person(PERSON)));
    assert_eq!(card.spec.words.as_ref(), format!("Change {change} asks (question {question}): {QUESTION}").as_bytes());
    let revision = card.revisions.person;
    let outcome = respond(
        &mut world,
        Op::AnswerPerson { task, revision, result: people::PersonResult::Report { words: ANSWER.into() } },
    );
    assert_eq!(outcome, people::Outcome::PersonAnswered { task });
    assert_answer(world, change, producer.task, question, ANSWER);
}

#[test]
fn a_cancelled_person_task_relays_no_answer_to_its_producer() {
    let (mut world, change, producer) = start();
    let (question, task) = ask(&mut world, change, &producer);
    let outcome = respond(&mut world, Op::Cancel { task, reason: b"No answer".as_slice().into(), grace: None });
    assert_eq!(outcome, people::Outcome::Cancelled { task });
    assert_answer(world, change, producer.task, question, b"The change's person gave no answer.");
}
