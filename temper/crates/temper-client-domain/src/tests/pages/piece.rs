mod rows;
mod timeline;

use super::welcome::{deliver, event, up};
use crate::address::{Filter, InboxDetail, NeedKey, TaskNeed, TasksView};
use crate::pages::{
    Act, goals,
    work::{
        self,
        piece::{Control, End, Ending, Piece, Progress, State, timeline::Kind},
    },
};
use crate::tests::fixtures as f;
use crate::{Action, Address, Domain, Event, Place, Request};
use jig_client::{Down, Readable, Readout, UnlinkedRequest, Up, Watchable, contract as c};
use jig_client_protocol_wire::{self as j, Record as _};
use skein_lib::{List, Queue, Token, Wall};
use temper_client_protocol_wire::{self as wire, v1 as w};

const ROOT: u64 = f::chat::TASK;
const PART_A: u64 = 10;
const PART_B: u64 = 11;
const PART_C: u64 = 12;
const CLOSER: u64 = 13;
const CANCELLED: u64 = 14;
const LEAF: u64 = 15;
const ASK: u64 = 71;
const CLOSER_ASK: u64 = 72;
const PRIOR_PROJECT: u32 = 2;
const BEGAN: Wall = Wall::from_nanos(5);
const LANDED_AT: Wall = Wall::from_nanos(15);
const ASKED: Wall = Wall::from_nanos(20);
const CLOSER_ASKED: Wall = Wall::from_nanos(23);
const MERGE: &[u8] = b"235bded58146884494f367838f1cbba2afe64239\nLanded";
const CUSTOM: &[u8] = b"checks-by-area";

struct World {
    root: Domain,
    watch: Token,
}
impl World {
    fn open(task: u64) -> Self {
        let mut root = crate::unlinked(&f::limits(), f::SEED);
        let frame = f::start(&mut root, List::with_capacity(0));
        let mut me = f::chats::me();
        let mut prior = me.projects.get(0).expect("first project").clone();
        prior.project = PRIOR_PROJECT;
        me.projects = list(&[me.projects.get(0).unwrap().clone(), prior]);
        deliver(&mut root, frame, c::Delivery::Me(Box::new(me)));
        event(&mut root, Event::Act { action: Action::Pages(Act::Project { project: PRIOR_PROJECT }) });
        assert_eq!(root.pages().project(), Some(PRIOR_PROJECT));
        let opening = go(&mut root, Address::Work { task });
        assert!(root.pages().task().is_none());
        assert!(root.pages().piece().unwrap().document().is_none());
        for request in &opening {
            if let Some((
                _,
                c::Read::Tasks { query: c::TaskQuery { parent: Some(_), .. }, .. }
                | c::Read::Inbox { goal: Some(_), .. }
                | c::Read::Notes { scope: c::NoteScope::Task { .. }, .. }
                | c::Read::Activity { .. }
                | c::Read::TaskText { .. },
            )) = jig_read(request)
            {
                panic!("the prior project cannot scope reads for a task number");
            }
        }
        let watch = watching(&opening, &Watchable::Jig(c::Subject::Task { task }));
        Self { root, watch }
    }
    fn piece(&self) -> &Piece {
        self.root.pages().piece().expect("open piece")
    }
    fn document(&mut self, task: c::Task) -> Queue<Request> {
        let out = deliver(&mut self.root, self.watch, c::Delivery::Task(Box::new(task)));
        for request in &out {
            if let Some(
                Down::Open { subject: Watchable::Jig(c::Subject::Run { .. }), .. }
                | Down::Read {
                    what:
                        Readable::Jig(
                            c::Read::Activity { .. }
                            | c::Read::TaskText { .. }
                            | c::Read::Spend { .. }
                            | c::Read::Processes { .. },
                        ),
                    ..
                },
            ) = down(request)
            {
                panic!("Work does not open Details reads: {request:?}");
            }
        }
        out
    }
    fn value(&mut self, read: Token, value: c::ReadValue) -> Queue<Request> {
        self.reply(read, c::ReadResult::Value(value))
    }
    fn reply(&mut self, read: Token, result: c::ReadResult) -> Queue<Request> {
        up(&mut self.root, Up::ReadDone { read, result: Readout::Jig(result) })
    }
    fn family(&mut self, watch: Token, bytes: Box<[u8]>) -> Queue<Request> {
        up(
            &mut self.root,
            Up::FamilyDelivered {
                watch,
                record: jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes },
                digest: [0; 32],
            },
        )
    }
    fn act(&mut self, act: Act) -> Queue<Request> {
        event(&mut self.root, Event::Act { action: Action::Pages(act) })
    }
}

fn go(root: &mut Domain, address: Address) -> Queue<Request> {
    event(root, Event::Went { place: Place::Address(address) })
}
fn list<T: Clone>(values: &[T]) -> List<T> {
    List::from_boxed(values.into())
}
fn down(request: &Request) -> Option<&Down> {
    if let Request::Unlinked { request: UnlinkedRequest::Down { down } } = request { Some(down) } else { None }
}
fn jig_read(request: &Request) -> Option<(Token, &c::Read)> {
    if let Some(Down::Read { read, what: Readable::Jig(what) }) = down(request) { Some((*read, what)) } else { None }
}
fn watching(out: &Queue<Request>, wanted: &Watchable) -> Token {
    for request in out {
        if let Some(Down::Open { watch, subject, .. }) = down(request)
            && subject == wanted
        {
            return *watch;
        }
    }
    panic!("expected {wanted:?} watch in {out:?}");
}
fn reading(out: &Queue<Request>, wanted: &c::Read) -> Token {
    for request in out {
        if let Some((read, what)) = jig_read(request)
            && what == wanted
        {
            return read;
        }
    }
    panic!("expected {wanted:?} read in {out:?}");
}
fn task_read(out: &Queue<Request>, task: u64) -> Token {
    reading(out, &c::Read::Task { task })
}
fn needs_read(out: &Queue<Request>, task: u64, cursor: Option<&c::Cursor>) -> Token {
    reading(
        out,
        &c::Read::Inbox {
            group: c::InboxReadGroup::Needs,
            project: Some(f::PROJECT),
            kind: None,
            goal: Some(task),
            after: cursor.cloned(),
        },
    )
}
fn note_read(out: &Queue<Request>, task: u64) -> Token {
    reading(
        out,
        &c::Read::Notes {
            scope: c::NoteScope::Task { project: f::PROJECT, task },
            description: Some(f::acts::text(b"report: ")),
            after: None,
        },
    )
}
fn query_keys(query: &c::TaskQuery, parent: u64) {
    assert_eq!(query.project, Some(f::PROJECT));
    assert_eq!(query.parent, Some(parent));
    assert_eq!((query.label, query.executor, query.tracked), (None, None, None));
    assert_eq!(query.parts.as_slice(), [crate::parts::asks(wire::CHANGE_PART)]);
}
fn parts_watch(out: &Queue<Request>, parent: u64) -> Token {
    for request in out {
        if let Some(Down::Open { watch, subject: Watchable::Jig(c::Subject::Tasks { query, .. }), .. }) = down(request)
            && query.parent == Some(parent)
        {
            query_keys(query, parent);
            return *watch;
        }
    }
    panic!("expected parts watch in {out:?}");
}
fn parts_read(out: &Queue<Request>, parent: u64, phase: Option<c::PhaseClass>, cursor: Option<&c::Cursor>) -> Token {
    for request in out {
        if let Some((token, c::Read::Tasks { query, live, ended })) = jig_read(request)
            && query.parent == Some(parent)
            && query.phase == phase
            && ended.as_ref().or(live.as_ref()) == cursor
        {
            query_keys(query, parent);
            return token;
        }
    }
    panic!("expected parts read in {out:?}");
}
fn live(rows: &[c::TaskLine], more: bool) -> c::Delivery {
    c::Delivery::Tasks(Box::new(c::Tasks { live_tail: None, ended_mark: 0, rows: list(rows), more }))
}
fn ended(rows: &[c::TaskLine], after: Option<c::Cursor>) -> c::ReadValue {
    c::ReadValue::Tasks(Box::new(c::TaskPage {
        live: List::with_capacity(0),
        live_after: None,
        ended_mark: 0,
        ended: c::EndedGroup::Rows { rows: list(rows), cut: after.is_some(), after },
    }))
}
fn cursor(byte: u8) -> c::Cursor {
    c::Cursor::new(Box::from([byte]), 8).unwrap()
}
fn recipes(name: &[u8]) -> c::WorkRecipes {
    c::WorkRecipes { name: name.into(), shown: name.into(), source: b"project".as_slice().into(), revision: 1 }
}
fn title(words: &[u8]) -> c::DocumentText {
    f::chat::document_text(words)
}
fn task(number: u64, requester: c::Requester, words: &[u8]) -> c::Task {
    let mut task = f::chat::task();
    task.chip.task = number;
    task.chip.title = title(words);
    task.work = ROOT;
    task.result = None;
    task.recipes = None;
    task.recipe = None;
    task.made = BEGAN;
    task.requester = requester;
    task.chip.details.details.project = f::PROJECT;
    task
}
fn root_task(way: &[u8]) -> c::Task {
    let mut task = task(ROOT, c::Requester::Person(f::PARTY), b"Files between chats and people");
    task.recipes = Some(recipes(way));
    task
}
fn line(
    number: u64,
    parent: u64,
    words: &[u8],
    tracked: Option<u32>,
    closer: bool,
    ordinary: j::OrdinaryDelegates,
) -> c::TaskLine {
    let mut line =
        jig_client_test_records::task_line_record_with_chip(jig_client_test_records::owner_waiting_chip_record());
    line.project = f::PROJECT;
    line.work = ROOT;
    line.requester = j::Requester::Task(j::RequesterTask { value: parent });
    line.tracked = tracked;
    line.closer = closer;
    line.ordinary_delegates = Some(ordinary);
    let limits = f::limits().client;
    let bounds = jig_client_protocol_link::Limits::new(limits.domain, limits.exchanges).unwrap();
    let bytes = line.encode(bounds.wire()).unwrap();
    let decoded = j::TaskLine::decode(bounds.wire(), &mut skein_lib::Reader::new(&bytes)).unwrap();
    let mut row = jig_client_protocol_link::translate::queries::line(&decoded, &bounds).unwrap();
    row.chip.task = number;
    row.chip.title = title(words);
    row.chip.details.details.project = f::PROJECT;
    row
}
const NO_PARTS: j::OrdinaryDelegates = j::OrdinaryDelegates { done: 0, running: 0, waiting: 0, total: 0 };
const LIVE_COUNTS: j::OrdinaryDelegates = j::OrdinaryDelegates { done: 3, running: 0, waiting: 1, total: 4 };
fn landing(words: &[u8]) -> c::ChipEnding {
    c::ChipEnding::Done(c::ResultValue::Change {
        kind: 1,
        part: c::Part { connector: f::FORGE, kind: c::PartKind::Result, key: c::PartKey::Number(1) },
        words: title(words),
    })
}
fn landed(mut line: c::TaskLine) -> c::TaskLine {
    line.chip.phase = c::Phase::Done;
    line.chip.details.phase = c::ChipPhase::Ended;
    line.chip.details.details.ending = Some(landing(MERGE));
    line.ended_at = Some(LANDED_AT);
    line
}
fn question(task: &c::Chip, message: u64, at: Wall) -> (c::InboxEntry, c::ReadValue) {
    let object = c::InboxObject::Question { message };
    let entry = c::InboxEntry {
        reply: None,
        task: c::TaskLink::Live(task.clone()),
        project: Some(f::PROJECT),
        object,
        activity: None,
        at: Some(at),
        bound: None,
        unread: None,
        cursor: c::InboxCursor::Inbox { task: task.task, object, at: Some(at) },
        projects: List::with_capacity(0),
        card: None,
        parts: List::with_capacity(0),
    };
    (
        entry,
        c::ReadValue::Question(Box::new(c::Question {
            task: task.clone(),
            from: Some(c::Requester::Task(task.task)),
            message,
            words: title(b"Leave this part for later?"),
            since: at,
            acts: f::acts::offered(c::ActKind::Answer, c::Admission::Allowed),
            ending: None,
        })),
    )
}
fn needs(rows: &[c::InboxEntry], after: Option<c::Cursor>) -> c::ReadValue {
    c::ReadValue::Inbox(Box::new(c::InboxPage {
        selection: None,
        cut: after.is_some(),
        rows: list(rows),
        before: None,
        after,
    }))
}
fn red_watch(out: &Queue<Request>, number: u64) -> Token {
    let project = f::PROJECT;
    let bounds = crate::forge::wire_limits(&f::limits().forge).unwrap();
    let wanted = w::Watch::Findings(w::FindingsSubject {
        project,
        filter: w::FindingsFilter::Piece(w::FindingsPiece { task: number }),
    });
    for request in out {
        if let Some(Down::Open {
            watch,
            subject: Watchable::Family { scope: c::Scope::Project(in_project), record, .. },
            ..
        }) = down(request)
            && *in_project == project
            && let Ok(value) = w::Watching::decode(&bounds, &mut skein_lib::Reader::new(&record.bytes))
            && value.watch == wanted
        {
            return *watch;
        }
    }
    panic!("expected encoded piece findings watch for {number}");
}
fn red_count(count: u32) -> Box<[u8]> {
    wire::findings(&w::Findings {
        project: f::PROJECT,
        reds_owed: count,
        rows: List::with_capacity(0),
        areas: List::with_capacity(0),
        triager: None,
        holder: w::Holder::Party(w::HolderParty { number: f::PARTY }),
        cut: true,
        areas_from: None,
        roles_from: None,
    })
}

#[test]
fn a_milestone_piece_joins_ordinary_parts_and_subtree_needs() {
    let mut world = World::open(ROOT);
    let opened = world.document(root_task(b"milestone"));
    let watched = parts_watch(&opened, ROOT);
    let head_reds = red_watch(&opened, ROOT);
    let a = landed(line(PART_A, ROOT, b"Files on the engine", Some(1), false, NO_PARTS));
    let b = landed(line(PART_B, ROOT, b"Files in the browser", Some(2), false, NO_PARTS));
    let running = line(PART_C, ROOT, b"Files in the terminal", None, false, LIVE_COUNTS);
    let overlap = landed(line(PART_C, ROOT, b"Old ended copy", None, false, NO_PARTS));
    let mut closer = line(CLOSER, ROOT, b"Last check", None, true, NO_PARTS);
    closer.chip.phase = c::Phase::Held;
    closer.chip.details.phase = c::ChipPhase::Held { reason: c::HoldCategory::Stopped, revision: 2 };
    let mut cancelled = line(CANCELLED, ROOT, b"Withdrawn", None, false, NO_PARTS);
    cancelled.chip.phase = c::Phase::Cancelled;
    cancelled.chip.details.phase = c::ChipPhase::Ended;
    cancelled.chip.details.details.ending = Some(c::ChipEnding::Cancelled {
        by: c::Requester::Task(ROOT),
        at: LANDED_AT,
        reason: title(b"Withdrawn"),
        result: None,
    });

    deliver(&mut world.root, watched, live(&[closer.clone(), running.clone()], false));
    let next = cursor(1);
    let out = world.value(parts_read(&opened, ROOT, Some(c::PhaseClass::Ended), None), ended(&[a], Some(next.clone())));
    let continuation = parts_read(&out, ROOT, Some(c::PhaseClass::Ended), Some(&next));
    let out = world.value(continuation, ended(&[cancelled, overlap, b], None));
    let part_reds = red_watch(&out, PART_A);
    world.family(head_reds, red_count(3));
    world.family(part_reds, red_count(1));

    let (question_row, words) = question(&running.chip, ASK, ASKED);
    let (closer_row, closer_words) = question(&closer.chip, CLOSER_ASK, CLOSER_ASKED);
    let next = cursor(2);
    let out = world.value(needs_read(&opened, ROOT, None), needs(&[question_row], Some(next.clone())));
    let out = world.value(needs_read(&out, ROOT, Some(&next)), needs(&[closer_row], None));
    let asked = reading(&out, &c::Read::Question { task: CLOSER, message: CLOSER_ASK });
    let out = world.value(asked, closer_words);
    let asked = reading(&out, &c::Read::Question { task: PART_C, message: ASK });
    world.value(asked, words);

    let piece = world.piece();
    assert_eq!(
        piece.progress(),
        Progress { shares: work::Progress { total: 3, done: 2, live: 0, waiting: 1 }, landed: 2 }
    );
    assert_eq!(piece.since(), Some(BEGAN));
    assert_eq!(piece.state(), Some(State::Live(goals::State::Needs { funds: false })));
    assert_eq!(piece.reds_owed(), Some(3), "owner count is independent of the wire row cut");
    let [a, b, running] = piece.parts() else { panic!("only ordinary non-cancelled parts") };
    assert_eq!([a.line.chip.task, b.line.chip.task, running.line.chip.task], [PART_A, PART_B, PART_C]);
    assert_eq!(a.reds_owed, Some(1));
    assert_eq!(a.end(), Some(End { state: Ending::Landed, at: Some(LANDED_AT), commit: Some(*b"235bded") }));
    assert_eq!(b.end().unwrap().state, Ending::Landed);
    assert!(running.end().is_none(), "the live copy wins across ended pages");
    assert!(running.waiting_on_you);
    let counts = running.line.ordinary_delegates;
    assert_eq!((counts.done, counts.total), (3, 4), "use the decoded ordinary tally rather than the old tally");
    assert_eq!(running.address(), Address::Work { task: PART_C }, "untracked, but its summary counts delegates");
    let [closer, part] = piece.needs() else { panic!("askers include the closer") };
    for (shown, number, message, at, title) in [
        (closer, CLOSER, CLOSER_ASK, CLOSER_ASKED, b"Last check".as_slice()),
        (part, PART_C, ASK, ASKED, b"Files in the terminal".as_slice()),
    ] {
        assert_eq!(
            shown.address,
            Address::InboxDetail {
                filter: Filter { project: Some(f::PROJECT), ..Filter::ALL },
                detail: InboxDetail::Need(NeedKey::Task { task: number, at: Some(TaskNeed::Question(message)) }),
            }
        );
        assert_eq!(shown.asker_title.as_deref(), Some(title));
        assert_eq!(shown.asked, Some(at));
        let Some(c::ReadValue::Question(question)) = &shown.card.page else { panic!("reused question card") };
        assert_eq!(question.words.bytes(), b"Leave this part for later?");
    }
}

fn change_row(number: u64, step: Option<w::ChangeStep>, live_delegates: u32) -> c::TaskLine {
    let mut row = line(number, ROOT, b"Change part", Some(1), false, NO_PARTS);
    row.chip.executor = rows::FORGE_CHANGE;
    row.chip.phase = c::Phase::Idle;
    row.chip.details.phase = c::ChipPhase::Active(c::RunStage::Idle);
    row.chip.details.details.live_delegates = live_delegates;
    let bytes = rows::change(step, None).encode(&w::CEILINGS).unwrap();
    row.parts =
        list(&[c::RowPart::Value(jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes })]);
    row
}

fn leaf_address(task: u64) -> Address {
    Address::Tasks { project: f::PROJECT, task: Some(task), view: TasksView::all(), raw: false }
}

fn piece_with_parts(living: &[c::TaskLine], finished: &[c::TaskLine]) -> World {
    let mut world = World::open(ROOT);
    let opened = world.document(root_task(b"goal"));
    let watched = parts_watch(&opened, ROOT);
    deliver(&mut world.root, watched, live(living, false));
    world.value(parts_read(&opened, ROOT, Some(c::PhaseClass::Ended), None), ended(finished, None));
    world
}

#[test]
fn parts_and_timeline_route_by_kind_tracking_and_ordinary_delegates() {
    const AGENT: c::ChipExecutor = c::ChipExecutor::Agent { charter: 3, scope: None };
    const JOB: u64 = 20;
    const PERSON: u64 = 21;
    const ROLE: u64 = 22;
    const PROCEDURE: u64 = 23;
    const OTHER_CONNECTOR: u16 = 7;
    const CHANGE: u64 = 24;
    let cases = [
        (PART_A, AGENT, None, NO_PARTS, false, leaf_address(PART_A)),
        (JOB, c::ChipExecutor::Job { kind: 1 }, None, NO_PARTS, false, leaf_address(JOB)),
        (PERSON, c::ChipExecutor::Party { party: f::PARTY }, None, NO_PARTS, false, leaf_address(PERSON)),
        (ROLE, c::ChipExecutor::Role { project: f::PROJECT, role: 1 }, None, NO_PARTS, false, leaf_address(ROLE)),
        (
            PROCEDURE,
            c::ChipExecutor::Procedure { connector: OTHER_CONNECTOR, kind: 1 },
            None,
            NO_PARTS,
            false,
            Address::Work { task: PROCEDURE },
        ),
        // A displayed change step routes to Work independently of the executor.
        (CHANGE, AGENT, None, NO_PARTS, true, Address::Work { task: CHANGE }),
        (PART_B, AGENT, Some(1), NO_PARTS, false, Address::Work { task: PART_B }),
        (PART_C, AGENT, None, LIVE_COUNTS, false, Address::Work { task: PART_C }),
    ];
    let ended = cases.clone().map(|(number, executor, tracked, delegates, change, _)| {
        let mut row = if change {
            change_row(number, Some(w::ChangeStep::Building), rows::NO_DELEGATES)
        } else {
            let mut row = line(number, ROOT, b"Finished part", tracked, false, delegates);
            row.parts = list(&[c::RowPart::Nothing]);
            row
        };
        row.chip.executor = executor;
        row.tracked = tracked;
        row.chip.title = title(skein_lib::Decimal::of(number).as_bytes());
        row.chip.phase = c::Phase::Done;
        row.chip.details.phase = c::ChipPhase::Ended;
        row.ended_at = Some(LANDED_AT);
        row
    });
    let mut world = World::open(ROOT);
    timeline::read_part_endings(&mut world, &ended, CHANGE);
    let piece = world.piece();
    for (task, _, _, _, _, expected) in cases {
        assert_eq!(joined_part_address(piece, task), expected);
        assert_eq!(timeline_part_address(piece, task), Some(&expected));
    }
}

#[test]
fn a_leafs_change_part_without_a_step_keeps_both_titles_linked_to_tasks() {
    let number = skein_lib::Decimal::of(PART_A);
    let mut row = line(PART_A, ROOT, number.as_bytes(), None, false, NO_PARTS);
    let mut part = rows::change(None, None);
    part.recipe = Some(b"write".as_slice().into());
    let bytes = part.encode(&w::CEILINGS).unwrap();
    row.parts =
        list(&[c::RowPart::Value(jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes })]);
    row.chip.phase = c::Phase::Done;
    row.chip.details.phase = c::ChipPhase::Ended;
    row.ended_at = Some(LANDED_AT);
    let mut world = World::open(ROOT);
    timeline::read_part_endings(&mut world, &[row], PART_A);
    let piece = world.piece();
    assert_eq!(joined_part_address(piece, PART_A), leaf_address(PART_A));
    assert_eq!(timeline_part_address(piece, PART_A), Some(&leaf_address(PART_A)));
}

#[test]
fn a_work_head_needs_whole_ordinary_delegate_facts_to_link_its_run() {
    let mut world = World::open(ROOT);
    let mut agent = root_task(b"goal");
    agent.chip.executor = c::ChipExecutor::Agent { charter: 3, scope: None };
    agent.priority = None;
    let head = agent.chip.clone();
    let opened = world.document(agent);
    let tree =
        watching(&opened, &Watchable::Jig(c::Subject::Tree { task: ROOT, window: f::limits().client.domain.rows }));
    deliver(
        &mut world.root,
        tree,
        c::Delivery::Tree(Box::new(c::Tree {
            root: head,
            rows: list(&[]),
            folded: list(&[]),
            held_below: 0,
            next: None,
        })),
    );
    let watch = parts_watch(&opened, ROOT);
    let read = parts_read(&opened, ROOT, Some(c::PhaseClass::Ended), None);
    let closer = line(CLOSER, ROOT, b"Closer", None, true, NO_PARTS);
    deliver(&mut world.root, watch, live(&[closer], false));
    assert_eq!(world.piece().run_address(), None, "no answer for ended parts yet");
    let after = cursor(1);
    let continued = world.value(read, ended(&[], Some(after.clone())));
    assert_eq!(world.piece().run_address(), None, "an empty prefix is not a leaf");
    let next = parts_read(&continued, ROOT, Some(c::PhaseClass::Ended), Some(&after));
    let refreshed = world.value(next, ended(&[], None));
    let reread = parts_read(&refreshed, ROOT, Some(c::PhaseClass::Ended), None);
    world.value(reread, ended(&[], None));
    assert_eq!(world.piece().run_address(), Some(leaf_address(ROOT)), "the generated closer is not a delegate");
    assert_eq!(world.root.pages().project(), Some(f::PROJECT), "address follows the Work document's project");
    assert!(world.root.pages().task_detail().is_none());

    let child = line(PART_A, ROOT, b"Delegate", None, false, NO_PARTS);
    deliver(&mut world.root, watch, live(core::slice::from_ref(&child), false));
    assert_eq!(world.piece().run_address(), None, "live delegate");
    let c::Delivery::Tasks(mut window) = live(&[], false) else { panic!("parts delivery") };
    window.ended_mark = 1;
    let refreshed = deliver(&mut world.root, watch, c::Delivery::Tasks(window));
    let read = parts_read(&refreshed, ROOT, Some(c::PhaseClass::Ended), None);
    assert_eq!(world.piece().run_address(), None, "wait for the moved ended mark");
    let c::ReadValue::Tasks(mut page) = ended(&[landed(child)], None) else { panic!("ended page") };
    page.ended_mark = 1;
    world.value(read, c::ReadValue::Tasks(page));
    assert_eq!(world.piece().run_address(), None, "retained ended delegate");
}

fn joined_part_address(piece: &Piece, task: u64) -> Address {
    for part in piece.parts() {
        if part.line.chip.task == task {
            return part.address();
        }
    }
    panic!("missing part {task}");
}

fn timeline_part_address(piece: &Piece, task: u64) -> Option<&Address> {
    let number = skein_lib::Decimal::of(task);
    for line in piece.timeline().lines() {
        if let Kind::Ended { part: Some(title), .. } = &line.kind
            && title.title.as_ref() == number.as_bytes()
        {
            return title.address.as_ref();
        }
    }
    None
}

#[test]
fn the_piece_bar_counts_building_changes_as_live() {
    const LANDED: [u64; 4] = [20, 21, 22, 23];
    const BUILDING: [u64; 2] = [24, 25];
    const WAITING: [u64; 4] = [26, 27, 28, 29];
    const SHARES: work::Progress = work::Progress { total: 10, done: 4, live: 2, waiting: 4 };
    let finished = LANDED.map(|task| landed(change_row(task, None, rows::NO_DELEGATES)));
    let building = BUILDING.map(|task| change_row(task, Some(w::ChangeStep::Building), rows::ONE_DELEGATE));
    let waiting = WAITING.map(|task| {
        let mut row = change_row(task, None, rows::NO_DELEGATES);
        row.waits_on = c::WaitsOn::Dependencies { pending: list(&BUILDING), count: 2 };
        row
    });
    let mut living = List::with_capacity(SHARES.total);
    for row in building.into_iter().chain(waiting) {
        living.push(row).unwrap();
    }
    let world = piece_with_parts(living.as_slice(), &finished);
    assert_eq!(world.piece().progress(), Progress { shares: SHARES, landed: SHARES.done });
}

#[test]
fn paused_and_waiting_on_you_parts_count_as_waiting() {
    const SHARES: work::Progress = work::Progress { total: 2, done: 0, live: 0, waiting: 2 };
    const FIRST_ATTEMPT: u64 = 1;
    let mut paused = change_row(PART_A, None, rows::NO_DELEGATES);
    rows::stopped(&mut paused);
    let mut on_you = change_row(PART_B, Some(w::ChangeStep::Building), rows::ONE_DELEGATE);
    on_you.chip.phase = c::Phase::Running;
    on_you.chip.details.phase = c::ChipPhase::Active(c::RunStage::Running { attempt: FIRST_ATTEMPT });
    on_you.waits_on =
        c::WaitsOn::Party { whom: c::Whom::Person(f::PARTY), entries: 1, task: PART_B, kind: c::WaitedFor::Question };
    let world = piece_with_parts(&[paused, on_you], &[]);
    assert_eq!(world.piece().progress().shares, SHARES);
}

#[test]
fn a_persons_close_is_an_ordinary_part_but_the_requesters_cancellation_is_not() {
    let mut world = World::open(ROOT);
    let opened = world.document(root_task(b"milestone"));
    let closed = [
        (PART_A, c::Requester::Person(f::PARTY), false),
        (CANCELLED, c::Requester::Task(ROOT), false),
        (CLOSER, c::Requester::Person(f::PARTY), true),
    ]
    .map(|(number, by, closer)| {
        let mut row = line(number, ROOT, b"Closed", Some(1), closer, NO_PARTS);
        row.chip.phase = c::Phase::Cancelled;
        row.chip.details.phase = c::ChipPhase::Ended;
        row.chip.details.details.ending =
            Some(c::ChipEnding::Cancelled { by, at: LANDED_AT, reason: title(b"Private"), result: None });
        row.ended_at = Some(LANDED_AT);
        row
    });
    world.value(parts_read(&opened, ROOT, Some(c::PhaseClass::Ended), None), ended(&closed, None));
    let [retained] = world.piece().parts() else { panic!("only the part a person closed") };
    assert_eq!(retained.line.chip.task, PART_A);
    assert_eq!(retained.end(), Some(End { state: Ending::Closed, at: Some(LANDED_AT), commit: None }));
    assert_eq!(
        world.piece().progress(),
        Progress { shares: work::Progress { total: 1, done: 0, live: 0, waiting: 0 }, landed: 0 }
    );
}

#[test]
fn a_nested_piece_uses_its_own_project_and_links_leaves_to_tasks() {
    let mut world = World::open(PART_C);
    let mut nested = task(PART_C, c::Requester::Task(PART_A), b"Nested tracked part");
    nested.priority = Some(3);
    nested.recipe = Some(b"terminal".as_slice().into());
    let opened = world.document(nested);
    assert_eq!(
        world.root.pages().project(),
        Some(f::PROJECT),
        "the task's authorized project wins over the previous one"
    );
    assert_eq!(world.piece().details_address(), Address::Task { task: PART_C });
    let mut parent = task(PART_A, c::Requester::Task(ROOT), b"First part");
    f::chat::phase(&mut parent, c::ChipPhase::Ended);
    parent.chip.phase = c::Phase::Done;
    let result = f::chat::result(&parent, c::Ending::Done, None);
    let next = world.value(
        task_read(&opened, PART_A),
        c::ReadValue::Ended(Box::new(c::Ended {
            key: c::ObjectKey::Task(PART_A),
            value: c::EndedValue::Task { document: Box::new(parent), result: Box::new(result) },
            at: Some(LANDED_AT),
            by: None,
        })),
    );
    let mut root = root_task(b"milestone");
    // A work root may have a requester in a different work. Do not follow it.
    root.requester = c::Requester::Task(LEAF);
    let next = world.value(task_read(&next, ROOT), c::ReadValue::Task(Box::new(root)));
    assert!(next.is_empty(), "the trail stops at its work root");
    let [root, parent] = world.piece().trail() else { panic!("two same-work requesters") };
    assert_eq!((root.task, parent.task), (ROOT, PART_A));
    assert_eq!(parent.title.as_ref(), b"First part");
    assert_eq!(root.address(), Address::Work { task: ROOT });
    let leaf = line(LEAF, PART_C, b"Untracked leaf", None, false, NO_PARTS);
    assert!(leaf.delegates_total > 0, "the fixture's old count includes work that is not ordinary");
    let watched = parts_watch(&opened, PART_C);
    deliver(&mut world.root, watched, live(&[leaf], false));
    assert_eq!(world.piece().parts()[0].address(), leaf_address(LEAF));

    let pending = note_read(&opened, PART_C);
    let out = go(&mut world.root, Address::Inbox { filter: Filter::ALL });
    assert!(closed(&out, watched));
    let opened = go(&mut world.root, Address::Work { task: ROOT });
    let fresh = watching(&opened, &Watchable::Jig(c::Subject::Task { task: ROOT }));
    assert_ne!(fresh, world.watch);
    let shown = crate::shown(&world.root);
    world.value(pending, report(PART_C, b"report: Abandoned reply"));
    assert_eq!(crate::shown(&world.root), shown);
    assert_eq!(world.piece().number(), ROOT);
    assert!(world.piece().headline().is_none());
}

fn closed(out: &Queue<Request>, wanted: Token) -> bool {
    for request in out {
        if let Some(Down::Close { watch }) = down(request)
            && *watch == wanted
        {
            return true;
        }
    }
    false
}

fn report(task: u64, description: &[u8]) -> c::ReadValue {
    c::ReadValue::Notes(Box::new(c::NotePage {
        cut: false,
        before: None,
        after: None,
        rows: list(&[c::Note {
            number: 1,
            revision: c::Revision { value: 1 },
            scope: c::NoteScope::Task { project: f::PROJECT, task },
            description: title(description),
            body: title(b"Body must stay off Work"),
            writer: c::NoteAuthor::Task { task, attempt: 1 },
            tasks: List::with_capacity(0),
            acts: List::with_capacity(0),
            changed: Some(LANDED_AT),
            cut: false,
        }]),
    }))
}
fn way_panel() -> Box<[u8]> {
    wire::ways_panel(&w::WaysPanel {
        project: f::PROJECT,
        own: w::BranchPath {
            gathered: None,
            repository: Some(b"owner/repo".as_slice().into()),
            branch: b"main".as_slice().into(),
            stops: List::with_capacity(0),
        },
        rules: w::PathRules { rows: List::with_capacity(0), note: Box::default() },
        may_change: false,
        files: List::with_capacity(0),
        offered: list(&[w::WayRow {
            name: CUSTOM.into(),
            headline: b"Changes checked by area".as_slice().into(),
            line: Some(b"Find its reviewers".as_slice().into()),
            exit: None,
            takes: List::with_capacity(0),
            path: None,
            faults: List::with_capacity(0),
        }]),
        gallery: List::with_capacity(0),
        writing: None,
        own_ways: true,
        written_default: None,
        classes: None,
        stock: None,
    })
}

#[test]
fn a_custom_piece_refreshes_on_activity_and_keeps_its_known_sets_on_refusal() {
    let mut world = World::open(ROOT);
    let mut task = root_task(CUSTOM);
    task.result_contract = c::TaskContractDocument::Change { connector: f::FORGE, kind: 1, words: 128 };
    task.chip.executor = c::ChipExecutor::Procedure { connector: f::FORGE, kind: 1 };
    let opened = world.document(task.clone());
    let watch = parts_watch(&opened, ROOT);
    let ways = crate::pages::project_ways::watch(f::PROJECT, &f::limits().forge).unwrap();
    let ways = watching(&opened, &ways);
    world.family(ways, way_panel());
    world.value(
        note_read(&opened, ROOT),
        c::ReadValue::Notes(Box::new(c::NotePage {
            cut: false,
            rows: List::with_capacity(0),
            before: None,
            after: None,
        })),
    );
    assert_eq!(world.piece().state(), Some(State::Live(goals::State::Running)));
    assert!(world.piece().headline().is_none());
    assert_eq!(world.piece().way().unwrap().headline.as_ref(), b"Changes checked by area");
    assert_eq!(world.piece().ways().len(), 1);
    let a = line(PART_A, ROOT, b"A check", None, false, NO_PARTS);
    let b = line(PART_B, ROOT, b"Another check", None, false, NO_PARTS);
    let out = deliver(&mut world.root, watch, live(core::slice::from_ref(&a), true));
    let more = cursor(3);
    let out = world.value(
        parts_read(&out, ROOT, None, None),
        c::ReadValue::Tasks(Box::new(c::TaskPage {
            live: list(&[a]),
            live_after: Some(more.clone()),
            ended_mark: 0,
            ended: c::EndedGroup::None,
        })),
    );
    world.value(
        parts_read(&out, ROOT, None, Some(&more)),
        c::ReadValue::Tasks(Box::new(c::TaskPage {
            live: list(&[b]),
            live_after: None,
            ended_mark: 0,
            ended: c::EndedGroup::None,
        })),
    );
    world.value(parts_read(&opened, ROOT, Some(c::PhaseClass::Ended), None), ended(&[], None));
    world.value(needs_read(&opened, ROOT, None), needs(&[], None));
    assert_eq!(world.piece().parts().len(), 2);
    task.last_activity = ASKED;
    let refresh = world.document(task);
    world.value(note_read(&refresh, ROOT), report(ROOT, b"report: Checks are ready\nHidden"));
    world.reply(parts_read(&refresh, ROOT, None, None), c::ReadResult::None(c::ReadNone::Busy));
    world.reply(parts_read(&refresh, ROOT, Some(c::PhaseClass::Ended), None), c::ReadResult::None(c::ReadNone::Busy));
    assert_eq!(world.piece().parts().len(), 2, "no answer must not replace the known set");
    assert_eq!(world.piece().headline(), Some(b"Checks are ready".as_slice()));
}

#[test]
fn an_ended_piece_keeps_a_validated_landing_but_no_offers() {
    for (words, expected) in [(MERGE, Some(*b"235bded")), (b"235bded not an id".as_slice(), None)] {
        let mut world = World::open(ROOT);
        let mut task = root_task(b"land");
        task.acts = f::acts::offered(c::ActKind::Message, c::Admission::Allowed);
        f::chat::phase(&mut task, c::ChipPhase::Ended);
        task.chip.phase = c::Phase::Done;
        let ending = landing(words);
        let result = f::chat::result(&task, c::Ending::Task(Box::new(ending.clone())), None);
        task.result = Some(c::TaskResult::Ending(Box::new(ending)));
        let out = up(&mut world.root, Up::WatchEnded { watch: world.watch, end: c::WatchEnd::SubjectEnded });
        world.value(
            task_read(&out, ROOT),
            c::ReadValue::Ended(Box::new(c::Ended {
                key: c::ObjectKey::Task(ROOT),
                value: c::EndedValue::Task { document: Box::new(task), result: Box::new(result) },
                at: Some(LANDED_AT),
                by: None,
            })),
        );
        assert_eq!(world.piece().state(), Some(State::Ended(Ending::Landed)));
        assert_eq!(world.piece().end(), Some(End { state: Ending::Landed, at: Some(LANDED_AT), commit: expected }));
        let offer = world.piece().offers(world.root.pages().me(world.root.client()));
        assert_eq!((offer.control, offer.message, offer.close), (None, false, false));
        world.act(Act::MessageWords { words: b"Do not send".as_slice().into() });
        assert!(saved(&world.act(Act::Send)).is_none());
    }
}

fn saved(out: &Queue<Request>) -> Option<&c::Ask> {
    for request in out {
        if let Request::Unlinked { request: UnlinkedRequest::Down { down: Down::Save { record } } } = request
            && let jig_client::Ask::Jig(ask) = &record.request.request
        {
            return Some(ask);
        }
    }
    None
}

#[test]
fn piece_acts_follow_the_offered_identity_and_close_confirmation() {
    let mut world = World::open(ROOT);
    let mut task = root_task(CUSTOM);
    task.acts = list(&[
        c::Offered { act: c::ActKind::Stop, admission: c::Admission::Allowed, effect: None },
        c::Offered { act: c::ActKind::Cancel, admission: c::Admission::Allowed, effect: None },
        c::Offered { act: c::ActKind::Message, admission: c::Admission::Allowed, effect: None },
    ]);
    world.document(task.clone());
    let offered = world.piece().offers(world.root.pages().me(world.root.client()));
    assert_eq!(offered.control, Some(Control::Pause));
    assert!(offered.close && offered.message);
    assert!(saved(&world.act(Act::Resume)).is_none(), "release needs a matching offered hold");
    let out = world.act(Act::Pause);
    assert_eq!(
        saved(&out),
        Some(&c::Ask::Stop { project: f::PROJECT, task: ROOT, reason: f::acts::text(b"Paused from the web") })
    );
    assert!(saved(&world.act(Act::Pause)).is_none(), "one pending Pause");
    world.act(Act::MessageWords { words: b"Ask for a smaller plan".as_slice().into() });
    assert_eq!(world.piece().words(), b"Ask for a smaller plan");
    let out = world.act(Act::Send);
    assert_eq!(
        saved(&out),
        Some(&c::Ask::Message { project: f::PROJECT, task: ROOT, words: f::acts::text(b"Ask for a smaller plan") })
    );
    assert_eq!(world.piece().words(), b"");
    assert_eq!(world.piece().composer_focus(), 1);

    let paused = f::chat::paused_task();
    task.chip = paused.chip;
    task.acts = paused.acts;
    world.document(task.clone());
    assert_eq!(world.piece().offers(world.root.pages().me(world.root.client())).control, Some(Control::Resume));
    let out = world.act(Act::Resume);
    assert_eq!(
        saved(&out),
        Some(&c::Ask::Release { project: f::PROJECT, task: ROOT, revision: c::Revision { value: 17 }, again: None })
    );
    assert!(saved(&world.act(Act::Close)).is_none());
    assert!(world.root.pages().confirmation().is_none(), "Cancel is not offered on this document");

    task.acts = f::acts::offered(c::ActKind::Cancel, c::Admission::Allowed);
    world.document(task);
    assert!(saved(&world.act(Act::Close)).is_none(), "Close opens a sheet, not a request");
    assert_eq!(world.root.pages().confirmation().unwrap().object, c::ObjectKey::Task(ROOT));
    let out = world.act(Act::Confirm);
    assert_eq!(
        saved(&out),
        Some(&c::Ask::Cancel {
            project: f::PROJECT,
            task: ROOT,
            grace: None,
            reason: f::acts::text(b"Closed from its page")
        })
    );
    assert!(saved(&world.act(Act::Confirm)).is_none());
}
