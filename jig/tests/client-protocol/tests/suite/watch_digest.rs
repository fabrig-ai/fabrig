//! Held documents across a lost watch and a cold engine.
use jig_client::{Ask, Asker, Handle, Key, Latest, Link, State, Watchable, contract as c};
use jig_client_protocol_world::{
    client::{Story, WatchRecords},
    fixtures,
};
use skein_lib::Duration;

const WATCH: Handle = Handle { asker: Asker::JIG, number: 81 };
const WAIT: Duration = Duration::from_secs(1);
const CHANGE: Key = Key { asker: Asker::JIG, number: 82 };

fn task_story() -> (Story, u64) {
    let mut story = Story::live(fixtures::SEED);
    let task = story.running_task();
    (story, task)
}

fn watch_task(story: &mut Story, task: u64) -> c::Task {
    story.observe_watch_records();
    story.watch(WATCH, Watchable::Jig(c::Subject::Task { task }));
    assert!(story.run_until(live, WAIT));
    task_document(story).clone()
}

fn live(story: &Story) -> bool {
    story.client.document(WATCH).is_some_and(|document| document.state == State::Live)
}

fn task_document(story: &Story) -> &c::Task {
    let Some(Latest::Jig(c::Delivery::Task(task))) = story.client.document(WATCH).expect("task handle").latest else {
        panic!("task document");
    };
    task
}

fn cut(story: &mut Story) {
    story.cut_stream();
    assert!(story.run_until(|s| s.client.link().state == Link::Offline, WAIT));
    assert_eq!(story.client.document(WATCH).expect("retained handle").state, State::Behind);
}

#[test]
fn a_reopened_task_is_unchanged_and_both_handles_are_told() {
    let (mut story, task) = task_story();
    let held = watch_task(&mut story, task);
    let shared = Handle { number: 83, ..WATCH };
    story.watch(shared, Watchable::Jig(c::Subject::Task { task }));
    cut(&mut story);
    let notices = (story.changed(WATCH), story.changed(shared));
    assert!(story.run_until(live, WAIT));
    assert_eq!(story.watch_records(), &WatchRecords { whole: 1, unchanged: 1 });
    assert_eq!(task_document(&story), &held);
    assert_eq!(story.client.document(shared), story.client.document(WATCH));
    assert_eq!((story.changed(WATCH), story.changed(shared)), (notices.0 + 1, notices.1 + 1));
}

#[test]
fn a_task_changed_during_the_outage_is_reopened_with_a_whole_document() {
    let (mut story, task) = task_story();
    story.add_second_client();
    let held = watch_task(&mut story, task);
    cut(&mut story);
    story.send_second(CHANGE, tracked(task, 55));
    assert!(story.run_until(|s| !s.second().answered(CHANGE).is_empty(), WAIT));
    assert!(!live(&story), "the other client committed before reopening");
    assert!(story.run_until(live, WAIT));
    assert_eq!(story.watch_records(), &WatchRecords { whole: 2, unchanged: 0 });
    assert_ne!(task_document(&story), &held);
    assert_eq!(task_document(&story).priority, Some(55));
}

#[test]
fn a_reopened_project_query_cannot_reuse_a_document_after_role_loss() {
    let mut story = Story::live(fixtures::SEED);
    story.observe_watch_records();
    story.watch(WATCH, Watchable::Jig(c::Subject::Tasks { query: fixtures::task_query(fixtures::PROJECT), window: 2 }));
    assert!(story.run_until(live, WAIT));
    cut(&mut story);
    story.set_roles(fixtures::PROJECT, Box::new([]));
    assert!(story.run_until(|s| s.client.document(WATCH).is_some_and(|d| d.state == State::Ended), WAIT));
    assert_eq!(story.watch_records(), &WatchRecords { whole: 1, unchanged: 0 });
}

#[test]
fn a_cold_engine_answers_unchanged_using_the_reopened_task_digest() {
    let (mut story, task) = task_story();
    let held = watch_task(&mut story, task);
    story.restart_engine(Duration::from_millis(50));
    assert!(story.run_until(|s| s.watch_records().whole + s.watch_records().unchanged == 2 && live(s), WAIT));
    assert_eq!(story.watch_records(), &WatchRecords { whole: 1, unchanged: 1 });
    assert_eq!(task_document(&story), &held);
}

#[test]
fn an_equal_document_from_the_test_connector_is_not_streamed() {
    use jig_client_test_domain::family as f;
    let mut story = Story::live(fixtures::SEED);
    let scope = c::Scope::Project(fixtures::PROJECT);
    let subject = f::Subject { scope: f::Scope::Project(fixtures::PROJECT), kind: f::Kind::Project(fixtures::PROJECT) };
    let record = jig_client_protocol_world::family::subject(subject);
    story.observe_watch_records();
    story.watch(WATCH, Watchable::Family { scope, window: c::Window { rows: 2, after: None }, record });
    assert!(story.run_until(live, WAIT));
    let held = story.client.document(WATCH).expect("family handle").latest.cloned().expect("family document");
    assert!(matches!(&held, Latest::Family(_)));
    let offered = story.offered_documents();
    story.remark_first();
    assert!(story.run_until(|s| s.offered_documents() > offered && s.deliveries_taken(), WAIT));
    assert_eq!(story.watch_records(), &WatchRecords { whole: 1, unchanged: 0 });
    assert_eq!(story.client.document(WATCH).expect("family handle").latest, Some(&held));
}

fn tracked(task: u64, priority: u32) -> Ask {
    Ask::Jig(Box::new(c::Ask::Amend {
        project: fixtures::PROJECT,
        task,
        revision: None,
        change: Box::new(fixtures::tracked_amendment(priority)),
        reason: c::Text::new(b"track".as_slice().into(), 32).expect("fixture reason"),
    }))
}

const CREATE: Key = Key { asker: Asker::JIG, number: 84 };
const FIRST: u64 = fixtures::FIRST_QUERY_TASK;
const SECOND: u64 = fixtures::SECOND_QUERY_TASK;

fn query_story(with_parts: bool, two_rows: bool) -> Story {
    let mut story =
        if with_parts { Story::live_batch_parts(fixtures::SEED) } else { Story::live_batch(fixtures::SEED, true) };
    let mut tasks = fixtures::tracked_tasks();
    if two_rows {
        tasks.get_mut(1).expect("second task").tracked = Some(2);
    }
    story.send(CREATE, Ask::Jig(Box::new(c::Ask::Create { project: fixtures::PROJECT, tasks })));
    assert!(story.run_until(|s| !s.answered(CREATE).is_empty(), WAIT));
    let mut query = fixtures::task_query(fixtures::PROJECT);
    if with_parts {
        query.parts = skein_lib::List::from_boxed(Box::new([c::PartAsk { owner: 7, kind: 1, version: 12 }]));
    }
    story.observe_watch_records();
    story.watch(WATCH, Watchable::Jig(c::Subject::Tasks { query, window: 2 }));
    story
}

fn tasks(story: &Story) -> &c::Tasks {
    fixtures::task_lines(story, WATCH).expect("task query document")
}

fn first_parts(story: &mut Story) {
    let (connector, ask) = story.part_ask(WAIT).expect("first parts ask");
    story.answer_parts(connector, ask.token, jig_test_domain::parts::make(&ask));
    assert!(story.run_until(live, WAIT));
}

fn other_amendment(task: u64) -> Ask {
    let Ask::Jig(mut request) = tracked(task, 81) else { panic!("jig amendment") };
    let c::Ask::Amend { change, .. } = request.as_mut() else { panic!("amendment") };
    change.tracked = Some(c::Tracking::Untracked);
    Ask::Jig(request)
}

#[test]
fn a_mark_made_during_equal_construction_delivers_the_next_document() {
    let mut story = query_story(true, false);
    first_parts(&mut story);
    let held = tasks(&story).clone();
    story.send(CHANGE, other_amendment(SECOND));
    let (connector, equal) = story.part_ask(WAIT).expect("marked by a task outside the tracked query");
    assert_eq!(equal.rows.len(), 1);
    let next = Key { number: 85, ..CHANGE };
    story.send(next, tracked(SECOND, 2));
    assert!(story.run_until(|s| !s.answered(next).is_empty(), WAIT));
    assert_eq!(tasks(&story), &held);
    story.answer_parts(connector, equal.token, busy_first(&equal));
    let (connector, changed) = story.part_ask(WAIT).expect("mark made during construction starts another making");
    assert_eq!(story.watch_records(), &WatchRecords { whole: 1, unchanged: 0 });
    story.answer_parts(connector, changed.token, jig_test_domain::parts::make(&changed));
    assert!(story.run_until(|s| tasks(s).rows.len() == 2, WAIT));
    assert_eq!(story.watch_records(), &WatchRecords { whole: 2, unchanged: 0 });
}

fn busy_first(ask: &jig_domain_core::PartsAsk) -> skein_lib::List<jig_domain_core::MadePart> {
    let mut answer = jig_test_domain::parts::make(ask);
    for (row, part) in ask.rows.iter().zip(answer.iter_mut()) {
        if row.chip.number == FIRST {
            *part = jig_domain_core::MadePart::Failed(jig_domain_core::PartFailure::Busy);
        }
    }
    answer
}

#[test]
fn a_busy_part_is_compared_and_kept_by_row_when_the_order_changes() {
    let mut story = query_story(true, true);
    first_parts(&mut story);
    let held = tasks(&story).clone();
    assert_eq!(held.rows.len(), 2);
    let parts = held.rows.iter().find(|r| r.chip.task == FIRST).expect("first row").parts.clone();

    // Move the second row, leaving the first row's part unavailable.
    story.send(CHANGE, tracked(SECOND, 0));
    let (connector, changed) = story.part_ask(WAIT).expect("changed query");
    story.answer_parts(connector, changed.token, busy_first(&changed));
    assert!(story.run_until(|s| s.watch_records().whole == 2, WAIT));
    let now = tasks(&story);
    assert_ne!(now.rows.get(0).expect("top row").chip.task, held.rows.get(0).expect("former top row").chip.task);
    assert_eq!(now.rows.iter().find(|r| r.chip.task == FIRST).expect("first row still visible").parts, parts);
}
