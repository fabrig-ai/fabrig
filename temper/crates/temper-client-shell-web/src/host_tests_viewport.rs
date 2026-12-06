use super::tasks::{agent_document, detail_watch, tasks_host};
use super::*;
use crate::viewport::{self, Effect, Entry, Motion};
use jig_client::{Down, Readable, Readout, UnlinkedRequest, Up};
use skein_ui_web::{
    history::{History, Position},
    page::{Event as Native, Op},
};
use temper_client_view_kit::first_run as run;

const LIST: &[u8] = b"/playground-widget/tasks?kind=job&state=closing";
const DETAIL: &[u8] = b"/playground-widget/tasks/19?kind=job&state=closing";
const RAW_DETAIL: &[u8] = b"/playground-widget/tasks/19?kind=job&state=closing&raw";
const LEGACY_RAW_DETAIL: &[u8] = b"/playground-widget/tasks?raw&task=19&order=kind&state=closing&kind=job";
const NEXT_DETAIL: &[u8] = b"/playground-widget/tasks/20?kind=job&state=closing";
const LEGACY_DETAIL: &[u8] = b"/playground-widget/tasks?task=19&order=kind&state=closing&x=1&kind=job";
const FULL: &[u8] = b"/tasks/19";
const OTHER_PROJECT: &[u8] = b"/other/tasks";
const VISIBLE: Position = Position { page: (4.0, 320.0), scrollport: None };
const RECORDED: Position = Position { page: (10.0, 120.0), scrollport: None };
const RECORDED_DETAIL: Position = Position { page: RECORDED.page, scrollport: Some(185.0) };
const TASK: u64 = 19;
const EARLIER: u64 = 3;
const TAIL: u64 = 6;
const APPEND: u64 = 9;

struct World {
    host: Host,
    page: Page<'static>,
    history: History,
    tasks: viewport::Tasks,
    starting_watch: Option<Token>,
    starting_decided: Option<Token>,
}

struct Draw {
    entry: Option<Entry>,
    viewport: Option<Viewport>,
    checkpoint: Option<Position>,
    scroll: Option<Position>,
    effects: &'static [Effect],
    ops: Vec<Op>,
    motion: Motion,
    reset: bool,
}

impl World {
    fn at(path: &[u8]) -> Self {
        let mut host = tasks_host();
        let mut me = host.root.pages().me(host.root.client()).unwrap().clone();
        let mut other = me.projects.get(0).unwrap().clone();
        other.project = 4;
        other.name = temper_client_view_kit::goal::text(b"other");
        me.projects = List::from_boxed(Box::new([me.projects.get(0).unwrap().clone(), other]));
        host.client(jig_client::Event::Up {
            up: Up::Watched { watch: Token::new(0), event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(me))) },
        });
        host.went(path);
        let starting_watch = if let Address::Tasks { task: Some(TASK), .. } = host.root.pages().address() {
            Some(detail_watch(&host))
        } else if host.root.pages().address().inbox_filter().is_some() {
            Some(inbox_watch(&host))
        } else {
            None
        };
        let starting_decided = decided_watch(&host);
        let initial = host.report(Report::Start);
        assert_eq!(initial.show, None, "the opening path is already canonical");
        let page = page(&host.bounds.tree, Primary::Control);
        let mut world = Self {
            host,
            page,
            history: History::default(),
            tasks: viewport::Tasks::default(),
            starting_watch,
            starting_decided,
        };
        world.patch();
        world
    }

    fn patch(&mut self) -> viewport::Plan {
        self.paint(&mut Vec::new())
    }

    fn paint(&mut self, ops: &mut Vec<Op>) -> viewport::Plan {
        self.host.draw(&mut self.page, ops);
        self.tasks.paint(self.host.task_frame())
    }

    fn deliver_needs(&mut self) {
        use temper_fixtures::client_documents as docs;
        let watch = self.starting_watch.expect("opening inbox watch");
        let project = self.host.root.pages().address().inbox_filter().unwrap().project;
        let mut rows = List::with_capacity(2);
        for message in [FIRST_NEED, SECOND_NEED] {
            let object = c::ObjectKey::Question { task: TASK, message };
            let mut row = docs::entry(object, 3, message, Wall::from_nanos(message), None);
            row.project = project;
            rows.push(row).unwrap();
        }
        let inbox = docs::inbox(rows.clone(), 2, c::Count { value: 0, limited: false }, 0, false);
        self.up(docs::inbox_delivery(watch, inbox));
        if project.is_some() {
            self.deliver_scoped_needs(project, &rows);
        }
        for (message, words) in [(FIRST_NEED, b"First question?".as_slice()), (SECOND_NEED, b"Second question?")] {
            let read = self
                .host
                .out
                .iter()
                .find_map(|request| {
                    if let Request::Unlinked { request: UnlinkedRequest::Down { down: Down::Read { read, what } } } =
                        request
                        && *what == Readable::Jig(c::Read::Question { task: TASK, message })
                    {
                        Some(*read)
                    } else {
                        None
                    }
                })
                .expect("question card read");
            self.up(Up::ReadDone {
                read,
                result: Readout::Jig(c::ReadResult::Value(temper_client_view_kit::goal::question(
                    TASK, message, words,
                ))),
            });
        }
    }

    fn deliver_scoped_needs(&mut self, project: Option<u32>, rows: &List<c::InboxEntry>) {
        for group in [c::InboxReadGroup::Needs, c::InboxReadGroup::Updates] {
            let read = self
                .host
                .out
                .iter()
                .find_map(|request| {
                    let Request::Unlinked { request: UnlinkedRequest::Down { down: Down::Read { read, what } } } =
                        request
                    else {
                        return None;
                    };
                    let Readable::Jig(c::Read::Inbox { project: scope, group: section, .. }) = what else {
                        return None;
                    };
                    (*scope == project && *section == group).then_some(*read)
                })
                .expect("scoped inbox read");
            let page = c::InboxPage {
                selection: None,
                before: None,
                rows: if group == c::InboxReadGroup::Needs { rows.clone() } else { List::with_capacity(0) },
                after: None,
                cut: false,
            };
            self.up(Up::ReadDone {
                read,
                result: Readout::Jig(c::ReadResult::Value(c::ReadValue::Inbox(Box::new(page)))),
            });
        }
    }

    fn addressed_need(&self) -> Option<root::address::NeedKey> {
        let root = &self.host.root;
        root.pages().needs().open_all(root.pages().inbox()?, root.forge().approvals())?.key()
    }

    fn awaiting_activity(&mut self, tail: u64) -> (Token, Token) {
        let watch = self.starting_watch.expect("selected document watch at startup");
        self.document(watch, agent_document(tail));
        (watch, self.reading(None))
    }

    fn document(&mut self, watch: Token, task: c::Task) {
        self.up(Up::Watched { watch, event: c::WatchEvent::Delivered(c::Delivery::Task(Box::new(task))) });
    }

    fn up(&mut self, up: Up) {
        let before = self.host.task_frame();
        self.host.client(jig_client::Event::Up { up });
        self.tasks.reported(before, self.host.task_frame(), false, None);
    }

    fn reading(&self, before: Option<c::Cursor>) -> Token {
        let expected = Readable::Jig(c::Read::Activity { task: TASK, before, thinking: true });
        self.host
            .out
            .iter()
            .find_map(|request| {
                if let Request::Unlinked { request: UnlinkedRequest::Down { down: Down::Read { read, what } } } =
                    request
                    && *what == expected
                {
                    Some(*read)
                } else {
                    None
                }
            })
            .expect("selected page's outstanding activity read")
    }

    fn activity(&mut self, read: Token, rows: &[u64], before: Option<c::Cursor>) {
        self.activity_rows(read, rows.iter().copied().map(turn).collect(), before);
    }

    fn activity_rows(&mut self, read: Token, rows: Box<[c::DecodedActivityLine]>, before: Option<c::Cursor>) {
        let page = c::ActivityPage { rows: List::from_boxed(rows), before, after: None, cut: false };
        self.up(Up::ReadDone {
            read,
            result: Readout::Jig(c::ReadResult::Value(c::ReadValue::Activity(Box::new(page)))),
        });
    }

    fn turn_nodes(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.host
            .tree()
            .nodes()
            .iter()
            .filter(|node| node.styles.as_slice().contains(&temper_client_view::look::TASKS_TURN))
            .map(|node| node.id)
    }

    fn run_anchor(&self) -> NodeId {
        self.host
            .tree()
            .nodes()
            .iter()
            .find(|node| node.styles.as_slice().contains(&temper_client_view::look::TURN))
            .expect("keyed run slot")
            .id
    }

    fn request_earlier(&mut self) -> Token {
        self.host.event(Event::Act { action: root::Action::Pages(root::pages::Act::TasksEarlier) });
        self.reading(Some(earlier_cursor()))
    }

    fn go(&mut self, to: &[u8]) -> Draw {
        let address = match parse(to) {
            Place::Address(address) => address,
            Place::Named { name, page } => {
                let root = &self.host.root;
                let me = root.pages().me(root.client()).expect("typed address fixture has me");
                page.at(root::address::project_named(me, &name).expect("named address fixture lists the project"))
                    .expect("page fits the project")
            }
            other @ (Place::Approve { .. }
            | Place::Authorize { .. }
            | Place::AuthorizeMalformed
            | Place::Missing
            | Place::Root
            | Place::Public(_)) => panic!("a page's address: {other:?}"),
        };
        self.host.event(Event::Act { action: root::Action::Pages(root::pages::Act::Go { address: address.clone() }) });
        if matches!(address, Address::Tasks { task: Some(TASK), .. }) {
            // Resolve the link before the duties drain the unlinked fixture's watch.
            self.host.event(Event::Went { place: Place::Address(address) });
            self.starting_watch = Some(detail_watch(&self.host));
        }
        self.report(Report::Start)
    }

    fn pop(&mut self, to: &[u8]) -> Draw {
        self.pop_with(to, RECORDED)
    }

    fn pop_with(&mut self, to: &[u8], position: Position) -> Draw {
        let path = self.history.gone_to(to, position);
        self.report(Report::Place { path })
    }

    fn report(&mut self, report: Report) -> Draw {
        let returning = report.returning();
        let before = self.host.task_frame();
        let duties = self.host.report(report);
        self.tasks.reported(before, self.host.task_frame(), returning, duties.viewport);
        let entry = viewport::entry(duties.show, duties.viewport);
        let checkpoint = match &entry {
            Some(Entry::Show { replace, keep, .. }) => {
                let _leaving = self.history.writing(*replace, VISIBLE);
                keep.then(|| self.history.keep(VISIBLE))
            }
            Some(Entry::Checkpoint) => Some(self.history.keep(VISIBLE)),
            None => None,
        };
        let mut ops = Vec::new();
        let plan = self.paint(&mut ops);
        let focus = viewport::requested_focus(self.host.tree(), &ops);
        let effects = duties.viewport.unwrap_or(Viewport::Restore).after_patches(focus, &ops);
        let mut scroll = None;
        for effect in effects {
            match effect {
                Effect::Top => scroll = Some(Position::default()),
                Effect::Restore => scroll = self.history.take_scroll(plan.ready).or(scroll),
                Effect::Heading { .. } | Effect::CancelHeading => {}
            }
        }
        Draw {
            entry,
            viewport: duties.viewport,
            checkpoint,
            scroll,
            effects,
            ops,
            motion: plan.motion,
            reset: plan.reset,
        }
    }
}

fn turn(position: u64) -> c::DecodedActivityLine {
    turn_with(position, &[c::Block::Text(run::text(b"Committed turn"))])
}

fn turn_with(position: u64, blocks: &[c::Block]) -> c::DecodedActivityLine {
    let message = run::message(c::Speaker::Assistant, blocks);
    let mut row = run::turn(position, 9, u32::try_from(position).expect("fixture turn number"), &[message], 128);
    row.source.task = TASK;
    row.decoded.as_mut().expect("fixture turn archive").task = TASK;
    row
}

fn inbox_watch(host: &Host) -> Token {
    host.out
        .iter()
        .find_map(|request| {
            if let Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down: Down::Open { watch, subject: jig_client::Watchable::Jig(c::Subject::Inbox { .. }), .. },
                    },
            } = request
            {
                Some(*watch)
            } else {
                None
            }
        })
        .expect("inbox watch")
}

fn decided_watch(host: &Host) -> Option<Token> {
    use temper_client_protocol_wire::{self as wire, v1 as w};
    host.out.iter().find_map(|request| {
        let Request::Unlinked {
            request:
                UnlinkedRequest::Down {
                    down: Down::Open { watch, subject: jig_client::Watchable::Family { record, .. }, .. },
                },
        } = request
        else {
            return None;
        };
        let subject = wire::decode_watching(&record.bytes, &w::CEILINGS)?;
        let w::Watch::Decided(project) = subject.watch else { return None };
        (project.project == PLAYGROUND_PROJECT).then_some(*watch)
    })
}

fn earlier_cursor() -> c::Cursor {
    let bytes = b"before";
    c::Cursor::new(bytes.as_slice().into(), u32::try_from(bytes.len()).expect("cursor bytes")).expect("bounded cursor")
}

#[test]
fn a_tasks_list_move_keeps_the_viewport_and_back_restores_the_list_entry() {
    const PICKED: &[u8] = b"/playground-widget/tasks?kind=job";
    let mut world = World::at(LIST);
    let Draw { entry, checkpoint, scroll, effects, .. } = world.go(PICKED);
    assert_eq!(world.host.path(world.host.root.pages().address()).unwrap().as_ref(), PICKED);
    assert_eq!(entry, Some(Entry::Show { path: PICKED.into(), replace: false, keep: true }));
    assert_eq!((checkpoint, scroll), (Some(VISIBLE), None));
    assert_eq!(effects, &[Effect::CancelHeading]);

    for path in [LIST, PICKED] {
        let Draw { entry, checkpoint, scroll, .. } = world.pop(path);
        assert_eq!(world.host.path(world.host.root.pages().address()).unwrap().as_ref(), path);
        assert_eq!(entry, None);
        assert_eq!((checkpoint, scroll), (None, Some(RECORDED)));
    }
}

#[test]
fn tasks_detail_links_start_distinct_entries_at_the_top() {
    // The second row starts directly at the detail: there is no entry to go back to.
    for (from, to) in [(LIST, DETAIL), (DETAIL, LIST), (DETAIL, NEXT_DETAIL)] {
        let mut world = World::at(from);
        let Draw { entry, checkpoint, scroll, effects, .. } = world.go(to);
        assert_eq!(world.host.path(world.host.root.pages().address()).unwrap().as_ref(), to);
        assert_eq!(entry, Some(Entry::Show { path: to.into(), replace: false, keep: false }));
        assert_eq!(checkpoint, None);
        assert_eq!(scroll, Some(Position::default()));
        assert!(effects.contains(&Effect::Heading { new_page: true }));
    }
}

#[test]
fn tasks_detail_history_waits_at_the_destination_not_the_list() {
    let mut world = World::at(DETAIL);
    assert_eq!(world.pop(LIST).scroll, Some(RECORDED));
    let draw = world.pop(DETAIL);
    assert_eq!(world.host.path(world.host.root.pages().address()).unwrap().as_ref(), DETAIL);
    assert_eq!((draw.entry, draw.checkpoint, draw.scroll), (None, None, None));
    assert!(draw.effects.contains(&Effect::Restore));
}

#[test]
fn a_page_link_after_a_tasks_pop_starts_at_the_top() {
    for to in [FULL, OTHER_PROJECT] {
        let mut world = World::at(LIST);
        world.pop(DETAIL);
        let Draw { entry, checkpoint, scroll, effects, .. } = world.go(to);
        assert_eq!(entry, Some(Entry::Show { path: to.into(), replace: false, keep: false }));
        assert_eq!(checkpoint, None);
        assert_eq!(scroll, Some(Position::default()));
        assert!(effects.contains(&Effect::Heading { new_page: true }));
    }
}

#[test]
fn a_page_traversal_outside_the_census_restores_its_entry() {
    for to in [FULL, OTHER_PROJECT] {
        let mut world = World::at(LIST);
        world.go(DETAIL);
        let Draw { entry, checkpoint, scroll, .. } = world.pop(to);
        assert_eq!(entry, None);
        assert_eq!(checkpoint, None);
        assert_eq!(scroll, Some(RECORDED));
    }
}

#[test]
fn replacing_tasks_mode_keeps_the_viewport_and_pending_restore() {
    let mut world = World::at(DETAIL);
    let (_, read) = world.awaiting_activity(TAIL);
    world.pop_with(LEGACY_RAW_DETAIL, RECORDED_DETAIL);

    world.host.event(Event::Act { action: root::Action::Pages(root::pages::Act::TasksRaw) });
    let Draw { entry, viewport, checkpoint, scroll, motion, reset, .. } = world.report(Report::Start);
    assert!(!reset, "replacing the mode keeps the entry's scroll state");
    assert_eq!(world.host.path(world.host.root.pages().address()).unwrap().as_ref(), DETAIL);
    assert_eq!(entry, Some(Entry::Show { path: DETAIL.into(), replace: true, keep: false }));
    assert_eq!(viewport, Some(Viewport::InPlace));
    assert_eq!((checkpoint, scroll, motion), (None, None, Motion::None));

    world.activity(read, &[TAIL], None);
    let draw = world.report(Report::Start);
    assert_eq!((draw.scroll, draw.motion), (Some(RECORDED_DETAIL), Motion::None));
    assert_eq!(world.report(Report::Start).scroll, None, "restore the destination only once");
}

#[test]
fn traversal_to_raw_canonicalizes_and_restores_its_entry() {
    const RAW_POSITION: Position = Position { page: (0.0, 30.0), scrollport: Some(540.0) };
    let mut world = World::at(DETAIL);
    let (_, read) = world.awaiting_activity(TAIL);
    world.activity(read, &[TAIL], None);
    world.report(Report::Start);

    for (path, canonical, position) in [
        (LEGACY_RAW_DETAIL, Some(RAW_DETAIL), RAW_POSITION),
        (DETAIL, None, RECORDED_DETAIL),
        (RAW_DETAIL, None, RAW_POSITION),
    ] {
        let Draw { entry, viewport, checkpoint, scroll, motion, reset, .. } = world.pop_with(path, position);
        assert_eq!(world.host.path(world.host.root.pages().address()).unwrap().as_ref(), canonical.unwrap_or(path));
        assert_eq!((checkpoint, scroll, motion), (None, Some(position), Motion::None));
        assert_eq!(entry, canonical.map(|path| Entry::Show { path: path.into(), replace: true, keep: false }));
        assert_eq!(viewport, Some(Viewport::Restore));
        assert!(reset, "a traversal clears the previous entry's Latest state");
    }
}

#[test]
fn a_pop_canonicalizes_and_holds_scroll_until_activity_arrives() {
    let mut world = World::at(DETAIL);
    let (_, read) = world.awaiting_activity(TAIL);
    let Draw { entry, checkpoint, scroll, effects, .. } = world.pop_with(LEGACY_DETAIL, RECORDED_DETAIL);
    assert_eq!(world.host.path(world.host.root.pages().address()).unwrap().as_ref(), DETAIL);
    assert_eq!(entry, Some(Entry::Show { path: DETAIL.into(), replace: true, keep: false }));
    assert_eq!((checkpoint, scroll), (None, None));
    assert!(effects.contains(&Effect::Restore));
    assert_eq!(world.report(Report::Start).scroll, None, "facts alone do not lay out the transcript");
    world.activity(read, &[TAIL], None);
    let draw = world.report(Report::Start);
    assert_eq!((draw.scroll, draw.motion), (Some(RECORDED_DETAIL), Motion::None));
    assert_eq!(world.report(Report::Start).scroll, None, "history restores once");
}

#[test]
fn an_opening_detail_waits_for_real_committed_turns() {
    let mut world = World::at(DETAIL);
    let (watch, read) = world.awaiting_activity(TAIL);
    assert_eq!(world.report(Report::Start).motion, Motion::None);
    assert!(world.turn_nodes().next().is_none());

    world.activity(read, &[TAIL], None);
    assert_eq!(world.report(Report::Start).motion, Motion::OpenTail);
    let id = world.turn_nodes().next().expect("marked committed turn");
    let html = world.page.html();
    assert!(html.contains("temper-tasks-transcript-tail"));
    assert!(html.contains("temper-tasks-transcript-head"));
    assert!(!html.contains("role=\"log\""));
    assert_eq!(world.report(Report::Start).motion, Motion::MaintainTail, "opening does not repeat");

    world.document(watch, agent_document(APPEND));
    let read = world.reading(None);
    world.activity(read, &[APPEND, TAIL], None);
    assert_eq!(world.report(Report::Start).motion, Motion::FollowTail);
    assert_eq!(world.turn_nodes().next(), Some(id), "the existing commit keeps its DOM identity");
}

#[test]
fn a_fresh_entry_for_the_same_task_opens_the_transcript_tail() {
    let mut world = World::at(DETAIL);
    let (watch, read) = world.awaiting_activity(TAIL);
    world.activity(read, &[TAIL], None);
    world.report(Report::Start);
    world.go(LIST);
    world.up(Up::WatchEnded { watch, end: c::WatchEnd::Closed });

    let opening = world.go(DETAIL);
    let (_, read) = world.awaiting_activity(TAIL);
    let pending = world.report(Report::Start);
    world.activity(read, &[TAIL], None);
    let arrived = world.report(Report::Start);
    assert_eq!((opening.scroll, opening.motion), (Some(Position::default()), Motion::None));
    assert_eq!(pending.motion, Motion::None);
    assert_eq!((arrived.scroll, arrived.motion), (None, Motion::OpenTail));
    assert!(!arrived.ops.iter().any(|op| matches!(op, Op::Focus { .. } | Op::Reveal { .. })));
}

#[test]
fn tasks_keeps_the_tail_when_the_now_line_arrives_before_a_commit() {
    let mut world = World::at(DETAIL);
    let watch = world.starting_watch.expect("selected document watch");
    let mut idle = agent_document(TAIL);
    idle.chip.phase = c::Phase::Idle;
    idle.chip.details.phase = c::ChipPhase::Active(c::RunStage::Idle);
    world.document(watch, idle);
    world.activity(world.reading(None), &[TAIL], None);
    assert_eq!(world.report(Report::Start).motion, Motion::OpenTail);
    assert!(!world.page.html().contains("temper-tasks-age"));

    world.document(watch, agent_document(TAIL));
    let running = world.report(Report::Start);
    assert!(world.page.html().contains("temper-tasks-age"), "the now line adds content before a commit");
    assert_eq!(running.motion, Motion::MaintainTail, "a status paint must not leave the live tail behind");

    world.document(watch, agent_document(APPEND));
    world.activity(world.reading(None), &[APPEND, TAIL], None);
    assert_eq!(world.report(Report::Start).motion, Motion::FollowTail);
}

#[test]
fn a_task_observation_keeps_its_transcript_without_announcing_a_turn() {
    let mut world = World::at(DETAIL);
    let (watch, read) = world.awaiting_activity(TAIL);
    world.activity(read, &[TAIL], None);
    world.report(Report::Start);
    let mut task = agent_document(TAIL);
    task.chip.details.details.observation = Some(c::ChipObservation {
        channel: Token::new(0),
        work: c::ChipWork::Writing,
        since: Wall::EPOCH,
        reported_at: Wall::EPOCH,
        started: None,
    });
    world.document(watch, task);
    assert_eq!(world.report(Report::Start).motion, Motion::MaintainTail);
}

#[test]
fn earlier_in_raw_keeps_the_existing_whole_turn() {
    let mut world = World::at(RAW_DETAIL);
    let (_, read) = world.awaiting_activity(TAIL);
    let committed = turn_with(
        TAIL,
        &[run::call(1, b"check", b"{}", Some(b"Checked.")), c::Block::Text(run::text(b"Committed turn"))],
    );
    world.activity_rows(read, Box::new([committed]), Some(earlier_cursor()));
    world.report(Report::Start);
    let tail = world.turn_nodes().next().expect("marked tail turn");
    let raw = node(&world.host, Role::Button, b"Raw");
    let earlier = node(&world.host, Role::Button, b"Earlier turns");
    let nodes = world.host.tree().nodes();
    let raw_at = nodes.iter().position(|node| node.id == raw).expect("Raw chip");
    let earlier_at = nodes.iter().position(|node| node.id == earlier).expect("Earlier control");
    assert!(raw_at < earlier_at);
    assert!(nodes[raw_at].states.as_slice().contains(&skein_ui::State::Pressed));
    let html = world.page.html();
    assert!(html.find("Committed turn").expect("agent words") < html.find("Checked.").expect("call outcome"));
    assert!(!html.contains("temper-work-run"));

    let read = world.request_earlier();
    world.activity(read, &[EARLIER], None);
    assert_eq!(world.report(Report::Start).motion, Motion::HoldTurn);
    assert_eq!(world.turn_nodes().last(), Some(tail));
}

#[test]
fn an_earlier_delivery_prefers_the_existing_turn_to_the_tail() {
    let mut world = World::at(DETAIL);
    let (_, read) = world.awaiting_activity(TAIL);
    world.activity(read, &[TAIL], Some(earlier_cursor()));
    world.report(Report::Start);
    let tail = world.turn_nodes().next().expect("marked tail turn");

    let read = world.request_earlier();
    world.activity(read, &[EARLIER], None);
    assert_eq!(world.report(Report::Start).motion, Motion::HoldTurn);
    assert_eq!(world.turn_nodes().last(), Some(tail));
}

#[test]
fn a_compact_run_keeps_its_long_name_in_the_native_summary() {
    const COMMAND: &str =
        "run release-report --source <manifest> --include dependencies,checks,artifacts --format markdown";
    const SECOND: u64 = 1_000_000_000;
    let mut world = World::at(DETAIL);
    let (_, read) = world.awaiting_activity(TAIL);
    let mut before = turn(TAIL - 1);
    before.source.at = Wall::from_nanos(10 * SECOND);
    let input = format!(r#"{{"command":"{COMMAND}"}}"#);
    let c::Block::Call(mut call) = run::call(1, b"shell", input.as_bytes(), Some(b"Refused.")) else {
        panic!("call fixture")
    };
    call.failed = true;
    let mut called = turn_with(TAIL, &[c::Block::Call(call)]);
    called.source.at = Wall::from_nanos(12 * SECOND);
    world.activity_rows(read, Box::new([called, before]), None);
    world.patch();

    let disclosure = node(&world.host, Role::Disclosure, format!("Ran {COMMAND}").as_bytes());
    let id = disclosure.0;
    let name = format!("Ran {}", COMMAND.replace('<', "&lt;").replace('>', "&gt;"));
    let html = world.page.html();
    let (_, details) = html.split_once(&format!("<details data-node=\"{id}\" class=\"")).expect("native disclosure");
    let (classes, content) = details.split_once("\">").expect("end of the details class");
    assert!(!classes.contains('"'), "only classes on the native details: {classes}");
    assert!(classes.split_ascii_whitespace().any(|class| class == "temper-tasks-run"));
    let summary = format!(
        "<summary title=\"{name}\"><span id=\"skein-ui-disclosure-name-{id}\">{name}</span>\
         <span id=\"skein-ui-description-{id}\"> 1 failed · 2 s</span></summary>"
    );
    assert!(content.starts_with(&summary), "a single named and titled summary: {content}");
    let (folded, _) = content.split_once("</details>").expect("end of the disclosure");
    assert!(folded.split_once("</summary>").expect("one summary").1.contains("Refused."));
    let mut ops = Vec::new();
    assert_eq!(world.page.act(Native::Click { node: disclosure, modifier: false }, &mut ops), None);
    assert!(ops.is_empty(), "the browser opens the native details without a shell action");
}

#[test]
fn earlier_extends_the_leading_run_without_replacing_its_anchor() {
    let mut world = World::at(DETAIL);
    let (_, read) = world.awaiting_activity(TAIL);
    let latest = turn_with(TAIL, &[run::call(1, b"check", b"{}", Some(b"Checked."))]);
    world.activity_rows(read, Box::new([latest]), Some(earlier_cursor()));
    assert_eq!(world.report(Report::Start).motion, Motion::OpenTail);
    let anchor = world.run_anchor();
    let disclosure = node(&world.host, Role::Disclosure, b"check");

    let read = world.request_earlier();
    let previous = turn_with(
        EARLIER,
        &[c::Block::Text(run::text(b"Before the run")), run::call(1, b"plan", b"{}", Some(b"Planned."))],
    );
    world.activity_rows(read, Box::new([previous]), None);
    assert_eq!(world.report(Report::Start).motion, Motion::HoldTurn);
    assert_eq!(world.run_anchor(), anchor);
    assert_eq!(node(&world.host, Role::Disclosure, b"plan, check"), disclosure);
    let html = world.page.html();
    assert!(html.find("Planned.").expect("earlier call") < html.find("Checked.").expect("retained call"));
}

#[test]
fn an_empty_or_failed_opening_does_not_follow_the_first_late_turn() {
    const EMPTY: &[u64] = &[];
    for failed in [false, true] {
        let mut world = World::at(DETAIL);
        let (watch, read) = world.awaiting_activity(0);
        if failed {
            world.up(Up::ReadDone { read, result: Readout::Jig(c::ReadResult::None(c::ReadNone::Refused)) });
        } else {
            world.activity(read, EMPTY, None);
        }
        let plan = world.patch();
        assert_eq!((plan.ready, plan.motion), (true, Motion::None));
        world.report(Report::Start);

        world.document(watch, agent_document(APPEND));
        let read = world.reading(None);
        world.activity(read, &[APPEND], None);
        assert_eq!(world.report(Report::Start).motion, Motion::None);
    }
}

#[test]
fn a_job_or_refused_document_is_ready_without_activity() {
    let mut job = agent_document(0);
    job.chip.executor = c::ChipExecutor::Job { kind: 1 };
    job.chip.details.details.executor = c::Executor::Job { kind: 1 };
    job.result_contract = c::TaskContractDocument::Job { bytes: 0 };
    let mut wrong_project = agent_document(TAIL);
    wrong_project.project = 4;
    for task in [job, wrong_project] {
        let mut world = World::at(DETAIL);
        let watch = world.starting_watch.expect("selected document watch at startup");
        world.document(watch, task);
        let plan = world.patch();
        assert_eq!((plan.ready, plan.motion), (true, Motion::None));
        assert!(!world.page.html().contains("temper-tasks-transcript-tail"));
    }
}

#[test]
fn a_page_return_canonicalizes_the_legacy_detail_address() {
    let mut world = World::at(LIST);
    let path = world.history.shown(LEGACY_DETAIL, true, None).expect("kept page returns");
    let Draw { entry, checkpoint, scroll, effects, .. } = world.report(Report::Returned { path });
    assert_eq!(entry, Some(Entry::Show { path: DETAIL.into(), replace: true, keep: false }));
    assert_eq!((checkpoint, scroll), (None, None));
    assert_eq!(effects, &[Effect::Heading { new_page: false }, Effect::Restore]);
}

const NEEDS_LIST: &[u8] = b"/needs";
const PROJECT_SETTINGS: &[u8] = b"/playground-widget/settings";
const REACHES: &[u8] = b"What reaches you";
const FIRST_NEED: u64 = 3;
const SECOND_NEED: u64 = 4;
const FIRST_NEED_PATH: &[u8] = b"/needs/19?at=question-3";
const SECOND_NEED_PATH: &[u8] = b"/needs/19?at=question-4";

fn open_reaches(world: &mut World) -> Draw {
    use temper_client_protocol_wire::{self as wire, v1 as w};
    use temper_client_view_kit::home::{STATUS_NOW, decisions_fixture};
    const ONE_DECISION: u32 = 1;
    world.host.clocks(Time::ZERO, Wall::from_nanos(STATUS_NOW));
    let watch = world.starting_decided.expect("project decisions watch");
    let decisions = w::Decisions {
        project: PLAYGROUND_PROJECT,
        rows: decisions_fixture(ONE_DECISION),
        asked: List::with_capacity(0),
        cut: false,
    };
    world.up(Up::FamilyDelivered {
        watch,
        record: jig_client::Family {
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            bytes: wire::decisions(&decisions),
        },
        digest: [0; 32],
    });
    world.patch();
    let link = node(&world.host, Role::Link, REACHES);
    let (node, act) =
        world.page.act(Native::Click { node: link, modifier: false }, &mut Vec::new()).expect("project reaches link");
    world.report(Report::Act { node, act })
}

#[test]
fn a_section_reveal_wins_over_the_new_entry_top() {
    let mut world = World::at(NAMED_NEEDS_LIST);
    let draw = open_reaches(&mut world);
    let heading = node(&world.host, Role::Heading { level: 2 }, REACHES);
    assert_eq!(draw.entry, Some(Entry::Show { path: PROJECT_SETTINGS.into(), replace: false, keep: false }));
    assert!(draw.ops.windows(2).any(|pair| pair == [Op::Focus { node: heading }, Op::Reveal { node: heading }]));
    assert_eq!(draw.effects, &[Effect::CancelHeading]);
    assert_eq!(draw.scroll, None);
}

#[test]
fn reaches_navigation_does_not_repeat_on_history_traversal() {
    let mut world = World::at(NAMED_NEEDS_LIST);
    open_reaches(&mut world);
    let back = world.pop(NAMED_NEEDS_LIST);
    let forward = world.pop(PROJECT_SETTINGS);
    let heading = node(&world.host, Role::Heading { level: 2 }, REACHES);
    assert!(!forward.ops.contains(&Op::Reveal { node: heading }));
    assert_eq!((back.scroll, forward.scroll), (Some(RECORDED), Some(RECORDED)));
}

fn need_key(message: u64) -> root::address::NeedKey {
    root::address::NeedKey::Task { task: TASK, at: Some(root::address::TaskNeed::Question(message)) }
}

#[test]
fn needs_links_push_steps_replace_and_history_resolves_the_destination() {
    check_needs_history(NEEDS_LIST, FIRST_NEED_PATH, SECOND_NEED_PATH);
}

const NAMED_NEEDS_LIST: &[u8] = b"/playground-widget/needs";
const NAMED_FIRST_NEED: &[u8] = b"/playground-widget/needs/19?at=question-3";
const NAMED_SECOND_NEED: &[u8] = b"/playground-widget/needs/19?at=question-4";

#[test]
fn named_needs_keep_the_selected_card_and_viewport_in_history() {
    check_needs_history(NAMED_NEEDS_LIST, NAMED_FIRST_NEED, NAMED_SECOND_NEED);
}

#[test]
fn a_missing_named_need_replaces_its_entry_with_its_scoped_list() {
    let mut world = World::at(NAMED_NEEDS_LIST);
    world.deliver_needs();
    let missing = world.pop(b"/PLAYGROUND-WIDGET/needs/19?at=question-17");
    assert_eq!(missing.entry, Some(Entry::Show { path: NAMED_NEEDS_LIST.into(), replace: true, keep: false }));
    assert_eq!(world.addressed_need(), None);
    assert_eq!(world.host.root.pages().address().inbox_filter().unwrap().project, Some(super::PLAYGROUND_PROJECT));
    assert_eq!(missing.scroll, Some(RECORDED));
}

fn check_needs_history(list: &[u8], first: &[u8], second: &[u8]) {
    let mut world = World::at(list);
    world.deliver_needs();
    world.patch();
    let links: Vec<_> = world.host.tree().nodes().iter().filter(|n| n.role == Role::Link).map(|n| n.id).collect();
    let link = links
        .into_iter()
        .find(|id| world.host.href(*id).as_deref() == Some(first))
        .expect("a bound link to the exact need");
    let opened = world.report(Report::Act { node: link, act: Act::Press });
    assert_eq!(opened.entry, Some(Entry::Show { path: first.into(), replace: false, keep: false }));
    assert_eq!(world.addressed_need(), Some(need_key(FIRST_NEED)));

    let next = node(&world.host, Role::Button, b"Next need");
    let stepped = world.report(Report::Act { node: next, act: Act::Press });
    assert_eq!(stepped.entry, Some(Entry::Show { path: second.into(), replace: true, keep: false }));
    assert_eq!(world.addressed_need(), Some(need_key(SECOND_NEED)));

    let back = world.pop(list);
    assert_eq!((back.entry, back.scroll), (None, Some(RECORDED)));
    assert_eq!(world.addressed_need(), None);

    let path = world.history.gone_to(second, RECORDED);
    let returned = world.report(Report::Returned { path });
    assert_eq!((returned.entry, returned.scroll), (None, Some(RECORDED)));
    assert_eq!(world.addressed_need(), Some(need_key(SECOND_NEED)));
    assert!(world.host.root.pages().needs().toast().is_none());

    let mut reloaded = World::at(second);
    assert_eq!(reloaded.addressed_need(), None);
    reloaded.deliver_needs();
    assert_eq!(reloaded.report(Report::Start).entry, None);
    assert_eq!(reloaded.addressed_need(), Some(need_key(SECOND_NEED)));
    assert!(reloaded.host.root.pages().needs().toast().is_none());
}
