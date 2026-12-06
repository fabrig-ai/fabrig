use super::{ALICE, CHILD, GOAL, Store, core, fixtures, load, reads, tasks};
use crate::{Event, Request, Write};
use core::engine::store::{Answer, Rows};
use skein_lib::{List, Token, Wall};
use tasks::timeline::{
    NeedIdentity, NeedObject, NeedQuestion, NeedScope, NeedText, TimelineEvent, TimelineKind, TimelineRow, TimelineTask,
};

fn owner(store: &mut Store) {
    fixtures::committed(
        store,
        Box::new([
            fixtures::header(1),
            fixtures::save(fixtures::ended_of(GOAL, tasks::Party::Person(ALICE))),
            fixtures::save(fixtures::ended_of(CHILD, tasks::Party::Task(GOAL))),
        ]),
    );
}

fn event(address: u64, source: u64, number: u64, at: u64, kind: TimelineKind) -> Write {
    fixtures::save(core::Record::Tasks(tasks::Stored::Timeline(Box::new(TimelineRow {
        address,
        event: TimelineEvent {
            number,
            at: Wall::from_nanos(at),
            task: TimelineTask { task: source, title: Box::from(&b"One part"[..]) },
            kind,
        },
    }))))
}

fn read(
    store: &mut Store,
    party: u64,
    after: Option<reads::TimelinePosition>,
    bytes: u64,
) -> Result<reads::TimelinePage, reads::Why> {
    let answer = load(
        store,
        reads::Range {
            party,
            scope: reads::Scope::Timeline { task: GOAL },
            after: match after {
                Some(after) => Some(reads::Position::Timeline(after)),
                None => None,
            },
            backwards: false,
            rows: 80,
            bytes,
        },
    );
    let Answer::Rows(Rows::Timeline(rows)) = answer else { panic!("expected a timeline: {answer:?}") };
    assert_eq!(rows.task, GOAL);
    rows.page
}

fn forty(store: &mut Store) {
    owner(store);
    for number in 1_u64..=40 {
        let at = number.checked_mul(2).unwrap();
        let (source, kind) = match number {
            1 => (CHILD, asked()),
            2 => (CHILD, answered()),
            _ => (GOAL, TimelineKind::FirstStart),
        };
        fixtures::committed(
            store,
            Box::new([fixtures::header(number.checked_add(1).unwrap()), event(GOAL, source, number, at, kind)]),
        );
    }
}

const NEED: NeedIdentity = NeedIdentity { task: GOAL, object: NeedObject::Question { message: 19 } };

fn need_scope() -> NeedScope {
    NeedScope { project: 1, audience: Box::new([tasks::PersonAddress::Person(ALICE)]) }
}

fn asked() -> TimelineKind {
    TimelineKind::NeedAsked {
        need: NEED,
        scope: need_scope(),
        question: NeedQuestion::Question { words: NeedText { bytes: Box::from(&b"Keep both?"[..]), cut: false } },
    }
}

fn answered() -> TimelineKind {
    TimelineKind::NeedAnswered { need: NEED, scope: need_scope(), actor: tasks::Party::Person(ALICE + 1), choice: None }
}

const BYTES: u64 = 32_768;

fn position(task: u64, at: u64, source: u64, number: u64) -> reads::TimelinePosition {
    reads::TimelinePosition { task, at: tasks::Newest::of(at), source, number }
}

fn numbers(page: &reads::TimelinePage) -> Box<[u64]> {
    let mut found = List::with_capacity(page.events.len());
    for event in &page.events {
        found.push(event.number).unwrap();
    }
    found.into_boxed()
}

#[test]
fn timeline_seeks_32_then_8_then_none_with_the_same_rows_after_restart() {
    let mut store = fixtures::opened_with_budget(131_072);
    forty(&mut store);
    let first = read(&mut store, ALICE, None, BYTES).unwrap();
    assert_eq!(
        numbers(&first).as_ref(),
        &[
            40, 39, 38, 37, 36, 35, 34, 33, 32, 31, 30, 29, 28, 27, 26, 25, 24, 23, 22, 21, 20, 19, 18, 17, 16, 15, 14,
            13, 12, 11, 10, 9,
        ]
    );
    assert_eq!(first.next, Some(position(GOAL, 18, GOAL, 9)));
    let second = read(&mut store, ALICE, first.next, BYTES).unwrap();
    assert_eq!(numbers(&second).as_ref(), &[8, 7, 6, 5, 4, 3, 2, 1]);
    let [resolved, asked_row] = second.events.as_slice().get(6..).unwrap() else { panic!("two need events") };
    assert_eq!(resolved.kind, answered());
    assert_eq!(asked_row.kind, asked());
    assert_eq!(asked_row.task, resolved.task);
    assert_eq!(asked_row.task.task, CHILD, "the address is not the asker");
    assert_eq!(asked_row.task.title.as_ref(), b"One part");
    assert!(second.next.is_none());
    let last = Some(position(GOAL, 2, CHILD, 1));
    let empty = read(&mut store, ALICE, last, BYTES).unwrap();
    assert!(empty.events.is_empty() && empty.next.is_none());
    assert_eq!(read(&mut store, ALICE, Some(position(CHILD, 18, GOAL, 9)), BYTES), Err(reads::Why::Malformed));
    assert_eq!(read(&mut store, ALICE, None, 1), Err(reads::Why::Busy));

    let mut store = fixtures::reopen(store);
    let opened = fixtures::run(
        &mut store,
        Request::Open {
            purpose: crate::Purpose::Serve,
            owner: Token::new(1),
            root: fixtures::ROOT,
            installation: fixtures::INSTALLATION,
        },
    );
    let Some(Event::Opened { last: 41, .. }) = opened.first() else { panic!("{opened:?}") };
    assert_eq!(read(&mut store, ALICE, None, BYTES).unwrap(), first);
    assert_eq!(read(&mut store, ALICE, first.next, BYTES).unwrap(), second);
    assert_eq!(read(&mut store, ALICE, last, BYTES).unwrap(), empty);
}

#[test]
fn timeline_continuation_seeks_the_key_even_after_it_is_erased_and_the_clock_steps_back() {
    let mut store = fixtures::opened_with_budget(131_072);
    forty(&mut store);
    let first = read(&mut store, ALICE, None, BYTES).unwrap();
    let cursor = first.next.unwrap();
    fixtures::committed(
        &mut store,
        Box::new([
            fixtures::header(42),
            Write::Erase(key(cursor)),
            event(GOAL, GOAL, 41, 100, TimelineKind::FirstStart),
            event(GOAL, GOAL, 42, 16, TimelineKind::FirstStart),
        ]),
    );
    fixtures::committed(
        &mut store,
        Box::new([fixtures::header(43), event(GOAL, CHILD, 3, 16, TimelineKind::FirstStart)]),
    );
    let second = read(&mut store, ALICE, Some(cursor), BYTES).unwrap();
    assert_eq!(numbers(&second).as_ref(), &[8, 42, 3, 7, 6, 5, 4, 3, 2, 1]);
    assert_eq!(second.events.get(2).unwrap().task.task, CHILD, "wall ties sort by source, then number");
    assert!(second.next.is_none());
    assert_eq!(read(&mut store, ALICE, None, BYTES).unwrap().events.get(0).unwrap().number, 41);
}

fn key(cursor: reads::TimelinePosition) -> core::Key {
    core::Key::Tasks(tasks::Key::Timeline {
        task: cursor.task,
        at: cursor.at,
        source: cursor.source,
        number: cursor.number,
    })
}

fn erase(store: &mut Store, task: u64, commit: u64) -> core::Key {
    let result = load(store, fixtures::read(ALICE, reads::Scope::TaskOwnRows { task }));
    let Answer::Rows(Rows::Read { rows, next: None }) = result else { panic!("task rows: {result:?}") };
    let [row] = rows.as_ref() else { panic!("one timeline row: {rows:?}") };
    let key = row.value.key();
    fixtures::committed(
        store,
        Box::new([fixtures::header(commit), Write::Erase(key.clone()), Write::DropHistory { task }]),
    );
    key
}

#[test]
fn timeline_erasure_removes_owned_rows_without_touching_ancestor_copies() {
    let mut store = fixtures::opened();
    owner(&mut store);
    fixtures::committed(
        &mut store,
        Box::new([fixtures::header(2), event(CHILD, CHILD, 1, 30, asked()), event(GOAL, CHILD, 1, 30, asked())]),
    );
    let own = key(position(CHILD, 30, CHILD, 1));
    let parent = key(position(GOAL, 30, CHILD, 1));
    let own_bytes = crate::keys::encode(&own, store.limits.store.key).unwrap();
    let parent_bytes = crate::keys::encode(&parent, store.limits.store.key).unwrap();
    let before = fixtures::get_kv(&mut store, &own_bytes).expect("child's stored event");
    assert_eq!(fixtures::get_kv(&mut store, &parent_bytes), Some(before), "both values are just the event");
    assert_eq!(erase(&mut store, CHILD, 3), own);
    assert_eq!(fixtures::get_kv(&mut store, &own_bytes), None);
    let copied = read(&mut store, ALICE, None, BYTES).unwrap();
    assert_eq!(copied.events.get(0).unwrap().kind, asked());
    assert_eq!(copied.events.get(0).unwrap().task.task, CHILD);
    assert_eq!(erase(&mut store, GOAL, 4), parent);
    assert_eq!(fixtures::get_kv(&mut store, &parent_bytes), None);
}
