//! The live list and selected detail consume independent peer deliveries.
mod question;

use super::fixtures as f;
use jig_client::{Down, Readable, Readout, UnlinkedRequest, Up, Watchable, contract as c};
use skein_lib::{Env, List, Queue, Time, Token, Wall};
use skein_ui::{Act as Press, Node, NodeId, Role, State, Tree};
use temper_client_domain::{self as d, Address, Event, Place, Request, address};
use temper_fixtures::first_run as run;

fn tasks_address(task: Option<u64>) -> Address {
    Address::Tasks { project: f::PROJECT, task, view: address::TasksView::all(), raw: false }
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
        self.tasks_window(watch, rows, false)
    }

    fn tasks_window(&mut self, watch: Token, rows: &[c::TaskLine], more: bool) -> Queue<Request> {
        self.deliver(
            watch,
            c::Delivery::Tasks(Box::new(c::Tasks {
                live_tail: None,
                rows: List::from_boxed(rows.into()),
                more,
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

    fn reply(&mut self, read: Token, result: c::ReadResult) -> Queue<Request> {
        self.up(Up::ReadDone { read, result: Readout::Jig(result) })
    }

    fn answer(&mut self, read: Token, result: c::ReadResult) {
        self.reply(read, result);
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

fn detail_watch(out: &Queue<Request>) -> Token {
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
            panic!("the detail never watches run output");
        }
    }
    token.expect("selected read")
}

fn row(number: u64, name: &[u8], kind: &[u8], phase: c::ChipPhase) -> c::TaskLine {
    let mut row = f::chats::line();
    let (executor, owner) = if kind == b"job" {
        (c::ChipExecutor::Job { kind: 4 }, c::Executor::Job { kind: 4 })
    } else {
        (c::ChipExecutor::Agent { charter: 1, scope: Some(kind.into()), kind: None }, c::Executor::Agent { charter: 1 })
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

#[test]
fn tasks_names_renamed_chats_without_changing_their_brief() {
    const NAME: &[u8] = b"Release. Runner follow-up";
    const BRIEF: &[u8] = b"Check release";
    const UNNAMED: &[u8] = b"Check the changelog";
    let mut w = World::new();
    let (list, _) = handles(&w.go(tasks_address(None)));
    let named = row(19, NAME, b"chat", running());
    w.window(list, &[named.clone(), row(20, UNNAMED, b"chat", running())]);
    for view in [f::browser_page_view(&w.root), f::page_view(&w.root)] {
        let tree = view.tree();
        assert!(contains(tree, NAME));
        assert!(contains(tree, UNNAMED));
        assert!(!contains(tree, BRIEF));
    }

    let mut task = document(false);
    task.chip = named.chip;
    task.spec_revision.value = 0;
    task.spec.specification.words = f::goal::text(BRIEF);
    let read = initial_activity(&mut w, task);
    w.answer(read, page(&[activity(1, b"", &[c::Block::Text(run::text(b"Checked."))])], None));
    for view in [f::browser_page_view(&w.root), f::page_view(&w.root)] {
        let tree = view.tree();
        assert!(f::find(tree, Role::Heading { level: 1 }, NAME).is_some());
        assert!(contains(tree, BRIEF));
    }
}

fn change(number: u64, name: &[u8]) -> c::TaskLine {
    const FORGE: u16 = temper_client_protocol_wire::FORGE;
    const CHANGE: u32 = 2;
    let mut line = row(number, name, b"", running());
    line.chip.executor = c::ChipExecutor::Procedure { connector: FORGE, kind: CHANGE };
    line.chip.details.details.executor = c::Executor::Procedure { connector: FORGE, code: CHANGE };
    line
}

fn way_recipes() -> c::WorkRecipes {
    c::WorkRecipes {
        name: b"audit".as_slice().into(),
        shown: b"audit".as_slice().into(),
        source: b".temper/work.toml".as_slice().into(),
        revision: 1,
    }
}

fn way(number: u64, title: &[u8]) -> c::TaskLine {
    let mut line = row(number, title, b"auditor", running());
    line.work = number;
    line.flags.conversation = false;
    line.recipes = Some(way_recipes());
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

fn row_at(tree: &Tree, title: &[u8]) -> usize {
    let link = f::find(tree, Role::Link, title).expect("task row by its title");
    let at = node_at(tree, link);
    assert!(tree.nodes()[at].styles.as_slice().contains(&crate::look::TASKS_ROW));
    at
}

fn row_text(tree: &Tree, title: &[u8]) -> Box<[u8]> {
    f::node_text(tree, row_at(tree, title))
}

#[test]
fn tasks_agent_row_keeps_specific_observations_without_repeating_its_phase_title_or_spend() {
    const TITLE: &[u8] = b"Check release";
    let (mut w, me) = World::with_me();
    f::set_budgets(&mut w.root, me, c::Budgets::On);
    let mut address = tasks_address(None);
    let Address::Tasks { view, .. } = &mut address else { panic!("Tasks list") };
    view.kinds = Box::new([b"implementer".as_slice().into()]);
    let (list, _) = handles(&w.go(address));
    let mut audit = way(10, TITLE);
    let mut change = change(12, b"Update release files");
    change.work = audit.chip.task;
    change.requester = c::Requester::Task(audit.chip.task);
    let mut agent = row(19, TITLE, b"implementer", running());
    agent.work = audit.chip.task;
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
        w.window(list, &[audit.clone(), change.clone(), agent.clone()]);
        assert_eq!(w.root.pages().tasks().unwrap().in_piece(19).unwrap().task, 10);
        let text = row_text(w.shown(&mut view), TITLE);
        assert_eq!(text.as_ref(), skein_lib::bytes::concat(&[b"implementer", TITLE, why, b"running40 s"]).as_ref());
    }
    audit.chip.title = f::goal::text(b"Audit the release");
    w.window(list, &[audit, change, agent]);
    assert_eq!(
        row_text(w.shown(&mut view), TITLE).as_ref(),
        "implementerCheck releaseread_file · in Audit the releaserunning40 s".as_bytes()
    );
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
    assert_eq!(row_text(w.shown(&mut view), CHANGE_TITLE).as_ref(), b"jobSettle goal 10's status.closerunning40 s");

    let mut goal = f::goal::document();
    goal.chip.task = GOAL;
    goal.chip.title = f::goal::text(GOAL_TITLE);
    goal.label = goal_label;
    w.answer(read, c::ReadResult::Value(c::ReadValue::Task(Box::new(goal))));
    assert!(w.root.pages().tasks().unwrap().in_piece(19).is_none(), "legacy job titles are not In roots");
    assert_eq!(row_text(w.shown(&mut view), GOAL_TITLE).as_ref(), b"jobShip the releasecloserunning40 s");
}

const FIRST: &[u8] = b"First agent";
const OTHER: &[u8] = b"Other agent";
const BUMPED: &[u8] = b"Bumped";
const IDLE: &[u8] = b"Between turns";
const STATE_ORDER: &[&[u8]] = &[UNTITLED, BUMPED, OTHER, FIRST, CLOSE, IDLE];
const KIND_CHIPS: &[&[u8]] = &[b"All 6", b"alpha 3", b"zebra 2", b"job 1"];
const STATE_CHIPS: &[&[u8]] = &[b"All 6", b"stuck 2", b"running 3", b"idle 1"];

fn census() -> (World, Token, Token, [c::TaskLine; 6]) {
    let mut w = World::new();
    let (list, counts) = handles(&w.go(tasks_address(None)));
    let mut first = row(8, FIRST, b"alpha", running());
    first.chip.details.details.phase_since = Wall::from_nanos(80 * SECOND);
    let mut held = row(5, BUMPED, b"zebra", stuck());
    held.chip.details.details.phase_since = Wall::from_nanos(53 * SECOND);
    let mut idle = row(9, IDLE, b"zebra", c::ChipPhase::Active(c::RunStage::Idle));
    idle.waits_on = c::WaitsOn::News;
    let spectrum = [
        row(4, b"", b"job", running()),
        held,
        row(6, OTHER, b"alpha", running()),
        first,
        idle,
        row(19, b"", b"alpha", stuck()),
    ];
    w.window(list, &spectrum);
    w.deliver(counts, census_summary(1));
    (w, list, counts, spectrum)
}

fn census_summary(idle: u32) -> c::Delivery {
    c::Delivery::Summary(c::ProjectSummary {
        names: List::from_boxed(Box::new([
            c::SummaryName { name: b"job".as_slice().into(), count: 1, mark: 0 },
            c::SummaryName {
                name: b"zebra".as_slice().into(),
                count: 1_u32.checked_sub(idle).expect("zero or one idle row"),
                mark: 2,
            },
            c::SummaryName { name: b"alpha".as_slice().into(), count: 2, mark: 1 },
        ])),
        queued: 0,
        idle,
        waiting: 0,
        closing: 0,
        paused: 0,
        stuck: 2,
    })
}

const GOAL_DESIGN: &[u8] = b"Design the release";
const GOAL_COORDINATION: &[u8] = b"Coordinate the release";
const GOAL_KIND_MARK: u8 = 2;

fn goal_census() -> (World, c::Chip) {
    const DESIGN_TASK: u64 = 19;
    const COORDINATION_TASK: u64 = 20;
    const ONE_PER_KIND: u32 = 1;
    let mut w = World::new();
    let (list, counts) = handles(&w.go(tasks_address(None)));
    let mut design = row(DESIGN_TASK, GOAL_DESIGN, b"goal", running());
    let mut coordination = row(COORDINATION_TASK, GOAL_COORDINATION, b"goal", running());
    let mut names = List::uncapped();
    for (row, name) in [(&mut design, b"designer".as_slice()), (&mut coordination, b"coordinator")] {
        let c::ChipExecutor::Agent { kind, .. } = &mut row.chip.executor else { panic!("goal agent") };
        *kind = Some(name.into());
        names.push(c::SummaryName { name: name.into(), count: ONE_PER_KIND, mark: GOAL_KIND_MARK }).unwrap();
    }
    let chip = design.chip.clone();
    w.window(list, &[design, coordination]);
    w.deliver(
        counts,
        c::Delivery::Summary(c::ProjectSummary {
            names,
            queued: 0,
            idle: 0,
            waiting: 0,
            closing: 0,
            paused: 0,
            stuck: 0,
        }),
    );
    (w, chip)
}

fn goal_kind_dot(node: &Node) {
    use crate::look::{HOME_TILE_KIND, HOME_TILE_KIND_MARKS};
    let mark = HOME_TILE_KIND_MARKS[1]; // mark 2
    assert!(node.styles.as_slice().contains(&HOME_TILE_KIND));
    assert!(node.styles.as_slice().contains(&mark));
}

#[test]
fn tasks_list_shows_each_goal_agents_kind_and_mark() {
    let (w, _) = goal_census();
    let terminal = f::page_view(&w.root);
    let browser = f::browser_page_view(&w.root);
    for view in [&browser, &terminal] {
        let tree = view.tree();
        knob(tree, b"Kind", &[b"All 2", b"coordinator 1", b"designer 1"], &[b"All 2"]);
        for (chip, title, kind) in [
            (b"coordinator 1".as_slice(), GOAL_COORDINATION, b"coordinator".as_slice()),
            (b"designer 1", GOAL_DESIGN, b"designer"),
        ] {
            let chip = chip_node(tree, b"Kind", chip);
            goal_kind_dot(&tree.nodes()[node_at(tree, chip)]);
            let cell = row_at(tree, title).checked_add(1).expect("first row cell");
            assert_eq!(f::node_text(tree, cell).as_ref(), kind);
            goal_kind_dot(&tree.nodes()[cell]);
        }
    }
    let print = terminal_text(&terminal);
    for words in
        ["coordinator 1", "designer 1", "coordinator · Coordinate the release", "designer · Design the release"]
    {
        assert!(skein_lib::bytes::find(&print, words.as_bytes()).is_some(), "terminal text missing {words:?}");
    }
}

fn knob_nodes<'a>(tree: &'a Tree, label: &[u8]) -> &'a [Node] {
    for (at, node) in tree.nodes().iter().enumerate() {
        if node.role == Role::Group && node.name.as_deref() == Some(label) {
            let end = at.checked_add(usize::try_from(node.size).unwrap()).unwrap();
            return tree.nodes().get(at..end).expect("knob subtree");
        }
    }
    panic!("knob group {label:?}");
}

fn chip_node(tree: &Tree, label: &[u8], name: &[u8]) -> NodeId {
    for chip in knob_nodes(tree, label) {
        if chip.role == Role::Button && chip.name.as_deref() == Some(name) {
            return chip.id;
        }
    }
    panic!("offered chip {name:?}");
}

fn knob(tree: &Tree, label: &[u8], offered: &[&[u8]], picked: &[&[u8]]) {
    let mut offered_words = List::uncapped();
    let mut pressed_words = List::uncapped();
    for chip in knob_nodes(tree, label) {
        if chip.role == Role::Button {
            let name = chip.name.as_deref().expect("chip name");
            offered_words.push(name).unwrap();
            if chip.states.as_slice().contains(&State::Pressed) {
                pressed_words.push(name).unwrap();
            }
        }
    }
    assert_eq!(offered_words.as_slice(), offered);
    assert_eq!(pressed_words.as_slice(), picked);
}

fn shown_address(out: &Queue<Request>) -> Address {
    let mut shown = None;
    for request in out {
        if let Request::Show { address, replace } = request {
            assert!(!replace, "picks are history entries");
            assert_eq!(shown.replace(address.clone()), None, "one navigation");
        }
        assert!(down(request).is_none(), "selecting a view is not a census request");
    }
    shown.expect("control asks to show a new address")
}

fn choose(w: &mut World, view: &mut crate::View, group: &[u8], name: &[u8]) {
    let node = chip_node(w.shown(view), group, name);
    let action = crate::act(view, node, Press::Press).expect("chip navigation");
    let before = w.root.pages().address().clone();
    let address = shown_address(&w.step(Event::Act { action }));
    assert_eq!(w.root.pages().address(), &before, "no pick before the host moves");
    let path = address::print(&address, w.root.pages().me(w.root.client())).expect("listed project path");
    let Place::Named { name, page } = address::parse(&path) else { panic!("a project path") };
    let me = w.root.pages().me(w.root.client()).unwrap();
    assert_eq!(
        page.at(address::project_named(me, &name).unwrap()).as_ref(),
        Some(&address),
        "controls build canonical addresses"
    );
    w.go(address);
}

fn rows(tree: &Tree) -> List<(Box<[u8]>, NodeId)> {
    named_ids(tree, Role::Link, crate::look::TASKS_ROW)
}

fn check_mode(tree: &Tree, kinds: &[&[u8]], states: &[&[u8]], expected_rows: &[&[u8]]) {
    knob(tree, b"Kind", KIND_CHIPS, kinds);
    knob(tree, b"State", STATE_CHIPS, states);
    order(&rows(tree), expected_rows);
}

#[test]
fn tasks_picks_intersect_without_changing_census_counts() {
    let (mut w, list, counts, mut spectrum) = census();
    let mut view = f::view_of(f::browser_words());
    let tree = w.shown(&mut view);
    let list_id = census_list(tree);
    check_mode(tree, &[b"All 6"], &[b"All 6"], STATE_ORDER);
    choose(&mut w, &mut view, b"Kind", b"job 1");
    choose(&mut w, &mut view, b"Kind", b"alpha 3");
    check_mode(w.shown(&mut view), &[b"alpha 3", b"job 1"], &[b"All 6"], &[UNTITLED, OTHER, FIRST, CLOSE]);
    choose(&mut w, &mut view, b"Kind", b"zebra 2");
    check_mode(w.shown(&mut view), &[b"All 6"], &[b"All 6"], STATE_ORDER);

    choose(&mut w, &mut view, b"State", b"idle 1");
    choose(&mut w, &mut view, b"State", b"stuck 2");
    check_mode(w.shown(&mut view), &[b"All 6"], &[b"stuck 2", b"idle 1"], &[UNTITLED, BUMPED, IDLE]);
    choose(&mut w, &mut view, b"Kind", b"job 1");
    choose(&mut w, &mut view, b"Kind", b"alpha 3");
    check_mode(w.shown(&mut view), &[b"alpha 3", b"job 1"], &[b"stuck 2", b"idle 1"], &[UNTITLED]);
    choose(&mut w, &mut view, b"State", b"All 6");
    check_mode(w.shown(&mut view), &[b"alpha 3", b"job 1"], &[b"All 6"], &[UNTITLED, OTHER, FIRST, CLOSE]);
    for name in [b"idle 1".as_slice(), b"running 3", b"stuck 2"] {
        choose(&mut w, &mut view, b"State", name);
    }
    check_mode(w.shown(&mut view), &[b"alpha 3", b"job 1"], &[b"All 6"], &[UNTITLED, OTHER, FIRST, CLOSE]);

    choose(&mut w, &mut view, b"State", b"idle 1");
    let tree = w.shown(&mut view);
    check_mode(tree, &[b"alpha 3", b"job 1"], &[b"idle 1"], &[]);
    assert!(contains(tree, b"No task matches."));
    assert_eq!(census_list(tree), list_id, "even an empty selection keeps the list node");
    let address = shown_address(&w.press(&mut view, Role::Button, b"Show all"));
    w.go(address);
    check_mode(w.shown(&mut view), &[b"All 6"], &[b"All 6"], STATE_ORDER);

    choose(&mut w, &mut view, b"Kind", b"alpha 3");
    choose(&mut w, &mut view, b"State", b"idle 1");
    choose(&mut w, &mut view, b"State", b"running 3");
    choose(&mut w, &mut view, b"Kind", b"All 6");
    check_mode(w.shown(&mut view), &[b"All 6"], &[b"running 3", b"idle 1"], &[OTHER, FIRST, CLOSE, IDLE]);

    spectrum[4].chip.phase = c::Phase::Running;
    spectrum[4].chip.details.phase = running();
    w.window(list, &spectrum);
    w.deliver(counts, census_summary(0));
    let tree = w.shown(&mut view);
    knob(tree, b"State", &[b"All 6", b"stuck 2", b"running 4", b"idle 0"], &[b"running 4", b"idle 0"]);
    choose(&mut w, &mut view, b"State", b"idle 0");
    knob(w.shown(&mut view), b"State", &[b"All 6", b"stuck 2", b"running 4"], &[b"running 4"]);

    choose(&mut w, &mut view, b"Kind", b"job 1");
    let stuck = shown_address(&w.press(&mut view, Role::Button, STUCK));
    let Address::Tasks { task, view: ref picks, .. } = stuck else { panic!("a list address") };
    assert_eq!(task, None);
    assert!(picks.kinds.is_empty());
    assert_eq!(picks.states.as_ref(), [d::pages::tasks::Phase::Stuck]);
    w.go(stuck.clone());
    order(&rows(w.shown(&mut view)), &[UNTITLED, BUMPED]);
    let row_address = shown_address(&w.press(&mut view, Role::Link, UNTITLED));
    assert_eq!(row_address, Address::Tasks { project: f::PROJECT, task: Some(19), view: picks.clone(), raw: false });
    w.go(row_address);
    w.go(tasks_address(None));
    order(&rows(w.shown(&mut view)), &[UNTITLED, BUMPED, OTHER, FIRST, IDLE, CLOSE]);
    let path = address::print(&stuck, w.root.pages().me(w.root.client())).expect("listed project path");
    w.step(Event::Returned { place: address::parse(&path) });
    assert_eq!(w.root.pages().address(), &stuck);
    order(&rows(w.shown(&mut view)), &[UNTITLED, BUMPED]);
}

fn census_list(tree: &Tree) -> NodeId {
    let mut list = None;
    for node in tree.nodes() {
        if node.role == Role::List && node.styles.as_slice().contains(&crate::look::WORK_ROWS) {
            assert_eq!(list.replace(node.id), None, "one census list");
        }
    }
    list.expect("census list")
}

fn only_kind_and_state(tree: &Tree) {
    let mut labels = List::uncapped();
    for node in tree.nodes() {
        if node.styles.as_slice().contains(&crate::look::TASKS_KNOB) {
            assert_eq!(node.role, Role::Group);
            labels.push(node.name.as_deref().expect("knob has a name")).unwrap();
        }
    }
    assert_eq!(labels.as_slice(), [b"Kind".as_slice(), b"State"]);
}

fn assert_no_list_status(tree: &Tree) {
    let nodes = tree.nodes();
    for (at, node) in nodes.iter().enumerate() {
        if node.role == Role::Main {
            let end = at.checked_add(usize::try_from(node.size).unwrap()).unwrap();
            for part in nodes.get(at..end).expect("Tasks main subtree") {
                assert_ne!(part.role, Role::Status, "no Tasks status line");
            }
            return;
        }
    }
    panic!("Tasks main");
}

#[test]
fn tasks_draws_one_keyed_list_in_state_kind_and_number_order() {
    let (mut w, list, _, mut spectrum) = census();
    let mut view = f::view_of(f::browser_words());
    let tree = w.shown(&mut view);
    let before = rows(tree);
    only_kind_and_state(tree);
    order(&before, STATE_ORDER);
    assert!(f::find(tree, Role::Heading { level: 1 }, b"3 running, 3 not running.").is_some());
    assert!(f::find(tree, Role::Heading { level: 2 }, b"Running").is_none());
    let list_id = census_list(tree);
    assert!(contains(tree, b"40 s"));
    w.tasks_window(list, &spectrum[..1], true);
    let tree = w.shown(&mut view);
    assert_eq!(rows(tree), before, "the cut retains keyed rows in place");
    assert_eq!(census_list(tree), list_id);
    assert_no_list_status(tree);

    spectrum[3].chip.details.details.observation = Some(c::ChipObservation {
        channel: Token::new(1),
        work: c::ChipWork::Writing,
        since: w.env.wall,
        reported_at: w.env.wall,
        started: None,
    });
    w.window(list, &spectrum);
    let tree = w.shown(&mut view);
    assert_eq!(rows(tree), before);
    assert!(contains(tree, b"writing"));
    assert_eq!(census_list(tree), list_id);
    assert_no_list_status(tree);

    let mut terminal = f::view();
    only_kind_and_state(w.shown(&mut terminal));
    let mut print = skein_ui_text::Print::new(&terminal.limits().tree).expect("terminal bounds");
    skein_ui_text::render(terminal.tree(), b"temper", None, &mut print);
    let text = print.text.as_slice();
    let statements = [
        "alpha · Task 19, untitled · It stopped making progress. · stuck · 40 s\n",
        "zebra · Bumped · It stopped making progress. · stuck · 47 s\n",
        "alpha · Other agent · running · 40 s\n",
        "alpha · First agent · writing · running · 20 s\n",
        "job · Close: settle the branch before it lands · close · running · 40 s\n",
        "zebra · Between turns · waits for your next message · idle · 40 s\n",
    ];
    let mut start = 0;
    for words in statements {
        let at = skein_lib::bytes::find_from(text, words.as_bytes(), start);
        assert!(at.is_some(), "missing ordered row {words:?}");
        start = at.unwrap().checked_add(words.len()).unwrap();
    }
    for (group, chip) in [(b"Kind".as_slice(), b"alpha 3".as_slice()), (b"State", b"running 3")] {
        let tree = w.shown(&mut terminal);
        let node = chip_node(tree, group, chip);
        let label_line = skein_lib::bytes::concat(&[b"\n", group, b"\n"]);
        let (node, act) = f::terminal_command(terminal.tree(), &terminal.limits().tree, node, chip, &label_line);
        let action = crate::act(&mut terminal, node, act).unwrap();
        let to = shown_address(&w.step(Event::Act { action }));
        w.go(to);
    }
    order(&rows(w.shown(&mut terminal)), &[OTHER, FIRST]);

    w.env.now = Time::from_nanos(60 * SECOND);
    w.env.wall = Wall::from_nanos(9 * SECOND);
    let mut out = Queue::uncapped();
    d::fire(&mut w.root, &w.env, &mut out);
    assert!(out.is_empty(), "clock ticks draw, not read");
    assert!(contains(w.shown(&mut view), b"1 min"), "age advances after a backward wall step");
}

#[test]
fn tasks_a_cut_or_unavailable_census_is_not_a_no_match() {
    let mut w = World::new();
    let view = address::TasksView { kinds: Box::new([b"gone".as_slice().into()]), ..address::TasksView::all() };
    let (list, counts) = handles(&w.go(Address::Tasks { project: f::PROJECT, task: None, view, raw: false }));
    let mut view = f::view_of(f::browser_words());
    w.deliver(counts, census_summary(1));
    let tree = w.shown(&mut view);
    assert!(contains(tree, "Reading tasks…".as_bytes()));
    assert!(!contains(tree, b"No task matches."));

    let out = w.tasks_window(list, &[row(4, b"", b"job", running())], true);
    let mut read = None;
    for request in &out {
        if let Some(Down::Read { read: token, what: Readable::Jig(c::Read::Tasks { query, .. }) }) = down(request)
            && query.phase == Some(c::PhaseClass::Working)
        {
            assert_eq!(read.replace(*token), None);
        }
    }
    let read = read.expect("cut starts paging");
    let tree = w.shown(&mut view);
    assert_no_list_status(tree);
    order(&rows(tree), &[]);
    assert!(f::find(tree, Role::Button, b"Show all").is_none());
    assert!(!contains(tree, b"No task matches."));
    knob(tree, b"Kind", &[b"All 6", b"gone"], &[b"gone"]);
    knob(tree, b"State", STATE_CHIPS, &[b"All 6"]);
    w.answer(read, c::ReadResult::None(c::ReadNone::Unknown));
    let tree = w.shown(&mut view);
    assert!(contains(tree, b"Tasks are unavailable."));
    assert!(!contains(tree, b"No task matches."));
    assert!(f::find(tree, Role::Button, b"Show all").is_none());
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
    initial_activity_in(w, task, false)
}

fn initial_activity_in(w: &mut World, task: c::Task, raw: bool) -> Token {
    let address = Address::Tasks { project: f::PROJECT, task: Some(19), view: address::TasksView::all(), raw };
    let watch = detail_watch(&w.go(address));
    let out = w.deliver(watch, c::Delivery::Task(Box::new(task)));
    assert_eq!(out.len(), 1, "running task starts the committed reader, not a live run watch");
    take_read(&out, &c::Read::Activity { task: 19, before: None, thinking: true })
}

#[test]
fn tasks_detail_uses_the_stuck_sentence_without_the_generated_account() {
    let mut w = World::new();
    let watch = detail_watch(&w.go(tasks_address(Some(19))));
    let mut task = document(true);
    let mut hold = f::needs::held(Some(c::HoldCategory::EffectFailed)).task.hold.unwrap();
    hold.words = Some(f::needs::words(
        "An effect failed for good at entry 34. Held since 2026-12-06T00:41Z. Release it for its executor to decide afresh.",
    ));
    f::task::phase(&mut task, c::ChipPhase::Held { reason: hold.reason, revision: hold.revision });
    task.hold = Some(hold);
    w.deliver(watch, c::Delivery::Task(Box::new(task)));
    for view in [f::page_view(&w.root), f::browser_page_view(&w.root)] {
        let tree = view.tree();
        assert!(contains(tree, b"One of its steps failed and won't be retried on its own."));
        for technical in [b"An effect failed for good".as_slice(), b"Held since", b"executor"] {
            assert!(!contains(tree, technical));
        }
    }
}

#[test]
fn tasks_detail_shows_spend_only_with_budgets_on() {
    let (mut w, me) = World::with_me();
    let opened = w.go(tasks_address(Some(19)));
    let watch = detail_watch(&opened);
    let mut task = document(true);
    task.budget.numbers.spent = 932_847;
    w.deliver(watch, c::Delivery::Task(Box::new(task)));
    for budgets in [c::Budgets::On, c::Budgets::Off] {
        f::set_budgets(&mut w.root, me, budgets);
        for view in [f::page_view(&w.root), f::browser_page_view(&w.root)] {
            let tree = view.tree();
            assert!(f::find(tree, Role::Heading { level: 1 }, CLOSE).is_some());
            let visible = budgets == c::Budgets::On;
            assert_eq!(contains(tree, b"Spent"), visible);
            assert_eq!(contains(tree, b"932847"), visible);
        }
    }
}

#[test]
fn tasks_detail_head_names_the_task_and_only_the_kicker_links_back() {
    const LIST: &[u8] = b"/Shop/tasks?kind=alpha&state=running";
    const DETAIL: &[u8] = b"/Shop/tasks/19?kind=alpha&state=running";
    const KNOWN: &[u8] = "alpha · Task 19".as_bytes();
    let mut w = World::new();
    let watch = detail_watch(&w.step(Event::Went { place: address::parse(DETAIL) }));
    for view in [f::page_view(&w.root), f::browser_page_view(&w.root)] {
        detail_head(view.tree(), b"Task 19", false);
    }
    let mut selected = document(false);
    selected.requester = c::Requester::Person(w.root.pages().me(w.root.client()).unwrap().party.number);
    w.deliver(watch, c::Delivery::Task(Box::new(selected)));
    let print = terminal_text(&f::page_view(&w.root));
    assert!(skein_lib::bytes::find(&print, KNOWN).is_some());
    assert!(skein_lib::bytes::find(&print, "Asked by · you".as_bytes()).is_some());
    assert!(skein_lib::bytes::find(&print, b"Open task").is_none());
    for mut view in [f::page_view(&w.root), f::browser_page_view(&w.root)] {
        let tree = view.tree();
        let mut mains = 0_u32;
        let mut headings = 0_u32;
        for node in tree.nodes() {
            assert_ne!(node.role, Role::Dialog, "the addressed task is not a dialog");
            if node.role == Role::Main {
                mains += 1;
                assert!(node.styles.as_slice().contains(&crate::look::WORK_PAGE));
                assert!(node.styles.as_slice().contains(&crate::look::TASKS_DETAIL));
            }
            if node.role == (Role::Heading { level: 1 }) {
                headings += 1;
                assert_eq!(node.name.as_deref(), Some(b"Check release".as_slice()));
            }
        }
        assert_eq!((mains, headings), (1, 1));
        detail_head(tree, KNOWN, true);
        assert!(!has_style(tree, crate::look::TASKS_ROW));
        assert!(!contains(tree, b"Close task sheet"));
        let kickers = named_ids(tree, Role::Link, crate::look::WORK_KICKER);
        let (kicker, back) = kickers.get(0).expect("list kicker");
        assert!(kicker.ends_with(" · Tasks".as_bytes()));
        assert!(f::find(tree, Role::Link, b"Open task").is_none());
        assert!(f::find(tree, Role::Link, b"you").is_none());
        assert_eq!(crate::href(&mut view, *back, w.root.pages().me(w.root.client())).as_deref(), Some(LIST));
    }
}

#[test]
fn tasks_detail_head_shows_the_live_kind_and_mark() {
    const HEAD: &[u8] = "designer · Task 19".as_bytes();
    let (mut w, chip) = goal_census();
    let watch = detail_watch(&w.go(tasks_address(Some(chip.task))));
    let mut selected = document(false);
    selected.chip = chip;
    w.deliver(watch, c::Delivery::Task(Box::new(selected)));
    let terminal = f::page_view(&w.root);
    let browser = f::browser_page_view(&w.root);
    for view in [&browser, &terminal] {
        goal_kind_dot(detail_head(view.tree(), HEAD, true));
    }
    assert!(skein_lib::bytes::find(&terminal_text(&terminal), HEAD).is_some());
}

fn detail_head<'a>(tree: &'a Tree, words: &[u8], dot: bool) -> &'a Node {
    for (at, head) in tree.nodes().iter().enumerate() {
        if !head.styles.as_slice().contains(&crate::look::TASKS_DETAIL_HEAD) {
            continue;
        }
        assert_eq!(head.size, 2, "the head holds only the kind and number line");
        let kind = &tree.nodes()[at.checked_add(1).expect("one child")];
        assert_eq!(kind.role, Role::Text);
        assert!(kind.styles.as_slice().contains(&crate::look::TASKS_KIND));
        assert_eq!(kind.styles.as_slice().contains(&crate::look::HOME_TILE_KIND), dot);
        assert_eq!(f::node_text(tree, at).as_ref(), words);
        return kind;
    }
    panic!("task detail head missing");
}

#[test]
fn tasks_change_detail_keeps_facts_without_opening_a_run() {
    use temper_client_protocol_wire::{self as wire, v1 as w};
    let mut world = World::new();
    let watch = detail_watch(&world.go(tasks_address(Some(19))));
    let mut task = document(false);
    task.chip.executor = c::ChipExecutor::Procedure { connector: wire::FORGE, kind: 2 };
    task.result_contract = c::TaskContractDocument::Change { connector: wire::FORGE, kind: 1, words: 256 };
    task.requester = c::Requester::Person(world.root.pages().me(world.root.client()).unwrap().party.number);
    let out = world.deliver(watch, c::Delivery::Task(Box::new(task.clone())));
    let subject = d::forge::history::change_watching(f::PROJECT, 19).unwrap();
    let mut pull = None;
    for request in &out {
        if let Some(Down::Open { watch, subject: got, .. }) = down(request)
            && got == &subject
        {
            assert_eq!(pull.replace(*watch), None);
        }
    }
    let pull = pull.expect("keyed change watch");
    assert_eq!(out.len(), 1, "only the keyed change watch, no run or transcript");
    let mut view = f::browser_page_view(&world.root);
    detail_head(world.shown(&mut view), "change · Task 19".as_bytes(), true);
    assert!(contains(view.tree(), b"Running"));
    assert!(!contains(view.tree(), b"Pull request"));
    assert_work_fact(&world.root, b"Work", b"Check release", b"/work/19");
    let mut panel = f::panel::panel(19, w::Step::Checking);
    panel.owner = b"work".as_slice().into();
    panel.name = b"hello".as_slice().into();
    panel.pull = Some(w::Pull { number: 24, address: b"http://127.0.0.1:3000/work/hello/pulls/24".as_slice().into() });
    world.up(Up::FamilyDelivered {
        watch: pull,
        record: jig_client::Family {
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            bytes: wire::change_panel(&panel),
        },
        digest: [0; 32],
    });
    task.chip.phase = c::Phase::Done;
    task.chip.details.phase = c::ChipPhase::Ended;
    task.chip.details.details.ended_at = Some(Wall::from_nanos(60 * SECOND));
    task.chip.details.details.ending = Some(c::ChipEnding::Done(c::ResultValue::Change {
        kind: 1,
        part: c::Part { connector: wire::FORGE, kind: c::PartKind::Result, key: c::PartKey::Number(19) },
        words: f::goal::text(b"320b7e7"),
    }));
    world.deliver(watch, c::Delivery::Task(Box::new(task)));
    let shown = world.shown(&mut view);
    assert!(contains(shown, "Landed · 00:01".as_bytes()));
    assert!(contains(shown, b"Pull request #24"));
    assert!(!contains(shown, b"127.0.0.1"));
    for style in [crate::look::TASKS_TRANSCRIPT, crate::look::TASKS_RESULT] {
        assert!(!has_style(shown, style));
    }
}

#[test]
fn tasks_detail_links_work_even_when_the_titles_repeat() {
    const HEADING: &[u8] = b"Check release";
    const PIECE: u64 = 12;
    let mut w = World::new();
    let opened = w.go(tasks_address(Some(19)));
    let (list, _) = handles(&opened);
    w.window(list, &[way(PIECE, HEADING)]);
    let mut task = document(false);
    task.requester = c::Requester::Task(PIECE);
    w.deliver(detail_watch(&opened), c::Delivery::Task(Box::new(task)));
    assert_work_fact(&w.root, b"In", HEADING, b"/work/12");
    assert_work_fact(&w.root, b"Asked by", HEADING, b"/work/12");
}

#[test]
fn tasks_direct_ended_detail_resolves_its_requester_chain() {
    const PIECE: u64 = 12;
    const REQUESTER: u64 = 15;
    const PIECE_TITLE: &[u8] = b"Ship the release";
    const REQUESTER_TITLE: &[u8] = b"Plan the release";
    let mut w = World::new();
    let watch = detail_watch(&w.go(tasks_address(Some(19))));
    let out = w.up(Up::WatchEnded { watch, end: c::WatchEnd::Unknown });
    let retained = take_read(&out, &c::Read::Task { task: 19 });
    let mut task = document(false);
    task.chip.phase = c::Phase::Ended;
    task.chip.details.phase = c::ChipPhase::Ended;
    task.chip.details.details.ending = Some(c::ChipEnding::Done(c::ResultValue::Report(f::goal::text(b"Checked."))));
    task.requester = c::Requester::Task(REQUESTER);
    let out = w.reply(retained, c::ReadResult::Value(c::ReadValue::Task(Box::new(task))));
    let mut immediate = None;
    for request in &out {
        if let Some(Down::Read { read, what: Readable::Jig(c::Read::Task { task: REQUESTER }) }) = down(request) {
            assert_eq!(immediate.replace(*read), None);
        }
    }
    assert_work_fact(&w.root, b"Asked by", b"Task 15", b"/work/15");
    let immediate = immediate.expect("keyed requester read independent of the census delivery");
    let mut requester = document(false);
    requester.chip = change(REQUESTER, REQUESTER_TITLE).chip;
    requester.requester = c::Requester::Task(PIECE);
    requester.work = PIECE;
    let out = w.reply(immediate, c::ReadResult::Value(c::ReadValue::Task(Box::new(requester))));
    let parent = take_read(&out, &c::Read::Task { task: PIECE });
    let mut piece = document(false);
    piece.chip = row(PIECE, PIECE_TITLE, b"auditor", running()).chip;
    piece.flags.conversation = false;
    piece.work = PIECE;
    piece.recipes = Some(way_recipes());
    w.answer(parent, c::ReadResult::Value(c::ReadValue::Task(Box::new(piece))));
    assert_work_fact(&w.root, b"In", PIECE_TITLE, b"/work/12");
    assert_work_fact(&w.root, b"Asked by", REQUESTER_TITLE, b"/work/15");
    w.go(tasks_address(None));
    assert!(w.root.pages().tasks().unwrap().related_task(REQUESTER).is_none());
}

#[test]
fn tasks_job_keeps_the_link_to_the_piece_that_names_its_heading() {
    const GOAL: u64 = 12;
    const TITLE: &[u8] = b"Ship the release";
    let (mut w, me) = World::with_me();
    let mut person = w.root.pages().me(w.root.client()).unwrap().clone();
    let template = f::goals::template(jig_client::shapes::GOAL, b"goal", true);
    let label = template.label;
    person.projects.get_mut(0).unwrap().templates = List::from_boxed(Box::new([template]));
    f::deliver_me(&mut w.root, me, person);
    let opened = w.go(tasks_address(Some(19)));
    let (list, _) = handles(&opened);
    let mut goal = way(GOAL, TITLE);
    goal.label = label;
    w.window(list, &[goal]);
    let mut job = document(true);
    job.requester = c::Requester::Task(GOAL);
    job.work = GOAL;
    w.deliver(detail_watch(&opened), c::Delivery::Task(Box::new(job)));
    assert!(f::find(f::browser_page_view(&w.root).tree(), Role::Heading { level: 1 }, TITLE).is_some());
    assert_work_fact(&w.root, b"In", TITLE, b"/work/12");
    assert_work_fact(&w.root, b"Asked by", TITLE, b"/work/12");
}

fn assert_work_fact(root: &d::Domain, label: &[u8], name: &[u8], address: &[u8]) {
    for (mut view, terminal) in [(f::browser_page_view(root), false), (f::page_view(root), true)] {
        let tree = view.tree();
        let label_node = f::find(tree, Role::Text, label).expect("fact label");
        let label_at = node_at(tree, label_node);
        let at = label_at.checked_sub(1).unwrap();
        let fact = &tree.nodes()[at];
        assert!(fact.styles.as_slice().contains(&crate::look::TASKS_FACT));
        let end = at.checked_add(usize::try_from(fact.size).unwrap()).unwrap();
        let mut id = None;
        for node in &tree.nodes()[label_at..end] {
            if node.role == Role::Link {
                assert_eq!(node.name.as_deref(), Some(name));
                assert_eq!(id.replace(node.id), None);
            }
        }
        let id = id.expect("fact is a link");
        if terminal {
            let mut print = skein_ui_text::Print::new(&view.limits().tree).expect("terminal bounds");
            skein_ui_text::render(tree, b"temper", None, &mut print);
            let mut printed = false;
            for (index, numbered) in print.numbers.iter().enumerate() {
                if *numbered == id {
                    let decimal = skein_lib::Decimal::of(skein_lib::len_u64(index).checked_add(1).unwrap());
                    let words = skein_lib::bytes::concat(&[label, " · [".as_bytes(), decimal.as_bytes(), b"] ", name]);
                    printed = skein_lib::bytes::find(print.text.as_slice(), &words).is_some();
                    break;
                }
            }
            assert!(printed, "terminal gives the fact a numbered link");
        }
        assert_eq!(crate::href(&mut view, id, root.pages().me(root.client())).as_deref(), Some(address));
    }
}

#[test]
fn tasks_scrollport_owns_turns_in_both_modes_not_controls() {
    const COMMIT: u64 = 80;
    const SAID: &[u8] = b"Release checked.";
    for raw in [false, true] {
        let mut world = World::new();
        let read = initial_activity_in(&mut world, document(false), raw);
        let earlier = c::Cursor::new(b"previous".as_slice().into(), 64).unwrap();
        world.answer(read, page(&[activity(COMMIT, b"", &[c::Block::Text(run::text(SAID))])], Some(earlier)));
        let view = f::browser_page_view(&world.root);
        let tree = view.tree();
        let scroll = f::find(tree, Role::Region, b"Transcript turns").expect("named scrollport");
        let at = node_at(tree, scroll);
        let port = tree.nodes().get(at).expect("scrollport node");
        let end = at.checked_add(usize::try_from(port.size).unwrap()).unwrap();
        let turns = tree.nodes().get(at + 1..end).expect("scrollport children");
        assert!(port.styles.as_slice().contains(&crate::look::TASKS_TRANSCRIPT_SCROLL));
        for style in [crate::look::TASKS_TURN, crate::look::TASKS_AGE, crate::look::TASKS_TRANSCRIPT_TAIL] {
            assert!(has_style_in(turns, style));
        }
        for (role, words) in [
            (Role::Heading { level: 2 }, b"Transcript, as each turn commits".as_slice()),
            (Role::Button, b"Raw"),
            (Role::Button, b"Earlier turns"),
        ] {
            let control = f::find(tree, role, words).expect("control above the scrollport");
            assert!(node_at(tree, control) < at);
        }
        let latest = f::find(tree, Role::Button, "Latest ↓".as_bytes()).expect("browser scroll control");
        assert!(node_at(tree, latest) >= end);
    }
}

#[test]
fn tasks_raw_keeps_committed_input_words_and_calls_in_one_entry() {
    const INPUT: &[u8] = b"Check the release.\nUse the pinned version.";
    const SAID: &[u8] = b"I checked the release.\nHere is what I found.";
    let mut w = World::new();
    let read = initial_activity_in(&mut w, document(false), true);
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
    let earlier = c::Cursor::new(b"previous".as_slice().into(), 64).unwrap();
    w.answer(read, page(&[opaque, later, turn, admitted], Some(earlier)));
    let mut browser = f::view_of(f::browser_words());
    let tree = w.shown(&mut browser);
    let raw = f::find(tree, Role::Button, b"Raw").expect("Raw chip");
    let raw_at = node_at(tree, raw);
    let earlier_at = node_at(tree, f::find(tree, Role::Button, b"Earlier turns").expect("Earlier control"));
    assert!(raw_at < earlier_at);
    assert!(tree.nodes()[raw_at].styles.as_slice().contains(&crate::look::WORK_CHIP));
    assert!(tree.nodes()[raw_at].states.as_slice().contains(&State::Pressed));
    assert_eq!(crate::look::NAMES.style(crate::look::TASKS_TURN), Some(b"temper-tasks-turn".as_slice()));
    let turns = turn_ids(tree);
    assert_eq!(turns.len(), 2, "opaque-only turn leaves no visible entry");
    let entry = node_at(tree, *turns.get(0).expect("first turn"));
    assert_eq!(tree.nodes().get(entry).expect("first turn").key.expect("keyed anchor").a, 65);
    let disclosure = f::find(tree, Role::Disclosure, "person 23 · Check the release.…".as_bytes())
        .expect("the closed summary says who sent the clipped words");
    let disclosure = node_at(tree, disclosure);
    assert!(!tree.nodes().get(disclosure).expect("disclosure").states.as_slice().contains(&State::Expanded));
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

    let Some(d::Action::Pages(d::pages::Act::TasksRaw)) = crate::act(&mut browser, raw, Press::Press) else {
        panic!("Raw chip requests a mode replacement");
    };
    let mut terminal = f::view();
    w.shown(&mut terminal);
    let print = terminal_text(&terminal);
    assert_eq!(skein_lib::bytes::count(&print, b"Check the release.", 2), 1);
    for said in [
        "person 23 · Check the release.".as_bytes(),
        b"Use the pinned version.",
        b"I checked the release.",
        b"Here is what I found.",
        "read_file · guide.txt".as_bytes(),
        b"File not found.",
    ] {
        assert!(skein_lib::bytes::find(&print, said).is_some(), "terminal says {said:?}");
    }
}

fn failed_call(number: u64, tool: &[u8], input: &[u8], outcome: &[u8]) -> c::Block {
    let c::Block::Call(mut call) = run::call(number, tool, input, Some(outcome)) else { panic!("call fixture") };
    call.failed = true;
    c::Block::Call(call)
}

fn compact_run(tree: &Tree, name: &[u8], description: Option<&[u8]>, rows: &[(&[u8], bool)]) {
    let at = node_at(tree, f::find(tree, Role::Disclosure, name).expect("run disclosure"));
    let disclosure = &tree.nodes()[at];
    assert!(disclosure.styles.as_slice().contains(&crate::look::WORK_RUN));
    assert!(!disclosure.states.as_slice().contains(&State::Expanded));
    assert_eq!(disclosure.description.as_deref(), description);
    let end = at.checked_add(usize::try_from(disclosure.size).expect("subtree fits")).expect("subtree end fits");
    let mut expected = rows.iter();
    let mut has_failure = false;
    for node in &tree.nodes()[at..end] {
        if node.role == Role::Paragraph {
            let (name, failed) = expected.next().expect("no extra call row");
            assert_eq!(node.name.as_deref(), Some(*name));
            assert_eq!(node.styles.as_slice().contains(&crate::look::WORK_FAILED), *failed);
            has_failure |= failed;
        }
    }
    assert_eq!(expected.len(), 0, "every call has a row");
    assert_eq!(disclosure.styles.as_slice().contains(&crate::look::WORK_FAILED), has_failure);
}

#[test]
fn tasks_compact_keeps_the_long_run_name_and_failure_count_in_both_shells() {
    const COMMAND: &[u8] =
        b"run release-report --source <manifest> --include dependencies,checks,artifacts --format markdown";
    const DESCRIPTION: &[u8] = "1 failed · 2 s".as_bytes();
    use crate::words::accounts::join;
    let input = join(&[br#"{"command":""#, COMMAND, br#""}"#]);
    let name = join(&[b"Ran ", COMMAND]);
    let row = join(&[b"shell ", COMMAND, b": failed: Refused."]);
    let mut w = World::new();
    let read = initial_activity(&mut w, document(false));
    let before = activity(10, b"", &[c::Block::Text(run::text(b"I will check the release."))]);
    let called = activity(12, b"", &[failed_call(1, b"shell", &input, b"Refused.")]);
    w.answer(read, page(&[called, before], None));
    for view in [f::browser_page_view(&w.root), f::page_view(&w.root)] {
        let tree = view.tree();
        let runs = named_ids(tree, Role::Disclosure, crate::look::TASKS_RUN);
        order(&runs, &[&name]);
        let (_, run) = runs.get(0).expect("one compact disclosure");
        assert_eq!(tree.nodes()[node_at(tree, *run)].hint.as_deref(), Some(name.as_ref()));
        compact_run(tree, &name, Some(DESCRIPTION), &[(&row, true)]);
    }
    let print = terminal_text(&f::page_view(&w.root));
    let line = join(&[&name, b": ", DESCRIPTION]);
    assert_eq!(skein_lib::bytes::count(&print, &line, 2), 1);
}

#[test]
fn tasks_compact_runs_end_only_at_displayed_text() {
    const INPUT: &[u8] = b"Check the manifest.\nUse the pinned version.";
    const NAME: &[u8] = b"Ran 1 command, delegated, wrote the document";
    const FAILED: &[u8] = "1 failed · 10 s".as_bytes();
    let mut w = World::new();
    let read = initial_activity(&mut w, document(false));
    let first = activity(10, b"", &[run::call(2, b"shell", br#"{"command":"make check"}"#, Some(b"Checks passed."))]);
    let opaque = activity(15, b"", &[c::Block::Opaque { dialect: run::text(b"opaque dialect"), size: 77 }]);
    let second = activity(
        20,
        b"Hidden tool output for call 2",
        &[
            failed_call(2, b"delegate", br#"{"title":"Review the release"}"#, b"Delegation refused."),
            run::call(3, b"document", br#"{"action":"write"}"#, Some(b"Document saved.")),
        ],
    );
    let admission = incoming(25, 7, c::Requester::Person(23), INPUT);
    let mut joined = activity(30, b"", &[]);
    read_fences(&mut joined, Some(7), 7);
    let between = activity(
        42,
        b"",
        &[
            c::Block::Text(run::text(b"I checked the manifest.")),
            failed_call(2, b"report", b"{}", b"Report refused."),
            c::Block::Text(run::text(b"I will check again.")),
        ],
    );
    let tail = activity(50, b"", &[run::call(2, b"finish", b"{}", Some(b"Finished."))]);
    w.answer(read, page(&[tail, between, joined, admission, second, opaque, first], None));
    let mut browser = f::view_of(f::browser_words());
    let tree = w.shown(&mut browser);
    let raw = f::find(tree, Role::Button, b"Raw").expect("Raw chip");
    assert!(!tree.nodes()[node_at(tree, raw)].states.as_slice().contains(&State::Pressed));
    order(&named_ids(tree, Role::Disclosure, crate::look::WORK_RUN), &[NAME, b"report", b"Finished"]);
    compact_run(
        tree,
        NAME,
        Some(FAILED),
        &[
            (b"shell make check: Checks passed.", false),
            (b"delegate Review the release: failed: Delegation refused.", true),
            (b"document write: Document saved.", false),
        ],
    );
    let report = "1 failed · 12 s".as_bytes();
    compact_run(tree, b"report", Some(report), &[(b"report: failed: Report refused.", true)]);
    compact_run(tree, b"Finished", Some(b"8 s"), &[(b"finish: Finished.", false)]);
    let mut clocks = List::uncapped();
    for (at, node) in tree.nodes().iter().enumerate() {
        if node.styles.as_slice().contains(&crate::look::TASKS_TURN_CLOCK) {
            clocks.push(f::node_text(tree, at)).unwrap();
        }
    }
    let expected_clocks = [b"00:00:30", b"00:00:42", b"00:00:42"];
    assert_eq!(clocks.as_slice().len(), expected_clocks.len());
    for (said, expected) in clocks.iter().zip(expected_clocks) {
        assert_eq!(said.as_ref(), expected);
    }
    assert!(f::find(tree, Role::Disclosure, "person 23 · Check the manifest.…".as_bytes()).is_some());
    said_in_order(
        tree,
        &[
            b"Document saved.",
            b"00:00:30",
            INPUT,
            b"I checked the manifest.",
            b"Report refused.",
            b"I will check again.",
            b"Finished.",
            b"now",
        ],
    );
    for hidden in [b"opaque dialect".as_slice(), b"Hidden tool output"] {
        assert!(!contains(tree, hidden));
    }

    let mut terminal = f::view();
    w.shown(&mut terminal);
    let print = terminal_text(&terminal);
    for said in [
        NAME,
        FAILED,
        b"`shell` make check: Checks passed.",
        b"failed: Delegation refused.",
        "person 23 · Check the manifest.".as_bytes(),
        b"report: 1 failed",
        report,
        b"Finished: 8 s",
        b"Raw",
    ] {
        assert_eq!(skein_lib::bytes::count(&print, said, 2), 1, "terminal says {said:?} once");
    }
}

const THINKING: &[u8] = b"Checking the count\nA second line.";
const ONLY_THINKING: &[u8] = b"Recounting independently.";
const INPUT_TO_COUNT: &[u8] = b"Count the items.";
const COUNTED: &[u8] = b"I counted the items.";

fn with_thinking(mut row: c::DecodedActivityLine, words: &[u8]) -> c::DecodedActivityLine {
    // The usual fixture models the default decode. Add the display block after it.
    let c::TurnRead::Decoded(turn) = &mut row.decoded.as_mut().expect("archive").turn else {
        panic!("decoded activity")
    };
    let assistant = turn.messages.get_mut(0).expect("assistant message");
    let mut blocks = List::with_capacity(3);
    blocks.push(c::Block::Thinking(run::text(words))).unwrap();
    for block in &assistant.blocks {
        blocks.push(block.clone()).unwrap();
    }
    assistant.blocks = blocks;
    row
}

fn count_turns() -> [c::DecodedActivityLine; 6] {
    let input = incoming(10, 7, c::Requester::Person(23), INPUT_TO_COUNT);
    let mut counted = with_thinking(
        activity(
            20,
            b"",
            &[c::Block::Text(run::text(COUNTED)), run::call(1, b"report", b"{}", Some(b"Reported the count."))],
        ),
        b"**Checking the count**\nA second line.",
    );
    read_fences(&mut counted, Some(7), 7);
    let opaque = activity(25, b"", &[c::Block::Opaque { dialect: run::text(b"opaque dialect"), size: 77 }]);
    let check = activity(30, b"", &[run::call(1, b"check", b"{}", Some(b"Checked the count."))]);
    let thinking = with_thinking(activity(40, b"", &[]), ONLY_THINKING);
    let finish = activity(50, b"", &[run::call(1, b"finish", b"{}", Some(b"Finished the count."))]);
    [finish, thinking, check, opaque, counted, input]
}

fn thinking_ids(tree: &Tree) -> List<NodeId> {
    let mut ids = List::with_capacity(2);
    for (at, node) in tree.nodes().iter().enumerate() {
        if node.styles.as_slice().contains(&crate::look::TASKS_TURN_THINKING) {
            assert_eq!(node.role, Role::Disclosure);
            assert!(!node.states.as_slice().contains(&State::Expanded));
            assert_eq!(node.size, 2);
            let child = &tree.nodes()[at.checked_add(1).expect("one child")];
            assert_eq!(child.role, Role::Text);
            assert!(child.states.as_slice().contains(&State::ShownFolded));
            let expected = if ids.is_empty() { THINKING } else { ONLY_THINKING };
            assert_eq!(f::node_text(tree, at).as_ref(), expected);
            ids.push(node.id).expect("one disclosure per thinking turn");
        }
    }
    assert_eq!(ids.len(), 2, "one independently expandable disclosure per thinking turn");
    ids
}

fn check_count_transcript(tree: &Tree, raw: bool) {
    said_in_order(
        tree,
        &[
            INPUT_TO_COUNT,
            THINKING,
            COUNTED,
            b"Reported the count.",
            b"Checked the count.",
            b"00:00:40",
            ONLY_THINKING,
            b"Finished the count.",
            b"now",
        ],
    );
    assert!(!contains(tree, b"**Checking the count**"));
    assert!(!contains(tree, b"opaque dialect"));
    let turns = turn_ids(tree);
    if raw {
        assert_eq!(turns.len(), 4, "thinking-only and mixed turns are whole, along with two call turns");
        let mixed = f::node_text(tree, node_at(tree, turns.as_slice()[0]));
        for words in [b"00:00:20".as_slice(), INPUT_TO_COUNT, THINKING, COUNTED, b"Reported the count."] {
            assert!(skein_lib::bytes::find(&mixed, words).is_some());
        }
        assert_eq!(
            f::node_text(tree, node_at(tree, turns.as_slice()[2])).as_ref(),
            b"00:00:40Recounting independently."
        );
        assert!(!has_style(tree, crate::look::WORK_RUN));
    } else {
        let runs = named_ids(tree, Role::Disclosure, crate::look::WORK_RUN);
        assert_eq!(runs.len(), 2, "only the displayed thinking between calls splits the run");
        let first = f::node_text(tree, node_at(tree, runs.as_slice()[0].1));
        assert!(skein_lib::bytes::find(&first, b"Reported the count.").is_some());
        assert!(skein_lib::bytes::find(&first, b"Checked the count.").is_some());
        compact_run(tree, b"Finished", Some(b"10 s"), &[(b"finish: Finished the count.", false)]);
    }
}

fn check_thinking_print(print: &[u8]) {
    use skein_lib::bytes::{count, find};
    let start = find(print, b"Checking the count").expect("first thinking line");
    let rest = print.get(start..).unwrap();
    let (first, later) = rest.split_at_checked(find(rest, b"\n").expect("end of first line")).unwrap();
    assert_eq!(first, b"Checking the count");
    assert!(later.trim_ascii_start().starts_with(b"A second line.\n"));
    assert_eq!(count(print, b"Recounting independently.", 2), 1);
    assert!(find(print, b"**Checking the count**").is_none());
}

#[test]
fn tasks_draws_thinking_in_order_in_both_modes_and_keeps_disclosures_on_refresh() {
    for raw in [false, true] {
        let mut w = World::new();
        let out = w.go(Address::Tasks { project: f::PROJECT, task: Some(19), view: address::TasksView::all(), raw });
        let watch = detail_watch(&out);
        let mut task = document(false);
        task.activity = 50;
        let expect = c::Read::Activity { task: 19, before: None, thinking: true };
        let read = take_read(&w.deliver(watch, c::Delivery::Task(Box::new(task.clone()))), &expect);
        let rows = count_turns();
        w.answer(read, page(&rows, None));
        let mut browser = f::view_of(f::browser_words());
        let tree = w.shown(&mut browser);
        check_count_transcript(tree, raw);
        let ids = thinking_ids(tree);

        let mut terminal = f::view();
        assert_eq!(thinking_ids(w.shown(&mut terminal)).len(), 2, "the same disclosures in the line tree");
        let print = terminal_text(&terminal);
        check_thinking_print(&print);

        task.activity = 60;
        let read = take_read(&w.deliver(watch, c::Delivery::Task(Box::new(task))), &expect);
        let newest = activity(60, b"", &[c::Block::Text(run::text(b"The count is unchanged."))]);
        let mut refreshed = List::uncapped();
        refreshed.push(newest).unwrap();
        for row in rows {
            refreshed.push(row).unwrap();
        }
        w.answer(read, page(refreshed.as_slice(), None));
        let tree = w.shown(&mut browser);
        assert_eq!(thinking_ids(tree), ids, "refresh leaves each native disclosure at its original node");
        assert!(contains(tree, b"The count is unchanged."));
    }
}

#[test]
fn tasks_reasoning_is_one_expandable_summary_per_turn_in_both_modes() {
    const INPUT: &[u8] = b"Use the pinned count.";
    const HEADING: &[u8] = b"Checking the count";
    const SUMMARY: &[u8] = b"Checking the count\nThe table has three rows.";
    const AGAIN: &[u8] = b"Checking for duplicates.";
    const NOTE: &[u8] = b"The count is three.";
    let admitted = incoming(2, 1, c::Requester::Person(23), INPUT);
    let mut counted =
        activity(3, b"", &[c::Block::Text(run::text(NOTE)), run::call(1, b"count", b"{}", Some(b"Three rows."))]);
    read_fences(&mut counted, Some(1), 1);
    run::think(&mut counted, b"**Checking the count**\nThe table has three rows.");
    let mut reconsidered = activity(4, b"", &[]);
    run::think(&mut reconsidered, AGAIN);
    let confirmed = activity(5, b"", &[run::call(1, b"confirm", b"{}", Some(b"No duplicates."))]);
    let expected = [INPUT, HEADING, b"The table has three rows.", NOTE, b"Three rows.", AGAIN, b"No duplicates."];
    for raw in [false, true] {
        let mut w = World::new();
        let read = initial_activity_in(&mut w, document(false), raw);
        w.answer(read, page(&[confirmed.clone(), reconsidered.clone(), counted.clone(), admitted.clone()], None));
        let mut browser = f::view_of(f::browser_words());
        let tree = w.shown(&mut browser);
        said_in_order(tree, &expected);
        assert!(!contains(tree, b"**"));
        let mut summaries = [SUMMARY, AGAIN].into_iter();
        for (at, row) in tree.nodes().iter().enumerate() {
            if !row.styles.as_slice().contains(&crate::look::TASKS_TURN_THINKING) {
                continue;
            }
            let words = summaries.next().expect("at most one summary per turn");
            assert_eq!(row.role, Role::Disclosure);
            assert!(!row.states.as_slice().contains(&State::Expanded));
            assert_eq!(row.size, 2, "one shared folded and expanded text node");
            assert!(tree.nodes()[at + 1].states.as_slice().contains(&State::ShownFolded));
            assert_eq!(f::node_text(tree, at + 1).as_ref(), words);
        }
        assert_eq!(summaries.next(), None, "both summaries are present");
        if raw {
            assert!(!has_style(tree, crate::look::WORK_RUN));
            assert_eq!(turn_ids(tree).len(), 3, "including the summary-only turn");
        } else {
            order(&named_ids(tree, Role::Disclosure, crate::look::WORK_RUN), &[b"count", b"confirm"]);
            compact_run(tree, b"count", Some(b"3 s"), &[(b"count: Three rows.", false)]);
            compact_run(tree, b"confirm", Some(b"1 s"), &[(b"confirm: No duplicates.", false)]);
        }
        let mut terminal = f::view();
        w.shown(&mut terminal);
        let print = terminal_text(&terminal);
        let mut from = 0;
        for words in expected {
            let at = skein_lib::bytes::find_from(&print, words, from).expect("terminal says each line in order");
            assert_eq!(skein_lib::bytes::count(&print, words, 2), 1, "terminal does not repeat the summary");
            from = at + words.len();
        }
        assert_eq!(skein_lib::bytes::find(&print, b"**"), None);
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
        assert_eq!(turn_ids(tree).len(), if expected.is_some() { 2 } else { 1 });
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
fn tasks_raw_joins_earlier_input_without_displacing_the_retained_turn() {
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
    let read = initial_activity_in(&mut w, document(false), true);
    let earlier = c::Cursor::new(b"previous".as_slice().into(), 64).unwrap();
    w.answer(read, page(&[last.clone(), middle], Some(earlier.clone())));
    let mut view = f::view_of(f::browser_words());
    let tree = w.shown(&mut view);
    let transcript = transcript_id(tree);
    let turns = turn_ids(tree);
    assert_eq!(turns.len(), 2);
    assert!(f::find(tree, Role::Heading { level: 2 }, b"Transcript, as each turn commits").is_some());
    assert!(!contains(tree, b"Release build settled."));
    said_in_order(tree, &[b"00:01:05", b"read_file", b"report", b"check"]);
    let earlier = take_read(
        &w.press(&mut view, Role::Button, b"Earlier turns"),
        &c::Read::Activity { task: 19, before: Some(earlier), thinking: true },
    );
    assert_eq!(turn_ids(w.shown(&mut view)), turns, "earlier read leaves the current turns drawn");
    let more = c::Cursor::new(b"one more".as_slice().into(), 64).unwrap();
    w.answer(earlier, page(&[outgoing, admitted, lower, first], Some(more.clone())));
    let tree = w.shown(&mut view);
    assert_eq!(transcript_id(tree), transcript);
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
        &c::Read::Activity { task: 19, before: Some(more), thinking: true },
    );
    w.answer(earlier, page(&[oldest], None));
    let tree = w.shown(&mut view);
    assert!(f::find(tree, Role::Button, b"Earlier turns").is_none());
    assert!(!contains(tree, b"Checked."), "the tail is outside the bounded window");
    assert!(!has_style(tree, crate::look::TASKS_TRANSCRIPT_TAIL));
    let newer = take_read(
        &w.press(&mut view, Role::Button, b"Later turns"),
        &c::Read::ActivityBeside { task: 19, position: 65, side: c::Side::Later, thinking: true },
    );
    w.answer(newer, page(&[last], None));
    let tree = w.shown(&mut view);
    assert_eq!(transcript_id(tree), transcript);
    assert!(contains(tree, b"Checked."));
    assert!(f::find(tree, Role::Button, b"Later turns").is_none());
    assert!(has_style(tree, crate::look::TASKS_TRANSCRIPT_TAIL));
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

fn has_style(tree: &Tree, style: skein_ui::Style) -> bool {
    has_style_in(tree.nodes(), style)
}

fn has_style_in(nodes: &[Node], style: skein_ui::Style) -> bool {
    for node in nodes {
        if node.styles.as_slice().contains(&style) {
            return true;
        }
    }
    false
}

fn transcript_id(tree: &Tree) -> NodeId {
    let mut transcript = None;
    for node in tree.nodes() {
        assert_ne!(node.role, Role::Log, "the transcript is not an inner log");
        if node.styles.as_slice().contains(&crate::look::TASKS_TRANSCRIPT) {
            assert_eq!(node.role, Role::Region);
            assert_eq!(node.end_request, None, "activity doesn't command a log jump");
            assert_eq!(transcript.replace(node.id), None);
        }
    }
    transcript.expect("transcript region")
}

fn terminal_text(view: &crate::View) -> Box<[u8]> {
    let mut print = skein_ui_text::Print::new(&view.limits().tree).expect("terminal bounds");
    skein_ui_text::render(view.tree(), b"temper", None, &mut print);
    print.text.as_slice().into()
}

#[test]
fn tasks_job_detail_keeps_its_facts_when_the_row_leaves() {
    const FAILED: &[u8] = b"The close command refused the branch.";
    const SUCCEEDED: &[u8] = b"Completed";
    const UNAVAILABLE: &[u8] = b"result unavailable.";
    let results = [
        (Some(c::ChipEnding::Failed(f::goal::text(FAILED))), FAILED),
        (Some(c::ChipEnding::Done(c::ResultValue::Report(f::goal::text(b"The change is ready.")))), SUCCEEDED),
        (None, UNAVAILABLE),
    ];
    for (ending, expected) in results {
        let mut w = World::new();
        let (list, _) = handles(&w.go(tasks_address(None)));
        w.window(list, &[row(19, b"", b"job", running())]);
        let watch = detail_watch(&w.go(tasks_address(Some(19))));
        let mut task = document(true);
        task.budget.deadline = Some(Wall::from_nanos(900 * SECOND));
        let out = w.deliver(watch, c::Delivery::Task(Box::new(task.clone())));
        take_read(&out, &c::Read::Processes { task: 19, after: None });
        let mut view = f::view_of(f::browser_words());
        let tree = w.shown(&mut view);
        assert!(contains(tree, b"Once it ends: its result, or why it failed."));
        assert!(contains(tree, b"Unavailable"));
        assert!(!contains(tree, b"00:15"), "authority deadline is not the worker deadline");
        w.window(list, &[]);
        let out = w.up(Up::WatchEnded { watch, end: c::WatchEnd::SubjectEnded });
        let read = take_read(&out, &c::Read::Task { task: 19 });
        let tree = w.shown(&mut view);
        let heading = f::find(tree, Role::Heading { level: 1 }, CLOSE).expect("last authorized job facts stay");
        assert!(contains(tree, "Ended · reading result…".as_bytes()));
        let result = if let Some(ending) = ending {
            task.chip.phase = c::Phase::Ended;
            task.chip.details.phase = c::ChipPhase::Ended;
            task.chip.details.details.ending = Some(ending);
            c::ReadResult::Value(c::ReadValue::Task(Box::new(task)))
        } else {
            c::ReadResult::None(c::ReadNone::Gone)
        };
        w.answer(read, result);
        let tree = w.shown(&mut view);
        assert_eq!(f::find(tree, Role::Heading { level: 1 }, CLOSE), Some(heading));
        assert!(!contains(tree, b"Once it ends"));
        assert!(contains(tree, expected));
        assert!(!has_style(tree, crate::look::TASKS_TRANSCRIPT));
        assert!(w.root.pages().task_detail().unwrap().thread().is_none());
        let printed = terminal_text(&f::page_view(&w.root));
        for words in [CLOSE, expected] {
            assert!(skein_lib::bytes::find(&printed, words).is_some(), "terminal says {words:?}");
        }
    }
}
