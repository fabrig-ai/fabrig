//! Work's three read lists, five filters and both shells (client/pages/README.md).
use super::{chats, fixtures as f};

use crate::{
    frame::Bindings,
    look,
    pages::work,
    words::{Times, Words},
};

use jig_client::{Down, Readable, Readout, Up, Watchable, contract as c};

use skein_lib::{List, Queue, Time, Token, Wall};

use skein_ui::{Builder, Role, Tree};

use temper_client_domain::{Address, Domain, Event, Place, Request, WorkFilter};

use temper_client_protocol_wire::{self as wire, v1 as w};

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
    // The small whole project opens three lists, reports and provenance together.
    limits.client.domain.handles = 64;
    limits.client.domain.reads = 32;
    limits.client.exchanges = 32;
    limits
}

struct Fixture {
    root: Domain,
    out: Queue<Request>,
    goals: Token,
    needs: Token,
    me: Token,
    inbox: Token,
    chats: Token,
    changes: Token,
}

impl Fixture {
    fn new() -> Self {
        let (mut root, me, _, _, _, _, _, inbox) = f::root_at_with_values(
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
        let mut milestone = goal.clone();
        milestone.number = 1;
        milestone.name = Some(b"milestone".as_slice().into());
        milestone.shown = text(b"milestone");
        milestone.flags.ended_by = c::EndedBy::Requester;
        frame.projects.get_mut(0).unwrap().templates = list(&[chat, milestone, goal]);
        f::deliver_me(&mut root, me, frame);
        let mut fixture = Self {
            root,
            out: Queue::uncapped(),
            goals: Token::new(0),
            needs: Token::new(0),
            me,
            inbox: inbox.expect("standing inbox watch"),
            chats: Token::new(0),
            changes: Token::new(0),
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
    fn project_needs(&mut self, rows: &[c::InboxEntry]) {
        let rows = list(rows);
        let count = rows.len();
        self.up(Up::Watched {
            watch: self.needs,
            event: c::WatchEvent::Delivered(c::Delivery::Inbox(Box::new(temper_fixtures::client_documents::inbox(
                rows,
                count,
                c::Count { value: 0, limited: false },
                0,
                false,
            )))),
        });
    }
    fn populate(&mut self, full: bool) {
        let mut goal = line(GOAL, b"membership-handoff");
        goal.label = 8;
        goal.tracked = Some(1);
        goal.delegates_done = 6;
        goal.delegates_total = 9;
        goal.budget.numbers.spent = 31;
        goal.budget.numbers.budget = 50;
        goal.parts = list(&[temper_fixtures::client_documents::goal_part(
            Some((b"Six of nine tasks landed.", Wall::from_nanos(RECENT))),
            None,
        )]);
        self.live(self.goals, if full { core::slice::from_ref(&goal) } else { &[] });
        let mut draft = line(DRAFT, b"Read barriers");
        draft.parts = list(&[temper_fixtures::client_documents::chat_part(Some(b"Read barriers"))]);
        let chat_lines = [line(CHAT, b"The comment is stale"), draft];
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
        self.project_needs(&[]);
        self.family(self.changes, wire::changes_panel(&work_changes(full)));
    }
    fn family(&mut self, watch: Token, bytes: Box<[u8]>) {
        let digest = skein_lib::sha256::digest(&bytes);
        let record = jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes };
        self.up(Up::FamilyDelivered { watch, record, digest });
    }
    fn offer_milestone(&mut self) -> Token {
        let mut out = f::milestones::offer(&mut self.root, self.me, &limits());
        let watch = f::milestones::watch(&out, Some(f::milestones::LABEL), None, limits().client.domain.rows);
        while let Some(request) = out.pop() {
            self.out.push(request);
        }
        watch
    }
    fn tree(&self, words: &Words) -> (Tree, Bindings) {
        let mut b = Builder::new(&f::tree_limits());
        let mut bindings = Bindings::new(f::tree_limits().bindings);
        b.open(Role::Page);
        work::main(&mut b, &self.root, words, &mut bindings, f::PROJECT, &mut Times::new(NOW));
        b.close();
        (b.finish(), bindings)
    }
}

fn work_changes(full: bool) -> w::ChangesPanel {
    let mut queued = List::with_capacity(3);
    if full {
        for (task, title) in [
            (QUEUED_GOAL, b"Witness retention".as_slice()),
            (QUEUED_CHAT, b"Comment rewritten"),
            (INDEPENDENT, b"Witness rejoin test"),
        ] {
            queued
                .push(w::ChangesQueued {
                    goal: if task == QUEUED_GOAL { Some(origin(GOAL)) } else { None },
                    chat: if task == QUEUED_CHAT { Some(origin(CHAT)) } else { None },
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
            goal: Some(origin(GOAL)),
            chat: None,
            milestone: Some(w::ChangeFrom { task: 100, title: b"Store shape".as_slice().into() }),
            signed: list(&[w::ChangesSigned {
                party: 5,
                name: Some(b"Sam".as_slice().into()),
                head: [0; 32],
                at: RECENT,
            }]),
            commit: [0xab; 32],
            default_branch: true,
            task: LANDED,
            title: b"Handoff states".as_slice().into(),
            at: RECENT,
        }])
    } else {
        List::with_capacity(0)
    };
    w::ChangesPanel {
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
    }
}

fn question_need(task: u64) -> c::InboxEntry {
    temper_fixtures::client_documents::entry(c::ObjectKey::Question { task, message: 1 }, f::PROJECT, 1, NOW, None)
}

/// The same Work cards on Home: the milestone, goal waiting on you, lone held change and chat.
pub(super) fn home_progress_with_milestone() -> Domain {
    use temper_client_domain::pages::Act;
    let mut page = Fixture::new();
    page.populate(true);
    let mut panel = work_changes(true);
    // The third change was independent. Move it out of the queue, not out of Work.
    let queue = panel.queues.get_mut(0).unwrap();
    let independent = queue.changes.get(2).unwrap().clone();
    queue.changes = list(&queue.changes.as_slice()[..2]);
    panel.attending = list(&[w::ChangesAttending {
        task: independent.task,
        title: independent.title,
        since: RECENT,
        attention: w::Attention::ForgeHeld(w::AttentionForgeHeld { since: RECENT, hold: w::Hold::Repairs }),
    }]);
    page.family(page.changes, wire::changes_panel(&panel));

    let watch = page.offer_milestone();
    let mut milestone = line(f::milestones::TASK, b"Store shape");
    milestone.label = f::milestones::LABEL;
    milestone.tracked = Some(1);
    let mut child = line(f::milestones::TASK + 1, b"Keep the old shape");
    child.chip.phase = c::Phase::Active;
    child.chip.details.phase = c::ChipPhase::Active(c::RunStage::Idle);
    let totals = w::MilestoneTotals {
        task: f::milestones::TASK,
        done: 2,
        live: 1,
        failed: 0,
        closed: 0,
        ended: None,
        last_landing: None,
        spent: 0,
        reds: 0,
    };
    milestone.parts = list(&[f::milestones::part(None, totals, &[(child, Some(b"Old records stay readable."))], 0)]);
    page.live(watch, &[milestone]);
    for (read, what) in page.reads() {
        if let c::Read::Tasks { query, .. } = what
            && query.label == Some(f::milestones::LABEL)
        {
            page.answer(
                read,
                c::ReadValue::Tasks(Box::new(c::TaskPage {
                    ended_mark: 0,
                    live: List::uncapped(),
                    live_after: None,
                    ended: c::EndedGroup::None,
                })),
            );
        }
    }
    page.project_needs(&[question_need(GOAL)]);
    page.go(Address::Home { project: f::PROJECT });
    page.event(Event::Act { action: temper_client_domain::Action::Pages(Act::SkipToBegin) });
    page.root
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

const DRAFT_CHANGE: u64 = 23;
const DRAFT_CHANGE_TITLE: &[u8] = b"Budget figures";
const FORTY_MINUTES_AGO: u64 = NOW.as_nanos() - 40 * 60 * 1_000_000_000;

fn lone_attending(attention: w::Attention) -> w::ChangesPanel {
    w::ChangesPanel {
        attending: list(&[w::ChangesAttending {
            task: DRAFT_CHANGE,
            title: DRAFT_CHANGE_TITLE.into(),
            since: FORTY_MINUTES_AGO,
            attention,
        }]),
        ..f::home::empty_changes()
    }
}

fn assert_work_line(page: &Fixture, title: &str, state: &str) {
    for words in [f::browser_words(), f::words()] {
        let (tree, _) = page.tree(&words);
        let lines = styled(&tree, look::FLIGHT_LINE);
        assert_eq!(lines.len(), 1);
        let mut words = Box::default();
        for (at, node) in tree.nodes().iter().enumerate() {
            if core::ptr::eq(lines[0], node) {
                let end = at.checked_add(usize::try_from(node.size).expect("flight line size")).expect("line end");
                words = f::nodes_text(&tree.nodes()[at..end]);
                break;
            }
        }
        assert!(skein_lib::bytes::find(&words, title.as_bytes()).is_some());
        assert!(words.ends_with(state.as_bytes()), "the row's state is {state}: {words:?}");
    }
}

#[test]
fn work_marks_a_lone_held_change_then_clears_it() {
    let mut page = Fixture::new();
    page.populate(false);
    let panel = lone_attending(w::Attention::ForgeHeld(w::AttentionForgeHeld {
        since: FORTY_MINUTES_AGO,
        hold: w::Hold::Repairs,
    }));
    page.family(page.changes, wire::changes_panel(&panel));
    let held = "stuck";
    assert_work_line(&page, "Budget figures", held);
    page.project_needs(&[question_need(DRAFT_CHANGE)]);
    assert_work_line(&page, "Budget figures", "needs you");
    page.project_needs(&[]);
    assert_work_line(&page, "Budget figures", held);

    let queued = w::ChangesPanel {
        queues: list(&[w::ChangesQueue {
            waiting: 0,
            home: false,
            repository: b"owner/repo".as_slice().into(),
            branch: b"main".as_slice().into(),
            red: false,
            changes: list(&[w::ChangesQueued {
                task: DRAFT_CHANGE,
                title: DRAFT_CHANGE_TITLE.into(),
                ready_since: RECENT,
                checks_since: None,
                goal: None,
                chat: None,
                milestone: None,
            }]),
            way: w::Way::Queue,
            in_flight: None,
        }]),
        ..f::home::empty_changes()
    };
    page.family(page.changes, wire::changes_panel(&queued));
    assert_work_line(&page, "Budget figures", "landing");
}

#[test]
fn work_names_a_lone_repairing_change() {
    let mut page = Fixture::new();
    page.populate(false);
    let panel = lone_attending(w::Attention::Repairing(w::AttentionRepairing { why: w::Reason::Ci }));
    page.family(page.changes, wire::changes_panel(&panel));
    assert_work_line(&page, "Budget figures", "repairing");
}

#[test]
fn sections_wait_for_answers_omit_empty_and_draw_the_whole_small_project() {
    for words in [f::browser_words(), f::words()] {
        let mut page = Fixture::new();
        let (unread, _) = page.tree(&words);
        assert_eq!(
            styled(&unread, look::WORK_HEADLINE).len(),
            usize::from(words.shell == crate::words::Shell::Browser)
        );
        assert!(!has(&unread, "Nothing in flight yet."));
        assert!(styled(&unread, look::WORK_SECTION).is_empty());
        assert!(!has(&unread, "Nothing in flight yet."));
        page.populate(false);
        let (empty, _) = page.tree(&words);
        assert!(has(&empty, "Nothing in flight yet."));
        assert!(styled(&empty, look::WORK_SECTION).is_empty());
        let mut page = Fixture::new();
        page.populate(true);
        let (tree, bindings) = page.tree(&words);
        assert_eq!(skein_ui::outline::check(&tree), None);
        for value in [
            "Shop · Work",
            "Three in flight, one landed in the last 24 hours.",
            "3 queued",
            "In flight · 3",
            "what needs attention first, then newest started",
            "membership-handoff",
            "change",
            "Witness rejoin test",
            "chat",
            "The comment is stale",
            "Landed, last 24 h · 1",
            "in Store shape",
        ] {
            assert!(has(&tree, value), "missing {value}");
        }
        assert_eq!(styled(&tree, look::FLIGHT_LINE).len(), 3);
        if words.shell == crate::words::Shell::Browser {
            assert!(f::find(&tree, Role::Button, b"goal").is_some());
        } else {
            assert!(has(&tree, "goal"));
        }
        assert!(styled(&tree, look::FLIGHT_DETAIL).is_empty());
        for absent in ["Witness retention", "Comment rewritten", "Written by the goal", "31 of 50 spent"] {
            assert!(!has(&tree, absent));
        }
        assert_eq!(styled(&tree, look::WORK_SECTION).len(), 2);
        let mut addresses = List::uncapped();
        for node in tree.nodes() {
            if let Some(binding) = node.link {
                addresses.push(bindings.decode(binding.token, skein_ui::Act::Press)).unwrap();
            }
        }
        for address in [Address::Task { task: GOAL }, Address::Task { task: INDEPENDENT }, Address::Chat { task: CHAT }]
        {
            assert!(addresses.as_slice().contains(&Some(temper_client_domain::Action::Pages(
                temper_client_domain::pages::Act::Go { address }
            ))));
        }
        let view_limits = crate::Limits::of(&limits(), &words).unwrap();
        let mut full_view = crate::View::new(&view_limits, &limits(), words.clone(), f::FORGE);
        crate::build(&mut full_view, &page.root, NOW, &mut Queue::uncapped());
        assert!(has(full_view.tree(), "Three in flight, one landed in the last 24 hours."), "Work's root dispatch");
        assert_eq!(skein_ui::outline::check(full_view.tree()), None);
        for retired in ["Drafts ·", "read-barriers.md", "Open the draft"] {
            assert!(!has(full_view.tree(), retired), "retired Work affordance: {retired}");
        }
    }
}

/// The same store answers again, with independent goal, milestone and needs turns.
struct TurningWork {
    page: Fixture,
    watch: Token,
    goals: List<c::TaskLine>,
    milestone: c::TaskLine,
}

impl TurningWork {
    fn new() -> Self {
        let mut page = Fixture::new();
        page.populate(false);
        let watch = page.offer_milestone();
        let mut goals = List::uncapped();
        let mut children = List::uncapped();
        for (task, title, headline) in [
            (3, b"K3 codec records".as_slice(), b"K3 lands the codec's shape".as_slice()),
            (4, b"K4 codec reader", b"K4 keeps old records readable"),
            (5, b"K5 codec writer", b"K5 writes the new shape"),
            (6, b"K6 codec checks", b"K6 pins round trips"),
        ] {
            let mut goal = line(task, title);
            goal.label = 8;
            goal.tracked = Some(1);
            goal.requester = c::Requester::Task(f::milestones::TASK);
            goal.parts = list(&[temper_fixtures::client_documents::goal_part(
                Some((headline, Wall::from_nanos(RECENT))),
                Some(f::milestones::TASK),
            )]);
            if task == 3 {
                goal.chip.phase = c::Phase::Active;
                goal.chip.details.phase = c::ChipPhase::Active(c::RunStage::Running { attempt: 1 });
                goal.delegates_total = 1;
            }
            children.push((goal.clone(), Some(headline))).unwrap();
            goals.push(goal).unwrap();
        }
        for (task, title, headline, at) in [
            (1, b"Plain reader".as_slice(), b"The reader keeps its witness".as_slice(), Wall::from_nanos(RECENT)),
            (2, b"Plain writer", b"The writer keeps its witness", NOW),
        ] {
            let mut goal = line(task, title);
            goal.label = 8;
            goal.tracked = Some(1);
            goal.parts = list(&[temper_fixtures::client_documents::goal_part(Some((headline, at)), None)]);
            goals.push(goal).unwrap();
        }
        let mut milestone = line(f::milestones::TASK, b"Codec shape");
        milestone.label = f::milestones::LABEL;
        milestone.tracked = Some(1);
        let totals = w::MilestoneTotals {
            task: f::milestones::TASK,
            done: 2,
            failed: 0,
            closed: 0,
            live: 4,
            ended: None,
            last_landing: None,
            spent: 0,
            reds: 0,
        };
        milestone.parts = list(&[f::milestones::part(None, totals, children.as_slice(), 0)]);
        page.live(watch, core::slice::from_ref(&milestone));
        page.live(page.goals, goals.as_slice());
        let reads = page.reads();
        assert_eq!(reads.len(), 1, "the milestone's ended read opens");
        for (read, what) in reads {
            let c::Read::Tasks { query, .. } = what else { panic!("only the milestone's ended read opens") };
            assert_eq!(query.label, Some(f::milestones::LABEL));
            page.answer(
                read,
                c::ReadValue::Tasks(Box::new(c::TaskPage {
                    ended_mark: 0,
                    live: List::uncapped(),
                    live_after: None,
                    ended: c::EndedGroup::None,
                })),
            );
        }
        let mut story = Self { page, watch, goals, milestone };
        story.inbox();
        assert!(story.page.reads().is_empty(), "the first inbox delivery is no move");
        story.needs();
        assert!(story.page.reads().is_empty(), "every list has answered");
        story
    }

    fn goals(&mut self, part: Option<c::RowPart>) {
        let mut rows = self.goals.clone().into_boxed();
        if let Some(part) = part {
            for row in &mut rows {
                row.parts = list(core::slice::from_ref(&part));
            }
        }
        self.page.live(self.page.goals, &rows);
    }

    fn milestone(&mut self, part: Option<c::RowPart>) {
        let mut row = self.milestone.clone();
        if let Some(part) = part {
            row.parts = list(&[part]);
        }
        self.page.live(self.watch, &[row]);
    }

    fn inbox(&mut self) {
        let window = limits().client.domain.rows;
        let mut rows = List::with_capacity(window);
        for n in 0..window {
            let object = c::ObjectKey::PersonTask(u64::from(n) + 100);
            rows.push(temper_fixtures::client_documents::entry(object, f::PROJECT + 1, 1, NOW, None)).unwrap();
        }
        let inbox = temper_fixtures::client_documents::inbox(
            rows,
            window.checked_add(1).unwrap(),
            c::Count { value: 0, limited: false },
            0,
            true,
        );
        self.page.up(Up::Watched {
            watch: self.page.inbox,
            event: c::WatchEvent::Delivered(c::Delivery::Inbox(Box::new(inbox))),
        });
    }

    fn need() -> c::InboxEntry {
        temper_fixtures::client_documents::entry(
            c::ObjectKey::PersonTask(6),
            f::PROJECT,
            1,
            Wall::from_nanos(RECENT),
            None,
        )
    }

    fn needs(&mut self) {
        self.project_needs(Self::need(), &[6, f::milestones::TASK]);
    }

    fn project_needs(&mut self, row: c::InboxEntry, goals: &[u64]) {
        let cursor = row.cursor;
        let mut inbox =
            temper_fixtures::client_documents::inbox(list(&[row]), 1, c::Count { value: 0, limited: false }, 0, false);
        inbox.selection = Some(list(&[c::InboxSelection { cursor, goals: list(goals) }]));
        self.page.up(Up::Watched {
            watch: self.page.needs,
            event: c::WatchEvent::Delivered(c::Delivery::Inbox(Box::new(inbox))),
        });
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "the test compares UTF-8 text byte for byte with readable failure drawings"
    )]
    fn same(&mut self, words: &Words, first: &[u8], turn: &str) {
        let (tree, _) = self.page.tree(words);
        let text = f::text(&tree);
        assert_eq!(
            core::str::from_utf8(&text).unwrap(),
            core::str::from_utf8(first).unwrap(),
            "{turn}, {:?}",
            words.shell
        );
        assert!(self.page.reads().is_empty(), "{turn}: no unanswered follow-up read");
    }
}

#[test]
fn work_draws_the_same_through_partial_answers_in_turns() {
    for words in [f::browser_words(), f::words()] {
        let mut story = TurningWork::new();
        let (tree, _) = story.page.tree(&words);
        for value in ["In flight · 3", "Three in flight", "Codec shape", "needs you"] {
            assert!(has(&tree, value), "first drawing missing {value}");
        }
        assert_eq!(styled(&tree, look::FLIGHT_LINE).len(), 3, "no separate K3–K6 lines");
        assert!(styled(&tree, look::FLIGHT_DETAIL).is_empty());
        assert!(!has(&tree, "K3 codec records"), "nested titles are folded");
        assert!(!has(&tree, "The reader keeps its witness"), "no report in a flight line");
        assert!(!has(&tree, "In flight · 7"));
        let first = f::text(&tree);
        let busy = c::RowPart::Failed(c::PartFailure::Busy);
        for part in [busy.clone(), c::RowPart::Unknown] {
            story.goals(Some(part));
            story.same(&words, &first, "goals' parts not made");
            story.goals(None);
            story.same(&words, &first, "goals' parts whole again");
        }
        story.milestone(Some(busy.clone()));
        story.same(&words, &first, "milestone's part busy");
        story.milestone(None);
        story.same(&words, &first, "milestone's part whole again");
        story.inbox();
        story.same(&words, &first, "rail delivered");
        story.needs();
        story.same(&words, &first, "project needs delivered unchanged");
        for milestone_first in [true, false] {
            for part in [busy.clone(), c::RowPart::Unknown] {
                story.inbox();
                if milestone_first {
                    story.milestone(Some(part.clone()));
                    story.same(&words, &first, "milestone before goals");
                    story.goals(Some(part));
                } else {
                    story.goals(Some(part.clone()));
                    story.same(&words, &first, "goals before milestone");
                    story.milestone(Some(part));
                }
                story.same(&words, &first, "both watches' parts not made");
                story.needs();
                story.same(&words, &first, "project needs delivered before the parts return");
                if milestone_first {
                    story.goals(None);
                    story.same(&words, &first, "whole goals before milestone");
                    story.milestone(None);
                } else {
                    story.milestone(None);
                    story.same(&words, &first, "whole milestone before goals");
                    story.goals(None);
                }
                story.same(&words, &first, "all whole again");
            }
        }
    }
}

#[test]
fn work_draws_a_replaced_project_need_past_the_rail_window_without_a_request() {
    let mut story = TurningWork::new();
    let old = 6;
    let new = 5;
    let row = temper_fixtures::client_documents::entry(c::ObjectKey::PersonTask(new), f::PROJECT, 1, NOW, None);
    let (folded, bindings) = story.page.tree(&f::browser_words());
    let action = temper_client_domain::Action::Pages(temper_client_domain::pages::Act::ToggleWorkRow {
        project: f::PROJECT,
        task: f::milestones::TASK,
    });
    let mut opened = None;
    for tag in styled(&folded, look::FLIGHT_TAG) {
        if let Some(binding) = tag.binding
            && let Some(bound) = bindings.decode(binding.token, skein_ui::Act::Press)
            && bound == action
        {
            opened = Some(bound);
        }
    }
    story.page.event(Event::Act { action: opened.expect("the milestone tag") });
    let old_rows = story.page.tree(&f::browser_words()).0;
    assert_needs_goal(&old_rows, "K6 codec checks", true);
    assert_needs_goal(&old_rows, "K5 codec writer", false);
    story.project_needs(row, &[new, f::milestones::TASK]);
    assert!(story.page.out.is_empty(), "project delivery needs no request behind the rail window");
    let fresh_rows = story.page.tree(&f::browser_words()).0;
    assert_needs_goal(&fresh_rows, "K6 codec checks", false);
    assert_needs_goal(&fresh_rows, "K5 codec writer", true);
    assert!(!story.page.root.pages().goals().unwrap().needs_person(old));
}

fn assert_needs_goal(tree: &Tree, title: &str, needs_person: bool) {
    for (at, row) in tree.nodes().iter().enumerate() {
        if !row.styles.as_slice().contains(&look::FLIGHT_DETAIL) {
            continue;
        }
        let end = at.checked_add(usize::try_from(row.size).expect("row node count")).expect("row extent");
        let text = f::nodes_text(&tree.nodes()[at..end]);
        if skein_lib::bytes::find(&text, title.as_bytes()).is_some() {
            assert_eq!(skein_lib::bytes::find(&text, b"needs you").is_some(), needs_person, "{title}: {text:?}");
            return;
        }
    }
    panic!("missing goal row: {title}");
}

fn origin(task: u64) -> w::ChangeFrom {
    w::ChangeFrom { task, title: b"membership-handoff".as_slice().into() }
}

#[test]
fn work_shows_a_goal_repairing_its_close_check() {
    use temper_fixtures::client_documents::{close_attention, goal_part_with_closing};
    const TITLE: &str = "A goal repairing its close check";
    let mut page = Fixture::new();
    page.populate(false);
    let mut goal = line(GOAL, TITLE.as_bytes());
    goal.label = 8;
    goal.tracked = Some(1);
    for (fact, state) in
        [(Some(close_attention(true)), "repairing"), (Some(close_attention(false)), "repairing"), (None, "moving")]
    {
        goal.parts = list(&[goal_part_with_closing(None, None, true, fact, w::GoalClosing::Closing)]);
        page.live(page.goals, core::slice::from_ref(&goal));
        assert!(page.reads().is_empty(), "the close figure needs no row reads");
        assert_work_line(&page, TITLE, state);
    }
}
