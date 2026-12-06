use super::{ALICE, CHILD, GOAL, Store, core, fixtures, load, reads, tasks};
use crate::{Event, Request, Write};
use core::engine::store::{Answer, Rows};
use skein_lib::{List, Token, Wall};
use tasks::timeline::{
    NeedIdentity, NeedObject, NeedQuestion, NeedScope, NeedText, TimelineEvent, TimelineFact, TimelineKind,
    TimelineSeal, TimelineTask,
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

fn fact(source: u64, number: u64, at: u64) -> Write {
    event(source, number, at, TimelineKind::FirstStart)
}

fn event(source: u64, number: u64, at: u64, kind: TimelineKind) -> Write {
    fixtures::save(core::Record::Tasks(tasks::Stored::Timeline(Box::new(TimelineFact {
        event: TimelineEvent {
            number,
            at: Wall::from_nanos(at),
            task: TimelineTask { task: source, title: Box::from(&b"One part"[..]) },
            kind,
        },
        also: if source == CHILD { Box::new([GOAL]) } else { Box::new([]) },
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

fn written(store: &mut Store, source: u64, first: u64, last: u64) {
    for number in first..=last {
        let next = store.stores.store.last().checked_add(1).expect("test commit room");
        let at = if source == CHILD || (number <= 36 && number % 2 == 0) {
            44
        } else if number <= 36 {
            40
        } else {
            42
        };
        let write = match (source, number) {
            (CHILD, 1) => event(source, number, at, asked()),
            (CHILD, 18) => event(source, number, at, answered()),
            _ => fact(source, number, at),
        };
        fixtures::committed(store, Box::new([fixtures::header(next), write]));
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

#[test]
fn timeline_seek_keeps_the_wall_order_and_original_commit_cut_across_restart() {
    let mut store = fixtures::opened_with_budget(131_072);
    owner(&mut store);
    written(&mut store, GOAL, 1, 36);
    written(&mut store, CHILD, 1, 18);
    let first = read(&mut store, ALICE, None, 32_768).unwrap();
    assert_eq!(first.events.len(), 32);
    assert_eq!(first.events.get(18).unwrap().kind, asked());
    assert_eq!(first.events.get(18).unwrap().task.task, CHILD, "the relay key is not the asker");
    let cursor = first.next.unwrap();
    assert_eq!(read(&mut store, ALICE + 1, Some(cursor), 32_768), Err(reads::Why::Malformed));
    written(&mut store, GOAL, 37, 100);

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
    let Some(Event::Opened { last: 119, .. }) = opened.first() else { panic!("{opened:?}") };
    let mut seen = List::with_capacity(54);
    for event in &first.events {
        seen.push((event.at.as_nanos(), event.task.task, event.number)).unwrap();
    }
    let mut after = Some(cursor);
    for turn in 0_u8..4 {
        let page = read(&mut store, ALICE, after, 32_768).unwrap();
        if cursor == after.unwrap() {
            assert_eq!(page.events.len(), 4, "only the old remainder at wall 44 precedes the cut");
            assert_eq!(
                page.events.get(3).unwrap().kind,
                answered(),
                "the cold resolution is joined after the lifecycle page cut"
            );
        } else if turn == 1 {
            assert!(page.events.is_empty() && page.next.is_some());
        }
        for event in &page.events {
            seen.push((event.at.as_nanos(), event.task.task, event.number)).unwrap();
        }
        after = page.next;
        if after.is_none() {
            break;
        }
    }
    assert!(after.is_none());
    let mut expected = List::with_capacity(54);
    for n in 1_u64..=36 {
        if n % 2 == 0 {
            expected.push((44, GOAL, n)).unwrap();
        }
    }
    for n in 1_u64..=18 {
        expected.push((44, CHILD, n)).unwrap();
    }
    for n in 1_u64..=36 {
        if n % 2 != 0 {
            expected.push((40, GOAL, n)).unwrap();
        }
    }
    assert_eq!(seen.as_slice(), expected.as_slice());
    let fresh = read(&mut store, ALICE, None, 32_768).unwrap();
    let fresh = read(&mut store, ALICE, fresh.next, 32_768).unwrap();
    assert_eq!(fresh.events.get(4).unwrap().at, Wall::from_nanos(42));
}

#[test]
fn timeline_retention_hides_before_erasure_and_invalidates_the_parent_cut() {
    let mut store = fixtures::opened();
    owner(&mut store);
    fixtures::committed(&mut store, Box::new([fixtures::header(2), fact(CHILD, 1, 30), fact(GOAL, 1, 20)]));
    let index = core::Key::Tasks(tasks::Key::TimelineIndex {
        address: GOAL,
        at: tasks::Newest::of(30),
        source: CHILD,
        number: 1,
    });
    let index = crate::keys::encode(&index, store.limits.store.key).unwrap();
    assert!(fixtures::get_kv(&mut store, &index).is_some());
    let cursor = read(&mut store, ALICE, None, 200).unwrap().next.unwrap();
    fixtures::committed(
        &mut store,
        Box::new([
            fixtures::header(3),
            fixtures::save(core::Record::Tasks(tasks::Stored::TimelineSeal(TimelineSeal {
                task: CHILD,
                epoch: 0,
                hidden: true,
            }))),
            fixtures::save(core::Record::Tasks(tasks::Stored::TimelineSeal(TimelineSeal {
                task: GOAL,
                epoch: 0,
                hidden: false,
            }))),
        ]),
    );
    assert_eq!(read(&mut store, ALICE, Some(cursor), 32_768), Err(reads::Why::Gone));
    let page = read(&mut store, ALICE, None, 32_768).unwrap();
    assert_eq!(page.events.len(), 1);
    assert_eq!(page.events.as_slice().first().unwrap().task.task, GOAL);
    fixtures::committed(
        &mut store,
        Box::new([
            fixtures::header(4),
            Write::Erase(core::Key::Tasks(tasks::Key::Timeline { task: CHILD, number: 1 })),
        ]),
    );
    assert_eq!(fixtures::get_kv(&mut store, &index), None);
    assert_eq!(read(&mut store, ALICE, None, 32_768), Ok(page));
    assert_eq!(read(&mut store, ALICE, None, 1), Err(reads::Why::Busy));
}
