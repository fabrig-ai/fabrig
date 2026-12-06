//! A project's changes own one subject whose rows name their origins (client/pages/README.md).
use super::welcome::{deliver, event};
use crate::{
    Address, Domain, Event, Place, Request, forge,
    pages::changes::{From, State},
    tests::fixtures as f,
};
use jig_client::{Down, Readable, Up, Watchable, contract as c};
use skein_lib::{List, Queue, Token};
use temper_client_protocol_wire::{self as wire, v1 as w};
const FIRST: u64 = 9;
const SECOND: u64 = 10;
const GOAL: u64 = 7;
const CHAT: u64 = 6;

fn fixture() -> (Domain, Token) {
    fixture_with_limits(&f::limits())
}
fn fixture_with_limits(limits: &crate::Limits) -> (Domain, Token) {
    let mut root = crate::unlinked(limits, f::SEED);
    let me = f::start(&mut root, List::with_capacity(0));
    deliver(&mut root, me, c::Delivery::Me(Box::new(f::chats::me())));
    let out = go(&mut root, Address::Changes { project: f::PROJECT });
    let subject = forge::changes::watch(f::PROJECT, &limits.forge).unwrap();
    let watch = opened(&out, &subject).expect("changes subject opened");
    up(&mut root, Up::Watched { watch, event: c::WatchEvent::Opened });
    (root, watch)
}
fn go(root: &mut Domain, address: Address) -> Queue<Request> {
    event(root, Event::Went { place: Place::Address(address) })
}
fn opened(out: &Queue<Request>, subject: &Watchable) -> Option<Token> {
    for request in out {
        if let Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: Down::Open { watch, subject: found, .. } },
        } = request
            && found == subject
        {
            return Some(*watch);
        }
    }
    None
}
fn up(root: &mut Domain, up: Up) -> Queue<Request> {
    event(root, Event::Client { event: jig_client::Event::Up { up } })
}
fn panel(tasks: &[u64], landed: &[u64]) -> w::ChangesPanel {
    let mut changes = List::with_capacity(32);
    for task in tasks {
        changes
            .push(w::ChangesQueued {
                goal: None,
                chat: None,
                milestone: None,
                task: *task,
                title: b"Queued change".as_slice().into(),
                ready_since: 0,
                checks_since: None,
            })
            .unwrap();
    }
    let mut queues = List::with_capacity(32);
    queues
        .push(w::ChangesQueue {
            batch: List::with_capacity(0),
            waiting: 0,
            home: false,
            way: w::Way::Queue,
            in_flight: None,
            repository: b"owner/repo".as_slice().into(),
            branch: b"main".as_slice().into(),
            red: false,
            changes,
        })
        .unwrap();
    let mut rows = List::with_capacity(32);
    for task in landed {
        rows.push(w::ChangesLanded {
            work: None,
            goal: None,
            chat: None,
            milestone: None,
            signed: List::with_capacity(8),
            commit: [0xab; 32],
            default_branch: true,
            task: *task,
            title: b"Landed change".as_slice().into(),
            at: 0,
        })
        .unwrap();
    }
    w::ChangesPanel {
        catching_up: None,
        landed_default: List::with_capacity(0),
        landed_default_more: 0,
        landed_signoffs: None,
        project: f::PROJECT,
        landing: b"main".as_slice().into(),
        queues,
        more: 19,
        landed: rows,
        landed_more: 13,
        attending: List::with_capacity(0),
        attending_more: 0,
    }
}
fn show(root: &mut Domain, watch: Token, panel: &w::ChangesPanel) -> Queue<Request> {
    up(root, delivered(watch, panel))
}
fn delivered(watch: Token, panel: &w::ChangesPanel) -> Up {
    Up::FamilyDelivered {
        watch,
        record: jig_client::Family {
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            bytes: wire::changes_panel(panel),
        },
        digest: [0; 32],
    }
}
fn reads(out: &Queue<Request>) -> Box<[(u64, Token)]> {
    let mut reads = List::uncapped();
    for request in out {
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down { down: Down::Read { read, what: Readable::Jig(c::Read::Task { task }) } },
        } = request
        {
            reads.push((*task, *read)).unwrap();
        }
    }
    reads.into_boxed()
}
fn closed(out: &Queue<Request>) -> Box<[Token]> {
    let mut closed = List::uncapped();
    for request in out {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Close { watch } } } =
            request
        {
            closed.push(*watch).unwrap();
        }
    }
    closed.into_boxed()
}
#[test]
fn a_small_client_accepts_the_recent_main_rows_independently_of_list_rows() {
    let mut limits = f::limits();
    limits.client.domain.rows = 16;
    let (mut root, watch) = fixture_with_limits(&limits);
    let mut parts = panel(&[], &[FIRST]);
    let row = parts.landed.get(0).unwrap().clone();
    let mut main = List::with_capacity(42);
    for task in 100..142 {
        main.push(w::ChangesLanded { task, ..row.clone() }).unwrap();
    }
    parts.landed_default = main;
    crate::step(
        &mut root,
        &f::env(&limits),
        Event::Client { event: jig_client::Event::Up { up: delivered(watch, &parts) } },
        &mut Queue::uncapped(),
    );
    let State::Shown(shown) = root.pages().changes().unwrap().state() else {
        panic!("recent main panel was not accepted")
    };
    assert_eq!(shown.landed_default, parts.landed_default);
    assert_eq!(shown.landed, parts.landed);
}

#[test]
fn changes_watch_is_project_scoped_and_leaves_with_the_page() {
    let subject = forge::changes::watch(f::PROJECT, &f::limits().forge).unwrap();
    let Watchable::Family { scope, window, record } = subject else { panic!("family watch") };
    assert_eq!(scope, c::Scope::Project(f::PROJECT));
    assert_eq!(window, c::Window { rows: 0, after: None });
    assert_eq!(
        &wire::decode_watching(&record.bytes, &w::CEILINGS).unwrap().watch,
        &w::Watch::Changes(w::ChangesSubject { project: f::PROJECT })
    );
    let (mut root, watch) = fixture();
    match root.pages().changes().unwrap().state() {
        State::Loading => {}
        State::Shown(_) | State::Ended => panic!("page starts loading"),
    }
    let out = go(&mut root, Address::Settings { project: f::PROJECT });
    assert!(closed(&out).contains(&watch));
    assert!(root.pages().changes().is_none());
}
#[test]
fn changes_opens_only_its_foreground_watches_and_closes_them_on_exit() {
    const STANDING_ROLE_LABEL: u32 = 3;
    let limits = f::limits();
    let mut root = crate::unlinked(&limits, f::SEED);
    let me = f::start(&mut root, List::with_capacity(0));
    go(&mut root, Address::Accounts);
    let frame = f::chats::me();
    let chat_label =
        frame.projects.get(0).expect("the project").templates.get(0).expect("the rail chat template").label;
    deliver(&mut root, me, c::Delivery::Me(Box::new(frame)));
    let out = go(&mut root, Address::Changes { project: f::PROJECT });
    let changes = opened(&out, &forge::changes::watch(f::PROJECT, &limits.forge).expect("bounded changes subject"))
        .expect("the changes watch");
    let ways =
        opened(&out, &crate::pages::project_ways::watch(f::PROJECT, &limits.forge).expect("bounded ways subject"))
            .expect("the project ways watch");
    let mut roots = None;
    for request in &out {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down } } = request {
            match down {
                Down::Open { subject: Watchable::Jig(c::Subject::Tasks { query, window: 1 }), .. }
                | Down::Read { what: Readable::Jig(c::Read::Tasks { query, .. }), .. }
                    if query.label == Some(chat_label) && !query.work_roots => {}

                // The shared project frame can still open its standing-role watch.
                Down::Open { subject: Watchable::Jig(c::Subject::Tasks { query, .. }), .. }
                    if query.label == Some(STANDING_ROLE_LABEL) => {}
                Down::Open { watch, subject: Watchable::Jig(c::Subject::Tasks { query, .. }), .. } => {
                    assert!(roots.replace(*watch).is_none());
                    assert_eq!(query.project, Some(f::PROJECT));
                    assert!(query.work_roots, "unexpected task watch: {down:?}");
                    assert!(query.phase.is_none() && query.label.is_none());
                    assert_eq!(query.parts.len(), 2, "the same parts as Work's roots watch");
                }
                Down::Read { what: Readable::Jig(c::Read::Project { .. }), .. } => {}
                Down::Read { .. }
                | Down::Open { subject: Watchable::Jig(c::Subject::Inbox { project: Some(_), .. }), .. } => {
                    panic!("Changes has no foreground read or project needs watch: {down:?}");
                }
                Down::Open { .. }
                | Down::Save { .. }
                | Down::Erase { .. }
                | Down::Send { .. }
                | Down::Continue { .. }
                | Down::Close { .. } => {}
            }
        }
    }
    let roots = roots.expect("the live work roots watch");
    for watch in [changes, roots, ways] {
        up(&mut root, Up::Watched { watch, event: c::WatchEvent::Opened });
    }
    assert!(root.pages().goals().is_none() && root.pages().milestones().is_none() && root.pages().chats().is_none());
    let closed = closed(&go(&mut root, Address::Accounts));
    for watch in [changes, roots, ways] {
        assert!(closed.contains(&watch), "the off-page watch closed");
    }
}

#[test]
fn shown_rows_need_no_task_reads() {
    let (mut root, watch) = fixture();
    for panel in [panel(&[FIRST], &[SECOND]), panel(&[SECOND], &[SECOND]), panel(&[41], &[])] {
        assert!(reads(&show(&mut root, watch, &panel)).is_empty());
    }
    assert!(go(&mut root, Address::Changes { project: f::PROJECT }).is_empty());
    assert!(closed(&go(&mut root, Address::Settings { project: f::PROJECT })).contains(&watch));
}
#[test]
fn ended_or_invalid_changes_stays_ended_until_leaving() {
    for invalid in [false, true] {
        let (mut root, watch) = fixture();
        if invalid {
            up(
                &mut root,
                Up::FamilyDelivered {
                    watch,
                    record: jig_client::Family {
                        family: wire::FORGE,
                        version: wire::CLIENT_VERSION,
                        bytes: b"invalid".as_slice().into(),
                    },
                    digest: [0; 32],
                },
            );
        } else {
            up(&mut root, Up::WatchEnded { watch, end: c::WatchEnd::NotServed });
        }
        match root.pages().changes().unwrap().state() {
            State::Ended => {}
            State::Loading | State::Shown(_) => panic!("page stays ended"),
        }
        let out = go(&mut root, Address::Changes { project: f::PROJECT });
        assert!(out.is_empty());
        go(&mut root, Address::Settings { project: f::PROJECT });
        let out = go(&mut root, Address::Changes { project: f::PROJECT });
        assert!(opened(&out, &forge::changes::watch(f::PROJECT, &f::limits().forge).unwrap()).is_some());
    }
}
#[test]
fn row_origins_arrive_in_the_panel_without_task_reads() {
    let (mut root, watch) = fixture();
    assert!(reads(&show(&mut root, watch, &panel(&[FIRST], &[]))).is_empty());
    assert_eq!(root.pages().changes().unwrap().from(FIRST), None);
    assert_eq!(root.pages().changes().unwrap().goal(FIRST), None);
    for (goal, chat, expected) in [
        (Some(origin(GOAL)), Some(origin(CHAT)), Some(From::Goal(b"Store shape".as_slice()))),
        (None, Some(origin(CHAT)), Some(From::Chat(CHAT))),
        (None, None, None),
    ] {
        let mut parts = panel(&[FIRST], &[SECOND]);
        let mut queue = parts.queues.get(0).unwrap().clone();
        let mut row = queue.changes.get(0).unwrap().clone();
        row.goal = goal.clone();
        row.chat = chat.clone();
        queue.changes = List::from_boxed(Box::new([row]));
        queue.in_flight = Some(w::TrainLanding {
            members: 0,
            since: 0,
            task: 100,
            member: 42,
            round: 1,
            step: w::LandingStep::Proving,
            title: b"In flight".as_slice().into(),
            ready_since: 0,
            probe: None,
            goal: goal.clone(),
            chat: chat.clone(),
            milestone: None,
        });
        parts.queues = List::from_boxed(Box::new([queue]));
        let mut row = parts.landed.get(0).unwrap().clone();
        row.goal = goal.clone();
        row.chat = chat;
        parts.landed = List::from_boxed(Box::new([row]));
        let mut row = parts.landed.get(0).unwrap().clone();
        row.task = 99;
        parts.landed_default = List::from_boxed(Box::new([row]));
        assert!(reads(&show(&mut root, watch, &parts)).is_empty());
        for task in [FIRST, SECOND, 42, 99] {
            assert_eq!(root.pages().changes().unwrap().from(task), expected);
            assert_eq!(
                root.pages().changes().unwrap().goal(task),
                match &goal {
                    Some(goal) => Some(goal.task),
                    None => None,
                }
            );
        }
        assert_eq!(root.pages().changes().unwrap().from(123), None);
    }
}
fn origin(task: u64) -> w::ChangeFrom {
    w::ChangeFrom { task, title: b"Store shape".as_slice().into() }
}

#[test]
fn default_branch_rows_need_no_task_reads() {
    let (mut root, watch) = fixture();
    let mut parts = panel(&[], &[SECOND]);
    parts.landed_default = list_for_default(&[SECOND, 99]);
    let panel = parts;
    assert!(reads(&show(&mut root, watch, &panel)).is_empty());
    let mut parts = panel;
    parts.landed = List::with_capacity(0);
    let panel = parts;
    assert!(reads(&show(&mut root, watch, &panel)).is_empty(), "default history needs no reads");
}
fn list_for_default(tasks: &[u64]) -> List<w::ChangesLanded> {
    let mut rows = List::with_capacity(32);
    for task in tasks {
        rows.push(w::ChangesLanded {
            work: None,
            goal: None,
            chat: None,
            milestone: None,
            signed: List::with_capacity(8),
            task: *task,
            title: b"Main landing".as_slice().into(),
            at: 0,
            commit: [0xab; 32],
            default_branch: true,
        })
        .unwrap();
    }
    rows
}
