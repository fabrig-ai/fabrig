//! The task page's ended-child reads (temper/docs/design/client/domain-crates.md, 4.1).
use super::super::fixtures::{self, chat as f};
use crate::pages::{
    Request,
    task::{Shape, Task},
};
use jig_client::{Event, Handle, Readable, Told, contract as c};
use skein_lib::{List, Queue, Time};

const OUTPUTS: u32 = 16;
const FIRST: u64 = f::FIRST;
const PRIORITY: u32 = 1;

fn opened() -> (Task, f::Fixture) {
    let mut fixture = f::opened();
    let mut page = Task::new(f::TASK, FIRST, &fixtures::limits(), &mut Queue::with_capacity(OUTPUTS));
    while fixture.out.pop().is_some() {}
    page.told(Time::ZERO, &fixture.client, Told::Changed { handle: page.document }, &mut fixture.out);
    (page, fixture)
}

fn handles(out: &mut Queue<Request>) -> Box<[Handle]> {
    let mut handles = List::with_capacity(OUTPUTS);
    while let Some(request) = out.pop() {
        if let Request::Client(Event::Unwatch { handle }) = request {
            handles.push(handle).expect("handles fit");
        }
    }
    handles.into_boxed()
}

fn procedure() -> (Task, f::Fixture) {
    let (mut page, mut fixture) = opened();
    while fixture.out.pop().is_some() {}
    let mut task = f::task();
    task.chip.executor = c::ChipExecutor::Procedure { connector: fixtures::FORGE, kind: 2 };
    f::deliver(&mut fixture.client, fixture.watch, task);
    page.told(Time::ZERO, &fixture.client, Told::Changed { handle: page.document }, &mut fixture.out);
    (page, fixture)
}
fn ended_read(page: &Task) -> Request {
    Request::Client(Event::Read {
        handle: page.ended.as_ref().expect("procedure's ended children").handle,
        read: Readable::Jig(c::Read::Tasks {
            query: c::TaskQuery {
                parts: List::with_capacity(0),
                project: None,
                requester: None,
                root: None,
                parent: Some(f::TASK),
                label: None,
                phase: Some(c::PhaseClass::Ended),
                executor: None,
                tracked: None,
                work_roots: false,
                order: c::QueryOrder::Ended,
            },
            live: None,
            ended: None,
        }),
    })
}
fn ended_page(cut: bool) -> c::TaskPage {
    c::TaskPage {
        ended_mark: 0,
        live: List::with_capacity(0),
        live_after: None,
        ended: c::EndedGroup::Rows { rows: List::with_capacity(0), after: None, cut },
    }
}
fn answer_ended(page: &mut Task, fixture: &mut f::Fixture, reply: c::TaskPage) {
    let handle = page.ended.as_ref().expect("ended children").handle;
    assert!(page.told(
        Time::ZERO,
        &fixture.client,
        Told::Page {
            handle,
            page: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Tasks(Box::new(reply)))),
        },
        &mut fixture.out,
    ));
}
#[test]
fn every_procedure_reads_its_ended_children_on_its_own_handle() {
    for connector in [fixtures::FORGE, fixtures::FORGE + 1] {
        let (mut page, mut fixture) = opened();
        while fixture.out.pop().is_some() {}
        let next = page.next;
        let mut task = f::task();
        task.chip.executor = c::ChipExecutor::Procedure { connector, kind: 2 };
        f::deliver(&mut fixture.client, fixture.watch, task);
        page.told(Time::ZERO, &fixture.client, Told::Changed { handle: page.document }, &mut fixture.out);
        assert_eq!(page.ended.as_ref().unwrap().handle.number, next);
        assert_eq!(page.next, next + 1);
        assert_eq!(fixture.out.pop(), Some(ended_read(&page)));
        assert!(fixture.out.is_empty());
        assert!(page.ended.as_ref().unwrap().reading);
        assert!(!page.ended.as_ref().unwrap().stale);
    }
}
#[test]
fn agent_and_person_tasks_do_not_read_ended_children() {
    for executor in [
        c::ChipExecutor::Agent { charter: 1, scope: None, kind: None },
        c::ChipExecutor::Party { party: 73 },
        c::ChipExecutor::Role { project: fixtures::PROJECT, role: 1 },
    ] {
        let (mut page, mut fixture) = opened();
        while fixture.out.pop().is_some() {}
        let mut task = f::task();
        task.chip.executor = executor;
        task.priority = None;
        f::deliver(&mut fixture.client, fixture.watch, task);
        for handle in [page.document, page.tree] {
            page.told(Time::ZERO, &fixture.client, Told::Changed { handle }, &mut fixture.out);
        }
        assert!(page.ended.is_none());
        assert!(fixture.out.is_empty());
    }
}
#[test]
fn tree_and_document_changes_read_ended_children_again() {
    let (mut page, mut fixture) = procedure();
    assert_eq!(fixture.out.pop(), Some(ended_read(&page)));
    for handle in [page.tree, page.document] {
        answer_ended(&mut page, &mut fixture, ended_page(false));
        assert!(fixture.out.is_empty());
        page.told(Time::ZERO, &fixture.client, Told::Changed { handle }, &mut fixture.out);
        assert_eq!(fixture.out.pop(), Some(ended_read(&page)));
        assert!(fixture.out.is_empty());
    }
}
#[test]
fn changes_during_an_ended_read_coalesce_into_one_more_read() {
    let (mut page, mut fixture) = procedure();
    assert_eq!(fixture.out.pop(), Some(ended_read(&page)));
    for handle in [page.tree, page.document, page.tree] {
        page.told(Time::ZERO, &fixture.client, Told::Changed { handle }, &mut fixture.out);
        assert!(fixture.out.is_empty());
    }
    assert!(page.ended.as_ref().unwrap().stale);
    answer_ended(&mut page, &mut fixture, ended_page(false));
    assert_eq!(fixture.out.pop(), Some(ended_read(&page)));
    assert!(fixture.out.is_empty());
    assert!(page.ended.as_ref().unwrap().reading);
    assert!(!page.ended.as_ref().unwrap().stale);
    answer_ended(&mut page, &mut fixture, ended_page(true));
    assert!(fixture.out.is_empty());
    assert!(!page.ended.as_ref().unwrap().reading);
}
#[test]
fn an_ended_reply_replaces_the_kept_page() {
    let (mut page, mut fixture) = procedure();
    while fixture.out.pop().is_some() {}
    for cut in [false, true] {
        if cut {
            page.told(Time::ZERO, &fixture.client, Told::Changed { handle: page.tree }, &mut fixture.out);
            assert_eq!(fixture.out.pop(), Some(ended_read(&page)));
        }
        let reply = ended_page(cut);
        answer_ended(&mut page, &mut fixture, reply.clone());
        assert_eq!(page.ended.as_ref().unwrap().page.as_deref(), Some(&reply));
        assert!(!page.ended.as_ref().unwrap().reading);
        assert!(fixture.out.is_empty());
    }
}
#[test]
fn another_reply_keeps_the_ended_page_and_frees_the_next_read() {
    let (mut page, mut fixture) = procedure();
    while fixture.out.pop().is_some() {}
    let kept = ended_page(false);
    answer_ended(&mut page, &mut fixture, kept.clone());
    let handle = page.ended.as_ref().unwrap().handle;
    for stale in [false, true] {
        page.told(Time::ZERO, &fixture.client, Told::Changed { handle: page.tree }, &mut fixture.out);
        assert_eq!(fixture.out.pop(), Some(ended_read(&page)));
        if stale {
            page.told(Time::ZERO, &fixture.client, Told::Changed { handle: page.document }, &mut fixture.out);
        }
        page.told(
            Time::ZERO,
            &fixture.client,
            Told::Page {
                handle,
                page: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Task(Box::new(f::task())))),
            },
            &mut fixture.out,
        );
        assert_eq!(page.ended.as_ref().unwrap().page.as_deref(), Some(&kept));
        assert_eq!(page.ended.as_ref().unwrap().reading, stale);
        if stale {
            assert_eq!(fixture.out.pop(), Some(ended_read(&page)));
        }
        assert!(fixture.out.is_empty());
    }
}
#[test]
fn leaving_a_procedure_unwatches_its_ended_read_handle() {
    let (page, mut fixture) = procedure();
    while fixture.out.pop().is_some() {}
    let next = page.leave(&mut fixture.out);
    assert_eq!(next, page.next);
    assert_eq!(
        handles(&mut fixture.out).as_ref(),
        [page.document, page.tree, page.activity, page.run.unwrap(), page.ended.as_ref().unwrap().handle],
    );
}

fn goal() -> (Task, f::Fixture) {
    let (mut page, mut fixture) = opened();
    while fixture.out.pop().is_some() {}
    let mut task = f::task();
    task.chip.executor = c::ChipExecutor::Agent { charter: 1, scope: None, kind: None };
    task.priority = Some(PRIORITY);
    f::deliver(&mut fixture.client, fixture.watch, task);
    page.told(Time::ZERO, &fixture.client, Told::Changed { handle: page.document }, &mut fixture.out);
    (page, fixture)
}
fn opening_goal_reads(out: &mut Queue<Request>) {
    let Some(Request::Client(Event::Watch { subject, .. })) = out.pop() else {
        panic!("the goal's findings watch");
    };
    assert_eq!(
        subject,
        crate::forge::findings::goal_watching(fixtures::PROJECT, f::TASK, &fixtures::limits().forge).unwrap()
    );
    let Some(Request::Client(Event::Read { read: Readable::Jig(c::Read::Task { .. }), .. })) = out.pop() else {
        panic!("the goal's requester read");
    };
    let Some(Request::Client(Event::Read { read: Readable::Jig(c::Read::Notes { .. }), .. })) = out.pop() else {
        panic!("the goal's report read");
    };
    let Some(Request::Client(Event::Read { read: Readable::Jig(c::Read::Tasks { .. }), .. })) = out.pop() else {
        panic!("the goal's own line read");
    };
}
#[test]
fn a_goal_reads_its_ended_delegates_on_its_own_handle() {
    let (page, mut fixture) = goal();
    let ended = page.ended.as_ref().unwrap();
    assert_eq!(page.shape, Shape::Tracked);
    // The ended page is followed by the findings, report, own-line and requester handles.
    assert_eq!(page.next, ended.handle.number + 5);
    assert_ne!(ended.handle, page.document);
    assert_ne!(ended.handle, page.tree);
    assert_ne!(ended.handle, page.activity);
    assert_ne!(Some(ended.handle), page.run);
    assert!(ended.reading);
    assert!(!ended.stale);
    assert_eq!(fixture.out.pop(), Some(ended_read(&page)));
    opening_goal_reads(&mut fixture.out);
    assert!(fixture.out.is_empty());
}
#[test]
fn a_goals_tree_and_document_changes_reread_one_page_at_a_time() {
    let (mut page, mut fixture) = goal();
    assert_eq!(fixture.out.pop(), Some(ended_read(&page)));
    opening_goal_reads(&mut fixture.out);
    for handle in [page.tree, page.document] {
        let kept = ended_page(false);
        answer_ended(&mut page, &mut fixture, kept.clone());
        assert!(fixture.out.is_empty());
        page.told(Time::ZERO, &fixture.client, Told::Changed { handle }, &mut fixture.out);
        assert_eq!(fixture.out.pop(), Some(ended_read(&page)));
        for handle in [page.document, page.tree, handle] {
            page.told(Time::ZERO, &fixture.client, Told::Changed { handle }, &mut fixture.out);
            assert!(fixture.out.is_empty());
        }
        let ended = page.ended.as_ref().unwrap();
        assert!(ended.reading && ended.stale);
        assert_eq!(ended.page.as_deref(), Some(&kept));
        answer_ended(&mut page, &mut fixture, ended_page(true));
        assert_eq!(fixture.out.pop(), Some(ended_read(&page)));
        assert!(fixture.out.is_empty());
        let ended = page.ended.as_ref().unwrap();
        assert!(ended.reading && !ended.stale);
    }
    answer_ended(&mut page, &mut fixture, ended_page(false));
    assert!(!page.ended.as_ref().unwrap().reading);
    assert!(fixture.out.is_empty());
}
