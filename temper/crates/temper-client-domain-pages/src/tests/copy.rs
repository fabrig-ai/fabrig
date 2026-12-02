use super::fixtures::{self, PROJECT, chat as f};
use crate::{
    Address,
    pages::{
        self, Act, Event, Pages, Request,
        chat::{ACCEPTS, Accepted, Chat, Copy},
    },
};
use jig_client::{Answered, Ask, Down, Family, Handle, Key, Told, UnlinkedRequest, Up, Watchable, contract as c};
use jig_client_protocol_wire as j;
use skein_lib::{List, Queue, RequestEnvelope, Time, Token, Wall};
use temper_client_protocol_wire::{
    self as wire,
    v1::{self as w, Record},
};

const CHAT: Address = Address::Chat { task: f::TASK };
const OFFER: u32 = 3;
const CHANGE: u64 = 15;
const WORK: u64 = 16;
const OTHER_WORK: u64 = 17;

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
            let handle = chat.document;
            let out = self.client(jig_client::Event::Watch {
                handle,
                subject: Watchable::Jig(c::Subject::Task { task: f::TASK }),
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
        let watches = copy_watches(&self.out);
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

fn copy_watches(out: &Queue<Request>) -> Box<[(Handle, Watchable)]> {
    let mut watches = List::uncapped();
    for request in out {
        if let Request::Client(jig_client::Event::Watch {
            handle,
            subject: subject @ Watchable::Family { scope, window, record },
        }) = request
            && let Some(w::Watching { watch: w::Watch::Copy(copy) }) =
                wire::decode_watching(&record.bytes, &w::CEILINGS)
        {
            assert_eq!(copy.task, f::TASK);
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
    }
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

#[test]
fn a_launchpad_chat_watches_its_copy_for_the_life_of_the_page() {
    let mut plain = Harness::new(false, CHAT);
    assert!(copy_watches(&plain.out).is_empty());
    assert_eq!(plain.chat().copy(), Copy::Unknown);
    assert!(plain.act(Act::AcceptOffer { offer: OFFER }).is_empty());
    assert_eq!(plain.chat().accepts(), []);

    let mut h = Harness::new(true, CHAT);
    let (handle, watch) = h.open_copy();
    assert_eq!(h.chat().copy(), Copy::Unknown);
    assert!(h.act(Act::AcceptOffer { offer: OFFER }).is_empty());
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
            None,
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
        if way.is_none() {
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
        let mut standing = offer(None);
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
