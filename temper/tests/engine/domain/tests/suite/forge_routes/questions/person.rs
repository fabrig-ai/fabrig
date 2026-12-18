//! A person's change asks them (temper/docs/design/domain/forge/change/questions.md, 1).
use super::row;
use crate::forge_routes::{
    Key, Record, World, engine, forge_top, goal_landing, live_task, milestones, park_after_turn, people, reviews,
    tasks, ways,
};
use jig_domain_contract::{ops::Op, requests::ApplicationScope};
use temper_client_protocol_wire::v1 as wire;
use temper_engine_domain_forge_change::{Delegate, State};

// The stock change funds both the producer and its gates.
const BUDGET: u64 = 95_000;
const WAY: &[u8] = b"change";
const PROJECT: u32 = 1;
const START: u8 = 101;
const ASK: u64 = 1;
const RESPOND: u8 = 102;
const QUESTION: &str = "Question: Which file?\nChoice: a (recommended)\nChoice: b";
// One ordinary member fills the create batch; the card is apart.
const BATCH: u32 = 1;

fn start() -> (World, u64, engine::Assignment) {
    let mut world = ways::world();
    let task = start_change(&mut world);
    let producer = reviews::producer_for(&mut world, task);
    (world, task, producer)
}

fn start_change(world: &mut World) -> u64 {
    let mut request = ways::start_request(BUDGET, b"Improve the example");
    request.way = Some(WAY.into());
    let outcome = ways::application(world, START, wire::Request::StartWork(request));
    let forge_top::WorkOutcome::Started { task, source, .. } = outcome else { panic!("start: {outcome:?}") };
    assert!(source.starts_with(b"stock at temper-engine "), "expected stock, got {source:?}");
    task
}

fn ask(world: &mut World, change: u64, producer: &engine::Assignment) -> (u64, u64) {
    let question = world.producer_question(producer, ASK, QUESTION.as_bytes());
    (question, wait_card(world, change))
}

pub(in crate::forge_routes) fn wait_card(world: &mut World, change: u64) -> u64 {
    ways::until(world, "the change's card", |world| {
        live_task(world, change)
            .delegates
            .iter()
            .copied()
            .find(|&child| matches!(live_task(world, child).executor(), tasks::Executor::Person(_)))
    })
}

pub(in crate::forge_routes) fn assert_card_link(world: &World, change: u64, asker: u64, question: u64, card: u64) {
    assert_eq!(live_task(world, card).card, Some(tasks::CardLink { asker, question }));
    let holding = live_task(world, change)
        .question_lines
        .iter()
        .find(|line| line.message == question)
        .and_then(|line| line.holding.as_ref())
        .expect("the change holds the producer's question");
    assert_eq!(holding.escalated, Some(tasks::AskedAbove::Task(card)));
}

#[test]
fn a_step_records_its_delegate_and_card_separately() {
    let mut world = ways::configured_world();
    world.adopt();
    world.work_answers = Some(Vec::new());
    ways::until(&mut world, "the initial home read", |world| {
        world.root.project_temper_revision(PROJECT).filter(|row| row.number > 0).map(|_| ())
    });
    let change = start_change(&mut world);
    let asker = ways::until(&mut world, "the first producer", |world| {
        world.store.change(change)?.delegate.map(|(task, _)| task)
    });
    world.drain_cut();
    // Restore a cut with both a queued question and a delegate due, with no worker holding the writer.
    let mut saved = row(&world, change);
    saved.change.state = State::Producing { requested: false };
    world
        .store
        .seed(Box::new([Record::Forge { row: Box::new(forge_top::Stored::Change(Box::new(saved))) }]), Box::new([]));
    let question = world.seed_delegate_message(asker, QUESTION.as_bytes(), tasks::MessageKind::Question);
    world.env.limits.tasks.batch = BATCH;
    world.restart_same();
    let card = wait_card(&mut world, change);
    let saved = row(&world, change);
    let (delegate, kind) = saved.delegate.expect("change delegate");
    assert_eq!(kind, Delegate::Produce);
    assert_ne!(delegate, asker, "the step made a replacement");
    assert!(matches!(live_task(&world, delegate).executor(), tasks::Executor::Agent { .. }));
    for child in [delegate, card] {
        let key = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(child)));
        assert!(world.changed_tasks.contains(&key), "task {child} was saved in the card's creation commit");
    }
    let head = saved.questions.open.first().expect("the relayed head");
    assert_eq!((head.number, head.person), (question, Some(card)));
    world.close();
}

fn respond(world: &mut World, op: Op) -> people::Outcome {
    milestones::ask(world, RESPOND, people::PartyIntent::one(ApplicationScope::Project(PROJECT), op))
}

#[test]
fn cancelling_the_producer_cancels_its_card_without_answering() {
    let (mut world, change, producer) = start();
    let (question, card) = ask(&mut world, change, &producer);
    let outcome = respond(
        &mut world,
        Op::Cancel { task: producer.task, reason: b"Stop the asker".as_slice().into(), grace: None },
    );
    assert_eq!(outcome, people::Outcome::Cancelled { task: producer.task });
    park_after_turn(&mut world, &producer, None, 0);
    let phase = ways::until(&mut world, "the cancelled card", |world| {
        goal_landing::ended(world, card).map(|ended| ended.phase.clone())
    });
    assert!(matches!(phase, tasks::Phase::Ended(tasks::Ending::Cancelled { .. })));
    ways::until(&mut world, "the dropped question", |world| row(world, change).questions.open.is_empty().then_some(()));
    assert!(!world.store.rows.values().any(|record| matches!(record,
        Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Activity(line)))
            if line.task == producer.task && matches!(line.line, tasks::Line::Words {
                by: tasks::Party::Task(sender), kind: tasks::MessageKind::Answer { question: answered }, ..
            } if sender == change && answered == question))));
    world.close();
}
