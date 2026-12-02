use super::fixtures as f;
use crate::{
    Domain, Event, Request,
    forge::{
        self,
        dismissed::{self, PersonFact},
    },
};
use jig_client::{Ask, Down, Family, Link, Readable, Readout, Told, Up, Watchable, contract as c};
use skein_lib::{List, Queue, Token, Wall};
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_protocol_reaches::{Kind, Subject};

const WHAT: PersonFact = PersonFact::ToBegin { project: f::PROJECT };
const OTHER: PersonFact = PersonFact::ToBegin { project: 17 };

fn event(root: &mut Domain, event: Event) -> Queue<Request> {
    let mut out = Queue::uncapped();
    crate::step(root, &f::env(&f::limits()), event, &mut out);
    out
}
fn up(root: &mut Domain, up: Up) -> Queue<Request> {
    event(root, Event::Client { event: jig_client::Event::Up { up } })
}
fn opening(out: &mut Queue<Request>) -> Option<Token> {
    let mut found = None;
    while let Some(request) = out.pop() {
        if let Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: Down::Open { watch, subject, .. } },
        } = request
            && subject == dismissed::watch(&f::limits().forge).unwrap()
        {
            assert!(found.is_none(), "one dismissal watch");
            found = Some(watch);
        }
    }
    found
}
fn opened() -> (Domain, Token, Token) {
    let mut root = crate::unlinked(&f::limits(), f::SEED);
    let frame = f::start(&mut root, List::with_capacity(0));
    let mut out = Queue::uncapped();
    f::confirm(&mut root, frame, f::PARTY, &mut out);
    let watch = opening(&mut out).expect("dismissal watch");
    up(&mut root, Up::Watched { watch, event: c::WatchEvent::Opened });
    (root, watch, frame)
}
fn record(projects: &[u32]) -> Family {
    let mut dismissed = List::with_capacity(wire::DISMISSED);
    for project in projects {
        dismissed.push(w::PersonFact::ToBegin(w::ToBegin { project: *project })).unwrap();
    }
    Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes: wire::dismissals(&w::Dismissals { dismissed }) }
}
fn fact_record(facts: &[PersonFact]) -> Family {
    let mut dismissed = List::with_capacity(wire::DISMISSED);
    for fact in facts {
        dismissed.push(wire_fact(*fact)).unwrap();
    }
    Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes: wire::dismissals(&w::Dismissals { dismissed }) }
}
fn wire_fact(fact: PersonFact) -> w::PersonFact {
    match fact {
        PersonFact::ToBegin { project } => w::PersonFact::ToBegin(w::ToBegin { project }),
        PersonFact::GoalFrom { project, chat, goal, at } => {
            w::PersonFact::GoalFrom(w::GoalFrom { project, chat, goal, at })
        }
        PersonFact::KeepAsking { project, subject, at } => {
            let subject = match subject {
                Subject::Kind(kind) => {
                    assert_eq!(kind, Kind::Implementation, "fixture's kind");
                    w::ClassSubject::Kind(w::ReachKindOf { kind: w::ReachKind::Implementation })
                }
                Subject::Set(number) => w::ClassSubject::Set(w::ReachSet { number }),
            };
            w::PersonFact::KeepAsking(w::KeepAsking { project, subject, at: at.as_nanos() })
        }
        PersonFact::Ways { project } => w::PersonFact::Ways(w::WaysKept { project }),
    }
}
fn deliver(root: &mut Domain, watch: Token, projects: &[u32]) -> Queue<Request> {
    up(root, Up::FamilyDelivered { watch, record: record(projects), digest: [0; 32] })
}
fn closes(out: &mut Queue<Request>, expected: Token) -> u32 {
    let mut count = 0_u32;
    while let Some(request) = out.pop() {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Close { watch } } } =
            request
            && watch == expected
        {
            count = count.checked_add(1).expect("bounded close count");
        }
    }
    count
}
fn link(root: &mut Domain, link: Link) -> Queue<Request> {
    let mut out = Queue::uncapped();
    crate::route::told(root, &f::env(&f::limits()), Told::Link { link }, &mut out);
    out
}

#[test]
fn the_watch_opens_once_the_link_is_live_without_me() {
    let mut root = crate::unlinked(&f::limits(), f::SEED);
    let frame = f::start(&mut root, List::with_capacity(0));
    let mut child = Queue::uncapped();
    dismissed::configure(&mut root.forge, f::limits().forge, &mut child);
    assert!(child.is_empty(), "the link is starting");
    let mut out = Queue::uncapped();
    let Watchable::Family { scope, window, record } = dismissed::watch(&f::limits().forge).unwrap() else {
        panic!("family watch")
    };
    assert_eq!(scope, c::Scope::Own);
    assert_eq!(window, c::Window { rows: 0, after: None });
    assert_eq!((record.family, record.version), (wire::FORGE, wire::CLIENT_VERSION));
    assert_eq!(&wire::decode_watching(&record.bytes, &w::CEILINGS).unwrap().watch, &w::Watch::Dismissed);
    assert_eq!(dismissed::handle().asker, f::FORGE_ASKER);
    assert_eq!(dismissed::handle().number, 2);
    assert!(root.pages().me(root.client()).is_none());
    assert!(opening(&mut link(&mut root, Link::Live)).is_some());
    assert!(root.client().document(dismissed::handle()).is_some());
    f::confirm(&mut root, frame, f::PARTY, &mut out);
    assert_eq!(opening(&mut out), None, "me opens no second watch");
    assert_eq!(opening(&mut link(&mut root, Link::Offline)), None);
    assert_eq!(opening(&mut link(&mut root, Link::Live)), None);
}

#[test]
fn the_document_is_the_sides_facts() {
    let subject = Subject::Kind(Kind::Implementation);
    for fact in [
        WHAT,
        PersonFact::GoalFrom { project: f::PROJECT, chat: 7, goal: 11, at: 90 },
        PersonFact::KeepAsking { project: f::PROJECT, subject, at: Wall::from_nanos(90) },
        PersonFact::KeepAsking { project: f::PROJECT, subject: Subject::Set(2), at: Wall::from_nanos(90) },
    ] {
        let (mut root, watch, _) = opened();
        assert_eq!(root.forge().dismissed(fact), None);
        assert!(!root.forge().dismissals_delivered());
        let shown = forge::shown(root.forge());
        up(&mut root, Up::FamilyDelivered { watch, record: fact_record(&[fact]), digest: [0; 32] });
        assert_eq!(root.forge().dismissed(fact), Some(true), "{fact:?}");
        assert_eq!(root.forge().dismissed(OTHER), Some(false));
        assert!(root.forge().dismissals_delivered());
        assert_ne!(forge::shown(root.forge()), shown);
    }
    let (mut root, watch, _) = opened();
    assert_eq!(root.forge().keep_asking(f::PROJECT, subject), None);
    let facts = [
        PersonFact::KeepAsking { project: f::PROJECT, subject, at: Wall::from_nanos(90) },
        PersonFact::KeepAsking { project: f::PROJECT, subject, at: Wall::from_nanos(10) },
        PersonFact::KeepAsking { project: f::PROJECT, subject: Subject::Set(2), at: Wall::from_nanos(100) },
        PersonFact::KeepAsking { project: f::PROJECT + 1, subject, at: Wall::from_nanos(100) },
    ];
    up(&mut root, Up::FamilyDelivered { watch, record: fact_record(&facts), digest: [0; 32] });
    assert_eq!(root.forge().keep_asking(f::PROJECT, subject), Some(Wall::from_nanos(90)));
    assert_eq!(root.forge().keep_asking(f::PROJECT, Subject::Set(2)), Some(Wall::from_nanos(100)));
    assert_eq!(root.forge().keep_asking(f::PROJECT, Subject::Set(3)), None);
    up(&mut root, Up::WatchEnded { watch, end: c::WatchEnd::SubjectEnded });
    assert_eq!(root.forge().keep_asking(f::PROJECT, subject), None);
    assert!(!root.forge().dismissals_delivered());
}

#[test]
fn a_fresh_session_reads_the_kept_ways_of_its_project() {
    let (mut root, watch, _) = opened();
    let what = PersonFact::Ways { project: f::PROJECT };
    assert_eq!(root.forge().dismissed(what), None);
    up(&mut root, Up::FamilyDelivered { watch, record: fact_record(&[what]), digest: [0; 32] });
    assert_eq!(root.forge().dismissed(what), Some(true));
    assert_eq!(root.forge().dismissed(PersonFact::Ways { project: f::PROJECT + 1 }), Some(false));
}

#[test]
fn a_later_document_replaces_the_facts() {
    let (mut root, watch, _) = opened();
    deliver(&mut root, watch, &[f::PROJECT]);
    deliver(&mut root, watch, &[17]);
    assert_eq!(root.forge().dismissed(WHAT), Some(false));
    assert_eq!(root.forge().dismissed(OTHER), Some(true));
    deliver(&mut root, watch, &[]);
    assert_eq!(root.forge().dismissed(WHAT), Some(false));
    assert_eq!(root.forge().dismissed(OTHER), Some(false));
}

#[test]
fn an_undecodable_document_ends_the_facts() {
    for bad in [
        Family { bytes: b"bad".as_slice().into(), ..record(&[]) },
        Family { family: 99, ..record(&[]) },
        Family { version: wire::CLIENT_VERSION + 1, ..record(&[]) },
    ] {
        let (mut root, watch, frame) = opened();
        deliver(&mut root, watch, &[f::PROJECT]);
        let mut out = up(&mut root, Up::FamilyDelivered { watch, record: bad, digest: [0; 32] });
        assert_eq!(root.forge().dismissed(WHAT), None);
        assert_eq!(closes(&mut out, watch), 1);
        f::confirm(&mut root, frame, f::PARTY, &mut out);
        assert_eq!(opening(&mut out), None, "invalid documents stay ended");
        deliver(&mut root, watch, &[f::PROJECT]);
        assert_eq!(root.forge().dismissed(WHAT), None, "late documents stay ended");
    }
}

#[test]
fn a_refused_watch_keeps_no_rows_until_the_next_sign_in() {
    for end in [c::WatchEnd::NotAllowed, c::WatchEnd::SubjectEnded] {
        let (mut root, watch, frame) = opened();
        deliver(&mut root, watch, &[f::PROJECT]);
        let mut out = up(&mut root, Up::WatchEnded { watch, end });
        assert_eq!(root.forge().dismissed(WHAT), None, "{end:?}");
        assert_eq!(opening(&mut out), None);
        f::confirm(&mut root, frame, f::PARTY, &mut out);
        assert_eq!(opening(&mut out), None, "ended watch does not reopen");
        assert_eq!(opening(&mut link(&mut root, Link::Offline)), None);
        assert_eq!(opening(&mut link(&mut root, Link::Live)), None);
        up(&mut root, Up::SignedOut);
        assert_eq!(root.forge().dismissed(WHAT), None);
        let mut signed_in = up(&mut root, Up::SignedIn);
        let frame = Token::new(0);
        let mut next = None;
        while let Some(request) = signed_in.pop() {
            if let Request::Unlinked {
                request: jig_client::UnlinkedRequest::Down { down: Down::Open { watch, subject, .. } },
            } = request
                && subject == dismissed::watch(&f::limits().forge).unwrap()
            {
                next = Some(watch);
            }
        }
        f::confirm(&mut root, frame, f::PARTY, &mut out);
        let next = opening(&mut out).or(next).expect("next sign-in opens dismissals");
        assert_ne!(next, watch);
        deliver(&mut root, next, &[]);
        assert_eq!(root.forge().dismissed(WHAT), Some(false));
    }
}

#[test]
fn signing_out_closes_the_watch_and_clears_the_facts() {
    for ending in [Link::SignedOut, Link::OutOfDate] {
        let (mut root, watch, _) = opened();
        deliver(&mut root, watch, &[f::PROJECT]);
        let mut out = link(&mut root, ending);
        assert_eq!(root.forge().dismissed(WHAT), None);
        assert_eq!(closes(&mut out, watch), 1);
        assert_eq!(opening(&mut link(&mut root, ending)), None);
    }
}

#[test]
fn ask_is_of_the_projects_scope() {
    for project in [0, f::PROJECT, u32::MAX] {
        for fact in [
            PersonFact::ToBegin { project },
            PersonFact::GoalFrom { project, chat: 7, goal: 11, at: 90 },
            PersonFact::KeepAsking { project, subject: Subject::Kind(Kind::Implementation), at: Wall::from_nanos(90) },
            PersonFact::KeepAsking { project, subject: Subject::Set(2), at: Wall::from_nanos(u64::MAX) },
            PersonFact::Ways { project },
        ] {
            let Ask::Family { scope, record } = dismissed::ask(fact, &f::limits().forge).unwrap() else {
                panic!("family request")
            };
            assert_eq!(scope, c::Scope::Project(project));
            assert_eq!((record.family, record.version), (wire::FORGE, wire::CLIENT_VERSION));
            let w::Request::Dismiss(value) = wire::decode_requesting(&record.bytes, &w::CEILINGS).unwrap().request
            else {
                panic!("dismiss request")
            };
            assert_eq!(&value.what, &wire_fact(fact));
        }
    }
}

#[test]
fn goals_from_reads_the_partys_rows() {
    const CHAT: u64 = 7;
    let (mut root, watch, _) = opened();
    assert!(root.forge().goals_from(f::PROJECT, CHAT).eq([]));
    let record = goal_record(&[
        (f::PROJECT, CHAT, 11, 90),
        (f::PROJECT, CHAT, 19, 10),
        (f::PROJECT, CHAT + 1, 23, 100),
        (f::PROJECT + 1, CHAT, 29, 100),
    ]);
    up(&mut root, Up::FamilyDelivered { watch, record, digest: [0; 32] });
    assert!(root.forge().goals_from(f::PROJECT, CHAT).eq([(11, 90), (19, 10)]));
    assert_eq!(
        root.forge().dismissed(PersonFact::GoalFrom { project: f::PROJECT, chat: CHAT, goal: 11, at: 90 }),
        Some(true)
    );
    up(&mut root, Up::WatchEnded { watch, end: c::WatchEnd::SubjectEnded });
    assert!(root.forge().goals_from(f::PROJECT, CHAT).eq([]));
}

fn goal_record(facts: &[(u32, u64, u64, u64)]) -> Family {
    let mut dismissed = List::with_capacity(wire::DISMISSED);
    for (project, chat, goal, at) in facts {
        dismissed
            .push(w::PersonFact::GoalFrom(w::GoalFrom { project: *project, chat: *chat, goal: *goal, at: *at }))
            .unwrap();
    }
    Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes: wire::dismissals(&w::Dismissals { dismissed }) }
}

const CHAT: u64 = f::chat::TASK;
const GOAL: u64 = 11;
const AT: u64 = 90;
const NEWER: u64 = 19;

fn opened_chat() -> (Domain, Token) {
    let (mut root, watch, _) = opened();
    enter_chat(&mut root);
    (root, watch)
}

fn enter_chat(root: &mut Domain) {
    event(root, Event::Went { place: crate::Place::Address(crate::Address::Chat { task: CHAT }) });
    let handle = root.pages().chat().unwrap().document;
    crate::route::pages(
        root,
        &f::env(&f::limits()),
        crate::pages::Event::Told {
            told: Told::Page {
                handle,
                page: Readout::Jig(c::ReadResult::Value(c::ReadValue::Task(Box::new(f::chat::task())))),
            },
        },
        &mut Queue::uncapped(),
    );
}

fn goals(root: &mut Domain, watch: Token, rows: &[(u32, u64, u64, u64)]) -> Queue<Request> {
    up(root, Up::FamilyDelivered { watch, record: goal_record(rows), digest: [0; 32] })
}

fn chip_opening(out: &Queue<Request>, goal: u64) -> Option<Token> {
    let mut found = None;
    for request in out {
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: Down::Open { watch, subject: Watchable::Jig(c::Subject::Chips { tasks }), .. },
                },
        } = request
        {
            assert_eq!(tasks.as_slice(), [goal]);
            assert!(found.replace(*watch).is_none(), "one watch for the newest goal");
        }
    }
    found
}

fn goal_read(out: &Queue<Request>, goal: u64) -> Option<Token> {
    let mut found = None;
    for request in out {
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down { down: Down::Read { read, what: Readable::Jig(c::Read::Task { task }) } },
        } = request
        {
            assert_eq!(*task, goal);
            assert!(found.replace(*read).is_none(), "one read for the goal");
        }
    }
    found
}

fn goal_task(number: u64) -> c::Task {
    let mut task = f::chat::task();
    task.chip.task = number;
    task.chip.title = f::chat::document_text(b"Started from its draft");
    task
}

fn chips(root: &mut Domain, watch: Token, chips: List<c::Chip>) -> Queue<Request> {
    up(root, Up::Watched { watch, event: c::WatchEvent::Delivered(c::Delivery::Chips(chips)) })
}

fn end(root: &mut Domain, watch: Token, end: c::WatchEnd) -> Queue<Request> {
    up(root, Up::WatchEnded { watch, end })
}

fn answer_goal(root: &mut Domain, read: Token, task: c::Task) -> Queue<Request> {
    let result = f::chat::result(&task, c::Ending::Done, None);
    let ended = c::Ended {
        key: c::ObjectKey::Task(task.chip.task),
        value: c::EndedValue::Task { document: Box::new(task), result: Box::new(result) },
        at: None,
        by: None,
    };
    up(root, Up::ReadDone { read, result: Readout::Jig(c::ReadResult::Value(c::ReadValue::Ended(Box::new(ended)))) })
}

fn leave_chat(root: &mut Domain) -> Queue<Request> {
    event(root, Event::Went { place: crate::Place::Address(crate::Address::Chats { filter: crate::ChatsFilter::All }) })
}

#[test]
fn the_newest_start_has_one_chip_watch_until_leaving() {
    let (mut root, watch) = opened_chat();
    let rows = [(f::PROJECT, CHAT, GOAL, AT), (f::PROJECT, CHAT, NEWER, 10)];
    let chip_watch = chip_opening(&goals(&mut root, watch, &rows), GOAL).unwrap();
    assert_eq!(root.pages().chat().unwrap().goal_from(&root), Some((GOAL, AT)));
    let chip = goal_task(GOAL).chip;
    chips(&mut root, chip_watch, List::from_boxed(Box::new([chip.clone()])));
    assert_eq!(root.pages().chat().unwrap().goal_chip(&root), Some(&chip));
    assert_eq!(chip_opening(&goals(&mut root, watch, &rows), GOAL), None);
    assert_eq!(closes(&mut leave_chat(&mut root), chip_watch), 1, "leaving closes the goal chip watch");
}

#[test]
fn a_goal_that_leaves_chips_is_read_once() {
    let (mut root, watch) = opened_chat();
    let out = goals(&mut root, watch, &[(f::PROJECT, CHAT, GOAL, AT)]);
    assert_eq!(goal_read(&out, GOAL), None, "opening the watch is not a reason to read");
    let chip_watch = chip_opening(&out, GOAL).unwrap();
    let mut task = goal_task(GOAL);
    let out = chips(&mut root, chip_watch, List::from_boxed(Box::new([task.chip.clone()])));
    assert_eq!(goal_read(&out, GOAL), None, "the running chip needs no read");
    assert_eq!(root.pages().chat().unwrap().goal_chip(&root), Some(&task.chip));

    let read = goal_read(&chips(&mut root, chip_watch, List::uncapped()), GOAL).expect("read the missing goal");
    assert_eq!(goal_read(&chips(&mut root, chip_watch, List::uncapped()), GOAL), None, "one pending read");
    f::chat::phase(&mut task, c::ChipPhase::Ended);
    answer_goal(&mut root, read, task.clone());
    assert_eq!(root.pages().chat().unwrap().goal_chip(&root), Some(&task.chip));
    assert_eq!(goal_read(&chips(&mut root, chip_watch, List::uncapped()), GOAL), None, "one read after delivery");
}

#[test]
fn a_chat_opened_after_its_goal_ended_reads_the_retained_task() {
    for why in [c::WatchEnd::Unknown, c::WatchEnd::SubjectEnded] {
        let (mut root, watch) = opened_chat();
        let chip_watch = chip_opening(&goals(&mut root, watch, &[(f::PROJECT, CHAT, GOAL, AT)]), GOAL).unwrap();
        let read = goal_read(&end(&mut root, chip_watch, why), GOAL).expect("read the ended goal");
        let mut task = goal_task(GOAL);
        f::chat::phase(&mut task, c::ChipPhase::Ended);
        answer_goal(&mut root, read, task.clone());
        assert_eq!(root.pages().chat().unwrap().goal_chip(&root), Some(&task.chip), "{why:?}");

        // A return to the same chat doesn't reuse the page's retained chip.
        leave_chat(&mut root);
        enter_chat(&mut root);
        assert_eq!(root.pages().chat().unwrap().goal_from(&root), Some((GOAL, AT)));
        assert_eq!(root.pages().chat().unwrap().goal_chip(&root), None);
    }
}

#[test]
fn the_retained_chip_is_only_for_the_current_goal() {
    let (mut root, watch) = opened_chat();
    let chip_watch = chip_opening(&goals(&mut root, watch, &[(f::PROJECT, CHAT, GOAL, AT)]), GOAL).unwrap();
    let read = goal_read(&end(&mut root, chip_watch, c::WatchEnd::Unknown), GOAL).unwrap();
    let mut task = goal_task(GOAL);
    f::chat::phase(&mut task, c::ChipPhase::Ended);
    answer_goal(&mut root, read, task.clone());
    assert_eq!(root.pages().chat().unwrap().goal_chip(&root), Some(&task.chip));

    let newer_at = AT + 1;
    let newer_watch = chip_opening(
        &goals(&mut root, watch, &[(f::PROJECT, CHAT, GOAL, AT), (f::PROJECT, CHAT, NEWER, newer_at)]),
        NEWER,
    )
    .unwrap();
    assert_eq!(root.pages().chat().unwrap().goal_from(&root), Some((NEWER, newer_at)));
    assert_eq!(root.pages().chat().unwrap().goal_chip(&root), None);
    let read =
        goal_read(&end(&mut root, newer_watch, c::WatchEnd::Unknown), NEWER).expect("new goal gets its own read");
    answer_goal(&mut root, read, task);
    assert_eq!(root.pages().chat().unwrap().goal_chip(&root), None, "a page for the old goal is ignored");
}

#[test]
fn a_refused_watch_or_task_read_gives_no_goal_chip() {
    let (mut root, watch) = opened_chat();
    let out = goals(&mut root, watch, &[(f::PROJECT, CHAT, GOAL, AT)]);
    let chip_watch = chip_opening(&out, GOAL).unwrap();
    let out = end(&mut root, chip_watch, c::WatchEnd::NotAllowed);
    assert_eq!(goal_read(&out, GOAL), None, "a permission refusal does not read the task");
    assert_eq!(root.pages().chat().unwrap().goal_chip(&root), None);

    let chip_watch = chip_opening(&goals(&mut root, watch, &[(f::PROJECT, CHAT, NEWER, AT)]), NEWER).unwrap();
    let read = goal_read(&chips(&mut root, chip_watch, List::uncapped()), NEWER).unwrap();
    up(&mut root, Up::ReadDone { read, result: Readout::Jig(c::ReadResult::None(c::ReadNone::Unknown)) });
    assert_eq!(root.pages().chat().unwrap().goal_chip(&root), None);
    assert_eq!(goal_read(&chips(&mut root, chip_watch, List::uncapped()), NEWER), None, "no retry after refusal");
}
