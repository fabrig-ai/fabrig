//! Changes uses Work's grammar (temper/docs/design/client/forge/pages.md, Changes; temper/docs/design/client/pages/task.md, 3).
use super::fixtures as f;

use crate::{
    look,
    pages::changes::{LandingFacts, landing_line},
    words::Times,
};

use jig_client::{Down, Up, Watchable, contract as c};

use skein_lib::{List, Queue, Token, Wall};

use skein_ui::Role;

use temper_client_domain::{Address, Domain, Event, Place, Request};

use temper_client_protocol_wire::{self as wire, v1 as w};

const NOW: Wall = Wall::from_nanos(1_792_656_000_000_000_000);

const SIX_MIN_AGO: u64 = 1_792_655_640_000_000_000;

const MINUTE: u64 = 60_000_000_000;
const FIRST: u64 = 9;
const HOME_LANDING: u64 = 101;
const GOAL: u64 = 102;
const INSIDE_LANDING: u64 = 103;
const MILESTONE: u64 = 104;
const GOAL_TITLE: &[u8] = b"Work rows say what each part is doing";
const LAND_TITLE: &[u8] = b"Recover Claude chats when a worker lacks the saved session";
const INSIDE_TITLE: &[u8] = b"Settle goal 102's status.";

fn queue(repository: &[u8], branch: &[u8], count: u32, red: bool) -> w::ChangesQueue {
    let mut changes = List::with_capacity(32);
    for index in 0..count {
        changes
            .push(w::ChangesQueued {
                goal: None,
                chat: None,
                milestone: None,
                task: FIRST + u64::from(index),
                title: if index == 0 {
                    b"Store: policy record".as_slice().into()
                } else {
                    b"Another change".as_slice().into()
                },
                ready_since: SIX_MIN_AGO,
                checks_since: if index == 0 { Some(SIX_MIN_AGO) } else { None },
            })
            .unwrap();
    }
    w::ChangesQueue {
        batch: List::with_capacity(0),
        waiting: 0,
        home: false,
        way: w::Way::Queue,
        in_flight: None,
        repository: repository.into(),
        branch: branch.into(),
        red,
        changes,
    }
}

fn panel(queues: &[w::ChangesQueue], more: u32, landed: bool, landing: &[u8]) -> w::ChangesPanel {
    let mut rows = List::with_capacity(32);
    for row in queues {
        rows.push(row.clone()).unwrap();
    }
    let mut recent = List::with_capacity(8);
    if landed {
        recent
            .push(w::ChangesLanded {
                work: None,
                goal: None,
                chat: None,
                milestone: None,
                signed: List::with_capacity(8),
                commit: [0xab; 32],
                default_branch: true,
                task: 80,
                title: b"A landed change".as_slice().into(),
                at: SIX_MIN_AGO,
            })
            .unwrap();
    }
    w::ChangesPanel {
        catching_up: None,
        landed_default: recent.clone(),
        landed_default_more: 0,
        landed_signoffs: None,
        project: f::PROJECT,
        landing: landing.into(),
        queues: rows,
        more,
        landed: recent,
        landed_more: 14,
        attending: List::with_capacity(0),
        attending_more: 0,
    }
}

fn event(root: &mut Domain, event: Event) -> Queue<Request> {
    let mut out = Queue::uncapped();
    temper_client_domain::step(
        root,
        &skein_lib::Env { now: skein_lib::Time::ZERO, wall: NOW, limits: f::domain_limits() },
        event,
        &mut out,
    );
    out
}

fn up(root: &mut Domain, up: Up) -> Queue<Request> {
    event(root, Event::Client { event: jig_client::Event::Up { up } })
}

struct Opened {
    root: Domain,
    changes: Token,
    roots: Token,
    ways: Token,
}

impl Opened {
    fn new() -> Self {
        let limits = f::domain_limits();
        let (mut root, _, _) = f::root_at(Address::Accounts, &limits);
        let out = event(&mut root, Event::Went { place: Place::Address(Address::Changes { project: f::PROJECT }) });
        let changes_subject =
            temper_client_domain::forge::changes::watch(f::PROJECT, &limits.forge).expect("requested fixture watch");
        let ways_subject = temper_client_domain::pages::project_ways::watch(f::PROJECT, &limits.forge)
            .expect("requested fixture watch");
        let mut changes = None;
        let mut roots = None;
        let mut ways = None;
        for request in &out {
            if let Request::Unlinked {
                request: jig_client::UnlinkedRequest::Down { down: Down::Open { watch, subject, .. } },
            } = request
            {
                if *subject == changes_subject {
                    changes = Some(*watch);
                } else if *subject == ways_subject {
                    ways = Some(*watch);
                } else if let Watchable::Jig(c::Subject::Tasks { query, .. }) = subject
                    && query.work_roots
                {
                    roots = Some(*watch);
                }
            }
        }
        let mut page = Self {
            root,
            changes: changes.expect("requested fixture watch"),
            roots: roots.expect("requested fixture watch"),
            ways: ways.expect("requested fixture watch"),
        };
        for watch in [page.changes, page.roots, page.ways] {
            up(&mut page.root, Up::Watched { watch, event: c::WatchEvent::Opened });
        }
        page
    }

    fn show(&mut self, panel: &w::ChangesPanel) {
        show(&mut self.root, self.changes, panel);
    }

    fn roots(&mut self, rows: &[c::TaskLine]) {
        up(
            &mut self.root,
            Up::Watched {
                watch: self.roots,
                event: c::WatchEvent::Delivered(c::Delivery::Tasks(Box::new(c::Tasks {
                    rows: List::from_boxed(rows.into()),
                    more: false,
                    live_tail: None,
                    ended_mark: 0,
                }))),
            },
        );
    }

    fn ways(&mut self, names: &[&[u8]]) {
        let panel = temper_fixtures::client_documents::offered_ways(f::PROJECT, names);
        f::home::deliver_ways(&mut self.root, self.ways, &panel);
    }
}

fn opened() -> (Domain, Token) {
    let mut page = Opened::new();
    page.roots(&[]);
    page.ways(&[]);
    (page.root, page.changes)
}

fn show(root: &mut Domain, watch: Token, panel: &w::ChangesPanel) -> Queue<Request> {
    up(
        root,
        Up::FamilyDelivered {
            watch,
            record: jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::changes_panel(panel),
            },
            digest: [0; 32],
        },
    )
}

fn view(root: &Domain, browser: bool) -> crate::View {
    let words = if browser { f::browser_words() } else { f::words() };
    let limits = crate::Limits::of(&f::domain_limits(), &words).unwrap();
    let mut view = crate::View::new(&limits, &f::domain_limits(), words, f::FORGE);
    crate::build(&mut view, root, NOW, &mut Queue::uncapped());
    view
}

fn main_words(root: &Domain) -> Box<[u8]> {
    f::main_text(view(root, true).tree())
}

fn contains(text: &[u8], words: &str) -> bool {
    skein_lib::bytes::find(text, words.as_bytes()).is_some()
}

fn assert_line(panel: &w::ChangesPanel, expected: &[(&str, bool)]) {
    let mut red = List::uncapped();
    for queue in &panel.queues {
        if queue.red {
            red.push(queue.branch.as_ref()).unwrap();
        }
    }
    let parts = landing_line(&LandingFacts::panel(panel, red.as_slice()), &f::words(), &mut Times::new(NOW));
    assert_eq!(parts.len(), expected.len());
    for (part, (words, red)) in parts.iter().zip(expected) {
        assert_eq!(&*part.words, words.as_bytes());
        assert_eq!(part.red, *red);
    }
}

fn has_style(tree: &skein_ui::Tree, style: skein_ui::Style) -> bool {
    for node in tree.nodes() {
        if node.styles.as_slice().contains(&style) {
            return true;
        }
    }
    false
}

fn named<'a>(tree: &'a skein_ui::Tree, role: Role, name: &[u8]) -> &'a skein_ui::Node {
    for node in tree.nodes() {
        if node.role == role && node.name.as_deref() == Some(name) {
            return node;
        }
    }
    panic!("named node");
}

#[test]
fn changes_head_waits_for_all_three_answers_and_keeps_its_quiet_links() {
    let mut page = Opened::new();
    assert_pending(&page.root);
    let mut parts = panel(&[queue(b"owner/repo", b"main", 2, true)], 0, true, b"main");
    parts.queues.get_mut(0).expect("bounded fixture value").home = true;
    parts.landed_default.get_mut(0).expect("bounded fixture value").at = NOW.as_nanos() - 9 * MINUTE;
    parts.catching_up = Some(w::CatchingUp {
        fresh: 0,
        gathers: 0,
        ci: 0,
        goal_files: 0,
        lost_writers: 0,
        goal_branches: 6,
        uncertain: 2,
    });
    page.show(&parts);
    assert_pending(&page.root);
    page.roots(&[]);
    assert_pending(&page.root);
    page.ways(&[]);
    let mut view = view(&page.root, true);
    assert_eq!(skein_ui::outline::check(view.tree()), None);
    let tree = view.tree();
    let main = f::main_text(tree);
    named(tree, Role::Heading { level: 1 }, b"2 on the way.");
    let nav = named(tree, Role::Navigation, b"Other lists");
    assert!(nav.styles.as_slice().contains(&look::PIECE_ACTS));
    assert!(!has_style(tree, look::WORK_FILTERS));
    let facts = [
        "Shop · Changes",
        "main last moved 9 min ago",
        "main red",
        "Catching up: 6 goal-branch reads, 2 uncertain writes",
    ];
    in_order(&main, &facts);
    assert!(!contains(&main, "2 queued"));
    assert!(!contains(&main, "Each change is checked"));
    let mut red = false;
    for node in tree.nodes() {
        if node.styles.as_slice().contains(&look::FLIGHT_SIGNAL) && leaf(node) == Some(b"main red") {
            red = true;
        }
    }
    assert!(red);
    let mut shop = page.root.pages().me(page.root.client()).expect("signed-in fixture").clone();
    let project = shop.projects.get_mut(0).expect("the project whose name supplies the path");
    project.name = c::DocumentText::complete(c::Text::new(b"shop".as_slice().into(), 64).expect("short project name"));
    for (name, path) in [("Goals", "/shop/goals"), ("Waits", "/shop/waits")] {
        let id = named(view.tree(), Role::Link, name.as_bytes()).id;
        assert_eq!(crate::href(&mut view, id, Some(&shop)).as_deref(), Some(path.as_bytes()));
    }
}

fn assert_pending(root: &Domain) {
    let browser = view(root, true);
    let mut held = false;
    for node in browser.tree().nodes() {
        if node.role == (Role::Heading { level: 1 }) && node.styles.as_slice().contains(&look::WORK_HEADLINE) {
            assert!(node.name.is_none());
            held = true;
        }
    }
    assert!(held);
    for node in view(root, false).tree().nodes() {
        assert_ne!(node.role, Role::Heading { level: 1 });
    }
    assert!(!has_style(browser.tree(), look::PIECE_FACTS));
    assert!(!has_style(browser.tree(), look::WORK_SECTION));
}

fn in_order(text: &[u8], lines: &[&str]) {
    let mut remaining = text;
    for line in lines {
        let Some(position) = skein_lib::bytes::find(remaining, line.as_bytes()) else {
            panic!("missing or out of order: {line} in {}", str::from_utf8(text).expect("bounded fixture value"));
        };
        let after = position.checked_add(line.len()).expect("bounded fixture value");
        remaining = remaining.get(after..).expect("bounded fixture value");
    }
}

#[test]
fn landing_lines_cover_queued_landed_empty_and_red_with_no_queue() {
    for (count, landed, expected) in [
        (3, true, [("3 queued", false), ("last landed 6 min ago", false)].as_slice()),
        (3, false, [("3 queued", false)].as_slice()),
        (0, true, [("main last moved 6 min ago", false), ("nothing queued", false)].as_slice()),
        (0, false, [("nothing has landed yet", false)].as_slice()),
    ] {
        assert_line(&panel(&[queue(b"owner/repo", b"main", count, false)], 0, landed, b"main"), expected);
    }
    let red = panel(&[queue(b"owner/repo", b"main", 0, true)], 0, false, b"main");
    assert_line(&red, &[("nothing has landed yet", false), ("main red", true)]);
    let more = panel(&[queue(b"owner/repo", b"main", 1, false)], 11, false, b"main");
    assert_line(&more, &[("12 queued", false)]);
}

#[test]
fn landing_line_uses_the_newest_main_landing_not_the_newest_goal_branch_landing() {
    let mut panel = panel(&[], 0, true, b"main");
    let newest_main = panel.landed.get(0).unwrap().clone();
    let mut earlier_main = newest_main.clone();
    earlier_main.at = SIX_MIN_AGO.saturating_sub(60_000_000_000);
    earlier_main.task = 79;
    let mut goal_branch = newest_main.clone();
    goal_branch.at = NOW.as_nanos();
    goal_branch.task = 81;
    goal_branch.default_branch = false;
    panel.landed = List::from_boxed(Box::new([goal_branch.clone(), newest_main.clone(), earlier_main.clone()]));
    panel.landed_default = List::from_boxed(Box::new([newest_main, earlier_main]));
    assert_line(&panel, &[("main last moved 6 min ago", false), ("nothing queued", false)]);
    panel.landed = List::from_boxed(Box::new([goal_branch]));
    panel.landed_default = List::with_capacity(0);
    assert_line(&panel, &[("nothing has landed yet", false)]);
}

fn origin(task: u64, title: &[u8]) -> w::ChangeFrom {
    w::ChangeFrom { task, title: title.into() }
}

fn flight(member: u64, title: &[u8], step: w::LandingStep, since: u64) -> w::TrainLanding {
    w::TrainLanding {
        task: 61,
        member,
        title: title.into(),
        step,
        since,
        members: 0,
        round: 2,
        probe: None,
        ready_since: SIX_MIN_AGO,
        goal: None,
        chat: None,
        milestone: None,
    }
}

fn queue_fixture() -> w::ChangesPanel {
    let mut home = queue(b"owner/home", b"main", 2, false);
    home.home = true;
    home.way = w::Way::Turn;
    home.in_flight = Some(w::TrainLanding {
        members: 3,
        ..flight(HOME_LANDING, LAND_TITLE, w::LandingStep::Proving, ago(minutes(3)))
    });
    for (index, title, goal) in [(0, b"Land the goal".as_slice(), GOAL), (1, b"Land the unlisted goal".as_slice(), 399)]
    {
        let waiting = home.changes.get_mut(index).expect("bounded fixture value");
        waiting.title = title.into();
        waiting.goal = Some(origin(goal, GOAL_TITLE));
        waiting.milestone = Some(origin(MILESTONE, b"Milestone root"));
        waiting.checks_since = Some(NOW.as_nanos());
    }
    let mut inside = queue(b"owner/home", b"goal/102", 0, true);
    inside.way = w::Way::Turn;
    inside.in_flight = Some(w::TrainLanding {
        goal: Some(origin(GOAL, GOAL_TITLE)),
        ..flight(INSIDE_LANDING, INSIDE_TITLE, w::LandingStep::Telling, ago(20_000_000_000))
    });
    let mut forge = queue(b"owner/forge", b"default", 1, false);
    let checking = forge.changes.get_mut(0).expect("bounded fixture value");
    checking.title = b"First on forge".as_slice().into();
    checking.checks_since = Some(ago(minutes(2)));
    panel(&[inside, forge, home], 1, false, b"main")
}

#[test]
fn on_the_way_uses_train_order_and_the_members_ways_times_and_steps() {
    let mut page = Opened::new();
    page.roots(&[
        super::work::rooted(HOME_LANDING, LAND_TITLE, b"land"),
        super::work::rooted(GOAL, GOAL_TITLE, b"goal"),
        super::work::rooted(MILESTONE, b"Milestone root", b"milestone"),
    ]);
    page.ways(&[b"land", b"goal", b"change", b"milestone"]);
    let mut parts = queue_fixture();
    page.show(&parts);
    let view = view(&page.root, true);
    let tree = view.tree();
    named(tree, Role::Heading { level: 1 }, b"8 on the way.");
    named(tree, Role::Heading { level: 2 }, "On the way · 8".as_bytes());
    let main = f::main_text(tree);
    in_order(
        &main,
        &[
            "in landing order",
            str::from_utf8(LAND_TITLE).expect("bounded fixture value"),
            "Land the goal",
            "Land the unlisted goal",
            str::from_utf8(INSIDE_TITLE).expect("bounded fixture value"),
            "First on forge",
            "and 3 more",
        ],
    );
    assert!(!contains(&main, "goal/102 red"));
    assert_row(
        tree,
        &RowWords {
            title: LAND_TITLE,
            tag: Some((b"land", look::FLIGHT_WAY_1)),
            inside: None,
            age: b"3 min",
            status: b"checking",
            hint: b"its tests run on top of main; it lands when they pass.",
            colour: Some(look::FLIGHT_GOOD),
        },
    );
    assert_row(
        tree,
        &RowWords {
            title: INSIDE_TITLE,
            tag: Some((b"change", look::FLIGHT_WAY_3)),
            inside: Some(b" in Work rows say what each part is doing"),
            age: b"now",
            status: b"landing",
            hint: b"it passed; it is going into its branch.",
            colour: Some(look::FLIGHT_GOOD),
        },
    );
    for (title, tag, colour) in [
        (b"Land the goal".as_slice(), b"goal".as_slice(), look::FLIGHT_WAY_2),
        (b"Land the unlisted goal".as_slice(), b"milestone".as_slice(), look::FLIGHT_WAY_4),
    ] {
        assert_row(
            tree,
            &RowWords {
                title,
                tag: Some((tag, colour)),
                inside: None,
                age: b"6 min",
                status: b"queued",
                hint: b"it waits for the change ahead of it.",
                colour: None,
            },
        );
    }
    assert_row(
        tree,
        &RowWords {
            title: b"First on forge",
            tag: None,
            inside: None,
            age: b"2 min",
            status: b"checking",
            hint: b"its tests run on top of default; it lands when they pass.",
            colour: Some(look::FLIGHT_GOOD),
        },
    );
    let more = named(tree, Role::Paragraph, b"and 3 more");
    assert!(more.link.is_none());
    assert!(more.styles.as_slice().contains(&look::WORK_DAY_FOLD));
    for (browser, path) in [(true, b"/work/101".as_slice()), (false, b"/tasks/101".as_slice())] {
        let mut view = self::view(&page.root, browser);
        let id = named(view.tree(), Role::Link, LAND_TITLE).id;
        assert_eq!(crate::href(&mut view, id, page.root.pages().me(page.root.client())).as_deref(), Some(path));
    }
    parts.more = 0;
    page.show(&parts);
    named(self::view(&page.root, true).tree(), Role::Paragraph, b"and 2 more");
}

const BATCH_SECOND: u64 = 102;
const BATCH_THIRD: u64 = 103;
const NEXT_WAITER: u64 = 104;
const SECOND_TITLE: &[u8] = b"Second in the batch";
const THIRD_TITLE: &[u8] = b"Third in the batch";
const WAITING_TITLE: &[u8] = b"Waiting for the train";

fn train_row(task: u64, title: &[u8]) -> w::ChangesQueued {
    w::ChangesQueued {
        task,
        title: title.into(),
        ready_since: SIX_MIN_AGO,
        checks_since: None,
        goal: None,
        chat: None,
        milestone: None,
    }
}

fn proving_home(members: u16, batch: &[w::ChangesQueued], waiting: &[w::ChangesQueued]) -> w::ChangesQueue {
    let mut home = queue(b"owner/home", b"main", 0, false);
    home.home = true;
    home.way = w::Way::Turn;
    home.in_flight =
        Some(w::TrainLanding { members, ..flight(HOME_LANDING, LAND_TITLE, w::LandingStep::Proving, ago(minutes(3))) });
    home.batch = List::from_boxed(batch.into());
    home.changes = List::from_boxed(waiting.into());
    home.waiting = home.changes.len();
    home
}

#[test]
fn a_proving_batch_draws_each_member_before_the_waiters() {
    const MEMBERS: u16 = 3;
    let home = proving_home(
        MEMBERS,
        &[train_row(BATCH_SECOND, SECOND_TITLE), train_row(BATCH_THIRD, THIRD_TITLE)],
        &[train_row(NEXT_WAITER, WAITING_TITLE)],
    );
    let (mut root, watch) = opened();
    show(&mut root, watch, &panel(&[home], 0, false, b"main"));
    let view = view(&root, true);
    let tree = view.tree();
    named(tree, Role::Heading { level: 1 }, b"4 on the way.");
    let text = f::main_text(tree);
    in_order(
        &text,
        &[str::from_utf8(LAND_TITLE).unwrap(), "Second in the batch", "Third in the batch", "Waiting for the train"],
    );
    assert!(!has_style(tree, look::WORK_DAY_FOLD));
    for title in [LAND_TITLE, SECOND_TITLE, THIRD_TITLE] {
        assert_row(
            tree,
            &RowWords {
                title,
                tag: None,
                inside: None,
                age: b"3 min",
                status: b"checking",
                hint: b"its tests run on top of main; it lands when they pass.",
                colour: Some(look::FLIGHT_GOOD),
            },
        );
    }
    assert_row(
        tree,
        &RowWords {
            title: WAITING_TITLE,
            tag: None,
            inside: None,
            age: b"6 min",
            status: b"queued",
            hint: b"it waits for the change ahead of it.",
            colour: None,
        },
    );
}

#[test]
fn the_fold_counts_only_batch_members_without_a_row() {
    const MEMBERS: u16 = 4;
    let home = proving_home(MEMBERS, &[train_row(BATCH_SECOND, SECOND_TITLE)], &[]);
    let (mut root, watch) = opened();
    show(&mut root, watch, &panel(&[home], 0, false, b"main"));
    let text = main_words(&root);
    in_order(&text, &[str::from_utf8(LAND_TITLE).unwrap(), "Second in the batch", "and 2 more"]);
}

#[test]
fn a_batch_row_uses_its_goal_and_the_landings_clock() {
    const MEMBERS: u16 = 2;
    let mut row = train_row(BATCH_SECOND, SECOND_TITLE);
    row.goal = Some(origin(GOAL, GOAL_TITLE));
    let mut goal = proving_home(MEMBERS, &[row], &[]);
    goal.home = false;
    goal.branch = b"goal/102".as_slice().into();
    let mut page = Opened::new();
    page.roots(&[]);
    page.ways(&[b"change"]);
    for (since, age) in [(ago(minutes(3)), b"3 min".as_slice()), (0, b"6 min".as_slice())] {
        goal.in_flight.as_mut().unwrap().since = since;
        page.show(&panel(core::slice::from_ref(&goal), 0, false, b"main"));
        assert_row(
            view(&page.root, true).tree(),
            &RowWords {
                title: SECOND_TITLE,
                tag: Some((b"change", look::FLIGHT_WAY_1)),
                inside: Some(b" in Work rows say what each part is doing"),
                age,
                status: b"checking",
                hint: b"its tests run on top of its goal's branch; it lands when they pass.",
                colour: Some(look::FLIGHT_GOOD),
            },
        );
    }
}

struct RowWords<'a> {
    title: &'a [u8],
    tag: Option<(&'a [u8], skein_ui::Style)>,
    inside: Option<&'a [u8]>,
    age: &'a [u8],
    status: &'a [u8],
    hint: &'a [u8],
    colour: Option<skein_ui::Style>,
}

fn leaf(node: &skein_ui::Node) -> Option<&[u8]> {
    Some(&node.text.get(0)?.text)
}

#[expect(clippy::manual_find, reason = "the step subset uses loops instead of closure-based searches")]
fn styled(nodes: &[skein_ui::Node], style: skein_ui::Style) -> Option<&skein_ui::Node> {
    for node in nodes {
        if node.styles.as_slice().contains(&style) {
            return Some(node);
        }
    }
    None
}

fn assert_row(tree: &skein_ui::Tree, expected: &RowWords<'_>) {
    for (index, line) in tree.nodes().iter().enumerate() {
        if !line.styles.as_slice().contains(&look::FLIGHT_LINE) {
            continue;
        }
        let end = index
            .checked_add(usize::try_from(line.size).expect("bounded fixture value"))
            .expect("bounded fixture value");
        let row = tree.nodes().get(index..end).expect("bounded fixture value");
        let link = styled(row, look::FLIGHT_LINK).expect("bounded fixture value");
        if link.name.as_deref() != Some(expected.title) {
            continue;
        }
        assert_eq!(link.hint.as_deref(), Some(expected.title));
        let tag = styled(row, look::FLIGHT_TAG);
        if let Some((name, colour)) = expected.tag {
            let tag = tag.expect("tag from the way");
            assert_eq!(tag.hint.as_deref(), Some(name));
            assert!(tag.styles.as_slice().contains(&colour));
        } else {
            assert!(tag.is_none());
        }
        let inside = match styled(row, look::WORK_DAY_INSIDE) {
            Some(inside) => inside.name.as_deref(),
            None => None,
        };
        assert_eq!(inside, expected.inside);
        let age = styled(row, look::FLIGHT_COUNT).expect("bounded fixture value");
        assert_eq!(age.hint.as_deref(), Some(expected.age));
        let state = styled(row, look::FLIGHT_STATE).expect("bounded fixture value");
        assert_eq!(leaf(state), Some(expected.status));
        assert_eq!(state.hint.as_deref(), Some(expected.hint));
        if let Some(colour) = expected.colour {
            assert!(state.styles.as_slice().contains(&colour));
        }
        return;
    }
    panic!("missing row: {}", str::from_utf8(expected.title).expect("bounded fixture value"));
}

#[test]
fn loading_ended_and_empty_keep_only_the_changes_head() {
    let mut page = Opened::new();
    assert_pending(&page.root);
    up(&mut page.root, Up::WatchEnded { watch: page.changes, end: c::WatchEnd::NotServed });
    let text = main_words(&page.root);
    assert!(contains(&text, "Shop · Changes"));
    assert!(contains(&text, "Shown on the forge."));
    assert!(!has_style(view(&page.root, true).tree(), look::WORK_SECTION));
    let (mut root, watch) = opened();
    show(&mut root, watch, &panel(&[], 0, false, b"main"));
    let view = view(&root, true);
    named(view.tree(), Role::Heading { level: 1 }, b"Nothing on the way.");
    assert!(contains(&f::main_text(view.tree()), "nothing has landed yet"));
    assert!(!has_style(view.tree(), look::WORK_SECTION));
}

#[test]
fn changes_has_work_current_in_the_rail_but_no_phone_tab() {
    let (mut root, watch) = opened();
    show(&mut root, watch, &panel(&[], 0, false, b"main"));
    let view = view(&root, true);
    for (index, node) in view.tree().nodes().iter().enumerate() {
        if node.styles.as_slice().contains(&look::RAIL_NAV) || node.styles.as_slice().contains(&look::TABBAR) {
            let end = index.checked_add(usize::try_from(node.size).unwrap()).unwrap();
            for row in &view.tree().nodes()[index..end] {
                if row.role == Role::Link {
                    assert_ne!(row.name.as_deref(), Some(b"Changes".as_slice()));
                    let work = row.name.as_deref() == Some(b"Work".as_slice());
                    assert!(!work || node.styles.as_slice().contains(&look::RAIL_NAV));
                    assert_eq!(row.states.as_slice().contains(&skein_ui::State::Current), work);
                }
            }
        }
    }
}

#[test]
fn a_changes_task_bar_opens_with_its_projects_changes_breadcrumb() {
    let mut task = f::task::document();
    task.chip.task = FIRST;
    task.chip.executor = c::ChipExecutor::Procedure { connector: f::FORGE + 1, kind: 1 };
    task.chip.details.details.procedure =
        Some(c::Part { connector: f::FORGE, kind: c::PartKind::Procedure, key: c::PartKey::Number(FIRST) });
    let (mut root, token) = f::task::supplied_root_watching(task.clone(), false);
    let mut me = root.pages().me(root.client()).unwrap().clone();
    me.projects.get_mut(1).unwrap().project = task.project;
    f::deliver_me(&mut root, Token::new(0), me);
    task.chip.executor = c::ChipExecutor::Procedure { connector: f::FORGE, kind: 1 };
    up(&mut root, Up::Watched { watch: token, event: c::WatchEvent::Delivered(c::Delivery::Task(Box::new(task))) });
    let mut view = view(&root, true);
    let mut bar = None;
    for (index, node) in view.tree().nodes().iter().enumerate() {
        if node.styles.as_slice().contains(&look::PAGEBAR) {
            bar = Some(index);
        }
    }
    let first = view.tree().nodes().get(bar.unwrap().checked_add(1).unwrap()).unwrap();
    assert_eq!(first.role, Role::Link);
    assert_eq!(first.name.as_deref(), Some(b"Changes".as_slice()));
    let id = first.id;
    assert_eq!(
        crate::href(&mut view, id, root.pages().me(root.client())).as_deref(),
        Some(b"/Second/changes".as_slice())
    );
}

#[test]
fn held_and_probing_keep_their_own_states_and_step_times() {
    let (mut root, watch) = opened();
    let mut train = queue(b"work/hello", b"main", 0, false);
    train.home = true;
    train.way = w::Way::Turn;
    let title = b"In flight";
    for (step, since, age, status, hint, colour) in [
        (
            w::LandingStep::Held,
            0,
            b"6 min".as_slice(),
            b"held".as_slice(),
            b"it stopped and waits for someone to look at it.".as_slice(),
            Some(look::FLIGHT_SIGNAL),
        ),
        (
            w::LandingStep::Probing,
            NOW.as_nanos() - MINUTE,
            b"1 min".as_slice(),
            b"searching".as_slice(),
            b"its batch failed; temper is finding which change broke it.".as_slice(),
            None,
        ),
    ] {
        train.in_flight = Some(flight(51, title, step, since));
        show(&mut root, watch, &panel(&[train.clone()], 0, false, b"main"));
        assert_row(view(&root, true).tree(), &RowWords { title, tag: None, inside: None, age, status, hint, colour });
    }
}

#[test]
fn recent_landings_group_main_by_piece_and_fold_goal_changes_separately() {
    let (mut root, watch) = opened();
    let mut parts = panel(&[], 0, true, b"");
    let sample = parts.landed_default.get(0).expect("bounded fixture value").clone();
    let piece = w::WorkLanding { piece: origin(98, b"Piece that landed"), inside: Some(origin(99, b"A part of it")) };
    parts.landed_default = List::uncapped();
    parts.landed = List::uncapped();
    for index in 0..10_u8 {
        let mut row = sample.clone();
        row.task = row.task.checked_add(u64::from(index)).expect("fixture task fits");
        row.at = row.at.checked_sub(minutes(index)).expect("within the current hour");
        row.title = numbered(b"Main change ", index);
        if index < 2 {
            row.work = Some(piece.clone());
        }
        parts.landed_default.push(row).expect("bounded fixture value");
    }
    for index in 0..8_u8 {
        let mut row = sample.clone();
        row.task = 301_u64.checked_add(u64::from(index)).expect("fixture task fits");
        row.title = numbered(b"Goal change ", index);
        row.goal = Some(origin(GOAL, GOAL_TITLE));
        row.default_branch = false;
        row.commit = [0xcd; 32];
        row.at = if index == 0 {
            NOW.as_nanos() + MINUTE
        } else {
            sample.at.checked_sub(minutes(index)).expect("within the current hour")
        };
        parts.landed.push(row).expect("bounded fixture value");
    }
    parts.landed_more = 99;
    show(&mut root, watch, &parts);
    let view = view(&root, true);
    let tree = view.tree();
    let main = f::main_text(tree);
    named(tree, Role::Heading { level: 2 }, "Landed, last 24 h · 9".as_bytes());
    in_order(
        &main,
        &[
            "into landing, newest first",
            "Piece that landed",
            "in A part of it",
            "abababa",
            "Landed inside goals",
            "each into its goal's branch, newest first",
            "07:53",
            "Goal change 1",
            "in Work rows say what each part is doing",
        ],
    );
    assert!(!contains(&main, "cdcdcdc"));
    assert!(!contains(&main, "Goal change 0"));
    assert!(!contains(&main, "Main change 1"));
    for (name, row) in [("1 more in the last 24 hours", "Main change 9"), ("1 more", "Goal change 7")] {
        let id = named(tree, Role::Disclosure, name.as_bytes()).id;
        for (index, node) in tree.nodes().iter().enumerate() {
            if node.id == id {
                assert!(contains(&f::node_text(tree, index), row));
                break;
            }
        }
    }
}

fn numbered(prefix: &[u8], index: u8) -> Box<[u8]> {
    skein_lib::bytes::concat(&[prefix, skein_lib::Decimal::of(u64::from(index)).as_bytes()])
}

fn minutes(count: u8) -> u64 {
    u64::from(count).checked_mul(MINUTE).expect("fixture minutes fit")
}

fn ago(nanos: u64) -> u64 {
    NOW.as_nanos().checked_sub(nanos).expect("fixture age is within the epoch")
}
