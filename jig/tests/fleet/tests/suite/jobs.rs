//! Job hosts in the fleet's scripted world (jig/docs/design/domain/engine/executors.md, 5).
use jig_domain_fleet::{
    Answer, Domain, Event, HelloRefusal, JobRefusal, JobShort, JobShortfall, Limits, Refusal, Request, Undelivered,
};
use jig_domain_link::{Form, Grant, Hello, Hosting, JobBound, JobKind, PauseState, Phase};
use jig_fleet_world::{Settings, World, fixtures};
use skein_lib::{Env, Queue, ReplyTo, Time, Token, Wall};
const LIMITS: Limits = Limits { grace: Duration::from_secs(10), ..jig_fleet_world::LIMITS };
const C1: Token = Token::new(101);
const C2: Token = Token::new(102);
const C3: Token = Token::new(103);
const R1: Token = Token::new(1);
const R2: Token = Token::new(2);
const A1: Token = Token::new(11);
const A2: Token = Token::new(12);
const A3: Token = Token::new(13);
fn to(attempt: Token) -> ReplyTo {
    ReplyTo::new(attempt)
}
fn payload(value: u64) -> Token {
    Token::new(value + 1000)
}
struct Harness {
    domain: Domain,
    env: Env<Limits>,
}
impl Harness {
    fn new(limits: Limits) -> Self {
        Self {
            domain: fixtures::domain(&limits, fixtures::needs()),
            env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
        }
    }
    fn step(&mut self, event: Event) -> Vec<Request> {
        let mut out = Queue::uncapped();
        jig_domain_fleet::step(&mut self.domain, &self.env, event, &mut out);
        self.drain(&mut out)
    }
    fn drain(&mut self, out: &mut Queue<Request>) -> Vec<Request> {
        let mut result = Vec::new();
        while let Some(request) = out.pop() {
            if let Request::Sources { channel, .. } = request {
                jig_domain_fleet::step(
                    &mut self.domain,
                    &self.env,
                    Event::Logins { channel, logins: Box::new([]) },
                    out,
                );
            } else {
                result.push(request);
            }
        }
        self.domain.reclaim();
        result
    }
    fn settle(&mut self) -> Vec<Request> {
        let mut out = Queue::uncapped();
        for _ in 0..100 {
            if !self.domain.is_ready() {
                break;
            }
            jig_domain_fleet::resume(&mut self.domain, &self.env, true, &mut out);
        }
        assert!(!self.domain.is_ready());
        self.drain(&mut out)
    }
    fn at(&mut self, secs: u64) -> Vec<Request> {
        self.env.now = Time::ZERO.saturating_add(Duration::from_secs(secs));
        let mut out = Queue::uncapped();
        for _ in 0..100 {
            if !self.domain.is_due(self.env.now) {
                break;
            }
            jig_domain_fleet::fire(&mut self.domain, &self.env, &mut out);
        }
        assert!(!self.domain.is_due(self.env.now));
        self.drain(&mut out)
    }
}

use skein_lib::Duration;

/// jig/docs/design/domain/engine/executors.md, 5: jobs finish and acknowledge without agent traffic.
#[test]
fn jobs_settle_in_the_workers_world_without_messages_relays_or_grants() {
    for seed in 0..5 {
        let settings = Settings {
            job: Some(JobBound { kind: JobKind(7), spec: 4, result: 8, deadline: Duration::from_secs(3) }),
            parks: 0,
            inbound: 0,
            ..Settings::calm(seed)
        };
        let mut world = World::new(settings);
        world.run(400_000);
        let stats = world.stats();
        assert!(stats.admitted > 0 && stats.assigned > 0, "{stats:?}");
        assert_eq!((stats.calls, stats.replies, stats.delivered, world.grants_sent()), (0, 0, 0, 0));
        // Claims that find no free slot are refused before assignment.
        let refused = stats.endings.get("refused").copied().unwrap_or(0);
        assert_eq!(stats.starts, stats.assigned + refused, "{stats:?}");
        assert_eq!(stats.assigned, stats.admitted, "{stats:?}");
        assert_eq!(
            stats.admitted,
            stats.endings.get("ended").copied().unwrap_or(0) + stats.endings.get("failed").copied().unwrap_or(0),
            "{stats:?}"
        );
    }
}

const JOB: JobBound = JobBound { kind: JobKind(7), spec: 4, result: 8, deadline: Duration::from_secs(3) };

fn job(run: Token, attempt: Token, bound: JobBound, adopt: bool) -> Event {
    Event::StartJob { reply_to: to(attempt), run, attempt, workstream: 1, job: bound, worker: None, adopt }
}

fn worker_hello(jobs: Box<[JobBound]>) -> Hello {
    Hello {
        fresh: false,
        application: Box::new([]),
        reads_usage: true,
        models: false,
        slots: 2,
        stop_bound: Duration::ZERO,
        bounds: fixtures::bounds(),
        jobs,
        workstreams: Box::new([]),
        hosting: Box::new([]),
    }
}

fn worker(h: &mut Harness, channel: Token, jobs: Box<[JobBound]>) {
    assert_eq!(
        h.step(Event::Hello {
            channel,
            worker: u32::try_from(channel.raw() - 101).expect("fixture worker position"),
            hello: worker_hello(jobs),
        })
        .len(),
        0
    );
}

const WORKER_A: u32 = 0;
const WORKER_B: u32 = 1;
const WORKER_B_NUMBER: u32 = WORKER_B + 1;
const B_SLOTS: u32 = 1;

fn named_job(run: Token, attempt: Token, adopt: bool) -> Event {
    Event::StartJob { reply_to: to(attempt), run, attempt, workstream: 1, job: JOB, worker: Some(WORKER_B), adopt }
}

fn two_workers_for_the_job() -> Harness {
    let mut h = Harness::new(LIMITS);
    worker(&mut h, C1, Box::new([JOB]));
    let hello = Hello { slots: B_SLOTS, ..worker_hello(Box::new([JOB])) };
    h.step(Event::Hello { channel: C2, worker: WORKER_B, hello });
    h
}

fn assigned_to_b(run: Token, attempt: Token) -> [Request; 2] {
    [Request::AssignJob { channel: C2, run, attempt }, Request::Placed { run, attempt }]
}

/// jig/docs/design/domain/engine/fleet.md, 2: only the named position's slots count.
#[test]
fn a_named_job_is_placed_on_its_worker_alone() {
    let mut h = two_workers_for_the_job();
    assert!(h.domain.job_available(R1, JOB, Some(WORKER_B)));
    h.step(named_job(R1, A1, false));
    assert_eq!(h.settle(), assigned_to_b(R1, A1));
    assert!(!h.domain.job_available(R2, JOB, Some(WORKER_B)));
    assert!(h.domain.job_available(R2, JOB, None));
    h.step(named_job(R2, A2, false));
    assert_eq!(h.settle(), [Request::Refused { to: to(A2), run: R2, attempt: A2, refusal: Refusal::Recheck }]);

    b_answers_job(&mut h, Answer::Ended);
    h.step(Event::Acknowledge { run: R1, attempt: A1 });
    assert!(h.domain.job_available(R2, JOB, Some(WORKER_B)));
    h.step(named_job(R2, A3, false));
    assert_eq!(h.settle(), assigned_to_b(R2, A3));
}

fn b_answers_job(h: &mut Harness, answer: Answer) {
    h.step(Event::Answer {
        channel: C2,
        run: R1,
        attempt: A1,
        answer,
        terminal: fixtures::terminal(answer, payload(1)),
    });
}

/// jig/docs/design/domain/engine/fleet.md, 2: only the named position's refusal counts.
#[test]
fn a_named_jobs_refusal_judges_its_worker_alone() {
    let mut h = Harness::new(LIMITS);
    worker(&mut h, C1, Box::new([JOB]));
    worker(&mut h, C2, Box::new([]));
    assert_eq!(
        h.domain.job_refusal(R1, JOB, Some(WORKER_B)),
        Some(JobRefusal {
            worker: Some(WORKER_B_NUMBER),
            short: Some(JobShortfall { why: JobShort::Kind, figures: None })
        }),
    );
    assert_eq!(h.domain.job_refusal(R1, JOB, None), None);
    h.step(Event::Paused { channel: C2, state: PauseState::Paused });
    assert_eq!(h.domain.job_refusal(R1, JOB, Some(WORKER_B)), None);
    h.step(Event::Lost { channel: C2 });
    assert_eq!(h.domain.job_refusal(R1, JOB, Some(WORKER_B)), None);
}

/// jig/docs/design/domain/engine/fleet.md, 2: an untranslated job is refused on its worker's channel.
#[test]
fn a_named_job_reports_its_workers_untranslated_refusal() {
    let mut h = two_workers_for_the_job();
    h.step(named_job(R1, A1, false));
    h.settle();
    b_answers_job(&mut h, Answer::Untranslated);
    assert_eq!(
        h.domain.job_refusal(R1, JOB, Some(WORKER_B)),
        Some(JobRefusal { worker: Some(WORKER_B_NUMBER), short: None })
    );
    assert!(!h.domain.job_available(R1, JOB, Some(WORKER_B)));
}

/// jig/docs/design/domain/engine/fleet.md, 2: a busy reply does not loosen the worker restriction.
#[test]
fn a_named_job_answered_busy_is_placed_again_on_its_worker_alone() {
    let mut h = two_workers_for_the_job();
    h.step(named_job(R1, A1, false));
    h.settle();
    b_answers_job(&mut h, Answer::Busy);
    assert_eq!(h.settle(), []);
    h.step(Event::Paused { channel: C2, state: PauseState::Paused });
    h.step(Event::Paused { channel: C2, state: PauseState::Taking });
    assert_eq!(h.settle(), assigned_to_b(R1, A1));
}

/// jig/docs/design/domain/engine/fleet.md, 2: a restored job keeps its worker when placed again.
#[test]
fn a_restored_named_job_keeps_its_worker_on_busy() {
    let mut h = Harness::new(LIMITS);
    worker(&mut h, C1, Box::new([JOB]));
    h.step(named_job(R1, A1, true));
    h.step(Event::Hello { channel: C2, worker: WORKER_B, hello: listing_the_job() });
    b_answers_job(&mut h, Answer::Busy);
    h.step(Event::Draining { channel: C2 });
    assert_eq!(h.settle(), []);
    h.step(Event::Lost { channel: C2 });
    h.step(Event::Hello { channel: C3, worker: WORKER_B, hello: worker_hello(Box::new([JOB])) });
    assert_eq!(
        h.settle(),
        [Request::AssignJob { channel: C3, run: R1, attempt: A1 }, Request::Placed { run: R1, attempt: A1 }]
    );
}

fn listing_the_job() -> Hello {
    Hello {
        hosting: Box::new([Hosting { run: R1, attempt: A1, phase: Phase::Active }]),
        ..worker_hello(Box::new([JOB]))
    }
}

/// jig/docs/design/domain/engine/fleet.md, 2: only a listing from the named position can locate the claim.
#[test]
fn a_restored_named_job_is_located_only_by_its_worker() {
    for listed_first in [false, true] {
        let mut h = Harness::new(LIMITS);
        let adopt = named_job(R1, A1, true);
        let listing = Event::Hello { channel: C1, worker: WORKER_A, hello: listing_the_job() };
        let wrong = if listed_first {
            h.step(listing);
            h.step(adopt)
        } else {
            h.step(adopt);
            h.step(listing)
        };
        assert_eq!(wrong, [Request::Cancel { channel: C1, run: R1, attempt: A1 }]);
        let answer = Answer::Ended;
        assert!(matches!(
            h.step(Event::Answer {
                channel: C1,
                run: R1,
                attempt: A1,
                answer,
                terminal: fixtures::terminal(answer, payload(1))
            })
            .as_slice(),
            [Request::Acknowledge { channel: C1, run: R1, attempt: A1 }, Request::Drop { .. }],
        ));
        assert_eq!(
            h.step(Event::Hello { channel: C2, worker: WORKER_B, hello: listing_the_job() }),
            [Request::Placed { run: R1, attempt: A1 }],
        );
    }
}

/// jig/docs/design/domain/engine/fleet.md, 2: adoption does not take another worker's buffered output.
#[test]
fn a_restored_named_job_drops_output_from_another_worker() {
    const FIRST_OUTPUT: u32 = 1;
    const OUTPUT_ROOM: u32 = 1;
    let mut h = Harness::new(Limits { turns: OUTPUT_ROOM, ..LIMITS });
    h.step(Event::Hello { channel: C1, worker: WORKER_A, hello: listing_the_job() });
    let output = jig_fleet_world::turns::output::begin(FIRST_OUTPUT);
    h.step(Event::Output { channel: C1, run: R1, attempt: A1, output });
    h.step(named_job(R1, A1, true));
    h.step(Event::Hello { channel: C2, worker: WORKER_B, hello: listing_the_job() });
    assert_eq!(h.settle(), []);
}

/// jig/docs/design/domain/engine/executors.md, 5: placement depends only on job bounds and room.
#[test]
fn a_job_is_placed_only_on_a_worker_whose_hello_declares_its_kind() {
    let mut h = Harness::new(LIMITS);
    worker(&mut h, C1, Box::new([]));
    worker(&mut h, C2, Box::new([JOB]));
    assert_eq!(h.step(job(R1, A1, JOB, false)).len(), 0);
    assert_eq!(
        h.settle(),
        &[Request::AssignJob { channel: C2, run: R1, attempt: A1 }, Request::Placed { run: R1, attempt: A1 },]
    );
    let other = JobBound { kind: JobKind(9), ..JOB };
    assert_eq!(h.step(job(R2, A2, other, false)), []);
    assert_eq!(h.settle(), &[Request::Refused { to: to(A2), run: R2, attempt: A2, refusal: Refusal::Recheck }]);
    worker(&mut h, C3, Box::new([other]));
    assert_eq!(h.settle(), []);
    assert_eq!(h.step(job(R2, A3, other, false)), []);
    assert_eq!(
        h.settle(),
        &[Request::AssignJob { channel: C3, run: R2, attempt: A3 }, Request::Placed { run: R2, attempt: A3 },]
    );
}

/// jig/docs/design/domain/engine/executors.md, 5: every bound is inclusive.
#[test]
fn a_job_past_a_workers_bounds_for_its_kind_is_not_placed_there() {
    for bound in [
        JobBound { spec: 5, ..JOB },
        JobBound { result: 9, ..JOB },
        JobBound { deadline: Duration::from_nanos(3_000_000_001), ..JOB },
    ] {
        let mut h = Harness::new(LIMITS);
        worker(&mut h, C1, Box::new([JOB]));
        assert_eq!(h.step(job(R1, A1, bound, false)), []);
        assert_eq!(h.settle(), &[Request::Refused { to: to(A1), run: R1, attempt: A1, refusal: Refusal::Recheck }]);
    }
}

/// jig/docs/design/domain/engine/executors.md, 5; jig/docs/design/protocol/channel/README.md, 4.3.
#[test]
fn a_hello_with_job_kinds_out_of_order_is_not_admitted() {
    for jobs in [Box::new([JobBound { kind: JobKind(9), ..JOB }, JOB]), Box::new([JOB, JOB])] {
        let mut h = Harness::new(LIMITS);
        let mut hello = Hello {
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
        hello.jobs = jobs;
        assert!(matches!(
            h.step(Event::Hello { channel: C1, worker: 0, hello }).as_slice(),
            [Request::Refuse { channel: C1, .. }]
        ));
        assert_eq!(h.domain.hello_refusals().get(0).expect("refused hello history").why, HelloRefusal::JobKinds);
    }
}

/// jig/docs/design/domain/engine/executors.md, 5: jobs receive no messages, turns, relay or renewed grants.
#[test]
fn a_worker_never_gets_a_message_or_relay_for_a_job() {
    let mut h = Harness::new(LIMITS);
    worker(&mut h, C1, Box::new([JOB]));
    h.step(job(R1, A1, JOB, false));
    h.settle();
    let message = jig_fleet_world::fixtures::message(1);
    assert_eq!(
        h.step(Event::Inbound { run: R1, attempt: A1, message: message.clone() }),
        &[Request::Undelivered { run: R1, attempt: A1, message, undelivered: Undelivered::Gone }]
    );
    assert_eq!(
        jig_domain_fleet::admit_call(&mut h.domain, &LIMITS, C1, (R1, A1), b"call", false, true),
        Err(jig_domain_fleet::CallRefused::Unavailable),
    );
    assert_eq!(
        h.step(Event::Turn { channel: C1, run: R1, attempt: A1, turn: jig_fleet_world::fixtures::turn(1, 4) }),
        []
    );
    assert_eq!(
        h.step(Event::Grant {
            grant: Grant { form: Form::Application, account: 1, generation: 2, valid: Duration::from_secs(10) }
        })
        .len(),
        0
    );
}

/// jig/docs/design/domain/engine/executors.md, 5: a restored claim finds its worker with the run's adoption machinery.
#[test]
fn an_engine_restart_adopts_a_job_its_worker_still_hosts() {
    for listed_first in [false, true] {
        let mut h = Harness::new(LIMITS);
        if !listed_first {
            assert_eq!(h.step(job(R1, A1, JOB, true)).len(), 0);
        }
        let hello = Hello {
            fresh: false,
            application: Box::new([]),
            reads_usage: true,
            models: false,
            slots: 2,
            bounds: fixtures::bounds(),
            jobs: Box::new([JOB]),
            stop_bound: Duration::ZERO,
            workstreams: Box::new([]),
            hosting: Box::new([Hosting { run: R1, attempt: A1, phase: Phase::Active }]),
        };
        let listed = h.step(Event::Hello { channel: C1, worker: 0, hello });
        if listed_first {
            assert_eq!(listed, &[Request::Listed { run: R1, attempt: A1 }]);
            assert_eq!(h.step(job(R1, A1, JOB, true)), &[Request::Placed { run: R1, attempt: A1 }]);
        } else {
            assert_eq!(listed, &[Request::Placed { run: R1, attempt: A1 }]);
        }
        assert_eq!(h.at(11).len(), 0);
        assert_eq!(
            h.step(Event::Answer {
                channel: C1,
                run: R1,
                attempt: A1,
                answer: Answer::Ended,
                terminal: jig_fleet_world::fixtures::terminal(Answer::Ended, payload(5))
            }),
            &[Request::Answered {
                to: to(A1),
                run: R1,
                attempt: A1,
                answer: Answer::Ended,
                terminal: jig_fleet_world::fixtures::terminal(Answer::Ended, payload(5)),
                worker: Some(0)
            }]
        );
        h.step(Event::Acknowledge { run: R1, attempt: A1 });
        assert_eq!(h.domain.attempts(), 0);
    }
}

/// jig/docs/design/domain/engine/executors.md, 5: an unlisted job claim is lost past the adoption grace.
#[test]
fn an_engine_restart_loses_a_job_past_the_grace() {
    let mut h = Harness::new(LIMITS);
    h.step(job(R1, A1, JOB, true));
    h.step(Event::Loaded);
    assert_eq!(h.at(9).len(), 0);
    assert_eq!(h.at(10), &[Request::Lost { to: to(A1), run: R1, attempt: A1 }]);
    assert_eq!(h.domain.attempts(), 0);
}

/// jig/docs/design/domain/engine/executors.md, 5: the scripted world's restart restores jobs through adoption.
#[test]
fn jobs_are_adopted_after_a_restart_in_the_workers_world() {
    let mut adopted = 0;
    let mut found = 0;
    for seed in 0..5 {
        let settings = Settings {
            job: Some(JOB),
            restarts: 1,
            run: jig_fleet_world::Span::millis(5000, 20_000),
            parks: 0,
            inbound: 0,
            ..Settings::calm(seed)
        };
        let mut world = World::new(settings);
        world.run(400_000);
        let stats = world.stats();
        assert_eq!(stats.restarts, 1);
        assert_eq!((stats.calls, stats.replies, stats.delivered, world.grants_sent()), (0, 0, 0, 0));
        adopted += stats.adoptions;
        found += stats.endings.get("found").copied().unwrap_or(0);
    }
    assert!(adopted > 0 && found > 0, "the workers hosted jobs across the restart");
}
