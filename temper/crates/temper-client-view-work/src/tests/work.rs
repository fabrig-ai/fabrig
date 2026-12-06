//! Work roots, the separate filters, and both shells (client/pages/work.md, 1).
mod piece;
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
    Action, Address, Domain, Event, GoalsFilter, Place, Request,
    pages::{
        Act,
        work::{Card, Item, Landed, Work},
    },
};

use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_fixtures::client_documents::{offered_ways, way_root};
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
const SIGN: u64 = 15;
const OFFERS: &[&[u8]] = &[b"mission", b"campaign", b"fix", b"sign-off", b"other", b"sixth", b"seventh"];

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
    roots: Token,
    ways: Token,
    goals: Token,
    needs: Token,
    chats: Token,
    changes: Token,
    status: Token,
    me: Token,
    forges: Token,
    milestones: Option<Token>,
    answers: List<Up>,
}

impl Fixture {
    fn new() -> Self {
        let mut fixture = Self::at_with_dismissals(Address::Home { project: f::PROJECT }, &[f::PROJECT]);
        fixture.event(Event::Act { action: Action::Pages(Act::OpenDashboard { project: f::PROJECT }) });
        fixture
    }
    fn at(address: Address) -> Self {
        Self::at_with_dismissals(address, &[])
    }
    fn at_with_dismissals(address: Address, dismissed: &[u32]) -> Self {
        let (mut root, me, _, _, _, forges, _, _) = f::root_at_with_values(
            Address::Models { project: f::PROJECT },
            &limits(),
            b"Shop",
            None,
            None,
            None,
            Some(dismissed),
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
            roots: Token::new(0),
            ways: Token::new(0),
            goals: Token::new(0),
            needs: Token::new(0),
            chats: Token::new(0),
            changes: Token::new(0),
            status: Token::new(0),
            me,
            forges: forges.expect("Forges watch"),
            milestones: None,
            answers: List::uncapped(),
        };
        fixture.go(address);
        fixture
    }
    fn openings(&mut self) {
        for request in &self.out {
            if let Request::Unlinked {
                request: jig_client::UnlinkedRequest::Down { down: Down::Open { watch, subject, .. } },
            } = request
            {
                match subject {
                    Watchable::Jig(c::Subject::Tasks { query, .. }) => {
                        if query.work_roots {
                            self.roots = *watch;
                        } else if query.label == Some(8) && query.parts.len() == 1 {
                            self.goals = *watch;
                        } else if query.label == Some(7) {
                            self.chats = *watch;
                        }
                    }
                    Watchable::Family { .. } => {
                        if Some(subject.clone())
                            == temper_client_domain::forge::changes::watch(f::PROJECT, &limits().forge)
                        {
                            self.changes = *watch;
                        } else if Some(subject.clone())
                            == temper_client_domain::forge::status::watch(f::PROJECT, &limits().forge)
                        {
                            self.status = *watch;
                        } else if Some(subject.clone())
                            == temper_client_domain::pages::project_ways::watch(f::PROJECT, &limits().forge)
                        {
                            self.ways = *watch;
                        }
                    }
                    Watchable::Jig(c::Subject::Inbox { project: Some(f::PROJECT), .. }) => self.needs = *watch,
                    Watchable::Jig(_) => {}
                }
            }
        }
    }
    fn offers(&mut self, names: &[&[u8]]) {
        self.up(Up::FamilyDelivered {
            watch: self.ways,
            record: jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::ways_panel(&offered_ways(f::PROJECT, names)),
            },
            digest: [0; 32],
        });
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
        self.openings();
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
    fn cut_list(&mut self, watch: Token, head: &[c::TaskLine], tail: &[c::TaskLine]) {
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
                    && query.work_roots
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
        self.deliver_needs(&[]);
    }
    fn deliver_needs(&mut self, entries: &[c::InboxEntry]) {
        let entries = list(entries);
        let total = entries.len();
        let inbox =
            temper_fixtures::client_documents::inbox(entries, total, c::Count { value: 0, limited: false }, 0, false);
        self.up(temper_fixtures::client_documents::inbox_delivery(self.needs, inbox));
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
        goal.ordinary_delegates = c::OrdinaryDelegates { done: 6, running: 3, waiting: 0, total: 9 };
        goal.budget.numbers.spent = 31;
        goal.budget.numbers.budget = 50;
        goal.parts = list(&[goal_part(3, 1)]);
        if self.goals != Token::new(0) {
            self.live(self.goals, if full { core::slice::from_ref(&goal) } else { &[] });
        }
        way_root(&mut goal, b"mission");
        goal.parts = list(&[work_part(1, None, 0)]);
        goal.chip.details.details.live_delegates = 3;
        let mut draft = line(DRAFT, title.unwrap_or(b"Read barriers"));
        draft.parts = list(&[temper_fixtures::client_documents::chat_part(Some(b"Read barriers"))]);
        let mut chat = line(CHAT, title.unwrap_or(b"The comment is stale"));
        way_root(&mut chat, b"chat");
        chat.flags.conversation = true;
        let chat_lines = [chat.clone(), draft];
        if self.chats != Token::new(0) {
            self.live(self.chats, if full { &chat_lines } else { &[] });
        }
        if self.roots != Token::new(0) {
            let mut change = line(INDEPENDENT, title.unwrap_or(b"Witness rejoin test"));
            way_root(&mut change, b"fix");
            let mut sign = line(SIGN, title.unwrap_or(b"Human check"));
            way_root(&mut sign, b"sign-off");
            let rows = [goal, chat, change, sign];
            self.live(self.roots, if full { &rows } else { &[] });
            self.offers(OFFERS);
        }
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
        if self.needs != Token::new(0) {
            self.empty_needs();
        }
        self.populate_panel(full, title);
    }
    fn populate_panel(&mut self, full: bool, title: Option<&[u8]>) {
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
                work: None,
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
                batch: List::with_capacity(0),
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
        if let Address::WorkOverview { project } = self.root.pages().address() {
            work::main(&mut b, &self.root, words, &mut bindings, *project, times);
            b.close();
            return (b.finish(), bindings);
        }
        assert_eq!(self.root.pages().address(), &Address::Home { project: f::PROJECT });
        let project = f::PROJECT;
        let limits = limits();
        let client = limits.client.domain;
        crate::pages::home::main(
            &mut b,
            &self.root,
            words,
            &mut bindings,
            &mut crate::accounts::Bindings::new(client.accounts, limits.row_uses, client.rows),
            project,
            times,
            40,
            &crate::forge_sign_in::Forges::new(),
        );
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
fn landed_day_names_the_piece_at_its_main_commit() {
    let mut page = Fixture::new();
    page.populate(false);
    let branch = w::ChangesLanded {
        work: None,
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
        work: Some(w::WorkLanding { piece: origin(GOAL, b"The whole piece"), inside: None }),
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
    assert_eq!(styled(&tree, look::WORK_DAY_ROW).len(), 1);
    assert!(has(&tree, "The whole piece"));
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

    // Rows without a piece stay change rows; a named chat keeps its provenance.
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
                work: None,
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
fn only_goals_keeps_the_current_filter_in_its_head() {
    let mut page = Fixture::new();
    page.populate(true);
    let words = f::browser_words();
    let (tree, _) = page.tree(&words);
    assert!(styled(&tree, look::WORK_FILTERS).is_empty());
    assert!(styled(&tree, look::WORK_CHIP).is_empty());
    assert_eq!(styled(&tree, look::FLIGHT_LINE).len(), 3, "Dashboard keeps its rows");

    page.go(Address::Goals { project: f::PROJECT, filter: GoalsFilter::Ended });
    page.populate(true);
    let (goals, _) = draw_work_list(&page, &words, crate::pages::goals::main);
    let selected = styled(&goals, look::WORK_CURRENT);
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[0].name.as_deref(), Some("Goals · 1".as_bytes()));

    page.go(Address::Changes { project: f::PROJECT });
    page.populate(true);
    let (changes, _) = draw_work_list(&page, &words, crate::pages::changes::main);
    assert_changes_head(&changes);
}

type Draw = fn(&mut Builder, &Domain, &Words, &mut Bindings, u32, &mut Times);

fn draw_work_list(page: &Fixture, words: &Words, draw: Draw) -> (Tree, Bindings) {
    let mut b = Builder::new(&f::tree_limits());
    let mut bindings = Bindings::new(f::tree_limits().bindings);
    draw(&mut b, &page.root, words, &mut bindings, f::PROJECT, &mut Times::new(NOW));
    (b.finish(), bindings)
}

fn assert_changes_head(tree: &Tree) {
    for style in [look::WORK_FILTERS, look::WORK_CURRENT, look::WORK_LANDING, look::WORK_CHIP] {
        assert!(styled(tree, style).is_empty(), "Changes omits {style:?}");
    }
    for style in [look::WORK_KICKER, look::WORK_HEADLINE] {
        assert_eq!(styled(tree, style).len(), 1);
    }
}

#[test]
fn goals_and_changes_have_no_lede_in_either_shell() {
    let mut page = Fixture::new();
    page.populate(true);
    page.go(Address::Goals { project: f::PROJECT, filter: GoalsFilter::All });
    page.populate(true);
    for words in [f::browser_words(), f::words()] {
        let (tree, _) = draw_work_list(&page, &words, crate::pages::goals::main);
        assert_no_work_lede(&tree);
        for style in [look::WORK_KICKER, look::WORK_HEADLINE, look::WORK_LANDING, look::WORK_FILTERS] {
            assert_eq!(styled(&tree, style).len(), 1);
        }
    }
    page.go(Address::Changes { project: f::PROJECT });
    page.populate(true);
    for words in [f::browser_words(), f::words()] {
        let (tree, _) = draw_work_list(&page, &words, crate::pages::changes::main);
        assert_no_work_lede(&tree);
        assert_changes_head(&tree);
    }
}

fn assert_no_work_lede(tree: &Tree) {
    let intro = styled(tree, look::WORK_INTRO);
    let text = subtree_text(tree, intro[0]);
    for lede in [b"Everything on Shop".as_slice(), b"before it lands."] {
        assert!(skein_lib::bytes::find(&text, lede).is_none());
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
    let mut lines = printed.lines().skip_while(|line| !line.contains("campaign ["));
    // The Work tile takes a numbered choice before the In flight rows.
    for value in [
        "campaign [7] Store shape · 2 reds · 2 / 8 · failed",
        "fix [8] Fix my witness · repairing",
        "mission [9] membership-handoff · 1 red · 6 / 9 · waiting",
        "sign-off [10] Human check · moving",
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
    ended_window(rows, None)
}
fn ended_window(rows: &[c::TaskLine], after: Option<c::Cursor>) -> c::ReadValue {
    c::ReadValue::Tasks(Box::new(c::TaskPage {
        ended_mark: 0,
        live: List::uncapped(),
        live_after: None,
        ended: c::EndedGroup::Rows { rows: list(rows), cut: after.is_some(), after },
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

fn work_part(reds_owed: u32, attention: Option<w::Attention>, waiting_tasks: u32) -> c::RowPart {
    family_part(
        w::WorkPart {
            source_chat: None,
            attention,
            reds_owed,
            closing: w::GoalClosing::None,
            live_tasks: None,
            waiting_tasks,
        }
        .encode(&w::CEILINGS)
        .unwrap(),
    )
}

fn change_part(step: Option<w::ChangeStep>) -> c::RowPart {
    let part = w::ChangePart { recipe: None, attention: None, step, goal_branch_landing: None };
    family_part(part.encode(&w::CEILINGS).unwrap())
}

fn compact_flight() -> (Fixture, [c::TaskLine; 6], [c::TaskLine; 2]) {
    compact_flight_at(Fixture::new())
}

fn compact_flight_at(mut page: Fixture) -> (Fixture, [c::TaskLine; 6], [c::TaskLine; 2]) {
    page.populate(false);
    let mut running = milestone_goal(21, b"C4 running");
    running.recipe = Some(b"goal".as_slice().into());
    running.parts.clear();
    running.chip.phase = c::Phase::Running;
    running.chip.details.phase = c::ChipPhase::Active(c::RunStage::Running { attempt: 1 });
    let mut waiting = waiting_goal(25, b"C5 waiting", 21);
    waiting.recipe = Some(b"goal".as_slice().into());
    waiting.parts.clear();
    let kids = [waiting, running];
    let mut own = milestone_line();
    way_root(&mut own, b"campaign");
    own.delegates_total = 8;
    own.delegates_done = 2;
    own.chip.details.details.live_delegates = 4;
    own.ordinary_delegates = c::OrdinaryDelegates { done: 2, running: 3, waiting: 1, total: 8 };
    own.parts = list(&[work_part(2, Some(w::Attention::Failed(w::AttentionFailed { at: Some(RECENT) })), 1)]);
    let mut goal = line(GOAL, b"membership-handoff");
    way_root(&mut goal, b"mission");
    goal.chip.details.details.executor = c::Executor::Agent { charter: 1 };
    goal.tracked = Some(1);
    goal.label = 8;
    goal.delegates_total = 9;
    goal.delegates_done = 6;
    goal.chip.details.details.live_delegates = 3;
    goal.ordinary_delegates = c::OrdinaryDelegates { done: 6, running: 3, waiting: 0, total: 9 };
    goal.parts = list(&[work_part(1, None, 0)]);
    goal.chip.phase = c::Phase::Waiting;
    goal.chip.details.phase = c::ChipPhase::Waiting { dependencies: list(&[M]), more: false, holds: false };
    let fix = independent_change();
    let mut sign = line(SIGN, b"Human check");
    way_root(&mut sign, b"sign-off");
    sign.chip.details.details.executor = c::Executor::Person(c::PersonAddress::Party(1));
    sign.chip.details.phase = c::ChipPhase::Person { address: c::PersonAddress::Party(1), taken_by: None, since: None };
    let mut chat = line(CHAT, b"The comment is stale");
    way_root(&mut chat, b"chat");
    chat.flags.conversation = true;
    let mut member = kids[1].clone();
    way_root(&mut member, b"campaign");
    member.work = M;
    let roots = [own, goal, fix, sign, chat, member];
    page.live(page.roots, &roots);
    let temper_client_domain::pages::changes::State::Shown(panel) = page.root.pages().changes().unwrap().state() else {
        panic!("the seeded changes panel");
    };
    let mut panel = panel.clone();
    panel.queues.get_mut(0).unwrap().changes = list(&[queued_change(INDEPENDENT)]);
    panel.attending = list(&[w::ChangesAttending {
        task: INDEPENDENT,
        title: b"Witness pull request".as_slice().into(),
        since: RECENT,
        attention: w::Attention::Repairing(w::AttentionRepairing { why: w::Reason::Ci }),
    }]);
    send_changes_panel(&mut page, &panel);
    page.out = Queue::uncapped();
    (page, roots, kids)
}

fn independent_change() -> c::TaskLine {
    const WRITERS: u32 = 1;
    let mut fix = line(INDEPENDENT, b"Fix my witness");
    way_root(&mut fix, b"fix");
    fix.chip.executor = c::ChipExecutor::Procedure { connector: wire::FORGE, kind: 2 };
    fix.chip.details.details.executor = c::Executor::Procedure { connector: wire::FORGE, code: 2 };
    fix.delegates_total = WRITERS;
    fix.chip.details.details.live_delegates = WRITERS;
    fix.ordinary_delegates = c::OrdinaryDelegates { done: 0, running: WRITERS, waiting: 0, total: WRITERS };
    fix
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

fn assert_flight_tag_class(tag: &skein_ui::Node, class: &str) {
    let [base, style] = tag.styles.as_slice() else { panic!("expected a base style and a palette style") };
    assert_eq!(*base, look::FLIGHT_TAG);
    assert_eq!(look::NAMES.style(*style), Some(class.as_bytes()), "{class}");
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
            Address::Work { task: M },
            "campaign",
            "temper-flight-way-2",
            "failed",
            "one of its goals gave up and ended failed; someone decides whether to retry, drop or change it.",
            Some(look::FLIGHT_SIGNAL),
        ),
        (
            Address::Work { task: INDEPENDENT },
            "fix",
            "temper-flight-way-3",
            "repairing",
            "temper is handling a problem without waiting for someone outside the work.",
            None,
        ),
        (
            Address::Work { task: GOAL },
            "mission",
            "temper-flight-way-1",
            "waiting",
            "on other work it depends on, or for room to run.",
            Some(look::FLIGHT_MUTED),
        ),
        (Address::Work { task: SIGN }, "sign-off", "temper-flight-way-4", "moving", "under way.", None),
    ];
    assert_eq!(rows.len(), table.len());
    assert_eq!(tags.len(), table.len());
    assert_eq!(states.len(), table.len());
    assert!(styled(&tree, look::FLIGHT_DETAIL).is_empty());
    for (index, (address, tag_word, tag_class, state_word, hint, color)) in table.into_iter().enumerate() {
        let tag = tags[index];
        assert_flight_tag_class(tag, tag_class);
        let name = title_link(&tree, &bindings, address.clone());
        assert!(subtree_contains(&tree, rows[index], name), "keep placement order");
        if let Address::Work { task: M | GOAL | INDEPENDENT } = address {
            let Address::Work { task } = address else { unreachable!() };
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
fn a_way_tag_follows_offer_order_without_requiring_an_offer() {
    let (mut page, roots, _) = compact_flight();
    let mut rows = List::uncapped();
    for row in &roots[..4] {
        rows.push(row.clone()).unwrap();
    }
    for (task, name) in [(81, b"sixth".as_slice()), (82, b"seventh"), (83, b"removed")] {
        let mut row = line(task, name);
        way_root(&mut row, name);
        rows.push(row).unwrap();
    }
    page.live(page.roots, rows.as_slice());
    for (order, expected) in [
        (OFFERS, ["temper-flight-way-6", "temper-flight-way-other", "temper-flight-way-other", "temper-flight-way-1"]),
        (
            &[b"seventh".as_slice(), b"fix", b"sign-off", b"campaign", b"sixth"],
            ["temper-flight-way-5", "temper-flight-way-1", "temper-flight-way-other", "temper-flight-way-other"],
        ),
    ] {
        page.offers(order);
        let (tree, _) = page.tree(&f::browser_words());
        for (name, class) in [b"sixth".as_slice(), b"seventh", b"removed", b"mission"].into_iter().zip(expected) {
            let tags = styled(&tree, look::FLIGHT_TAG);
            let mut found = None;
            for tag in tags {
                if tag.name.as_deref() == Some(name) || subtree_text(&tree, tag).as_ref() == name {
                    found = Some(tag);
                }
            }
            let tag = found.expect("way tag even after removal from offer");
            assert_flight_tag_class(tag, class);
        }
        assert!(page.out.is_empty(), "reordering asks no folded detail");
    }
}

#[test]
fn a_fix_keeps_its_own_name_and_repairs_a_refused_queue_turn() {
    use w::{Attention, AttentionRepairing, LandingStep, Reason, TrainLanding};
    let (mut page, _, _) = compact_flight();
    let temper_client_domain::pages::changes::State::Shown(panel) = page.root.pages().changes().unwrap().state() else {
        panic!("the seeded changes panel");
    };
    let mut panel = panel.clone();
    panel.attending.clear();
    for (in_turn, refused, state) in
        [(false, false, b"landing".as_slice()), (true, false, b"landing"), (true, true, b"repairing")]
    {
        let queue = panel.queues.get_mut(0).unwrap();
        if in_turn {
            queue.changes.clear();
            queue.in_flight = Some(TrainLanding {
                task: 99,
                member: INDEPENDENT,
                round: 1,
                step: LandingStep::Turn,
                title: b"Witness pull request".as_slice().into(),
                ready_since: RECENT,
                probe: None,
                goal: None,
                chat: None,
                milestone: None,
                members: 1,
                since: RECENT,
            });
        } else {
            queue.changes.get_mut(0).unwrap().title = b"Witness pull request".as_slice().into();
        }
        if refused {
            panel.attending = list(&[w::ChangesAttending {
                task: INDEPENDENT,
                title: b"Witness pull request".as_slice().into(),
                since: RECENT,
                attention: Attention::Repairing(AttentionRepairing { why: Reason::Ci }),
            }]);
        }
        send_changes_panel(&mut page, &panel);
        let (tree, bindings) = page.tree(&f::browser_words());
        let name = title_link(&tree, &bindings, Address::Work { task: INDEPENDENT });
        assert_eq!(name.name.as_deref(), Some(b"Fix my witness".as_slice()));
        let mut found = None;
        for row in styled(&tree, look::FLIGHT_LINE) {
            if subtree_contains(&tree, row, name) {
                found = Some(row);
            }
        }
        let row = found.unwrap();
        let text = subtree_text(&tree, row);
        assert_eq!(text.as_ref(), skein_lib::bytes::concat(&[b"Fix my witness", state]).as_ref());
        assert!(child_styled(&tree, row, look::FLIGHT_BAR).is_none());
        let count = child_styled(&tree, row, look::FLIGHT_COUNT).expect("aligned count cell");
        assert!(count.text.is_empty());
        assert!(!has(&tree, "Witness pull request"));
        assert!(page.out.is_empty());
    }
}

#[test]
fn a_failed_work_part_does_not_replace_the_last_success() {
    let (mut page, mut roots, _) = compact_flight();
    let before = page.tree(&f::browser_words()).0;
    roots[0].parts = list(&[c::RowPart::Unknown]);
    page.live(page.roots, &roots);
    assert_eq!(section_trees(&page.tree(&f::browser_words()).0), section_trees(&before));
    roots[0].parts = list(&[work_part(0, None, 0)]);
    page.live(page.roots, &roots);
    let after = page.tree(&f::browser_words()).0;
    let lines = f::nodes_text(flight_nodes(&after));
    for stale in [b"2 reds".as_slice(), b"failed"] {
        assert!(skein_lib::bytes::find(&lines, stale).is_none());
    }
    assert!(page.out.is_empty());
}

#[test]
fn whole_summaries_give_eight_segments_then_one_proportional_bar() {
    const SEGMENT_LIMIT: u32 = 8; // work.md, 1, Bar.
    const CONTINUOUS: u32 = 9; // One beyond the segment limit.
    let (mut page, mut roots, _) = compact_flight();
    for (total, segments, waiting, count) in [(SEGMENT_LIMIT, true, 1, b"2 / 8"), (CONTINUOUS, false, 2, b"2 / 9")] {
        roots[0].ordinary_delegates = c::OrdinaryDelegates { done: 2, running: 3, waiting, total };
        page.live(page.roots, &roots);
        let (tree, _) = page.tree(&f::browser_words());
        let rows = styled(&tree, look::FLIGHT_LINE);
        let bar = child_styled(&tree, rows[0], look::FLIGHT_BAR).expect("gathering bar");
        assert_eq!(bar.fraction, Some(Fraction { done: 2, total: u64::from(total) }));
        let count_cell = child_styled(&tree, rows[0], look::FLIGHT_COUNT).expect("gathering count");
        assert_eq!(subtree_text(&tree, count_cell).as_ref(), count);
        assert_eq!(bar.styles.as_slice().contains(&look::FLIGHT_SEGMENTS), segments);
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
                assert_eq!(share.fraction, Some(Fraction { done: u64::from(size), total: u64::from(CONTINUOUS) }));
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

fn delegate_reads(page: &Fixture, parent: u64) -> (Token, Token) {
    let mut watch_token = None;
    let mut read_token = None;
    for request in &page.out {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down } } = request {
            if let Down::Open { watch, subject: Watchable::Jig(c::Subject::Tasks { query, .. }), .. } = down {
                assert_eq!(query.parent, Some(parent));
                assert_eq!(query.parts.len(), 1);
                assert!(watch_token.replace(*watch).is_none());
            } else if let Down::Read { read, what: Readable::Jig(c::Read::Tasks { query, .. }) } = down {
                assert_eq!(query.parent, Some(parent));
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
        recipe: None,
        attention: None,
        step: None,
        goal_branch_landing: Some(w::GoalBranchLanding { goal: branch_goal, at: RECENT }),
    };
    row.parts = list(&[family_part(part.encode(&w::CEILINGS).unwrap())]);
    row
}

#[test]
fn dashboard_tags_open_and_fold_independently_across_equal_deliveries() {
    let fixture = Fixture::at_with_dismissals(Address::Home { project: f::PROJECT }, &[f::PROJECT]);
    let (mut page, roots, kids) = compact_flight_at(fixture);
    let mut status = f::home::status_parts();
    status.read = Some(RECENT);
    status.previous = None;
    f::home::deliver_status(&mut page.root, page.status, &status);
    check_live_accordion(page, &roots, &kids);
}

fn check_live_accordion(mut page: Fixture, roots: &[c::TaskLine], kids: &[c::TaskLine]) {
    assert!(!has(&page.tree(&f::browser_words()).0, "C4 running"));
    page.press_tag(M, State::Collapsed);
    let (milestone_watch, milestone_read) = delegate_reads(&page, M);
    page.answer(milestone_read, ended_page(&[]));
    page.live(milestone_watch, kids);
    page.out = Queue::uncapped();
    page.press_tag(GOAL, State::Collapsed);
    let (watch, read) = delegate_reads(&page, GOAL);
    let mut landed = [landed_delegate(32, b"Another branch", M), landed_delegate(31, b"Into this goal", GOAL)];
    landed[1].recipe = Some(b"change".as_slice().into());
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
        "▸goalC4 runningrunning",
        "·goalC5 waitingwaiting",
        "✓changeInto this goal07:54landed",
        "✓Another branchlanded",
        "▸A direct taskrunning",
    ]) {
        assert_eq!(subtree_text(&tree, row).as_ref(), expected.as_bytes(), "{expected}");
    }
    let recipes = styled(&tree, look::FLIGHT_RECIPE);
    assert_eq!(recipes.len(), details.len(), "one recipe column per direct task");
    for (row, recipe) in details.iter().zip(recipes.iter()) {
        assert!(subtree_contains(&tree, row, recipe), "each row contains its recipe column");
        let style = recipe.styles.as_slice().first().expect("recipe column style");
        assert_eq!(look::NAMES.style(*style), Some(b"temper-flight-recipe".as_slice()));
    }
    assert!(styled(&tree, look::FLIGHT_MARK)[2].styles.as_slice().contains(&look::FLIGHT_GOOD));
    assert!(!has(&tree, "08:00landed"), "not the delegate's end time");
    page.out = Queue::uncapped();
    page.live(watch, &live);
    page.live(page.roots, roots);
    assert!(page.out.is_empty());
    let after = page.tree(&f::browser_words()).0;
    assert!(flight_nodes(&after) == flight_nodes(&tree), "equal deliveries don't fold or displace rows");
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

fn flight_nodes(tree: &Tree) -> &[skein_ui::Node] {
    for (at, node) in tree.nodes().iter().enumerate() {
        if node.styles.as_slice().contains(&look::FLIGHT_ROWS) {
            let end = at.checked_add(usize::try_from(node.size).unwrap()).unwrap();
            return tree.nodes().get(at..end).expect("flight rows lie within the tree");
        }
    }
    panic!("the Dashboard has flight rows");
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

fn shown_changes_panel(page: &Fixture) -> &w::ChangesPanel {
    let temper_client_domain::pages::changes::State::Shown(panel) = page.root.pages().changes().unwrap().state() else {
        panic!("changes shown");
    };
    panel
}

#[test]
fn landed_rows_use_inside_rather_than_the_legacy_milestone() {
    const PIECE: u64 = 20;
    const PIECE_CHANGE: u64 = 21;
    const NO_WAY: u64 = 22;
    const ENCLOSING: u64 = 23;
    let mut page = Fixture::new();
    page.populate(false);
    let no_way = w::ChangesLanded {
        title: b"Change without a way".as_slice().into(),
        goal: Some(origin(GOAL, b"Legacy goal")),
        milestone: Some(origin(M, b"Legacy milestone")),
        ..day_landing(NO_WAY, RECENT)
    };
    let nested = w::ChangesLanded {
        work: Some(w::WorkLanding {
            piece: origin(PIECE, b"Index the notes"),
            inside: Some(origin(ENCLOSING, b"Organise the archive")),
        }),
        task: PIECE_CHANGE,
        title: b"Pull title".as_slice().into(),
        ..no_way.clone()
    };
    let panel = w::ChangesPanel { landed_default: list(&[nested, no_way]), ..f::home::empty_changes() };
    send_changes_panel(&mut page, &panel);
    for words in [f::browser_words(), f::words()] {
        let (tree, bindings) = page.tree(&words);
        let rows = styled(&tree, look::WORK_DAY_TITLE);
        let [nested, independent] = rows.as_ref() else { panic!("two landing titles") };
        for (row, task, expected) in [
            (*nested, PIECE, "Index the notes in Organise the archive"),
            (*independent, NO_WAY, "Change without a way"),
        ] {
            let link = title_link(&tree, &bindings, home_piece_address(words.shell, task));
            assert!(subtree_contains(&tree, row, link));
            assert_eq!(subtree_text(&tree, row).as_ref(), expected.as_bytes());
        }
        let suffixes = styled(&tree, look::WORK_DAY_INSIDE);
        let [suffix] = suffixes.as_ref() else { panic!("one enclosing piece was recorded") };
        assert_eq!(subtree_text(&tree, suffix).as_ref(), b" in Organise the archive");
        assert!(suffix.link.is_none(), "the suffix is not another task link");
    }
}

#[test]
fn a_line_needs_whole_counts_but_never_waits_on_its_own_read() {
    const DONE: u32 = 3; // Three finished ordinary delegates and one still running.
    const TOTAL: u32 = 4;
    let mut page = Fixture::new();
    page.populate(false);
    let mut own = milestone_line();
    way_root(&mut own, b"campaign");
    page.out = Queue::uncapped();
    own.ordinary_delegates = c::OrdinaryDelegates { done: DONE, running: 1, waiting: 0, total: TOTAL };
    page.live(page.roots, core::slice::from_ref(&own));
    assert!(page.out.is_empty(), "a folded gathering needs no row reads");
    let (tree, _) = page.tree(&f::browser_words());
    let counts = styled(&tree, look::FLIGHT_COUNT);
    let bars = styled(&tree, look::FLIGHT_BAR);
    let [count] = counts.as_ref() else { panic!("one count cell") };
    let [bar] = bars.as_ref() else { panic!("one bar") };
    assert_eq!(subtree_text(&tree, count).as_ref(), b"3 / 4");
    assert_eq!(bar.fraction, Some(Fraction { done: DONE.into(), total: TOTAL.into() }));
    assert_eq!(styled(&tree, look::FLIGHT_DONE).len(), usize::try_from(DONE).unwrap());
    assert_eq!(styled(&tree, look::FLIGHT_LIVE).len(), 1);
    assert!(has(&tree, "Store shape"));
    for absent in ["whole", "so far", "spent"] {
        assert!(!has(&tree, absent));
    }
}

#[test]
fn an_empty_track_sweeps_only_while_the_piece_moves() {
    use temper_fixtures::client_documents::entry;

    const QUESTION: u64 = 1;
    const HOLD: u64 = 1;
    let mut page = Fixture::new();
    page.populate(false);
    let mut goal = line(GOAL, b"Just started");
    way_root(&mut goal, b"mission");
    let active = c::ChipPhase::Active(c::RunStage::Running { attempt: 1 });
    let waiting = c::ChipPhase::Waiting { dependencies: list(&[M]), more: false, holds: false };
    let paused = c::ChipPhase::Held { reason: c::HoldCategory::Placed { hold: HOLD }, revision: 1 };
    let need = [entry(c::ObjectKey::Question { task: GOAL, message: QUESTION }, f::PROJECT, 1, NOW, None)];
    let label = Some(b"no parts yet".as_slice());
    let plain = &[look::FLIGHT_BAR, look::FLIGHT_EMPTY][..];
    for (phase, needs, state, styles) in [
        (
            active.clone(),
            &[][..],
            b"moving".as_slice(),
            &[look::FLIGHT_BAR, look::FLIGHT_EMPTY, look::FLIGHT_SWEEP][..],
        ),
        (waiting, &[][..], b"waiting", plain),
        (paused, &[][..], b"paused", plain),
        (active, &need[..], b"needs you", plain),
    ] {
        page.deliver_needs(needs);
        page.out.clear();
        goal.chip.phase = phase.compact();
        goal.chip.details.phase = phase;
        page.live(page.roots, core::slice::from_ref(&goal));
        let (tree, _) = page.tree(&f::browser_words());
        let bars = styled(&tree, look::FLIGHT_BAR);
        let counts = styled(&tree, look::FLIGHT_COUNT);
        let states = styled(&tree, look::FLIGHT_STATE);
        let ([bar], [count], [shown]) = (bars.as_ref(), counts.as_ref(), states.as_ref()) else {
            panic!("one track, count cell and state")
        };
        assert_eq!(bar.role, Role::Progress);
        assert_eq!(bar.styles.as_slice(), styles, "{state:?}");
        assert_eq!((bar.name.as_deref(), bar.fraction, bar.size), (label, None, 1));
        let [value] = bar.text.as_slice() else { panic!("one accessible value") };
        assert_eq!((value.run, Some(value.text.as_ref())), (skein_ui::Run::ValueText, label));
        assert!(count.text.is_empty());
        assert_eq!(subtree_text(&tree, shown).as_ref(), state);
        assert!(page.out.is_empty());
    }
}

#[test]
fn a_running_change_hides_progress_but_can_open_its_tasks() {
    let mut page = Fixture::new();
    page.populate(false);
    page.live(page.roots, &[independent_change()]);
    page.out.clear();
    let (tree, _) = page.tree(&f::browser_words());
    assert!(styled(&tree, look::FLIGHT_BAR).is_empty());
    let counts = styled(&tree, look::FLIGHT_COUNT);
    let states = styled(&tree, look::FLIGHT_STATE);
    let ([count], [state]) = (counts.as_ref(), states.as_ref()) else { panic!("one change row") };
    assert!(count.text.is_empty());
    assert_eq!(subtree_text(&tree, state).as_ref(), b"running");
    assert_eq!(state.styles.as_slice(), [look::FLIGHT_STATE]);
    page.press_tag(INDEPENDENT, State::Collapsed);
    let _opened = delegate_reads(&page, INDEPENDENT);
    let (tree, bindings) = page.tree(&f::browser_words());
    assert_eq!(toggle_tag(&tree, &bindings, INDEPENDENT).states.as_slice(), [State::Expanded]);
}

#[test]
fn change_roots_say_the_same_step_in_browser_and_terminal() {
    let mut page = Fixture::new();
    page.populate(false);
    let mut change = independent_change();
    for (step, word) in [
        (None, b"running".as_slice()),
        (Some(w::ChangeStep::Building), b"building"),
        (Some(w::ChangeStep::Repairing), b"repairing"),
        (Some(w::ChangeStep::Resolving), b"resolving"),
        (Some(w::ChangeStep::Reviewing), b"in review"),
    ] {
        change.parts = list(&[work_part(0, None, 0), change_part(step)]);
        page.live(page.roots, core::slice::from_ref(&change));
        let browser = page.tree(&f::browser_words()).0;
        let states = styled(&browser, look::FLIGHT_STATE);
        let [state] = states.as_ref() else { panic!("one change row") };
        assert_eq!(subtree_text(&browser, state).as_ref(), word);

        let terminal = page.tree(&f::words()).0;
        let mut print = skein_ui_text::Print::new(&f::tree_limits()).unwrap();
        skein_ui_text::render(&terminal, b"temper", None, &mut print);
        let tail = skein_lib::bytes::concat(&[b"Fix my witness", " · ".as_bytes(), word]);
        assert!(skein_lib::bytes::find(print.text.as_slice(), &tail).is_some(), "{tail:?}");
    }
}

#[test]
fn home_progress_keeps_the_milestone_quote_words() {
    const FAILED: u64 = 3;
    const WAITING: u64 = 5;
    let mut page = Fixture::at(Address::Home { project: f::PROJECT });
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
fn an_open_root_prefers_the_live_direct_task_over_an_ended_copy() {
    let (mut page, _, kids) = compact_flight();
    page.press_tag(M, State::Collapsed);
    let (watch, read) = delegate_reads(&page, M);
    let old = ended_goal(21, b"Stale ended goal", c::ChipEnding::Done(c::ResultValue::Report(text(b"done"))), RECENT);
    page.answer(read, ended_page(&[old]));
    page.live(watch, &kids);
    let (tree, _) = page.tree(&f::browser_words());
    assert!(has(&tree, "C4 running"));
    assert!(!has(&tree, "Stale ended goal"));
    assert_eq!(styled(&tree, look::FLIGHT_DETAIL).len(), 2, "the live delegate has no ended duplicate");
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
            for task in [GOAL, SIGN, INDEPENDENT] {
                let link = title_link(&tree, &bindings, home_piece_address(words.shell, task));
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
        let (mut page, mut roots, mut kids) = compact_flight();
        roots[0].chip.title = text(title);
        kids[1].chip.title = text(title);
        page.live(page.roots, &roots);
        page.press_tag(M, State::Collapsed);
        let (watch, read) = delegate_reads(&page, M);
        page.answer(read, ended_page(&[]));
        page.live(watch, &kids);
        for words in [f::browser_words(), f::words()] {
            let (tree, bindings) = page.tree(&words);
            let tasks: &[u64] = if words.shell == crate::words::Shell::Browser { &[M, 21] } else { &[M] };
            for &task in tasks {
                let address = if task == M { home_piece_address(words.shell, task) } else { Address::Task { task } };
                let link = title_link(&tree, &bindings, address);
                assert!(skein_lib::bytes::find(link.name.as_deref().unwrap(), cut).is_some());
                assert!(skein_lib::bytes::find(&subtree_text(&tree, link), cut).is_some());
            }
        }
    }
}

#[test]
fn changes_keeps_catching_up_inside_the_head_facts() {
    let mut page = Fixture::at(Address::Changes { project: f::PROJECT });
    page.populate(false);
    let mut panel = shown_changes_panel(&page).clone();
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
        send_changes_panel(&mut page, &panel);
        assert_eq!(shown_changes_panel(&page).catching_up, panel.catching_up, "new delivery reaches page");
        for words in [f::browser_words(), f::words()] {
            let (tree, _) = draw_work_list(&page, &words, crate::pages::changes::main);
            let facts = styled(&tree, look::PIECE_FACTS);
            let [facts] = facts.as_ref() else { panic!("one facts line") };
            assert_eq!(facts.role, Role::Paragraph);
            assert!(subtree_contains(&tree, styled(&tree, look::WORK_INTRO)[0], facts));
            let fact_text = subtree_text(&tree, facts);
            assert_eq!(has(&tree, "Catching up"), expected.is_some());
            let expected = match expected {
                Some(progress) => {
                    skein_lib::bytes::concat(&["nothing has landed yet·".as_bytes(), progress.as_bytes()])
                }
                None => b"nothing has landed yet".as_slice().into(),
            };
            assert_eq!(fact_text, expected);
        }
    }
}

#[test]
fn changes_rows_keep_the_full_change_link_before_the_goal() {
    const LONG_GOAL: &[u8] =
        b"Read the records in order, keep old forecasts beside every conclusion, and share the new ones";
    let mut page = Fixture::at(Address::Changes { project: f::PROJECT });
    page.populate(true);
    let mut panel = shown_changes_panel(&page).clone();
    let [(long, _), (edge, _)] = f::row_titles();
    for (title, goal) in [(long, b"Handoff".as_slice()), (long, LONG_GOAL), (edge, LONG_GOAL)] {
        let row = panel.queues.get_mut(0).unwrap().changes.get_mut(0).unwrap();
        row.title = title.into();
        row.goal = Some(origin(GOAL, goal));
        send_changes_panel(&mut page, &panel);
        for words in [f::browser_words(), f::words()] {
            let (tree, bindings) = draw_work_list(&page, &words, crate::pages::changes::main);
            let link = title_link(&tree, &bindings, home_piece_address(words.shell, QUEUED_GOAL));
            assert_eq!(link.name.as_deref(), Some(title));
            assert_eq!(link.hint.as_deref(), Some(title));
            assert_eq!(subtree_text(&tree, link).as_ref(), title);

            // The browser keeps FLIGHT_LINK's width and ellipsizes its WORK_DAY_INSIDE sibling first.
            let mut cell = None;
            for name in styled(&tree, look::FLIGHT_NAME) {
                if subtree_contains(&tree, name, link) {
                    assert!(cell.replace(name).is_none());
                }
            }
            let name = cell.expect("the link is in the row's title cell");
            assert!(link.styles.as_slice().contains(&look::FLIGHT_LINK));
            let inside = child_styled(&tree, name, look::WORK_DAY_INSIDE).expect("goal follows the title");
            assert!(!subtree_contains(&tree, link, inside));
            assert_eq!(
                name.size.checked_sub(1),
                link.size.checked_add(inside.size),
                "the link and suffix are direct siblings under the title cell"
            );
            let suffix = skein_lib::bytes::concat(&[b" in ", goal]);
            assert_eq!(subtree_text(&tree, inside), suffix);
            assert_eq!(subtree_text(&tree, name), skein_lib::bytes::concat(&[title, &suffix]));
        }
    }
}

fn home_piece_address(shell: crate::words::Shell, task: u64) -> Address {
    match shell {
        crate::words::Shell::Browser => Address::Work { task },
        crate::words::Shell::Terminal => Address::Task { task },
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

fn answer_rank(page: &Fixture, up: &Up) -> Option<u8> {
    if let Up::FamilyDelivered { watch, .. } = up {
        if *watch == page.changes {
            return Some(0);
        }
        if *watch == page.ways {
            return Some(1);
        }
    }
    if let Up::Watched { watch, .. } = up {
        if *watch == page.roots {
            return Some(2);
        }
        if *watch == page.needs {
            return Some(3);
        }
    }
    None
}

#[test]
fn sections_wait_for_their_reads_in_both_shells() {
    let mut source = Fixture::new();
    source.answers.clear();
    source.populate(true);
    let mut answers = List::uncapped();
    for up in &source.answers {
        if let Some(rank) = answer_rank(&source, up) {
            answers.push((rank, up.clone())).unwrap();
        }
    }
    let words = [f::browser_words(), f::words()];
    for last in 0_u8..4 {
        let mut page = Fixture::new();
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
                }
                *before = after;
            }
        }
        for (words, before) in words.iter().zip(&before) {
            let (tree, _) = page.tree(words);
            assert_eq!(before.len(), 2);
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
fn work_lists_complete_roots_beyond_the_watch_head() {
    let (mut page, roots, _) = compact_flight();
    page.cut_list(page.roots, &roots[..2], &roots[2..]);
    let (tree, _) = page.tree(&f::browser_words());
    assert_eq!(styled(&tree, look::FLIGHT_LINE).len(), 4);
    for title in ["Fix my witness", "Human check", "Store shape", "membership-handoff"] {
        assert!(has(&tree, title));
    }
    for title in ["The comment is stale", "C4 running"] {
        assert!(!has(&tree, title));
    }
}

#[test]
fn dashboard_foot_reads_branch_age_without_recent_landings() {
    let mut page = Fixture::new();
    let words = f::browser_words();
    let (pending, _) = page.tree(&words);
    assert!(styled(&pending, look::WORK_FILTERS).is_empty());
    assert!(styled(&pending, look::WORK_HEADLINE).is_empty());
    assert!(styled(&pending, look::WORK_LANDING).is_empty());

    let mut status = f::home::status_parts();
    status.branch = b"trunk".as_slice().into();
    status.queued = 0;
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
    assert!(!has(&status_only, "on the way"), "the foot cannot count before Changes arrives");
    assert!(!has(&status_only, "nothing has landed yet"));

    page.populate(false);
    let (ready, _) = page.tree(&words);
    assert!(has(&ready, "trunk last moved 2 min ago"));
    assert!(has(&ready, "nothing on the way"));
    assert!(has(&ready, "trunk red"));
    assert!(styled(&ready, look::WORK_DAY_ROW).is_empty());
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the fixture inspects a semantic tree without rendering")]
fn dashboard_landings_shift_at_the_hour_and_fold_after_eight() {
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
    assert!(styled(&text, look::HOME_TILE_HOUR).is_empty());
    assert_eq!(styled(&text, look::WORK_DAY_ROW).len(), 11);
    assert!(
        text.nodes().iter().any(|n| n.link.is_some_and(|link| {
            bindings.decode(link.token, skein_ui::Act::Press)
                == Some(Action::Pages(Act::Go { address: Address::Task { task: 1 } }))
        })),
        "the folded remainder keeps its links in the terminal"
    );

    let (after, _) = page.tree_at(&words, &mut Times::new(Wall::from_nanos(NEXT)));
    assert_eq!(styled(&after, look::WORK_DAY_ROW).len(), 11);
    for row in styled(&after, look::WORK_DAY_TITLE) {
        assert_ne!(subtree_text(&after, row).as_ref(), b"Landing 1");
    }
    assert!(has(&after, "Landing 4"));
    let (empty, _) = page.tree_at(&words, &mut Times::new(Wall::from_nanos(NEXT + 24 * HOUR)));
    assert!(styled(&empty, look::WORK_SECTION).is_empty());
    assert!(styled(&empty, look::WORK_DAY_ROW).is_empty());
}

fn day_landing(task: u64, at: u64) -> w::ChangesLanded {
    w::ChangesLanded {
        work: None,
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

#[test]
fn tour_work_rings_its_exact_visible_root_and_expanded_child() {
    let (mut page, _, kids) = compact_flight();
    let child = kids[1].chip.task;
    let tasks = List::from_boxed(Box::new([M, child]));
    f::playground::focus(&mut page.root, &limits(), page.forges, w::TourFocus::Work(w::TourWork { tasks }));
    let browser = f::browser_words();
    let (tree, bindings) = page.tree(&browser);
    let rings = styled(&tree, look::PLAYGROUND_RING);
    assert_eq!(rings.len(), 1, "no ring on a folded child or any other root");
    assert!(rings[0].styles.as_slice().contains(&look::FLIGHT_LINE));
    assert!(subtree_contains(&tree, rings[0], title_link(&tree, &bindings, Address::Work { task: M })));
    page.press_tag(M, State::Collapsed);
    let (watch, read) = delegate_reads(&page, M);
    page.answer(read, ended_page(&[]));
    page.live(watch, &kids);
    let (tree, bindings) = page.tree(&browser);
    let rings = styled(&tree, look::PLAYGROUND_RING);
    assert_eq!(rings.len(), 2, "the other open child stays unringed");
    assert!(rings[1].styles.as_slice().contains(&look::FLIGHT_DETAIL));
    assert!(subtree_contains(&tree, rings[1], title_link(&tree, &bindings, Address::Task { task: child })));
    assert!(styled(&page.tree(&f::words()).0, look::PLAYGROUND_RING).is_empty());
}

fn work_page() -> Fixture {
    Fixture::at(Address::WorkOverview { project: f::PROJECT })
}

#[test]
fn work_flight_uses_the_dashboard_accordion_and_its_folds() {
    let (page, roots, kids) = compact_flight_at(work_page());
    check_live_accordion(page, &roots, &kids);
}

#[test]
fn opened_lines_show_their_parts_states_and_marks() {
    use temper_fixtures::client_documents::{entry, inbox, inbox_delivery};

    const KEPT: u64 = 20;
    const BUILDING: u64 = 21;
    const RUNNING: u64 = 22;
    const READER_WAIT: u64 = 23;
    const DESCENDANT: u64 = 24;
    let mut page = Fixture::new();
    page.populate(false);
    page.live(page.roots, &[independent_change()]);
    page.out.clear();
    page.press_tag(INDEPENDENT, State::Collapsed);
    let (watch, read) = delegate_reads(&page, INDEPENDENT);
    page.answer(read, ended_page(&[]));

    let mut kept = line(KEPT, b"Kept change");
    kept.requester = c::Requester::Task(INDEPENDENT);
    kept.flags.conversation = false;
    kept.chip.executor = c::ChipExecutor::Procedure { connector: wire::FORGE, kind: 2 };
    kept.chip.details.details.executor = c::Executor::Procedure { connector: wire::FORGE, code: 2 };
    kept.chip.details.details.live_delegates = 0;
    kept.chip.phase = c::Phase::Idle;
    kept.chip.details.phase = c::ChipPhase::Active(c::RunStage::Idle);
    kept.waits_on = c::WaitsOn::Dependencies { pending: list(&[BUILDING]), count: 1 };
    kept.parts = list(&[change_part(Some(w::ChangeStep::Building))]);
    let mut building = kept.clone();
    building.chip.task = BUILDING;
    building.chip.title = text(b"Building change");
    building.chip.details.details.live_delegates = 1;
    building.delegates_total = 1;
    building.ordinary_delegates = c::OrdinaryDelegates { done: 0, running: 1, waiting: 0, total: 1 };
    building.waits_on = c::WaitsOn::Delegates;

    let mut running = milestone_goal(RUNNING, b"Running goal");
    running.requester = c::Requester::Task(INDEPENDENT);
    running.chip.phase = c::Phase::Running;
    running.chip.details.phase = c::ChipPhase::Active(c::RunStage::Running { attempt: 1 });
    let mut waiting = line(READER_WAIT, b"Asking the reader");
    waiting.requester = c::Requester::Task(INDEPENDENT);
    waiting.chip.details.details.live_delegates = 0;
    let reader = page.root.pages().me(page.root.client()).unwrap().party.number;
    waiting.waits_on = c::WaitsOn::Party {
        whom: c::Whom::Person(reader),
        entries: 1,
        task: READER_WAIT,
        kind: c::WaitedFor::Question,
    };
    page.live(watch, &[kept, building, running, waiting]);
    assert_opened_words(
        &page,
        ["·Kept changewaiting", "▸Building changebuilding", "▸Running goalrunning", "·Asking the readerwaiting on you"],
    );

    // A project need names the running goal as an ancestor of its asker.
    let need = entry(c::ObjectKey::Question { task: DESCENDANT, message: 1 }, f::PROJECT, 1, NOW, None);
    let selection = c::InboxSelection { cursor: need.cursor, goals: list(&[DESCENDANT, RUNNING, INDEPENDENT]) };
    let mut needs = inbox(list(&[need]), 1, c::Count { value: 0, limited: false }, 0, false);
    needs.selection = Some(list(&[selection]));
    page.up(inbox_delivery(page.needs, needs));
    assert_opened_words(
        &page,
        [
            "·Kept changewaiting",
            "▸Building changebuilding",
            "·Running goalwaiting on you",
            "·Asking the readerwaiting on you",
        ],
    );
}

fn assert_opened_words(page: &Fixture, expected: [&str; 4]) {
    let (tree, _) = page.tree(&f::browser_words());
    let rows = styled(&tree, look::FLIGHT_DETAIL);
    assert_eq!(rows.len(), expected.len());
    for (row, words) in rows.iter().zip(expected) {
        assert_eq!(subtree_text(&tree, row).as_ref(), words.as_bytes(), "{words}");
    }
}

fn indexed_page(mut page: Fixture, rows: &[c::TaskLine], after: Option<c::Cursor>) -> Fixture {
    for (read, ask) in page.reads() {
        if let c::Read::Tasks { query, .. } = ask {
            let answer = if query.work_roots { ended_window(rows, after.clone()) } else { ended_page(&[]) };
            page.answer(read, answer);
        }
    }
    let mut live = line(GOAL, b"Live goal title");
    way_root(&mut live, b"mission");
    page.live(page.roots, &[live]);
    page.offers(OFFERS);
    page.empty_needs();
    page.populate_panel(false, None);
    page
}

const OUTCOME_LANDED: u64 = 70;
const OUTCOME_PUSH: u64 = 71;
const OUTCOME_DONE: u64 = 72;
const OUTCOME_FAILED: u64 = 73;
const OUTCOME_CLOSED: u64 = 74;
const MINUTE_NANOS: u64 = 60_000_000_000;

fn change_result(task: u64, kind: u16) -> c::ResultValue {
    c::ResultValue::Change {
        kind,
        part: c::Part { connector: wire::FORGE, kind: c::PartKind::Result, key: c::PartKey::Number(task) },
        words: text(b"Typed change result"),
    }
}

// Task, title, Jig ending, age in minutes, short span, outcome, mark colour,
// linkability, and the recorded way.
type EndedCase<'a> = (u64, &'a [u8], c::ChipEnding, u64, &'a str, &'a str, skein_ui::Style, bool, Option<&'a [u8]>);

#[expect(clippy::disallowed_methods, reason = "test finds a styled descendant in a semantic tree")]
fn child_styled<'a>(tree: &'a Tree, parent: &skein_ui::Node, style: skein_ui::Style) -> Option<&'a skein_ui::Node> {
    styled(tree, style).into_iter().find(|node| !core::ptr::eq(parent, *node) && subtree_contains(tree, parent, node))
}

fn check_ended_row(tree: &Tree, bindings: &Bindings, row: &skein_ui::Node, case: &EndedCase<'_>) {
    let (task, title, _, _, age, outcome, mark, linkable, way) = case;
    for (style, expected) in
        [(look::FLIGHT_NAME, *title), (look::FLIGHT_COUNT, age.as_bytes()), (look::FLIGHT_STATE, outcome.as_bytes())]
    {
        let cell = child_styled(tree, row, style).expect("shared column");
        assert_eq!(subtree_text(tree, cell).as_ref(), expected);
    }
    let state = child_styled(tree, row, look::FLIGHT_STATE).expect("state cell");
    assert!(child_styled(tree, state, *mark).is_some());
    if let Some(tag) = child_styled(tree, row, look::FLIGHT_TAG) {
        assert_eq!(Some(subtree_text(tree, tag).as_ref()), *way);
        assert_flight_tag_class(tag, "temper-flight-way-3");
    } else {
        assert!(way.is_none());
    }
    let title_cell = child_styled(tree, row, look::FLIGHT_LINK).expect("title");
    if *linkable {
        assert_eq!(title_cell.id, title_link(tree, bindings, Address::Work { task: *task }).id);
    } else {
        assert_eq!(title_cell.role, Role::Text);
        assert!(title_cell.binding.is_none());
    }
    assert!(child_styled(tree, row, look::FLIGHT_BAR).is_none());
}

#[test]
fn ended_work_draws_the_indexed_ways_ages_and_typed_outcomes() {
    const LANDED_TITLE: &[u8] = b"Use the title of the work root, not the title of the pull request";
    let cancelled = c::ChipEnding::Cancelled {
        reason: text(b"Closed by the owner"),
        result: Some(change_result(OUTCOME_CLOSED, 1)),
        by: c::Requester::Person(1),
        at: NOW,
    };
    let cases: &[EndedCase<'_>] = &[
        (
            OUTCOME_LANDED,
            LANDED_TITLE,
            c::ChipEnding::Done(change_result(OUTCOME_LANDED, 1)),
            26,
            "26 min",
            "✓ landed",
            look::FLIGHT_GOOD,
            true,
            Some(b"fix"),
        ),
        (
            OUTCOME_PUSH,
            b"A pushed result",
            c::ChipEnding::Done(change_result(OUTCOME_PUSH, 2)),
            180,
            "3 h",
            "✓ done",
            look::FLIGHT_GOOD,
            false,
            Some(b"fix"),
        ),
        (
            OUTCOME_DONE,
            b"A plain result",
            c::ChipEnding::Done(c::ResultValue::Words(text(b"Done"))),
            1440,
            "1 d",
            "✓ done",
            look::FLIGHT_GOOD,
            true,
            None,
        ),
        (
            OUTCOME_FAILED,
            b"An ended failure",
            c::ChipEnding::Failed(text(b"Failed")),
            2880,
            "2 d",
            "✕ failed",
            look::FLIGHT_SIGNAL,
            true,
            Some(b"fix"),
        ),
        (
            OUTCOME_CLOSED,
            b"Closed after a result",
            cancelled,
            4320,
            "3 d",
            "– closed",
            look::FLIGHT_MUTED,
            true,
            Some(b"fix"),
        ),
    ];
    let mut history = List::uncapped();
    for (task, title, ending, age, _, _, _, linkable, way) in cases {
        let mut row = ended_goal(*task, title, ending.clone(), NOW.as_nanos() - age * MINUTE_NANOS);
        row.work = *task;
        row.flags.conversation = false;
        if let Some(way) = way {
            way_root(&mut row, way);
        }
        row.summary_only = !linkable;
        history.push(row).unwrap();
    }
    let mut chat =
        ended_goal(CHAT, b"Exclude this conversation", c::ChipEnding::Done(c::ResultValue::Words(text(b"ok"))), RECENT);
    way_root(&mut chat, b"chat");
    chat.flags.conversation = true;
    history.push(chat).unwrap();
    let page = indexed_page(work_page(), history.as_slice(), None);
    let (tree, bindings) = page.tree(&f::browser_words());
    assert!(has(&tree, "Shop · Work"));
    assert!(has(&tree, "1 in flight."));
    assert!(has(&tree, "newest first"));
    assert!(!has(&tree, "Exclude this conversation"));
    assert!(!has(&tree, "Landed, last 24 h"));
    let headings = styled(&tree, look::GOALS_SECTION_TITLE);
    assert_eq!(headings.last().unwrap().name.as_deref(), Some(b"Ended".as_slice()));
    let [ended] = &*styled(&tree, look::WORK_ENDED_ROWS) else { panic!("one ended grid") };
    let mut cases = cases.iter();
    for row in styled(&tree, look::FLIGHT_LINE) {
        if subtree_contains(&tree, ended, row) {
            check_ended_row(&tree, &bindings, row, cases.next().expect("one line per indexed root"));
        }
    }
    assert!(cases.next().is_none());
}

#[test]
fn the_bound_show_more_button_pages_an_empty_cut() {
    let after = c::Cursor::new(Box::from(b"older work".as_slice()), 32).unwrap();
    let mut page = indexed_page(work_page(), &[], Some(after.clone()));
    let (tree, bindings) = page.tree(&f::browser_words());
    let [more] = &*styled(&tree, look::GOALS_MORE) else { panic!("the empty cut has a Show more button") };
    assert_eq!(more.name.as_deref(), Some(b"Show more".as_slice()));
    assert_eq!(more.role, Role::Button);
    let action = bindings.decode(more.binding.unwrap().token, skein_ui::Act::Press).expect("bound button");
    assert_eq!(action, Action::Pages(Act::MoreEndedWork { project: f::PROJECT }));
    page.event(Event::Act { action });
    let reads = page.reads();
    let [(_, c::Read::Tasks { query, live: None, ended })] = reads.as_ref() else {
        panic!("one ended read: {reads:?}")
    };
    assert!(query.work_roots);
    assert_eq!(ended.as_ref(), Some(&after));
}
