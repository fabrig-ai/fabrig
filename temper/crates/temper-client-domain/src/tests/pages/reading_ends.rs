//! A history read that ends for good on a chat's page and on an agent's page: the page keeps what it holds, says
//! it could not load, asks nothing by time alone, asks once more when the person moves toward the missing lines,
//! and still sends what the person writes.
use super::fixtures::{self, chat as f};
use crate::pages::{
    Act, Request,
    task::{Shape, Task},
};
use jig_client::{
    Event, Readable, Told, contract as c,
    thread::window::{Edge, End},
};
use skein_lib::{Duration, Queue, Time};

const OUTPUTS: u32 = 16;
const SERIAL: u64 = 37;
/// The quiet interval a lasting end must leave unasked.
const QUIET: Duration = Duration::from_secs(120);

/// The ends no later read can change: a refusal, a body the client cannot decode and a line past what it takes.
fn lasting() -> [c::ReadNone; 3] {
    [c::ReadNone::Refused, c::ReadNone::Malformed, c::ReadNone::TooLarge { bytes: u64::MAX }]
}
fn answer(page: c::ActivityPage) -> jig_client::Readout {
    jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Activity(Box::new(page))))
}
/// An opening page with no rows that names older ones: the page asks for them at once.
fn opening() -> jig_client::Readout {
    let before = Some(c::Cursor::new(Box::from(*b"older"), 5).unwrap());
    answer(c::ActivityPage { rows: skein_lib::List::with_capacity(0), before, after: None, cut: false })
}
fn ended(why: c::ReadNone) -> jig_client::Readout {
    jig_client::Readout::Jig(c::ReadResult::None(why))
}
fn older_read(handle: jig_client::Handle) -> Request {
    let before = Some(c::Cursor::new(Box::from(*b"older"), 5).unwrap());
    Request::Client(Event::Read {
        handle,
        read: Readable::Jig(c::Read::Activity { task: f::TASK, before, thinking: false }),
    })
}
fn newest_read(handle: jig_client::Handle) -> Request {
    Request::Client(Event::Read {
        handle,
        read: Readable::Jig(c::Read::Activity { task: f::TASK, before: None, thinking: false }),
    })
}

#[test]
fn a_chats_lasting_end_is_asked_again_only_by_the_person() {
    for why in lasting() {
        for (act, newest) in [(Act::Older, false), (Act::Latest, true)] {
            let mut f = f::opened();
            while f.out.pop().is_some() {}
            let handle = f.chat.activity;
            f.chat.told(Time::ZERO, &f.client, Told::Page { handle, page: opening() }, &mut f.out);
            assert_eq!(f.out.pop(), Some(older_read(handle)), "the opening page asks for the older ones");
            f.chat.told(Time::ZERO, &f.client, Told::Page { handle, page: ended(why) }, &mut f.out);
            assert!(f.chat.thread.read_failed.is_some(), "{why:?}: the page says it could not load");
            // The newest lines have gone from the window, so Latest has them to read.
            f.chat.thread.lines.edges.before = Edge::Dropped;
            assert_eq!(f.chat.next_deadline(), None, "{why:?}");
            f.chat.fire(Time::ZERO.saturating_add(QUIET), &mut f.out);
            assert!(f.out.is_empty(), "{why:?}: a lasting end is not asked again by time alone");
            f.chat.act(&fixtures::env(&fixtures::limits()), &f.client, act.clone(), &mut { SERIAL }, &mut f.out);
            let expected = if newest { newest_read(handle) } else { older_read(handle) };
            assert_eq!(f.out.pop(), Some(expected), "{why:?}: {act:?} asks once");
            assert!(f.out.is_empty(), "{why:?}: {act:?}");
        }
    }
}

#[test]
fn an_agents_lasting_end_is_asked_again_only_by_the_person() {
    for why in lasting() {
        let mut f = f::opened();
        let mut page = Task::new(f::TASK, f::FIRST, &fixtures::limits(), &mut Queue::with_capacity(OUTPUTS));
        page.shape = Shape::Agent;
        while f.out.pop().is_some() {}
        let handle = page.activity;
        page.told(Time::ZERO, &f.client, Told::Page { handle, page: opening() }, &mut f.out);
        assert_eq!(f.out.pop(), Some(older_read(handle)), "the opening page asks for the older ones");
        page.told(Time::ZERO, &f.client, Told::Page { handle, page: ended(why) }, &mut f.out);
        assert_eq!(page.thread.read_failed, Some(End::After), "{why:?}: the page says it could not load");
        assert_eq!(page.next_deadline(), None, "{why:?}");
        page.fire(Time::ZERO.saturating_add(QUIET), &mut f.out);
        assert!(f.out.is_empty(), "{why:?}: a lasting end is not asked again by time alone");
        page.act(&fixtures::env(&fixtures::limits()), &f.client, Act::Older, &mut { SERIAL }, &mut f.out);
        assert_eq!(f.out.pop(), Some(older_read(handle)), "{why:?}: Older asks once");
        assert!(f.out.is_empty(), "{why:?}");
    }
}

#[test]
fn a_message_is_still_sent_after_a_read_ends() {
    let mut f = f::with_delegate();
    let mut task = f::task();
    task.acts = fixtures::acts::offered(c::ActKind::Message, c::Admission::Allowed);
    f.chat.final_task = Some(Box::new(task));
    let handle = f.chat.activity;
    f.chat.told(Time::ZERO, &f.client, Told::Page { handle, page: opening() }, &mut f.out);
    assert_eq!(f.out.pop(), Some(older_read(handle)));
    f.chat.told(
        Time::ZERO,
        &f.client,
        Told::Page { handle, page: ended(c::ReadNone::TooLarge { bytes: 1 }) },
        &mut f.out,
    );
    f.chat.words = Box::from(*b"Sent after the read ended");
    f.chat.act(&fixtures::env(&fixtures::limits()), &f.client, Act::Send, &mut { SERIAL }, &mut f.out);
    let mut sends = 0_u32;
    while let Some(request) = f.out.pop() {
        if let Request::Client(Event::Send { .. }) = request {
            sends += 1;
        }
    }
    assert_eq!(sends, 1, "the composer still sends once its history read has ended");
}

#[test]
fn a_commit_announced_while_reading_back_asks_nothing_until_latest() {
    const COMMITTED: u64 = 4;
    let mut f = f::opened();
    while f.out.pop().is_some() {}
    f.chat.thread.reading = None;
    f.chat.thread.lines.edges.before = Edge::Dropped;
    let mut task = f::task();
    task.activity = COMMITTED;
    f::deliver(&mut f.client, f.watch, task);
    f.chat.told(Time::ZERO, &f.client, Told::Changed { handle: f.chat.document }, &mut f.out);
    assert!(f.out.is_empty(), "the end reads nothing while the person is away from it");
    f.chat.act(&fixtures::env(&fixtures::limits()), &f.client, Act::Latest, &mut { SERIAL }, &mut f.out);
    assert_eq!(f.out.pop(), Some(newest_read(f.chat.activity)), "Latest reads the end");
}
