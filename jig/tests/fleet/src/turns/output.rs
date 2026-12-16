//! Scripted host and parent for output admission (jig/docs/design/protocol/channel/output.md, 5).
use jig_domain_fleet::{self as fleet, Domain, Event, Limits, Request};
use jig_domain_link::{self as link, Hello, Hosting, JobBound, JobKind, Phase};
use skein_lib::{Duration, Env, Queue, ReplyTo, Time, Token, Wall};

pub const RUN: Token = super::RUN;
pub const ATTEMPT: Token = super::ATTEMPT;
pub const CHANNEL: Token = Token::new(21);
pub const OTHER_CHANNEL: Token = Token::new(22);
const ROOM: u32 = 1; // One handed part fills the shared fleet.turns table.
const JOB: JobBound = JobBound { kind: JobKind(7), spec: 4, result: 8, deadline: Duration::from_secs(3) };

pub struct World {
    domain: Domain,
    env: Env<Limits>,
}

impl World {
    #[must_use]
    pub fn new() -> Self {
        let limits = Limits { turns: ROOM, workers: 2, ..crate::LIMITS };
        let mut world = Self {
            domain: crate::fixtures::domain(&limits, crate::fixtures::needs()),
            env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
        };
        world.hello(CHANNEL, 0, &[Hosting { run: RUN, attempt: ATTEMPT, phase: Phase::Active }]);
        world
    }

    pub fn other_channel(&mut self) {
        self.hello(OTHER_CHANNEL, 1, &[]);
    }

    fn hello(&mut self, channel: Token, worker: u32, hosting: &[Hosting]) {
        self.step(Event::Hello {
            channel,
            worker,
            hello: Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::new([JOB]),
                bounds: crate::fixtures::bounds(),
                stop_bound: Duration::from_secs(1),
                slots: 1,
                workstreams: Box::new([]),
                hosting: hosting.into(),
            },
        });
    }

    pub fn adopt(&mut self, kept_output: u32) {
        self.step(Event::Adopt {
            reply_to: ReplyTo::new(ATTEMPT),
            run: RUN,
            attempt: ATTEMPT,
            worker: None,
            kept: 0,
            kept_part: 0,
            job: None,
            kept_output,
            kind: fleet::HostKind::Worker,
            worked: kept_output != 0,
            holds: Box::new([]),
            grants: Box::new([]),
        });
        self.step(Event::Loaded);
    }

    pub fn adopt_job(&mut self) {
        self.step(Event::StartJob {
            reply_to: ReplyTo::new(ATTEMPT),
            run: RUN,
            attempt: ATTEMPT,
            workstream: 1,
            job: JOB,
            worker: None,
            adopt: true,
        });
        self.step(Event::Loaded);
    }

    pub fn send(&mut self, channel: Token, attempt: Token, output: link::Output) -> Vec<Request> {
        self.step(Event::Output { channel, run: RUN, attempt, output })
    }

    pub fn step(&mut self, event: Event) -> Vec<Request> {
        let mut out = Queue::uncapped();
        fleet::step(&mut self.domain, &self.env, event, &mut out);
        while self.domain.is_ready() {
            fleet::resume(&mut self.domain, &self.env, true, &mut out);
        }
        self.domain.reclaim();
        let mut requests = Vec::new();
        while let Some(request) = out.pop() {
            requests.push(request);
        }
        requests
    }
}

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
}

#[must_use]
pub fn begin(number: u32) -> link::Output {
    link::Output {
        number,
        process: 1,
        at: 0,
        part: link::OutputPart::Begin(link::OutputBegin { label: b"build".as_slice().into(), started: Wall::EPOCH }),
    }
}
