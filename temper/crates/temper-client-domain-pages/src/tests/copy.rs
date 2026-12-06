use super::fixtures::{self, PROJECT, chat as f};
use crate::{
    Address,
    pages::{
        self, Act, Event, Pages, Request,
        chat::{ACCEPTS, Accepted, Chat, Copy, HandedRead, Shown, document::Mode},
    },
};
use jig_client::{
    Answered, Ask, Down, Family, Handle, Key, Readable, Readout, Told, UnlinkedRequest, Up, Watchable, contract as c,
};
use jig_client_protocol_wire as j;
use skein_lib::{Duration, List, Queue, RequestEnvelope, Time, Token, Wall, usize_of};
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
const CHART: u64 = 2;
const ANOTHER_FILE: u64 = 3;
const CHART_NAME: &[u8] = b"chart.png";
const CHART_SIZE: u32 = 70_000;
const FIRST_PIECE: u32 = 65_536;
const CHART_TAIL: u32 = 4_464;
// SHA-256 of 65,536 'a' bytes followed by 4,464 'b' bytes.
const CHART_HASH: [u8; 32] = [
    149, 10, 10, 249, 31, 135, 152, 189, 33, 69, 209, 250, 8, 105, 156, 147, 115, 199, 57, 173, 100, 20, 103, 46, 200,
    124, 100, 209, 122, 51, 104, 63,
];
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
}

impl Harness {
    fn new(launchpad: bool, address: Address) -> Self {
        let mut h = Self { root: Pages::new(), fixture: f::opened(), out: Queue::uncapped(), now: Time::ZERO };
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
        self.fixture.client.step_unlinked(self.now, Wall::EPOCH, event, &mut out);
        out
    }

    fn step(&mut self, event: Event) {
        let mut env = fixtures::env(&fixtures::limits());
        env.now = self.now;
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

    fn read_handed(&mut self, number: u64) {
        self.step(Event::Act { act: Act::ReadHandedFile { number } });
    }

    fn handed_reads(&mut self, want: &[(u64, u32)]) -> Box<[Handle]> {
        let mut asked = List::uncapped();
        let mut handles = List::uncapped();
        while let Some(request) = self.out.pop() {
            if let Request::Client(jig_client::Event::Read { handle, read: Readable::Family { scope, window, record } }) =
                request
                && let Some(w::Reading { read: w::Read::HandedFile(read) }) =
                    wire::decode_reading(&record.bytes, &w::CEILINGS)
            {
                assert_eq!(record.family, wire::FORGE);
                assert_eq!(record.version, wire::CLIENT_VERSION);
                assert_eq!(scope, c::Scope::Deployment);
                assert_eq!(window, c::Window { rows: 1, after: None });
                assert_eq!(read.task, f::TASK);
                asked.push((read.number, read.from)).expect("read requests fit");
                handles.push(handle).expect("read handles fit");
            }
        }
        assert_eq!(asked.as_slice(), want);
        handles.into_boxed()
    }

    fn handed_handle(&mut self, number: u64, from: u32) -> Handle {
        let [handle] = *self.handed_reads(&[(number, from)]) else { panic!("one read of a handed piece") };
        handle
    }

    fn handed_answer(&mut self, handle: Handle, result: w::HandedFileResult) {
        let record = w::HandedFileAnswer { result }.encode(&w::CEILINGS).expect("handed answer fits");
        self.page(handle, Readout::Family { family: wire::FORGE, record: Some(record) });
    }

    fn handed_piece(&mut self, handle: Handle, piece: w::HandedFilePiece) {
        self.handed_answer(handle, w::HandedFileResult::Piece(piece));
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
        self.fixture.client.fire_unlinked(self.now, Wall::EPOCH, &mut out);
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
        messages: List::from_boxed(Box::new([c::Message { speaker: c::Speaker::Assistant, blocks }])),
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

fn chart_piece(from: u32) -> w::HandedFilePiece {
    let (len, byte) = if from == 0 { (FIRST_PIECE, b'a') } else { (CHART_TAIL, b'b') };
    w::HandedFilePiece { name: CHART_NAME.into(), size: CHART_SIZE, sha256: CHART_HASH, from, bytes: filled(len, byte) }
}

fn filled(len: u32, byte: u8) -> Box<[u8]> {
    let mut bytes = skein_lib::bytes::zeroed(usize_of(len));
    bytes.fill(byte);
    bytes
}

fn start_chart() -> (Harness, Handle) {
    let (mut h, _, _) = Harness::with_copy(false);
    h.read_handed(CHART);
    let handle = h.handed_handle(CHART, 0);
    (h, handle)
}

fn after_first_chart_piece() -> (Harness, Handle) {
    let (mut h, first) = start_chart();
    h.handed_piece(first, chart_piece(0));
    let second = h.handed_handle(CHART, FIRST_PIECE);
    (h, second)
}

fn assert_chart_read(h: &Harness) {
    let bytes = skein_lib::bytes::concat(&[&chart_piece(0).bytes, &chart_piece(FIRST_PIECE).bytes]);
    assert_eq!(h.chat().handed_read(), Some(&HandedRead::Read { number: CHART, name: CHART_NAME.into(), bytes }));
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
fn reads_a_handed_file_whole_in_pieces() {
    let (mut h, first) = start_chart();
    assert_eq!(h.chat().handed_read(), Some(&HandedRead::Reading { number: CHART, read: 0 }));
    h.handed_piece(first, chart_piece(0));
    assert_eq!(h.chat().handed_read(), Some(&HandedRead::Reading { number: CHART, read: FIRST_PIECE }));
    let second = h.handed_handle(CHART, FIRST_PIECE);
    h.handed_piece(second, chart_piece(FIRST_PIECE));
    assert_chart_read(&h);
    h.handed_reads(&[]);
}

#[test]
fn a_handed_file_can_be_dropped_mid_read() {
    let (mut h, pending) = after_first_chart_piece();
    h.handed_answer(pending, w::HandedFileResult::Dropped);
    assert_eq!(h.chat().handed_read(), Some(&HandedRead::Dropped { number: CHART }));
    h.handed_reads(&[]);
}

#[test]
fn a_file_never_handed_is_unknown() {
    let (mut h, pending) = start_chart();
    h.handed_answer(pending, w::HandedFileResult::Unknown);
    assert_eq!(h.chat().handed_read(), Some(&HandedRead::Unknown { number: CHART }));
    h.handed_reads(&[]);
}

#[test]
fn handed_bytes_against_the_digest_end_in_mismatch() {
    let (mut h, pending) = after_first_chart_piece();
    let tail = chart_piece(FIRST_PIECE);
    let bytes = filled(CHART_TAIL, b'x');
    h.handed_piece(pending, w::HandedFilePiece { bytes, ..tail });
    assert_eq!(h.chat().handed_read(), Some(&HandedRead::Mismatch { number: CHART }));
    h.handed_reads(&[]);
}

#[test]
fn disagreeing_handed_pieces_end_in_mismatch() {
    const DIFFERENT_SIZE: u32 = 70_001;
    let tail = chart_piece(FIRST_PIECE);
    for piece in [
        w::HandedFilePiece { name: b"other.png".as_slice().into(), ..tail.clone() },
        w::HandedFilePiece { size: DIFFERENT_SIZE, ..tail.clone() },
        w::HandedFilePiece { sha256: [0; 32], ..tail.clone() },
        w::HandedFilePiece { from: 0, ..tail.clone() },
        w::HandedFilePiece { bytes: Box::default(), ..tail },
    ] {
        let (mut h, pending) = after_first_chart_piece();
        h.handed_piece(pending, piece);
        assert_eq!(h.chat().handed_read(), Some(&HandedRead::Mismatch { number: CHART }));
        h.handed_reads(&[]);
    }
}

#[test]
fn a_handed_file_past_the_client_bound_stops() {
    // One byte over the bound in client/pages/chat/files.md, 4.
    const SIZE: u32 = 1_048_577;
    let (mut h, pending) = start_chart();
    h.handed_piece(pending, w::HandedFilePiece { size: SIZE, ..chart_piece(0) });
    assert_eq!(h.chat().handed_read(), Some(&HandedRead::TooLarge { number: CHART, size: SIZE }));
    h.handed_reads(&[]);
}

#[test]
fn an_absent_handed_read_keeps_task_shows_refusal() {
    let (mut h, pending) = start_chart();
    h.page(pending, Readout::Family { family: wire::FORGE, record: None });
    let mut reads = List::uncapped();
    while let Some(request) = h.out.pop() {
        if let Request::Client(jig_client::Event::Read { handle, read: Readable::Jig(c::Read::Task { task }) }) =
            request
        {
            reads.push((handle, task)).expect("task requests fit");
        }
    }
    let [(handle, task)] = reads.as_slice() else { panic!("one task read to explain the absence: {reads:?}") };
    assert_eq!(*task, f::TASK);
    let end = Readout::Jig(c::ReadResult::None(c::ReadNone::Unknown));
    h.page(*handle, end.clone());
    assert_eq!(h.chat().handed_read(), Some(&HandedRead::Refused { number: CHART, end }));
    h.handed_reads(&[]);
}

#[test]
fn busy_retries_the_same_handed_offset_with_backoff() {
    let (mut h, mut pending) = after_first_chart_piece();
    for seconds in [1, 2, 4, 8, 16, 30, 30] {
        h.page(pending, Readout::Jig(c::ReadResult::None(c::ReadNone::Busy)));
        assert_eq!(h.chat().handed_read(), Some(&HandedRead::Reading { number: CHART, read: FIRST_PIECE }));
        let due = h.now.saturating_add(Duration::from_secs(seconds));
        assert_eq!(pages::next_deadline(&h.root), Some(due));
        h.fire(h.now);
        h.handed_reads(&[]);
        h.fire(due);
        pending = h.handed_handle(CHART, FIRST_PIECE);
    }
    h.handed_piece(pending, chart_piece(FIRST_PIECE));
    assert_eq!(pages::next_deadline(&h.root), None);
    assert_chart_read(&h);
}

#[test]
fn a_handed_read_in_progress_excludes_another() {
    let (mut h, pending) = after_first_chart_piece();
    h.read_handed(ANOTHER_FILE);
    h.handed_reads(&[]);
    h.page(pending, Readout::Jig(c::ReadResult::None(c::ReadNone::Busy)));
    h.read_handed(ANOTHER_FILE);
    h.handed_reads(&[]);
    assert_eq!(h.chat().handed_read(), Some(&HandedRead::Reading { number: CHART, read: FIRST_PIECE }));
}

#[test]
fn a_new_handed_read_replaces_the_prior_end() {
    let (mut h, pending) = after_first_chart_piece();
    h.handed_answer(pending, w::HandedFileResult::Dropped);
    h.read_handed(ANOTHER_FILE);
    h.handed_reads(&[(ANOTHER_FILE, 0)]);
    assert_eq!(h.chat().handed_read(), Some(&HandedRead::Reading { number: ANOTHER_FILE, read: 0 }));
}

#[test]
fn leaving_a_chat_releases_its_pending_handed_read() {
    let (mut h, pending) = after_first_chart_piece();
    h.went(Address::AllHome);
    assert!(h.out.into_boxed().contains(&Request::Client(jig_client::Event::Unwatch { handle: pending })));
}

#[test]
fn handed_reads_require_an_answered_copy() {
    let mut h = Harness::new(false, CHAT);
    let (_, watch) = h.open_copy();
    h.read_handed(CHART);
    h.handed_reads(&[]);
    assert_eq!(h.chat().handed_read(), None);
    h.deliver(watch, None);
    h.read_handed(CHART);
    h.handed_reads(&[]);
    assert_eq!(h.chat().handed_read(), None);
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
fn close_moves_two_copy_delegates_but_cancels_the_ordinary_chats_delegates() {
    for held in [true, false] {
        let mut h = Harness::new(true, CHAT);
        let (_, watch) = h.open_copy();
        let mut task = f::task();
        task.acts = fixtures::acts::offered(c::ActKind::Cancel, c::Admission::Allowed);
        let mut delegates = List::with_capacity(2);
        for number in [WORK, OTHER_WORK] {
            let mut chip = task.chip.clone();
            chip.task = number;
            delegates.push(c::LiveDelegate { chip, takeover_budget: 7 }).unwrap();
        }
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
        let [first, second, close] = operations.as_slice() else {
            panic!("two delegates and the chat: {operations:?}")
        };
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
        assert_eq!(*close, c::Operation::Cancel { project: PROJECT, task: f::TASK, reason, grace });
    }
}
