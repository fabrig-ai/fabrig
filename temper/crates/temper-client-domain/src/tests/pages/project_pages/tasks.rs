//! The project-page world drives the unlinked client and supplies only its peer's facts.
use super::{OTHER, fixtures, two_projects};
use crate::{
    Action, Address, Domain, Event, Place, Request, WorkFilter,
    address::{TasksOrder, TasksView},
    pages::{
        Act,
        task_detail::State as DetailState,
        tasks::{Phase, RowsState},
    },
};
use jig_client::{Down, Readable, Readout, UnlinkedRequest, Up, Watchable, contract as c};
use skein_lib::{Duration, List, Queue, Time, Token, Wall};

const PROJECT: u32 = fixtures::PROJECT;
const PACE: u64 = 2_000_000_000;
// The watch can be cut earlier by the peer than this receiving bound.
const ROWS: u32 = 16;

fn picked_task_address(task: Option<u64>) -> Address {
    let view = TasksView {
        kinds: Box::new([b"job".as_slice().into()]),
        states: Box::new([Phase::Queued, Phase::Closing]),
        order: TasksOrder::Recent,
    };
    Address::Tasks { project: PROJECT, task, view, raw: false }
}

struct World {
    root: Domain,
    limits: crate::Limits,
    now: u64,
}

impl World {
    fn new() -> Self {
        let mut limits = fixtures::limits();
        limits.client.domain.rows = ROWS;
        let mut root = crate::unlinked(&limits, fixtures::SEED);
        let me = fixtures::start(&mut root, List::uncapped());
        let mut world = Self { root, limits, now: 0 };
        world.deliver(me, c::Delivery::Me(Box::new(two_projects())));
        world
    }

    fn step(&mut self, event: Event) -> Queue<Request> {
        let mut env = fixtures::env(&self.limits);
        env.now = Time::from_nanos(self.now);
        env.wall = Wall::from_nanos(100_000_000_000);
        let mut out = Queue::uncapped();
        crate::step(&mut self.root, &env, event, &mut out);
        out
    }

    fn fire(&mut self, now: u64) -> Queue<Request> {
        self.now = now;
        let mut env = fixtures::env(&self.limits);
        env.now = Time::from_nanos(now);
        let mut out = Queue::uncapped();
        crate::fire(&mut self.root, &env, &mut out);
        out
    }

    fn up(&mut self, up: Up) -> Queue<Request> {
        self.step(Event::Client { event: jig_client::Event::Up { up } })
    }

    fn deliver(&mut self, watch: Token, value: c::Delivery) -> Queue<Request> {
        self.up(Up::Watched { watch, event: c::WatchEvent::Delivered(value) })
    }

    fn go(&mut self, address: Address) -> Queue<Request> {
        self.step(Event::Went { place: Place::Address(address) })
    }

    fn open(&mut self, project: u32) -> (Token, Token) {
        self.open_at(project, Address::Tasks { project, task: None, view: TasksView::all(), raw: false })
    }

    fn open_at(&mut self, project: u32, address: Address) -> (Token, Token) {
        let out = self.go(address.clone());
        assert_eq!(self.root.pages().address(), &address);
        let mut summary = None;
        let mut list = None;
        for request in &out {
            if let Some(Down::Open { watch, subject: Watchable::Jig(subject), .. }) = down(request) {
                if let c::Subject::Summary { project: p } = subject {
                    assert_eq!(*p, project);
                    assert_eq!(summary.replace(*watch), None);
                }
                if let c::Subject::Tasks { query, .. } = subject
                    && query.label.is_none()
                {
                    assert_eq!(query.project, Some(project));
                    assert_eq!(query.order, c::QueryOrder::Number);
                    assert_eq!(query.phase, None);
                    assert!(
                        query.label.is_none() && query.requester.is_none() && query.parts.is_empty(),
                        "not Work's reads"
                    );
                    assert_eq!(list.replace(*watch), None);
                }
            }
        }
        assert!(reads(&out).is_empty(), "opening does not page before a cut");
        (summary.expect("summary watch"), list.expect("live list watch"))
    }

    fn list(&self) -> &crate::pages::tasks::Tasks {
        self.root.pages().tasks().expect("Tasks page")
    }

    fn window(&mut self, watch: Token, rows: List<c::TaskLine>, more: bool) -> Queue<Request> {
        self.deliver(watch, c::Delivery::Tasks(Box::new(c::Tasks { live_tail: None, rows, more, ended_mark: 0 })))
    }

    fn answer(&mut self, read: Token, answer: c::ReadResult) -> Queue<Request> {
        self.up(Up::ReadDone { read, result: Readout::Jig(answer) })
    }

    fn empty_activity(&mut self, read: Token) {
        self.answer(
            read,
            c::ReadResult::Value(c::ReadValue::Activity(Box::new(c::ActivityPage {
                rows: List::uncapped(),
                before: None,
                after: None,
                cut: false,
            }))),
        );
    }

    fn page(&mut self, read: Token, live: List<c::TaskLine>, live_after: Option<c::Cursor>) -> Queue<Request> {
        self.answer(
            read,
            c::ReadResult::Value(c::ReadValue::Tasks(Box::new(c::TaskPage {
                live,
                live_after,
                ended_mark: 0,
                ended: c::EndedGroup::None,
            }))),
        )
    }

    fn remaining_phases(&mut self, project: u32, mut out: Queue<Request>) {
        for phase in [c::PhaseClass::Waiting, c::PhaseClass::Held, c::PhaseClass::Closing] {
            let read = one_read(&out, project, phase, None);
            out = self.page(read, List::uncapped(), None);
        }
        assert!(reads(&out).is_empty(), "traversal ended after the last live phase");
    }
}

fn down(request: &Request) -> Option<&Down> {
    if let Request::Unlinked { request: UnlinkedRequest::Down { down } } = request { Some(down) } else { None }
}

fn reads(out: &Queue<Request>) -> List<(Token, c::TaskQuery, Option<c::Cursor>)> {
    let mut reads = List::uncapped();
    for request in out {
        if let Some(Down::Read { read, what: Readable::Jig(c::Read::Tasks { query, live, ended }) }) = down(request)
            && query.phase.is_some()
            && query.phase != Some(c::PhaseClass::Ended)
        {
            assert_eq!(ended, &None, "no ended cursor in census reads");
            reads.push((*read, query.clone(), live.clone())).expect("fixture reads fit");
        }
    }
    reads
}

fn one_read(out: &Queue<Request>, project: u32, phase: c::PhaseClass, cursor: Option<&c::Cursor>) -> Token {
    let reads = reads(out);
    assert_eq!(reads.len(), 1, "one live read in flight");
    let (read, query, live) = reads.get(0).expect("one live read");
    assert_eq!(query.project, Some(project));
    assert_eq!(query.phase, Some(phase));
    assert_eq!(query.order, c::QueryOrder::Number);
    assert_eq!(live.as_ref(), cursor, "forward the opaque live cursor unchanged");
    *read
}

fn line(project: u32, task: u64) -> c::TaskLine {
    let mut row = super::super::chats::chat_line();
    row.project = project;
    row.chip.task = task;
    row.chip.details.details.project = project;
    row.chip.details.details.phase_since = Wall::from_nanos(60_000_000_000);
    row.chip.phase = c::Phase::Due;
    row.chip.details.phase = c::ChipPhase::Active(c::RunStage::Due);
    row.label = 0;
    row
}

fn rows(project: u32, numbers: core::ops::Range<u64>) -> List<c::TaskLine> {
    let mut lines = List::uncapped();
    for number in numbers {
        lines.push(line(project, number)).unwrap();
    }
    lines
}

fn assert_rows(world: &World, numbers: core::ops::Range<u64>) {
    let rows = world.list().rows().expect("usable list");
    let mut wanted = numbers.clone();
    for row in rows {
        assert_eq!(Some(row.chip.task), wanted.next(), "census rows in number order: {numbers:?}");
    }
    assert_eq!(wanted.next(), None, "no missing census rows from {numbers:?}");
}

fn cursor(bytes: &[u8]) -> c::Cursor {
    c::Cursor::new(bytes.into(), 16).unwrap()
}

fn summary(queued: u32) -> c::Delivery {
    c::Delivery::Summary(c::ProjectSummary {
        names: List::uncapped(),
        queued,
        idle: 0,
        waiting: 0,
        closing: 0,
        paused: 0,
        stuck: 0,
    })
}

#[test]
fn cut_tasks_census_follows_each_cursor_and_folds_updates_into_the_next_start() {
    let mut f = World::new();
    let (counts, watch) = f.open(PROJECT);
    f.deliver(counts, summary(12));
    let out = f.window(watch, rows(PROJECT, 1..9), true);
    let head = one_read(&out, PROJECT, c::PhaseClass::Working, None);
    let first = cursor(b"first");
    let second = cursor(b"second");
    let out = f.page(head, rows(PROJECT, 1..7), Some(first.clone()));
    let middle = one_read(&out, PROJECT, c::PhaseClass::Working, Some(&first));
    f.now = 700_000_000;
    assert!(reads(&f.deliver(counts, summary(13))).is_empty());
    assert!(reads(&f.window(watch, rows(PROJECT, 2..10), true)).is_empty());
    let out = f.page(middle, rows(PROJECT, 7..11), Some(second.clone()));
    let last = one_read(&out, PROJECT, c::PhaseClass::Working, Some(&second));
    let out = f.page(last, rows(PROJECT, 11..13), None);
    f.remaining_phases(PROJECT, out);
    assert_rows(&f, 1..13);
    assert_eq!(f.list().summary().unwrap().queued, 13, "counts are not inferred from the rows");
    assert_eq!(f.list().rows_state(), RowsState::CatchingUp);
    assert_eq!(crate::next_deadline(&f.root), Some(Time::from_nanos(PACE)));
    assert!(reads(&f.fire(PACE - 1)).is_empty());
    let restart = one_read(&f.fire(PACE), PROJECT, c::PhaseClass::Working, None);
    let out = f.page(restart, rows(PROJECT, 2..15), None);
    f.remaining_phases(PROJECT, out);
    assert_rows(&f, 2..15);
    assert_eq!(f.list().rows_state(), RowsState::Current);
    assert!(reads(&f.fire(2 * PACE)).is_empty(), "the two changed deliveries scheduled only one traversal");
}

#[test]
fn whole_tasks_window_keeps_phase_clock_and_watches_across_view_and_detail_addresses() {
    let mut f = World::new();
    for address in [Address::Home { project: PROJECT }, Address::Work { project: PROJECT, filter: WorkFilter::All }] {
        let out = f.go(address);
        assert!(reads(&out).is_empty(), "Home and Work have no live-phase census reads");
        assert!(f.root.pages().tasks().is_none());
    }
    let (counts, watch) = f.open_at(PROJECT, picked_task_address(None));
    let mut all = rows(PROJECT, 1..3);
    let mut procedure = line(PROJECT, 3);
    procedure.chip.executor = c::ChipExecutor::Procedure { connector: 1, kind: 2 };
    all.push(procedure).unwrap();
    assert!(reads(&f.window(watch, all, false)).is_empty());
    assert!(reads(&f.deliver(counts, summary(2))).is_empty());
    assert_rows(&f, 1..3);
    assert_eq!(f.list().rows_state(), RowsState::Current);
    let clock = f.list().row_clock(1).unwrap();
    let first = f.list().rows().unwrap().first().unwrap();
    assert_eq!(clock.age(first.chip.details.details.phase_since, Time::ZERO), Duration::from_secs(40));
    assert_eq!(
        clock.age(first.chip.details.details.phase_since, Time::from_nanos(60_000_000_000)),
        Duration::from_secs(100)
    );
    let picked = picked_task_address(None);
    let unpicked = Address::Tasks { project: PROJECT, task: None, view: TasksView::all(), raw: false };
    let out = f.step(Event::Act { action: Action::Pages(Act::Go { address: unpicked.clone() }) });
    let mut shown = None;
    for request in &out {
        if let Request::Show { address, replace } = request {
            assert_eq!(shown.replace((address, *replace)), None);
        }
        assert!(down(request).is_none());
    }
    assert_eq!(shown, Some((&unpicked, false)));
    assert_eq!(f.root.pages().address(), &picked);
    for (address, returned) in [(unpicked, false), (picked_task_address(Some(19)), false), (picked, true)] {
        let place = Place::Address(address.clone());
        let out = f.step(if returned { Event::Returned { place } } else { Event::Went { place } });
        assert_eq!(f.root.pages().address(), &address);
        assert!(reads(&out).is_empty());
        for request in &out {
            if let Some(Down::Open { subject: Watchable::Jig(subject), .. }) = down(request) {
                assert_ne!(subject, &c::Subject::Summary { project: PROJECT }, "do not reopen the summary watch");
                if let c::Subject::Tasks { query, .. } = subject {
                    assert!(query.label.is_some(), "do not reopen the census watch on the same page");
                }
            }
            if let Some(Down::Close { watch: closed }) = down(request) {
                assert!(*closed != watch && *closed != counts, "the same page keeps its watches");
            }
        }
        assert_rows(&f, 1..3);
    }
}

fn document_watch(out: &Queue<Request>, number: u64) -> Token {
    for request in out {
        if let Some(Down::Open { watch, subject: Watchable::Jig(c::Subject::Task { task }), .. }) = down(request)
            && *task == number
        {
            return *watch;
        }
    }
    panic!("selected document watch");
}

fn selection_read(out: &Queue<Request>, wanted: &c::Read) -> Token {
    for request in out {
        if let Some(Down::Read { read, what: Readable::Jig(what) }) = down(request)
            && what == wanted
        {
            return *read;
        }
    }
    panic!("selected read in flight");
}

fn document(project: u32, number: u64) -> c::Task {
    let mut task = fixtures::chat::task();
    let row = line(project, number);
    task.project = project;
    task.chip = row.chip;
    task.requester = c::Requester::Person(7);
    task.result = None;
    task
}

#[test]
fn changing_tasks_detail_discards_the_old_selection_reads() {
    const FIRST: u64 = 19;
    const NEXT: u64 = 20;
    const REQUESTER: u64 = 21;
    let mut w = World::new();
    let first = document_watch(&w.go(picked_task_address(Some(FIRST))), FIRST);
    let mut task = document(PROJECT, FIRST);
    task.requester = c::Requester::Task(REQUESTER);
    let out = w.deliver(first, c::Delivery::Task(Box::new(task)));
    let activity = selection_read(&out, &c::Read::Activity { task: FIRST, before: None, thinking: true });
    let reference = selection_read(&out, &c::Read::Task { task: REQUESTER });
    let address = picked_task_address(Some(NEXT));
    let out = w.go(address.clone());
    let next = document_watch(&out, NEXT);
    assert_ne!(next, first);
    let mut closed = false;
    for request in &out {
        if let Some(Down::Close { watch }) = down(request) {
            closed |= *watch == first;
        }
    }
    assert!(closed, "cancel the old document watch");
    w.empty_activity(activity);
    w.answer(reference, c::ReadResult::Value(c::ReadValue::Task(Box::new(document(PROJECT, REQUESTER)))));
    assert!(w.list().related_task(REQUESTER).is_none());
    assert_eq!(w.root.pages().address(), &address);
    let detail = w.root.pages().task_detail().unwrap();
    assert_eq!(detail.state(), DetailState::Pending);
    assert!(detail.thread().is_none());
}

#[test]
fn replacing_tasks_mode_keeps_the_census_and_activity_read() {
    const SELECTED: u64 = 19;
    let compact = picked_task_address(Some(SELECTED));
    let mut raw = compact.clone();
    let Address::Tasks { raw: mode, .. } = &mut raw else { panic!("a Tasks detail") };
    *mode = true;
    let mut w = World::new();
    let watch = document_watch(&w.go(compact.clone()), SELECTED);
    let mut task = document(PROJECT, SELECTED);
    task.activity = 0;
    let out = w.deliver(watch, c::Delivery::Task(Box::new(task)));
    let activity = selection_read(&out, &c::Read::Activity { task: SELECTED, before: None, thinking: true });
    for (from, to) in [(&compact, &raw), (&raw, &compact)] {
        let out = w.step(Event::Act { action: Action::Pages(Act::TasksRaw) });
        let mut shown = None;
        for request in &out {
            if let Request::Show { address, replace } = request {
                assert_eq!(shown.replace((address, *replace)), None);
            }
            assert!(down(request).is_none());
        }
        assert_eq!(shown, Some((to, true)));
        assert_eq!(w.root.pages().address(), from, "carry the replacement through navigation");
        let out = w.go(to.clone());
        assert_eq!(w.root.pages().address(), to);
        for request in &out {
            assert!(down(request).is_none(), "no watches or reads change on navigation");
        }
    }
    w.empty_activity(activity);
    let detail = w.root.pages().task_detail().expect("kept selection");
    let thread = detail.thread().expect("kept activity thread");
    assert!(thread.reading.is_none(), "the original activity reply settled the held thread");
}

#[test]
fn tasks_detail_refuses_another_projects_document() {
    const SELECTED: u64 = 19;
    let mut w = World::new();
    let watch = document_watch(&w.go(picked_task_address(Some(SELECTED))), SELECTED);
    let out = w.deliver(watch, c::Delivery::Task(Box::new(document(OTHER, SELECTED))));
    for request in &out {
        if let Some(Down::Read { .. }) = down(request) {
            panic!("a foreign document starts no reads");
        }
    }
    let detail = w.root.pages().task_detail().unwrap();
    assert_eq!(detail.state(), DetailState::Unavailable(crate::pages::task::ReadEnd::NotAllowed));
    assert!(detail.task().is_none());
    assert!(detail.thread().is_none());
}

#[test]
fn invalidated_live_cursor_keeps_the_old_list_and_restarts_at_the_paced_head() {
    let mut f = World::new();
    let (_, watch) = f.open(PROJECT);
    let head = one_read(&f.window(watch, rows(PROJECT, 1..3), true), PROJECT, c::PhaseClass::Working, None);
    let after = cursor(b"invalidated");
    let out = f.page(head, rows(PROJECT, 1..8), Some(after.clone()));
    let continuation = one_read(&out, PROJECT, c::PhaseClass::Working, Some(&after));
    assert!(reads(&f.answer(continuation, c::ReadResult::None(c::ReadNone::Unknown))).is_empty());
    assert_rows(&f, 1..3);
    assert_eq!(f.list().rows_state(), RowsState::Unavailable);
    assert!(reads(&f.fire(PACE - 1)).is_empty());
    let head = one_read(&f.fire(PACE), PROJECT, c::PhaseClass::Working, None);
    let out = f.page(head, rows(PROJECT, 2..9), None);
    f.remaining_phases(PROJECT, out);
    assert_rows(&f, 2..9);
    assert_eq!(f.list().rows_state(), RowsState::Current);
}

#[test]
fn changing_tasks_project_releases_old_watches_and_ignores_the_late_page() {
    let mut f = World::new();
    let (counts, watch) = f.open(PROJECT);
    f.deliver(counts, summary(2));
    let old = one_read(&f.window(watch, rows(PROJECT, 1..3), true), PROJECT, c::PhaseClass::Working, None);
    f.go(picked_task_address(Some(19)));
    let out = f.step(Event::Act { action: Action::Pages(Act::Project { project: OTHER }) });
    let mut shown = None;
    for request in &out {
        if let Request::Show { address, .. } = request {
            shown = Some(address);
        }
    }
    let address = Address::Tasks { project: OTHER, task: None, view: TasksView::all(), raw: false };
    assert_eq!(shown, Some(&address));
    let out = f.go(address.clone());
    assert_eq!(f.root.pages().address(), &address);
    let mut released = 0_u32;
    let mut next = None;
    for request in &out {
        if let Some(Down::Close { watch: closed }) = down(request)
            && (*closed == counts || *closed == watch)
        {
            released = released.checked_add(1).unwrap();
        }
        if let Some(Down::Open { watch, subject: Watchable::Jig(c::Subject::Tasks { query, .. }), .. }) = down(request)
            && query.label.is_none()
        {
            next = Some(*watch);
        }
    }
    assert_eq!(released, 2);
    let next = next.unwrap();
    assert_ne!(next, watch);
    let out = f.page(old, rows(PROJECT, 1..9), Some(cursor(b"old")));
    assert!(reads(&out).is_empty(), "no continuation for a departed handle");
    assert!(f.list().rows().is_none());
    f.window(next, rows(OTHER, 40..41), false);
    assert_rows(&f, 40..41);
}

fn recipes(name: &[u8]) -> c::WorkRecipes {
    c::WorkRecipes {
        name: name.into(),
        shown: name.into(),
        source: b".temper/work.toml".as_slice().into(),
        revision: 1,
    }
}

fn way_line(number: u64, name: &[u8]) -> c::TaskLine {
    let mut row = line(PROJECT, number);
    row.chip.title = fixtures::chat::document_text(name);
    row.flags.conversation = false;
    row.work = number;
    row.recipes = Some(recipes(name));
    row
}

#[test]
fn tasks_in_uses_the_census_way_past_a_child_change() {
    const WAY: u64 = 40;
    const CHANGE: u64 = 41;
    const WORKER: u64 = 42;
    let mut f = World::new();
    let (_, watch) = f.open(PROJECT);
    let way = way_line(WAY, b"Release audit");
    let expected = way.chip.clone();
    let mut change = line(PROJECT, CHANGE);
    change.chip.executor = c::ChipExecutor::Procedure { connector: temper_client_protocol_wire::FORGE, kind: 2 };
    change.flags.conversation = false;
    change.work = WAY;
    change.requester = c::Requester::Task(WAY);
    let mut worker = line(PROJECT, WORKER);
    worker.work = WAY;
    worker.requester = c::Requester::Task(CHANGE);
    let out = f.window(watch, List::from_boxed(Box::new([way, change, worker])), false);
    for request in &out {
        if let Some(Down::Read { what: Readable::Jig(c::Read::Task { task }), .. }) = down(request) {
            panic!("census requester {task} does not need a keyed read");
        }
    }
    assert_eq!(f.list().in_piece(WORKER), Some(&expected));
}

#[test]
fn tasks_in_uses_the_nearest_separately_started_way() {
    const OUTER: u64 = 40;
    const INNER: u64 = 41;
    const WORKER: u64 = 42;
    let mut f = World::new();
    let (_, watch) = f.open(PROJECT);
    let outer = way_line(OUTER, b"Release audit");
    let mut inner = way_line(INNER, b"Check dependencies");
    inner.requester = c::Requester::Task(OUTER);
    let expected = inner.chip.clone();
    let mut worker = line(PROJECT, WORKER);
    worker.requester = c::Requester::Task(INNER);
    f.window(watch, List::from_boxed(Box::new([outer, inner, worker])), false);
    assert_eq!(f.list().in_piece(WORKER), Some(&expected));
    assert!(f.list().in_piece(INNER).is_none(), "a piece itself has no In, even with an enclosing way");
}

#[test]
fn tasks_in_skips_a_keyed_conversation_with_recipes() {
    const WAY: u64 = 40;
    const CHAT: u64 = 41;
    const WORKER: u64 = 42;
    let mut f = World::new();
    let (_, watch) = f.open(PROJECT);
    let way = way_line(WAY, b"Release audit");
    let expected = way.chip.clone();
    let mut worker = line(PROJECT, WORKER);
    worker.requester = c::Requester::Task(CHAT);
    let out = f.window(watch, List::from_boxed(Box::new([way, worker])), false);
    let read = selection_read(&out, &c::Read::Task { task: CHAT });
    assert!(f.list().in_piece(WORKER).is_none(), "the chain cannot pass an unread requester");
    let mut chat = document(PROJECT, CHAT);
    chat.requester = c::Requester::Task(WAY);
    chat.flags.conversation = true;
    chat.work = CHAT;
    chat.recipes = Some(recipes(b"conversation recipe"));
    f.answer(read, c::ReadResult::Value(c::ReadValue::Task(Box::new(chat))));
    assert_eq!(f.list().in_piece(WORKER), Some(&expected));
}

#[test]
fn tasks_reuses_shared_references_and_keeps_census_usable_while_names_load() {
    use crate::pages::tasks::{dependency, question_number};
    const REQUESTER: u64 = 44;
    const QUESTION: u64 = 71;
    let mut f = World::new();
    let (_, watch) = f.open(PROJECT);
    let mut waiting = line(PROJECT, 1);
    waiting.requester = c::Requester::Task(REQUESTER);
    waiting.chip.phase = c::Phase::Waiting;
    waiting.chip.details.phase =
        c::ChipPhase::Waiting { dependencies: List::from_boxed(Box::new([2])), more: false, holds: false };
    assert_eq!(dependency(&waiting), Some(2));
    let mut idle = line(PROJECT, 2);
    idle.requester = c::Requester::Task(REQUESTER);
    idle.chip.phase = c::Phase::Idle;
    idle.chip.details.phase = c::ChipPhase::Active(c::RunStage::Idle);
    idle.waits_on = c::WaitsOn::Question { number: QUESTION };
    assert_eq!(question_number(&idle), Some(QUESTION));
    let question_chip = idle.chip.clone();
    let out = f.window(watch, List::from_boxed(Box::new([waiting, idle])), false);
    assert_eq!(f.list().rows_state(), RowsState::Current);
    assert_rows(&f, 1..3);
    assert_eq!(f.list().related_task(2), Some(&question_chip));
    let mut task_read = None;
    let mut question_read = None;
    for request in &out {
        if let Some(Down::Read { read, what: Readable::Jig(c::Read::Task { task }) }) = down(request) {
            assert_eq!(*task, REQUESTER, "the dependency is already in the list");
            assert_eq!(task_read.replace(*read), None, "rows share one request by key");
        }
        if let Some(Down::Read { read, what: Readable::Jig(c::Read::Question { task, message }) }) = down(request) {
            assert_eq!((*task, *message), (2, QUESTION));
            assert_eq!(question_read.replace(*read), None);
        }
    }
    let mut owner = document(PROJECT, REQUESTER);
    owner.work = REQUESTER;
    owner.flags.conversation = false;
    owner.recipes = Some(recipes(b"Release audit"));
    let expected = owner.chip.clone();
    f.answer(task_read.expect("missing requester read"), c::ReadResult::Value(c::ReadValue::Task(Box::new(owner))));
    for row in [1, 2] {
        assert_eq!(f.list().in_piece(row), Some(&expected));
    }
    let words = question_chip.title.clone();
    f.answer(
        question_read.expect("idle question read"),
        c::ReadResult::Value(c::ReadValue::Question(Box::new(c::Question {
            task: question_chip,
            message: QUESTION,
            words: words.clone(),
            from: None,
            since: Wall::EPOCH,
            acts: List::uncapped(),
            ending: None,
        }))),
    );
    assert_eq!(f.list().question(2, QUESTION), Some(&words));
}

#[test]
fn tasks_a_core_hold_is_stuck_even_when_its_chip_carries_a_placed_hold() {
    use crate::pages::tasks::phase;
    use jig_domain_contract::summary::Phase;
    let mut chip = fixtures::chat::paused_task().chip;
    assert!(chip.details.details.hold.as_ref().unwrap().placed.is_some(), "fixture includes a placed hold");
    assert_eq!(phase(&chip), Some(Phase::Stuck), "the exact chip phase supplies the effective cause");
    chip.details.phase = c::ChipPhase::Held { reason: c::HoldCategory::Placed { hold: 1 }, revision: 17 };
    chip.details.details.hold.as_mut().unwrap().reason = c::HoldCategory::Placed { hold: 1 };
    assert_eq!(phase(&chip), Some(Phase::Paused));
}
