mod ahead;

use super::fixtures as f;
use crate::{
    Action, Address, Domain, Event, Limits, Place, Request,
    limits::{KeptChats, Opening},
    pages::{
        Act,
        chat::{CatchUp, Chat, Earlier, Sending},
    },
};
use jig_client::{
    Down, Link, Readable, Readout, Told, UnlinkedRequest, Up, Watchable, contract as c,
    thread::window::{Edge, End},
};
use skein_lib::{List, Queue, Token, Wall};

const CHAT: u64 = 7;
// An undecoded turn weighs only jig's LINE_ROOM.
const ROW_WEIGHT: u64 = 64;
// temper/docs/design/client/tui/pages/kept-chats.md, 1–3, the terminal's figures.
const TERMINAL: KeptChats = KeptChats {
    bytes: 10_485_760,
    windows: 64,
    leaving: 262_144,
    ahead: 5,
    ahead_bytes: 32_768,
    ahead_pages: 4,
    catch_up: 2,
};
const TOLD: crate::Unreleased = crate::Unreleased { told: true, ..crate::Unreleased::NONE };
const HOME: Address = Address::Home { project: f::PROJECT };
const CHAT_ADDRESS: Address = Address::Chat { task: CHAT };
const FIRST: &[u64] = &[1, 2, 3];

struct World {
    root: Domain,
    limits: Limits,
    task_watch: Option<Token>,
}

impl World {
    fn starting(limits: &Limits, address: Address) -> (Self, Token) {
        let mut root = crate::unlinked(limits, f::SEED);
        root.enable_chat_thinking();
        let me = f::start_at(&mut root, List::uncapped(), address);
        let mut world = Self { root, limits: *limits, task_watch: None };
        world.event(Event::Launchpad);
        (world, me)
    }

    fn new(kept: KeptChats) -> Self {
        let limits = Limits { opening: Opening::Tail, kept, ..f::limits() };
        let (mut world, me) = Self::starting(&limits, Address::Adopt { project: f::PROJECT });
        world.deliver(me, c::Delivery::Me(Box::new(f::chats::me())));
        world
    }

    fn event(&mut self, event: Event) -> Queue<Request> {
        let mut out = Queue::uncapped();
        crate::step(&mut self.root, &f::env(&self.limits), event, &mut out);
        out
    }

    fn up(&mut self, up: Up) -> Queue<Request> {
        self.event(Event::Client { event: jig_client::Event::Up { up } })
    }

    fn told(&mut self, told: Told) -> Queue<Request> {
        let mut out = Queue::uncapped();
        crate::route::told(&mut self.root, &f::env(&self.limits), told, &mut out);
        out
    }

    fn go(&mut self, address: Address) -> Queue<Request> {
        let task = if let Address::Chat { task } | Address::Talk { task, .. } = address { Some(task) } else { None };
        let out = self.event(Event::Went { place: Place::Address(address) });
        self.task_watch = match task {
            Some(task) => watch(&out, &c::Subject::Task { task }),
            None => None,
        };
        out
    }

    fn act(&mut self, act: Act) -> Queue<Request> {
        self.event(Event::Act { action: Action::Pages(act) })
    }

    fn deliver(&mut self, watch: Token, delivery: c::Delivery) -> Queue<Request> {
        self.up(Up::Watched { watch, event: c::WatchEvent::Delivered(delivery) })
    }

    fn live(&mut self, watch: Token, tasks: &[u64], more: bool) -> Queue<Request> {
        let mut rows = List::with_capacity(u32::try_from(tasks.len()).unwrap());
        for &task in tasks {
            let mut row = super::chats::chat_line();
            row.chip.task = task;
            rows.push(row).unwrap();
        }
        self.live_rows(watch, rows, more)
    }

    fn live_rows(&mut self, watch: Token, rows: List<c::TaskLine>, more: bool) -> Queue<Request> {
        self.deliver(watch, c::Delivery::Tasks(Box::new(c::Tasks { rows, more, ended_mark: 0, live_tail: None })))
    }

    fn document(&mut self, activity: u64) -> Queue<Request> {
        let mut task = f::chat::task();
        task.chip.task = self.chat().task;
        task.activity = activity;
        task.flags.conversation = true;
        task.requester = c::Requester::Person(f::PARTY);
        task.acts = f::acts::offered(c::ActKind::Cancel, c::Admission::Allowed);
        self.deliver(self.task_watch.expect("opening watched the task"), c::Delivery::Task(Box::new(task)))
    }

    fn page(&mut self, read: Token, positions: &[u64], before: Option<c::Cursor>) -> Queue<Request> {
        self.chat_page(read, self.chat().task, positions, before)
    }

    fn chat_page(&mut self, read: Token, task: u64, positions: &[u64], before: Option<c::Cursor>) -> Queue<Request> {
        let mut rows = List::with_capacity(u32::try_from(positions.len()).unwrap());
        for &position in positions.iter().rev() {
            rows.push(turn_line(task, position)).unwrap();
        }
        self.activity_page(read, rows, before)
    }

    fn activity_page(
        &mut self,
        read: Token,
        rows: List<c::DecodedActivityLine>,
        before: Option<c::Cursor>,
    ) -> Queue<Request> {
        self.value(read, c::ReadValue::Activity(Box::new(c::ActivityPage { rows, before, after: None, cut: false })))
    }

    fn value(&mut self, read: Token, value: c::ReadValue) -> Queue<Request> {
        self.up(Up::ReadDone { read, result: Readout::Jig(c::ReadResult::Value(value)) })
    }

    fn chat(&self) -> &Chat {
        self.root.pages().chat().expect("the chat stands")
    }

    fn close_chat(&mut self) {
        self.document(3);
        self.act(Act::Close);
        self.act(Act::Confirm);
        let (key, kind) = *self.chat().pending.get(0).expect("close was sent");
        assert_eq!(kind, Sending::Close);
        let task = self.chat().task;
        let done = c::Answer::Done(c::Outcome::Document(c::DocumentOutcome::Cancelled { task }));
        self.told(Told::Answered { key, outcome: jig_client::Outcome::Answered(jig_client::Answered::Jig(done)) });
    }

    fn fill(&mut self, address: Address) {
        let out = self.go(address);
        let read = activity(&out, end(self.chat().task, None));
        self.page(read, FIRST, None);
    }

    fn leave_and_reopen_chat(&mut self) -> Queue<Request> {
        self.go(HOME);
        self.go(CHAT_ADDRESS)
    }

    fn positions(&self) -> List<u64> {
        let rows = &self.chat().thread.lines.rows;
        let mut positions = List::with_capacity(rows.len());
        for row in rows.iter().rev() {
            positions.push(row.source.position).unwrap();
        }
        positions
    }

    fn expect_cold(&self, out: &Queue<Request>) -> Token {
        assert_eq!(self.chat().catch_up(), None);
        assert!(self.chat().opening_history());
        assert_eq!(self.positions().as_slice(), [0_u64; 0]);
        activity(out, end(self.chat().task, None))
    }

    fn expect_kept(&self, out: &Queue<Request>, positions: &[u64]) {
        no_activity(out);
        assert_eq!(self.positions().as_slice(), positions);
        assert!(!self.chat().opening_history());
        assert_eq!(self.chat().catch_up(), Some(CatchUp::Checking));
    }
}

fn turn_line(task: u64, position: u64) -> c::DecodedActivityLine {
    c::DecodedActivityLine {
        source: Box::new(c::ActivityLine {
            task,
            position,
            at: Wall::EPOCH,
            line: c::Activity::Turn {
                reply: 0,
                attempt: f::chat::ATTEMPT,
                turn: u32::try_from(position).unwrap(),
                read: None,
            },
        }),
        decoded: None,
    }
}

fn openings(out: &Queue<Request>) -> List<(Token, &c::Subject)> {
    let mut opened = List::with_capacity(out.len());
    for request in out {
        if let Request::Unlinked {
            request: UnlinkedRequest::Down { down: Down::Open { watch, subject: Watchable::Jig(subject), .. } },
        } = request
        {
            opened.push((*watch, subject)).unwrap();
        }
    }
    opened
}

fn watch(out: &Queue<Request>, expected: &c::Subject) -> Option<Token> {
    for &(watch, subject) in &openings(out) {
        if subject == expected {
            return Some(watch);
        }
    }
    None
}

fn live_watch(out: &Queue<Request>) -> Token {
    for &(watch, subject) in &openings(out) {
        if let c::Subject::Tasks { query, .. } = subject
            && query.label == Some(f::chat::LABEL)
            && query.phase.is_none()
        {
            return watch;
        }
    }
    panic!("Home watched its live chat query");
}

fn activity_reads(out: &Queue<Request>) -> List<(Token, &c::Read)> {
    let mut reads = List::with_capacity(out.len());
    for request in out {
        if let Request::Unlinked {
            request:
                UnlinkedRequest::Down {
                    down:
                        Down::Read {
                            read,
                            what: Readable::Jig(what @ (c::Read::Activity { .. } | c::Read::ActivityBeside { .. })),
                        },
                },
        } = request
        {
            reads.push((*read, what)).unwrap();
        }
    }
    reads
}

fn no_activity(out: &Queue<Request>) {
    assert_eq!(activity_reads(out).as_slice(), []);
}

fn activity(out: &Queue<Request>, expected: c::Read) -> Token {
    let reads = activity_reads(out);
    let [(read, actual)] = reads.as_slice() else { panic!("expected one activity read, got {reads:?}") };
    assert_eq!(**actual, expected);
    *read
}

fn end(task: u64, before: Option<c::Cursor>) -> c::Read {
    c::Read::Activity { task, before, thinking: true }
}

fn reopen(kept: KeptChats, positions: &[u64]) -> World {
    let mut world = World::new(kept);
    world.fill(CHAT_ADDRESS);
    let out = world.leave_and_reopen_chat();
    world.expect_kept(&out, positions);
    assert!(world.task_watch.is_some());
    world
}

#[test]
fn a_kept_chat_checks_the_document_without_reading_a_tail_already_held() {
    let mut world = reopen(TERMINAL, FIRST);
    assert!(world.chat().thread.lines.edges.reaches(End::After));
    let out = world.document(3);
    no_activity(&out);
    assert!(watch(&out, &c::Subject::Run { task: CHAT, turn: None, offset: 0 }).is_some());
    assert_eq!(world.chat().catch_up(), None);
}

#[test]
fn a_kept_chat_appends_new_turns_without_repeating_the_held_end() {
    let mut world = reopen(TERMINAL, FIRST);
    let read = activity(&world.document(5), end(CHAT, None));
    assert_eq!(world.chat().catch_up(), Some(CatchUp::Loading));
    no_activity(&world.page(read, &[3, 4, 5], None));
    assert_eq!(world.positions().as_slice(), [1, 2, 3, 4, 5]);
    assert_eq!(world.chat().catch_up(), None);
}

#[test]
fn a_far_behind_chat_replaces_its_window_after_two_pages() {
    let mut world = reopen(TERMINAL, FIRST);
    let read = activity(&world.document(50), end(CHAT, None));
    let before = c::Cursor::new(Box::from(*b"second"), 6).unwrap();
    let older = c::Cursor::new(Box::from(*b"third"), 5).unwrap();
    let read = activity(&world.page(read, &[49, 50], Some(before.clone())), end(CHAT, Some(before)));
    assert_eq!(world.positions().as_slice(), FIRST, "staged pages do not change the held window");
    assert_eq!(world.chat().catch_up(), Some(CatchUp::Loading));
    no_activity(&world.page(read, &[47, 48], Some(older.clone())));
    assert_eq!(world.positions().as_slice(), [47, 48, 49, 50]);
    assert_eq!(world.chat().thread.lines.edges.after, Edge::More(older));
    assert_eq!(world.chat().catch_up(), None);
}

#[test]
fn a_lasting_catch_up_failure_stays_until_the_end_read_succeeds() {
    let mut world = reopen(TERMINAL, FIRST);
    let read = activity(&world.document(5), end(CHAT, None));
    let out = world.up(Up::ReadDone { read, result: Readout::Jig(c::ReadResult::None(c::ReadNone::Refused)) });
    no_activity(&out);
    assert_eq!(world.positions().as_slice(), FIRST);
    assert_eq!(world.chat().catch_up(), Some(CatchUp::Failed));
    let read = activity(&world.act(Act::Latest), end(CHAT, None));
    assert_eq!(world.chat().catch_up(), Some(CatchUp::Failed));
    no_activity(&world.page(read, &[3, 4, 5], None));
    assert_eq!(world.positions().as_slice(), [1, 2, 3, 4, 5]);
    assert_eq!(world.chat().catch_up(), None);
}

#[test]
fn leaving_cuts_the_oldest_lines_and_reads_back_beside_the_oldest_kept_line() {
    let mut world = reopen(KeptChats { leaving: 2 * ROW_WEIGHT, ..TERMINAL }, &[2, 3]);
    assert_eq!(world.chat().thread.lines.edges.after, Edge::Dropped);
    assert_eq!(world.chat().earlier(), Earlier::More);
    let read = activity(
        &world.act(Act::Older),
        c::Read::ActivityBeside { task: CHAT, position: 2, side: c::Side::Earlier, thinking: true },
    );
    no_activity(&world.page(read, &[1], None));
    assert_eq!(world.positions().as_slice(), FIRST);
    assert_eq!(world.chat().earlier(), Earlier::Start);
}

#[test]
fn a_window_cut_to_no_lines_is_not_kept() {
    let mut world = World::new(KeptChats { leaving: ROW_WEIGHT - 1, ..TERMINAL });
    world.fill(CHAT_ADDRESS);
    let out = world.leave_and_reopen_chat();
    world.expect_cold(&out);
}

#[test]
fn kept_windows_evict_least_recently_used_by_count_and_weight() {
    for limits in [KeptChats { windows: 2, ..TERMINAL }, KeptChats { bytes: 6 * ROW_WEIGHT, ..TERMINAL }] {
        let mut world = World::new(limits);
        for task in 1..=3 {
            world.fill(Address::Chat { task });
            world.go(HOME);
        }
        let out = world.go(Address::Chat { task: 1 });
        world.expect_cold(&out);
        for task in [2, 3] {
            let out = world.go(Address::Chat { task });
            world.expect_kept(&out, FIRST);
        }
    }
}

#[test]
fn a_whole_home_live_list_retires_absent_chats_even_while_home_is_away() {
    for after in [HOME, Address::Told] {
        let mut world = World::new(TERMINAL);
        world.root.release_for_tests(TOLD);
        let home = world.go(HOME);
        let live = live_watch(&home);
        world.live(live, &[CHAT], false);
        world.fill(CHAT_ADDRESS);
        world.go(after);
        world.live(live, &[], false);
        let out = world.go(CHAT_ADDRESS);
        world.expect_cold(&out);
    }
}

#[test]
fn a_partial_home_live_list_does_not_retire_a_chat() {
    let mut world = World::new(TERMINAL);
    let live = live_watch(&world.go(HOME));
    world.fill(CHAT_ADDRESS);
    world.go(HOME);
    world.live(live, &[], true);
    let out = world.go(CHAT_ADDRESS);
    world.expect_kept(&out, FIRST);
}

#[test]
fn a_chat_closed_here_is_not_kept_on_leaving() {
    let mut world = World::new(TERMINAL);
    world.fill(CHAT_ADDRESS);
    world.close_chat();
    let out = world.leave_and_reopen_chat();
    world.expect_cold(&out);
}

#[test]
fn a_session_end_empties_the_store() {
    for link in [Link::SignedOut, Link::OutOfDate] {
        let mut world = World::new(TERMINAL);
        world.fill(CHAT_ADDRESS);
        world.go(HOME);
        world.told(Told::Link { link });
        let out = world.go(CHAT_ADDRESS);
        world.expect_cold(&out);
    }
}

#[test]
fn zero_figures_keep_nothing() {
    let mut world = World::new(KeptChats::NONE);
    world.fill(CHAT_ADDRESS);
    assert_eq!(world.chat().catch_up(), None);
    let out = world.leave_and_reopen_chat();
    world.expect_cold(&out);
}

#[test]
fn a_talk_is_never_kept() {
    let mut world = World::new(TERMINAL);
    let talk = Address::Talk { task: CHAT, project: f::PROJECT };
    world.fill(talk.clone());
    world.go(HOME);
    let out = world.go(talk);
    world.expect_cold(&out);
    // The talk must not have left a window that even a chat address can take.
    let out = world.go(CHAT_ADDRESS);
    world.expect_cold(&out);
}
