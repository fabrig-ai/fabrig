//! The live list and selected sheet consume independent peer deliveries.
use super::fixtures as f;
use jig_client::{Down, Readable, Readout, UnlinkedRequest, Up, Watchable, contract as c};
use skein_lib::{Env, List, Queue, Time, Token, Wall};
use skein_ui::{Act as Press, NodeId, Role, Tree};
use temper_client_domain::{self as d, Address, Event, Place, Request};
use temper_fixtures::first_run as run;

fn tasks_address(task: Option<u64>) -> Address {
    Address::Tasks { project: f::PROJECT, task, view: d::address::TasksView::all() }
}
const CLOSE: &[u8] = b"Close: settle the branch before it lands";
const UNTITLED: &[u8] = b"Task 19, untitled";
const STUCK: &[u8] = b"Two are stuck.";
const SECOND: u64 = 1_000_000_000;

struct World {
    root: d::Domain,
    env: Env<d::Limits>,
}

impl World {
    fn new() -> Self {
        Self::with_me().0
    }

    fn with_me() -> (Self, Token) {
        let env = Env { now: Time::ZERO, wall: Wall::from_nanos(100 * SECOND), limits: f::domain_limits() };
        let (root, me) = f::root_with_watch(Some(f::PROJECT));
        (Self { root, env }, me)
    }

    fn step(&mut self, event: Event) -> Queue<Request> {
        let mut out = Queue::uncapped();
        d::step(&mut self.root, &self.env, event, &mut out);
        out
    }

    fn go(&mut self, address: Address) -> Queue<Request> {
        self.step(Event::Went { place: Place::Address(address) })
    }

    fn up(&mut self, up: Up) -> Queue<Request> {
        self.step(Event::Client { event: jig_client::Event::Up { up } })
    }

    fn deliver(&mut self, watch: Token, value: c::Delivery) -> Queue<Request> {
        self.up(Up::Watched { watch, event: c::WatchEvent::Delivered(value) })
    }

    fn window(&mut self, watch: Token, rows: &[c::TaskLine]) -> Queue<Request> {
        self.deliver(
            watch,
            c::Delivery::Tasks(Box::new(c::Tasks {
                live_tail: None,
                rows: List::from_boxed(rows.into()),
                more: false,
                ended_mark: 0,
            })),
        )
    }

    fn shown<'a>(&self, view: &'a mut crate::View) -> &'a Tree {
        crate::build(view, &self.root, self.env.wall, &mut Queue::uncapped());
        view.tree()
    }

    fn press(&mut self, view: &mut crate::View, role: Role, name: &[u8]) -> Queue<Request> {
        let node = f::find(self.shown(view), role, name).expect("bound control");
        let action = crate::act(view, node, Press::Press).expect("bound press");
        self.step(Event::Act { action })
    }

    fn answer(&mut self, read: Token, result: c::ReadResult) {
        self.up(Up::ReadDone { read, result: Readout::Jig(result) });
    }
}

fn down(request: &Request) -> Option<&Down> {
    if let Request::Unlinked { request: UnlinkedRequest::Down { down } } = request { Some(down) } else { None }
}

fn handles(out: &Queue<Request>) -> (Token, Token) {
    let mut list = None;
    let mut counts = None;
    for request in out {
        if let Some(Down::Open { watch, subject: Watchable::Jig(subject), .. }) = down(request) {
            if let c::Subject::Tasks { query, .. } = subject
                && query.label.is_none()
            {
                list = Some(*watch);
            }
            if let c::Subject::Summary { project: f::PROJECT } = subject {
                counts = Some(*watch);
            }
        }
    }
    (list.expect("list watch"), counts.expect("counts watch"))
}

fn sheet_watch(out: &Queue<Request>) -> Token {
    for request in out {
        if let Some(Down::Open { watch, subject: Watchable::Jig(c::Subject::Task { task: 19 }), .. }) = down(request) {
            return *watch;
        }
    }
    panic!("selected document watch");
}

fn take_read(out: &Queue<Request>, expected: &c::Read) -> Token {
    let mut token = None;
    for request in out {
        if let Some(Down::Read { read, what: Readable::Jig(what) }) = down(request) {
            assert_eq!(what, expected);
            assert_eq!(token.replace(*read), None);
        } else if let Some(Down::Open { subject: Watchable::Jig(c::Subject::Run { .. }), .. }) = down(request) {
            panic!("the sheet never watches run output");
        }
    }
    token.expect("selected read")
}

fn row(number: u64, name: &[u8], kind: &[u8], phase: c::ChipPhase) -> c::TaskLine {
    let mut row = f::chats::line();
    let (executor, owner) = if kind == b"job" {
        (c::ChipExecutor::Job { kind: 4 }, c::Executor::Job { kind: 4 })
    } else {
        (c::ChipExecutor::Agent { charter: 1, scope: Some(kind.into()) }, c::Executor::Agent { charter: 1 })
    };
    row.chip.task = number;
    row.chip.title = f::goal::text(name);
    row.chip.executor = executor;
    row.chip.phase = phase.compact();
    row.chip.details.phase = phase;
    row.chip.details.details.project = f::PROJECT;
    row.chip.details.details.phase_since = Wall::from_nanos(60 * SECOND);
    row.chip.details.details.executor = owner;
    row.project = f::PROJECT;
    row.label = 0;
    row.requester = c::Requester::Person(7);
    row
}

fn change(number: u64, name: &[u8]) -> c::TaskLine {
    const FORGE: u16 = temper_client_protocol_wire::FORGE;
    const CHANGE: u32 = 2;
    let mut line = row(number, name, b"", running());
    line.chip.executor = c::ChipExecutor::Procedure { connector: FORGE, kind: CHANGE };
    line.chip.details.details.executor = c::Executor::Procedure { connector: FORGE, code: CHANGE };
    line
}

fn running() -> c::ChipPhase {
    c::ChipPhase::Active(c::RunStage::Running { attempt: 1 })
}
fn stuck() -> c::ChipPhase {
    c::ChipPhase::Held { reason: c::HoldCategory::Stalled, revision: 1 }
}

fn named_ids(tree: &Tree, role: Role, style: skein_ui::Style) -> List<(Box<[u8]>, NodeId)> {
    let mut found = List::uncapped();
    for node in tree.nodes() {
        if node.role == role
            && node.styles.as_slice().contains(&style)
            && let Some(name) = &node.name
        {
            found.push((name.clone(), node.id)).unwrap();
        }
    }
    found
}

fn order(found: &List<(Box<[u8]>, NodeId)>, expected: &[&[u8]]) {
    assert_eq!(found.len(), u32::try_from(expected.len()).unwrap());
    for ((name, _), expected) in found.iter().zip(expected) {
        assert_eq!(name.as_ref(), *expected);
    }
}

fn contains(tree: &Tree, words: &[u8]) -> bool {
    skein_lib::bytes::find(&f::text(tree), words).is_some()
}

fn row_text(tree: &Tree, title: &[u8]) -> Box<[u8]> {
    let link = f::find(tree, Role::Link, title).expect("task row by its title");
    for (at, node) in tree.nodes().iter().enumerate() {
        if node.id == link {
            assert!(node.styles.as_slice().contains(&crate::look::TASKS_ROW));
            return f::node_text(tree, at);
        }
    }
    panic!("row link in tree");
}

#[test]
fn tasks_agent_row_keeps_specific_observations_without_repeating_its_phase_title_or_spend() {
    const TITLE: &[u8] = b"Check release";
    let (mut w, me) = World::with_me();
    f::set_budgets(&mut w.root, me, c::Budgets::On);
    let (list, _) = handles(&w.go(tasks_address(None)));
    let change = change(12, TITLE);
    let mut agent = row(19, TITLE, b"implementer", running());
    agent.requester = c::Requester::Task(change.chip.task);
    agent.budget.numbers.spent = 71;
    let mut view = f::view_of(f::browser_words());
    let tool = c::ChipWork::Tool { call: b"call-1".as_slice().into(), tool: b"read_file".as_slice().into() };
    for (work, why) in [
        (None, b"".as_slice()),
        (Some(c::ChipWork::Active), b"".as_slice()),
        (Some(c::ChipWork::Writing), b"writing".as_slice()),
        (Some(tool), b"read_file".as_slice()),
    ] {
        agent.chip.details.details.observation = match work {
            Some(work) => Some(c::ChipObservation {
                channel: Token::new(1),
                work,
                since: w.env.wall,
                reported_at: w.env.wall,
                started: None,
            }),
            None => None,
        };
        w.window(list, &[change.clone(), agent.clone()]);
        assert_eq!(w.root.pages().tasks().unwrap().in_piece(19).unwrap().1.task, 12);
        let text = row_text(w.shown(&mut view), TITLE);
        assert_eq!(text.as_ref(), skein_lib::bytes::concat(&[b"implementer", TITLE, b"40 s", why]).as_ref());
    }
}

#[test]
fn tasks_close_job_uses_its_goal_through_the_change_requester() {
    const GOAL: u64 = 10;
    const GOAL_TITLE: &[u8] = b"Ship the release";
    const CHANGE_TITLE: &[u8] = b"Settle goal 10's status.";
    let (mut w, me) = World::with_me();
    let mut person = w.root.pages().me(w.root.client()).unwrap().clone();
    let template = f::goals::template(jig_client::shapes::GOAL, b"goal", true);
    let goal_label = template.label;
    person.projects.get_mut(0).unwrap().templates = List::from_boxed(Box::new([template]));
    f::deliver_me(&mut w.root, me, person);
    let (list, _) = handles(&w.go(tasks_address(None)));
    let mut change = change(12, CHANGE_TITLE);
    change.requester = c::Requester::Task(GOAL);
    let mut close = row(19, b"A job's own title", b"job", running());
    close.requester = c::Requester::Task(change.chip.task);
    let out = w.window(list, &[close, change]);
    let read = take_read(&out, &c::Read::Task { task: GOAL });
    let mut view = f::view_of(f::browser_words());
    assert_eq!(row_text(w.shown(&mut view), CHANGE_TITLE).as_ref(), b"jobSettle goal 10's status.40 sclose");

    let mut goal = f::goal::document();
    goal.chip.task = GOAL;
    goal.chip.title = f::goal::text(GOAL_TITLE);
    goal.label = goal_label;
    w.answer(read, c::ReadResult::Value(c::ReadValue::Task(Box::new(goal))));
    assert_eq!(w.root.pages().tasks().unwrap().in_piece(19).unwrap().1.task, 12);
    assert_eq!(row_text(w.shown(&mut view), GOAL_TITLE).as_ref(), b"jobShip the release40 sclose");
}

#[test]
fn tasks_draws_a_keyed_job_last_census_and_reveals_stuck_through_a_filter() {
    let mut w = World::new();
    let (list, counts) = handles(&w.go(tasks_address(None)));
    let mut alpha = row(8, b"First agent", b"alpha", running());
    let zebra = row(6, b"Other agent", b"zebra", running());
    let job = row(4, b"", b"job", running());
    let unnamed = row(19, b"", b"alpha", stuck());
    let held = row(20, b"Bumped", b"alpha", stuck());
    w.window(list, &[job.clone(), zebra.clone(), alpha.clone(), unnamed.clone(), held.clone()]);
    w.deliver(
        counts,
        c::Delivery::Summary(c::ProjectSummary {
            names: List::from_boxed(Box::new([
                c::SummaryName { name: b"job".as_slice().into(), count: 1, mark: 0 },
                c::SummaryName { name: b"zebra".as_slice().into(), count: 1, mark: 2 },
                c::SummaryName { name: b"alpha".as_slice().into(), count: 1, mark: 1 },
            ])),
            queued: 0,
            idle: 0,
            waiting: 0,
            closing: 0,
            paused: 0,
            stuck: 2,
        }),
    );
    let mut view = f::view_of(f::browser_words());
    let tree = w.shown(&mut view);
    let style = crate::look::TASKS_ROW;
    let before = named_ids(tree, Role::Link, style);
    order(&before, &[b"First agent", b"Other agent", CLOSE, UNTITLED, b"Bumped"]);
    order(&named_ids(tree, Role::Button, crate::look::WORK_CHIP), &[b"All 5", b"alpha 3", b"zebra 1", b"job 1"]);
    assert!(f::find(tree, Role::Heading { level: 1 }, b"3 running, 2 not running.").is_some());
    assert!(contains(tree, b"40 s"));
    alpha.chip.details.details.observation = Some(c::ChipObservation {
        channel: Token::new(1),
        work: c::ChipWork::Writing,
        since: w.env.wall,
        reported_at: w.env.wall,
        started: None,
    });
    w.window(list, &[job, zebra, alpha, unnamed, held]);
    let tree = w.shown(&mut view);
    assert_eq!(named_ids(tree, Role::Link, style), before);
    assert!(contains(tree, b"writing"));
    w.env.now = Time::from_nanos(60 * SECOND);
    w.env.wall = Wall::from_nanos(9 * SECOND);
    let mut out = Queue::uncapped();
    d::fire(&mut w.root, &w.env, &mut out);
    assert!(out.is_empty(), "clock ticks draw, not read");
    assert!(contains(w.shown(&mut view), b"1 min"), "age advances after a backward wall step");
    w.press(&mut view, Role::Button, b"zebra 1");
    let tree = w.shown(&mut view);
    assert_eq!(named_ids(tree, Role::Link, style).len(), 1);
    assert!(f::find(tree, Role::Heading { level: 2 }, "Stuck · 2".as_bytes()).is_none());
    w.press(&mut view, Role::Button, STUCK);
    let tree = w.shown(&mut view);
    let heading = f::find(tree, Role::Heading { level: 2 }, "Stuck · 2".as_bytes()).expect("revealed section");
    let mut requested = None;
    for node in tree.nodes() {
        if node.id == heading {
            requested = node.focus;
        }
    }
    assert!(requested.is_some());
    assert_eq!(w.root.pages().tasks().unwrap().filter(), None);
    let mut terminal = f::view();
    w.shown(&mut terminal);
    let mut print = skein_ui_text::Print::new(&terminal.limits().tree).expect("terminal bounds");
    skein_ui_text::render(terminal.tree(), b"temper", None, &mut print);
    for said in [STUCK, UNTITLED, CLOSE, b"a worker runs it now", " · close".as_bytes()] {
        assert!(skein_lib::bytes::find(print.text.as_slice(), said).is_some(), "terminal says {said:?}");
    }
}

fn document(job: bool) -> c::Task {
    let mut task = f::task::document();
    let worker = row(19, b"Check release", if job { b"job" } else { b"alpha" }, running());
    task.chip = worker.chip;
    task.project = f::PROJECT;
    task.requester = worker.requester;
    task.result = None;
    task.activity = 80;
    if job {
        task.result_contract = c::TaskContractDocument::Job { bytes: 32 };
    }
    task
}

fn activity(position: u64, title: &[u8], blocks: &[c::Block]) -> c::DecodedActivityLine {
    let mut messages = List::with_capacity(2);
    messages.push(run::message(c::Speaker::Assistant, blocks)).unwrap();
    if !title.is_empty() {
        messages
            .push(run::message(
                c::Speaker::Tool,
                &[c::Block::Result { call: 2, summary: run::text(title), failed: true }],
            ))
            .unwrap();
    }
    let mut line = run::turn(position, 4, u32::try_from(position).unwrap(), messages.as_slice(), 512);
    line.source.task = 19;
    line.source.at = Wall::from_nanos(position.checked_mul(SECOND).unwrap());
    line.decoded.as_mut().unwrap().task = 19;
    line
}

fn page(rows: &[c::DecodedActivityLine], before: Option<c::Cursor>) -> c::ReadResult {
    activity_page(rows, before, false)
}

fn activity_page(rows: &[c::DecodedActivityLine], before: Option<c::Cursor>, cut: bool) -> c::ReadResult {
    c::ReadResult::Value(c::ReadValue::Activity(Box::new(c::ActivityPage {
        rows: List::from_boxed(rows.into()),
        before,
        after: None,
        cut,
    })))
}

fn source(position: u64, line: c::Activity) -> c::DecodedActivityLine {
    c::DecodedActivityLine {
        source: Box::new(c::ActivityLine { task: 19, position, at: Wall::EPOCH, line }),
        decoded: None,
    }
}

fn read_fences(row: &mut c::DecodedActivityLine, read: Option<u64>, archive_read: u64) {
    let c::Activity::Turn { read: committed, .. } = &mut row.source.line else { panic!("turn source") };
    *committed = read;
    let archive = row.decoded.as_mut().expect("archive");
    archive.read = Some(archive_read);
    let c::TurnRead::Decoded(turn) = &mut archive.turn else { panic!("decoded turn") };
    turn.read_through = Some(archive_read);
}

fn incoming(position: u64, message: u64, by: c::Requester, words: &[u8]) -> c::DecodedActivityLine {
    source(position, c::Activity::Words { message, by, kind: c::MessageKind::Words, words: run::text(words) })
}

fn initial_activity(w: &mut World, task: c::Task) -> Token {
    let watch = sheet_watch(&w.go(tasks_address(Some(19))));
    let out = w.deliver(watch, c::Delivery::Task(Box::new(task)));
    assert_eq!(out.len(), 1, "running task starts the committed reader, not a live run watch");
    take_read(&out, &c::Read::Activity { task: 19, before: None })
}

#[test]
fn tasks_census_never_shows_spend_and_the_sheet_shows_it_with_budgets_on() {
    let (mut w, me) = World::with_me();
    let opened = w.go(tasks_address(Some(19)));
    let (list, _) = handles(&opened);
    let watch = sheet_watch(&opened);
    let mut line = row(19, b"Check release", b"job", running());
    line.budget.numbers.spent = 71;
    w.window(list, &[line]);
    let mut task = document(true);
    task.budget.numbers.spent = 932_847;
    w.deliver(watch, c::Delivery::Task(Box::new(task)));
    for budgets in [c::Budgets::On, c::Budgets::Off] {
        f::set_budgets(&mut w.root, me, budgets);
        for view in [f::page_view(&w.root), f::browser_page_view(&w.root)] {
            let tree = view.tree();
            assert!(f::find(tree, Role::Link, CLOSE).is_some());
            assert!(f::find(tree, Role::Link, b"Open task").is_some());
            let visible = budgets == c::Budgets::On;
            assert!(!contains(tree, b"71 spent"));
            assert_eq!(contains(tree, b"Spent"), visible);
            assert_eq!(contains(tree, b"932847"), visible);
        }
    }
}

#[test]
fn tasks_transcript_shows_committed_input_agent_words_and_calls_in_one_entry() {
    const INPUT: &[u8] = b"Check the release.\nUse the pinned version.";
    const SAID: &[u8] = b"I checked the release.\nHere is what I found.";
    let mut w = World::new();
    let read = initial_activity(&mut w, document(false));
    let admitted = incoming(60, 7, c::Requester::Person(23), INPUT);
    let mut failure = run::call(2, b"read_file", b"guide.txt", Some(b"File not found."));
    let c::Block::Call(call) = &mut failure else { panic!("call") };
    call.failed = true;
    let mut turn = activity(
        65,
        b"only the tool output",
        &[failure, c::Block::Text(run::text(SAID)), run::call(1, b"report", b"changes", Some(b"Reported."))],
    );
    read_fences(&mut turn, Some(7), 7);
    let mut later = activity(70, b"", &[c::Block::Text(run::text(b"I will check again."))]);
    read_fences(&mut later, None, 7);
    later.source.at = Wall::from_nanos(64 * SECOND);
    let c::TurnRead::Decoded(decoded) = &mut later.decoded.as_mut().expect("archive").turn else {
        panic!("decoded turn")
    };
    decoded.messages = List::from_boxed(
        [
            run::message(c::Speaker::Person, &[c::Block::Text(run::text(b"Replayed prompt"))]),
            decoded.messages.get(0).expect("assistant words").clone(),
        ]
        .into(),
    );
    let opaque = activity(80, b"", &[c::Block::Opaque { dialect: run::text(b"opaque dialect"), size: 77 }]);
    w.answer(read, page(&[opaque, later, turn, admitted], None));
    let mut browser = f::view_of(f::browser_words());
    let tree = w.shown(&mut browser);
    assert_eq!(crate::look::NAMES.style(crate::look::TASKS_TURN), Some(b"temper-tasks-turn".as_slice()));
    let turns = turn_ids(tree);
    assert_eq!(turns.len(), 2, "opaque-only turn leaves no visible entry");
    let entry = node_at(tree, *turns.get(0).expect("first turn"));
    assert_eq!(tree.nodes().get(entry).expect("first turn").key.expect("keyed anchor").a, 65);
    let disclosure = f::find(tree, Role::Disclosure, "person 23 · Check the release.…".as_bytes())
        .expect("the closed summary says who sent the clipped words");
    let disclosure = node_at(tree, disclosure);
    assert!(!tree.nodes().get(disclosure).expect("disclosure").states.as_slice().contains(&skein_ui::State::Expanded));
    assert_eq!(f::node_text(tree, disclosure).as_ref(), INPUT, "only the disclosure holds the whole words");
    assert_eq!(skein_lib::bytes::count(&f::text(tree), INPUT, 2), 1);
    said_in_order(
        tree,
        &[
            b"00:01:05",
            INPUT,
            SAID,
            b"read_file",
            b"guide.txt",
            b"File not found.",
            b"report",
            b"00:01:04",
            b"I will check again.",
            b"now",
        ],
    );
    let mut signalled = false;
    for node in tree.nodes() {
        let styles = node.styles.as_slice();
        if styles.contains(&crate::look::TASKS_CALL_OUTCOME) && styles.contains(&crate::look::TASKS_SIGNAL) {
            signalled = true;
        }
    }
    assert!(signalled, "failed outcome takes signal ink");
    for hidden in [b"Replayed prompt".as_slice(), b"opaque dialect", b"00:01:20", b"only the tool output"] {
        assert!(!contains(tree, hidden), "not shown: {hidden:?}");
    }

    let mut terminal = f::view();
    w.shown(&mut terminal);
    let mut print = skein_ui_text::Print::new(&terminal.limits().tree).expect("terminal bounds");
    skein_ui_text::render(terminal.tree(), b"temper", None, &mut print);
    assert_eq!(skein_lib::bytes::count(print.text.as_slice(), b"Check the release.", 2), 1);
    for said in [
        "person 23 · Check the release.".as_bytes(),
        b"Use the pinned version.",
        b"I checked the release.",
        b"Here is what I found.",
        "read_file · guide.txt".as_bytes(),
        b"File not found.",
    ] {
        assert!(skein_lib::bytes::find(print.text.as_slice(), said).is_some(), "terminal says {said:?}");
    }
}

#[test]
fn tasks_transcript_places_the_unchanged_brief_only_at_an_established_first_turn() {
    const BRIEF: &[u8] = b"Check the manifest.\nLeave a note about each dependency.";
    let older = c::Cursor::new(b"older pages".as_slice().into(), 64).unwrap();
    // Vary one source of evidence at a time; even retry turn 1 is not reply 1.
    let cases = [
        (1, 0, None, false, false, c::Requester::Person(23), Some("person 23 · Check the manifest.…")),
        (
            1,
            0,
            None,
            false,
            false,
            c::Requester::Deployment { project: f::PROJECT },
            Some("Brief · Check the manifest.…"),
        ),
        (1, 1, None, false, false, c::Requester::Person(23), None),
        (2, 0, None, false, false, c::Requester::Person(23), None),
        (1, 0, Some(older), false, false, c::Requester::Person(23), None),
        (1, 0, None, true, false, c::Requester::Person(23), None),
        (1, 0, None, false, true, c::Requester::Person(23), None),
    ];
    for (reply, revision, before, page_cut, text_cut, requester, expected) in cases {
        let mut w = World::new();
        let mut task = document(false);
        task.requester = requester;
        task.spec_revision.value = revision;
        task.spec.specification.words = f::goal::text(BRIEF);
        task.spec.specification.words.cut = text_cut;
        let read = initial_activity(&mut w, task);
        let began = source(1, c::Activity::RunBegan { attempt: 4, why: c::RunWhy::Made, resumed: false, fresh: None });
        let mut first = activity(2, b"", &[c::Block::Text(run::text(b"I read the task."))]);
        first.source.line = c::Activity::Turn { reply, attempt: 4, turn: 1, read: None };
        first.decoded.as_mut().expect("archive").name.number = 1;
        w.answer(read, activity_page(&[first, began], before, page_cut));
        let mut browser = f::view_of(f::browser_words());
        let tree = w.shown(&mut browser);
        assert_eq!(turn_ids(tree).len(), 1);
        if let Some(summary) = expected {
            assert!(f::find(tree, Role::Disclosure, summary.as_bytes()).is_some(), "brief disclosure: {summary}");
            said_in_order(tree, &[BRIEF, b"I read the task."]);
        } else {
            assert!(
                !contains(tree, BRIEF),
                "no established original brief: reply {reply}, spec {revision}, cut {page_cut}/{text_cut}"
            );
        }
    }
}

#[test]
fn tasks_sheet_joins_an_earlier_admission_without_displacing_the_retained_turn() {
    let mut w = World::new();
    let mut failure = run::call(2, b"read_file", b"guide.txt", Some(b"File not found."));
    if let c::Block::Call(call) = &mut failure {
        call.failed = true;
    }
    let mut middle = activity(65, b"", &[failure, run::call(1, b"report", b"changes", Some(b"Reported."))]);
    read_fences(&mut middle, Some(7), 7);
    let heard = c::Word {
        number: 7,
        from: c::Requester::Task(21),
        kind: c::MessageKind::News { subscription: 5, class: c::NewsClass::Wakes },
        words: run::text(b"Release build settled."),
        at: Wall::EPOCH,
        hits: 1,
        eligible: true,
    };
    let admitted = source(43, c::Activity::Heard(heard.clone()));
    let lower = incoming(42, 6, c::Requester::Person(7), b"Not the words named by the read");
    let mut sent = heard;
    sent.words = run::text(b"An outgoing notice");
    let outgoing = source(44, c::Activity::Notified { recipient: c::Requester::Task(22), word: sent });
    let last = activity(80, b"", &[run::call(3, b"check", b"release", Some(b"Checked."))]);
    let first = activity(30, b"", &[run::call(4, b"start", b"release", Some(b"Started."))]);
    let oldest = activity(15, b"", &[run::call(5, b"plan", b"release", Some(b"Planned."))]);
    // This window fits exactly; paging one further turn drops the newer edge.
    let mut weight = 0_u64;
    for row in [&last, &middle, &outgoing, &admitted, &lower, &first] {
        weight = weight.checked_add(row.weight()).expect("fixture window fits");
    }
    w.env.limits.window_bytes = Some(weight);
    let read = initial_activity(&mut w, document(false));
    let earlier = c::Cursor::new(b"previous".as_slice().into(), 64).unwrap();
    w.answer(read, page(&[last.clone(), middle], Some(earlier.clone())));
    let mut view = f::view_of(f::browser_words());
    let tree = w.shown(&mut view);
    let open = f::find(tree, Role::Link, b"Open task").expect("full task link");
    let log = log_id(tree);
    let turns = turn_ids(tree);
    assert_eq!(turns.len(), 2);
    assert!(f::find(tree, Role::Heading { level: 3 }, b"Transcript, as each turn commits").is_some());
    assert!(!contains(tree, b"Release build settled."));
    said_in_order(tree, &[b"00:01:05", b"read_file", b"report", b"check"]);
    assert_eq!(crate::href(&mut view, open).as_deref(), Some(b"/tasks/19".as_slice()));
    let earlier = take_read(
        &w.press(&mut view, Role::Button, b"Earlier turns"),
        &c::Read::Activity { task: 19, before: Some(earlier) },
    );
    assert_eq!(turn_ids(w.shown(&mut view)), turns, "earlier read leaves the current turns drawn");
    let more = c::Cursor::new(b"one more".as_slice().into(), 64).unwrap();
    w.answer(earlier, page(&[outgoing, admitted, lower, first], Some(more.clone())));
    let tree = w.shown(&mut view);
    assert_eq!(log_id(tree), log);
    assert_eq!(turn_ids(tree).as_slice().get(1..), Some(turns.as_slice()));
    assert!(contains(tree, b"Started."));
    let middle = node_at(tree, *turns.get(0).expect("retained turn"));
    let entry = f::node_text(tree, middle);
    assert!(skein_lib::bytes::find(&entry, b"Release build settled.").is_some());
    assert!(f::find(tree, Role::Disclosure, "Task 21 · Release build settled.".as_bytes()).is_some());
    assert!(!contains(tree, b"Not the words named by the read"));
    assert!(!contains(tree, b"An outgoing notice"));
    let earlier = take_read(
        &w.press(&mut view, Role::Button, b"Earlier turns"),
        &c::Read::Activity { task: 19, before: Some(more) },
    );
    w.answer(earlier, page(&[oldest], None));
    let tree = w.shown(&mut view);
    assert!(f::find(tree, Role::Button, b"Earlier turns").is_none());
    assert!(!contains(tree, b"Checked."), "the tail is outside the bounded window");
    let log = log_id(tree);
    assert!(crate::act(&mut view, log, Press::Near { edge: skein_ui::LogEdge::Head }).is_none());
    let action =
        crate::act(&mut view, log, Press::Near { edge: skein_ui::LogEdge::Foot }).expect("later edge rejoins tail");
    let newer = take_read(
        &w.step(Event::Act { action }),
        &c::Read::ActivityBeside { task: 19, position: 65, side: c::Side::Later },
    );
    w.answer(newer, page(&[last], None));
    let tree = w.shown(&mut view);
    assert_eq!(log_id(tree), log);
    assert!(contains(tree, b"Checked."));
    assert!(f::find(tree, Role::Button, b"Later turns").is_none());
}

fn said_in_order(tree: &Tree, expected: &[&[u8]]) {
    let text = f::text(tree);
    let mut from = 0;
    for words in expected {
        let Some(at) = skein_lib::bytes::find_from(&text, words, from) else {
            panic!("out of order or missing: {words:?}");
        };
        from = at.saturating_add(words.len());
    }
}

fn node_at(tree: &Tree, id: NodeId) -> usize {
    for (at, node) in tree.nodes().iter().enumerate() {
        if node.id == id {
            return at;
        }
    }
    panic!("node {id:?} missing");
}

fn turn_ids(tree: &Tree) -> List<NodeId> {
    let mut turns = List::uncapped();
    for node in tree.nodes() {
        if node.styles.as_slice().contains(&crate::look::TASKS_TURN) {
            turns.push(node.id).unwrap();
        }
    }
    turns
}

fn log_id(tree: &Tree) -> NodeId {
    let mut log = None;
    let mut slot = None;
    for node in tree.nodes() {
        if node.role == Role::Log {
            assert_eq!(log.replace(node.id), None);
            assert_eq!(node.end_request, None, "activity doesn't command a page-wide log jump");
        }
        if node.styles.as_slice().contains(&crate::look::TASKS_LOG_SLOT) {
            slot = node.key;
        }
    }
    assert!(slot.is_some(), "keyed transcript slot");
    log.expect("transcript log")
}

#[test]
fn tasks_job_sheet_keeps_the_ending_when_its_row_leaves_and_never_guesses_a_result() {
    for available in [true, false] {
        let mut w = World::new();
        let (list, _) = handles(&w.go(tasks_address(None)));
        w.window(list, &[row(19, b"", b"job", running())]);
        let watch = sheet_watch(&w.go(tasks_address(Some(19))));
        let mut task = document(true);
        task.budget.deadline = Some(Wall::from_nanos(900 * SECOND));
        let out = w.deliver(watch, c::Delivery::Task(Box::new(task.clone())));
        assert!(out.is_empty(), "a job opens no activity or run read");
        let mut view = f::view_of(f::browser_words());
        let tree = w.shown(&mut view);
        assert!(contains(tree, b"Once it ends: its result, or why it failed."));
        assert!(contains(tree, b"Unavailable"));
        assert!(!contains(tree, b"00:15"), "authority deadline is not the worker deadline");
        w.window(list, &[]);
        let out = w.up(Up::WatchEnded { watch, end: c::WatchEnd::SubjectEnded });
        let read = take_read(&out, &c::Read::Task { task: 19 });
        let tree = w.shown(&mut view);
        let dialog = f::find(tree, Role::Dialog, CLOSE).expect("last authorized job facts stay");
        assert!(contains(tree, "Ended · reading result…".as_bytes()));
        let result = if available {
            task.chip.phase = c::Phase::Ended;
            task.chip.details.phase = c::ChipPhase::Ended;
            task.chip.details.details.ending =
                Some(c::ChipEnding::Failed(f::goal::text(b"The close command refused the branch.")));
            c::ReadResult::Value(c::ReadValue::Task(Box::new(task)))
        } else {
            c::ReadResult::None(c::ReadNone::Gone)
        };
        w.answer(read, result);
        let tree = w.shown(&mut view);
        assert_eq!(f::find(tree, Role::Dialog, CLOSE), Some(dialog));
        assert!(!contains(tree, b"Once it ends"));
        assert_eq!(contains(tree, b"The close command refused the branch."), available);
        assert_eq!(contains(tree, b"result unavailable."), !available);
    }
}
