//! Held documents across a lost watch and a cold engine.
use jig_client::{
    Answered, Ask, Asker, Handle, Key, Latest, Link, Outcome, Readable, Readout, State, Watchable, contract as c,
};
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
const HEAD: u32 = 1;
const BATCH_ROWS: u32 = 2;

fn task_query(order: c::QueryOrder, with_parts: bool) -> c::TaskQuery {
    let mut query = fixtures::task_query(fixtures::PROJECT);
    query.order = order;
    if with_parts {
        query.parts = skein_lib::List::from_boxed(Box::new([c::PartAsk { owner: 7, kind: 1, version: 12 }]));
    }
    query
}

fn query_watch(order: c::QueryOrder, window: u32, with_parts: bool) -> Watchable {
    Watchable::Jig(c::Subject::Tasks { query: task_query(order, with_parts), window })
}

fn query_story(with_parts: bool, two_rows: bool, order: c::QueryOrder, window: u32) -> Story {
    let story =
        if with_parts { Story::live_batch_parts(fixtures::SEED) } else { Story::live_batch(fixtures::SEED, true) };
    watch_batch(story, two_rows, order, window, with_parts)
}

fn create_tracked_batch(story: &mut Story, two_rows: bool) {
    let mut tasks = fixtures::tracked_tasks();
    if two_rows {
        tasks.get_mut(1).expect("second task").tracked = Some(2);
    }
    story.send(CREATE, Ask::Jig(Box::new(c::Ask::Create { project: fixtures::PROJECT, tasks })));
    assert!(story.run_until(|s| !s.answered(CREATE).is_empty(), WAIT));
}

fn watch_batch(mut story: Story, two_rows: bool, order: c::QueryOrder, window: u32, with_parts: bool) -> Story {
    create_tracked_batch(&mut story, two_rows);
    story.observe_watch_records();
    story.watch(WATCH, query_watch(order, window, with_parts));
    story
}

#[test]
fn an_act_is_answered_while_two_reads_are_held() {
    const SIGN_IN_ROOM: u32 = 2; // The stock profile's clients.exchanges_per_client.
    const FIRST_PAGE: Handle = Handle { asker: Asker::JIG, number: 87 };
    const SECOND_PAGE: Handle = Handle { asker: Asker::JIG, number: 88 };
    const PRIORITY: u32 = 55;
    let mut story = Story::live_batch_parts_with_sign_in_room(fixtures::SEED, SIGN_IN_ROOM);
    create_tracked_batch(&mut story, false);
    let held = [FIRST_PAGE, SECOND_PAGE].map(|handle| {
        let query = task_query(c::QueryOrder::Number, true);
        story.read(handle, Readable::Jig(c::Read::Tasks { query, live: None, ended: None }));
        story.part_ask(WAIT).expect("the read reached the connector on its own exchange")
    });

    story.send(CHANGE, tracked(FIRST, PRIORITY));
    assert!(story.run_until(|s| !s.answered(CHANGE).is_empty(), WAIT));
    assert_eq!(
        story.answered(CHANGE),
        [Outcome::Answered(Answered::Jig(c::Answer::Done(c::Outcome::Document(c::DocumentOutcome::Amended {
            task: FIRST,
        }))))]
    );
    for (page, (connector, ask)) in [FIRST_PAGE, SECOND_PAGE].into_iter().zip(held) {
        assert!(story.pages(page).is_empty(), "the act finished without this read's answer");
        story.answer_parts(connector, ask.token, jig_test_domain::parts::make(&ask));
        assert!(story.run_until(|s| !s.pages(page).is_empty(), WAIT));
        assert!(matches!(story.pages(page).as_slice(), [Readout::Jig(c::ReadResult::Value(c::ReadValue::Tasks(_)))]));
    }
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
    let mut story = query_story(true, false, c::QueryOrder::Priority, BATCH_ROWS);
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
    let mut story = query_story(true, true, c::QueryOrder::Priority, BATCH_ROWS);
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

fn tail_story(with_parts: bool) -> Story {
    query_story(with_parts, true, c::QueryOrder::Number, HEAD)
}

fn tail_changed(before: &c::Tasks, after: &c::Tasks) {
    assert!(before.more && after.more);
    assert_eq!(after.rows, before.rows);
    assert_eq!(after.ended_mark, before.ended_mark);
    assert_ne!(after.live_tail.expect("changed tail"), before.live_tail.expect("original tail"));
}

#[test]
fn a_cut_project_query_delivers_when_its_tail_grows() {
    const WITHOUT_PARTS: Handle = Handle { number: 86, ..WATCH };
    const BOTH_WATCHES_TWICE: u32 = 4;
    const ROOTS: u32 = BATCH_ROWS + 1; // The initial batch and one added goal.
    let story = Story::live_batch_parts_with(fixtures::SEED, |limits| {
        limits.engine.tasks.tasks = ROOTS;
        limits.engine.tasks.project_tasks = ROOTS;
        limits.engine.tasks.project_goals = ROOTS;
    });
    let mut story = watch_batch(story, true, c::QueryOrder::Number, HEAD, true);
    story.watch(WITHOUT_PARTS, query_watch(c::QueryOrder::Number, HEAD, false));
    first_parts(&mut story);
    assert!(story.run_until(|s| fixtures::task_lines(s, WITHOUT_PARTS).is_some(), WAIT));
    let with_parts = tasks(&story).clone();
    let plain = fixtures::task_lines(&story, WITHOUT_PARTS).expect("first plain document").clone();

    let new_tail = fixtures::tracked_tasks().get(0).expect("independent tracked root").clone();
    let batch = skein_lib::List::from_boxed(Box::new([new_tail]));
    story.send(CHANGE, Ask::Jig(Box::new(c::Ask::Create { project: fixtures::PROJECT, tasks: batch })));
    let (connector, ask) = story.part_ask(WAIT).unwrap_or_else(|| panic!("remake after {:?}", story.answered(CHANGE)));
    assert_eq!(ask.rows.iter().map(|row| row.chip.number).collect::<Vec<_>>(), [FIRST]);
    story.answer_parts(connector, ask.token, jig_test_domain::parts::make(&ask));
    assert!(story.run_until(|s| s.watch_records().whole == BOTH_WATCHES_TWICE, WAIT));
    tail_changed(&with_parts, tasks(&story));
    tail_changed(&plain, fixtures::task_lines(&story, WITHOUT_PARTS).expect("changed plain document"));
}

#[test]
fn changing_only_an_omitted_priority_does_not_deliver() {
    const NEW_PRIORITY: u32 = 81;
    let mut story = tail_story(false);
    assert!(story.run_until(live, WAIT));
    let offered = story.offered_documents();
    story.send(CHANGE, tracked(SECOND, NEW_PRIORITY));
    assert!(story.run_until(|s| s.offered_documents() > offered && s.deliveries_taken(), WAIT));
    assert_eq!(story.watch_records(), &WatchRecords { whole: 1, unchanged: 0 });
}

#[test]
fn reopening_a_cut_query_with_the_same_tail_is_unchanged() {
    let mut story = tail_story(false);
    assert!(story.run_until(live, WAIT));
    let held = tasks(&story).clone();
    cut(&mut story);
    assert!(story.run_until(live, WAIT));
    assert_eq!(story.watch_records(), &WatchRecords { whole: 1, unchanged: 1 });
    assert_eq!(tasks(&story), &held);
}

fn inbox_story(parts: Box<[c::PartAsk]>) -> Story {
    let mut story = Story::live_person_parts(fixtures::SEED);
    let mut tasks = fixtures::person_tasks();
    for task in tasks.iter_mut() {
        task.executor = c::Executor::Person(c::PersonAddress::Party(fixtures::FIRST_OWNER));
        task.contract = c::NewContract::Report { words: jig_domain_tasks::REPORT_FLOOR };
        task.dependencies.truncate(0);
    }
    story.send(CREATE, Ask::Jig(Box::new(c::Ask::Create { project: fixtures::PROJECT, tasks })));
    assert!(story.run_until(|s| !s.answered(CREATE).is_empty(), WAIT));
    story.observe_watch_records();
    story.watch(
        WATCH,
        Watchable::Jig(c::Subject::Inbox {
            project: Some(fixtures::PROJECT),
            window: 3,
            parts: skein_lib::List::from_boxed(parts),
        }),
    );
    story
}

fn inbox(story: &Story) -> &c::Inbox {
    let Some(Latest::Jig(c::Delivery::Inbox(inbox))) = story.client.document(WATCH).expect("inbox watch").latest else {
        panic!("inbox document")
    };
    inbox
}

fn need_task(row: &c::InboxEntry) -> &c::PersonTask {
    let Some(c::Card::PersonTask(task)) = &row.card else { panic!("person task card") };
    task
}

#[test]
fn project_inbox_needs_receive_served_unserved_and_unknown_parts_in_order() {
    let mut story = inbox_story(Box::new([
        c::PartAsk { owner: 65500, kind: 1, version: 12 },
        c::PartAsk { owner: 7, kind: 1, version: 12 },
        c::PartAsk { owner: 7, kind: 99, version: 12 },
        c::PartAsk { owner: 7, kind: 1, version: 13 },
    ]));
    first_parts(&mut story);
    let doc = inbox(&story);
    assert_eq!(doc.needs.len(), 2);
    for row in &doc.needs {
        let [
            c::RowPart::NotServed(owner),
            c::RowPart::Value(value),
            c::RowPart::Unknown,
            c::RowPart::NotServed(version),
        ] = row.parts.as_slice()
        else {
            panic!("the four parts in request order: {:?}", row.parts)
        };
        assert_eq!(owner.owner, c::Owner::Family(65500));
        assert_eq!(version.owner, c::Owner::Family(7));
        assert_eq!((value.family, value.version), (7, 12));
        assert_eq!(value.bytes.as_ref(), &need_task(row).task.task.to_le_bytes());
    }
}

#[test]
fn an_equal_busy_inbox_making_is_not_sent_and_a_changed_one_keeps_the_part_by_cursor() {
    let mut story = inbox_story(Box::new([c::PartAsk { owner: 7, kind: 1, version: 12 }]));
    first_parts(&mut story);
    assert!(story.run_until(Story::deliveries_taken, WAIT));
    let held = inbox(&story).clone();
    let [first, second] = held.needs.as_slice() else { panic!("two person needs") };
    let kept_task = need_task(second).task.task;
    story.mark_parts(1, kept_task);
    let (connector, equal) = story.part_ask(WAIT).expect("parts marked without any row change");

    let removed = need_task(first);
    story.send(
        CHANGE,
        Ask::Jig(Box::new(c::Ask::Answer {
            project: fixtures::PROJECT,
            on: c::AnswerOn::Person {
                task: removed.task.task,
                revision: removed.revision,
                answer: c::PersonAnswer::Words(c::Text::new(Box::from(b"done".as_slice()), 32).unwrap()),
            },
        })),
    );
    assert!(story.run_until(|s| !s.answered(CHANGE).is_empty(), WAIT));
    answer_busy_need(&mut story, connector, &equal, kept_task);
    let (connector, changed) = story.part_ask(WAIT).expect("changed watch made after the equal delivery");
    assert_eq!(story.watch_records(), &WatchRecords { whole: 1, unchanged: 0 });
    assert_eq!(changed.rows.len(), 1, "the first need has left the window");
    answer_busy_need(&mut story, connector, &changed, kept_task);
    assert!(story.run_until(|s| s.watch_records().whole == 2 && inbox(s).needs.len() == 1, WAIT));
    let need = inbox(&story).needs.get(0).unwrap();
    assert_eq!(need.cursor, second.cursor, "the held row moved to the first slot");
    assert_eq!(need.parts, second.parts);
}

fn answer_busy_need(story: &mut Story, connector: u16, ask: &jig_domain_core::PartsAsk, task: u64) {
    let mut answer = jig_test_domain::parts::make(ask);
    for (row, part) in ask.rows.iter().zip(answer.iter_mut()) {
        if row.chip.number == task {
            *part = jig_domain_core::MadePart::Failed(jig_domain_core::PartFailure::Busy);
        }
    }
    story.answer_parts(connector, ask.token, answer);
}
