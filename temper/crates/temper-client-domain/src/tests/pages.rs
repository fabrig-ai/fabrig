mod models;
mod needs;
mod only_you;
mod team;
mod tell;
mod terminal;
use crate::ChatsFilter;
mod accounts;
mod all_home;
mod builders;
mod changes;
mod chat;
mod chats;
mod composer;
mod connect_model;
mod delete_project;
mod findings;
mod goals;
mod home;
mod how;
mod inbox;
mod kept;
mod live_lists;
mod members;
mod milestones;
mod parts;
mod paste;
mod piece;
mod project_pages;
mod rail;
mod reading_ends;
mod ready_adoption;
mod switcher;
mod talk;
mod task;
mod welcome;
mod work;
use super::fixtures;
use crate::{
    Action, Address,
    pages::{self, Act, Event, Pages, Request},
};
use jig_client::{Link, Told};
use skein_lib::Queue;
const PAGES: jig_client::Asker = jig_client::Asker(2);

#[test]
fn the_pages_watch_me_from_start_under_their_own_asker() {
    let root = crate::unlinked(&fixtures::limits(), fixtures::SEED);
    let mut pages = Pages::new();
    let mut out = Queue::with_capacity(2);
    pages::step(&mut pages, &fixtures::env(&fixtures::limits()), root.client(), Event::Started, &mut out);
    assert_eq!(
        out.pop(),
        Some(Request::Client(jig_client::Event::Watch {
            handle: jig_client::Handle { asker: PAGES, number: 0 },
            subject: jig_client::Watchable::Jig(jig_client::contract::Subject::Me),
        }))
    );
    assert!(out.is_empty(), "the frame's accounts watch waits for the hello");
    pages::step(
        &mut pages,
        &fixtures::env(&fixtures::limits()),
        root.client(),
        Event::Link { link: Link::Live },
        &mut out,
    );
    assert_eq!(
        out.pop(),
        Some(Request::Client(jig_client::Event::Watch {
            handle: pages::accounts::handle(),
            subject: jig_client::Watchable::Jig(jig_client::contract::Subject::Accounts),
        }))
    );
    assert!(out.is_empty());
}
#[test]
fn an_asker_naming_pages_reaches_the_pages_child() {
    let limits = fixtures::limits();
    let mut root = crate::unlinked(&limits, fixtures::SEED);
    let before = pages::shown(root.pages());
    crate::route::told(
        &mut root,
        &fixtures::env(&limits),
        Told::Changed { handle: pages::me_handle() },
        &mut Queue::uncapped(),
    );
    assert_eq!(pages::shown(root.pages()), before + 1);
}
#[test]
fn sign_out_gives_the_client_one_sign_out() {
    let root = crate::unlinked(&fixtures::limits(), fixtures::SEED);
    let mut pages = Pages::new();
    let mut out = Queue::with_capacity(2);
    pages::step(
        &mut pages,
        &fixtures::env(&fixtures::limits()),
        root.client(),
        Event::Act { act: Act::SignOut },
        &mut out,
    );
    assert_eq!(out.pop(), Some(Request::Client(jig_client::Event::SignOut)));
    assert!(out.is_empty());
}
#[test]
fn a_client_started_again_opens_at_the_inbox() {
    let root = crate::unlinked(&fixtures::limits(), fixtures::SEED);
    let mut pages = Pages::new();
    let mut out = Queue::with_capacity(2);
    pages::step(
        &mut pages,
        &fixtures::env(&fixtures::limits()),
        root.client(),
        Event::Went { address: Address::Chats { filter: ChatsFilter::All } },
        &mut out,
    );
    pages::step(&mut pages, &fixtures::env(&fixtures::limits()), root.client(), Event::Started, &mut out);
    assert_eq!(pages.address(), &Address::Inbox { filter: crate::address::Filter::ALL });
}
#[test]
fn a_link_state_change_prints_the_page_again() {
    let limits = fixtures::limits();
    let mut root = crate::unlinked(&limits, fixtures::SEED);
    let before = crate::shown(&root);
    crate::route::told(&mut root, &fixtures::env(&limits), Told::Link { link: Link::Offline }, &mut Queue::uncapped());
    assert!(crate::shown(&root) > before);
}
#[test]
fn the_pages_sign_out_act_reaches_the_shared_client() {
    let limits = fixtures::limits();
    let mut root = crate::unlinked(&limits, fixtures::SEED);
    let mut out = Queue::uncapped();
    crate::step(
        &mut root,
        &fixtures::env(&limits),
        crate::Event::Act { action: Action::Pages(Act::SignOut) },
        &mut out,
    );
    assert_eq!(root.client().link().state, Link::SignedOut);
}

#[test]
fn leaving_a_page_unwatches_its_handles_and_drops_their_tells() {
    const LEFT: jig_client::Handle = jig_client::Handle { asker: PAGES, number: 1 };
    let limits = fixtures::limits();
    let mut root = crate::unlinked(&limits, fixtures::SEED);
    let watch = fixtures::start(&mut root, skein_lib::List::with_capacity(0));
    let mut out = Queue::uncapped();
    fixtures::confirm(&mut root, watch, fixtures::PARTY, &mut out);
    crate::step(
        &mut root,
        &fixtures::env(&limits),
        crate::Event::Went { place: crate::Place::Address(Address::Inbox { filter: crate::address::Filter::ALL }) },
        &mut out,
    );
    fixtures::opened(&mut root, &mut out);
    crate::step(
        &mut root,
        &fixtures::env(&limits),
        crate::Event::Went { place: crate::Place::Address(Address::Adopt { project: fixtures::PROJECT }) },
        &mut out,
    );
    let mut closes = 0_u32;
    while let Some(request) = out.pop() {
        if let crate::Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: jig_client::Down::Close { .. } },
        } = request
        {
            closes += 1;
        }
    }
    assert!(closes > 0, "the inbox's watch is closed on leaving");
    let before = pages::shown(root.pages());
    crate::route::told(&mut root, &fixtures::env(&limits), Told::Changed { handle: LEFT }, &mut out);
    assert_eq!(pages::shown(root.pages()), before);
}

#[test]
fn arriving_at_chats_sets_its_address_filter() {
    let limits = fixtures::limits();
    let root = crate::unlinked(&limits, fixtures::SEED);
    for address in
        [Address::NewChat, Address::Chats { filter: ChatsFilter::Live }, Address::Chats { filter: ChatsFilter::Closed }]
    {
        let mut pages = Pages::new();
        pages::step(
            &mut pages,
            &fixtures::env(&limits),
            root.client(),
            Event::Went { address: address.clone() },
            &mut Queue::uncapped(),
        );
        assert_eq!(pages.address(), &address);
        if let Address::Chats { filter, .. } = address {
            assert_eq!(pages.chats().unwrap().filter, filter);
        }
    }
}

#[test]
fn an_ended_task_opened_before_me_retries_a_busy_document_read() {
    use jig_client::{Down, Readable, Up, Watchable, contract as c};
    use skein_lib::{Duration, List, Time};
    const TASK: u64 = 2;
    let limits = fixtures::limits();
    let mut root = crate::unlinked(&limits, fixtures::SEED);
    let me = fixtures::start(&mut root, List::with_capacity(0));
    let address = Address::Task { task: TASK };
    let mut out = Queue::uncapped();
    crate::step(
        &mut root,
        &fixtures::env(&limits),
        crate::Event::Went { place: crate::Place::Address(Address::Inbox { filter: crate::address::Filter::ALL }) },
        &mut out,
    );
    while out.pop().is_some() {}
    assert_eq!(root.client().link().state, Link::Starting);
    assert!(root.pages().me(root.client()).is_none(), "navigation precedes the first signed-in documents");
    crate::step(
        &mut root,
        &fixtures::env(&limits),
        crate::Event::Went { place: crate::Place::Address(address.clone()) },
        &mut out,
    );
    let mut task_watch = None;
    while let Some(request) = out.pop() {
        if let crate::Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: Down::Open { watch, subject, .. } },
        } = request
            && subject == Watchable::Jig(c::Subject::Task { task: TASK })
        {
            task_watch = Some(watch);
        }
    }
    crate::step(
        &mut root,
        &fixtures::env(&limits),
        crate::Event::Client {
            event: jig_client::Event::Up {
                up: Up::WatchEnded { watch: task_watch.expect("task watch"), end: c::WatchEnd::SubjectEnded },
            },
        },
        &mut out,
    );
    let mut document_read = None;
    while let Some(request) = out.pop() {
        if let crate::Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: Down::Read { read, what } },
        } = request
            && what == Readable::Jig(c::Read::Task { task: TASK })
        {
            document_read = Some(read);
        }
    }
    crate::step(
        &mut root,
        &fixtures::env(&limits),
        crate::Event::Client {
            event: jig_client::Event::Up {
                up: Up::ReadDone {
                    read: document_read.expect("ended task read"),
                    result: jig_client::Readout::Jig(c::ReadResult::None(c::ReadNone::Busy)),
                },
            },
        },
        &mut out,
    );
    fixtures::confirm(&mut root, me, fixtures::PARTY, &mut out);
    let mut env = fixtures::env(&limits);
    env.now = Time::ZERO.saturating_add(Duration::from_secs(10));
    crate::fire(&mut root, &env, &mut out);
    assert_eq!(root.pages().address(), &address, "the person's navigation stays at the task");
    let mut retried = false;
    while let Some(request) = out.pop() {
        if let crate::Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Read { what, .. } } } =
            request
            && what == Readable::Jig(c::Read::Task { task: TASK })
        {
            retried = true;
        }
    }
    assert!(retried, "an ended task's busy document read must not leave its page empty forever");
}

const DOCUMENT_TASK: u64 = 2;
// Small's join bound, supplied as the read refusal fact.
const READ_JOINS: u32 = 4;
fn ended_task_read() -> (crate::Domain, skein_lib::Token) {
    use jig_client::{Down, Up, Watchable, contract as c};
    let limits = fixtures::limits();
    let mut root = crate::unlinked(&limits, fixtures::SEED);
    let me = fixtures::start(&mut root, skein_lib::List::with_capacity(0));
    let mut out = Queue::uncapped();
    fixtures::confirm(&mut root, me, fixtures::PARTY, &mut out);
    crate::step(
        &mut root,
        &fixtures::env(&limits),
        crate::Event::Went { place: crate::Place::Address(Address::Task { task: DOCUMENT_TASK }) },
        &mut out,
    );
    let mut watch = None;
    while let Some(request) = out.pop() {
        if let crate::Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: Down::Open { watch: token, subject, .. } },
        } = request
            && subject == Watchable::Jig(c::Subject::Task { task: DOCUMENT_TASK })
        {
            watch = Some(token);
        }
    }
    crate::step(
        &mut root,
        &fixtures::env(&limits),
        crate::Event::Client {
            event: jig_client::Event::Up {
                up: Up::WatchEnded { watch: watch.expect("task watch"), end: c::WatchEnd::SubjectEnded },
            },
        },
        &mut out,
    );
    let read = take_document_read(&mut out).expect("ended task read");
    (root, read)
}
fn take_document_read(out: &mut Queue<crate::Request>) -> Option<skein_lib::Token> {
    use jig_client::{Down, Readable, contract as c};
    let mut token = None;
    while let Some(request) = out.pop() {
        if let crate::Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: Down::Read { read, what } },
        } = request
            && what == Readable::Jig(c::Read::Task { task: DOCUMENT_TASK })
        {
            assert!(token.replace(read).is_none(), "one document read at a time");
        }
    }
    token
}
fn end_document_read(
    root: &mut crate::Domain,
    env: &skein_lib::Env<crate::Limits>,
    read: skein_lib::Token,
    result: jig_client::Readout,
) {
    crate::step(
        root,
        env,
        crate::Event::Client { event: jig_client::Event::Up { up: jig_client::Up::ReadDone { read, result } } },
        &mut Queue::uncapped(),
    );
}
#[test]
fn lasting_task_read_ends_ask_nothing_again() {
    use crate::pages::task::{DocumentRead, ReadEnd};
    use jig_client::{Readout, contract as c};
    let limits = fixtures::limits();
    for (result, why) in [
        (Readout::Jig(c::ReadResult::None(c::ReadNone::Unknown)), ReadEnd::Unknown),
        (Readout::Jig(c::ReadResult::None(c::ReadNone::Refused)), ReadEnd::NotAllowed),
        (Readout::Jig(c::ReadResult::None(c::ReadNone::Gone)), ReadEnd::Gone),
        (Readout::Jig(c::ReadResult::None(c::ReadNone::TooLarge { bytes: 1 })), ReadEnd::TooLarge),
        (Readout::Jig(c::ReadResult::None(c::ReadNone::Malformed)), ReadEnd::Malformed),
        (
            Readout::Jig(c::ReadResult::None(c::ReadNone::TooLinked { joins: READ_JOINS })),
            ReadEnd::TooLinked { joins: READ_JOINS },
        ),
        (Readout::NotServed { family: None }, ReadEnd::NotServed),
    ] {
        let (mut root, read) = ended_task_read();
        let mut env = fixtures::env(&limits);
        end_document_read(&mut root, &env, read, result);
        env.now = skein_lib::Time::ZERO.saturating_add(skein_lib::Duration::from_secs(120));
        let mut out = Queue::uncapped();
        crate::fire(&mut root, &env, &mut out);
        assert_eq!(root.pages().task().unwrap().document_read, DocumentRead::Ended { why, retry_at: None });
        assert_eq!(take_document_read(&mut out), None);
    }
}
#[test]
fn transient_task_read_ends_schedule_another_ask() {
    use jig_client::{Readout, contract as c};
    let limits = fixtures::limits();
    for result in [
        Readout::Limit,
        Readout::Jig(c::ReadResult::None(c::ReadNone::Busy)),
        Readout::Jig(c::ReadResult::None(c::ReadNone::Unreachable)),
        Readout::Jig(c::ReadResult::None(c::ReadNone::SignedOut)),
    ] {
        let (mut root, read) = ended_task_read();
        let mut env = fixtures::env(&limits);
        end_document_read(&mut root, &env, read, result);
        let due = skein_lib::Time::ZERO.saturating_add(skein_lib::Duration::from_secs(1));
        assert_eq!(pages::next_deadline(root.pages()), Some(due));
        let mut out = Queue::uncapped();
        crate::fire(&mut root, &env, &mut out);
        assert_eq!(take_document_read(&mut out), None);
        env.now = due;
        crate::fire(&mut root, &env, &mut out);
        assert!(take_document_read(&mut out).is_some());
        assert_eq!(pages::next_deadline(root.pages()), None);
    }
}
#[test]
fn task_document_backoff_reaches_thirty_seconds_and_stays() {
    use skein_lib::{Duration, Time};
    let limits = fixtures::limits();
    let (mut root, mut read) = ended_task_read();
    let mut env = fixtures::env(&limits);
    let mut out = Queue::uncapped();
    // Successive waits: 1, 2, 4, 8, 16, 30, 30, 30 seconds (client/pages/README.md).
    for seconds in [1, 3, 7, 15, 31, 61, 91, 121] {
        end_document_read(
            &mut root,
            &env,
            read,
            jig_client::Readout::Jig(jig_client::contract::ReadResult::None(jig_client::contract::ReadNone::Busy)),
        );
        let due = Time::ZERO.saturating_add(Duration::from_secs(seconds));
        assert_eq!(pages::next_deadline(root.pages()), Some(due));
        env.now = Time::ZERO.saturating_add(Duration::from_millis(seconds * 1000 - 1));
        crate::fire(&mut root, &env, &mut out);
        assert_eq!(take_document_read(&mut out), None);
        env.now = due;
        crate::fire(&mut root, &env, &mut out);
        read = take_document_read(&mut out).expect("retry at the scheduled time");
    }
}
#[test]
fn leaving_the_task_page_cancels_its_scheduled_read() {
    let limits = fixtures::limits();
    let (mut root, read) = ended_task_read();
    let mut env = fixtures::env(&limits);
    end_document_read(&mut root, &env, read, jig_client::Readout::Limit);
    let mut out = Queue::uncapped();
    crate::step(
        &mut root,
        &env,
        crate::Event::Went { place: crate::Place::Address(Address::Inbox { filter: crate::address::Filter::ALL }) },
        &mut out,
    );
    while out.pop().is_some() {}
    env.now = skein_lib::Time::ZERO.saturating_add(skein_lib::Duration::from_secs(1));
    crate::fire(&mut root, &env, &mut out);
    assert_eq!(pages::next_deadline(root.pages()), None);
    assert_eq!(take_document_read(&mut out), None);
}
#[test]
fn signing_out_cancels_the_task_documents_retry() {
    let limits = fixtures::limits();
    let (mut root, read) = ended_task_read();
    let mut env = fixtures::env(&limits);
    end_document_read(&mut root, &env, read, jig_client::Readout::Limit);
    let mut out = Queue::uncapped();
    crate::step(&mut root, &env, crate::Event::SignedOut, &mut out);
    env.now = skein_lib::Time::ZERO.saturating_add(skein_lib::Duration::from_secs(1));
    crate::fire(&mut root, &env, &mut out);
    assert_eq!(
        root.pages().task().unwrap().document_read,
        pages::task::DocumentRead::Ended { why: pages::task::ReadEnd::SignedOut, retry_at: None }
    );
    assert_eq!(take_document_read(&mut out), None);
}

#[test]
fn sign_in_ending_a_pending_task_read_schedules_another() {
    let limits = fixtures::limits();
    let (mut root, _) = ended_task_read();
    let mut env = fixtures::env(&limits);
    let mut out = Queue::uncapped();
    crate::step(
        &mut root,
        &env,
        crate::Event::Client { event: jig_client::Event::SignIn { with: jig_client::With::Transport } },
        &mut out,
    );
    let due = skein_lib::Time::ZERO.saturating_add(skein_lib::Duration::from_secs(1));
    assert_eq!(
        root.pages().task().unwrap().document_read,
        pages::task::DocumentRead::Ended { why: pages::task::ReadEnd::SignIn, retry_at: Some(due) }
    );
    while out.pop().is_some() {}
    env.now = due;
    crate::fire(&mut root, &env, &mut out);
    assert!(take_document_read(&mut out).is_some());
}
#[test]
fn sign_out_ending_a_pending_task_read_asks_nothing_again() {
    let limits = fixtures::limits();
    let (mut root, _) = ended_task_read();
    let mut env = fixtures::env(&limits);
    let mut out = Queue::uncapped();
    crate::step(&mut root, &env, crate::Event::SignedOut, &mut out);
    env.now = skein_lib::Time::ZERO.saturating_add(skein_lib::Duration::from_secs(120));
    crate::fire(&mut root, &env, &mut out);
    assert_eq!(
        root.pages().task().unwrap().document_read,
        pages::task::DocumentRead::Ended { why: pages::task::ReadEnd::SignedOut, retry_at: None }
    );
    assert_eq!(take_document_read(&mut out), None);
}

#[test]
fn a_too_linked_task_page_says_so() {
    use crate::pages::task::{DocumentRead, ReadEnd};
    let (mut root, read) = ended_task_read();
    end_document_read(
        &mut root,
        &fixtures::env(&fixtures::limits()),
        read,
        jig_client::Readout::Jig(jig_client::contract::ReadResult::None(jig_client::contract::ReadNone::TooLinked {
            joins: READ_JOINS,
        })),
    );
    assert_eq!(
        root.pages().task().expect("task page").document_read,
        DocumentRead::Ended { why: ReadEnd::TooLinked { joins: READ_JOINS }, retry_at: None }
    );
}

/// The adapter routes at the call, not after the page's act returns.
#[test]
fn routed_requests_reach_the_root_before_returning() {
    use pages::Routing;
    let limits = fixtures::limits();
    let env = fixtures::env(&limits);
    let mut root = crate::unlinked(&limits, fixtures::SEED);
    fixtures::start(&mut root, skein_lib::List::with_capacity(0));
    let mut out = Queue::uncapped();
    crate::route::Routed { root: &mut root, out: &mut out }.request(&env, Request::Show { address: Address::Forges });
    assert_eq!(out.pop(), Some(crate::Request::Show { address: Address::Forges, replace: false }));
    assert!(out.is_empty());
    crate::route::Routed { root: &mut root, out: &mut out }
        .request(&env, Request::Replace { address: Address::Forges });
    assert_eq!(out.pop(), Some(crate::Request::Show { address: Address::Forges, replace: true }));
    assert!(out.is_empty());

    // Changing the watch synchronously changes the client's document table.
    let handle = pages::me_handle();
    assert!(root.client().document(handle).is_some());
    crate::route::Routed { root: &mut root, out: &mut out }
        .request(&env, Request::Client(jig_client::Event::Unwatch { handle }));
    assert!(root.client().document(handle).is_none());
    out.clear();

    let duty = pages::told::Duty::Drop { token: 7 };
    crate::route::Routed { root: &mut root, out: &mut out }.request(&env, Request::Push(duty));
    assert_eq!(out.pop(), Some(crate::Request::Push(duty)));
    assert!(out.is_empty());
    crate::route::Routed { root: &mut root, out: &mut out }.request(&env, Request::Screen { on: true });
    assert_eq!(out.pop(), Some(crate::Request::Screen { on: true }));
    assert!(out.is_empty());
    let look = pages::terminal::Look {
        terminal: true,
        theme: pages::terminal::Theme::Light,
        font: pages::terminal::Font::Plex,
        night: pages::terminal::Night::Chosen(true),
    };
    crate::route::Routed { root: &mut root, out: &mut out }.request(&env, Request::KeepLook { look });
    assert_eq!(out.pop(), Some(crate::Request::KeepLook { look }));
    assert!(out.is_empty());
    root.tab = Some(jig_client::Key { asker: PAGES, number: 42 });
    crate::route::Routed { root: &mut root, out: &mut out }.request(&env, Request::OpenTab { provider: 9 });
    assert_eq!(root.tab, root.pages().sign_in_key());
    assert_eq!(
        out.pop(),
        Some(crate::Request::Tab { tab: crate::Tab::Open { opening: crate::Opening::SignIn { provider: 9 } } })
    );
    assert!(out.is_empty());
}

#[test]
fn the_root_and_a_missing_path_wait_for_me_then_replace_with_home() {
    use crate::{Place, Request as R};
    use jig_client::contract as c;
    use skein_lib::{List, Token};
    for path in [b"/".as_slice(), b"/nowhere/invalid"] {
        for projects in [0, 1, 2] {
            let limits = fixtures::limits();
            let env = fixtures::env(&limits);
            let mut root = crate::unlinked(&limits, fixtures::SEED);
            let mut out = Queue::uncapped();
            crate::step(
                &mut root,
                &env,
                crate::Event::Start { address: Address::AllHome, kept: List::uncapped(), with: None },
                &mut out,
            );
            crate::step(&mut root, &env, crate::Event::Went { place: crate::address::parse(path) }, &mut out);
            crate::step(
                &mut root,
                &env,
                crate::Event::Client { event: jig_client::Event::StartUnlinked { kept: List::uncapped() } },
                &mut out,
            );
            crate::step(
                &mut root,
                &env,
                crate::Event::Client { event: jig_client::Event::SignIn { with: jig_client::With::Transport } },
                &mut out,
            );
            crate::step(
                &mut root,
                &env,
                crate::Event::Client { event: jig_client::Event::Up { up: jig_client::Up::Served { served: true } } },
                &mut out,
            );
            assert!(root.pages().root_pending());
            assert_eq!(root.pages().address(), &Address::AllHome);
            for request in &out {
                if let R::Show { .. } = request {
                    panic!("root must wait for me");
                }
            }
            out.clear();
            let mut me = fixtures::chats::me();
            let project = me.projects.get(0).unwrap().clone();
            me.projects = List::with_capacity(2);
            for n in 0..projects {
                let mut project = project.clone();
                project.project = 7 + n;
                me.projects.push(project).unwrap();
            }
            crate::step(
                &mut root,
                &env,
                crate::Event::Client {
                    event: jig_client::Event::Up {
                        up: jig_client::Up::Watched {
                            watch: Token::new(0),
                            event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(me))),
                        },
                    },
                },
                &mut out,
            );
            let address = if projects == 1 { Address::Home { project: 7 } } else { Address::AllHome };
            let mut shows = List::uncapped();
            for request in &out {
                if let R::Show { .. } = request {
                    shows.push(request).unwrap();
                }
            }
            assert_eq!(shows.as_slice(), [&R::Show { address, replace: true }], "{path:?}, {projects}");
            assert!(!root.pages().root_pending());
            assert_eq!(root.pages().address(), &Address::AllHome);
            assert_eq!(crate::address::parse(path), if path == b"/" { Place::Root } else { Place::Missing });
        }
    }
}

#[test]
fn moving_elsewhere_cancels_the_pending_root() {
    let limits = fixtures::limits();
    let mut root = crate::unlinked(&limits, fixtures::SEED);
    let watch = fixtures::start(&mut root, skein_lib::List::uncapped());
    let mut out = Queue::uncapped();
    crate::step(&mut root, &fixtures::env(&limits), crate::Event::Went { place: crate::Place::Root }, &mut out);
    assert!(root.pages().root_pending());
    crate::step(
        &mut root,
        &fixtures::env(&limits),
        crate::Event::Went { place: crate::Place::Address(Address::Accounts) },
        &mut out,
    );
    out.clear();
    fixtures::confirm(&mut root, watch, fixtures::PARTY, &mut out);
    assert!(!root.pages().root_pending());
    for request in &out {
        if let crate::Request::Show { .. } = request {
            panic!("moving away cancels root resolution");
        }
    }
    assert_eq!(root.pages().address(), &Address::Accounts);
}

fn me_named(name: &[u8]) -> jig_client::contract::Me {
    use jig_client::contract::{DocumentText, Text};
    let mut me = fixtures::chats::me();
    let project = me.projects.get_mut(0).expect("one project");
    project.project = 7;
    project.name = DocumentText::complete(Text::new(name.into(), 32).unwrap());
    me
}

fn deliver_named_me(
    root: &mut crate::Domain,
    watch: skein_lib::Token,
    me: jig_client::contract::Me,
    out: &mut Queue<crate::Request>,
) {
    use jig_client::contract::{Delivery, WatchEvent};
    crate::step(
        root,
        &fixtures::env(&fixtures::limits()),
        crate::Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::Watched { watch, event: WatchEvent::Delivered(Delivery::Me(Box::new(me))) },
            },
        },
        out,
    );
}

fn assert_replacement(out: &Queue<crate::Request>, address: Address) {
    let mut shows = skein_lib::List::uncapped();
    for request in out {
        if let crate::Request::Show { .. } = request {
            shows.push(request).unwrap();
        }
    }
    assert_eq!(shows.as_slice(), [&crate::Request::Show { address, replace: true }]);
}

#[test]
fn a_named_place_waits_and_resolves_against_me() {
    use crate::{Event, Request};
    let goals = Address::Goals { project: 7, filter: crate::GoalsFilter::All };
    let home = Address::Home { project: 7 };
    let work = Address::WorkOverview { project: 7 };
    for (path, name, address, canonical) in [
        (b"/Fabrig/goals".as_slice(), b"fabrig".as_slice(), &goals, b"/fabrig/goals".as_slice()),
        (b"/nobody", b"fabrig", &home, b"/fabrig"),
        (b"/Fabrig/work?show=drafts", b"fabrig", &work, b"/fabrig/work"),
        (b"/fabrig/work", b"new-name", &home, b"/new-name"),
    ] {
        let limits = fixtures::limits();
        let mut root = crate::unlinked(&limits, fixtures::SEED);
        let watch = fixtures::start(&mut root, skein_lib::List::uncapped());
        let mut out = Queue::uncapped();
        crate::step(&mut root, &fixtures::env(&limits), Event::Went { place: crate::address::parse(path) }, &mut out);
        assert!(root.pages().root_pending(), "{path:?}");
        assert_eq!(root.pages().address(), &Address::AllHome);
        for request in &out {
            if let Request::Show { .. } = request {
                panic!("a name must wait for me");
            }
        }
        out.clear();
        deliver_named_me(&mut root, watch, me_named(name), &mut out);
        assert!(!root.pages().root_pending());
        assert_eq!(root.pages().address(), address);
        assert_replacement(&out, address.clone());
        let me = root.pages().me(root.client());
        assert_eq!(crate::address::print(address, me).as_deref(), Some(canonical));
    }
}

#[test]
fn a_project_leaving_me_replaces_its_page_with_home_by_the_roots_rule() {
    use crate::{Event, Place};
    let limits = fixtures::limits();
    let mut root = crate::unlinked(&limits, fixtures::SEED);
    let watch = fixtures::start(&mut root, skein_lib::List::uncapped());
    let mut out = Queue::uncapped();
    deliver_named_me(&mut root, watch, me_named(b"fabrig"), &mut out);
    let address = Address::Settings { project: 7 };
    crate::step(&mut root, &fixtures::env(&limits), Event::Went { place: Place::Address(address.clone()) }, &mut out);
    assert_eq!(root.pages().address(), &address);
    out.clear();
    let mut me = me_named(b"survivor");
    me.projects.get_mut(0).unwrap().project = 9;
    let home = Address::Home { project: 9 };
    deliver_named_me(&mut root, watch, me, &mut out);
    assert_eq!(root.pages().address(), &home);
    assert_replacement(&out, home);
}
