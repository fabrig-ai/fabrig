//! P85's symptom: a held relay answer accounts to its requester, then reaches its asker.
//! temper/docs/design/domain/forge/change/questions.md, 1.
use crate::forge_routes::{live_task, questions};
use jig_domain_core::{
    Bound, Thing, Unbounded, Wait, WaitKind, WaitObject,
    documents::Document,
    reads::{self, WaitQuery},
};
use jig_domain_tasks::{MessageKind, Party};
use temper_client_protocol_wire::waits::{CHANGE_PRODUCING, THING_TASK};
use temper_engine_domain_world::forge_routes::World;

#[test]
fn a_held_answer_tells_its_requester() {
    // The shared fixture runs 200 ticks after the answer, with a sibling still pending.
    let mut story = questions::existing_sibling_question();
    let dependency = story.dependency.to_string();
    let inbox = &live_task(&story.world, story.requester.task).inbox;
    let told = inbox.iter().any(|message| {
        let words = std::str::from_utf8(&message.words).expect("relay words are UTF-8").to_lowercase();
        message.from == Party::Task(story.change)
            && message.kind == MessageKind::Words
            && words.split(|c: char| !c.is_ascii_alphanumeric()).any(|word| word == dependency)
            && words.contains("answer")
            && (words.contains("held") || words.contains("wait"))
    });
    let heard = inbox.clone();
    // Run the release even when the notice is missing: the shared helper checks the
    // resumed producer's answer, question number and landed base, then both landings.
    questions::land_sibling_and_resume(&mut story);
    assert!(told, "requester was not told that sibling {} holds its answer: {heard:?}", story.dependency);
}

#[test]
fn a_held_answer_is_listed_before_the_producers_delegate_wait() {
    let mut story = questions::existing_sibling_question();
    let change = story.change;
    let producer = story.producer.task;
    let project = live_task(&story.world, change).project;
    let since = questions::held_since(&story);
    let mut things = skein_lib::List::with_capacity(2);
    things.push(Thing { what: 13, number: story.relay_number, owner: None }).expect("held answer");
    things.push(Thing { what: THING_TASK, number: story.dependency, owner: None }).expect("blocker");
    let object = WaitObject::Procedure { step: CHANGE_PRODUCING, things };
    super::renew_sign_in(&mut story.world);
    let waits = project_waits(&mut story.world, project);
    let reports: Vec<_> = waits.iter().filter(|wait| wait.task == change && wait.kind == WaitKind::Step).collect();
    let [report] = reports.as_slice() else { panic!("one reported step wait at change {change}: {waits:?}") };
    assert_eq!(report.object, object);
    assert_eq!(report.since, since);
    assert_eq!(report.bound, Bound::None(Unbounded::Behind(story.dependency)));
    assert!(waits.iter().any(|wait| wait.task == producer
        && wait.kind == WaitKind::Question
        && wait.object == WaitObject::Question { number: story.question, answerer: change }));

    let reads::Answer::Document(document) = story.world.party_read(reads::Read::Task { task: change }) else {
        panic!("change document")
    };
    let Document::Task(task) = *document else { panic!("task document") };
    let first = task.wait.expect("the change has a first wait");
    assert_eq!(
        (first.task, first.kind, first.object),
        (change, WaitKind::Dependency, WaitObject::Task(story.dependency))
    );
    let held = task.waits.iter().position(|wait| wait == *report).expect("held answer among the change's own waits");
    let delegated = task
        .waits
        .iter()
        .position(|wait| wait.kind == WaitKind::Delegate && wait.object == WaitObject::Task(producer))
        .expect("producer among the change's own waits");
    assert!(held < delegated, "held answer comes before its producer: {:?}", task.waits);

    questions::resume_after_sibling_lands(&mut story);
    super::renew_sign_in(&mut story.world);
    let after = project_waits(&mut story.world, project);
    assert!(!after.iter().any(|wait| wait.task == change && wait.object == object));
}

fn project_waits(world: &mut World, project: u32) -> Vec<Wait> {
    let query = WaitQuery { project, kind: None, party: None, due: None };
    let mut after = None;
    let mut waits = Vec::new();
    loop {
        let answer = world.party_read(reads::Read::Waits { query, after: after.clone() });
        let reads::Answer::Waits(page) = answer else { panic!("project waits: {answer:?}") };
        waits.extend(page.rows.iter().map(|row| row.wait.clone()));
        let Some(next) = page.after else { return waits };
        assert_ne!(after.as_ref(), Some(&next), "cursor advances");
        after = Some(next);
    }
}
