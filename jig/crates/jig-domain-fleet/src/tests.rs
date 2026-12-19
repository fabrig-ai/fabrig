//! Feed the domain events, inspect the requests that come out.

use alloc::boxed::Box;

use skein_lib::{Duration, Env, List, Queue, ReplyTo, Time, Token, Wall};

use crate::{
    Answer, Assignment, CallRefused, CallRoute, Domain, Event, Fact, Hello, HelloRefusal, HostKind, Hosting, Kinds,
    Limits, Message, Phase, Refusal, Request, Undelivered, Withdrawal, admit_call, answer_call, fire, resume, step,
    valid,
};

const LIMITS: Limits = Limits {
    reads: 6,
    configured_workers: 64,
    worker_name_bytes: 32,
    program_sources: 12,
    source_detail_bytes: 4096,
    needs_bytes: 4096,
    workers: 3,
    engine_slots: 0,
    slots: 2,
    workstreams: 2,
    attempts: 6,
    grants: 2,
    calls: 2,
    call_name_bytes: 64,
    progress_bytes: 64,
    turns: 0,
    grace: Duration::from_secs(10),
    restart_wait: Duration::from_millis(1_200_000),
    facts: 64,
    history: 4,
};

const ENGINE: Token = Token::new(7);
const OWN_POSITION: u32 = 7;

const C1: Token = Token::new(101);
const C2: Token = Token::new(102);
const C3: Token = Token::new(103);
const C4: Token = Token::new(104);

const R1: Token = Token::new(1);
const R2: Token = Token::new(2);
const R3: Token = Token::new(3);
const A1: Token = Token::new(11);
const A2: Token = Token::new(12);
const A3: Token = Token::new(13);
const FAILED: Answer = Answer::Failed { turned: None };

/// The parent's call for a run's attempt: one per attempt in these tests.
const fn to(attempt: Token) -> ReplyTo {
    ReplyTo::new(attempt)
}

fn terminal(raw: u64) -> Box<crate::Terminal> {
    Box::new(crate::Terminal {
        outcome: crate::Outcome::End(jig_domain_contract::ops::End::Parked),
        cumulative: raw,
        read: None,
        refused: Box::new([]),
        saved: None,
        invalid_saved: false,
        unusable_history: false,
        untooled: false,
        part: Some(test_part(raw)),
        bytes: 0,
        stopped: jig_domain_contract::ops::RunStop::empty(),
    })
}

const fn test_part(raw: u64) -> (jig_domain_contract::Connector, Token) {
    (jig_domain_contract::Connector(1), payload(raw))
}

/// A payload of the parent's.
const fn payload(raw: u64) -> Token {
    Token::new(raw.checked_add(1000).unwrap())
}

/// The domain, its environment, and room for one step's output.
struct Harness {
    domain: Domain,
    env: Env<Limits>,
    out: Queue<Request>,
}

impl Harness {
    fn new(limits: Limits) -> Harness {
        Self::with_needs(limits, fixtures::needs())
    }

    fn with_own_worker(limits: Limits, needs: crate::Needs) -> Harness {
        Self::with_versions(limits, 0, needs, Some(OWN_POSITION + 1))
    }

    fn with_needs(limits: Limits, needs: crate::Needs) -> Harness {
        Self::with_versions(limits, 0, needs, None)
    }

    fn with_versions(limits: Limits, versions: u32, needs: crate::Needs, own_worker: Option<u32>) -> Harness {
        let mut h = Self::unrestored(limits, versions, needs.clone(), own_worker);
        assert!(h.step(Event::Needs(needs)).is_empty());
        h
    }

    fn unrestored(limits: Limits, versions: u32, needs: crate::Needs, own_worker: Option<u32>) -> Harness {
        let out = Queue::uncapped();
        let mut domain = Domain::new(&limits, versions, needs, own_worker);
        let mut names = List::with_capacity(limits.configured_workers);
        for index in 0..limits.configured_workers {
            let name = skein_lib::Decimal::of(u64::from(index));
            names
                .push(jig_domain_link::Member {
                    number: index.checked_add(1).expect("fixture worker number"),
                    name: skein_lib::bytes::copy_of(name.as_bytes()),
                    places: limits.slots,
                    withdrawn: false,
                })
                .expect("configured fixture worker count");
        }
        let names = crate::Membership::new(names.into_boxed(), limits.configured_workers, limits.worker_name_bytes)
            .expect("fixture membership");
        domain.configure_workers(names);
        Harness { domain, env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits }, out }
    }

    /// Steps `event`, returning what it emitted, oldest first.
    fn step(&mut self, event: Event) -> Box<[Request]> {
        step(&mut self.domain, &self.env, event, &mut self.out);
        self.drain()
    }

    /// Resumes placement, returning what it emitted.
    fn resume(&mut self) -> Box<[Request]> {
        assert!(self.domain.is_ready(), "placement is ready");
        resume(&mut self.domain, &self.env, true, &mut self.out);
        self.drain()
    }

    /// Resumes placement while it is ready, returning what it emitted.
    fn settle(&mut self) -> Box<[Request]> {
        let mut requests = List::with_capacity(16);
        for _ in 0_u32..8 {
            if !self.domain.is_ready() {
                break;
            }
            for request in self.resume() {
                requests.push(request).unwrap();
            }
        }
        assert!(!self.domain.is_ready(), "placement settles");
        requests.into_boxed()
    }

    /// Moves the clock to `secs` and fires every alarm due, returning what
    /// they emitted.
    fn at(&mut self, secs: u64) -> Box<[Request]> {
        self.env.now = Time::ZERO.saturating_add(Duration::from_secs(secs));
        let mut requests = List::with_capacity(16);
        for _ in 0_u32..8 {
            if !self.domain.is_due(self.env.now) {
                break;
            }
            fire(&mut self.domain, &self.env, &mut self.out);
            for request in self.drain() {
                requests.push(request).unwrap();
            }
        }
        assert!(!self.domain.is_due(self.env.now), "every alarm due fired");
        requests.into_boxed()
    }

    fn drain(&mut self) -> Box<[Request]> {
        let mut requests = List::with_capacity(self.out.len());
        for _ in 0..self.out.len() {
            let request = self.out.pop().unwrap();
            if let Request::Sources { channel, sources, .. } = request {
                assert!(sources.is_empty(), "source-free fixture");
                step(
                    &mut self.domain,
                    &self.env,
                    Event::Logins { channel, logins: Box::new([]) },
                    &mut Queue::uncapped(),
                );
            } else {
                requests.push(request).unwrap();
            }
        }
        // The iteration ends: the reclaim point.
        self.domain.reclaim();
        requests.into_boxed()
    }

    /// A worker says hello on `channel`, with `slots`, holding `workstreams`
    /// and hosting `hosting`.
    fn hello(&mut self, channel: Token, slots: u32, workstreams: &[u64], hosting: &[Hosting]) -> Box<[Request]> {
        let mut keys = List::with_capacity(u32::try_from(workstreams.len()).unwrap());
        for key in workstreams {
            keys.push(*key).unwrap();
        }
        let hello = Hello {
            fresh: false,
            application: Box::new([]),
            reads_usage: true,
            models: false,
            jobs: Box::default(),
            bounds: fixtures::bounds(),
            stop_bound: Duration::from_secs(0),
            slots,
            workstreams: keys.into_boxed(),
            hosting: Box::from(hosting),
        };
        self.step(Event::Hello {
            worker: u32::try_from(channel.raw())
                .expect("fixture channel fits")
                .checked_rem(self.env.limits.configured_workers)
                .expect("nonempty fixture membership"),
            channel,
            hello,
        })
    }

    fn start(&mut self, run: Token, attempt: Token, workstream: u64) -> Box<[Request]> {
        self.step(Event::Start {
            placement: None,
            version: crate::Version { charter: 1, revision: 1 },
            grants: Box::new([]),
            reply_to: to(attempt),
            run,
            attempt,
            workstream,
            kinds: Kinds::Workers,
            assignment: references(),
        })
    }

    fn adopt(&mut self, run: Token, attempt: Token) -> Box<[Request]> {
        self.step(fixtures::adopt(run, attempt, 0))
    }

    /// Starts `run`'s `attempt` and has it placed, on the worker the fleet
    /// chooses; returns that worker's channel.
    fn place(&mut self, run: Token, attempt: Token, workstream: u64) -> Token {
        assert!(self.start(run, attempt, workstream).is_empty(), "a start waits for placement");
        let placed = self.settle();
        let [
            Request::Assign { channel, kind: _, run: assigned, attempt: of, .. },
            Request::Placed { run: told, attempt: told_of },
        ] = &*placed
        else {
            panic!("placed: {placed:?}");
        };
        assert_eq!((*assigned, *of, *told, *told_of), (run, attempt, run, attempt));
        *channel
    }

    /// The fleet keeps a slot until the engine answers.
    fn relay(&mut self, run: Token, attempt: Token, call_name: Token) -> ReplyTo {
        admit_call(&mut self.domain, &self.env.limits, C1, (run, attempt), &call_name.raw().to_be_bytes(), false, true)
            .expect("a call is admitted")
    }

    fn answer(&mut self, channel: Token, run: Token, attempt: Token, answer: Answer, raw: u64) -> Box<[Request]> {
        self.step(Event::Answer { channel, run, attempt, answer, terminal: terminal(raw) })
    }

    /// The parent's answer to an `Answered`: durable, or not wanted.
    fn acknowledge(&mut self, run: Token, attempt: Token) -> Box<[Request]> {
        self.step(Event::Acknowledge { run, attempt })
    }

    /// The parent's cold read is done.
    fn loaded(&mut self) -> Box<[Request]> {
        self.step(Event::Loaded)
    }

    fn facts(&mut self) -> Box<[Fact]> {
        let mut facts = List::with_capacity(64);
        while let Some(fact) = self.domain.pop_fact() {
            facts.push(fact).unwrap();
        }
        facts.into_boxed()
    }
}

fn hosted(run: Token, attempt: Token, phase: Phase) -> Hosting {
    Hosting { run, attempt, phase }
}

fn answered(channel: Token, attempt: Token, run: Token, answer: Answer, raw: u64) -> Request {
    Request::Answered {
        to: to(attempt),
        run,
        attempt,
        answer,
        terminal: terminal(raw),
        worker: Some(u32::try_from(channel.raw()).unwrap().checked_rem(LIMITS.configured_workers).unwrap()),
    }
}

fn ack(channel: Token, run: Token, attempt: Token) -> Request {
    Request::Acknowledge { channel, run, attempt }
}

fn cancel(channel: Token, run: Token, attempt: Token) -> Request {
    Request::Cancel { channel, run, attempt }
}

fn assign(channel: Token, run: Token, attempt: Token) -> Request {
    Request::Assign {
        channel,
        kind: HostKind::Worker,
        run,
        attempt,
        activation: attempt.raw(),
        assignment: references(),
    }
}

fn placed(run: Token, attempt: Token) -> Request {
    Request::Placed { run, attempt }
}

#[test]
fn a_assignment_keeps_its_turn_and_answer_references_through_placement() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 1, &[], &[]);
    let assignment = Assignment { turns: payload(1), answered: payload(2) };
    assert!(
        h.step(Event::Start {
            placement: None,
            version: crate::Version { charter: 1, revision: 1 },
            grants: Box::new([]),
            reply_to: to(A1),
            run: R1,
            attempt: A1,
            workstream: 1,
            kinds: Kinds::Workers,
            assignment,
        })
        .is_empty()
    );
    assert_eq!(
        &*h.settle(),
        &[
            Request::Assign {
                channel: C1,
                kind: HostKind::Worker,
                run: R1,
                attempt: A1,
                activation: A1.raw(),
                assignment
            },
            placed(R1, A1),
        ]
    );
}

#[test]
fn a_message_and_host_call_keep_their_fields_across_the_fleet() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 1, &[], &[]);
    h.place(R1, A1, 1);
    let message = message(Token::new(4));
    assert_eq!(
        &*h.step(Event::Inbound { run: R1, attempt: A1, message: message.clone() }),
        &[Request::Inbound { channel: C1, run: R1, attempt: A1, message }]
    );
    let to = admit_call(&mut h.domain, &LIMITS, C1, (R1, A1), b"call-one", true, true).expect("one call slot");
    assert_eq!(
        answer_call(&mut h.domain, to),
        Some(CallRoute {
            channel: C1,
            run: R1,
            attempt: A1,
            name: Box::from(b"call-one".as_slice()),
            writes: true,
            begun: None
        })
    );
}

fn lost(run: Token, attempt: Token) -> Request {
    Request::Lost { to: to(attempt), run, attempt }
}

fn withdrawn(run: Token, attempt: Token, withdrawal: Withdrawal) -> Request {
    Request::Withdrawn { to: to(attempt), run, attempt, withdrawal }
}

fn listed(run: Token, attempt: Token) -> Request {
    Request::Listed { run, attempt }
}

fn drop(raw: u64) -> Request {
    Request::Drop { part: Some(test_part(raw)) }
}

// Placement.

#[test]
fn a_start_is_placed_on_a_worker_with_a_free_slot() {
    let mut h = Harness::new(LIMITS);
    assert!(h.hello(C1, 2, &[], &[]).is_empty());
    assert!(h.start(R1, A1, 1).is_empty());
    assert_eq!(&*h.resume(), &[assign(C1, R1, A1), placed(R1, A1)]);
    // Ready until a resume finds nothing more to place.
    assert!(h.resume().is_empty());
    assert!(!h.domain.is_ready());
}

#[test]
fn placement_prefers_a_worker_holding_the_workstream_then_the_freest() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 1, &[], &[]);
    h.hello(C2, 1, &[1], &[]);
    h.hello(C3, 2, &[], &[]);
    assert_eq!(h.place(R1, A1, 1), C2);
    // None holds w2: the one with the most free slots.
    assert_eq!(h.place(R2, A2, 2), C3);
    // C3 holds w2 from now on, and still has a slot.
    assert_eq!(h.place(R3, A3, 2), C3);
}

#[test]
fn a_worker_s_workstreams_evict_the_one_used_longest_ago() {
    let mut h = Harness::new(LIMITS);
    // Two keys a worker may hold: w1 and w2, w1 used longest ago.
    h.hello(C1, 2, &[1, 2], &[]);
    h.hello(C2, 2, &[], &[]);
    // w3 goes to the freest, C1 (the first of two equal); it evicts w1.
    assert_eq!(h.place(R1, A1, 3), C1);
    // C1 no longer holds w1, so w1 goes to the freest, C2.
    assert_eq!(h.place(R2, A2, 1), C2);
    // C1 holds w2 still.
    assert_eq!(h.place(R3, A3, 2), C1);
}

#[test]
fn a_start_waits_for_a_worker_then_for_a_slot() {
    let mut h = Harness::new(LIMITS);
    assert!(h.start(R1, A1, 1).is_empty());
    assert!(h.settle().is_empty());
    assert!(h.start(R2, A2, 2).is_empty());
    assert_eq!(&*h.hello(C1, 1, &[], &[]), &[]);
    assert_eq!(&*h.settle(), &[assign(C1, R1, A1), placed(R1, A1)]);
    assert_eq!(h.domain.waiting(), 1);
    assert_eq!(&*h.answer(C1, R1, A1, Answer::Ended, 1), &[answered(C1, A1, R1, Answer::Ended, 1)]);
    // The worker keeps the answer, and its slot, until the parent has it
    // durably.
    assert!(h.settle().is_empty());
    assert_eq!(&*h.acknowledge(R1, A1), &[ack(C1, R1, A1)]);
    assert_eq!(&*h.settle(), &[assign(C1, R2, A2), placed(R2, A2)]);
}

#[test]
fn a_second_workers_hello_takes_the_start_waiting_for_a_slot_and_the_first_keeps_its_run() {
    let mut h = Harness::new(LIMITS);
    assert!(h.hello(C1, 1, &[], &[]).is_empty());
    assert!(h.start(R1, A1, 1).is_empty());
    assert_eq!(&*h.settle(), &[assign(C1, R1, A1), placed(R1, A1)]);
    // The only slot is taken: the second start waits for a worker with room.
    assert!(h.start(R2, A2, 2).is_empty());
    assert!(h.settle().is_empty());
    assert_eq!(h.domain.waiting(), 1);
    assert_eq!(&*h.hello(C2, 1, &[], &[]), &[]);
    assert_eq!(&*h.settle(), &[assign(C2, R2, A2), placed(R2, A2)]);
    assert_eq!(h.domain.waiting(), 0);
    // The first run stays where it was: its answer reaches its own worker.
    assert_eq!(&*h.answer(C1, R1, A1, Answer::Ended, 1), &[answered(C1, A1, R1, Answer::Ended, 1)]);
}

#[test]
fn a_hello_is_turned_away_only_when_there_is_no_room_for_a_worker() {
    let mut h = Harness::new(LIMITS);
    for channel in [C1, C2, C3] {
        h.hello(channel, 2, &[], &[]);
    }
    let [Request::Refuse { channel: C4, .. }] = &*h.hello(C4, 2, &[], &[]) else {
        panic!("hello refused");
    };
    // Its loss is of no worker the fleet knows.
    assert!(h.step(Event::Lost { channel: C4 }).is_empty());
    assert!(h.facts().contains(&Fact::TurnedAway));
    let record = *h.domain.hello_refusals().get(0).unwrap();
    assert_eq!(record.channel, C4);
    assert_eq!(record.slots, 2);
    assert_eq!(record.why, HelloRefusal::Workers { limit: LIMITS.workers });
    assert_eq!(*h.domain.hello_refusals().get(0).unwrap(), record);
}

#[test]
fn a_second_hello_on_a_channel_is_dropped() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 2, &[], &[]);
    assert!(h.hello(C1, 1, &[], &[hosted(R1, A1, Phase::Active)]).is_empty());
    assert_eq!(h.domain.attempts(), 0);
}

#[test]
fn retained_host_and_hello_history_is_bounded_and_independent_of_diagnostics() {
    let mut h = Harness::new(Limits { workers: 1, history: 1, facts: 0, ..LIMITS });
    h.hello(C1, 2, &[], &[]);
    h.env.wall = Wall::from_nanos(8);
    h.hello(C2, 2, &[], &[]);
    assert_eq!(h.domain.hello_refusals().get(0).unwrap().at, Wall::from_nanos(8));
    h.env.wall = Wall::from_nanos(9);
    let [Request::Refuse { channel: C3, .. }] = &*h.step(Event::Hello {
        worker: 0,
        channel: C3,
        hello: Hello {
            fresh: false,
            application: Box::new([]),
            reads_usage: true,
            models: false,
            jobs: Box::default(),
            bounds: fixtures::bounds(),
            stop_bound: LIMITS.grace,
            slots: u32::MAX,
            workstreams: Box::new([]),
            hosting: Box::new([]),
        },
    }) else {
        panic!("hello refused");
    };
    let record = *h.domain.hello_refusals().get(0).unwrap();
    assert_eq!(record.channel, C3);
    assert_eq!(record.at, Wall::from_nanos(9));
    assert_eq!(record.slots, u32::MAX);
    assert_eq!(record.why, HelloRefusal::StopBound { grace: LIMITS.grace });
    assert_eq!(h.domain.hello_history_lost(), 1);
    assert!(h.facts().is_empty());
    assert_eq!(*h.domain.hello_refusals().get(0).unwrap(), record);
    h.step(Event::Lost { channel: C1 });
    h.hello(C2, 2, &[], &[]);
    h.step(Event::Lost { channel: C2 });
    assert_eq!(h.domain.host_history_lost(), 1);
    assert_eq!(h.domain.host_views().len(), 1);
    assert_eq!(h.domain.host_views().get(0).unwrap().channel, C2);
    h.hello(C2, 1, &[], &[]);
    h.step(Event::Lost { channel: C2 });
    assert_eq!(h.domain.host_views().len(), 1);
    assert_eq!(h.domain.host_views().get(0).unwrap().slots, 1);
    assert_eq!(h.domain.host_history_lost(), 1);
    let mut empty = Harness::new(Limits { history: 0, ..LIMITS });
    empty.hello(C1, 2, &[], &[]);
    empty.step(Event::Lost { channel: C1 });
    assert!(empty.domain.host_views().is_empty());
    assert_eq!(empty.domain.host_history_lost(), 1);
}

#[test]
fn listings_beyond_a_worker_s_slots_are_cancelled() {
    let mut h = Harness::new(LIMITS);
    let three = [hosted(R1, A1, Phase::Active), hosted(R2, A2, Phase::Active), hosted(R3, A3, Phase::Answered)];
    assert_eq!(&*h.hello(C1, 5, &[], &three), &[listed(R1, A1), listed(R2, A2)]);
    assert_eq!(h.domain.workers(), 1);
    let four = [
        hosted(Token::new(4), Token::new(14), Phase::Active),
        hosted(Token::new(5), Token::new(15), Phase::Active),
        hosted(Token::new(6), Token::new(16), Phase::Active),
        hosted(Token::new(7), Token::new(17), Phase::Active),
        hosted(Token::new(8), Token::new(18), Phase::Active),
    ];
    // Past twice the slots, dropped, so that a hello emits a bounded few.
    assert_eq!(
        &*h.hello(C2, 2, &[], &four),
        &[
            listed(Token::new(4), Token::new(14)),
            listed(Token::new(5), Token::new(15)),
            cancel(C2, Token::new(6), Token::new(16)),
            cancel(C2, Token::new(7), Token::new(17)),
        ]
    );
}

#[test]
fn listings_beyond_the_room_kept_for_them_are_cancelled() {
    // Room for one claim and two workers of one slot.
    let limits = Limits { attempts: 1, workers: 2, slots: 1, ..LIMITS };
    let mut h = Harness::new(limits);
    h.start(R1, A1, 1);
    h.hello(C1, 1, &[], &[hosted(R2, A2, Phase::Active)]);
    h.hello(C2, 1, &[], &[hosted(R3, A3, Phase::Active)]);
    assert_eq!(h.domain.attempts(), 3);
    // A worker back on a new channel before its old one is lost: the room is
    // taken, so what it lists anew is cancelled, and the worker kept.
    h.step(Event::Lost { channel: C2 });
    let hosting = [hosted(Token::new(4), Token::new(14), Phase::Active)];
    assert_eq!(&*h.hello(C3, 1, &[], &hosting), &[cancel(C3, Token::new(4), Token::new(14))]);
    assert_eq!(h.domain.workers(), 2);
}

#[test]
fn a_busy_refusal_places_the_attempt_again_elsewhere() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 2, &[], &[]);
    h.place(R1, A1, 1);
    // Nothing for the parent but the payload to forget.
    assert_eq!(&*h.answer(C1, R1, A1, Answer::Busy, 1), &[drop(1)]);
    assert!(h.settle().is_empty());
    h.hello(C2, 1, &[], &[]);
    assert_eq!(&*h.settle(), &[assign(C2, R1, A1), placed(R1, A1)]);
    assert!(h.facts().contains(&Fact::Busy));
}

#[test]
fn a_busy_worker_takes_work_again_once_it_frees_a_slot() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 2, &[], &[]);
    h.place(R1, A1, 1);
    h.place(R2, A2, 2);
    h.answer(C1, R2, A2, Answer::Busy, 1);
    // A2 waits: C1 takes nothing while draining.
    assert!(h.settle().is_empty());
    h.answer(C1, R1, A1, Answer::Ended, 2);
    assert!(h.settle().is_empty());
    h.acknowledge(R1, A1);
    assert_eq!(&*h.settle(), &[assign(C1, R2, A2), placed(R2, A2)]);
}

#[test]
fn a_draining_worker_takes_nothing_even_once_it_frees_a_slot() {
    fn worker(h: &mut Harness, channel: Token, job: jig_domain_link::JobBound) {
        h.step(Event::Hello {
            worker: u32::try_from(channel.raw()).expect("fixture channel").checked_rem(64).expect("membership"),
            channel,
            hello: Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                slots: 2,
                stop_bound: Duration::ZERO,
                bounds: fixtures::bounds(),
                jobs: Box::new([job]),
                workstreams: Box::new([]),
                hosting: Box::new([]),
            },
        });
    }
    let mut h = Harness::new(LIMITS);
    let job = jig_domain_link::JobBound {
        kind: jig_domain_link::JobKind(7),
        spec: 4,
        result: 8,
        deadline: Duration::from_secs(3),
    };
    worker(&mut h, C1, job);
    assert_eq!(h.place(R1, A1, 1), C1);
    h.step(Event::Draining { channel: C1 });
    h.start(R2, A2, 2);
    h.step(Event::StartJob { reply_to: to(A3), run: R3, attempt: A3, workstream: 3, job, worker: None, adopt: false });
    h.answer(C1, R1, A1, Answer::Ended, 1);
    h.acknowledge(R1, A1);
    assert_eq!(&*h.settle(), &[Request::Refused { to: to(A3), run: R3, attempt: A3, refusal: Refusal::Recheck }]);
    worker(&mut h, C2, job);
    let retry = Token::new(4);
    h.step(Event::StartJob {
        reply_to: to(retry),
        run: R3,
        attempt: retry,
        workstream: 3,
        job,
        worker: None,
        adopt: false,
    });
    assert_eq!(
        &*h.settle(),
        &[
            assign(C2, R2, A2),
            placed(R2, A2),
            Request::AssignJob { channel: C2, run: R3, attempt: retry },
            placed(R3, retry)
        ]
    );
}

#[test]
fn a_draining_workers_next_channel_is_placed_on() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 1, &[], &[]);
    h.step(Event::Draining { channel: C1 });
    h.start(R1, A1, 1);
    assert!(h.settle().is_empty());
    h.step(Event::Lost { channel: C1 });
    // The same configured worker returns on a new channel; the harness answers its logins.
    let hello = Hello {
        fresh: false,
        application: Box::new([]),
        reads_usage: true,
        models: false,
        slots: 1,
        stop_bound: Duration::ZERO,
        bounds: fixtures::bounds(),
        jobs: Box::new([]),
        workstreams: Box::new([]),
        hosting: Box::new([]),
    };
    h.step(Event::Hello { worker: 37, channel: C2, hello });
    assert_eq!(&*h.settle(), &[assign(C2, R1, A1), placed(R1, A1)]);
}

#[test]
fn a_checked_channel_loss_returns_the_queued_claim_for_recheck() {
    for loss in [Event::Draining { channel: C1 }, Event::Mismatch { channel: C1 }, Event::Lost { channel: C1 }] {
        let mut h = Harness::new(LIMITS);
        h.hello(C1, 1, &[], &[]);
        h.hello(C2, 1, &[], &[]);
        h.step(Event::Start {
            placement: Some(crate::PlacementConstraint { channel: C1, kind: HostKind::Worker }),
            version: crate::Version { charter: 1, revision: 1 },
            grants: Box::new([]),
            reply_to: to(A1),
            run: R1,
            attempt: A1,
            workstream: 1,
            kinds: Kinds::Workers,
            assignment: references(),
        });
        h.step(loss);
        assert_eq!(
            &*h.settle(),
            &[Request::Refused { to: to(A1), run: R1, attempt: A1, refusal: Refusal::Recheck }],
            "another host cannot replace the checked channel"
        );
        assert_eq!(h.domain.waiting(), 0);
    }
}

#[test]
fn a_worker_restricted_probe_ignores_other_hosts_affinity_and_room() {
    let version = crate::Version { charter: 1, revision: 1 };
    for affinity in [false, true] {
        let mut h = Harness::with_own_worker(Limits { engine_slots: 2, ..LIMITS }, fixtures::needs());
        h.hello(ENGINE, 2, &[], &[]);
        h.hello(C1, 2, if affinity { &[1] } else { &[] }, &[]);
        h.hello(C2, 1, &[], &[]);
        let restricted = h.domain.probe(Kinds::Both, 1, version, &[], &[], Some(38));
        assert_eq!(restricted, Some(crate::PlacementConstraint { channel: C2, kind: HostKind::Worker }));
        assert_eq!(h.domain.probe(Kinds::Both, 1, version, &[], &[C2], Some(38)), None);
        assert_eq!(h.domain.probe(Kinds::Engine, 1, version, &[], &[], Some(38)), None);
        h.step(Event::Lost { channel: C2 });
        assert_eq!(h.domain.probe(Kinds::Both, 1, version, &[], &[], Some(38)), None);
        assert!(h.domain.probe(Kinds::Both, 1, version, &[], &[], None).is_some());
        h.step(Event::Hello {
            worker: 38,
            channel: C3,
            hello: Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                slots: 1,
                stop_bound: Duration::ZERO,
                bounds: fixtures::bounds(),
                jobs: Box::new([]),
                workstreams: Box::new([]),
                hosting: Box::new([]),
            },
        });
        assert_eq!(
            h.domain.probe(Kinds::Both, 1, version, &[], &[], Some(38)),
            Some(crate::PlacementConstraint { channel: C3, kind: HostKind::Worker })
        );
    }
}

#[test]
fn a_cancelled_attempt_refused_as_busy_is_withdrawn() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 2, &[], &[]);
    h.place(R1, A1, 1);
    h.step(Event::Cancel { run: R1, attempt: A1 });
    assert_eq!(&*h.answer(C1, R1, A1, Answer::Busy, 1), &[drop(1), withdrawn(R1, A1, Withdrawal::Cancelled)]);
}

#[test]
fn an_invalid_refusal_is_handed_on_and_keeps_no_slot() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 1, &[], &[]);
    h.place(R1, A1, 1);
    assert_eq!(&*h.answer(C1, R1, A1, Answer::Invalid, 1), &[answered(C1, A1, R1, Answer::Invalid, 1)]);
    h.start(R2, A2, 2);
    assert_eq!(&*h.settle(), &[assign(C1, R2, A2), placed(R2, A2)]);
    // The parent's acknowledgement changes nothing.
    assert!(h.acknowledge(R1, A1).is_empty());
}

#[test]
fn starts_are_refused_at_the_entrance() {
    let limits = Limits { attempts: 1, ..LIMITS };
    let mut h = Harness::new(limits);
    let refused = |run, attempt, refusal| Request::Refused { to: to(attempt), run, attempt, refusal };
    assert_eq!(&*h.start(R1, A1, 0), &[refused(R1, A1, Refusal::Workstream)]);
    assert!(h.start(R1, A1, 1).is_empty());
    assert_eq!(&*h.start(R1, A1, 1), &[refused(R1, A1, Refusal::Duplicate)]);
    assert_eq!(&*h.start(R2, A2, 2), &[refused(R2, A2, Refusal::Busy)]);
    assert_eq!(&*h.adopt(R2, A2), &[refused(R2, A2, Refusal::Busy)]);
    assert_eq!(&*h.adopt(R1, A1), &[refused(R1, A1, Refusal::Duplicate)]);
    // A worker's listings take the room kept for them, not the parent's.
    assert_eq!(&*h.hello(C1, 2, &[], &[hosted(R3, A3, Phase::Active)]), &[listed(R3, A3)]);
}

// Answers, acknowledgements and fencing.

#[test]
fn an_answer_is_handed_on_once_and_acknowledged_once_the_parent_has_it() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 2, &[], &[]);
    h.place(R1, A1, 1);
    assert_eq!(&*h.answer(C1, R1, A1, Answer::Parked, 1), &[answered(C1, A1, R1, Answer::Parked, 1)]);
    // Sent again after a hello, before the parent has it durably: dropped,
    // not acknowledged.
    assert_eq!(&*h.answer(C1, R1, A1, Answer::Parked, 2), &[drop(2)]);
    assert_eq!(&*h.acknowledge(R1, A1), &[ack(C1, R1, A1)]);
    // Its acknowledgement lost, it comes again: acknowledged again.
    assert_eq!(&*h.answer(C1, R1, A1, Answer::Parked, 3), &[ack(C1, R1, A1), drop(3)]);
    assert_eq!(h.domain.attempts(), 0);
}

#[test]
fn an_answer_from_a_channel_not_in_contact_is_dropped_unacknowledged() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 2, &[], &[]);
    h.place(R1, A1, 1);
    assert_eq!(&*h.answer(C2, R1, A1, Answer::Ended, 1), &[drop(1)]);
    h.step(Event::Lost { channel: C1 });
    assert_eq!(&*h.answer(C1, R1, A1, Answer::Ended, 2), &[drop(2)]);
    // Still the claim, adrift: the hello brings its answer.
    h.hello(C2, 2, &[], &[hosted(R1, A1, Phase::Answered)]);
    assert_eq!(&*h.answer(C2, R1, A1, Answer::Ended, 3), &[answered(C2, A1, R1, Answer::Ended, 3)]);
}

#[test]
fn an_answer_acknowledged_while_its_worker_is_away_is_acknowledged_once_it_is_back() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 2, &[], &[]);
    h.place(R1, A1, 1);
    h.answer(C1, R1, A1, Answer::Ended, 1);
    h.step(Event::Lost { channel: C1 });
    assert!(h.acknowledge(R1, A1).is_empty());
    assert_eq!(&*h.hello(C2, 2, &[], &[hosted(R1, A1, Phase::Answered)]), &[ack(C2, R1, A1)]);
    // Sent again after the hello, as it was: acknowledged again.
    assert_eq!(&*h.answer(C2, R1, A1, Answer::Ended, 2), &[ack(C2, R1, A1), drop(2)]);
    assert_eq!(h.domain.attempts(), 0);
}

#[test]
fn an_answer_acknowledged_while_its_worker_is_away_is_forgotten_past_the_grace() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 2, &[], &[]);
    h.place(R1, A1, 1);
    h.answer(C1, R1, A1, Answer::Ended, 1);
    h.step(Event::Lost { channel: C1 });
    h.acknowledge(R1, A1);
    assert!(h.at(10).is_empty());
    assert_eq!(h.domain.attempts(), 0);
}

#[test]
fn a_cancelled_attempt_is_fenced_but_its_answer_ends_its_call() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 2, &[], &[]);
    h.place(R1, A1, 1);
    assert_eq!(&*h.step(Event::Cancel { run: R1, attempt: A1 }), &[cancel(C1, R1, A1)]);
    assert!(h.step(Event::Cancel { run: R1, attempt: A1 }).is_empty());
    let event = payload(5);
    assert_eq!(
        &*h.step(Event::Inbound { run: R1, attempt: A1, message: message(event) }),
        &[Request::Undelivered { run: R1, attempt: A1, message: message(event), undelivered: Undelivered::Gone }]
    );
    assert_eq!(
        admit_call(&mut h.domain, &LIMITS, C1, (R1, A1), &7_u64.to_be_bytes(), false, true),
        Err(CallRefused::Unavailable)
    );
    assert_eq!(&*active_report(&mut h, C1), &[]);
    assert_eq!(&*h.answer(C1, R1, A1, FAILED, 8), &[answered(C1, A1, R1, FAILED, 8)]);
    // Answered: a cancel changes nothing.
    assert!(h.step(Event::Cancel { run: R1, attempt: A1 }).is_empty());
    assert_eq!(&*h.acknowledge(R1, A1), &[ack(C1, R1, A1)]);
}

#[test]
fn a_cancel_before_placement_withdraws_the_attempt() {
    let mut h = Harness::new(LIMITS);
    h.start(R1, A1, 1);
    assert_eq!(&*h.step(Event::Cancel { run: R1, attempt: A1 }), &[withdrawn(R1, A1, Withdrawal::Cancelled)]);
    // Its run is gone too.
    assert!(h.step(Event::Cancel { run: R1, attempt: A1 }).is_empty());
    h.hello(C1, 1, &[], &[]);
    assert!(h.settle().is_empty());
    assert_eq!(h.domain.attempts(), 0);
}

#[test]
fn a_newer_attempt_replaces_the_claim_and_waits_for_it_to_be_gone() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 2, &[], &[]);
    h.place(R1, A1, 1);
    assert_eq!(&*h.start(R1, A2, 1), &[cancel(C1, R1, A1), withdrawn(R1, A1, Withdrawal::Replaced)]);
    // Never two attempts of a run on the workers: A2 waits for A1.
    assert!(h.settle().is_empty());
    assert_eq!(
        admit_call(&mut h.domain, &LIMITS, C1, (R1, A1), &7_u64.to_be_bytes(), false, true),
        Err(CallRefused::Unavailable)
    );
    assert_eq!(&*h.answer(C1, R1, A1, Answer::Ended, 2), &[ack(C1, R1, A1), drop(2)]);
    assert_eq!(&*h.settle(), &[assign(C1, R1, A2), placed(R1, A2)]);
}

#[test]
fn a_newer_attempt_replaces_a_waiting_one_at_once() {
    let mut h = Harness::new(LIMITS);
    h.start(R1, A1, 1);
    assert_eq!(&*h.start(R1, A2, 1), &[withdrawn(R1, A1, Withdrawal::Replaced)]);
    h.hello(C1, 2, &[], &[]);
    assert_eq!(&*h.settle(), &[assign(C1, R1, A2), placed(R1, A2)]);
}

#[test]
fn a_waiting_attempt_a_worker_lists_is_not_assigned_again() {
    let mut h = Harness::new(LIMITS);
    h.start(R1, A1, 1);
    assert_eq!(&*h.hello(C1, 2, &[], &[hosted(R1, A1, Phase::Active)]), &[placed(R1, A1)]);
    assert!(h.settle().is_empty());
    assert_eq!(&*h.answer(C1, R1, A1, Answer::Ended, 1), &[answered(C1, A1, R1, Answer::Ended, 1)]);
}

// Relaying.

#[test]
fn a_relayed_call_goes_up_once_and_its_answer_down_once() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 2, &[], &[]);
    h.place(R1, A1, 1);
    let call = Token::new(7);
    let reply_to = h.relay(R1, A1, call);
    assert_eq!(
        answer_call(&mut h.domain, reply_to),
        Some(CallRoute {
            channel: C1,
            run: R1,
            attempt: A1,
            name: Box::from(call.raw().to_be_bytes()),
            writes: false,
            begun: None
        })
    );
    h.domain.reclaim();
    assert_eq!(h.domain.calls(), 0);
}

#[test]
fn a_relayed_answer_for_an_attempt_gone_is_dropped() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 2, &[], &[]);
    h.place(R1, A1, 1);
    let reply_to = h.relay(R1, A1, Token::new(7));
    h.answer(C1, R1, A1, Answer::Ended, 2);
    assert_eq!(answer_call(&mut h.domain, reply_to), None);
}

#[test]
fn a_relayed_call_beyond_the_room_is_busy_at_its_original_address() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 2, &[], &[]);
    h.place(R1, A1, 1);
    for raw in 0..2 {
        let _call: ReplyTo = h.relay(R1, A1, Token::new(raw));
    }
    assert_eq!(
        admit_call(&mut h.domain, &LIMITS, C1, (R1, A1), &9_u64.to_be_bytes(), false, true),
        Err(CallRefused::Busy),
    );
    assert_eq!(h.domain.calls(), 2, "refusal creates no flight");
    unowned_worker_inputs(&mut h, C2);
    let overlong = skein_lib::bytes::zeroed(usize::try_from(LIMITS.call_name_bytes + 1).expect("small call name"));
    assert_eq!(admit_call(&mut h.domain, &LIMITS, C1, (R1, A1), &overlong, false, true), Err(CallRefused::Unavailable));
    assert_eq!(h.domain.calls(), 2);
}

fn unowned_worker_inputs(h: &mut Harness, channel: Token) {
    assert_eq!(
        admit_call(&mut h.domain, &LIMITS, channel, (R1, A1), &8_u64.to_be_bytes(), false, true),
        Err(CallRefused::Unavailable)
    );
    assert_eq!(&*active_report(h, channel), &[]);
    assert!(h.step(Event::Unauthorized { channel, run: R1, attempt: A1, account: 7, generation: 4 }).is_empty());
    assert!(
        h.step(Event::Limited { channel, run: R1, attempt: A1, account: 7, reset: Some(Duration::from_secs(5)) })
            .is_empty()
    );
    assert!(h.step(account_refused(channel)).is_empty());
}

fn account_refused(channel: Token) -> Event {
    Event::AccountRefused {
        channel,
        run: R1,
        attempt: A1,
        account: 7,
        code: Box::from(&b"forbidden"[..]),
        reason: Box::from(&b"suspended"[..]),
    }
}

fn owned_worker_notices(h: &mut Harness, channel: Token) {
    assert_eq!(&*active_report(h, channel), &[Request::Observed { run: R1, attempt: A1 }]);
    assert_eq!(
        &*h.step(Event::Unauthorized { channel, run: R1, attempt: A1, account: 7, generation: 4 }),
        &[Request::Unauthorized { run: R1, attempt: A1, account: 7, generation: 4 }]
    );
    assert_eq!(
        &*h.step(Event::Limited { channel, run: R1, attempt: A1, account: 7, reset: Some(Duration::from_secs(5)) }),
        &[Request::Limited { run: R1, attempt: A1, account: 7, reset: Some(Duration::from_secs(5)) }]
    );
    assert_eq!(
        &*h.step(Event::Limited { channel, run: R1, attempt: A1, account: 7, reset: None }),
        &[Request::Limited { run: R1, attempt: A1, account: 7, reset: None }]
    );
    assert_eq!(
        &*h.step(account_refused(channel)),
        &[Request::AccountRefused {
            run: R1,
            attempt: A1,
            account: 7,
            code: Box::from(&b"forbidden"[..]),
            reason: Box::from(&b"suspended"[..]),
        }]
    );
}

#[test]
fn worker_inputs_require_the_current_host_but_accepted_calls_survive_its_channel() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 2, &[], &[]);
    assert_eq!(h.place(R1, A1, 1), C1);
    h.hello(C2, 2, &[], &[]);
    unowned_worker_inputs(&mut h, C2);
    owned_worker_notices(&mut h, C1);
    let call = Token::new(7);
    let in_flight = h.relay(R1, A1, call);
    h.step(Event::Lost { channel: C1 });
    unowned_worker_inputs(&mut h, C1);
    unowned_worker_inputs(&mut h, C2);
    h.hello(C3, 2, &[], &[hosted(R1, A1, Phase::Active)]);
    unowned_worker_inputs(&mut h, C1);
    unowned_worker_inputs(&mut h, C2);
    owned_worker_notices(&mut h, C3);
    assert_eq!(
        answer_call(&mut h.domain, in_flight),
        Some(CallRoute {
            channel: C3,
            run: R1,
            attempt: A1,
            name: Box::from(call.raw().to_be_bytes()),
            writes: false,
            begun: None
        })
    );
    let to = admit_call(&mut h.domain, &LIMITS, C3, (R1, A1), &8_u64.to_be_bytes(), false, true)
        .expect("the current host's call is relayed");
    assert_eq!(
        answer_call(&mut h.domain, to),
        Some(CallRoute {
            channel: C3,
            run: R1,
            attempt: A1,
            name: Box::from(8_u64.to_be_bytes()),
            writes: false,
            begun: None
        })
    );
}

#[test]
fn inbound_events_and_facts_pass_while_the_claim_is_live() {
    let mut h = Harness::new(LIMITS);
    let event = payload(1);
    h.start(R1, A1, 1);
    assert_eq!(
        &*h.step(Event::Inbound { run: R1, attempt: A1, message: message(event) }),
        &[Request::Undelivered { run: R1, attempt: A1, message: message(event), undelivered: Undelivered::Unplaced }]
    );
    h.hello(C1, 2, &[], &[]);
    h.settle();
    assert_eq!(
        &*h.step(Event::Inbound { run: R1, attempt: A1, message: message(event) }),
        &[Request::Inbound { channel: C1, run: R1, attempt: A1, message: message(event) }]
    );
    assert_eq!(&*active_report(&mut h, C1), &[Request::Observed { run: R1, attempt: A1 }]);
    h.step(Event::Lost { channel: C1 });
    assert_eq!(
        &*h.step(Event::Inbound { run: R1, attempt: A1, message: message(event) }),
        &[Request::Undelivered { run: R1, attempt: A1, message: message(event), undelivered: Undelivered::Adrift }]
    );
    assert_eq!(
        &*h.step(Event::Inbound { run: R2, attempt: A2, message: message(event) }),
        &[Request::Undelivered { run: R2, attempt: A2, message: message(event), undelivered: Undelivered::Gone }]
    );
}

// Losing contact.

#[test]
fn a_lost_worker_s_runs_are_kept_for_the_grace_then_presumed_lost() {
    let mut h = Harness::new(LIMITS);
    h.loaded();
    h.hello(C1, 2, &[], &[]);
    h.place(R1, A1, 1);
    h.place(R2, A2, 2);
    h.step(Event::Cancel { run: R2, attempt: A2 });
    h.at(5);
    assert!(h.step(Event::Lost { channel: C1 }).is_empty());
    let host = *h.domain.host_views().get(0).unwrap();
    assert_eq!(host.channel, C1);
    assert!(!host.connected);
    assert_eq!((host.slots, host.used), (2, 2));
    assert_eq!(host.grace_until, Some(Time::ZERO.saturating_add(Duration::from_secs(15))));
    assert!(h.at(14).is_empty());
    assert_eq!(&*h.at(15), &[lost(R1, A1), lost(R2, A2)]);
    assert_eq!(h.domain.host_views().get(0).unwrap().used, 0);
    // Back past the grace: an attempt listed then is a stray, which the
    // parent hears of.
    assert_eq!(&*h.hello(C2, 2, &[], &[hosted(R1, A1, Phase::Active)]), &[listed(R1, A1)]);
}

#[test]
fn a_worker_back_within_the_grace_keeps_what_is_claimed_and_cancels_the_rest() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 2, &[], &[]);
    h.place(R1, A1, 1);
    h.place(R2, A2, 2);
    h.step(Event::Lost { channel: C1 });
    // Cancelled while adrift: the cancel goes once a hello lists it.
    assert!(h.step(Event::Cancel { run: R2, attempt: A2 }).is_empty());
    let hosting = [hosted(R1, A1, Phase::Waiting), hosted(R2, A2, Phase::Active)];
    assert_eq!(&*h.hello(C2, 2, &[], &hosting), &[cancel(C2, R2, A2)]);
    assert!(h.at(20).is_empty());
    let event = payload(1);
    assert_eq!(
        &*h.step(Event::Inbound { run: R1, attempt: A1, message: message(event) }),
        &[Request::Inbound { channel: C2, run: R1, attempt: A1, message: message(event) }]
    );
    assert_eq!(&*h.answer(C2, R2, A2, FAILED, 2), &[answered(C2, A2, R2, FAILED, 2)]);
}

#[test]
fn an_answer_held_while_the_channel_was_down_follows_the_hello() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 1, &[], &[]);
    h.place(R1, A1, 1);
    h.step(Event::Cancel { run: R1, attempt: A1 });
    h.step(Event::Lost { channel: C1 });
    // Answered: no cancel again.
    assert!(h.hello(C2, 1, &[], &[hosted(R1, A1, Phase::Answered)]).is_empty());
    h.start(R2, A2, 2);
    // Its answer keeps the slot until the parent has it durably.
    assert!(h.settle().is_empty());
    assert_eq!(&*h.answer(C2, R1, A1, FAILED, 1), &[answered(C2, A1, R1, FAILED, 1)]);
    assert!(h.settle().is_empty());
    assert_eq!(&*h.acknowledge(R1, A1), &[ack(C2, R1, A1)]);
    assert_eq!(&*h.settle(), &[assign(C2, R2, A2), placed(R2, A2)]);
}

#[test]
fn a_handed_answer_listed_again_keeps_its_slot_on_the_new_channel() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 1, &[], &[]);
    h.place(R1, A1, 1);
    h.answer(C1, R1, A1, Answer::Ended, 1);
    h.step(Event::Lost { channel: C1 });
    assert!(h.hello(C2, 1, &[], &[hosted(R1, A1, Phase::Answered)]).is_empty());
    assert_eq!(&*h.answer(C2, R1, A1, Answer::Ended, 2), &[drop(2)]);
    h.start(R2, A2, 2);
    assert!(h.settle().is_empty());
    assert_eq!(&*h.acknowledge(R1, A1), &[ack(C2, R1, A1)]);
    assert_eq!(&*h.settle(), &[assign(C2, R2, A2), placed(R2, A2)]);
}

#[test]
fn a_fenced_attempt_listed_again_is_cancelled_again() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 2, &[], &[]);
    h.place(R1, A1, 1);
    h.step(Event::Lost { channel: C1 });
    assert_eq!(&*h.start(R1, A2, 1), &[withdrawn(R1, A1, Withdrawal::Replaced)]);
    assert_eq!(&*h.hello(C2, 2, &[], &[hosted(R1, A1, Phase::Active)]), &[cancel(C2, R1, A1)]);
    // A2 waits for A1, wherever it is.
    assert!(h.settle().is_empty());
    assert_eq!(&*h.answer(C2, R1, A1, FAILED, 1), &[ack(C2, R1, A1), drop(1)]);
    assert_eq!(&*h.settle(), &[assign(C2, R1, A2), placed(R1, A2)]);
}

#[test]
fn a_fenced_attempt_adrift_holds_its_run_back_until_the_grace_passes() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 1, &[], &[]);
    h.place(R1, A1, 1);
    h.step(Event::Lost { channel: C1 });
    h.start(R1, A2, 1);
    h.hello(C2, 1, &[], &[]);
    assert!(h.settle().is_empty());
    assert!(h.at(10).is_empty());
    assert_eq!(&*h.settle(), &[assign(C2, R1, A2), placed(R1, A2)]);
}

#[test]
fn an_attempt_listed_for_a_run_claimed_otherwise_is_fenced_at_once() {
    let mut h = Harness::new(LIMITS);
    h.start(R1, A2, 1);
    assert_eq!(&*h.hello(C1, 2, &[], &[hosted(R1, A1, Phase::Active)]), &[cancel(C1, R1, A1)]);
    assert!(h.settle().is_empty());
    assert_eq!(&*h.answer(C1, R1, A1, FAILED, 1), &[ack(C1, R1, A1), drop(1)]);
    assert_eq!(&*h.settle(), &[assign(C1, R1, A2), placed(R1, A2)]);
}

#[test]
fn a_fresh_process_suspends_only_its_unlisted_adrift_claims() {
    for fresh in [false, true] {
        let mut h = Harness::new(LIMITS);
        let hello = || Hello {
            fresh: false,
            application: Box::new([]),
            reads_usage: true,
            models: false,
            slots: 2,
            stop_bound: Duration::ZERO,
            bounds: fixtures::bounds(),
            jobs: Box::new([]),
            workstreams: Box::new([]),
            hosting: Box::new([]),
        };
        h.step(Event::Hello { channel: C1, worker: 1, hello: hello() });
        h.place(R1, A1, 1);
        h.place(R2, A2, 2);
        h.step(Event::Lost { channel: C1 });
        assert!(h.at(1).is_empty());
        let mut report = hello();
        report.fresh = fresh;
        report.hosting = Box::new([hosted(R1, A1, Phase::Active)]);
        let out = h.step(Event::Hello { channel: C2, worker: 1, hello: report });
        if fresh {
            assert_eq!(&*out, &[Request::Suspended { to: to(A2), run: R2, attempt: A2, worker: 1 }]);
            assert!(h.at(10).is_empty(), "suspension removed the grace alarm");
        } else {
            assert!(out.is_empty());
            assert!(h.at(9).is_empty());
            assert_eq!(&*h.at(10), &[lost(R2, A2)]);
        }
        assert_eq!(
            &*h.step(Event::Inbound { run: R1, attempt: A1, message: message(payload(1)) }),
            &[Request::Inbound { channel: C2, run: R1, attempt: A1, message: message(payload(1)) }],
        );
    }
}

#[test]
fn a_fresh_process_suspends_restored_claims_even_under_a_restart_hold() {
    for fresh in [false, true] {
        let mut h = Harness::new(LIMITS);
        h.step(Event::Restarting { wait: Duration::from_secs(20) });
        let mut adoption = fixtures::adopt(R1, A1, 0);
        let Event::Adopt { worker, .. } = &mut adoption else { panic!("adoption") };
        *worker = Some(1);
        h.step(adoption);
        h.step(Event::Cross { reply_to: to(A2), run: R2, attempt: A2, worker: Some(1), worked: true });
        h.step(Event::StartJob {
            reply_to: to(A3),
            run: R3,
            attempt: A3,
            workstream: 3,
            job: jig_domain_link::JobBound {
                kind: jig_domain_link::JobKind(1),
                spec: 8,
                result: 8,
                deadline: Duration::from_secs(1),
            },
            worker: None,
            adopt: true,
        });
        h.step(Event::Loaded);
        let report = Hello {
            fresh,
            application: Box::new([]),
            reads_usage: true,
            models: false,
            slots: 2,
            stop_bound: Duration::ZERO,
            bounds: fixtures::bounds(),
            jobs: Box::new([]),
            workstreams: Box::new([]),
            hosting: Box::new([]),
        };
        let out = h.step(Event::Hello { channel: C2, worker: 1, hello: report });
        if fresh {
            assert_eq!(
                &*out,
                &[
                    Request::Suspended { to: to(A1), run: R1, attempt: A1, worker: 1 },
                    Request::Suspended { to: to(A2), run: R2, attempt: A2, worker: 1 },
                ]
            );
            // Only the restored job, with no proof of a worker, keeps its hold.
            assert_eq!(&*h.at(30), &[lost(R3, A3), Request::Discharged]);
        } else {
            assert!(out.is_empty());
            assert!(h.at(29).is_empty());
            assert_eq!(&*h.at(30), &[lost(R1, A1), lost(R2, A2), lost(R3, A3), Request::Discharged]);
        }
        assert_eq!(h.domain.attempts(), 0);
    }
}

// Restarts.

#[test]
fn an_adopted_claim_no_worker_lists_within_the_grace_is_lost() {
    let mut h = Harness::new(LIMITS);
    assert!(h.adopt(R1, A1).is_empty());
    let event = payload(1);
    assert_eq!(
        &*h.step(Event::Inbound { run: R1, attempt: A1, message: message(event) }),
        &[Request::Undelivered { run: R1, attempt: A1, message: message(event), undelivered: Undelivered::Adrift }]
    );
    assert!(h.at(9).is_empty());
    assert_eq!(&*h.at(10), &[lost(R1, A1)]);
}

#[test]
fn an_adopted_claim_a_worker_lists_is_placed() {
    let mut h = Harness::new(LIMITS);
    h.adopt(R1, A1);
    assert_eq!(&*h.hello(C1, 2, &[], &[hosted(R1, A1, Phase::Active)]), &[placed(R1, A1)]);
    assert!(h.at(30).is_empty());
    assert_eq!(&*h.answer(C1, R1, A1, Answer::Ended, 1), &[answered(C1, A1, R1, Answer::Ended, 1)]);
}

#[test]
fn strays_wait_for_the_load_then_for_the_grace() {
    let mut h = Harness::new(LIMITS);
    assert_eq!(&*h.hello(C1, 2, &[], &[hosted(R1, A1, Phase::Active)]), &[listed(R1, A1)]);
    // The parent still reads its claims: the stray waits.
    assert!(h.at(100).is_empty());
    assert!(h.loaded().is_empty());
    assert!(h.at(109).is_empty());
    assert_eq!(&*h.at(110), &[cancel(C1, R1, A1)]);
    // Listed after the load: the grace from its listing.
    assert_eq!(&*h.hello(C2, 2, &[], &[hosted(R2, A2, Phase::Active)]), &[listed(R2, A2)]);
    assert_eq!(&*h.at(120), &[cancel(C2, R2, A2)]);
}

#[test]
fn a_stray_adopted_within_the_grace_is_the_claim() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 2, &[], &[hosted(R1, A1, Phase::Active)]);
    h.loaded();
    h.at(5);
    assert_eq!(&*h.adopt(R1, A1), &[placed(R1, A1)]);
    assert!(h.at(30).is_empty());
    assert_eq!(&*h.answer(C1, R1, A1, Answer::Ended, 1), &[answered(C1, A1, R1, Answer::Ended, 1)]);
}

#[test]
fn a_stray_s_answer_is_kept_unacknowledged_for_its_adoption() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 2, &[], &[hosted(R1, A1, Phase::Answered), hosted(R2, A2, Phase::Answered)]);
    assert!(h.answer(C1, R1, A1, Answer::Ended, 1).is_empty());
    assert_eq!(&*h.answer(C1, R1, A1, Answer::Ended, 2), &[drop(2)]);
    assert!(h.answer(C1, R2, A2, Answer::Parked, 3).is_empty());
    h.loaded();
    assert_eq!(&*h.adopt(R1, A1), &[answered(C1, A1, R1, Answer::Ended, 1)]);
    assert_eq!(&*h.acknowledge(R1, A1), &[ack(C1, R1, A1)]);
    // Not adopted in time: forgotten, by the parent and by its worker.
    assert_eq!(&*h.at(10), &[drop(3), ack(C1, R2, A2)]);
    assert_eq!(h.domain.attempts(), 0);
}

#[test]
fn a_kept_answer_listed_again_keeps_its_slot() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 1, &[], &[hosted(R1, A1, Phase::Answered)]);
    h.answer(C1, R1, A1, Answer::Ended, 1);
    h.step(Event::Lost { channel: C1 });
    assert!(h.hello(C2, 1, &[], &[hosted(R1, A1, Phase::Answered)]).is_empty());
    assert_eq!(&*h.answer(C2, R1, A1, Answer::Ended, 2), &[drop(2)]);
    // The worker keeps the answer, so its one slot is taken.
    h.start(R2, A2, 2);
    assert!(h.settle().is_empty());
    assert_eq!(&*h.adopt(R1, A1), &[answered(C1, A1, R1, Answer::Ended, 1)]);
    assert_eq!(&*h.acknowledge(R1, A1), &[ack(C2, R1, A1)]);
    assert_eq!(&*h.settle(), &[assign(C2, R2, A2), placed(R2, A2)]);
}

#[test]
fn a_kept_answer_forgotten_while_its_worker_is_away_is_acknowledged_once_it_is_back() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 1, &[], &[hosted(R1, A1, Phase::Answered)]);
    h.answer(C1, R1, A1, Answer::Ended, 1);
    h.loaded();
    h.at(5);
    h.step(Event::Lost { channel: C1 });
    assert_eq!(&*h.at(10), &[drop(1)]);
    assert!(h.hello(C2, 1, &[], &[hosted(R1, A1, Phase::Answered)]).is_empty());
    assert_eq!(&*h.answer(C2, R1, A1, Answer::Ended, 2), &[ack(C2, R1, A1), drop(2)]);
}

#[test]
fn a_run_no_claim_adopts_is_cancelled_after_the_grace() {
    let mut h = Harness::new(LIMITS);
    h.loaded();
    h.hello(C1, 2, &[], &[hosted(R1, A1, Phase::Active)]);
    assert_eq!(&*h.at(10), &[cancel(C1, R1, A1)]);
    // Adopted too late: lost, as far as the parent can tell.
    assert_eq!(&*h.adopt(R1, A1), &[lost(R1, A1)]);
    h.start(R1, A2, 1);
    assert!(h.settle().is_empty());
    assert_eq!(&*h.answer(C1, R1, A1, FAILED, 1), &[ack(C1, R1, A1), drop(1)]);
    assert_eq!(&*h.settle(), &[assign(C1, R1, A2), placed(R1, A2)]);
}

#[test]
fn a_stray_whose_channel_is_lost_is_fenced_at_its_deadline_and_gone_past_the_grace() {
    let mut h = Harness::new(LIMITS);
    h.loaded();
    h.hello(C1, 2, &[], &[hosted(R1, A1, Phase::Active)]);
    h.at(4);
    h.step(Event::Lost { channel: C1 });
    assert!(h.at(10).is_empty());
    assert!(h.facts().contains(&Fact::Fenced));
    h.start(R1, A2, 1);
    h.hello(C2, 2, &[], &[]);
    assert!(h.settle().is_empty());
    assert!(h.at(14).is_empty());
    assert_eq!(&*h.settle(), &[assign(C2, R1, A2), placed(R1, A2)]);
}

#[test]
fn a_stray_or_a_kept_answer_can_be_cancelled() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 2, &[], &[hosted(R1, A1, Phase::Active), hosted(R2, A2, Phase::Answered)]);
    assert_eq!(&*h.step(Event::Cancel { run: R1, attempt: A1 }), &[cancel(C1, R1, A1)]);
    h.answer(C1, R2, A2, Answer::Ended, 1);
    assert_eq!(&*h.step(Event::Cancel { run: R2, attempt: A2 }), &[drop(1), ack(C1, R2, A2)]);
}

#[test]
fn an_adoption_replaces_the_parent_s_own_claim() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 2, &[], &[]);
    h.place(R1, A1, 1);
    assert_eq!(&*h.adopt(R1, A2), &[cancel(C1, R1, A1), withdrawn(R1, A1, Withdrawal::Replaced)]);
    assert_eq!(&*h.at(10), &[lost(R1, A2)]);
}

#[test]
fn an_adopted_claim_cancelled_is_cancelled_once_found() {
    let mut h = Harness::new(LIMITS);
    h.adopt(R1, A1);
    assert!(h.step(Event::Cancel { run: R1, attempt: A1 }).is_empty());
    assert_eq!(&*h.hello(C1, 2, &[], &[hosted(R1, A1, Phase::Active)]), &[cancel(C1, R1, A1)]);
    assert_eq!(&*h.answer(C1, R1, A1, FAILED, 1), &[answered(C1, A1, R1, FAILED, 1)]);
}

// Facts and memory.

#[test]
fn facts_beyond_the_room_are_dropped_and_counted() {
    let limits = Limits { facts: 1, ..LIMITS };
    let mut h = Harness::new(limits);
    h.hello(C1, 2, &[], &[]);
    h.place(R1, A1, 1);
    assert_eq!(h.domain.facts_lost(), 1);
    assert_eq!(&*h.facts(), &[Fact::Hello { listed: 0 }]);
}

#[test]
fn source_and_worker_counts_need_no_output_headroom() {
    for limits in [Limits { configured_workers: u32::MAX, ..LIMITS }, Limits { program_sources: u32::MAX, ..LIMITS }] {
        assert!(valid(&limits, 0));
    }
}

fn turns() -> Harness {
    let mut h = Harness::new(Limits { turns: 2, ..LIMITS });
    h.hello(C1, 2, &[], &[]);
    h.place(R1, A1, 1);
    h
}

fn turn_value(turn: u32, body: u64) -> jig_domain_link::Turn {
    jig_domain_link::Turn {
        turn,
        spent: u64::from(turn),
        read: None,
        opens_window: false,
        refused: Box::new([]),
        body: Box::from(body.to_be_bytes()),
    }
}

fn part_value(number: u32, body: u64) -> jig_domain_link::Part {
    jig_domain_link::Part {
        number,
        turn: 1,
        thread: 0,
        call: 0,
        kind: jig_domain_link::PartKind::Answer,
        body: Box::from(body.to_be_bytes()),
    }
}

fn turn(h: &mut Harness, channel: Token, nth: u32, raw: u64) -> Box<[Request]> {
    h.step(Event::Turn { channel, run: R1, attempt: A1, turn: turn_value(nth, raw) })
}

fn kept(h: &mut Harness, nth: u32) -> Box<[Request]> {
    h.step(Event::TurnKept { run: R1, attempt: A1, turn: nth })
}

fn turn_ack(channel: Token, nth: u32) -> Request {
    Request::AcknowledgeTurn { channel, run: R1, attempt: A1, turn: nth }
}

#[test]
fn parts_dedupe_only_after_commitment_and_restore_their_own_prefix() {
    let mut h = turns();
    let part = |body| Event::Part { channel: C1, run: R1, attempt: A1, part: part_value(1, body) };
    assert_eq!(&*h.step(part(1)), &[Request::Parted { run: R1, attempt: A1, part: part_value(1, 1) }]);
    assert_eq!(&*h.step(part(2)), &[]);
    let ack = Request::AcknowledgePart { channel: C1, run: R1, attempt: A1, part: 1 };
    assert_eq!(&*h.step(Event::PartKept { run: R1, attempt: A1, part: 1 }), &[ack]);
    assert_eq!(&*h.step(part(3)), &[Request::AcknowledgePart { channel: C1, run: R1, attempt: A1, part: 1 }]);
    assert_eq!(
        &*turn(&mut h, C1, 1, 4),
        &[Request::Turned { run: R1, attempt: A1, turn: turn_value(1, 4) }],
        "part prefix is not a turn prefix"
    );
    let mut h = Harness::new(LIMITS);
    let mut adoption = fixtures::adopt(R1, A1, 0);
    if let Event::Adopt { kept_part, .. } = &mut adoption {
        *kept_part = 7;
    } else {
        panic!("adoption fixture")
    }
    h.step(adoption);
    h.hello(C1, 2, &[], &[hosted(R1, A1, Phase::Active)]);
    assert_eq!(
        &*h.step(Event::Part { channel: C1, run: R1, attempt: A1, part: part_value(7, 5) }),
        &[Request::AcknowledgePart { channel: C1, run: R1, attempt: A1, part: 7 }]
    );
}

#[test]
fn a_turn_is_handed_once_and_acknowledged_only_after_commitment() {
    let mut h = turns();
    assert_eq!(&*turn(&mut h, C1, 1, 1), &[Request::Turned { run: R1, attempt: A1, turn: turn_value(1, 1) }]);
    assert_eq!(&*turn(&mut h, C1, 1, 2), &[]);
    assert_eq!(&*kept(&mut h, 1), &[turn_ack(C1, 1)]);
    assert_eq!(&*turn(&mut h, C1, 1, 3), &[turn_ack(C1, 1)]);
}

#[test]
fn turn_inputs_require_the_current_hosting_channel() {
    let mut h = turns();
    h.hello(C2, 2, &[], &[]);
    assert_eq!(&*turn(&mut h, C2, 1, 1), &[]);
    h.step(Event::Lost { channel: C1 });
    assert_eq!(&*turn(&mut h, C1, 1, 2), &[]);
    assert_eq!(&*turn(&mut h, C2, 1, 3), &[]);
    h.hello(C3, 2, &[], &[hosted(R1, A1, Phase::Active)]);
    assert_eq!(&*turn(&mut h, C2, 1, 4), &[]);
    assert_eq!(&*turn(&mut h, C3, 1, 5), &[Request::Turned { run: R1, attempt: A1, turn: turn_value(1, 5) }]);
}

#[test]
fn turns_committed_out_of_contact_are_acknowledged_on_replay() {
    let mut h = turns();
    turn(&mut h, C1, 1, 1);
    h.step(Event::Lost { channel: C1 });
    assert!(kept(&mut h, 1).is_empty());
    h.hello(C2, 2, &[], &[hosted(R1, A1, Phase::Active)]);
    assert_eq!(&*turn(&mut h, C2, 1, 2), &[turn_ack(C2, 1)]);
}

#[test]
fn turns_from_fenced_attempts_are_acknowledged_without_freeing_the_host() {
    let mut h = turns();
    h.step(Event::Cancel { run: R1, attempt: A1 });
    assert_eq!(&*turn(&mut h, C1, 1, 1), &[turn_ack(C1, 1)]);
    assert_eq!(h.domain.attempts(), 1, "turns do not end the attempt");
    h.answer(C1, R1, A1, Answer::Ended, 2);
    h.acknowledge(R1, A1);
    assert_eq!(&*turn(&mut h, C1, 1, 3), &[turn_ack(C1, 1)]);
}

#[test]
fn capacity_and_parent_busy_both_release_turns_for_retry() {
    let mut h = turns();
    turn(&mut h, C1, 1, 1);
    turn(&mut h, C1, 2, 2);
    assert_eq!(&*turn(&mut h, C1, 3, 3), &[Request::TurnBusy { channel: C1, run: R1, attempt: A1, turn: 3 }]);
    assert_eq!(
        &*h.step(Event::TurnBusy { run: R1, attempt: A1, turn: 1 }),
        &[Request::TurnBusy { channel: C1, run: R1, attempt: A1, turn: 1 }]
    );
    assert_eq!(&*turn(&mut h, C1, 1, 4), &[Request::Turned { run: R1, attempt: A1, turn: turn_value(1, 4) }]);
    kept(&mut h, 1);
    assert!(h.step(Event::TurnBusy { run: R1, attempt: A1, turn: 1 }).is_empty());
    assert_eq!(&*turn(&mut h, C1, 1, 5), &[turn_ack(C1, 1)]);
}

#[test]
fn adoption_restores_the_prefix_before_releasing_stray_turns() {
    let mut h = Harness::new(Limits { turns: 2, ..LIMITS });
    h.hello(C1, 2, &[], &[hosted(R1, A1, Phase::Active)]);
    assert!(turn(&mut h, C1, 1, 1).is_empty());
    assert!(turn(&mut h, C1, 2, 2).is_empty());
    assert_eq!(&*turn(&mut h, C1, 2, 3), &[]);
    h.step(fixtures::adopt(R1, A1, 1));
    assert_eq!(&*h.settle(), &[turn_ack(C1, 1), Request::Turned { run: R1, attempt: A1, turn: turn_value(2, 2) }]);
    assert_eq!(&*kept(&mut h, 2), &[turn_ack(C1, 2)]);
}

#[test]
fn a_turn_sent_again_after_a_restart_is_acknowledged_again_and_dropped() {
    let mut h = Harness::new(Limits { turns: 2, ..LIMITS });
    h.step(fixtures::adopt(R1, A1, 7));
    h.hello(C1, 2, &[], &[hosted(R1, A1, Phase::Active)]);
    assert_eq!(&*turn(&mut h, C1, 7, 1), &[turn_ack(C1, 7)]);
    assert_eq!(&*turn(&mut h, C1, 8, 2), &[Request::Turned { run: R1, attempt: A1, turn: turn_value(8, 2) }]);
}

#[test]
fn stray_turn_bodies_are_released_when_the_claim_is_fenced_or_lost() {
    let mut h = Harness::new(Limits { turns: 2, ..LIMITS });
    h.hello(C1, 2, &[], &[hosted(R1, A1, Phase::Active)]);
    turn(&mut h, C1, 1, 1);
    h.loaded();
    h.at(10);
    assert_eq!(&*h.settle(), &[turn_ack(C1, 1)]);
    assert!(h.domain.turns.is_empty());
    assert_eq!(h.domain.transcript_bytes(), 0);
}

#[test]
fn declared_stop_bounds_must_be_strictly_below_the_engine_grace() {
    for (stop_bound, accepted) in [
        (Duration::from_secs(0), true),
        (Duration::from_secs(9), true),
        (Duration::from_secs(10), false),
        (Duration::from_secs(11), false),
    ] {
        let mut h = Harness::new(LIMITS);
        let hello = Hello {
            fresh: false,
            application: Box::new([]),
            reads_usage: true,
            models: false,
            jobs: Box::default(),
            bounds: fixtures::bounds(),
            stop_bound,
            slots: 2,
            workstreams: Box::default(),
            hosting: Box::default(),
        };
        let out = h.step(Event::Hello { worker: 0, channel: C1, hello });
        if accepted {
            assert!(out.is_empty());
            assert_eq!(h.domain.workers(), 1);
        } else {
            let [Request::Refuse { channel: C1, .. }] = &*out else {
                panic!("hello refused");
            };
            assert_eq!(h.domain.workers(), 0);
        }
    }
}

fn references() -> Assignment {
    Assignment { turns: payload(0), answered: payload(0) }
}
fn message(name: Token) -> Message {
    Message {
        number: name.raw(),
        from: jig_domain_contract::ops::Party::Task(5),
        kind: jig_domain_contract::ops::MessageKind::Words,
        forced: false,
        words: Box::from(name.raw().to_be_bytes()),
        at: Wall::EPOCH,
        hits: 1,
        eligible: true,
        each: false,
        passed: None,
    }
}
mod progress;

mod fixtures;

fn active_report(h: &mut Harness, channel: Token) -> Box<[Request]> {
    h.step(Event::Observe { channel, run: R1, attempt: A1, report: crate::Report::Activity(crate::Activity::Active) })
}

#[test]
fn free_kind_follows_the_placement_rule() {
    let mut limits = LIMITS;
    limits.engine_slots = 1;
    let mut h = Harness::with_own_worker(limits, fixtures::needs());
    assert!(h.domain.host_views().is_empty());
    h.hello(ENGINE, 1, &[], &[]);
    assert_eq!(h.domain.free_kind(Kinds::Both, 7, crate::Version { charter: 1, revision: 1 }), Some(HostKind::Engine));
    assert_eq!(h.domain.free_kind(Kinds::Workers, 7, crate::Version { charter: 1, revision: 1 }), None);
    h.hello(C1, 2, &[], &[]);
    assert_eq!(h.domain.free_kind(Kinds::Both, 7, crate::Version { charter: 1, revision: 1 }), Some(HostKind::Worker));
    h.place(R1, A1, 8);
    assert_eq!(h.domain.free_kind(Kinds::Both, 7, crate::Version { charter: 1, revision: 1 }), Some(HostKind::Engine));
    h.hello(C2, 1, &[7], &[]);
    assert_eq!(h.domain.free_kind(Kinds::Both, 7, crate::Version { charter: 1, revision: 1 }), Some(HostKind::Worker));
    h.place(R2, A2, 7);
    h.place(R3, A3, 8);
    assert_eq!(h.domain.free_kind(Kinds::Workers, 7, crate::Version { charter: 1, revision: 1 }), None);
    assert_eq!(h.domain.free_kind(Kinds::Both, 7, crate::Version { charter: 1, revision: 1 }), Some(HostKind::Engine));
}
mod grants;

mod needs;

mod crossed;

mod jobs;

mod interrupts;

#[test]
fn a_version_refusal_excludes_runs_and_jobs_until_the_next_channel() {
    let mut h = Harness::new(LIMITS);
    let job = jig_domain_link::JobBound {
        kind: jig_domain_link::JobKind(7),
        spec: 4,
        result: 8,
        deadline: Duration::from_secs(3),
    };
    let hello = || Hello {
        fresh: false,
        application: Box::new([]),
        reads_usage: true,
        models: false,
        slots: 2,
        stop_bound: Duration::ZERO,
        bounds: fixtures::bounds(),
        jobs: Box::new([job]),
        workstreams: Box::new([]),
        hosting: Box::new([]),
    };
    h.step(Event::Hello { worker: 37, channel: C1, hello: hello() });
    assert_eq!(h.place(R1, A1, 1), C1);
    assert_eq!(h.place(R2, A2, 2), C1);
    assert_eq!(&*h.answer(C1, R1, A1, Answer::Version, 1), &[answered(C1, A1, R1, Answer::Version, 1)]);
    assert!(h.acknowledge(R1, A1).is_empty());
    assert!(h.domain.probe(Kinds::Workers, 1, crate::Version { charter: 1, revision: 1 }, &[], &[], None).is_none());
    h.start(R1, A3, 1);
    let job_run = Token::new(4);
    let job_attempt = Token::new(4);
    h.step(Event::StartJob {
        reply_to: to(job_attempt),
        run: job_run,
        attempt: job_attempt,
        workstream: 4,
        job,
        worker: None,
        adopt: false,
    });
    assert_eq!(
        &*h.settle(),
        &[Request::Refused { to: to(job_attempt), run: job_run, attempt: job_attempt, refusal: Refusal::Recheck }]
    );
    // A hosted run still answers, and freeing it cannot clear the mismatch mark.
    assert_eq!(&*h.answer(C1, R2, A2, Answer::Ended, 2), &[answered(C1, A2, R2, Answer::Ended, 2)]);
    h.acknowledge(R2, A2);
    assert!(h.settle().is_empty());
    h.step(Event::Lost { channel: C1 });
    h.step(Event::Hello { worker: 37, channel: C2, hello: hello() });
    let job_attempt = Token::new(5);
    h.step(Event::StartJob {
        reply_to: to(job_attempt),
        run: job_run,
        attempt: job_attempt,
        workstream: 4,
        job,
        worker: None,
        adopt: false,
    });
    assert_eq!(
        &*h.settle(),
        &[
            assign(C2, R1, A3),
            placed(R1, A3),
            Request::AssignJob { channel: C2, run: job_run, attempt: job_attempt },
            placed(job_run, job_attempt)
        ]
    );
}

#[test]
fn an_untranslated_task_avoids_only_its_channel_until_loss_for_runs_and_jobs() {
    for job in [false, true] {
        let mut h = Harness::new(LIMITS);
        let bound = jig_domain_link::JobBound {
            kind: jig_domain_link::JobKind(1),
            spec: 16,
            result: 16,
            deadline: Duration::from_secs(3),
        };
        let hello = || Hello {
            fresh: false,
            application: Box::new([]),
            reads_usage: true,
            models: false,
            slots: 2,
            stop_bound: Duration::ZERO,
            bounds: fixtures::bounds(),
            jobs: Box::new([bound]),
            workstreams: Box::new([]),
            hosting: Box::new([]),
        };
        h.step(Event::Hello { worker: 1, channel: C1, hello: hello() });
        let start = |attempt| {
            if job {
                Event::StartJob {
                    reply_to: to(attempt),
                    run: R1,
                    attempt,
                    workstream: 1,
                    job: bound,
                    worker: None,
                    adopt: false,
                }
            } else {
                Event::Start {
                    placement: None,
                    version: crate::Version { charter: 1, revision: 1 },
                    grants: Box::new([]),
                    reply_to: to(attempt),
                    run: R1,
                    attempt,
                    workstream: 1,
                    kinds: Kinds::Workers,
                    assignment: references(),
                }
            }
        };
        h.step(start(A1));
        let placed_first = h.settle();
        let first = if job { Request::AssignJob { channel: C1, run: R1, attempt: A1 } } else { assign(C1, R1, A1) };
        assert_eq!(&*placed_first, &[first, placed(R1, A1)]);
        assert_eq!(
            &*h.answer(C1, R1, A1, Answer::Untranslated, 1),
            &[Request::Answered {
                to: to(A1),
                run: R1,
                attempt: A1,
                answer: Answer::Untranslated,
                terminal: terminal(1),
                worker: Some(1),
            }]
        );
        assert!(h.acknowledge(R1, A1).is_empty(), "local refusal never needs acknowledgement");
        h.step(start(A2));
        let waiting = h.settle();
        if job {
            assert_eq!(&*waiting, &[Request::Refused { to: to(A2), run: R1, attempt: A2, refusal: Refusal::Recheck }]);
        } else {
            assert!(waiting.is_empty(), "the run waits without another channel");
        }
        assert_eq!(h.place(R2, A3, 2), C1, "other runs still use this channel");
        h.step(Event::Hello { worker: 2, channel: C2, hello: hello() });
        let retry = if job { Token::new(98) } else { A2 };
        if job {
            h.step(start(retry));
        }
        let placed_other = h.settle();
        let other =
            if job { Request::AssignJob { channel: C2, run: R1, attempt: retry } } else { assign(C2, R1, retry) };
        assert_eq!(&*placed_other, &[other, placed(R1, retry)]);
        h.answer(C2, R1, retry, Answer::Untranslated, 2);
        h.acknowledge(R1, retry);
        let attempt = Token::new(99);
        h.step(start(attempt));
        let waiting = h.settle();
        if job {
            assert_eq!(&*waiting, &[Request::Refused { to: to(attempt), run: R1, attempt, refusal: Refusal::Recheck }]);
        } else {
            assert!(waiting.is_empty());
        }
        h.step(Event::Lost { channel: C1 });
        h.step(Event::Hello { worker: 1, channel: C3, hello: hello() });
        let attempt = if job { Token::new(100) } else { attempt };
        if job {
            h.step(start(attempt));
        }
        let placed_fresh = h.settle();
        let fresh = if job { Request::AssignJob { channel: C3, run: R1, attempt } } else { assign(C3, R1, attempt) };
        assert_eq!(&*placed_fresh, &[fresh, placed(R1, attempt)]);
    }
}

#[test]
fn an_untooled_task_remembers_its_latest_place_until_that_channel_is_lost() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 2, &[], &[]);
    h.hello(C2, 2, &[], &[]);
    let source = crate::SourceName::new(b"claude-alice").unwrap();
    for channel in [C2, C1] {
        h.step(Event::Untooled { run: R1, channel, source });
    }
    assert_eq!(h.domain.untooled(R1), Some(crate::Untooled { channel: C1, worker: 37, source }));
    assert!(h.domain.untooled_on(R1, C2, &source));
    assert!(!h.domain.untooled_on(R2, C1, &source));
    assert!(!h.domain.untooled_on(R1, C1, &crate::SourceName::new(b"other").unwrap()));
    h.step(Event::Lost { channel: C1 });
    assert_eq!(h.domain.untooled(R1), Some(crate::Untooled { channel: C2, worker: 38, source }));
    h.hello(C3, 2, &[], &[]);
    assert!(!h.domain.untooled_on(R1, C3, &source));
    h.step(Event::Lost { channel: C2 });
    assert_eq!(h.domain.untooled(R1), None);
}

#[test]
fn a_running_record_mismatch_excludes_placement_while_its_hosted_run_finishes() {
    let mut h = Harness::new(LIMITS);
    h.hello(C1, 2, &[], &[]);
    assert_eq!(h.place(R1, A1, 1), C1);
    h.step(Event::Mismatch { channel: C1 });
    h.start(R2, A2, 2);
    assert!(h.settle().is_empty());
    assert_eq!(&*h.answer(C1, R1, A1, Answer::Ended, 1), &[answered(C1, A1, R1, Answer::Ended, 1)]);
    h.acknowledge(R1, A1);
    assert!(h.settle().is_empty());
    h.hello(C2, 2, &[], &[]);
    assert_eq!(&*h.settle(), &[assign(C2, R2, A2), placed(R2, A2)]);
}

#[test]
fn resume_without_placement_keeps_waiting_runs_and_jobs_for_a_later_start() {
    let mut h = Harness::new(LIMITS);
    let job = jig_domain_link::JobBound {
        kind: jig_domain_link::JobKind(7),
        spec: 4,
        result: 8,
        deadline: Duration::from_secs(3),
    };
    h.step(Event::Hello {
        worker: 0,
        channel: C1,
        hello: Hello {
            fresh: false,
            application: Box::new([]),
            reads_usage: true,
            models: false,
            slots: 1,
            stop_bound: Duration::ZERO,
            bounds: fixtures::bounds(),
            jobs: Box::new([job]),
            workstreams: Box::new([]),
            hosting: Box::new([]),
        },
    });
    assert_eq!(h.place(R1, A1, 1), C1);
    h.start(R2, A2, 2);
    h.step(Event::StartJob { reply_to: to(A3), run: R3, attempt: A3, workstream: 3, job, worker: None, adopt: false });
    h.answer(C1, R1, A1, Answer::Ended, 1);
    h.acknowledge(R1, A1);
    assert!(h.domain.ready_to_resume(true));
    assert!(!h.domain.ready_to_resume(false), "a held placement cannot spin the root");
    resume(&mut h.domain, &h.env, false, &mut h.out);
    assert!(h.drain().is_empty(), "no Assign, AssignJob or Placed while settling");
    assert_eq!(
        &*h.settle(),
        &[
            assign(C1, R2, A2),
            placed(R2, A2),
            Request::Refused { to: to(A3), run: R3, attempt: A3, refusal: Refusal::Recheck },
        ],
        "the run takes the slot; the job no longer has a place"
    );
    h.answer(C1, R2, A2, Answer::Ended, 1);
    h.acknowledge(R2, A2);
    let retry = Token::new(4);
    h.step(Event::StartJob {
        reply_to: to(retry),
        run: R3,
        attempt: retry,
        workstream: 3,
        job,
        worker: None,
        adopt: false,
    });
    assert_eq!(&*h.settle(), &[Request::AssignJob { channel: C1, run: R3, attempt: retry }, placed(R3, retry)]);
}

#[test]
fn resume_without_placement_still_releases_a_held_turn() {
    let mut h = Harness::new(Limits { turns: 2, ..LIMITS });
    h.hello(C1, 1, &[], &[hosted(R1, A1, Phase::Active)]);
    assert!(turn(&mut h, C1, 1, 1).is_empty());
    h.step(fixtures::adopt(R1, A1, 0));
    assert!(h.domain.ready_to_resume(false));
    resume(&mut h.domain, &h.env, false, &mut h.out);
    assert_eq!(&*h.drain(), &[Request::Turned { run: R1, attempt: A1, turn: turn_value(1, 1) }]);
    assert_eq!(&*kept(&mut h, 1), &[turn_ack(C1, 1)]);
}

mod asks;

fn settings_membership(places: u32) -> crate::Membership {
    crate::Membership::new(
        Box::new([
            jig_domain_link::Member { number: 1, name: b"withdrawn".as_slice().into(), places: 2, withdrawn: true },
            jig_domain_link::Member { number: 3, name: b"live".as_slice().into(), places, withdrawn: false },
            jig_domain_link::Member { number: 4, name: b"offline".as_slice().into(), places, withdrawn: false },
        ]),
        LIMITS.configured_workers,
        LIMITS.worker_name_bytes,
    )
    .expect("worker settings")
}
fn settings_hello(channel: Token, worker: u32) -> Event {
    Event::Hello {
        channel,
        worker,
        hello: Hello {
            fresh: false,
            application: Box::new([]),
            reads_usage: true,
            models: false,
            jobs: Box::new([]),
            bounds: fixtures::bounds(),
            stop_bound: Duration::ZERO,
            slots: 4,
            workstreams: Box::new([]),
            hosting: Box::new([]),
        },
    }
}
#[test]
fn settings_admit_sparse_positions_and_keep_places_until_the_next_channel() {
    let mut h = Harness::new(Limits { slots: 4, ..LIMITS });
    h.domain.configure_workers(settings_membership(2));
    for position in [0, 1] {
        let refused = h.step(settings_hello(C1, position));
        let Request::Refuse { hello: Some(refusal), .. } = refused.first().expect("refusal") else {
            panic!("position refusal")
        };
        assert_eq!(refusal.why, HelloRefusal::Position { worker: position });
    }
    h.step(settings_hello(C1, 2));
    assert_eq!(h.domain.host_views().get(0).expect("host").slots, 2);
    h.domain.configure_workers(settings_membership(1));
    assert_eq!(h.domain.host_views().get(0).expect("host").slots, 2, "a live channel keeps its admission");
    h.step(Event::Lost { channel: C1 });
    h.step(settings_hello(C2, 2));
    let mut slots = None;
    for host in &h.domain.host_views() {
        if host.channel == C2 {
            slots = Some(host.slots);
        }
    }
    assert_eq!(slots, Some(1), "next opening takes the new places");
    let requests = h.step(Event::SignOutProgram { source: 1, name: crate::SourceName::new(b"claude").expect("name") });
    let Request::ProgramTargets { workers, .. } = requests.first().expect("targets") else { panic!("targets first") };
    assert_eq!(workers.len(), 2, "every worker not withdrawn, including one not in contact");
    assert_eq!(workers.first().expect("live").number(), 2);
    assert_eq!(workers.get(1).expect("offline").number(), 3);
}

mod pause;
