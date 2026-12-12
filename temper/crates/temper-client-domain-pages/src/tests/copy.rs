use super::fixtures::{self, PROJECT, chat as f};
use crate::pages::chat::files::{
    AttachmentNotice, AttachmentState, COMPOSER_FILES, DownloadFailure, DownloadNotice, DownloadProgress, FILE_BYTES,
    Given, Saved,
};
use crate::{
    Address,
    pages::{
        self, Act, Event, Pages, Request,
        chat::{ACCEPTS, Accepted, Chat, Copy, Shown, document::Mode},
    },
};
use jig_client::{
    Answered, Ask, Down, Family, FullTable, Handle, Key, Readable, Readout, Retry, TableFull, Told, UnlinkedRequest,
    Up, Watchable, contract as c,
};
use jig_client_protocol_wire as j;
use skein_lib::{Duration, List, Queue, RequestEnvelope, Time, Token, Wall};
use temper_client_protocol_wire::{
    self as wire,
    v1::{self as w, Record},
};
use w::CopySince::{Base, Turn};

const CHAT: Address = Address::Chat { task: f::TASK };
const OFFER: u32 = 3;
const CHANGE: u64 = 15;
const WORK: u64 = 16;
const OTHER_WORK: u64 = 17;
const NEXT_HEAD: [u8; 32] = [4; 32];
const NEXT_BASE: [u8; 32] = [2; 32];
const LATER_HEAD: [u8; 32] = [5; 32];
const WAY_TASK: u64 = 7;
const OWN_WAY: &[u8] = b"way land t7";
const OTHER_WAY: &[u8] = b"way land t9";
const WAY_ADDRESSES: &[&[u8]] = &[OWN_WAY, OTHER_WAY];
const TURN_START: [u8; 32] = [9; 32];
const FOLDED: &[(w::CopySince, bool)] = &[(Base, false), (Turn, false)];
const BASE_COUNTS: &[(w::CopySince, bool)] = &[(Base, false)];
const TURN_COUNTS: &[(w::CopySince, bool)] = &[(Turn, false)];
const BASE_DIFF: &[(w::CopySince, bool)] = &[(Base, true)];
const TURN_DIFF: &[(w::CopySince, bool)] = &[(Turn, true)];
const SECOND_ATTEMPT: u64 = f::ATTEMPT + 1;
// One ending per run, at two consecutive positions in the copy chat's history.
const FIRST_END: u64 = 1;
const SECOND_END: u64 = 2;
const HALF: &[(w::CopySince, bool)] = &[(Base, true), (Turn, true)];
const ALL: &[(w::CopySince, bool)] = &[(Base, true), (Turn, false)];

struct Harness {
    root: Pages,
    fixture: f::Fixture,
    out: Queue<Request>,
    now: Time,
    wall: Wall,
}

impl Harness {
    fn new(launchpad: bool, address: Address) -> Self {
        let mut h = Self {
            root: Pages::new(),
            fixture: f::opened(),
            out: Queue::uncapped(),
            now: Time::ZERO,
            wall: fixtures::NOW,
        };
        h.client(jig_client::Event::Up { up: Up::FamilyServed { family: wire::FORGE, served: true } });
        h.client(jig_client::Event::Watch { handle: pages::me_handle(), subject: Watchable::Jig(c::Subject::Me) });
        h.client(jig_client::Event::Up {
            up: Up::Watched {
                watch: h.fixture.me,
                event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(fixtures::chats::me()))),
            },
        });
        if launchpad {
            h.root.enable_launchpad(&mut h.out);
        }
        h.went(address);
        h
    }

    fn client(&mut self, event: jig_client::Event) -> Queue<UnlinkedRequest> {
        let mut out = Queue::uncapped();
        self.fixture.client.step_unlinked(self.now, self.wall, event, &mut out);
        out
    }

    fn step(&mut self, event: Event) {
        let mut env = fixtures::env(&fixtures::limits());
        env.now = self.now;
        env.wall = self.wall;
        pages::step(&mut self.root, &env, &self.fixture.client, event, &mut self.out);
    }

    fn told(&mut self, outputs: Queue<UnlinkedRequest>) {
        for output in outputs.into_boxed() {
            if let UnlinkedRequest::Told { told } = output {
                self.step(Event::Told { told });
            }
        }
        self.fixture.client.reclaim();
    }

    fn went(&mut self, address: Address) {
        self.step(Event::Went { address });
        if let Some(chat) = self.root.chat() {
            let out = self.client(jig_client::Event::Watch {
                handle: chat.document,
                subject: Watchable::Jig(c::Subject::Task { task: chat.task }),
            });
            self.told(out);
        }
    }

    fn chat(&self) -> &Chat {
        self.root.chat().expect("open chat")
    }

    fn act(&mut self, act: Act) -> Box<[(Key, Ask)]> {
        self.out.clear();
        self.step(Event::Act { act });
        let mut sends = List::uncapped();
        while let Some(request) = self.out.pop() {
            if let Request::Client(jig_client::Event::Send { key, name, request }) = request {
                assert_eq!(name, None, "each act uses a fresh key");
                sends.push((key, request)).unwrap();
            }
        }
        sends.into_boxed()
    }

    fn open_copy(&mut self) -> (Handle, Token) {
        let watches = copy_watches(&self.out, self.chat().task);
        let [(handle, subject)] = watches.as_ref() else { panic!("one copy watch: {watches:?}") };
        self.out.clear();
        let out = self.client(jig_client::Event::Watch { handle: *handle, subject: subject.clone() });
        for item in &out {
            if let UnlinkedRequest::Down { down: Down::Open { watch, subject: opened, .. } } = item
                && opened == subject
            {
                return (*handle, *watch);
            }
        }
        panic!("copy watch opened");
    }

    fn with_copy(launchpad: bool) -> (Self, Token, w::CopyAnswer) {
        let mut h = Self::new(launchpad, CHAT);
        let (_, watch) = h.open_copy();
        let copy = record();
        h.deliver(watch, Some(&copy));
        (h, watch, copy)
    }

    fn with_way_views(launchpad: bool, addresses: &[&[u8]]) -> (Self, Token) {
        let mut h = Self::new(launchpad, Address::Chat { task: WAY_TASK });
        let (_, watch) = h.open_copy();
        let mut task = f::task();
        task.chip.task = WAY_TASK;
        h.page(h.chat().document, Readout::Jig(c::ReadResult::Value(c::ReadValue::Task(Box::new(task)))));
        h.page(h.chat().activity, way_reply(addresses));
        (h, watch)
    }

    fn view_reads(&mut self, want: &[&[u8]]) -> Box<[Handle]> {
        let mut handles = List::uncapped();
        let mut remaining = want.iter();
        while let Some(request) = self.out.pop() {
            if let Request::Client(jig_client::Event::Read { handle, read: Readable::Family { scope, record, .. } }) =
                request
                && let Some(w::Reading { read: w::Read::View(view) }) =
                    wire::decode_reading(&record.bytes, &w::CEILINGS)
            {
                assert_eq!(scope, c::Scope::Project(PROJECT));
                assert_eq!(Some(view.address.as_ref()), remaining.next().copied(), "view read addresses");
                assert_eq!(view.project, PROJECT);
                handles.push(handle).unwrap();
            }
        }
        assert!(remaining.as_slice().is_empty(), "missing view reads: {remaining:?}");
        handles.into_boxed()
    }

    fn with_base_answer() -> (Self, Token, w::CopyAnswer, w::CopyChangesShown) {
        let (mut h, watch, copy) = Self::with_copy(true);
        let first = h.changes_reads(FOLDED)[0];
        let answer = changes(copy.base, copy.head, false);
        h.changes_answer(first, &answer);
        (h, watch, copy, answer)
    }

    fn mode(&mut self, mode: Mode) {
        self.step(Event::Act { act: Act::Mode { mode } });
    }

    fn changes_reads(&mut self, want: &[(w::CopySince, bool)]) -> Box<[Handle]> {
        let mut handles = List::uncapped();
        let mut asked = List::uncapped();
        while let Some(request) = self.out.pop() {
            if let Request::Client(jig_client::Event::Read { handle, read: Readable::Family { scope, window, record } }) =
                request
                && let Some(w::Reading { read: w::Read::CopyChanges(read) }) =
                    wire::decode_reading(&record.bytes, &w::CEILINGS)
            {
                assert_eq!(record.family, wire::FORGE);
                assert_eq!(record.version, wire::CLIENT_VERSION);
                assert_eq!(scope, c::Scope::Deployment);
                assert_eq!(window, c::Window { rows: 0, after: None });
                assert_eq!(read.task, f::TASK);
                assert_eq!(read.path, None);
                handles.push(handle).unwrap();
                asked.push((read.since, read.diff)).unwrap();
            }
        }
        assert_eq!(asked.as_slice(), want);
        handles.into_boxed()
    }

    fn changes_answer(&mut self, handle: Handle, result: &w::CopyChangesShown) {
        let record = w::CopyChangesAnswer { result: result.clone() }.encode(&w::CEILINGS).unwrap();
        self.page(handle, Readout::Family { family: wire::FORGE, record: Some(record) });
    }

    fn page(&mut self, handle: Handle, page: Readout) {
        self.step(Event::Told { told: Told::Page { handle, page } });
    }

    fn activity(&mut self, rows: Box<[c::DecodedActivityLine]>) {
        self.page(self.chat().activity, activity(rows));
    }

    fn task_at(&mut self, activity: u64, stage: c::RunStage) {
        let mut task = f::task();
        task.activity = activity;
        f::phase(&mut task, c::ChipPhase::Active(stage));
        self.page(self.chat().document, Readout::Jig(c::ReadResult::Value(c::ReadValue::Task(Box::new(task)))));
    }

    fn fire(&mut self, now: Time) {
        self.now = now;
        let mut env = fixtures::env(&fixtures::limits());
        env.now = now;
        env.wall = self.wall;
        pages::fire(&mut self.root, &env, &self.fixture.client, &mut self.out);
    }

    fn deliver(&mut self, watch: Token, copy: Option<&w::CopyAnswer>) {
        let bytes = match copy {
            Some(copy) => copy.encode(&w::CEILINGS).unwrap(),
            None => Box::default(),
        };
        let out = self.client(jig_client::Event::Up {
            up: Up::FamilyDelivered { watch, record: family(bytes), digest: [0; 32] },
        });
        self.told(out);
    }

    fn send(&mut self, key: Key, request: &Ask) -> Token {
        let out = self.client(jig_client::Event::Send { key, name: None, request: request.clone() });
        self.sent(out, request)
    }

    fn sent(&mut self, out: Queue<UnlinkedRequest>, request: &Ask) -> Token {
        let mut sent = None;
        for message in &out {
            if let UnlinkedRequest::Down { down: Down::Send { attempt, request: sending, .. } } = message
                && sending == request
            {
                sent = Some(*attempt);
                break;
            }
        }
        let attempt = sent.expect("keyed wire send");
        self.told(out);
        attempt
    }

    fn again(&mut self, attempt: Token, why: Retry) {
        let out = self.client(jig_client::Event::Up {
            up: Up::Answer { attempt, envelope: RequestEnvelope::Again, why: Some(why), answer: None },
        });
        self.told(out);
    }

    fn resend(&mut self, request: &Ask) -> Token {
        self.now = self.fixture.client.next_deadline().expect("client retries the accept");
        let mut out = Queue::uncapped();
        self.fixture.client.fire_unlinked(self.now, self.wall, &mut out);
        self.sent(out, request)
    }

    fn answer(&mut self, attempt: Token, outcome: w::Outcome) {
        let out = self.client(jig_client::Event::Up {
            up: Up::Answer {
                attempt,
                envelope: RequestEnvelope::Final,
                why: None,
                answer: Some(Answered::Family(family(wire::answer(&w::Answer { outcome })))),
            },
        });
        self.told(out);
    }

    fn lose_answer(&mut self, attempt: Token) {
        let out = self.client(jig_client::Event::Up {
            up: Up::Answer { attempt, envelope: RequestEnvelope::Lost, why: None, answer: None },
        });
        self.told(out);
        assert_eq!(self.chat().accepts().last().unwrap().answer, Accepted::Asked, "the client can still resend");
        self.now = Time::from_nanos(fixtures::chats::me().retention.as_nanos());
        let mut out = Queue::uncapped();
        self.fixture.client.fire_unlinked(self.now, self.wall, &mut out);
        self.told(out);
    }
}

fn family(bytes: Box<[u8]>) -> Family {
    Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes }
}

fn copy_watches(out: &Queue<Request>, task: u64) -> Box<[(Handle, Watchable)]> {
    let mut watches = List::uncapped();
    for request in out {
        if let Request::Client(jig_client::Event::Watch {
            handle,
            subject: subject @ Watchable::Family { scope, window, record },
        }) = request
            && let Some(w::Watching { watch: w::Watch::Copy(copy) }) =
                wire::decode_watching(&record.bytes, &w::CEILINGS)
        {
            assert_eq!(copy.task, task);
            assert_eq!(record.family, wire::FORGE);
            assert_eq!(record.version, wire::CLIENT_VERSION);
            assert_eq!(*scope, c::Scope::Deployment);
            assert_eq!(*window, c::Window { rows: 1, after: None });
            watches.push((*handle, subject.clone())).unwrap();
        }
    }
    watches.into_boxed()
}

fn ask_is(ask: &Ask, scope: c::Scope, request: w::Request) {
    let Ask::Family { scope: sent, record } = ask else { panic!("family request: {ask:?}") };
    assert_eq!(*sent, scope);
    assert_eq!(record.family, wire::FORGE);
    assert_eq!(record.version, wire::CLIENT_VERSION);
    let mut reader = skein_lib::Reader::new(&record.bytes);
    assert_eq!(w::Requesting::decode(&w::CEILINGS, &mut reader).unwrap().request, request);
    assert!(reader.is_empty());
}

fn record() -> w::CopyAnswer {
    w::CopyAnswer {
        branch: b"temper/9/p9".as_slice().into(),
        head: [3; 32],
        base: [1; 32],
        saved: None,
        conflicts: List::with_capacity(0),
        offer: None,
        change: None,
        asks: List::with_capacity(0),
        state: w::CopyState::Pairing,
        exits: List::with_capacity(0),
        offers: List::with_capacity(0),
        started: List::with_capacity(0),
        attended: false,
        repair_holding: None,
        sent_files: List::with_capacity(0),
        handed_files: List::with_capacity(0),
    }
}

fn way_reply(addresses: &[&[u8]]) -> Readout {
    let mut blocks = List::uncapped();
    for address in addresses {
        let bytes = skein_lib::bytes::concat(&[b"```view\n", address, b"\n```"]);
        let len = u32::try_from(bytes.len()).unwrap();
        blocks.push(c::Block::Text(c::Text::new(bytes, len).unwrap())).unwrap();
    }
    let turn = c::Turn {
        context_reference: None,
        messages: List::from_boxed(Box::new([c::Message { speaker: c::Speaker::Assistant, blocks }])),
        kind: c::TurnKind::Ordinary,
        used: c::Usage { input: 0, output: 0, cached: 0, cache_written: 0 },
        spent: 0,
        read_through: None,
        llm: None,
        cut: false,
    };
    let name = c::TurnName { attempt: f::ATTEMPT, number: f::FIRST.try_into().unwrap() };
    let mut row = temper_fixtures::client_documents::turn(f::POSITION, Wall::EPOCH, name, c::TurnRead::Decoded(turn));
    row.source.task = WAY_TASK;
    row.decoded.as_mut().unwrap().task = WAY_TASK;
    activity(Box::new([row]))
}

fn activity(rows: Box<[c::DecodedActivityLine]>) -> Readout {
    Readout::Jig(c::ReadResult::Value(c::ReadValue::Activity(Box::new(c::ActivityPage {
        rows: List::from_boxed(rows),
        before: None,
        after: None,
        cut: false,
    }))))
}

fn way_view(line: &[u8]) -> w::View {
    w::View::Way(w::WayView {
        name: b"land".as_slice().into(),
        line: line.into(),
        path: w::BranchPath {
            repository: None,
            branch: b"main".as_slice().into(),
            stops: List::uncapped(),
            gathered: None,
        },
        current: false,
    })
}

fn view_answer(view: w::View) -> Readout {
    Readout::Family { family: wire::FORGE, record: Some(wire::view_answer(&w::ViewAnswer { view })) }
}

fn changes(from: [u8; 32], to: [u8; 32], nonempty: bool) -> w::CopyChangesShown {
    let mut files = List::with_capacity(1); // The fixture changes one file.
    if nonempty {
        files
            .push(w::CopyChangedFile {
                path: b"src/lib.rs".as_slice().into(),
                change: w::CopyFileChange::Modified,
                lines: w::CopyLines::Counted(w::CopyLineCounts { added: 1, removed: 0 }),
            })
            .unwrap();
    }
    w::CopyChangesShown::Changes(w::CopyChanges { from, to, files, cut: None, diff: Box::default(), diff_cut: None })
}

fn run_ended(position: u64, attempt: u64) -> c::DecodedActivityLine {
    let mut row = temper_fixtures::client_documents::line(
        position,
        Wall::EPOCH,
        c::Activity::RunEnded { attempt, end: c::RunEnd::Finished, spent: 0, bound: None, cut: List::with_capacity(0) },
    );
    row.source.task = f::TASK;
    row
}

fn two_ended_runs() -> Box<[c::DecodedActivityLine]> {
    Box::new([run_ended(FIRST_END, f::ATTEMPT), run_ended(SECOND_END, SECOND_ATTEMPT)])
}

fn refusal() -> w::CopyChangesShown {
    // The engine's words for f::TASK before its first turn.
    w::CopyChangesShown::Refused(w::CopyChangesRefusal {
        words: b"task 9's last turn is not known yet".as_slice().into(),
    })
}

fn offer(way: Option<&[u8]>) -> w::StandingOffer {
    w::StandingOffer {
        number: OFFER,
        commit: [3; 32],
        title: b"Make it work".as_slice().into(),
        saves_after: 0,
        prompt: Some(b"Land this? It lands after CI.".as_slice().into()),
        way: match way {
            Some(way) => Some(way.into()),
            None => None,
        },
        documents: None,
        goals: List::with_capacity(0),
    }
}

fn exit(name: &[u8], kind: w::ExitKind, headline: &[u8]) -> w::ChatExit {
    w::ChatExit { name: name.into(), kind, headline: headline.into(), line: None, takes: List::with_capacity(0) }
}

const WAY_LINE: &[u8] = b"Land the copy";
const SAVED_WAY_LINE: &[u8] = b"Land the reviewed copy";

fn answered_way_views(launchpad: bool, addresses: &[&[u8]]) -> (Harness, Token) {
    let (mut h, watch) = Harness::with_way_views(launchpad, addresses);
    for handle in h.view_reads(addresses) {
        h.page(handle, view_answer(way_view(WAY_LINE)));
    }
    (h, watch)
}

fn first_way_refresh() -> (Harness, Token, w::CopyAnswer, Handle) {
    let (mut h, watch) = answered_way_views(false, WAY_ADDRESSES);
    let copy = record();
    h.deliver(watch, Some(&copy));
    let [handle] = *h.view_reads(&[OWN_WAY]) else { panic!("one refresh") };
    (h, watch, copy, handle)
}

#[test]
fn both_ways_read_once_before_the_copy_watch_answers() {
    let (mut h, _) = Harness::with_way_views(false, &[OWN_WAY, OTHER_WAY, OWN_WAY]);
    h.view_reads(WAY_ADDRESSES);
}

#[test]
fn each_new_copy_head_refreshes_only_the_own_way() {
    for launchpad in [false, true] {
        let (mut h, watch) = answered_way_views(launchpad, WAY_ADDRESSES);
        let mut copy = record();
        for (head, earlier, next) in [(copy.head, WAY_LINE, SAVED_WAY_LINE), (NEXT_HEAD, SAVED_WAY_LINE, WAY_LINE)] {
            copy.head = head;
            h.deliver(watch, Some(&copy));
            let [refresh] = *h.view_reads(&[OWN_WAY]) else { panic!("one refresh") };
            assert_eq!(h.chat().view(OWN_WAY), Some(&Shown::Drawn(Box::new(way_view(earlier)))));
            h.page(refresh, view_answer(way_view(next)));
            assert_eq!(h.chat().view(OWN_WAY), Some(&Shown::Drawn(Box::new(way_view(next)))));
        }
    }
}

#[test]
fn same_head_with_changed_offer_does_not_refresh_views() {
    let (mut h, watch, mut copy, handle) = first_way_refresh();
    h.page(handle, view_answer(way_view(WAY_LINE)));
    copy.offer = Some(offer(Some(b"land")));
    h.deliver(watch, Some(&copy));
    h.view_reads(&[]);
}

#[test]
fn head_moves_coalesce_until_the_pending_view_read_answers() {
    let (mut h, watch, mut copy, pending) = first_way_refresh();
    for head in [NEXT_HEAD, LATER_HEAD] {
        copy.head = head;
        h.deliver(watch, Some(&copy));
        h.fire(Time::ZERO);
        h.view_reads(&[]);
    }
    h.page(pending, view_answer(way_view(WAY_LINE)));
    h.fire(Time::ZERO);
    let [follow_up] = *h.view_reads(&[OWN_WAY]) else { panic!("one follow-up") };
    h.page(follow_up, view_answer(way_view(SAVED_WAY_LINE)));
    h.fire(Time::ZERO);
    h.view_reads(&[]);
}

#[test]
fn next_head_retries_not_drawn_and_failed_way_reads() {
    for page in [
        view_answer(w::View::NotDrawn(w::NotDrawn { words: b".temper/land:1: missing a stop".as_slice().into() })),
        Readout::Jig(c::ReadResult::None(c::ReadNone::Refused)),
    ] {
        let (mut h, watch, mut copy, handle) = first_way_refresh();
        h.page(handle, page);
        copy.head = NEXT_HEAD;
        h.deliver(watch, Some(&copy));
        h.view_reads(&[OWN_WAY]);
    }
}

#[test]
fn only_the_exact_way_and_chat_number_match() {
    let (mut h, watch) =
        answered_way_views(false, &[b"path acme/shop", OWN_WAY, b"way land t70", OTHER_WAY, b"wayland t7"]);
    h.deliver(watch, Some(&record()));
    h.view_reads(&[OWN_WAY]);
}

#[test]
fn a_chat_watches_its_copy_for_the_life_of_the_page() {
    for launchpad in [false, true] {
        let mut h = Harness::new(launchpad, CHAT);
        let (handle, watch) = h.open_copy();
        assert_eq!(h.chat().copy(), Copy::Unknown);
        assert!(h.act(Act::AcceptOffer { offer: OFFER }).is_empty());
        assert_eq!(h.chat().accepts(), []);
        let mut copy = record();
        h.deliver(watch, Some(&copy));
        assert_eq!(h.chat().copy(), Copy::Held(&copy));
        copy.attended = true;
        copy.head = [4; 32];
        h.deliver(watch, Some(&copy));
        assert_eq!(h.chat().copy(), Copy::Held(&copy));
        h.deliver(watch, None);
        assert_eq!(h.chat().copy(), Copy::None);
        assert!(h.act(Act::AcceptOffer { offer: OFFER }).is_empty());
        h.went(Address::AllHome);
        let unwatch = Request::Client(jig_client::Event::Unwatch { handle });
        let mut unwatched = 0_u32;
        for request in &h.out {
            if *request == unwatch {
                unwatched += 1;
            }
        }
        assert_eq!(unwatched, 1);
    }
}

#[test]
fn only_the_terminal_reads_changes_when_a_copy_answers() {
    for (launchpad, reads) in [(true, FOLDED), (false, &[][..])] {
        let (mut h, _, _) = Harness::with_copy(launchpad);
        h.changes_reads(reads);
        assert_eq!(h.chat().mode, Mode::Chat);
        assert_eq!(h.chat().copy_changes(Base), None);
    }
}

#[test]
fn a_nonempty_base_answer_leaves_the_pane_folded() {
    let (mut h, watch, mut copy) = Harness::with_copy(true);
    let mut handle = h.changes_reads(FOLDED)[0];
    for next in [NEXT_HEAD, LATER_HEAD] {
        let nonempty = changes(copy.base, copy.head, true);
        h.changes_answer(handle, &nonempty);
        assert_eq!(h.chat().mode, Mode::Chat);
        assert_eq!(h.chat().copy_changes(Base), Some(&nonempty));
        h.changes_reads(&[]);
        copy.head = next;
        h.deliver(watch, Some(&copy));
        handle = h.changes_reads(BASE_COUNTS)[0];
    }
}

#[test]
fn a_folded_working_turn_reads_only_its_base_moves() {
    let (mut h, watch, mut copy) = Harness::with_copy(true);
    h.changes_reads(FOLDED);
    h.task_at(FIRST_END, c::RunStage::Running { attempt: f::ATTEMPT });
    copy.head = NEXT_HEAD;
    h.deliver(watch, Some(&copy));
    h.changes_reads(BASE_COUNTS);
}

fn first_run_ended() -> (Harness, Token, w::CopyAnswer, Handle) {
    let (mut h, watch, copy) = Harness::with_copy(true);
    h.changes_reads(FOLDED);
    h.activity(Box::new([run_ended(FIRST_END, f::ATTEMPT)]));
    let [turn] = *h.changes_reads(TURN_COUNTS) else { panic!("one turn read at its end") };
    (h, watch, copy, turn)
}

#[test]
fn ended_runs_keep_separate_answers_even_at_one_head() {
    let (mut h, _, copy, first_read) = first_run_ended();
    let first = changes(TURN_START, copy.head, true);
    h.changes_answer(first_read, &first);
    h.task_at(SECOND_END, c::RunStage::Idle);
    h.activity(two_ended_runs());
    let [second_read] = *h.changes_reads(TURN_COUNTS) else { panic!("one turn read at its end") };
    let second = changes(copy.head, copy.head, false);
    h.changes_answer(second_read, &second);
    assert_eq!(h.chat().copy_run_changes(f::ATTEMPT), Some(&first));
    assert_eq!(h.chat().copy_run_changes(SECOND_ATTEMPT), Some(&second));
}

#[test]
fn a_live_answer_does_not_replace_an_ended_runs_answer() {
    let (mut h, _, copy, read) = first_run_ended();
    let first = changes(TURN_START, copy.head, true);
    h.changes_answer(read, &first);
    h.task_at(FIRST_END, c::RunStage::Running { attempt: SECOND_ATTEMPT });
    h.mode(Mode::Split);
    let live = h.changes_reads(HALF)[1];
    let current = changes(copy.head, copy.head, false);
    h.changes_answer(live, &current);
    assert_eq!(h.chat().copy_changes(Turn), Some(&current));
    assert_eq!(h.chat().copy_run_changes(f::ATTEMPT), Some(&first));
    assert_eq!(h.chat().copy_run_changes(SECOND_ATTEMPT), None);
}

#[test]
fn a_turn_answer_crossing_a_new_run_is_not_kept() {
    let (mut h, _, copy, pending) = first_run_ended();
    h.task_at(FIRST_END, c::RunStage::Running { attempt: SECOND_ATTEMPT });
    h.changes_answer(pending, &changes(TURN_START, copy.head, true));
    assert_eq!(h.chat().copy_run_changes(f::ATTEMPT), None);
}

#[test]
fn a_late_head_refreshes_an_unmatched_ended_turn_read() {
    let (mut h, watch, mut copy, pending) = first_run_ended();
    let answer = changes(TURN_START, NEXT_HEAD, true);
    h.changes_answer(pending, &answer);
    copy.head = NEXT_HEAD;
    h.deliver(watch, Some(&copy));
    let turn = h.changes_reads(FOLDED)[1];
    h.changes_answer(turn, &answer);
    assert_eq!(h.chat().copy_run_changes(f::ATTEMPT), Some(&answer));
}

#[test]
fn a_later_standing_answer_replaces_the_same_runs_answer() {
    let (mut h, _, copy, read) = first_run_ended();
    h.changes_answer(read, &changes(TURN_START, copy.head, true));
    h.mode(Mode::Split);
    let read = h.changes_reads(HALF)[1];
    let replacement = refusal();
    h.changes_answer(read, &replacement);
    assert_eq!(h.chat().copy_run_changes(f::ATTEMPT), Some(&replacement));
}

#[test]
fn reopening_keeps_only_the_latest_ended_runs_answer() {
    let mut h = Harness::new(true, CHAT);
    let (_, watch) = h.open_copy();
    h.activity(two_ended_runs());
    let copy = record();
    h.deliver(watch, Some(&copy));
    let turn = h.changes_reads(FOLDED)[1];
    let last = changes(TURN_START, copy.head, true);
    h.changes_answer(turn, &last);
    assert_eq!(h.chat().copy_run_changes(f::ATTEMPT), None);
    assert_eq!(h.chat().copy_run_changes(SECOND_ATTEMPT), Some(&last));
}

#[test]
fn mode_changes_ask_only_for_missing_spans_and_diffs() {
    for (opened, reads, next, extra) in
        [(Mode::Draft, BASE_DIFF, Mode::Split, TURN_DIFF), (Mode::Split, HALF, Mode::Draft, &[][..])]
    {
        let (mut h, _, _) = Harness::with_copy(true);
        h.changes_reads(FOLDED);
        h.mode(opened);
        h.changes_reads(reads);
        assert_eq!(h.chat().mode, opened);
        h.mode(next);
        h.changes_reads(extra);
        assert_eq!(h.chat().mode, next);
    }
}

#[test]
fn diff_loading_follows_each_reads_lifetime() {
    let (mut h, _, copy) = Harness::with_copy(true);
    let [base, turn] = *h.changes_reads(FOLDED) else { panic!("two counts reads") };
    let base_counts = changes(copy.base, copy.head, true);
    let turn_counts = changes(TURN_START, copy.head, true);
    h.changes_answer(base, &base_counts);
    h.changes_answer(turn, &turn_counts);
    assert!(!h.chat().copy_diff_loading(Base));
    assert!(!h.chat().copy_diff_loading(Turn));

    h.mode(Mode::Split);
    let [base, turn] = *h.changes_reads(HALF) else { panic!("two diff reads") };
    assert!(h.chat().copy_diff_loading(Base));
    assert!(h.chat().copy_diff_loading(Turn));
    h.page(turn, Readout::Limit);
    h.changes_answer(base, &base_counts);
    assert!(!h.chat().copy_diff_loading(Base));
    assert!(h.chat().copy_diff_loading(Turn), "still loading during the retry wait");
    h.fire(h.now.saturating_add(Duration::from_secs(1)));
    let [retry] = *h.changes_reads(TURN_DIFF) else { panic!("one retry for the turn diff") };
    assert!(h.chat().copy_diff_loading(Turn));
    h.changes_answer(retry, &turn_counts);
    assert!(!h.chat().copy_diff_loading(Turn));
}

#[test]
fn held_diff_answers_stand_while_their_replacements_load() {
    let (mut h, watch, mut copy, counts) = first_run_ended();
    let turn = changes(TURN_START, copy.head, true);
    h.changes_answer(counts, &turn);
    h.mode(Mode::Split);
    let [base, turn_read] = *h.changes_reads(HALF) else { panic!("two diff reads") };
    // A read with its diff need not have textual lines (for instance, a rename).
    let base_diff = changes(copy.base, copy.head, true);
    h.changes_answer(base, &base_diff);
    h.changes_answer(turn_read, &turn);
    assert_eq!(h.chat().copy_run_changes(f::ATTEMPT), Some(&turn));

    copy.head = NEXT_HEAD;
    h.deliver(watch, Some(&copy));
    h.changes_reads(HALF);
    assert_eq!(h.chat().copy_changes(Base), Some(&base_diff));
    assert_eq!(h.chat().copy_changes(Turn), Some(&turn));
    assert!(!h.chat().copy_diff_loading(Base));
    assert!(!h.chat().copy_diff_loading(Turn));
}

#[test]
fn a_chat_without_a_copy_still_ignores_mode() {
    let mut h = Harness::new(true, CHAT);
    let (_, watch) = h.open_copy();
    h.deliver(watch, None);
    h.mode(Mode::Draft);
    assert_eq!(h.chat().mode, Mode::Chat);
    h.changes_reads(&[]);
}

#[test]
fn spans_refresh_on_either_commit_but_not_other_updates() {
    for (mode, on_mode, on_commit) in
        [(Mode::Chat, &[][..], BASE_COUNTS), (Mode::Split, HALF, HALF), (Mode::Draft, BASE_DIFF, ALL)]
    {
        let (mut h, watch, mut copy) = Harness::with_copy(true);
        h.changes_reads(FOLDED);
        h.mode(mode);
        h.changes_reads(on_mode);
        copy.attended = true;
        h.deliver(watch, Some(&copy));
        h.changes_reads(&[]);
        copy.head = NEXT_HEAD;
        h.deliver(watch, Some(&copy));
        h.changes_reads(on_commit);
        copy.base = NEXT_BASE;
        h.deliver(watch, Some(&copy));
        h.changes_reads(on_commit);
    }
}

#[test]
fn matching_answers_of_superseded_reads_are_dropped() {
    let (mut h, watch, mut copy, held) = Harness::with_base_answer();
    copy.head = NEXT_HEAD;
    h.deliver(watch, Some(&copy));
    let superseded = h.changes_reads(BASE_COUNTS)[0];
    copy.base = NEXT_BASE;
    h.deliver(watch, Some(&copy));
    let latest = h.changes_reads(BASE_COUNTS)[0];
    let current = changes(copy.base, copy.head, true);
    h.changes_answer(superseded, &current);
    assert_eq!(h.chat().copy_changes(Base), Some(&held));
    h.changes_answer(latest, &current);
    assert_eq!(h.chat().copy_changes(Base), Some(&current));
}

#[test]
fn base_answers_naming_other_commits_leave_the_held_answer() {
    let initial = record();
    for (from, to) in [(NEXT_BASE, initial.head), (initial.base, NEXT_HEAD)] {
        let (mut h, watch, mut copy, held) = Harness::with_base_answer();
        copy.head = NEXT_HEAD;
        copy.base = NEXT_BASE;
        h.deliver(watch, Some(&copy));
        let latest = h.changes_reads(BASE_COUNTS)[0];
        h.changes_answer(latest, &changes(from, to, true));
        assert_eq!(h.chat().copy_changes(Base), Some(&held));
    }
}

#[test]
fn the_latest_turn_keeps_its_own_start_or_refusal() {
    let (mut h, watch, mut copy) = Harness::with_copy(true);
    let first = h.changes_reads(FOLDED)[1];
    h.mode(Mode::Draft);
    h.changes_reads(BASE_DIFF);
    let turn = changes(TURN_START, copy.head, true);
    h.changes_answer(first, &turn);
    assert_eq!(h.chat().copy_changes(Turn), Some(&turn));
    copy.head = NEXT_HEAD;
    h.deliver(watch, Some(&copy));
    let latest = h.changes_reads(ALL)[1];
    let refused = refusal();
    h.changes_answer(latest, &refused);
    assert_eq!(h.chat().copy_changes(Turn), Some(&refused));
}

#[test]
fn only_transient_ends_retry_and_keep_the_held_answer() {
    let (mut h, watch, mut copy, held) = Harness::with_base_answer();
    copy.head = NEXT_HEAD;
    h.deliver(watch, Some(&copy));
    let mut pending = h.changes_reads(BASE_COUNTS)[0];
    // The conversation's reads double from one second up to thirty.
    for seconds in [1, 2, 4, 8, 16, 30, 30] {
        h.page(pending, Readout::Limit);
        assert_eq!(h.chat().copy_changes(Base), Some(&held));
        let due = h.now.saturating_add(Duration::from_secs(seconds));
        assert_eq!(h.chat().next_deadline(), Some(due));
        h.fire(h.now);
        h.changes_reads(&[]);
        h.fire(due);
        pending = h.changes_reads(BASE_COUNTS)[0];
    }
    h.page(pending, Readout::Jig(c::ReadResult::None(c::ReadNone::Gone)));
    assert_eq!(h.chat().next_deadline(), None);
    assert_eq!(h.chat().copy_changes(Base), Some(&held));
}

#[test]
fn leaving_a_copy_cancels_both_pending_spans() {
    let (mut h, _, _) = Harness::with_copy(true);
    h.changes_reads(FOLDED);
    h.mode(Mode::Split);
    let handles = h.changes_reads(HALF);
    h.went(Address::AllHome);
    for handle in handles {
        let mut released = false;
        for request in &h.out {
            if *request == Request::Client(jig_client::Event::Unwatch { handle }) {
                released = true;
            }
        }
        assert!(released, "pending span {handle:?} is released");
    }
}

#[test]
fn an_accept_keeps_its_busy_wait_through_resends() {
    const ASKED: Wall = Wall::from_nanos(5_000_000_000);
    const RETRYING: Wall = Wall::from_nanos(6_000_000_000);
    let (mut h, watch, mut copy) = Harness::with_copy(true);
    copy.offer = Some(offer(Some(b"land")));
    h.deliver(watch, Some(&copy));
    h.wall = ASKED;
    let requests = h.act(Act::AcceptOffer { offer: OFFER });
    let [(key, ask)] = requests.as_ref() else { panic!("one accept: {requests:?}") };
    let first = h.send(*key, ask);
    let pending = h.chat().accepts().last().unwrap();
    assert_eq!(pending.answer, Accepted::Asked);
    assert_eq!((pending.place, pending.asked), (1, ASKED));
    assert!(!pending.busy && !pending.again);

    h.wall = RETRYING;
    h.again(first, Retry::NotReady);
    assert!(!h.chat().accepts().last().unwrap().busy, "not ready is not busy");
    let retry = h.resend(ask);
    h.again(retry, Retry::TableFull(TableFull { table: FullTable::SignInExchanges, figure: 2 }));
    assert!(h.chat().accepts().last().unwrap().busy, "table full marks the accept busy");
    let resend = h.resend(ask);
    assert_ne!(resend, retry);
    let pending = h.chat().accepts().last().unwrap();
    assert_eq!(pending.answer, Accepted::Asked);
    assert!(pending.busy, "busy survives the resend");
    assert_eq!((pending.place, pending.asked), (1, ASKED), "the resend keeps the original place and time");
    assert!(h.act(Act::AcceptOffer { offer: OFFER }).is_empty(), "another Enter sends nothing");
    assert!(h.chat().accepts().last().unwrap().again);
    h.answer(resend, w::Outcome::OfferLanding(w::OfferLanding { task: CHANGE }));
    assert_eq!(h.chat().accepts().last().unwrap().answer, Accepted::Landing { task: CHANGE });
}

#[test]
fn an_accept_keeps_the_older_offers_list_place() {
    let (mut h, watch, mut copy) = Harness::with_copy(true);
    let older = offer(Some(b"land"));
    let newer = w::StandingOffer { number: OFFER + 1, ..offer(Some(b"hand-over")) };
    let not_standing = w::StandingOffer { number: OFFER + 2, ..offer(None) };
    copy.offer = Some(older);
    copy.offers = List::from_boxed(Box::new([not_standing, newer]));
    h.deliver(watch, Some(&copy));
    h.act(Act::AcceptOffer { offer: OFFER });
    copy.offers.clear();
    h.deliver(watch, Some(&copy));
    assert_eq!(h.chat().accepts().last().unwrap().place, 2);
}

#[test]
fn each_accept_keeps_its_snapshot_and_only_its_key_can_answer_it() {
    const HAND: &[u8] = b"hand-over";
    const MISSING: &[u8] = b"no-longer-an-exit";
    const WORDS: &[u8] = b"No account can run that recipe.";
    let mut h = Harness::new(true, CHAT);
    let (_, watch) = h.open_copy();
    let land = exit(b"land", w::ExitKind::Landing, b"Land it");
    let hand = exit(HAND, w::ExitKind::Delegate, b"Hand it over");
    let refusal = w::LandRefusal::RecipeChanged(w::RecipeChanged {
        way: HAND.into(),
        offered_revision: 10,
        current_revision: 11,
        again: Some(4),
    });
    let core = j::Refusal::Recipe(j::RefusalRecipe { words: WORDS.into() }).encode(&j::CEILINGS).unwrap();
    let rows = [
        (
            Some(b"land".as_slice()),
            Some(&land),
            Some(w::Outcome::OfferLanding(w::OfferLanding { task: CHANGE })),
            Accepted::Landing { task: CHANGE },
        ),
        (
            Some(HAND),
            Some(&hand),
            Some(w::Outcome::OfferStarted(w::OfferStarted {
                task: WORK,
                after: Some(CHANGE),
                goals: List::with_capacity(0),
            })),
            Accepted::Started { task: WORK, after: Some(CHANGE), goals: Box::default() },
        ),
        (
            Some(HAND),
            Some(&hand),
            Some(w::Outcome::LandRefused(w::LandRefused { task: f::TASK, offer: OFFER, reason: refusal.clone() })),
            Accepted::Refused(refusal),
        ),
        (
            Some(HAND),
            Some(&hand),
            Some(w::Outcome::CoreRefused(w::CoreRefused { refusal: core.clone() })),
            Accepted::CoreRefused(core),
        ),
        (Some(MISSING), None, None, Accepted::Lost),
    ];
    let mut previous = None;
    for (index, (way, exit, outcome, expected)) in rows.into_iter().enumerate() {
        let offer = offer(way);
        let mut copy = record();
        copy.exits = List::from_boxed(Box::new([hand.clone(), land.clone()]));
        if way == Some(b"land") {
            copy.offer = Some(offer.clone());
        } else {
            copy.offers = List::from_boxed(Box::new([offer.clone()]));
        }
        h.deliver(watch, Some(&copy));
        let requests = h.act(Act::AcceptOffer { offer: OFFER });
        let [(key, ask)] = requests.as_ref() else { panic!("one accept: {requests:?}") };
        ask_is(
            ask,
            c::Scope::Project(PROJECT),
            w::Request::AcceptOffer(w::AcceptOffer {
                project: PROJECT,
                task: f::TASK,
                offer: OFFER,
                budget: w::OpenBudget::AsAllowed,
            }),
        );
        let attempt = h.send(*key, ask);
        if let Some(prior) = previous {
            assert_ne!(*key, prior);
            h.step(Event::Told { told: Told::Answered { key: prior, outcome: jig_client::Outcome::Unknown } });
        }
        assert_eq!(h.chat().accepts().len(), index + 1);
        assert_eq!(h.chat().accepts()[index].answer, Accepted::Asked);
        assert!(h.act(Act::AcceptOffer { offer: OFFER }).is_empty(), "another Enter while asked");
        h.deliver(watch, Some(&record()));
        match outcome {
            Some(outcome) => h.answer(attempt, outcome),
            None => h.lose_answer(attempt),
        }
        let accept = &h.chat().accepts()[index];
        assert_eq!(accept.offer, offer);
        assert_eq!(accept.exit.as_ref(), exit);
        assert_eq!(accept.answer, expected);
        if let Accepted::CoreRefused(bytes) = &accept.answer {
            let limits = jig_client_protocol_link::Limits::new(fixtures::limits().client.domain, 8).unwrap();
            assert_eq!(
                crate::forge::family::core_refusal(bytes, &limits),
                Some(c::Refusal::Recipe { words: WORDS.into() })
            );
        }
        previous = Some(*key);
    }
    h.went(Address::AllHome);
    h.went(CHAT);
    assert_eq!(h.chat().accepts(), []);
}

#[test]
fn accept_history_keeps_the_latest_in_sending_order() {
    let mut h = Harness::new(true, CHAT);
    let (_, watch) = h.open_copy();
    let mut copy = record();
    for number in 1..=ACCEPTS + 2 {
        let mut standing = offer(Some(b"land"));
        standing.number = number;
        copy.offer = Some(standing);
        h.deliver(watch, Some(&copy));
        let requests = h.act(Act::AcceptOffer { offer: number });
        let [(key, ask)] = requests.as_ref() else { panic!("one accept: {requests:?}") };
        let attempt = h.send(*key, ask);
        let pending = h.chat().accepts().last().unwrap();
        assert_eq!(pending.offer.number, number);
        assert_eq!(pending.answer, Accepted::Asked);
        let task = CHANGE + u64::from(number);
        h.answer(attempt, w::Outcome::OfferLanding(w::OfferLanding { task }));

        if number > ACCEPTS {
            let accepts = h.chat().accepts();
            assert_eq!(accepts.len(), usize::try_from(ACCEPTS).unwrap());
            for (accept, kept) in accepts.iter().zip(number - ACCEPTS + 1..=number) {
                assert_eq!(accept.offer.number, kept);
                assert_eq!(accept.answer, Accepted::Landing { task: CHANGE + u64::from(kept) });
            }
        }
    }
}

#[test]
fn attend_and_leave_use_the_persons_scope_from_any_page() {
    let mut plain = Harness::new(false, Address::AllHome);
    assert!(plain.act(Act::Attend { chat: f::TASK, leave: false }).is_empty());

    let mut h = Harness::new(true, Address::AllHome);
    for leave in [false, true] {
        let requests = h.act(Act::Attend { chat: f::TASK, leave });
        let [(key, ask)] = requests.as_ref() else { panic!("one attend: {requests:?}") };
        ask_is(ask, c::Scope::Own, w::Request::Attend(w::Attend { chat: f::TASK, leave }));
        let attempt = h.send(*key, ask);
        h.answer(attempt, w::Outcome::Attended);
        assert!(h.out.is_empty(), "the root drops the attendance answer");
    }
}

#[test]
fn close_moves_copy_work_and_leaves_the_card_to_the_root_cancel() {
    for held in [true, false] {
        let mut h = Harness::new(true, CHAT);
        let (_, watch) = h.open_copy();
        let mut task = f::task();
        task.acts = fixtures::acts::offered(c::ActKind::Cancel, c::Admission::Allowed);
        let mut delegates = List::with_capacity(3);
        for number in [WORK, OTHER_WORK] {
            let mut chip = task.chip.clone();
            chip.task = number;
            delegates.push(c::LiveDelegate { chip, takeover_budget: 7 }).unwrap();
        }
        let mut chip = task.chip.clone();
        chip.task = 800;
        chip.details.details.executor =
            c::Executor::Person(c::PersonAddress::Party(fixtures::chats::me().party.number));
        delegates.push(c::LiveDelegate { chip, takeover_budget: 0 }).unwrap();
        task.delegates = delegates;
        f::deliver(&mut h.fixture.client, h.fixture.watch, task);
        let handle = h.chat().document;
        h.step(Event::Told { told: Told::Changed { handle } });
        let copy = record();
        h.deliver(watch, if held { Some(&copy) } else { None });
        assert!(h.act(Act::Close).is_empty());
        let requests = h.act(Act::Confirm);
        let [(_, Ask::Jig(ask))] = requests.as_ref() else { panic!("one close: {requests:?}") };
        let c::Ask::Compound { project, operations } = ask.as_ref() else { panic!("compound close: {ask:?}") };
        assert_eq!(*project, PROJECT);
        assert_eq!(operations.len(), if held { 3 } else { 4 });
        if !held {
            let Some(c::Operation::Cancel { task: 800, .. }) = operations.get(2) else {
                panic!("ordinary close cancels the person delegate")
            };
        }
        let [first, second] = &operations.as_slice()[..2] else { panic!("two delegates and the chat: {operations:?}") };
        let reason = fixtures::acts::text(b"Chat closed");
        for (operation, task) in [(first, WORK), (second, OTHER_WORK)] {
            let expected = if held {
                c::Operation::Move { project: PROJECT, task, reason: reason.clone() }
            } else {
                c::Operation::Cancel { project: PROJECT, task, reason: reason.clone(), grace: None }
            };
            assert_eq!(*operation, expected);
        }
        let me = fixtures::chats::me();
        let grace = jig_client::shapes::template(&me, PROJECT, jig_client::shapes::CHAT).unwrap().grace;
        assert_eq!(
            *operations.as_slice().last().unwrap(),
            c::Operation::Cancel { project: PROJECT, task: f::TASK, reason, grace }
        );
    }
}

const FIRST_FILE: &[u8] = b"first.bin";
const SECOND_FILE: &[u8] = b"second.bin";
const THIRD_FILE: &[u8] = b"third.bin";
const FOLLOW_UP: &[u8] = b"Read the attached files";
const SAMPLE_SIZE: usize = 70_000;
const FULL_PIECE: usize = 65_536;

fn whole(name: &[u8], bytes: &[u8]) -> Given {
    Given::Whole { name: name.into(), bytes: bytes.into() }
}

fn ready_message(h: &mut Harness) {
    let mut task = f::task();
    task.acts = fixtures::acts::offered(c::ActKind::Message, c::Admission::Allowed);
    h.page(h.chat().document, Readout::Jig(c::ReadResult::Value(c::ReadValue::Task(Box::new(task)))));
    h.out.clear();
}

fn ready_files(h: &mut Harness) {
    ready_message(h);
    assert!(h.chat().takes_files(&h.fixture.client));
}

fn attached(h: &Harness) -> Box<[(&[u8], u32, AttachmentState)]> {
    let mut rows = List::with_capacity(COMPOSER_FILES);
    for file in h.chat().attachments() {
        rows.push((file.name(), file.size(), file.state())).unwrap();
    }
    rows.into_boxed()
}

fn names(h: &Harness) -> Box<[&[u8]]> {
    let mut names = List::with_capacity(COMPOSER_FILES);
    for file in h.chat().attachments() {
        names.push(file.name()).unwrap();
    }
    names.into_boxed()
}

impl Harness {
    fn files(&mut self, files: Box<[Given]>, more: u32) {
        self.step(Event::Files { files: List::from_boxed(files), more });
    }

    fn compose(&mut self, act: Act) {
        self.out.clear();
        self.step(Event::Act { act });
    }

    fn file_request(&mut self, request: w::Request) -> (Key, skein_lib::RequestKey) {
        let mut asks = List::uncapped();
        while let Some(request) = self.out.pop() {
            if let Request::Client(jig_client::Event::Send { key, name, request }) = request {
                asks.push((key, name, request)).unwrap();
            }
        }
        let [(key, Some(name), ask)] = asks.as_slice() else { panic!("one named file send: {asks:?}") };
        ask_is(ask, c::Scope::Deployment, request);
        (*key, *name)
    }

    fn file_answer(&mut self, key: Key, answer: w::Outcome) {
        self.step(Event::Told {
            told: Told::Answered {
                key,
                outcome: jig_client::Outcome::Answered(Answered::Family(family(wire::answer(&w::Answer {
                    outcome: answer,
                })))),
            },
        });
    }

    fn file_received(&mut self, key: Key, number: u64, received: u32, admitted: bool) {
        self.file_answer(key, w::Outcome::FileSent(w::FileSent { task: f::TASK, number, received, admitted }));
    }

    fn file_read(&mut self, number: u64, from: u32) -> Handle {
        let mut reads = List::uncapped();
        while let Some(request) = self.out.pop() {
            if let Request::Client(jig_client::Event::Read { handle, read: Readable::Family { scope, window, record } }) =
                request
                && let Some(w::Reading { read: w::Read::HandedFile(read) }) =
                    wire::decode_reading(&record.bytes, &w::CEILINGS)
            {
                assert_eq!(
                    (scope, window.rows, record.family, record.version),
                    (c::Scope::Deployment, 1, wire::FORGE, wire::CLIENT_VERSION)
                );
                reads.push((handle, read)).unwrap();
            }
        }
        let [(handle, read)] = reads.as_slice() else { panic!("one handed file read: {reads:?}") };
        assert_eq!(*read, w::HandedFileRead { task: f::TASK, number, from });
        *handle
    }

    fn handed_answer(&mut self, handle: Handle, result: w::HandedFileResult) {
        let record = w::HandedFileAnswer { result }.encode(&w::CEILINGS).unwrap();
        self.page(handle, Readout::Family { family: wire::FORGE, record: Some(record) });
    }
}

fn start_file(name: &[u8], bytes: &[u8]) -> w::Request {
    w::Request::SendFile(w::SendFile {
        task: f::TASK,
        name: name.into(),
        size: u32::try_from(bytes.len()).unwrap(),
        sha256: skein_lib::sha256::digest(bytes),
    })
}

fn file_piece(number: u64, offset: u32, bytes: &[u8]) -> w::Request {
    w::Request::FilePiece(w::FilePiece { task: f::TASK, number, offset, bytes: bytes.into() })
}

#[test]
fn given_files_stay_ordered_and_bounded_on_the_copy_chat() {
    let mut h = Harness::new(false, CHAT);
    let (_, watch) = h.open_copy();
    ready_message(&mut h);
    assert!(!h.chat().takes_files(&h.fixture.client));
    h.files(Box::new([whole(FIRST_FILE, b"ignored")]), 1);
    assert_eq!(attached(&h).as_ref(), []);
    assert_eq!(h.chat().attachment_notices(), []);

    h.deliver(watch, Some(&record()));
    ready_files(&mut h);
    h.files(Box::new([whole(FIRST_FILE, b"x"), whole(SECOND_FILE, b"yy")]), 0);
    h.files(
        Box::new([
            whole(FIRST_FILE, b"new"),
            Given::Past { name: b"past".as_slice().into(), size: 2_000_000 },
            Given::Unread { name: b"unread".as_slice().into() },
            whole(b"oversized", &skein_lib::bytes::zeroed(usize::try_from(FILE_BYTES).unwrap() + 1)),
            whole(THIRD_FILE, b""),
            whole(b"fourth", b"4444"),
            whole(b"fifth", b"5"),
        ]),
        2,
    );
    assert_eq!(
        attached(&h).as_ref(),
        [
            (FIRST_FILE, 3, AttachmentState::Standing),
            (SECOND_FILE, 2, AttachmentState::Standing),
            (THIRD_FILE, 0, AttachmentState::Standing),
            (b"fourth", 4, AttachmentState::Standing),
        ]
    );
    assert_eq!(
        h.chat().attachment_notices(),
        [
            AttachmentNotice::Past { name: b"past".as_slice().into(), size: 2_000_000 },
            AttachmentNotice::Unread { name: b"unread".as_slice().into() },
            AttachmentNotice::Past { name: b"oversized".as_slice().into(), size: u64::from(FILE_BYTES) + 1 },
            AttachmentNotice::Full { name: b"fifth".as_slice().into() },
            AttachmentNotice::More { count: 2 },
        ]
    );
    h.files(Box::new([whole(SECOND_FILE, b"one")]), 0);
    assert_eq!(h.chat().attachments()[1].size(), 3, "a replacement fits even at the count bound");
    assert_eq!(h.chat().attachment_notices(), []);
    h.compose(Act::Detach { name: SECOND_FILE.into() });
    assert_eq!(names(&h).as_ref(), [FIRST_FILE, THIRD_FILE, b"fourth"]);

    h.went(Address::AllHome);
    let before = pages::shown(&h.root);
    h.out.clear();
    h.files(Box::new([whole(FIRST_FILE, b"ignored")]), 1);
    assert_eq!(pages::shown(&h.root), before);
    assert!(h.out.is_empty());
    h.went(CHAT);
    assert_eq!(attached(&h).as_ref(), []);
}

#[test]
fn invalid_names_are_not_attached_even_on_unread_files() {
    const OK: &[u8] = b"ok.txt";
    const HIDDEN: &[u8] = b".hidden";
    const CONTROL: &[u8] = b"a\x01b";
    const SLASH: &[u8] = b"a/b";

    let (mut h, _, _) = Harness::with_copy(false);
    ready_files(&mut h);
    h.files(
        Box::new([
            whole(OK, b"ok"),
            whole(HIDDEN, b"no"),
            Given::Past { name: CONTROL.into(), size: u64::from(FILE_BYTES) + 1 },
            Given::Unread { name: SLASH.into() },
        ]),
        0,
    );
    assert_eq!(names(&h).as_ref(), [OK]);
    assert_eq!(
        h.chat().attachment_notices(),
        [
            AttachmentNotice::Name { name: HIDDEN.into() },
            AttachmentNotice::Name { name: CONTROL.into() },
            AttachmentNotice::Name { name: SLASH.into() },
        ]
    );
}

#[test]
fn sending_files_advances_only_on_answer_and_defers_new_attachments() {
    let (mut h, _, _) = Harness::with_copy(false);
    ready_files(&mut h);
    let sample = skein_lib::bytes::zeroed(SAMPLE_SIZE);
    h.files(Box::new([whole(FIRST_FILE, &sample), whole(SECOND_FILE, b"")]), 0);
    h.compose(Act::Send);
    let (start, name1) = h.file_request(start_file(FIRST_FILE, &sample));
    let sending = [
        (FIRST_FILE, u32::try_from(SAMPLE_SIZE).unwrap(), AttachmentState::Sending { received: 0 }),
        (SECOND_FILE, 0, AttachmentState::Standing),
    ];
    assert_eq!(attached(&h).as_ref(), sending);
    assert!(h.chat().sending_files());
    h.compose(Act::Send);
    assert!(h.out.is_empty());
    assert_eq!(attached(&h).as_ref(), sending, "a second Send leaves the attachments alone");
    h.compose(Act::Detach { name: FIRST_FILE.into() });
    h.files(Box::new([whole(THIRD_FILE, b"next send")]), 0);
    assert_eq!(names(&h).as_ref(), [FIRST_FILE, SECOND_FILE, THIRD_FILE]);

    h.file_received(start, 1, 0, false);
    let (first, name2) = h.file_request(file_piece(1, 0, &sample[..FULL_PIECE]));
    h.file_received(start, 1, 0, false);
    assert!(h.out.is_empty(), "the previous answer is not an answer to this piece");
    let offset = u32::try_from(FULL_PIECE).unwrap();
    h.file_received(first, 1, offset, false);
    let (second, name3) = h.file_request(file_piece(1, offset, &sample[FULL_PIECE..]));
    assert_eq!(h.chat().attachments()[0].state(), AttachmentState::Sending { received: offset });
    h.file_received(second, 1, u32::try_from(SAMPLE_SIZE).unwrap(), true);
    let (empty, name4) = h.file_request(start_file(SECOND_FILE, b""));
    assert_eq!(h.chat().attachments()[0].state(), AttachmentState::Admitted { number: 1 });
    let mut wire_names = skein_lib::Set::with_capacity(COMPOSER_FILES);
    let mut keys = skein_lib::Set::with_capacity(COMPOSER_FILES);
    for (name, key) in [(name1, start), (name2, first), (name3, second), (name4, empty)] {
        assert!(wire_names.insert(name).unwrap(), "unique wire name");
        assert!(keys.insert(key).unwrap(), "unique page key");
    }
    h.file_received(empty, 2, 0, true);
    assert!(h.out.is_empty(), "neither words nor the fresh attachment follow this send");
    assert!(!h.chat().sending_files());
    assert_eq!(attached(&h).as_ref(), [(THIRD_FILE, 9, AttachmentState::Standing)]);
}

#[test]
fn files_finish_before_the_normal_message_is_sent() {
    for edit_during_send in [false, true] {
        let (mut h, _, _) = Harness::with_copy(false);
        ready_files(&mut h);
        h.compose(Act::MessageWords { words: FOLLOW_UP.into() });
        h.files(Box::new([whole(FIRST_FILE, b""), whole(SECOND_FILE, b"")]), 0);
        h.compose(Act::Send);
        let (first, _) = h.file_request(start_file(FIRST_FILE, b""));
        assert_eq!(h.chat().words.as_ref(), FOLLOW_UP);
        h.file_received(first, 1, 0, true);
        let (second, _) = h.file_request(start_file(SECOND_FILE, b""));
        let expected = if edit_during_send {
            let edited = b"Another message".as_slice();
            h.compose(Act::MessageWords { words: edited.into() });
            assert!(h.out.is_empty(), "the edited words wait for the last admission");
            edited
        } else {
            FOLLOW_UP
        };
        h.file_received(second, 2, 0, true);
        let Some(Request::Client(jig_client::Event::Send { name: None, request: Ask::Jig(ask), .. })) = h.out.pop()
        else {
            panic!("the normal message after the last file");
        };
        let c::Ask::Message { project, task, words } = *ask else { panic!("chat message: {ask:?}") };
        assert_eq!((project, task, words.bytes()), (PROJECT, f::TASK, expected));
        assert!(h.chat().words.is_empty());
        assert_eq!(attached(&h).as_ref(), []);
        assert!(h.out.is_empty());
    }
}

const SECOND_FILE_BYTES: &[u8] = b"x";
const SECOND_FILE_NUMBER: u64 = 2;
const UNKNOWN_FILE_REQUEST: &[u8] = b"the engine no longer knows this request";

fn file_send_with_draft() -> (Harness, Key) {
    let (mut h, _, _) = Harness::with_copy(false);
    ready_files(&mut h);
    h.files(Box::new([whole(FIRST_FILE, b""), whole(SECOND_FILE, SECOND_FILE_BYTES), whole(THIRD_FILE, b"z")]), 0);
    h.compose(Act::MessageWords { words: FOLLOW_UP.into() });
    h.compose(Act::Send);
    let (first, _) = h.file_request(start_file(FIRST_FILE, b""));
    h.file_received(first, 1, 0, true);
    let (second, _) = h.file_request(start_file(SECOND_FILE, SECOND_FILE_BYTES));
    (h, second)
}

fn assert_file_send_stopped(h: &Harness, why: &[u8]) {
    assert_eq!(
        attached(h).as_ref(),
        [(SECOND_FILE, 1, AttachmentState::Standing), (THIRD_FILE, 1, AttachmentState::Standing)]
    );
    assert_eq!(h.chat().words.as_ref(), FOLLOW_UP);
    assert_eq!(
        h.chat().attachment_notices(),
        [AttachmentNotice::NotSent { name: SECOND_FILE.into(), why: why.into() }]
    );
    assert!(!h.chat().sending_files());
    assert!(h.out.is_empty(), "nothing sent after the failed request");
}

#[test]
fn a_refused_or_lost_file_leaves_the_unsent_draft() {
    for lost in [false, true] {
        let (mut h, second) = file_send_with_draft();
        let why = if lost {
            h.step(Event::Told { told: Told::Answered { key: second, outcome: jig_client::Outcome::Lost } });
            b"the engine didn't answer".as_slice()
        } else {
            let why = b"  File refused by engine.\n".as_slice();
            h.file_answer(second, w::Outcome::FileRefused(w::FileRefused { words: why.into() }));
            why
        };
        assert_file_send_stopped(&h, why);
    }
}

#[test]
fn a_forge_unknown_at_start_leaves_the_unsent_draft() {
    let (mut h, start) = file_send_with_draft();
    h.file_answer(start, w::Outcome::Unknown);
    assert_file_send_stopped(&h, UNKNOWN_FILE_REQUEST);
}

#[test]
fn a_jig_unknown_at_a_piece_leaves_the_unsent_draft() {
    let (mut h, start) = file_send_with_draft();
    h.file_received(start, SECOND_FILE_NUMBER, 0, false);
    let (piece, _) = h.file_request(file_piece(SECOND_FILE_NUMBER, 0, SECOND_FILE_BYTES));
    h.step(Event::Told { told: Told::Answered { key: piece, outcome: jig_client::Outcome::Unknown } });
    assert_file_send_stopped(&h, UNKNOWN_FILE_REQUEST);
}

#[test]
fn a_malformed_file_answer_leaves_the_unsent_draft() {
    let (mut h, key) = file_send_with_draft();
    h.step(Event::Told {
        told: Told::Answered { key, outcome: jig_client::Outcome::Answered(Answered::Family(family(Box::default()))) },
    });
    assert_file_send_stopped(&h, b"unexpected file acknowledgement");
}

#[test]
fn closing_a_copy_keeps_only_file_names_that_never_reached_the_chat() {
    for task_ends in [false, true] {
        let (mut h, watch, mut copy) = Harness::with_copy(false);
        ready_files(&mut h);
        copy.sent_files = List::uncapped();
        for (number, name, state) in [
            (1, FIRST_FILE, w::SentFileState::Incoming(w::SentIncoming { received: 65_536 })),
            (2, SECOND_FILE, w::SentFileState::Waiting),
            (3, THIRD_FILE, w::SentFileState::Sent(w::SentReached { run: f::ATTEMPT })),
        ] {
            copy.sent_files
                .push(w::SentFileLine { number, name: name.into(), size: 70_000, sha256: [0; 32], at: 0, state })
                .unwrap();
        }
        h.deliver(watch, Some(&copy));
        assert_eq!(h.chat().never_reached(), []);
        if task_ends {
            let mut task = f::task();
            f::phase(&mut task, c::ChipPhase::Ended);
            h.page(h.chat().document, Readout::Jig(c::ReadResult::Value(c::ReadValue::Task(Box::new(task)))));
        } else {
            h.deliver(watch, None);
        }
        assert_eq!(h.chat().never_reached(), [Box::from(FIRST_FILE), Box::from(SECOND_FILE)]);
        h.deliver(watch, None);
        assert_eq!(h.chat().never_reached().len(), 2);
        h.went(Address::AllHome);
        h.went(CHAT);
        assert_eq!(h.chat().never_reached(), []);
    }
}

fn handed(number: u64, name: &[u8], sample: &[u8]) -> w::HandedFileLine {
    w::HandedFileLine {
        number,
        name: name.into(),
        size: u32::try_from(sample.len()).unwrap(),
        sha256: skein_lib::sha256::digest(sample),
        run: f::ATTEMPT,
        at: 0,
    }
}

fn handed_piece(file: &w::HandedFileLine, from: u32, bytes: &[u8]) -> w::HandedFilePiece {
    w::HandedFilePiece { name: file.name.clone(), size: file.size, sha256: file.sha256, from, bytes: bytes.into() }
}

fn file_to_download(sample: &[u8]) -> (Harness, w::HandedFileLine) {
    let (mut h, watch, mut copy) = Harness::with_copy(false);
    let file = handed(1, FIRST_FILE, sample);
    copy.handed_files = List::from_boxed(Box::new([file.clone(), handed(2, SECOND_FILE, b"")]));
    h.deliver(watch, Some(&copy));
    (h, file)
}

#[test]
fn download_reads_retries_checks_and_saves_exactly_one_file() {
    let mut sample = skein_lib::bytes::zeroed(SAMPLE_SIZE);
    sample[..FULL_PIECE].fill(b'A');
    let (mut h, file) = file_to_download(&sample);
    h.compose(Act::Download { number: 3 });
    assert!(h.out.is_empty(), "the file must be listed on the copy");
    h.compose(Act::Download { number: 1 });
    let handle = h.file_read(1, 0);
    h.compose(Act::Download { number: 2 });
    assert!(h.out.is_empty());
    h.page(handle, Readout::Jig(c::ReadResult::None(c::ReadNone::Busy)));
    assert!(h.out.is_empty(), "busy backs off before another read");
    let retry = Time::ZERO.saturating_add(Duration::from_secs(1));
    assert_eq!(pages::next_deadline(&h.root), Some(retry));
    h.fire(retry);
    let read = h.file_read(1, 0);
    let piece = handed_piece(&file, 0, &sample[..FULL_PIECE]);
    h.handed_answer(read, w::HandedFileResult::Piece(piece));
    let offset = u32::try_from(FULL_PIECE).unwrap();
    let last = h.file_read(1, offset);
    assert_eq!(
        h.chat().download_in_flight(),
        Some(DownloadProgress::Reading { number: 1, received: offset, size: file.size })
    );
    let piece = handed_piece(&file, offset, &sample[FULL_PIECE..]);
    h.handed_answer(last, w::HandedFileResult::Piece(piece));
    assert_eq!(h.out.pop(), Some(Request::Save { task: f::TASK, number: 1, name: FIRST_FILE.into(), bytes: sample }));
    assert_eq!(h.chat().download_in_flight(), Some(DownloadProgress::Saving { number: 1 }));
    h.compose(Act::Download { number: 2 });
    assert!(h.out.is_empty());
    h.step(Event::Saved { task: f::TASK + 1, number: 1, saved: Saved::Handed });
    h.step(Event::Saved { task: f::TASK, number: 2, saved: Saved::Handed });
    assert_eq!(h.chat().download_in_flight(), Some(DownloadProgress::Saving { number: 1 }));
    h.step(Event::Saved { task: f::TASK, number: 1, saved: Saved::Handed });
    assert_eq!(h.chat().download_in_flight(), None);
    assert_eq!(
        h.chat().download_notice(),
        Some(&DownloadNotice::Saved { name: FIRST_FILE.into(), saved: Saved::Handed })
    );
    h.compose(Act::Download { number: 2 });
    let read = h.file_read(2, 0);
    h.handed_answer(read, w::HandedFileResult::Piece(handed_piece(&handed(2, SECOND_FILE, b""), 0, b"")));
    assert_eq!(
        h.out.pop(),
        Some(Request::Save { task: f::TASK, number: 2, name: SECOND_FILE.into(), bytes: Box::default() })
    );
}

#[test]
fn leaving_the_chat_ignores_an_outstanding_handed_file_read() {
    let long = skein_lib::bytes::zeroed(SAMPLE_SIZE);
    for sample in [b"ok".as_slice(), &long] {
        let (mut h, file) = file_to_download(sample);
        h.compose(Act::Download { number: 1 });
        let read = h.file_read(1, 0);

        h.went(Address::AllHome);
        let mut released = false;
        for request in &h.out {
            released |= *request == Request::Client(jig_client::Event::Unwatch { handle: read });
        }
        assert!(released, "the pending file read is released");
        h.out.clear();

        // The late answer would either finish the file or ask for another piece.
        let piece = handed_piece(&file, 0, &sample[..sample.len().min(FULL_PIECE)]);
        h.handed_answer(read, w::HandedFileResult::Piece(piece));
        assert!(h.out.is_empty(), "no further piece or Save after leaving the chat");
    }
}

#[test]
fn a_handed_file_piece_at_the_wrong_offset_disagrees() {
    let sample = skein_lib::bytes::zeroed(SAMPLE_SIZE);
    let (mut h, file) = file_to_download(&sample);
    h.compose(Act::Download { number: 1 });
    let first = h.file_read(1, 0);
    h.handed_answer(first, w::HandedFileResult::Piece(handed_piece(&file, 0, &sample[..FULL_PIECE])));
    let offset = u32::try_from(FULL_PIECE).unwrap();
    let read = h.file_read(1, offset);

    // These are the correct bytes for the last piece, but it claims to start at zero.
    h.handed_answer(read, w::HandedFileResult::Piece(handed_piece(&file, 0, &sample[FULL_PIECE..])));
    assert!(h.out.is_empty(), "a piece at the wrong offset must not be saved");
    assert_eq!(h.chat().download_in_flight(), None);
    assert_eq!(
        h.chat().download_notice(),
        Some(&DownloadNotice::NotRead { name: FIRST_FILE.into(), why: DownloadFailure::Disagrees })
    );
}

#[test]
fn downloads_report_absence_loss_bad_metadata_bad_sha_and_save_failures() {
    for (number, why) in [
        (0_u8, DownloadFailure::Dropped),
        (1, DownloadFailure::Unknown),
        (2, DownloadFailure::Lost),
        (3, DownloadFailure::Disagrees),
        (4, DownloadFailure::Disagrees),
        (5, DownloadFailure::Disagrees),
        (6, DownloadFailure::Sha256),
    ] {
        let sample = skein_lib::bytes::zeroed(SAMPLE_SIZE);
        let (mut h, file) = file_to_download(&sample);
        h.compose(Act::Download { number: 1 });
        let first = h.file_read(1, 0);
        h.handed_answer(first, w::HandedFileResult::Piece(handed_piece(&file, 0, &sample[..FULL_PIECE])));
        let offset = u32::try_from(FULL_PIECE).unwrap();
        let read = h.file_read(1, offset);
        let mut piece = handed_piece(&file, offset, &sample[FULL_PIECE..]);
        match number {
            0 => h.handed_answer(read, w::HandedFileResult::Dropped),
            1 => h.handed_answer(read, w::HandedFileResult::Unknown),
            2 => h.page(read, Readout::Jig(c::ReadResult::None(c::ReadNone::Unreachable))),
            3..=6 => {
                match number {
                    3 => piece.name = SECOND_FILE.into(),
                    4 => piece.size += 1,
                    5 => piece.sha256[0] ^= 1,
                    6 => piece.bytes[0] ^= 1,
                    _ => unreachable!(),
                }
                h.handed_answer(read, w::HandedFileResult::Piece(piece));
            }
            _ => unreachable!(),
        }
        assert!(h.out.is_empty(), "failed file was not saved: {why:?}");
        assert_eq!(h.chat().download_in_flight(), None);
        assert_eq!(h.chat().download_notice(), Some(&DownloadNotice::NotRead { name: FIRST_FILE.into(), why }));
    }

    let (mut h, file) = file_to_download(b"ok");
    h.compose(Act::Download { number: 1 });
    let read = h.file_read(1, 0);
    h.handed_answer(read, w::HandedFileResult::Piece(handed_piece(&file, 0, b"ok")));
    assert_eq!(
        h.out.pop(),
        Some(Request::Save { task: f::TASK, number: 1, name: FIRST_FILE.into(), bytes: b"ok".as_slice().into() })
    );
    let why = b"disk full".as_slice();
    h.step(Event::Saved { task: f::TASK, number: 1, saved: Saved::Failed { why: why.into() } });
    assert_eq!(h.chat().download_in_flight(), None);
    assert_eq!(
        h.chat().download_notice(),
        Some(&DownloadNotice::Saved { name: FIRST_FILE.into(), saved: Saved::Failed { why: why.into() } })
    );

    let size = usize::try_from(FILE_BYTES).unwrap() + 1;
    let (mut h, _) = file_to_download(&skein_lib::bytes::zeroed(size));
    h.compose(Act::Download { number: 1 });
    assert!(h.out.is_empty());
    assert_eq!(
        h.chat().download_notice(),
        Some(&DownloadNotice::NotRead { name: FIRST_FILE.into(), why: DownloadFailure::Past })
    );
}
