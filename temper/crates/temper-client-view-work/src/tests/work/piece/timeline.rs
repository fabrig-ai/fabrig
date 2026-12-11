//! Real page reads joined before drawing the timeline's native tree.
use super::{
    AT, Fixture, GOAL, GOAL_TITLE, MILESTONE, MILESTONE_TITLE, NOW, act, bound, children, classes, f, limits, list,
    look, one, read, styled, subtree_text, text, tree,
};
use jig_client::{Down, Readable, Readout, UnlinkedRequest, Up, contract as c};
use skein_lib::{List, Token, Wall};
use skein_ui::{Node, Role, Run, Tree};
use temper_client_domain::{Action, Request, pages::Act};
use temper_client_protocol_wire::{
    self as wire,
    v1::{self as w, Record},
};

pub(super) const ENGINE: u64 = 102;
pub(super) const WEB: u64 = 103;
pub(super) const LAND: u64 = 109;
pub(super) const NEW: u64 = 110;
pub(super) const LEAF_ASIDE: u64 = 105;
pub(super) const CHAT: u64 = 12;
const FINDING: u32 = 19;
const OWN: c::Actor = c::Actor::Party(f::chat::PARTY);
const OTHER: u64 = 38;
const NANOS: u64 = 1_000_000_000;

pub(super) const fn ago(seconds: u64) -> Wall {
    Wall::from_nanos(NOW.as_nanos().saturating_sub(seconds.saturating_mul(NANOS)))
}

fn owner(task: u64, title: &[u8]) -> c::TimelineTask {
    c::TimelineTask { task, title: title.into() }
}

fn event(task: u64, title: &[u8], at: Wall, number: u64, kind: c::TimelineKind) -> c::TimelineEvent {
    c::TimelineEvent { task: owner(task, title), at, number, kind }
}

fn question(task: u64, words: &[u8]) -> c::TimelineKind {
    c::TimelineKind::NeedAsked {
        need: c::InboxIdentity::Owner { task, object: c::InboxObject::Question { message: super::ASK } },
        question: c::TimelineQuestion::Question { words: text(words) },
    }
}

fn cursor(bytes: Option<&[u8]>) -> Option<Box<[u8]>> {
    match bytes {
        Some(bytes) => Some(Box::from(bytes)),
        None => None,
    }
}

fn jig(page: &mut Fixture, task: u64, after: Option<&[u8]>, events: &[c::TimelineEvent], next: Option<&[u8]>) {
    let read = read(page, &c::Read::Timeline { task, after: cursor(after) });
    page.answer(read, c::ReadValue::Timeline(Box::new(c::TimelinePage { events: list(events), next: cursor(next) })));
}

fn family_read(page: &Fixture, wanted: &w::Read) -> Option<Token> {
    let bounds = temper_client_domain::forge::wire_limits(&limits().forge).unwrap();
    for request in &page.out {
        if let Request::Unlinked {
            request: UnlinkedRequest::Down { down: Down::Read { read, what: Readable::Family { record, .. } } },
        } = request
            && let Ok(value) = w::Reading::decode(&bounds, &mut skein_lib::Reader::new(&record.bytes))
            && value.read == *wanted
        {
            return Some(*read);
        }
    }
    None
}

fn family_answer(page: &mut Fixture, read: Token, record: Box<[u8]>) {
    page.up(Up::ReadDone { read, result: Readout::Family { family: wire::FORGE, record: Some(record) } });
}

fn forge(page: &mut Fixture, task: u64, events: &[w::HistoryEvent]) {
    let wanted = w::Read::History(w::HistoryRead {
        project: f::PROJECT,
        of: w::HistoryOf::Change(w::HistoryTask { task }),
        since: None,
        until: None,
        after: None,
    });
    let read = match family_read(page, &wanted) {
        Some(read) => read,
        None if events.is_empty() => return, // A known non-change needs no history.
        None => panic!("expected history for {task}"),
    };
    let result =
        w::HistoryReply::Page(w::HistoryPage { events: list(events), after: None, upper: 64, whole_since: None });
    family_answer(page, read, wire::history_answer(&w::HistoryAnswer { result }));
}

pub(super) fn no_more_history(page: &mut Fixture, task: u64, changes: &[u64]) {
    jig(page, task, None, &[], None);
    for &change in changes {
        forge(page, change, &[]);
    }
}

fn red_row(number: u32, at: Wall, tests: Option<u32>, cleared: Option<Wall>) -> w::FindingRow {
    let mut row = f::goal::red(number, b"PRIVATE FINDING TITLE", w::FindingState::New);
    row.at = at.as_nanos();
    row.tests = tests;
    if let Some(at) = cleared {
        row.cleared = Some(w::FindingClearing { tier: Box::default(), run: 1, at: at.as_nanos() });
    }
    row
}

fn history(task: u64, at: Wall, number: u64, what: w::HistoryWhat) -> w::HistoryEvent {
    w::HistoryEvent {
        project: f::PROJECT,
        number,
        at: at.as_nanos(),
        source_at: None,
        change: task,
        repository: w::HistoryRepository { forge: 1, repository: 7 },
        landing: None,
        head: None,
        base: None,
        operation: number,
        attempt: 0,
        what,
        destination: None,
    }
}

fn on_branch(event: &mut w::HistoryEvent) {
    event.destination =
        Some(w::HistoryDestination { branch: b"releases/next".as_slice().into(), landing_branch: Some(true) });
}

pub(super) fn milestone(page: &mut Fixture) {
    let engine = b"Files on the engine";
    let web = b"Files on the web";
    let start = ago(35_400);
    jig(
        page,
        MILESTONE,
        None,
        &[
            event(GOAL, GOAL_TITLE, ago(600), 3, question(GOAL, super::QUESTION)),
            event(ENGINE, engine, start, 2, c::TimelineKind::FirstStart),
            event(WEB, web, start, 2, c::TimelineKind::FirstStart),
            event(
                MILESTONE,
                MILESTONE_TITLE,
                ago(35_700),
                2,
                c::TimelineKind::Delegated {
                    first: true,
                    members: Box::new([owner(ENGINE, engine), owner(WEB, web), owner(GOAL, GOAL_TITLE)]),
                },
            ),
        ],
        None,
    );
    forge(page, MILESTONE, &[]);
    forge(page, ENGINE, &[]);
    let mut landed = history(WEB, AT, 5, w::HistoryWhat::Landed);
    landed.head = Some([0xab; 32]);
    on_branch(&mut landed);
    forge(page, WEB, &[landed]);
    forge(page, GOAL, &[]);
}

pub(super) fn nested(page: &mut Fixture) {
    jig(page, GOAL, None, &[event(GOAL, GOAL_TITLE, ago(600), 2, question(GOAL, super::QUESTION))], None);
    forge(page, GOAL, &[]);
    forge(
        page,
        LEAF_ASIDE,
        &[history(LEAF_ASIDE, AT, 2, w::HistoryWhat::Ended(w::HistoryEnded { ending: w::HistoryEnding::NoChange }))],
    );
}

pub(super) fn land(page: &mut Fixture) {
    jig(page, LAND, None, &[], None);
    let mut landed = history(LAND, ago(420), 6, w::HistoryWhat::Landed);
    landed.head = Some([0xab; 32]);
    on_branch(&mut landed);
    let mut proof = history(LAND, ago(480), 5, w::HistoryWhat::Proved(w::HistoryProved { proofs: List::uncapped() }));
    proof.landing = Some(w::HistoryInLanding { task: 71, round: 1, unit: 1 });
    let mut gate = history(
        LAND,
        ago(540),
        4,
        w::HistoryWhat::GateEnded(w::HistoryGateEnded {
            gate: 1,
            key: [0; 32],
            verdict: w::HistoryGateVerdict::Passed,
        }),
    );
    gate.landing = proof.landing.clone();
    let mut formed = history(
        LAND,
        ago(600),
        3,
        w::HistoryWhat::Formed(w::HistoryFormed {
            members: list(&[w::HistoryMember { change: LAND, unit: 1, head: [0xab; 32] }]),
            place: 1,
        }),
    );
    formed.landing = proof.landing.clone();
    let mut resolved = history(
        LAND,
        ago(660),
        2,
        w::HistoryWhat::Settled(w::HistorySettled { with: w::HistoryWith::Branch, files: 2 }),
    );
    on_branch(&mut resolved);
    let mut conflict = history(
        LAND,
        ago(720),
        1,
        w::HistoryWhat::Conflict(w::HistoryConflict { with: w::HistoryWith::Branch, files: 2, left: None }),
    );
    on_branch(&mut conflict);
    let ready = history(LAND, ago(780), 7, w::HistoryWhat::Ready);
    forge(page, LAND, &[conflict, resolved, formed, gate, proof, landed, ready]);
    super::finding_rows(page, LAND, &[red_row(FINDING, ago(240), Some(1), Some(ago(120)))], 1);
}

pub(super) fn new_piece(page: &mut Fixture) {
    super::table(page, NEW, &[], &[]);
    let title = b"Start with an area";
    jig(
        page,
        NEW,
        None,
        &[
            event(NEW, title, AT, 3, question(NEW, b"Review the plan?")),
            event(NEW, title, ago(420), 2, c::TimelineKind::FirstStart),
        ],
        None,
    );
    forge(page, NEW, &[]);
}

pub(super) fn section(tree: &Tree) -> &Node {
    let timeline = super::section_named(tree, b"Timeline");
    assert_eq!(classes(timeline).as_ref(), [b"temper-work-section"]);
    let children = children(tree, timeline);
    let [head, list, ..] = children.as_ref() else { panic!("timeline header and ordered events") };
    assert_eq!(classes(head).as_ref(), [b"temper-work-section-head"]);
    let heading = super::children(tree, head);
    let [heading] = heading.as_ref() else { panic!("timeline heading") };
    assert_eq!(heading.role, Role::Heading { level: 2 });
    assert_eq!(classes(heading).as_ref(), [b"temper-goals-section-title"]);
    assert_eq!(subtree_text(tree, heading).as_ref(), b"Timeline");
    assert_eq!(classes(list).as_ref(), [b"temper-piece-events"]);
    assert_eq!(list.role, Role::List);
    assert_eq!(list.ordered, Some(1));
    timeline
}

pub(super) struct Line<'a> {
    pub clock: &'a str,
    pub dot: &'a str,
    pub sentence: &'a str,
    pub links: &'a [&'a str],
}

pub(super) fn lines(page: &Fixture, tree: &Tree, bindings: &super::Bindings, expected: &[Line<'_>]) {
    let _timeline = section(tree);
    let events = styled(tree, look::PIECE_EVENT);
    assert_eq!(events.len(), expected.len());
    for (event, want) in events.iter().zip(expected) {
        assert_eq!(event.role, Role::Item);
        assert_eq!(classes(event).as_ref(), [b"temper-piece-event"]);
        let line = children(tree, event);
        let [clock, dot, sentence] = line.as_ref() else { panic!("time, dot, sentence") };
        assert_eq!(clock.role, Role::Time);
        assert_eq!(subtree_text(tree, clock).as_ref(), want.clock.as_bytes());
        assert_eq!(dot.role, Role::Text);
        assert_eq!(classes(dot).as_ref(), [b"temper-piece-dot".as_slice(), want.dot.as_bytes()]);
        assert!(dot.name.is_none() && dot.text.is_empty());
        assert_eq!(sentence.role, Role::Paragraph);
        assert_eq!(subtree_text(tree, sentence).as_ref(), want.sentence.as_bytes());
        let mut paths = want.links.iter();
        for word in children(tree, sentence) {
            if word.role == Role::Link {
                let Action::Pages(Act::Go { address }) = bound(bindings, word, skein_ui::Act::Press) else {
                    panic!("a title opens its own page");
                };
                let href = temper_client_domain::address::print(&address, page.root.pages().me(page.root.client()));
                assert_eq!(href.as_deref(), Some(paths.next().expect("only expected links").as_bytes()));
            }
        }
        assert!(paths.next().is_none(), "all expected title links");
    }
}

pub(super) fn days(tree: &Tree, expected: &[(&str, usize)]) {
    let list = one(tree, look::PIECE_EVENTS, Role::List);
    let items = children(tree, list);
    let mut rows = items.iter();
    for (label, count) in expected {
        let day = rows.next().expect("day divider");
        assert_eq!(day.role, Role::Item);
        assert_eq!(classes(day).as_ref(), [b"temper-piece-day"]);
        assert_eq!(subtree_text(tree, day).as_ref(), label.as_bytes());
        for _ in 0..*count {
            let event = rows.next().expect("event under the day divider");
            assert_eq!(classes(event).as_ref(), [b"temper-piece-event"]);
        }
    }
    assert!(rows.next().is_none(), "no extra day or line");
}

pub(super) fn short_commit(tree: &Tree, event_index: usize, expected: &[u8]) {
    let events = styled(tree, look::PIECE_EVENT);
    let event = events.get(event_index).unwrap();
    let sentence = children(tree, event)[2];
    let words = children(tree, sentence);
    let commit = words.last().unwrap().text.as_slice();
    assert_eq!(commit.len(), 1);
    assert_eq!(commit[0].run, Run::Code);
    assert_eq!(commit[0].text.as_ref(), expected);
}

#[test]
fn show_earlier_reveals_one_dozen_lines_per_press() {
    const FIRST: usize = 12;
    const EARLIER: usize = 24;
    const TOTAL: usize = 25;
    const CURSOR: &[u8] = b"the earlier Jig cursor";
    let mut document = super::document(NEW, b"Write down the work", b"goal");
    document.made = ago(24 * 60);
    let mut page = super::open(&document);
    super::table(&mut page, NEW, &[], &[]);
    let mut events = List::uncapped();
    for index in 0..TOTAL - 1 {
        let age = u64::try_from(index).unwrap().checked_mul(60).unwrap();
        events
            .push(event(
                NEW,
                b"Write down the work",
                ago(age),
                u64::try_from(TOTAL - index).unwrap(),
                c::TimelineKind::Words { sender: OTHER, snippet: None },
            ))
            .unwrap();
    }
    let (front, tail) = events.as_slice().split_at_checked(FIRST + 1).unwrap();
    jig(&mut page, NEW, None, front, Some(CURSOR));
    forge(&mut page, NEW, &[]);
    for (count, reply) in [(FIRST, Some(tail)), (EARLIER, None)] {
        let (tree, bindings) = tree(&page);
        days(&tree, &[("Today", count)]);
        let button = one(&tree, look::WORK_DAY_FOLD, Role::Button);
        assert_eq!(button.name.as_deref(), Some(b"Show earlier".as_slice()));
        assert_eq!(button.styles.as_slice(), [look::WORK_DAY_FOLD]);
        assert!(core::ptr::eq(*children(&tree, section(&tree)).last().unwrap(), button));
        let action = bound(&bindings, button, skein_ui::Act::Press);
        assert_eq!(action, Action::Pages(Act::ShowEarlierWork { task: NEW }));
        act(&mut page, action);
        if let Some(reply) = reply {
            jig(&mut page, NEW, Some(CURSOR), reply, None);
        }
    }
    let (tree, _) = tree(&page);
    days(&tree, &[("Today", TOTAL)]);
    assert!(styled(&tree, look::WORK_DAY_FOLD).is_empty());
}

const START: &str = "temper-piece-dot-start";
const STEP: &str = "temper-piece-dot-step";
const GOOD: &str = "temper-piece-dot-good";
const ASK_DOT: &str = "temper-piece-dot-ask";
const YOU: &str = "temper-piece-dot-you";
const RED: &str = "temper-piece-dot-red";
const ASIDE: &str = "temper-piece-dot-aside";

const fn row<'a>(clock: &'a str, dot: &'a str, sentence: &'a str, links: &'a [&'a str]) -> Line<'a> {
    Line { clock, dot, sentence, links }
}

pub(super) fn milestone_lines(page: &Fixture, tree: &Tree, bindings: &super::Bindings) {
    lines(
        page,
        tree,
        bindings,
        &[
            row("07:54", GOOD, "Files on the engine landed. 235bded", &["/work/102"]),
            row("07:54", GOOD, "Files on the web landed. abababa", &["/work/103"]),
            row(
                "07:50",
                ASK_DOT,
                "Files in the terminal asks you: Leave reading a pasted path for later?",
                &["/work/104"],
            ),
            row("22:10", STEP, "Files on the engine and Files on the web started.", &["/work/102", "/work/103"]),
            row(
                "22:05",
                STEP,
                "Planned 3 parts: Files on the engine, Files on the web, and Files in the terminal.",
                &["/work/102", "/work/103", "/work/104"],
            ),
            row("22:00", START, "Started by you, from your chat “Hand files back from a chat”.", &["/chats/12"]),
        ],
    );
    days(tree, &[("Today", 3), ("Yesterday", 3)]);
    short_commit(tree, 1, b"abababa");
}

pub(super) fn nested_lines(page: &Fixture, tree: &Tree, bindings: &super::Bindings) {
    lines(
        page,
        tree,
        bindings,
        &[
            row("07:54", ASIDE, "Change the headings set aside.", &["/work/105"]),
            row("07:54", GOOD, "Check the wording done.", &["/Shop/tasks/106"]),
            row("07:54", GOOD, "Check the files done.", &["/Shop/tasks/107"]),
            row("07:54", GOOD, "Review the headings done.", &["/Shop/tasks/108"]),
            row("07:50", ASK_DOT, "Asks you: Leave reading a pasted path for later?", &[]),
            row("07:49", STEP, "Planned by Files between a chat and its person.", &["/work/101"]),
        ],
    );
    days(tree, &[("Today", 6)]);
}

pub(super) fn land_lines(page: &Fixture, tree: &Tree, bindings: &super::Bindings) {
    lines(
        page,
        tree,
        bindings,
        &[
            row("07:58", GOOD, "The red after Hand over the files landed cleared.", &["/work/109"]),
            row("07:56", RED, "1 test failed after Hand over the files landed.", &["/work/109"]),
            row("07:53", GOOD, "Landed on releases/next. abababa", &[]),
            row("07:52", GOOD, "Checks passed.", &[]),
            row("07:50", STEP, "Checks started for landing.", &[]),
            row("07:49", STEP, "The conflict with releases/next was resolved.", &[]),
            row("07:48", RED, "Conflicted with releases/next.", &[]),
            row("07:47", STEP, "Ready to land.", &[]),
            row("07:46", START, "Started by you.", &[]),
        ],
    );
    days(tree, &[("Today", 9)]);
    short_commit(tree, 2, b"abababa");
}

pub(super) fn new_lines(page: &Fixture, tree: &Tree, bindings: &super::Bindings) {
    lines(
        page,
        tree,
        bindings,
        &[
            row("07:54", ASK_DOT, "Asks you: Review the plan?", &[]),
            row("07:53", STEP, "Planning started.", &[]),
            row("07:52", START, "Started by you.", &[]),
        ],
    );
    days(tree, &[("Today", 3)]);
}

#[test]
fn day_labels_roll_over_without_an_event() {
    const MIDNIGHT: Wall = Wall::from_nanos(NOW.as_nanos() + 57_600 * NANOS);
    let page = super::waiting_milestone(ago(36_000));
    let mut time = crate::words::Times::new(NOW);
    let (before, _) = super::tree_at(&page, &mut time);
    days(&before, &[("Today", 3), ("Yesterday", 3)]);
    assert_eq!(time.next, Some(MIDNIGHT));
    let (after, _) = super::tree_at(&page, &mut crate::words::Times::new(MIDNIGHT));
    days(&after, &[("Yesterday", 3), ("Wednesday 21 October", 3)]);
}

#[test]
fn timeline_words_own_acts_but_not_private_reasons() {
    const TITLE: &[u8] = b"Test by area";
    const ADDED: u64 = 113;
    const ADDED_TITLE: &[u8] = b"Verify the headers";
    let mut task = super::document(NEW, TITLE, b"goal");
    task.made = ago(720);
    task.work = MILESTONE;
    task.requester = c::Requester::Task(MILESTONE);
    let mut page = super::open(&task);
    let ancestor = read(&page, &c::Read::Task { task: MILESTONE });
    page.answer(ancestor, c::ReadValue::Task(Box::new(super::document(MILESTONE, MILESTONE_TITLE, b"milestone"))));
    let mut added = super::part(ADDED, NEW, ADDED_TITLE, b"check");
    added.parts = list(&[c::RowPart::Nothing]);
    super::table(&mut page, NEW, &[added], &[]);
    let other = c::Actor::Party(OTHER);
    let kinds = [
        c::TimelineKind::NeedAnswered {
            need: c::InboxIdentity::Owner { task: NEW, object: c::InboxObject::PersonTask },
            actor: OWN,
            choice: Some(b"Keep it".as_slice().into()),
        },
        c::TimelineKind::NeedAnswered {
            need: c::InboxIdentity::Owner { task: NEW, object: c::InboxObject::Question { message: super::ASK } },
            actor: OWN,
            choice: None,
        },
        c::TimelineKind::NeedAsked {
            need: c::InboxIdentity::Owner {
                task: NEW,
                object: c::InboxObject::Proposal { proposer: c::Proposer::Task(NEW), number: super::ASK },
            },
            question: c::TimelineQuestion::Proposal {
                reason: text(b"PRIVATE PROPOSAL REASON PR 982783"),
                kind: c::MessageProposalKind::Amend,
            },
        },
        c::TimelineKind::Words {
            sender: f::chat::PARTY,
            snippet: Some(b"Include headers this time".as_slice().into()),
        },
        c::TimelineKind::Words { sender: OTHER, snippet: Some(b"PRIVATE MESSAGE BODY".as_slice().into()) },
        c::TimelineKind::Amended { actor: OWN },
        c::TimelineKind::Amended { actor: c::Actor::Task(MILESTONE) },
        c::TimelineKind::Amended { actor: other },
        c::TimelineKind::Released { actor: OWN },
        c::TimelineKind::Held { actor: Some(OWN), why: c::HoldCategory::Stopped },
        c::TimelineKind::Held { actor: None, why: c::HoldCategory::Stalled },
        c::TimelineKind::Delegated { first: false, members: Box::new([owner(ADDED, ADDED_TITLE)]) },
    ];
    let mut events = List::uncapped();
    for (index, kind) in kinds.into_iter().enumerate() {
        let n = u64::try_from(index).unwrap();
        events.push(event(NEW, TITLE, ago(n * 60), n + 1, kind)).unwrap();
    }
    jig(&mut page, NEW, None, events.as_slice(), None);
    forge(&mut page, NEW, &[]);
    let (tree, bindings) = tree(&page);
    lines(
        &page,
        &tree,
        &bindings,
        &[
            row("08:00", YOU, "You answered: Keep it.", &[]),
            row("07:59", YOU, "You answered.", &[]),
            row("07:58", ASK_DOT, "Asks you: Approve this proposal?", &[]),
            row("07:57", YOU, "You added to it: “Include headers this time”", &[]),
            row("07:56", STEP, "A message was added.", &[]),
            row("07:55", YOU, "You changed its plan.", &[]),
            row("07:54", STEP, "Files between a chat and its person changed its plan.", &["/work/101"]),
            row("07:53", STEP, "Its plan changed.", &[]),
            row("07:52", YOU, "Resumed.", &[]),
            row("07:51", YOU, "Paused by you.", &[]),
            row("07:50", STEP, "Held: It stopped making progress.", &[]),
            row("07:49", STEP, "Verify the headers added.", &["/Shop/tasks/113"]),
        ],
    );
    for absent in ["PRIVATE PROPOSAL REASON", "982783", "PRIVATE MESSAGE BODY", "31 of 40 spent"] {
        assert!(!super::has(&tree, absent), "unexpected {absent}");
    }
}

#[test]
fn the_timeline_does_not_invent_branch_count_or_actor() {
    const TITLE: &[u8] = b"Keep the old route";
    let mut task = super::document(LAND, TITLE, b"land");
    task.requester = c::Requester::Deployment { project: f::PROJECT };
    task.made = ago(600);
    f::task::phase(&mut task, c::ChipPhase::Ended);
    task.chip.phase = c::Phase::Done;
    task.chip.details.details.ending = Some(super::landed());
    task.chip.details.details.ended_at = Some(AT);
    let mut page = super::open(&task);
    super::table(&mut page, LAND, &[], &[]);
    jig(&mut page, LAND, None, &[], None);
    forge(
        &mut page,
        LAND,
        &[history(
            LAND,
            ago(480),
            1,
            w::HistoryWhat::Conflict(w::HistoryConflict { with: w::HistoryWith::Branch, files: 1, left: None }),
        )],
    );
    super::finding_rows(&mut page, LAND, &[red_row(FINDING, NOW, None, None)], 1);
    let (tree, bindings) = tree(&page);
    lines(
        &page,
        &tree,
        &bindings,
        &[
            row("08:00", RED, "Tests failed after Keep the old route landed.", &["/work/109"]),
            row("07:54", GOOD, "Landed. 235bded", &[]),
            row("07:52", RED, "Conflicted.", &[]),
            row("07:50", START, "Started.", &[]),
        ],
    );
    short_commit(&tree, 1, b"235bded");
}

#[test]
fn a_pieces_end_and_its_timeline_use_the_same_outcome() {
    const TITLE: &[u8] = b"One small change";
    let closed = c::ChipEnding::Cancelled {
        by: c::Requester::Person(f::chat::PARTY),
        at: AT,
        reason: text(b"PRIVATE CLOSE REASON"),
        result: None,
    };
    let case = [
        (
            c::Phase::Done,
            c::ChipEnding::Done(c::ResultValue::Report(text(b"PRIVATE REPORT"))),
            None,
            "done at 07:54",
            row("07:54", GOOD, "Done.", &[]),
        ),
        (
            c::Phase::Failed,
            c::ChipEnding::Failed(text(b"PRIVATE FAIL REASON")),
            None,
            "failed at 07:54",
            row("07:54", RED, "Failed.", &[]),
        ),
        (c::Phase::Cancelled, closed, None, "closed at 07:54", row("07:54", ASIDE, "Closed by you.", &[])),
        (
            c::Phase::Done,
            c::ChipEnding::Done(c::ResultValue::Report(text(b"PRIVATE REPORT"))),
            Some(w::HistoryWhat::Ended(w::HistoryEnded { ending: w::HistoryEnding::NoChange })),
            "set aside at 07:54",
            row("07:54", ASIDE, "Set aside.", &[]),
        ),
    ];
    for (phase, end, history_kind, facts, expected) in case {
        let mut task = super::document(LAND, TITLE, b"land");
        task.made = ago(420);
        f::task::phase(&mut task, c::ChipPhase::Ended);
        task.chip.phase = phase;
        task.chip.details.details.ending = Some(end);
        task.chip.details.details.ended_at = Some(AT);
        task.result_contract = c::TaskContractDocument::Change { connector: wire::FORGE, kind: 1, words: 128 };
        let mut page = super::open(&task);
        super::table(&mut page, LAND, &[], &[]);
        jig(&mut page, LAND, None, &[], None);
        let mut history_events = List::with_capacity(1);
        if let Some(kind) = history_kind {
            history_events.push(history(LAND, AT, 1, kind)).unwrap();
        }
        forge(&mut page, LAND, history_events.as_slice());
        let (tree, bindings) = tree(&page);
        let shown = children(&tree, one(&tree, look::PIECE_FACTS, Role::Paragraph));
        if let c::Phase::Failed | c::Phase::Cancelled = phase {
            let (mark, style) =
                if phase == c::Phase::Failed { ("✕", look::FLIGHT_SIGNAL) } else { ("–", look::FLIGHT_MUTED) };
            let [item, separator, task] = shown.as_ref() else { panic!("one outcome item before the Task link") };
            assert_eq!(subtree_text(&tree, separator).as_ref(), "·".as_bytes());
            assert_eq!(task.name.as_deref(), Some(b"Task".as_slice()));
            assert_eq!(
                subtree_text(&tree, item).as_ref(),
                skein_lib::bytes::concat(&[mark.as_bytes(), b" ", facts.as_bytes()]).as_ref()
            );
            assert_eq!(children(&tree, item)[0].styles.as_slice(), [style]);
            assert_eq!(one(&tree, look::PIECE_ACTS, Role::Slot).size, 1);
            assert!(styled(&tree, look::ASK_LINE).is_empty());
        } else {
            assert_eq!(subtree_text(&tree, shown[1]).as_ref(), facts.as_bytes());
        }
        assert!(styled(&tree, look::PIECE_NOW).is_empty());
        lines(&page, &tree, &bindings, &[expected, row("07:53", START, "Started by you.", &[])]);
        assert!(!super::has(&tree, "PRIVATE"));
    }
}

#[test]
fn failed_and_closed_leaves_link_to_project_tasks() {
    const FAILED: u64 = 114;
    const CLOSED: u64 = 115;
    const FAILED_TITLE: &[u8] = b"Read the records";
    const CLOSED_TITLE: &[u8] = b"Try another route";
    let mut document = super::document(NEW, b"Route the files", b"goal");
    document.made = ago(420);
    let mut page = super::open(&document);
    let mut failed = super::part(FAILED, NEW, FAILED_TITLE, b"check");
    failed.parts = list(&[c::RowPart::Nothing]);
    super::end(&mut failed, c::ChipEnding::Failed(text(b"PRIVATE FAIL REASON")));
    let mut closed = super::part(CLOSED, NEW, CLOSED_TITLE, b"check");
    closed.parts = list(&[c::RowPart::Nothing]);
    super::end(
        &mut closed,
        c::ChipEnding::Cancelled {
            by: c::Requester::Person(f::chat::PARTY),
            at: AT,
            reason: text(b"PRIVATE CLOSE REASON"),
            result: None,
        },
    );
    super::table(&mut page, NEW, &[], &[failed, closed]);
    jig(&mut page, NEW, None, &[], None);
    forge(&mut page, NEW, &[]);
    let (tree, bindings) = tree(&page);
    lines(
        &page,
        &tree,
        &bindings,
        &[
            row("07:54", RED, "Read the records failed.", &["/Shop/tasks/114"]),
            row("07:54", ASIDE, "Try another route closed.", &["/Shop/tasks/115"]),
            row("07:53", START, "Started by you.", &[]),
        ],
    );
    assert!(!super::has(&tree, "PRIVATE"));
}

#[test]
fn an_unnamed_project_routes_a_leaf_to_work() {
    const LEAF: u64 = 116;
    const TITLE: &[u8] = b"Read the records";
    const WORK: &str = "/work/116";
    let mut document = super::document(NEW, b"Route the files", b"goal");
    document.made = ago(420);
    let mut page = super::open(&document);
    let mut frame = page.root.pages().me(page.root.client()).unwrap().clone();
    frame.projects.clear();
    f::deliver_me(&mut page.root, page.me, frame);
    let mut leaf = super::part(LEAF, NEW, TITLE, b"check");
    leaf.parts = list(&[c::RowPart::Nothing]);
    super::end(&mut leaf, c::ChipEnding::Done(c::ResultValue::Report(text(b"Done"))));
    super::table(&mut page, NEW, &[], &[leaf]);
    jig(&mut page, NEW, None, &[], None);
    forge(&mut page, NEW, &[]);
    let (tree, bindings) = tree(&page);
    let parts = super::parts(&tree, "Parts · 1".as_bytes());
    let [part] = parts.as_ref() else { panic!("one part") };
    let name = children(&tree, children(&tree, part)[1])[0];
    super::href(&page, &tree, &bindings, name, WORK.as_bytes());
    lines(
        &page,
        &tree,
        &bindings,
        &[row("07:54", GOOD, "Read the records done.", &[WORK]), row("07:53", START, "Started by you.", &[])],
    );
}

#[test]
fn a_finding_row_words_the_filing_count_without_its_title() {
    let mut task = super::document(LAND, b"Keep the old route", b"land");
    task.made = ago(600);
    let mut page = super::open(&task);
    super::table(&mut page, LAND, &[], &[]);
    jig(&mut page, LAND, None, &[], None);
    forge(&mut page, LAND, &[]);
    super::finding_rows(&mut page, LAND, &[red_row(FINDING, NOW, Some(3), None)], 1);
    let (tree, bindings) = tree(&page);
    lines(
        &page,
        &tree,
        &bindings,
        &[
            row("08:00", RED, "3 tests failed after Keep the old route landed.", &["/work/109"]),
            row("07:50", START, "Started by you.", &[]),
        ],
    );
}
