//! Whole-task erasure decisions and store-page continuations.
use crate::engine::store as engine_store;
use crate::engine::{Peer, Request};
use crate::{
    routing::{
        flight::Flight,
        step::step_views,
        task::erase::{Select, scan},
        view::routes::made_outputs,
    },
    tests::*,
};
use jig_domain_contract as contract;

fn env(limits: &Limits) -> Env<Limits> {
    Env { now: Time::ZERO, wall: Wall::EPOCH, limits: *limits }
}

fn start(core: &mut Core, limits: &Limits, project: u32) -> Queue<Output> {
    let mut out = Queue::uncapped();
    scan(core, &env(limits), &mut out, Select::Project(project));
    out
}

fn load(out: &Queue<Output>) -> (Token, crate::reads::Range) {
    let mut found = None;
    for request in out {
        if let Output::Port(Request::Held(held)) = request
            && let Peer::Store(engine_store::Out::Load { load, range: engine_store::Range::Read(range) }) = held
        {
            assert!(found.is_none(), "one next page");
            found = Some((*load, range.as_ref().clone()));
        }
    }
    found.expect("one next page")
}

// The retried page starts before reclaim returns the original page's slot.
fn retry_busy(core: &mut Core, limits: &Limits, token: Token) -> Queue<Output> {
    crate::reads::loaded(
        core,
        &env(limits),
        &mut Queue::uncapped(),
        token,
        engine_store::Answer::Failed(engine_store::Failure::Busy),
    )
}

fn page(
    core: &mut Core,
    limits: &Limits,
    previous: &Queue<Output>,
    values: Box<[Record]>,
    next: Option<Key>,
) -> Queue<Output> {
    let (load, _) = load(previous);
    core.reclaim();
    let mut rows = List::with_capacity(u32::try_from(values.len()).unwrap());
    for value in values {
        rows.push(stored_row(value, None)).unwrap();
    }
    let next = match next {
        Some(key) => Some(crate::reads::Position::Owner(key)),
        None => None,
    };
    crate::reads::loaded(
        core,
        &env(limits),
        &mut Queue::uncapped(),
        load,
        engine_store::Answer::Rows(engine_store::Rows::Read { rows: rows.into_boxed(), next }),
    )
}

fn erases(out: &Queue<Output>) -> Box<[Key]> {
    let mut keys = List::with_capacity(out.len());
    for request in out {
        if let Output::Port(Request::Write(Write::Erase(key))) = request {
            keys.push(key.clone()).unwrap();
        }
    }
    keys.into_boxed()
}

fn unnamed(out: &Queue<Output>) -> Box<[(u16, u64)]> {
    let mut asks = List::with_capacity(out.len());
    for request in out {
        if let Output::Port(Request::Ask(
            contract::Connector(connector),
            contract::Ask::Resources(contract::resources::Ask::Unname { task }),
        )) = request
        {
            asks.push((*connector, *task)).unwrap();
        }
    }
    asks.into_boxed()
}

fn ended(core: &mut Core, limits: &Limits, record: tasks::TaskRecord) -> Queue<Output> {
    let out = start(core, limits, record.project);
    let (_, range) = load(&out);
    assert_eq!(range.scope, crate::reads::Scope::TaskSummaries);
    page(
        core,
        limits,
        &out,
        Box::new([Record::Tasks(tasks::Stored::Summary(Box::new(tasks::TaskSummary::of(&record))))]),
        None,
    )
}

fn finish_rows(core: &mut Core, limits: &Limits, rows: &Queue<Output>) -> (Queue<Output>, Queue<Output>) {
    let cleanup = page(core, limits, rows, Box::new([]), None);
    for key in erases(&cleanup) {
        assert_ne!(key, Key::Tasks(tasks::Key::Ended(9)));
    }
    let record = page(core, limits, &cleanup, Box::new([]), None);
    (cleanup, record)
}

#[test]
fn the_resource_connector_is_told_in_the_decision_that_erases_the_record() {
    let (mut core, limits) = tree_core_with_write_hold();
    let record = fixtures::ended_report(9, tasks::Party::Person(1));
    let out = ended(&mut core, &limits, record);
    assert!(unnamed(&out).is_empty());
    let rows = page(&mut core, &limits, &out, Box::new([]), None);
    assert!(unnamed(&rows).is_empty());
    let (cleanup, record_out) = finish_rows(&mut core, &limits, &rows);
    assert!(unnamed(&cleanup).is_empty());
    assert_eq!(erases(&record_out).as_ref(), &[Key::Tasks(tasks::Key::Ended(9)), Key::Tasks(tasks::Key::Summary(9))]);
    assert_eq!(unnamed(&record_out).as_ref(), &[(2, 9)]);
    assert!(drops_history(&record_out));
    assert!(!drops_history(&cleanup), "not before owner");
}

fn drops_history(out: &Queue<Output>) -> bool {
    for request in out {
        if let Output::Port(Request::Write(Write::DropHistory { task: 9 })) = request {
            return true;
        }
    }
    false
}

#[test]
fn retention_finishes_kept_and_forgotten_records_with_a_history_drop() {
    for whole in [false, true] {
        let (mut core, mut limits) = make_tree();
        limits.retention.turns = Duration::ZERO;
        limits.retention.records = Duration::ZERO;
        let mut out = Queue::uncapped();
        scan(&mut core, &env(&limits), &mut out, Select::Retention);
        let out = page(&mut core, &limits, &out, Box::new([]), None);
        let row = tasks::RetentionRow { stage: tasks::RetentionStage::Record, since: Wall::EPOCH, number: 9 };
        let out = page(&mut core, &limits, &out, Box::new([Record::Tasks(tasks::Stored::Retention(row))]), None);
        let mut record = fixtures::ended_report(9, tasks::Party::Person(99));
        record.flags.retention = if whole { tasks::Retention::ForgottenOnceRead } else { tasks::Retention::Kept };
        record.work = record.number;
        let index = tasks::EndedWorkByProject {
            project: record.project,
            ended_at: record.ended_at.unwrap(),
            task: record.number,
        };
        let out =
            page(&mut core, &limits, &out, Box::new([Record::Tasks(tasks::Stored::Ended(Box::new(record)))]), None);
        let out = page(&mut core, &limits, &out, Box::new([]), None);
        assert_eq!(load(&out).1.scope, crate::reads::Scope::TaskOwnRows { task: 9 });
        let rows = page(&mut core, &limits, &out, Box::new([]), None);
        let (cleanup, last) = finish_rows(&mut core, &limits, &rows);
        assert!(!drops_history(&rows) && !drops_history(&cleanup));
        assert!(drops_history(&last));
        assert!(erases(&last).contains(&Key::Tasks(tasks::Key::Ended(9))));
        assert_eq!(erases(&last).contains(&Key::Tasks(tasks::Key::Summary(9))), whole);
        assert_eq!(erases(&cleanup).contains(&Key::Tasks(index.key())), whole);
        let mut summary = false;
        for request in &last {
            if let Output::Port(Request::Write(Write::Save(Record::Tasks(tasks::Stored::Retention(row))))) = request {
                summary |= row.stage == tasks::RetentionStage::Summary && row.number == 9;
            }
        }
        assert_eq!(summary, !whole);
    }
}

#[test]
fn forgotten_remains_drop_history_with_the_summary_not_the_read_mark() {
    let (mut core, mut limits) = make_tree();
    limits.retention.turns = Duration::ZERO;
    limits.retention.records = Duration::ZERO;
    limits.retention.summaries = Duration::ZERO;
    let mut out = Queue::uncapped();
    scan(&mut core, &env(&limits), &mut out, Select::Retention);
    for _ in 0_u8..3 {
        out = page(&mut core, &limits, &out, Box::new([]), None);
    }
    let row = tasks::RetentionRow { stage: tasks::RetentionStage::Forgotten, since: Wall::EPOCH, number: 9 };
    let out = page(&mut core, &limits, &out, Box::new([Record::Tasks(tasks::Stored::Retention(row))]), None);
    let record = fixtures::ended_report(9, tasks::Party::Person(1));
    let out = page(
        &mut core,
        &limits,
        &out,
        Box::new([Record::Tasks(tasks::Stored::Summary(Box::new(tasks::TaskSummary::of(&record))))]),
        None,
    );
    let rows = page(&mut core, &limits, &out, Box::new([]), None);
    let (cleanup, last) = finish_rows(&mut core, &limits, &rows);
    assert!(!drops_history(&rows) && !drops_history(&cleanup));
    assert!(drops_history(&last));
    assert!(erases(&last).contains(&Key::Tasks(tasks::Key::Summary(9))));
    assert!(!erases(&last).contains(&Key::Tasks(tasks::Key::Ended(9))));
}

#[test]
fn an_ended_task_is_erased_whole_and_its_record_last() {
    for tracked in [None, Some(1)] {
        assert_whole_ended_task_erasure(tracked);
    }
}

fn assert_whole_ended_task_erasure(tracked: Option<u32>) {
    let (mut core, limits) = make_tree();
    let party = 1;
    let task = 9;
    let mut record = fixtures::ended_report(task, tasks::Party::Person(party));
    record.flags.listed = true;
    record.work = task;
    record.tracked = tracked;
    let out = ended(&mut core, &limits, record.clone());
    assert_eq!(load(&out).1.scope, crate::reads::Scope::TaskRows { task: 9 });
    let values = Box::new([
        Record::Tasks(tasks::Stored::History(tasks::History {
            task: 9,
            revision: 1,
            by: tasks::Party::Person(1),
            change: tasks::Change::Cancelled,
            reason: Box::new([]),
            proposal: None,
            at: Wall::EPOCH,
            amendment: None,
        })),
        Record::Tasks(tasks::Stored::Attempt(tasks::AttemptRow {
            sources: None,
            task: 9,
            attempt: 1,
            claimed: None,
            started: None,
            ended: Some(Wall::EPOCH),
            end: None,
            phases: None,
        })),
        Record::Tasks(tasks::Stored::Hold(tasks::HoldRow {
            task: 9,
            position: 1,
            held: tasks::Held { was: tasks::Was::Waiting, why: tasks::Hold::Stopped, source: None },
            at: Wall::EPOCH,
        })),
        Record::Core(CoreRecord::Terminal(TerminalRecord {
            task: 9,
            attempt: 1,
            cumulative: 0,
            end: tasks::End::Parked,
        })),
        Record::People(people::Stored::EndedRead { task: 9, party: 1, through: 2 }),
    ]);
    let mut keys = List::with_capacity(5);
    for value in values.as_ref() {
        keys.push(value.key()).unwrap();
    }
    let keys = keys.into_boxed();
    let rows = page(&mut core, &limits, &out, values, None);
    assert_eq!(erases(&rows), keys);
    let (cleanup, record_out) = finish_rows(&mut core, &limits, &rows);
    let erased = erases(&cleanup);
    let at = record.ended_at.unwrap();
    let project = record.project;
    let label = record.label;
    for key in [
        tasks::Update { party, at, task, object: tasks::UpdateObject::Result }.key(),
        tasks::Key::Result { party, position: record.result_position },
        tasks::EndedByParty { party, label, ended_at: at, task }.key(),
        tasks::EndedByProject { project, label, ended_at: at, task }.key(),
        tasks::EndedWorkByProject { project, ended_at: at, task }.key(),
    ] {
        assert!(erased.contains(&Key::Tasks(key)), "missing erase of {key:?}");
    }
    let key = tasks::EndedTrackedByProject { project, ended_at: at, task }.key();
    assert_eq!(erased.contains(&Key::Tasks(key)), tracked.is_some());
    let mut dropped = false;
    for request in &cleanup {
        if let Output::Port(Request::Write(Write::DropTranscript { task: 9 })) = request {
            dropped = true;
        }
    }
    assert!(dropped);
    assert_eq!(erases(&record_out).as_ref(), &[Key::Tasks(tasks::Key::Ended(9)), Key::Tasks(tasks::Key::Summary(9))]);
    assert_eq!(load(&record_out).1.scope, crate::reads::Scope::TaskSummaries);
}

#[test]
fn a_project_erasure_checks_past_pages_of_other_tasks_updates() {
    const TASK: u64 = 9;
    const OTHER: u64 = 12;
    let (mut core, limits) = make_tree();
    let record = fixtures::ended_report(TASK, tasks::Party::Person(1));
    let first = ended(&mut core, &limits, record);
    let mut out = page(&mut core, &limits, &first, Box::new([]), None);

    for at in [2, 1] {
        let unrelated = Key::Tasks(
            tasks::Update { party: 1, at: Wall::from_nanos(at), task: OTHER, object: tasks::UpdateObject::Result }
                .key(),
        );
        // The broad scan spends a page on keys for other tasks even when it returns no rows for this task.
        let more = page(&mut core, &limits, &out, Box::new([]), Some(unrelated.clone()));
        assert_eq!(load(&more).1.after, Some(crate::reads::Position::Owner(unrelated)));
        for output in &more {
            if let Output::Port(Request::Write(write)) = output {
                panic!("the confirmation page must not write: {write:?}");
            }
        }
        out = page(&mut core, &limits, &more, Box::new([]), None);
        if at == 2 {
            let mut dropped = false;
            for output in &out {
                if let Output::Port(Request::Write(Write::DropTranscript { task: TASK })) = output {
                    dropped = true;
                }
            }
            assert!(dropped, "only the exhausted cleanup scan drops the transcript");
            assert!(!erases(&out).contains(&Key::Tasks(tasks::Key::Ended(TASK))) && !drops_history(&out));
        }
    }
    assert!(drops_history(&out));
    assert_eq!(erases(&out).as_ref(), &[Key::Tasks(tasks::Key::Ended(TASK)), Key::Tasks(tasks::Key::Summary(TASK))]);
    assert_eq!(load(&out).1.scope, crate::reads::Scope::TaskSummaries);
}

#[test]
fn a_project_erasure_page_cannot_write_after_drained() {
    const ENDED_TASK: u64 = 9;
    const REQUESTER: u64 = 1;
    let (mut core, limits) = make_tree();
    let record = fixtures::ended_report(ENDED_TASK, tasks::Party::Person(REQUESTER));
    let rows = ended(&mut core, &limits, record);
    // The row walk has ended; the next answer would drop the transcript and indexes.
    let cleanup = page(&mut core, &limits, &rows, Box::new([]), None);
    let stop = CoreEvent::Application(application::In::Stopping);
    let mut drained = step(&mut core, &env(&limits), stop);
    let mut finished = finish_decision(&mut core, &env(&limits));
    while let Some(output) = finished.pop() {
        drained.push(output);
    }
    let mut said_drained = false;
    for output in drained.into_boxed() {
        if let Output::Port(Request::Held(Peer::Application(application::Out::Drained))) = output {
            said_drained = true;
        }
    }
    assert!(said_drained, "the erasure page is still in flight at Drained");

    let (owner, _) = load(&cleanup);
    let late = page(&mut core, &limits, &cleanup, Box::new([]), None);
    assert!(late.is_empty(), "the stopped walk neither writes nor asks for another page: {late:?}");
    assert!(!loads::awaited(&core, owner));
}

#[test]
fn a_reply_lines_update_goes_with_it() {
    for notified in [false, true] {
        let (mut core, limits) = make_tree();
        let record = fixtures::ended_report(9, tasks::Party::Person(1));
        let out = ended(&mut core, &limits, record);
        let at = Wall::from_nanos(77);
        let line = if notified {
            tasks::Line::Notified {
                recipient: tasks::Party::Person(2),
                word: tasks::Word {
                    forced: false,
                    number: 42,
                    from: tasks::Party::Task(9),
                    kind: tasks::MessageKind::Words,
                    words: Box::new([]),
                    at,
                    hits: 1,
                    eligible: false,
                    each: false,
                    passed: None,
                },
            }
        } else {
            tasks::Line::Turn { reply: 42, attempt: 1, turn: 1, read: None }
        };
        let value = Record::Tasks(tasks::Stored::Activity(tasks::ActivityLine { task: 9, position: 3, at, line }));
        let rows = page(&mut core, &limits, &out, Box::new([value.clone()]), None);
        let update = tasks::Update {
            party: if notified { 2 } else { 1 },
            at,
            task: 9,
            object: tasks::UpdateObject::Reply { message: tasks::Newest::of(42), activity: tasks::Newest::of(3) },
        };
        assert_eq!(erases(&rows).as_ref(), &[Key::Tasks(update.key()), value.key()]);
    }
}

#[test]
fn the_walk_erases_only_the_selected_projects_tasks() {
    let (mut core, limits) = make_tree();
    let mut other = fixtures::ended_report(8, tasks::Party::Person(1));
    other.project = 2;
    let selected = fixtures::ended_report(9, tasks::Party::Task(1));
    let out = start(&mut core, &limits, 1);
    let skipped = page(
        &mut core,
        &limits,
        &out,
        Box::new([Record::Tasks(tasks::Stored::Summary(Box::new(tasks::TaskSummary::of(&other))))]),
        Some(Key::Tasks(tasks::Key::Summary(8))),
    );
    assert!(erases(&skipped).is_empty());
    assert_eq!(load(&skipped).1.after, Some(crate::reads::Position::Owner(Key::Tasks(tasks::Key::Summary(8)))));
    let selected = page(
        &mut core,
        &limits,
        &skipped,
        Box::new([Record::Tasks(tasks::Stored::Summary(Box::new(tasks::TaskSummary::of(&selected))))]),
        None,
    );
    let rows = page(&mut core, &limits, &selected, Box::new([]), None);
    let (cleanup, record) = finish_rows(&mut core, &limits, &rows);
    assert_eq!(
        erases(&cleanup).as_ref(),
        &[
            Key::Tasks(tasks::Key::EndedDelegate { requester: 1, task: 9 }),
            Key::Tasks(tasks::Key::Delegate { requester: 1, task: 9 }),
        ]
    );
    assert_eq!(erases(&record).as_ref(), &[Key::Tasks(tasks::Key::Ended(9)), Key::Tasks(tasks::Key::Summary(9))]);
}

#[test]
fn a_walk_with_nothing_selected_ends_at_once() {
    let (mut core, limits) = make_tree();
    let out = start(&mut core, &limits, 2);
    let other = fixtures::ended_report(9, tasks::Party::Person(1));
    let out = page(
        &mut core,
        &limits,
        &out,
        Box::new([Record::Tasks(tasks::Stored::Summary(Box::new(tasks::TaskSummary::of(&other))))]),
        None,
    );
    assert!(erases(&out).is_empty());
    assert!(out.is_empty(), "the empty walk finishes after summaries");
    let out = start(&mut core, &limits, 1);
    assert_eq!(load(&out).1.scope, crate::reads::Scope::TaskSummaries, "completion releases the next walk");
}

#[test]
fn a_busy_page_is_asked_again() {
    let (mut core, limits) = make_tree();
    let out = start(&mut core, &limits, 1);
    let (token, range) = load(&out);
    let out = retry_busy(&mut core, &limits, token);
    let (new, retried) = load(&out);
    assert_ne!(new, token);
    assert_eq!(retried, range);
    assert!(erases(&out).is_empty());
    let mut row = fixtures::ended_report(9, tasks::Party::Person(1));
    row.project = 1;
    let out = page(
        &mut core,
        &limits,
        &out,
        Box::new([Record::Tasks(tasks::Stored::Summary(Box::new(tasks::TaskSummary::of(&row))))]),
        None,
    );
    let (token, range) = load(&out);
    let out = retry_busy(&mut core, &limits, token);
    assert_eq!(load(&out).1, range, "a busy task page also retries");
}

#[test]
fn each_page_is_its_own_decision_within_the_read_bound() {
    let (mut core, mut limits) = make_tree();
    limits.documents.rows = 1;
    let record = fixtures::ended_report(9, tasks::Party::Person(1));
    let mut out = ended(&mut core, &limits, record);
    for position in 1..=3 {
        let key = Key::Tasks(tasks::Key::Activity { task: 9, position });
        let row = Record::Tasks(tasks::Stored::Activity(tasks::ActivityLine {
            task: 9,
            position,
            at: Wall::EPOCH,
            line: tasks::Line::Turn { reply: position, attempt: 1, turn: 1, read: None },
        }));
        let (_, range) = load(&out);
        assert_eq!(range.rows, 1);
        out = page(&mut core, &limits, &out, Box::new([row]), Some(key.clone()));
        assert_eq!(erases(&out).len(), 2, "at most one row erase and one reply update per admitted row");
        assert_eq!(out.len(), 3, "two erases and the next held page share one decision");
        assert_eq!(load(&out).1.after, Some(crate::reads::Position::Owner(key)));
    }
}

#[test]
fn a_second_selection_waits_for_the_active_walk() {
    let (mut core, limits) = make_tree();
    let first = start(&mut core, &limits, 1);
    assert!(start(&mut core, &limits, 2).is_empty());
    let second = page(&mut core, &limits, &first, Box::new([]), None);
    assert_eq!(load(&second).1.scope, crate::reads::Scope::TaskSummaries);
    let ended = page(&mut core, &limits, &second, Box::new([]), None);
    assert!(ended.is_empty());
}

#[test]
fn an_erasure_can_load_and_retry_while_client_read_slots_are_full() {
    let (mut core, limits) = watch_core();
    for number in 0_u64..u64::from(limits.load_slots) {
        let watcher = Token::new(30_u64.checked_add(number).unwrap());
        let task = 90_u64.checked_add(number).unwrap();
        let out = watch_outputs(
            &mut core,
            &limits,
            CoreEvent::Party(crate::engine::party::In::Watch {
                watcher,
                sign_in: 10,
                subject: Watched::Task { task },
                window: window(),
            }),
        );
        let Output::Port(Request::Held(held)) = &out[0] else {
            panic!("client load");
        };
        let Peer::Store(_) = held else {
            panic!("retained task load");
        };
    }
    let out = start(&mut core, &limits, 1);
    let (token, range) = load(&out);
    let retry = retry_busy(&mut core, &limits, token);
    assert_eq!(load(&retry).1, range);
}

const WATCHER: Token = Token::new(30);
const RETAINED_TASK: u64 = 99;
const OWNER: u64 = 1;
const PROJECT: u32 = 1;
const CLIENT_READ_SLOTS: u32 = 1;
const ERASURE_READ_SLOTS: u32 = 2; // The initial page and its retry before reclaim.

fn make_retained_watch(core: &mut Core, limits: &Limits) -> Queue<Output> {
    // Start from the admitted watch so this exercises construction, not the Busy refusal at open.
    let subject = core.watches.bind_subject(Subject::Task { task: RETAINED_TASK }).expect("one watched subject");
    let window = window();
    let watcher = core.flights.fly(Flight::Watch {
        watcher: WATCHER,
        binding: WatchBinding {
            party: OWNER,
            sign_in: STORE_SIGN_IN,
            subject,
            window,
            inbox_tasks: List::with_capacity(0),
            inbox_needs: List::with_capacity(0),
            goal_inputs: Map::uncapped(),
            work_origins: Map::uncapped(),
            parts: crate::reads::parts::retry::Wait::None,
        },
    });
    let mut child = Queue::uncapped();
    step_views(
        core,
        &env(limits),
        views::Event::Watch {
            watcher,
            party: Token::new(OWNER),
            subject: subject.token(),
            window: views::Window { rows: window.rows, after: None },
            follow: None,
        },
        &mut child,
    );
    made_outputs(core, &env(limits), child)
}

#[test]
fn retained_watch_construction_leaves_both_erasure_read_slots_free() {
    let (mut core, mut limits) = watch_core();
    limits.load_slots = CLIENT_READ_SLOTS;
    core.loads = loads::Loads::new(read_slots(limits.load_slots), limits.load_slots, limits.tasks.tasks);
    let _pending = stored_task_read(&mut core, &limits);

    let out = watch_decision(make_retained_watch(&mut core, &limits));
    assert_eq!(core.loads.reads(), CLIENT_READ_SLOTS, "construction took no read slot");
    let [Output::Port(Request::Held(held))] = out.as_ref() else { panic!("one held ending and no load") };
    let Peer::Party(crate::engine::party::Out::WatchEnded { watcher, why }) = held else {
        panic!("watch ends without a load")
    };
    assert_eq!((*watcher, *why), (WATCHER, views::End::Gone));

    let first = start(&mut core, &limits, PROJECT);
    let (token, range) = load(&first);
    assert_eq!(range.scope, crate::reads::Scope::TaskSummaries);
    let retry = retry_busy(&mut core, &limits, token);
    let (new, retried) = load(&retry);
    assert_ne!(new, token);
    assert_eq!(retried, range);
    assert_eq!(core.loads.reads(), CLIENT_READ_SLOTS + ERASURE_READ_SLOTS);
}
