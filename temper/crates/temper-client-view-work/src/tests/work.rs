//! Work's three read lists, five filters and both shells (client/pages/README.md).
mod refusals;

use super::{chats, fixtures as f};

use crate::{
    bindings::Bindings,
    look,
    pages::work,
    words::{Times, Words},
};

use jig_client::{Down, Readable, Readout, Up, Watchable, contract as c};

use skein_lib::{List, Queue, Time, Token, Wall};

use skein_ui::{Builder, Fraction, Role, State, Tree};

use temper_client_domain::{
    Action, Address, Domain, Event, GoalsFilter, Place, Request, WorkFilter,
    pages::{
        Act,
        work::{Card, Item, Landed, Work},
    },
};

use temper_client_protocol_wire::{self as wire, v1 as w};
use w::Record;

const NOW: Wall = Wall::from_nanos(1_792_656_000_000_000_000);

const RECENT: u64 = 1_792_655_640_000_000_000;

const GOAL: u64 = 1;

const CHAT: u64 = 3;

const DRAFT: u64 = 4;

const QUEUED_GOAL: u64 = 11;

const QUEUED_CHAT: u64 = 12;

const INDEPENDENT: u64 = 13;

const LANDED: u64 = 14;

fn list<T: Clone>(rows: &[T]) -> List<T> {
    List::from_boxed(rows.into())
}

fn text(value: &[u8]) -> c::DocumentText {
    c::DocumentText::complete(c::Text::new(value.into(), 1024).unwrap())
}

fn line(task: u64, title: &[u8]) -> c::TaskLine {
    let mut line = chats::line();
    line.chip.task = task;
    line.chip.title = text(title);
    line.last_activity = Wall::from_nanos(RECENT);
    line
}

fn limits() -> temper_client_domain::Limits {
    let mut limits = f::domain_limits();
    // The small whole project opens its lists together.
    limits.client.domain.handles = 64;
    limits.client.domain.text = 1024;
    limits.client.domain.long_text = 1024;
    limits.client.domain.turn_text = 1024;
    limits.client.domain.reads = 32;
    limits.client.exchanges = 32;
    limits
}

struct Fixture {
    root: Domain,
    out: Queue<Request>,
    goals: Token,
    needs: Token,
    chats: Token,
    changes: Token,
    status: Token,
    me: Token,
    milestones: Option<Token>,
    answers: List<Up>,
}

impl Fixture {
    fn new() -> Self {
        let (mut root, me, ..) = f::root_at_with_values(
            Address::Models { project: f::PROJECT },
            &limits(),
            b"Shop",
            None,
            None,
            None,
            Some(&[]),
            true,
        );
        let mut frame = root.pages().me(root.client()).unwrap().clone();
        let mut goal = f::goals::named_template(jig_client::shapes::GOAL, b"goal", b"Separate goals", true);
        goal.label = 8;
        let mut chat = f::goals::template(jig_client::shapes::CHAT, b"chat", false);
        chat.label = 7;
        frame.projects.get_mut(0).unwrap().templates = list(&[chat, goal]);
        f::deliver_me(&mut root, me, frame);
        let mut fixture = Self {
            root,
            out: Queue::uncapped(),
            goals: Token::new(0),
            needs: Token::new(0),
            chats: Token::new(0),
            changes: Token::new(0),
            status: Token::new(0),
            me,
            milestones: None,
            answers: List::uncapped(),
        };
        fixture.go(Address::Work { project: f::PROJECT, filter: WorkFilter::All });
        for request in &fixture.out {
            if let Request::Unlinked {
                request: jig_client::UnlinkedRequest::Down { down: Down::Open { watch, subject, .. } },
            } = request
            {
                match subject {
                    Watchable::Jig(c::Subject::Tasks { query, .. }) => {
                        if query.tracked == Some(true) {
                            fixture.goals = *watch;
                        } else {
                            fixture.chats = *watch;
                        }
                    }
                    Watchable::Family { .. } => {
                        if Some(subject.clone())
                            == temper_client_domain::forge::changes::watch(f::PROJECT, &limits().forge)
                        {
                            fixture.changes = *watch;
                        } else if Some(subject.clone())
                            == temper_client_domain::forge::status::watch(f::PROJECT, &limits().forge)
                        {
                            fixture.status = *watch;
                        }
                    }
                    Watchable::Jig(c::Subject::Inbox { project: Some(f::PROJECT), .. }) => fixture.needs = *watch,
                    Watchable::Jig(_) => {}
                }
            }
        }
        assert_ne!(fixture.goals, fixture.chats);
        assert_ne!(fixture.needs, Token::new(0), "project needs watch");
        fixture
    }
    fn event(&mut self, event: Event) {
        temper_client_domain::step(
            &mut self.root,
            &skein_lib::Env { now: Time::ZERO, wall: NOW, limits: limits() },
            event,
            &mut self.out,
        );
    }
    fn up(&mut self, up: Up) {
        self.answers.push(up.clone()).unwrap();
        self.event(Event::Client { event: jig_client::Event::Up { up } });
    }
    fn go(&mut self, address: Address) {
        self.event(Event::Went { place: Place::Address(address) });
    }
    fn answer(&mut self, read: Token, value: c::ReadValue) {
        self.up(Up::ReadDone { read, result: Readout::Jig(c::ReadResult::Value(value)) });
    }
    fn live(&mut self, watch: Token, rows: &[c::TaskLine]) {
        self.up(Up::Watched {
            watch,
            event: c::WatchEvent::Delivered(c::Delivery::Tasks(Box::new(c::Tasks {
                live_tail: None,
                ended_mark: 0,
                rows: list(rows),
                more: false,
            }))),
        });
    }
    fn cut_list(&mut self, watch: Token, label: u32, head: &[c::TaskLine], tail: &[c::TaskLine]) {
        self.up(Up::Watched {
            watch,
            event: c::WatchEvent::Delivered(c::Delivery::Tasks(Box::new(c::Tasks {
                live_tail: Some([1; 32]),
                ended_mark: 0,
                rows: list(head),
                more: true,
            }))),
        });
        for (phase, rows) in [
            (c::PhaseClass::Working, head),
            (c::PhaseClass::Waiting, tail),
            (c::PhaseClass::Held, &[]),
            (c::PhaseClass::Closing, &[]),
        ] {
            let reads = self.reads();
            let mut found = None;
            for (read, what) in &reads {
                if let c::Read::Tasks { query, .. } = what
                    && query.label == Some(label)
                    && query.phase == Some(phase)
                {
                    assert!(found.replace(*read).is_none());
                }
            }
            self.answer(
                found.expect("live read for cut watch"),
                c::ReadValue::Tasks(Box::new(c::TaskPage {
                    ended_mark: 0,
                    live: list(rows),
                    live_after: None,
                    ended: c::EndedGroup::None,
                })),
            );
        }
    }
    fn reads(&mut self) -> Box<[(Token, c::Read)]> {
        let mut reads = List::uncapped();
        while let Some(request) = self.out.pop() {
            if let Request::Unlinked {
                request: jig_client::UnlinkedRequest::Down { down: Down::Read { read, what: Readable::Jig(what) } },
            } = request
            {
                reads.push((read, what)).unwrap();
            }
        }
        reads.into_boxed()
    }
    fn empty_needs(&mut self) {
        self.up(Up::Watched {
            watch: self.needs,
            event: c::WatchEvent::Delivered(c::Delivery::Inbox(Box::new(temper_fixtures::client_documents::inbox(
                List::with_capacity(0),
                0,
                c::Count { value: 0, limited: false },
                0,
                false,
            )))),
        });
    }
    fn populate(&mut self, full: bool) {
        self.populate_named(full, None);
    }
    fn populate_named(&mut self, full: bool, title: Option<&[u8]>) {
        let mut goal = line(GOAL, title.unwrap_or(b"membership-handoff"));
        goal.label = 8;
        goal.tracked = Some(1);
        goal.delegates_done = 6;
        goal.delegates_total = 9;
        goal.budget.numbers.spent = 31;
        goal.budget.numbers.budget = 50;
        goal.parts = list(&[goal_part(3, 1)]);
        self.live(self.goals, if full { core::slice::from_ref(&goal) } else { &[] });
        let mut draft = line(DRAFT, title.unwrap_or(b"Read barriers"));
        draft.parts = list(&[temper_fixtures::client_documents::chat_part(Some(b"Read barriers"))]);
        let chat_lines = [line(CHAT, title.unwrap_or(b"The comment is stale")), draft];
        self.live(self.chats, if full { &chat_lines } else { &[] });
        for (read, what) in self.reads() {
            if let c::Read::Tasks { .. } = what {
                self.answer(
                    read,
                    c::ReadValue::Tasks(Box::new(c::TaskPage {
                        ended_mark: 0,
                        live: List::uncapped(),
                        live_after: None,
                        ended: c::EndedGroup::None,
                    })),
                );
            } else if let c::Read::Notes { .. } | c::Read::Inbox { .. } = what {
                panic!("Work rows read no notes or inbox pages");
            }
        }
        self.empty_needs();
        let goal_title = title.unwrap_or(b"membership-handoff");
        let mut queued = List::with_capacity(3);
        if full {
            for (task, title) in [
                (QUEUED_GOAL, title.unwrap_or(b"Witness retention")),
                (QUEUED_CHAT, title.unwrap_or(b"Comment rewritten")),
                (INDEPENDENT, title.unwrap_or(b"Witness rejoin test")),
            ] {
                queued
                    .push(w::ChangesQueued {
                        goal: if task == QUEUED_GOAL { Some(origin(GOAL, goal_title)) } else { None },
                        chat: if task == QUEUED_CHAT { Some(origin(CHAT, b"chat")) } else { None },
                        milestone: None,
                        task,
                        title: title.into(),
                        ready_since: RECENT,
                        checks_since: None,
                    })
                    .unwrap();
            }
        }
        let landed = if full {
            list(&[w::ChangesLanded {
                goal: Some(origin(GOAL, goal_title)),
                chat: None,
                milestone: None,
                signed: List::with_capacity(8),
                commit: [0xab; 32],
                default_branch: true,
                task: LANDED,
                title: title.unwrap_or(b"Handoff states").into(),
                at: RECENT,
            }])
        } else {
            List::with_capacity(0)
        };
        let panel = w::ChangesPanel {
            catching_up: None,
            landed_default: landed.clone(),
            landed_default_more: 0,
            landed_signoffs: None,
            project: f::PROJECT,
            landing: b"main".as_slice().into(),
            queues: list(&[w::ChangesQueue {
                waiting: 0,
                home: false,
                way: w::Way::Queue,
                in_flight: None,
                repository: b"owner/repo".as_slice().into(),
                branch: b"main".as_slice().into(),
                red: full,
                changes: queued,
            }]),
            more: 0,
            landed,
            landed_more: 0,
            attending: List::with_capacity(0),
            attending_more: 0,
        };
        self.up(Up::FamilyDelivered {
            watch: self.changes,
            record: jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::changes_panel(&panel),
            },
            digest: [0; 32],
        });
    }
    fn open_milestones(&mut self) -> Token {
        let mut me = self.root.pages().me(self.root.client()).unwrap().clone();
        let templates = &mut me.projects.get_mut(0).unwrap().templates;
        let mut template = templates.get(1).unwrap().clone();
        template.number = temper_client_domain::milestones::TEMPLATE;
        template.label = 9;
        *templates = list(&[templates.get(0).unwrap().clone(), templates.get(1).unwrap().clone(), template]);
        self.up(Up::Watched { watch: self.me, event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(me))) });
        for request in &self.out {
            if let Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down {
                        down: Down::Open { watch, subject: Watchable::Jig(c::Subject::Tasks { query, window }), .. },
                    },
            } = request
                && query.label == Some(9)
                && *window > 1
            {
                self.milestones = Some(*watch);
                return *watch;
            }
        }
        panic!("milestone list watch");
    }
    fn serve_milestone(
        &mut self,
        own: &c::TaskLine,
        live: &[c::TaskLine],
        ended: &[c::TaskLine],
        whole: bool,
        totals: Option<&w::MilestoneTotals>,
    ) {
        let mut own = own.clone();
        if let Some(totals) = totals {
            let mut goals = List::uncapped();
            for line in live.iter().chain(ended) {
                goals.push((line.clone(), None)).unwrap();
            }
            own.parts = list(&[f::milestones::part(whole.then_some(NOW), totals.clone(), goals.as_slice(), 0)]);
        }
        // The opening ended page is still its own read, never a drawn milestone's.
        let mut requests = List::uncapped();
        while let Some(request) = self.out.pop() {
            if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down } } = request {
                requests.push(down).unwrap();
            }
        }
        for request in requests.into_boxed() {
            match request {
                Down::Read { read, what: Readable::Jig(c::Read::Tasks { query, .. }) } => {
                    assert!(query.parent.is_none(), "no drawn goals query");
                    self.answer(
                        read,
                        ended_page(if query.label == Some(9) && own.chip.phase == c::Phase::Ended {
                            core::slice::from_ref(&own)
                        } else {
                            &[]
                        }),
                    );
                }
                Down::Read { what: Readable::Jig(c::Read::Task { .. }) | Readable::Family { .. }, .. } => {
                    panic!("no drawn document or totals read")
                }
                Down::Save { .. }
                | Down::Erase { .. }
                | Down::Send { .. }
                | Down::Open { .. }
                | Down::Continue { .. }
                | Down::Close { .. }
                | Down::Read { .. } => {}
            }
        }
        let listed = self.milestones.expect("milestone list watch");
        self.live(listed, if own.chip.phase == c::Phase::Ended { &[] } else { core::slice::from_ref(&own) });
    }
    fn press_tag(&mut self, task: u64, state: State) {
        let (tree, bindings) = self.tree(&f::browser_words());
        let tag = toggle_tag(&tree, &bindings, task);
        assert_eq!(tag.states.as_slice(), [state]);
        let action = bindings.decode(tag.binding.unwrap().token, skein_ui::Act::Press).unwrap();
        self.event(Event::Act { action });
    }
    fn tree(&self, words: &Words) -> (Tree, Bindings) {
        self.tree_at(words, &mut Times::new(NOW))
    }
    fn tree_at(&self, words: &Words, times: &mut Times) -> (Tree, Bindings) {
        let mut b = Builder::new(&f::tree_limits());
        let mut bindings = Bindings::new(f::tree_limits().bindings);
        b.open(Role::Page);
        work::main(&mut b, &self.root, words, &mut bindings, f::PROJECT, times);
        b.close();
        (b.finish(), bindings)
    }
}

fn has(tree: &Tree, value: &str) -> bool {
    skein_lib::bytes::find(&f::text(tree), value.as_bytes()).is_some()
}

fn styled(tree: &Tree, style: skein_ui::Style) -> Box<[&skein_ui::Node]> {
    let mut nodes = List::uncapped();
    for node in tree.nodes() {
        if node.styles.as_slice().contains(&style) {
            nodes.push(node).unwrap();
        }
    }
    nodes.into_boxed()
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "the project fixture checks goal, chat and unread landings across successive history deliveries"
)]
fn landed_day_names_the_goal_once_at_its_main_commit() {
    let mut page = Fixture::new();
    page.populate(false);
    let branch = w::ChangesLanded {
        goal: Some(origin(GOAL, b"The whole goal")),
        chat: None,
        milestone: None,
        signed: List::with_capacity(8),
        task: 21,
        title: b"Goal-branch implementation".as_slice().into(),
        at: RECENT,
        commit: [0x12; 32],
        default_branch: false,
    };
    let landing = w::ChangesLanded {
        goal: Some(origin(GOAL, b"The whole goal")),
        chat: None,
        milestone: None,
        signed: List::with_capacity(8),
        task: 22,
        title: b"Landing fallback".as_slice().into(),
        at: RECENT + 1,
        commit: [0xab; 32],
        default_branch: true,
    };
    let panel = w::ChangesPanel {
        catching_up: None,
        project: f::PROJECT,
        landing: b"main".as_slice().into(),
        queues: List::with_capacity(0),
        more: 0,
        landed: list(&[landing.clone(), branch]),
        landed_more: 0,
        landed_default: list(&[landing]),
        landed_default_more: 0,
        landed_signoffs: None,
        attending: List::with_capacity(0),
        attending_more: 0,
    };
    page.up(Up::FamilyDelivered {
        watch: page.changes,
        record: jig_client::Family {
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            bytes: wire::changes_panel(&panel),
        },
        digest: [0; 32],
    });
    let (tree, bindings) = page.tree(&f::words());
    assert!(has(&tree, "Landed, last 24 h · 1"), "counts main landings, not goal-branch changes");
    assert!(has(&tree, "One landed in the last 24 hours."));
    assert_eq!(styled(&tree, look::WORK_DAY_ROW).len(), 1);
    assert!(has(&tree, "The whole goal"));
    assert!(!has(&tree, "Goal-branch implementation"));
    assert!(!has(&tree, "Landing fallback"));
    assert!(has(&tree, "abababa"));
    assert!(!has(&tree, "landed into a goal branch"));
    let mut tasks = List::uncapped();
    for node in tree.nodes() {
        if let Some(link) = node.link
            && let Some(Action::Pages(Act::Go { address: Address::Task { task } })) =
                bindings.decode(link.token, skein_ui::Act::Press)
        {
            tasks.push(task).unwrap();
        }
    }
    assert_eq!(tasks.as_slice(), &[GOAL]);

    // Rows without a goal stay change rows; a named chat keeps its provenance.
    let mut parts = panel;
    let mut branches = List::with_capacity(2);
    for row in parts.landed.into_boxed() {
        let mut row = row;
        row.default_branch = false;
        branches.push(row).unwrap();
    }
    parts.landed = branches;
    let mut defaults = List::with_capacity(3);
    for (task, title, commit) in [(30, "Chat landing", 0x32), (31, "Unread landing", 0x45), (32, "Goal fallback", 0x67)]
    {
        defaults
            .push(w::ChangesLanded {
                goal: None,
                chat: if task == 30 { Some(origin(CHAT, b"chat")) } else { None },
                milestone: None,
                signed: List::with_capacity(8),
                task,
                title: title.as_bytes().into(),
                at: RECENT,
                commit: [commit; 32],
                default_branch: true,
            })
            .unwrap();
    }
    parts.landed_default = defaults;
    let panel = parts;
    page.up(Up::FamilyDelivered {
        watch: page.changes,
        record: jig_client::Family {
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            bytes: wire::changes_panel(&panel),
        },
        digest: [0; 32],
    });
    let (tree, _) = page.tree(&f::words());
    assert!(has(&tree, "Landed, last 24 h · 3"));
    assert!(has(&tree, "Chat landing"));
    assert!(has(&tree, "Unread landing"));
    assert!(has(&tree, "Goal fallback"));
    assert!(has(&tree, "3232323"));
    assert!(has(&tree, "4545454"));
    assert!(has(&tree, "6767676"));
    assert!(!has(&tree, "landed into goal branches"));
}

fn heading_work(flight: u32, landed: u32) -> Work {
    let card = Card {
        goals: List::uncapped(),
        item: Item::Goal(GOAL),
        changes: List::uncapped(),
        attention: None,
        reds_owed: 0,
    };
    let mut work = Work::default();
    for _ in 0..flight {
        work.in_flight.push(card.clone()).unwrap();
    }
    for _ in 0..landed {
        work.landed
            .push(Landed {
                milestone: None,
                signed: None,
                item: Item::Goal(GOAL),
                change: LANDED,
                commit: [0xab; 32],
                at: NOW,
            })
            .unwrap();
    }
    work
}

#[test]
fn the_heading_counts_sections_in_words_then_digits_and_leaves_zero_parts_out() {
    for (flight, landed, expected) in [
        (0, 0, "Nothing in flight yet."),
        (1, 0, "One in flight."),
        (0, 1, "One landed this week."),
        (4, 23, "Four in flight, 23 landed this week."),
        (2, 3, "Two in flight, three landed this week."),
        (9, 0, "Nine in flight."),
        (10, 0, "10 in flight."),
    ] {
        assert_eq!(work::heading(&heading_work(flight, landed), &f::words()).as_ref(), expected.as_bytes());
    }
}

#[test]
fn work_omits_filters_and_the_other_pages_keep_their_current_filter() {
    let mut page = Fixture::new();
    page.populate(true);
    let (tree, _) = page.tree(&f::browser_words());
    assert!(styled(&tree, look::WORK_FILTERS).is_empty());
    assert!(styled(&tree, look::WORK_CHIP).is_empty());
    assert_eq!(styled(&tree, look::FLIGHT_LINE).len(), 3, "Work keeps its rows");
    let pages: [(Address, &str, Draw); 2] = [
        (Address::Goals { project: f::PROJECT, filter: GoalsFilter::Ended }, "Goals · 1", crate::pages::goals::main),
        (Address::Changes { project: f::PROJECT }, "Changes · 4", crate::pages::changes::main),
    ];
    for (address, current, draw) in pages {
        page.go(address);
        let mut b = Builder::new(&f::tree_limits());
        draw(
            &mut b,
            &page.root,
            &f::browser_words(),
            &mut Bindings::new(f::tree_limits().bindings),
            f::PROJECT,
            &mut Times::new(NOW),
        );
        let tree = b.finish();
        let selected = styled(&tree, look::WORK_CURRENT);
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].name.as_deref(), Some(current.as_bytes()));
    }
}

type Draw = fn(&mut Builder, &Domain, &Words, &mut Bindings, u32, &mut Times);

#[test]
fn work_intro_has_no_lede_on_any_filter() {
    let filters: [(Address, Draw); 3] = [
        (Address::Work { project: f::PROJECT, filter: WorkFilter::All }, work::main),
        (Address::Goals { project: f::PROJECT, filter: GoalsFilter::All }, crate::pages::goals::main),
        (Address::Changes { project: f::PROJECT }, crate::pages::changes::main),
    ];
    let mut page = Fixture::new();
    page.populate(true);
    for (address, draw) in filters {
        let controls = if let Address::Work { .. } = address { 0 } else { 1 };
        page.go(address);
        for words in [f::browser_words(), f::words()] {
            let mut b = Builder::new(&f::tree_limits());
            let mut bindings = Bindings::new(f::tree_limits().bindings);
            draw(&mut b, &page.root, &words, &mut bindings, f::PROJECT, &mut Times::new(NOW));
            let tree = b.finish();
            let intro = styled(&tree, look::WORK_INTRO);
            let text = subtree_text(&tree, intro[0]);
            assert!(skein_lib::bytes::find(&text, b"Everything on Shop").is_none());
            for style in [look::WORK_KICKER, look::WORK_HEADLINE, look::WORK_LANDING] {
                assert_eq!(styled(&tree, style).len(), 1);
            }
            assert_eq!(styled(&tree, look::WORK_FILTERS).len(), controls);
        }
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "inspect the numbered lines with the terminal's text renderer")]
fn terminal_numbers_one_line_per_piece_without_detail_or_a_bar() {
    let (page, _, _) = compact_flight();
    let (tree, _) = page.tree(&f::words());
    let mut print = skein_ui_text::Print::new(&f::tree_limits()).unwrap();
    skein_ui_text::render(&tree, b"temper", None, &mut print);
    let printed = core::str::from_utf8(print.text.as_slice()).unwrap();
    let mut lines = printed.lines().skip_while(|line| !line.contains("milestone ["));
    for value in [
        "milestone [1] Store shape · 2 reds · 2 / 8 · failed",
        "change [2] Witness rejoin test · repairing",
        "goal [3] membership-handoff · 1 red · 6 / 9 · waiting",
        "chat [4] The comment is stale · landing",
    ] {
        assert_eq!(lines.next().map(str::trim), Some(value), "one numbered line per piece");
    }
    assert!(styled(&tree, look::FLIGHT_TAG).is_empty());
    assert!(styled(&tree, look::FLIGHT_DETAIL).is_empty());
    assert!(styled(&tree, look::FLIGHT_BAR).is_empty());
    for absent in ["C4 running", "C5 waiting", "Six of nine tasks landed.", "Written by the goal", "Witness retention"]
    {
        assert!(!printed.contains(absent), "retired Work body: {absent}");
    }
}

fn subtree_text(tree: &Tree, node: &skein_ui::Node) -> Box<[u8]> {
    let mut text = List::uncapped();
    let mut taking = false;
    let mut left = node.size;
    for next in tree.nodes() {
        if core::ptr::eq(next, node) {
            taking = true;
        }
        if taking && left > 0 {
            for run in &next.text {
                for byte in &run.text {
                    text.push(*byte).unwrap();
                }
            }
            left = left.checked_sub(1).unwrap();
        }
    }
    text.into_boxed()
}

const M: u64 = 100;

fn milestone_line() -> c::TaskLine {
    let mut own = line(M, b"Store shape");
    own.budget.numbers.budget = 400;
    own.chip.details.details.executor =
        c::Executor::Procedure { connector: jig_client::shapes::RECURRING, code: jig_client::shapes::GATHERING };
    own
}
fn ended_page(rows: &[c::TaskLine]) -> c::ReadValue {
    c::ReadValue::Tasks(Box::new(c::TaskPage {
        ended_mark: 0,
        live: List::uncapped(),
        live_after: None,
        ended: c::EndedGroup::Rows { rows: list(rows), after: None, cut: false },
    }))
}
fn milestone_totals(done: u32, failed: u32, live: u32) -> w::MilestoneTotals {
    w::MilestoneTotals { task: M, done, failed, live, closed: 0, spent: 212, ended: None, last_landing: None, reds: 0 }
}
fn milestone_goal(task: u64, title: &[u8]) -> c::TaskLine {
    let mut line = line(task, title);
    line.requester = c::Requester::Task(M);
    line = f::milestones::in_milestone(line, M);
    line.label = 8;
    line.tracked = Some(1);
    line
}
fn waiting_goal(task: u64, title: &[u8], on: u64) -> c::TaskLine {
    let mut goal = milestone_goal(task, title);
    goal.chip.phase = c::Phase::Waiting;
    goal.chip.details.phase = c::ChipPhase::Waiting { dependencies: list(&[on]), more: false, holds: false };
    goal
}
fn ended_goal(task: u64, title: &[u8], ending: c::ChipEnding, at: u64) -> c::TaskLine {
    let mut line = milestone_goal(task, title);
    line.chip.phase = c::Phase::Ended;
    line.chip.details.phase = c::ChipPhase::Ended;
    line.chip.details.details.ending = Some(ending);
    line.ended_at = Some(Wall::from_nanos(at));
    line
}
fn family_part(bytes: Box<[u8]>) -> c::RowPart {
    c::RowPart::Value(jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes })
}

fn goal_part(live_tasks: u32, reds_owed: u32) -> c::RowPart {
    let part = w::GoalPart {
        report: Some(w::GoalReport { headline: b"Six of nine tasks landed.".as_slice().into(), at: RECENT }),
        milestone: None,
        own_branch: true,
        attention: None,
        closing: w::GoalClosing::None,
        reds_owed,
        live_tasks: Some(live_tasks),
    };
    family_part(part.encode(&w::CEILINGS).unwrap())
}

fn milestone_part(total: u32, goals: &[c::TaskLine]) -> w::MilestonePart {
    let mut totals = milestone_totals(2, 1, total.saturating_sub(4));
    totals.closed = 1;
    totals.reds = 2;
    let mut rows = List::uncapped();
    for row in goals {
        rows.push(w::MilestoneGoal { line: temper_fixtures::milestones::line_bytes(row), headline: None }).unwrap();
    }
    w::MilestonePart {
        whole: None,
        totals,
        goals: rows,
        more: 0,
        attention: Some(w::Attention::Failed(w::AttentionFailed { at: Some(RECENT) })),
        live_goals: None,
        waiting_goals: Some(total.saturating_sub(7)),
    }
}

fn compact_flight() -> (Fixture, c::TaskLine, [c::TaskLine; 2]) {
    let mut page = Fixture::new();
    page.open_milestones();
    page.populate(true);
    // Use two milestone goals in reversed delivery order. The first count is not derived from this cut.
    let mut running = milestone_goal(21, b"C4 running");
    running.delegates_total = 7;
    running.delegates_done = 5;
    let kids = [waiting_goal(25, b"C5 waiting", 21), running];
    let mut own = milestone_line();
    own.parts = list(&[family_part(milestone_part(8, &kids).encode(&w::CEILINGS).unwrap())]);
    page.serve_milestone(&own, &[], &[], false, None);

    let mut goal = line(GOAL, b"membership-handoff");
    goal.tracked = Some(1);
    goal.label = 8;
    goal.delegates_total = 9;
    goal.delegates_done = 6;
    goal.parts = list(&[goal_part(3, 1)]);
    goal.chip.phase = c::Phase::Waiting;
    goal.chip.details.phase = c::ChipPhase::Waiting { dependencies: list(&[M]), more: false, holds: false };
    page.live(page.goals, &[goal]);
    let temper_client_domain::pages::changes::State::Shown(panel) = page.root.pages().changes().unwrap().state() else {
        panic!("the seeded changes panel");
    };
    let mut panel = panel.clone();
    panel.landed_default = List::uncapped();
    panel.landed = List::uncapped();
    panel.attending = list(&[w::ChangesAttending {
        task: INDEPENDENT,
        title: b"Witness rejoin test".as_slice().into(),
        since: RECENT,
        attention: w::Attention::Repairing(w::AttentionRepairing { why: w::Reason::Ci }),
    }]);
    send_changes_panel(&mut page, &panel);
    page.out = Queue::uncapped();
    (page, own, kids)
}

fn toggle_tag<'a>(tree: &'a Tree, bindings: &Bindings, task: u64) -> &'a skein_ui::Node {
    for tag in styled(tree, look::FLIGHT_TAG) {
        if let Some(binding) = tag.binding
            && bindings.decode(binding.token, skein_ui::Act::Press)
                == Some(Action::Pages(Act::ToggleWorkRow { project: f::PROJECT, task }))
        {
            assert_eq!(tag.role, Role::Button);
            return tag;
        }
    }
    panic!("missing Work toggle for T{task}");
}

#[test]
fn compact_lines_keep_placement_and_use_homes_state_and_reds() {
    let (page, _, _) = compact_flight();
    let (tree, bindings) = page.tree(&f::browser_words());
    assert_eq!(skein_ui::outline::check(&tree), None);
    let rows = styled(&tree, look::FLIGHT_LINE);
    let tags = styled(&tree, look::FLIGHT_TAG);
    let states = styled(&tree, look::FLIGHT_STATE);
    let table = [
        (
            Address::Task { task: M },
            "milestone",
            look::WORK_MILESTONE,
            "failed",
            "one of its goals gave up and ended failed; someone decides whether to retry, drop or change it.",
            Some(look::FLIGHT_SIGNAL),
        ),
        (
            Address::Task { task: INDEPENDENT },
            "change",
            look::WORK_CODE,
            "repairing",
            "temper is handling a problem without waiting for someone outside the work.",
            None,
        ),
        (
            Address::Task { task: GOAL },
            "goal",
            look::WORK_AGENT,
            "waiting",
            "on other work it depends on, or for room to run.",
            Some(look::FLIGHT_MUTED),
        ),
        (
            Address::Chat { task: CHAT },
            "chat",
            look::WORK_PERSON,
            "landing",
            "all its work is built, and it is going into main.",
            Some(look::FLIGHT_GOOD),
        ),
    ];
    assert_eq!(rows.len(), table.len());
    assert_eq!(tags.len(), table.len());
    assert_eq!(states.len(), table.len());
    assert!(styled(&tree, look::FLIGHT_DETAIL).is_empty());
    for (index, (address, tag_word, tag_style, state_word, hint, color)) in table.into_iter().enumerate() {
        let tag = tags[index];
        assert_eq!(tag.styles.as_slice(), [look::FLIGHT_TAG, tag_style]);
        let name = title_link(&tree, &bindings, address.clone());
        assert!(subtree_contains(&tree, rows[index], name), "keep placement order");
        if let Address::Task { task: M | GOAL } = address {
            let Address::Task { task } = address else { unreachable!() };
            assert!(core::ptr::eq(toggle_tag(&tree, &bindings, task), tag));
            assert_eq!(tag.states.as_slice(), [State::Collapsed]);
            assert_eq!(tag.name.as_deref(), Some(tag_word.as_bytes()));
            assert_ne!(tag.binding, name.binding, "the name goes to the task, only the tag opens detail");
        } else {
            assert_eq!(tag.role, Role::Text);
            assert_eq!(subtree_text(&tree, tag).as_ref(), tag_word.as_bytes());
            assert!(tag.binding.is_none());
            assert!(tag.states.is_empty());
        }
        let state = states[index];
        assert_eq!(subtree_text(&tree, state).as_ref(), state_word.as_bytes());
        assert_eq!(state.hint.as_deref(), Some(hint.as_bytes()));
        match color {
            Some(style) => assert_eq!(state.styles.as_slice(), [look::FLIGHT_STATE, style]),
            None => assert_eq!(state.styles.as_slice(), [look::FLIGHT_STATE]),
        }
    }
    let owed = styled(&tree, look::FLIGHT_REDS);
    assert_eq!(owed.len(), 2);
    for (node, mark) in owed.iter().zip(["2 reds", "1 red"]) {
        assert_eq!(subtree_text(&tree, node).as_ref(), mark.as_bytes());
        assert_eq!(
            node.hint.as_deref(),
            Some(b"after it landed, tests on main went red and were blamed on it; it owes their repair.".as_slice())
        );
    }
    assert!(page.out.is_empty(), "folded lines never ask for detail");
}

#[test]
fn whole_summaries_give_eight_segments_then_one_proportional_bar() {
    let (mut page, mut own, kids) = compact_flight();
    for (total, segments, waiting) in [(8, true, 1), (9, false, 2)] {
        if !segments {
            own.parts = list(&[family_part(milestone_part(total, &kids).encode(&w::CEILINGS).unwrap())]);
            page.live(page.milestones.unwrap(), core::slice::from_ref(&own));
        }
        let (tree, _) = page.tree(&f::browser_words());
        let rows = styled(&tree, look::FLIGHT_LINE);
        let bars = styled(&tree, look::FLIGHT_BAR);
        let counts = styled(&tree, look::FLIGHT_COUNT);
        assert_eq!(bars.len(), 2, "no bars for the change or chat");
        assert_eq!(counts.len(), 2, "no counts for the change or chat");
        assert!(subtree_contains(&tree, rows[0], bars[0]));
        assert!(subtree_contains(&tree, rows[2], bars[1]));
        assert_eq!(bars[0].fraction, Some(Fraction { done: 2, total: u64::from(total) }));
        assert_eq!(bars[1].fraction, Some(Fraction { done: 6, total: 9 }));
        assert_eq!(subtree_text(&tree, counts[1]).as_ref(), b"6 / 9");
        assert_eq!(subtree_text(&tree, counts[0]).as_ref(), if segments { b"2 / 8" } else { b"2 / 9" });
        assert_eq!(styled(&tree, look::FLIGHT_SEGMENTS).len(), usize::from(segments));
        let mut shares = styled(&tree, look::FLIGHT_SHARE).into_iter();
        for (size, style) in
            [(2, look::FLIGHT_DONE), (3, look::FLIGHT_LIVE), (waiting, look::FLIGHT_WAITING), (2, look::FLIGHT_REST)]
        {
            if segments {
                for _ in 0..size {
                    let share = shares.next().unwrap();
                    assert_eq!(share.styles.as_slice(), [look::FLIGHT_SHARE, style]);
                    assert!(share.fraction.is_none());
                }
            } else {
                let share = shares.next().unwrap();
                assert_eq!(share.styles.as_slice(), [look::FLIGHT_SHARE, style]);
                assert_eq!(share.fraction, Some(Fraction { done: size, total: 9 }));
            }
        }
        for (done, style) in [(6, look::FLIGHT_DONE), (3, look::FLIGHT_LIVE)] {
            let share = shares.next().unwrap();
            assert_eq!(share.styles.as_slice(), [look::FLIGHT_SHARE, style]);
            assert_eq!(share.fraction, Some(Fraction { done, total: 9 }));
        }
        assert!(shares.next().is_none());
    }
}

fn delegate_reads(page: &Fixture) -> (Token, Token) {
    let mut watch_token = None;
    let mut read_token = None;
    for request in &page.out {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down } } = request {
            if let Down::Open { watch, subject: Watchable::Jig(c::Subject::Tasks { query, .. }), .. } = down {
                assert_eq!(query.parent, Some(GOAL));
                assert_eq!(query.parts.len(), 1);
                assert!(watch_token.replace(*watch).is_none());
            } else if let Down::Read { read, what: Readable::Jig(c::Read::Tasks { query, .. }) } = down {
                assert_eq!(query.parent, Some(GOAL));
                assert_eq!(query.phase, Some(c::PhaseClass::Ended));
                assert_eq!(query.parts.len(), 1);
                assert!(read_token.replace(*read).is_none());
            } else {
                panic!("no other wire request: {down:?}");
            }
        }
    }
    (watch_token.expect("delegate watch"), read_token.expect("first ended page"))
}

fn landed_delegate(task: u64, title: &[u8], branch_goal: u64) -> c::TaskLine {
    let mut row = line(task, title);
    row.requester = c::Requester::Task(GOAL);
    row.chip.phase = c::Phase::Done;
    row.chip.details.phase = c::ChipPhase::Ended;
    row.chip.details.details.ending = Some(c::ChipEnding::Done(c::ResultValue::Change {
        kind: 1,
        part: c::Part { connector: wire::FORGE, kind: c::PartKind::Result, key: c::PartKey::Number(task) },
        words: text(b"Built"),
    }));
    row.ended_at = Some(NOW);
    let part = w::ChangePart {
        attention: None,
        goal_branch_landing: Some(w::GoalBranchLanding { goal: branch_goal, at: RECENT }),
    };
    row.parts = list(&[family_part(part.encode(&w::CEILINGS).unwrap())]);
    row
}

#[test]
fn bound_tags_open_and_fold_independently_across_equal_deliveries() {
    let (mut page, own, _) = compact_flight();
    page.press_tag(M, State::Collapsed);
    assert!(page.out.is_empty(), "a milestone opens with its placed goals, not a read");
    page.press_tag(GOAL, State::Collapsed);
    let (watch, read) = delegate_reads(&page);
    let landed = [landed_delegate(32, b"Another branch", M), landed_delegate(31, b"Into this goal", GOAL)];
    page.answer(read, ended_page(&landed));
    let mut running = line(33, b"A direct task");
    running.requester = c::Requester::Task(GOAL);
    running.chip.phase = c::Phase::Running;
    running.chip.details.phase = c::ChipPhase::Active(c::RunStage::Running { attempt: 1 });
    let live = [running];
    page.live(watch, &live);
    let (tree, bindings) = page.tree(&f::browser_words());
    for task in [M, GOAL] {
        assert_eq!(toggle_tag(&tree, &bindings, task).states.as_slice(), [State::Expanded]);
    }
    let details = styled(&tree, look::FLIGHT_DETAIL);
    assert_eq!(details.len(), 5);
    for (row, task) in details.iter().zip([21, 25, 31, 32, 33]) {
        assert!(subtree_contains(&tree, row, title_link(&tree, &bindings, Address::Task { task })));
    }
    for (row, expected) in details.iter().zip([
        "▸C4 running5 / 7running",
        "▸C5 waitingwaits on C4",
        "✓Into this goal07:54landed",
        "✓Another branchlanded",
        "▸A direct taskrunning",
    ]) {
        assert_eq!(subtree_text(&tree, row).as_ref(), expected.as_bytes(), "{expected}");
    }
    assert!(styled(&tree, look::FLIGHT_MARK)[2].styles.as_slice().contains(&look::FLIGHT_GOOD));
    assert!(!has(&tree, "08:00landed"), "not the delegate's end time");
    page.out = Queue::uncapped();
    page.live(watch, &live);
    page.live(page.milestones.unwrap(), &[own]);
    assert!(page.out.is_empty());
    assert_eq!(page.tree(&f::browser_words()).0.nodes(), tree.nodes(), "equal deliveries don't fold or displace rows");
    let terminal = page.tree(&f::words()).0;
    assert!(styled(&terminal, look::FLIGHT_DETAIL).is_empty(), "the terminal does not show web openings");

    page.press_tag(GOAL, State::Expanded);
    let mut closed = false;
    for request in &page.out {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down } } = request {
            assert_eq!(*down, Down::Close { watch });
            assert!(!closed);
            closed = true;
        }
    }
    assert!(closed, "fold closes the delegate watch");
    let (tree, bindings) = page.tree(&f::browser_words());
    assert_eq!(toggle_tag(&tree, &bindings, GOAL).states.as_slice(), [State::Collapsed]);
    assert_eq!(toggle_tag(&tree, &bindings, M).states.as_slice(), [State::Expanded]);
    assert_eq!(styled(&tree, look::FLIGHT_DETAIL).len(), 2);
    page.press_tag(M, State::Expanded);
    let (tree, bindings) = page.tree(&f::browser_words());
    assert_eq!(toggle_tag(&tree, &bindings, M).states.as_slice(), [State::Collapsed]);
    assert!(styled(&tree, look::FLIGHT_DETAIL).is_empty());
}

fn queued_change(task: u64) -> w::ChangesQueued {
    w::ChangesQueued {
        goal: Some(origin(3, b"C4 running")),
        chat: None,
        milestone: Some(origin(M, b"Store shape")),
        task,
        title: b"Move the reader".as_slice().into(),
        ready_since: RECENT,
        checks_since: None,
    }
}
fn send_panel(page: &mut Fixture, queued: &[w::ChangesQueued], landed: &[w::ChangesLanded]) {
    let panel = w::ChangesPanel {
        catching_up: None,
        project: f::PROJECT,
        landing: b"main".as_slice().into(),
        more: 0,
        landed_more: 0,
        landed_default_more: 0,
        landed_signoffs: None,
        queues: list(&[w::ChangesQueue {
            waiting: 0,
            home: false,
            way: w::Way::Queue,
            repository: b"owner/repo".as_slice().into(),
            branch: b"main".as_slice().into(),
            in_flight: None,
            red: false,
            changes: list(queued),
        }]),
        landed: list(landed),
        landed_default: list(landed),
        attending: List::with_capacity(0),
        attending_more: 0,
    };
    send_changes_panel(page, &panel);
}

fn send_changes_panel(page: &mut Fixture, panel: &w::ChangesPanel) {
    page.up(Up::FamilyDelivered {
        watch: page.changes,
        record: jig_client::Family {
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            bytes: wire::changes_panel(panel),
        },
        digest: [0; 32],
    });
}

#[test]
fn landed_goal_rows_name_their_milestone_and_only_its_recent_completing_change() {
    const FIRST: u64 = NOW.as_nanos() - 23 * 3_600_000_000_000;
    for (failed, completed, last_change, read, complete) in [
        (0, RECENT, 21, true, true),
        (0, FIRST, 21, true, true),
        (0, FIRST - 1, 21, true, false),
        (0, NOW.as_nanos() + 1, 21, true, false),
        (0, RECENT, 22, true, false),
        (1, RECENT, 21, true, false),
        (0, RECENT, 21, false, false),
    ] {
        let mut page = Fixture::new();
        page.populate(false);
        let watch = page.open_milestones();
        page.live(watch, &[]);
        let mut own = milestone_line();
        own.chip.phase = c::Phase::Ended;
        own.chip.details.phase = c::ChipPhase::Ended;
        own.chip.details.details.ending = Some(c::ChipEnding::Done(c::ResultValue::Report(text(b"done"))));
        own.ended_at = Some(Wall::from_nanos(RECENT));
        let mut totals = milestone_totals(1, failed, 0);
        totals.ended = Some(completed);
        totals.last_landing = Some(w::MilestoneLanding { at: RECENT, goal: 3, change: last_change });
        let landing = w::ChangesLanded {
            goal: Some(origin(3, b"C4 running")),
            chat: None,
            milestone: Some(origin(M, b"Store shape")),
            task: 21,
            title: b"The landing".as_slice().into(),
            at: RECENT,
            commit: [0xab; 32],
            default_branch: true,
            signed: List::with_capacity(8),
        };
        send_panel(&mut page, &[], core::slice::from_ref(&landing));
        page.serve_milestone(&own, &[], &[], true, if read { Some(&totals) } else { None });
        for words in [f::browser_words(), f::words()] {
            let (tree, bindings) = page.tree(&words);
            assert!(has(&tree, "Landed, last 24 h · 1"));
            assert!(has(&tree, "C4 running"));
            assert!(has(&tree, "07:54"));
            assert!(has(&tree, "abababa"));
            assert!(has(&tree, " in Store shape"));
            assert_eq!(has(&tree, ", now complete"), complete, "{failed} {completed} {last_change} {read}");
            let mut links = List::uncapped();
            for node in tree.nodes() {
                if let Some(link) = node.link
                    && let Some(Action::Pages(Act::Go { address: Address::Task { task } })) =
                        bindings.decode(link.token, skein_ui::Act::Press)
                {
                    links.push(task).unwrap();
                }
            }
            assert_eq!(links.as_slice(), &[3]);
        }
    }
}

#[test]
fn a_line_needs_whole_counts_but_never_waits_on_its_own_read() {
    let mut page = Fixture::new();
    page.populate(false);
    let watch = page.open_milestones();
    let mut own = milestone_line();
    page.live(watch, core::slice::from_ref(&own));
    assert!(!has(&page.tree(&f::browser_words()).0, "Store shape"), "ended list still unanswered");
    page.serve_milestone(&own, &[], &[], false, None);
    for counts in [None, Some((0, 0)), Some((5, 8))] {
        if let Some((done, total)) = counts {
            let mut part = milestone_part(total, &[]);
            let w::MilestonePart { totals, .. } = &mut part;
            *totals = milestone_totals(done, 0, total - done);
            part.waiting_goals = Some(0);
            own.parts = list(&[family_part(part.encode(&w::CEILINGS).unwrap())]);
            page.live(watch, core::slice::from_ref(&own));
        }
        assert!(page.out.is_empty(), "a folded milestone needs no row reads");
        let (tree, _) = page.tree(&f::browser_words());
        assert!(has(&tree, "Store shape"));
        assert_eq!(styled(&tree, look::FLIGHT_COUNT).len(), usize::from(counts.is_some()));
        assert_eq!(styled(&tree, look::FLIGHT_BAR).len(), usize::from(counts == Some((5, 8))));
        for absent in ["whole", "so far", "spent"] {
            assert!(!has(&tree, absent));
        }
    }
}

#[test]
fn home_progress_keeps_the_milestone_quote_words() {
    const FAILED: u64 = 3;
    const WAITING: u64 = 5;
    let mut page = Fixture::new();
    page.populate(false);
    let watch = page.open_milestones();
    let mut own = milestone_line();
    page.serve_milestone(&own, &[], &[], false, None);
    let failed = ended_goal(FAILED, b"S3 tests", c::ChipEnding::Failed(text(b"failed")), RECENT);
    let waiting = waiting_goal(WAITING, b"S5 waits", FAILED);
    let ended = c::ChipEnding::Done(c::ResultValue::Report(text(b"done")));
    let closed =
        c::ChipEnding::Cancelled { by: c::Requester::Person(1), at: NOW, reason: text(b"closed"), result: None };
    let failed = [(failed, None)];
    let waiting = [(waiting, None)];
    let cases = [
        (None, milestone_totals(0, 0, 0), &[][..], Some("No goals yet.")),
        (None, milestone_totals(1, 0, 0), &[][..], Some("More may join.")),
        (None, milestone_totals(0, 0, 1), &waiting[..], None),
        (
            None,
            w::MilestoneTotals { reds: 2, ..milestone_totals(0, 0, 1) },
            &waiting[..],
            Some("Two reds after landing owed."),
        ),
        (Some(ended.clone()), milestone_totals(6, 1, 0), &failed[..], Some("S3 failed.")),
        (Some(ended), milestone_totals(6, 2, 0), &failed[..], Some("2 failed.")),
        (Some(closed), milestone_totals(6, 0, 0), &[][..], Some("Closed by you.")),
    ];
    for (ending, totals, goals, expected) in cases {
        let ended = ending.is_some();
        let live = milestone_line();
        own.chip.phase = if ended { c::Phase::Ended } else { live.chip.phase };
        own.chip.details.phase = if ended { c::ChipPhase::Ended } else { live.chip.details.phase };
        own.chip.details.details.ending = ending;
        own.parts = list(&[f::milestones::part(None, totals, goals, 0)]);
        page.live(watch, core::slice::from_ref(&own));
        let reads = page.root.pages().milestones().unwrap();
        let milestone = reads.milestone(M).unwrap();
        let names = crate::pages::goals::Names::of(&page.root);
        for words in [f::browser_words(), f::words()] {
            let quote = crate::pages::home::milestone_headline(&page.root, &words, &own, milestone, None, &names);
            assert_eq!(quote.as_ref(), expected.unwrap_or("").as_bytes());
        }
    }
}

#[test]
fn a_placed_goal_uses_the_shared_live_row_while_the_milestones_read_catches_up() {
    let mut page = Fixture::new();
    page.populate(false);
    let mut goal = milestone_goal(3, b"C4 running");
    goal.delegates_total = 7;
    page.live(page.goals, &[goal]);
    let watch = page.open_milestones();
    let own = milestone_line();
    page.live(watch, core::slice::from_ref(&own));
    let old = ended_goal(3, b"Stale ended goal", c::ChipEnding::Done(c::ResultValue::Report(text(b"done"))), RECENT);
    page.serve_milestone(&own, &[], &[old], true, Some(&milestone_totals(1, 0, 0)));
    page.press_tag(M, State::Collapsed);
    let (tree, _) = page.tree(&f::browser_words());
    assert_eq!(styled(&tree, look::FLIGHT_LINE).len(), 1);
    assert!(has(&tree, "C4 running"));
    assert!(!has(&tree, "Stale ended goal"));
    assert_eq!(styled(&tree, look::FLIGHT_DETAIL).len(), 1, "a live goal has one place, never an ended line too");
}

fn origin(task: u64, title: &[u8]) -> w::ChangeFrom {
    w::ChangeFrom { task, title: title.into() }
}

#[test]
fn work_lines_cut_only_their_titles_in_both_shells() {
    for (title, cut) in f::row_titles() {
        let mut page = Fixture::new();
        page.populate_named(true, Some(title));
        for words in [f::browser_words(), f::words()] {
            let (tree, bindings) = page.tree(&words);
            for task in [GOAL, CHAT, INDEPENDENT] {
                let link = title_link(
                    &tree,
                    &bindings,
                    if task == CHAT { Address::Chat { task } } else { Address::Task { task } },
                );
                assert!(skein_lib::bytes::find(link.name.as_deref().unwrap(), cut).is_some());
                assert!(skein_lib::bytes::find(&subtree_text(&tree, link), cut).is_some());
                if words.shell == crate::words::Shell::Browser {
                    assert_eq!(link.hint.as_deref(), Some(title));
                    if task == GOAL {
                        let red = styled(&tree, look::FLIGHT_REDS)[0];
                        assert!(!subtree_contains(&tree, link, red));
                        assert_eq!(subtree_text(&tree, red).as_ref(), b"1 red");
                    }
                }
            }
            if title != cut {
                assert!(skein_lib::bytes::find(&f::text(&tree), title).is_none());
            }
        }
    }
}

#[test]
fn milestone_groups_cut_their_from_and_goal_titles_in_both_shells() {
    for (title, cut) in f::row_titles() {
        let mut page = Fixture::new();
        page.populate(false);
        let running = milestone_goal(3, title);
        page.live(page.goals, core::slice::from_ref(&running));
        let watch = page.open_milestones();
        let mut own = milestone_line();
        own.chip.title = text(title);
        page.live(watch, core::slice::from_ref(&own));
        page.serve_milestone(&own, &[running], &[], true, Some(&milestone_totals(0, 0, 1)));
        page.press_tag(M, State::Collapsed);
        for words in [f::browser_words(), f::words()] {
            let (tree, bindings) = page.tree(&words);
            let tasks: &[u64] = if words.shell == crate::words::Shell::Browser { &[M, 3] } else { &[M] };
            for &task in tasks {
                let link = title_link(&tree, &bindings, Address::Task { task });
                assert!(skein_lib::bytes::find(link.name.as_deref().unwrap(), cut).is_some());
                assert!(skein_lib::bytes::find(&subtree_text(&tree, link), cut).is_some());
            }
        }
    }
}

#[test]
fn changes_shows_catching_up_below_the_lede_and_removes_it() {
    let mut page = Fixture::new();
    page.populate(false);
    let temper_client_domain::pages::changes::State::Shown(panel) = page.root.pages().changes().unwrap().state() else {
        panic!("changes shown");
    };
    let mut panel = panel.clone();
    let zero =
        w::CatchingUp { fresh: 0, gathers: 0, ci: 0, goal_files: 0, lost_writers: 0, goal_branches: 0, uncertain: 0 };
    for (state, expected) in [
        (
            Some(w::CatchingUp { fresh: 3, uncertain: 2, ..zero.clone() }),
            Some("Catching up: 3 fresh reads, 2 uncertain writes"),
        ),
        (Some(w::CatchingUp { goal_branches: 1, ..zero.clone() }), Some("Catching up: 1 goal-branch read")),
        (Some(zero), Some("Catching up")),
        (None, None),
    ] {
        panel.catching_up = state;
        page.up(Up::FamilyDelivered {
            watch: page.changes,
            record: jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::changes_panel(&panel),
            },
            digest: [0; 32],
        });
        let temper_client_domain::pages::changes::State::Shown(shown) = page.root.pages().changes().unwrap().state()
        else {
            panic!("still shown")
        };
        assert_eq!(shown.catching_up, panel.catching_up, "new delivery reaches page");
        for words in [f::browser_words(), f::words()] {
            let mut b = Builder::new(&f::tree_limits());
            crate::pages::changes::main(
                &mut b,
                &page.root,
                &words,
                &mut Bindings::new(f::tree_limits().bindings),
                f::PROJECT,
                &mut Times::new(NOW),
            );
            let tree = b.finish();
            let mut line = None;
            for (index, node) in tree.nodes().iter().enumerate() {
                let text = f::node_text(&tree, index);
                if node.role == Role::Paragraph && text.starts_with(b"Catching up") {
                    assert!(line.is_none(), "one progress line");
                    assert!(node.styles.as_slice().contains(&look::HOME_QUIET));
                    line = Some(text);
                }
            }
            let expected_bytes = match expected {
                Some(expected) => Some(expected.as_bytes()),
                None => None,
            };
            assert_eq!(line.as_deref(), expected_bytes);
            if let Some(expected) = expected {
                let text = f::text(&tree);
                let lede = skein_lib::bytes::find(&text, b"before it lands.").unwrap();
                assert!(lede < skein_lib::bytes::find(&text, expected.as_bytes()).unwrap());
            }
        }
    }
}

#[test]
fn changes_rows_cut_the_change_and_origin_goal_titles_in_both_shells() {
    for (title, cut) in f::row_titles() {
        let mut page = Fixture::new();
        page.populate_named(true, Some(title));
        for words in [f::browser_words(), f::words()] {
            let mut b = Builder::new(&f::tree_limits());
            let mut bindings = Bindings::new(f::tree_limits().bindings);
            crate::pages::changes::main(&mut b, &page.root, &words, &mut bindings, f::PROJECT, &mut Times::new(NOW));
            let tree = b.finish();
            let link = title_link(&tree, &bindings, Address::Task { task: QUEUED_GOAL });
            assert_eq!(skein_lib::bytes::count(link.name.as_deref().unwrap(), cut, 3), 2);
            assert_eq!(skein_lib::bytes::count(&subtree_text(&tree, link), cut, 3), 2);
        }
    }
}

fn title_link<'a>(tree: &'a Tree, bindings: &Bindings, address: Address) -> &'a skein_ui::Node {
    for node in tree.nodes() {
        if node.role == Role::Link
            && let Some(binding) = node.binding
            && bindings.decode(binding.token, skein_ui::Act::Press)
                == Some(Action::Pages(Act::Go { address: address.clone() }))
        {
            return node;
        }
    }
    panic!("missing title link {address:?}");
}

// Node and binding numbers change when the head gains filters; the section's tree does not.
fn section_trees(tree: &Tree) -> List<List<skein_ui::Node>> {
    let mut sections = List::uncapped();
    for (index, section) in tree.nodes().iter().enumerate() {
        if !section.styles.as_slice().contains(&look::WORK_SECTION) {
            continue;
        }
        let mut nodes = List::uncapped();
        for node in tree.nodes().iter().skip(index).take(usize::try_from(section.size).unwrap()) {
            let mut node = node.clone();
            node.id.0 = 0;
            node.link = None;
            node.binding = None;
            nodes.push(node).unwrap();
        }
        sections.push(nodes).unwrap();
    }
    sections
}

fn answer_rank(page: &Fixture, reads: &[(Token, c::Read)], up: &Up) -> u8 {
    if let Up::FamilyDelivered { watch, .. } = up
        && *watch == page.changes
    {
        return 0;
    }
    if let Up::Watched { watch, .. } = up {
        if *watch == page.chats {
            return 1;
        }
        if *watch == page.goals {
            return 2;
        }
        if *watch == page.needs {
            return 3;
        }
        if Some(*watch) == page.milestones {
            return 4;
        }
    }
    if let Up::ReadDone { read, .. } = up {
        for (token, what) in reads {
            if token != read {
                continue;
            }
            if let c::Read::Tasks { query, .. } = what {
                return match query.label {
                    Some(7) => 1,
                    Some(8) => 2,
                    Some(9) => 4,
                    other => panic!("unexpected list {other:?}"),
                };
            }
        }
    }
    panic!("unexpected answer {up:?}");
}

#[test]
fn sections_wait_for_their_reads_in_both_shells() {
    let mut source = Fixture::new();
    let milestones = source.open_milestones();
    source.answers.clear();
    let mut reads = List::uncapped();
    for request in &source.out {
        if let Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: Down::Read { read, what: Readable::Jig(what) } },
        } = request
        {
            reads.push((*read, what.clone())).unwrap();
        }
    }
    source.populate(true);
    source.live(milestones, &[]);
    let mut answers = List::uncapped();
    for up in &source.answers {
        answers.push((answer_rank(&source, reads.as_slice(), up), up.clone())).unwrap();
    }
    let words = [f::browser_words(), f::words()];
    for last in 0_u8..5 {
        let mut page = Fixture::new();
        page.open_milestones();
        let mut sorted = skein_lib::Map::uncapped();
        for (index, (rank, up)) in answers.iter().enumerate() {
            sorted.insert((*rank == last, *rank, index), (*rank, up.clone())).unwrap();
        }
        let mut order = List::uncapped();
        for (_, answer) in &sorted {
            order.push(answer.clone()).unwrap();
        }
        let mut before = words.each_ref().map(|words| {
            let (initial, _) = page.tree(words);
            let held = styled(&initial, look::WORK_HEADLINE);
            assert_eq!(held.len(), usize::from(words.shell == crate::words::Shell::Browser));
            if let Some(held) = held.first() {
                assert!(held.name.is_none());
                assert!(held.text.is_empty());
                assert_eq!(held.role, Role::Heading { level: 1 });
            }
            assert!(has(&initial, "Shop · Work"));
            assert!(!has(&initial, "Everything on Shop"));
            assert!(styled(&initial, look::WORK_CHIP).is_empty());
            assert!(styled(&initial, look::WORK_FILTERS).is_empty());
            section_trees(&initial)
        });
        for (index, (rank, up)) in order.iter().enumerate() {
            page.up(up.clone());
            for (words, before) in words.iter().zip(&mut before) {
                let (tree, _) = page.tree(words);
                let after = section_trees(&tree);
                assert!(after.as_slice().starts_with(before.as_slice()), "last={last}, answer={index}, rank={rank}");
                if index + 1 < order.as_slice().len() {
                    assert!(after.is_empty());
                    assert!(!has(&tree, "Three in flight,"));
                }
                *before = after;
            }
        }
        for (words, before) in words.iter().zip(&before) {
            let (tree, _) = page.tree(words);
            assert_eq!(before.len(), 2);
            assert!(has(&tree, "Three in flight, one landed in the last 24 hours."));
            assert!(styled(&tree, look::WORK_CHIP).is_empty());
            assert!(styled(&tree, look::WORK_FILTERS).is_empty());
            let landed = before.get(1).expect("Landed follows In flight");
            let mut link = false;
            for node in landed {
                if node.role == Role::Link && node.name.as_deref() == Some(b"Changes") {
                    assert!(!link, "one Changes link");
                    link = true;
                }
            }
            assert!(link, "Landed links to Changes");
        }
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the fixture inspects card subtrees and the selected Work placement")]
fn work_places_changes_and_goals_beyond_the_watch_heads() {
    let mut page = Fixture::new();
    let listed = page.open_milestones();
    page.populate(false);
    page.live(listed, &[]);

    let chat = line(CHAT, b"The chat beyond the head");
    page.cut_list(page.chats, 7, &[line(DRAFT, b"The visible chat")], core::slice::from_ref(&chat));
    let mut change = queued_change(QUEUED_CHAT);
    change.goal = None;
    change.milestone = None;
    change.chat = Some(origin(CHAT, b"The chat beyond the head"));
    send_panel(&mut page, &[change], &[]);

    let goal = milestone_goal(GOAL, b"An off-window milestone's goal");
    page.live(page.goals, core::slice::from_ref(&goal));
    let mut own = milestone_line();
    own.parts = list(&[f::milestones::part(None, milestone_totals(0, 0, 1), &[(goal, None)], 0)]);
    let mut head = List::with_capacity(16);
    for i in 1..=16 {
        let mut row = milestone_line();
        row.chip.task = M + i;
        row.last_activity = Wall::from_nanos(RECENT - i);
        head.push(row).unwrap();
    }
    page.cut_list(listed, 9, head.as_slice(), core::slice::from_ref(&own));
    let facts = temper_client_domain::pages::work::facts(&page.root, f::PROJECT).unwrap();
    let placed = temper_client_domain::pages::work::place(&facts, NOW);
    let chat = placed.in_flight.iter().find(|card| card.item == Item::Chat(CHAT)).expect("the tail chat's card");
    assert_eq!(chat.changes.get(0).expect("nested change").task, QUEUED_CHAT);
    assert!(!placed.in_flight.iter().any(|card| card.item == Item::Change(QUEUED_CHAT)));
    let milestone =
        placed.in_flight.iter().find(|card| card.item == Item::Milestone(M)).expect("the tail milestone's card");
    assert_eq!(milestone.goals.get(0).expect("nested goal").task, GOAL);
    assert!(!placed.in_flight.iter().any(|card| card.item == Item::Goal(GOAL)));
    assert_eq!(facts.milestones.len(), 16, "select from all live rows before the draw limit");

    let (tree, _) = page.tree(&f::browser_words());
    assert!(has(&tree, "The chat beyond the head"));
    assert!(has(&tree, "Store shape"));
    assert!(!has(&tree, "Move the reader"));
    assert!(!has(&tree, "An off-window milestone's goal"));
    page.press_tag(M, State::Collapsed);
    let (tree, _) = page.tree(&f::browser_words());
    assert!(has(&tree, "An off-window milestone's goal"));
}

#[test]
fn work_head_reads_branch_age_before_the_queue_and_without_recent_landings() {
    let mut page = Fixture::new();
    let words = f::browser_words();
    let (pending, _) = page.tree(&words);
    assert!(styled(&pending, look::WORK_FILTERS).is_empty());
    assert!(styled(&pending, look::WORK_HEADLINE)[0].name.is_none());
    assert!(styled(&pending, look::WORK_LANDING).is_empty());

    let mut status = f::home::status_parts();
    status.branch = b"trunk".as_slice().into();
    status.red = true;
    status.last_main = Some(NOW.as_nanos() - 120_000_000_000);
    status.recent_main = List::with_capacity(0);
    page.up(Up::FamilyDelivered {
        watch: page.status,
        record: jig_client::Family {
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            bytes: wire::project_status(&status),
        },
        digest: [0; 32],
    });
    let (status_only, _) = page.tree(&words);
    assert!(has(&status_only, "trunk last moved 2 min ago"));
    assert!(has(&status_only, "trunk red"));
    assert!(!has(&status_only, "nothing queued"), "Changes is still pending");
    assert!(!has(&status_only, "nothing has landed yet"));

    page.populate(false);
    let (ready, _) = page.tree(&words);
    assert!(has(&ready, "Nothing in flight yet."));
    assert!(has(&ready, "trunk last moved 2 min ago"));
    assert!(has(&ready, "nothing queued"));
    assert_eq!(styled(&ready, look::CHANGES_RED).len(), 1);
    assert!(styled(&ready, look::WORK_DAY_CHART).is_empty());
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the fixture inspects a semantic tree without rendering")]
fn work_landing_chart_shifts_at_the_hour_and_folds_after_eight() {
    const HOUR: u64 = 3_600_000_000_000;
    const HALF: u64 = HOUR / 2;
    const ZONE: i32 = 330;
    const NEXT: u64 = NOW.as_nanos() + HALF;
    const FIRST: u64 = NEXT - 24 * HOUR;
    let mut page = Fixture::new();
    page.populate(false);
    let mut rows = List::uncapped();
    for (task, at) in [(1, FIRST), (2, NEXT - HOUR), (3, NEXT - HOUR), (4, NEXT), (5, FIRST - 1)] {
        rows.push(day_landing(task, at)).unwrap();
    }
    for task in 7..15 {
        rows.push(day_landing(task, (NEXT - HOUR).checked_add(task).unwrap())).unwrap();
    }
    let mut panel = f::home::empty_changes();
    panel.landed_default = rows;
    send_changes_panel(&mut page, &panel);
    let mut words = f::browser_words();
    words.set_zone_minutes(ZONE);
    let mut times = Times::new(Wall::from_nanos(NEXT - 1));
    let (before, _) = page.tree_at(&words, &mut times);
    assert_eq!(times.next, Some(Wall::from_nanos(NEXT)));
    assert!(
        before
            .nodes()
            .iter()
            .any(|node| node.role == Role::Region && node.name.as_deref() == Some("Landed, last 24 h · 11".as_bytes()))
    );
    let bars = styled(&before, look::WORK_DAY_HOUR);
    assert_eq!(bars.len(), 24);
    for (hour, node) in bars.iter().enumerate() {
        let count = match hour {
            0 => 1,
            23 => 10,
            _ => 0,
        };
        assert_eq!(node.fraction, Some(Fraction { done: count, total: 10 }));
    }
    let labels = styled(&before, look::WORK_DAY_LABEL);
    assert_eq!(labels.len(), 5);
    for (node, label) in labels.iter().zip([b"14".as_slice(), b"20", b"02", b"08", b"now"]) {
        assert_eq!(node.name.as_deref(), Some(label));
    }
    let fold = styled(&before, look::WORK_DAY_FOLD)[0];
    assert_eq!(fold.role, Role::Disclosure);
    assert!(!fold.states.as_slice().contains(&State::Expanded));
    assert_eq!(fold.name.as_deref(), Some(b"3 more in the last 24 hours".as_slice()));
    let all = styled(&before, look::WORK_DAY_ROW);
    assert_eq!(all.len(), 11);
    for (index, row) in all.iter().enumerate() {
        assert_eq!(subtree_contains(&before, fold, row), index >= 8);
        if index < 8 {
            let title = day_title(14_u64.checked_sub(u64::try_from(index).unwrap()).unwrap());
            assert!(skein_lib::bytes::find(&subtree_text(&before, row), &title).is_some());
        }
    }
    let mut terminal = f::words();
    terminal.set_zone_minutes(ZONE);
    let (text, bindings) = page.tree_at(&terminal, &mut Times::new(Wall::from_nanos(NEXT - 1)));
    assert!(styled(&text, look::WORK_DAY_HOUR).is_empty());
    assert_eq!(styled(&text, look::WORK_DAY_ROW).len(), 11);
    assert!(
        text.nodes().iter().any(|n| n.link.is_some_and(|link| {
            bindings.decode(link.token, skein_ui::Act::Press)
                == Some(Action::Pages(Act::Go { address: Address::Task { task: 1 } }))
        })),
        "the folded remainder keeps its links in the terminal"
    );

    let (after, _) = page.tree_at(&words, &mut Times::new(Wall::from_nanos(NEXT)));
    let bars = styled(&after, look::WORK_DAY_HOUR);
    assert_eq!(bars[0].fraction.unwrap().done, 0);
    assert_eq!(bars[22].fraction.unwrap().done, 10);
    assert_eq!(bars[23].fraction.unwrap().done, 1);
    assert!(has(&after, "Landing 4"));
    let (empty, _) = page.tree_at(&words, &mut Times::new(Wall::from_nanos(NEXT + 24 * HOUR)));
    assert!(!has(&empty, "Landed, last 24 h"));
    assert!(styled(&empty, look::WORK_DAY_ROW).is_empty());
}

fn day_landing(task: u64, at: u64) -> w::ChangesLanded {
    w::ChangesLanded {
        task,
        at,
        title: day_title(task),
        commit: [0xab; 32],
        default_branch: true,
        goal: None,
        milestone: None,
        chat: None,
        signed: List::with_capacity(0),
    }
}

#[expect(clippy::disallowed_methods, reason = "the fixture inspects a semantic tree without rendering")]
fn subtree_contains(tree: &Tree, parent: &skein_ui::Node, child: &skein_ui::Node) -> bool {
    let Some(at) = tree.nodes().iter().position(|node| core::ptr::eq(node, parent)) else { return false };
    let end = at.checked_add(usize::try_from(parent.size).expect("test subtree size")).unwrap();
    tree.nodes()[at..end].iter().any(|node| core::ptr::eq(node, child))
}

fn day_title(task: u64) -> Box<[u8]> {
    skein_lib::bytes::concat(&[b"Landing ", skein_lib::Decimal::of(task).as_bytes()])
}
