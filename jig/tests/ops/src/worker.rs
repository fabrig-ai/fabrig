//! The worlds' own worker, on a value-level channel (jig/docs/design/examples.md, 4 and 10).
use crate::protocol::host::HostOutput;
use jig_domain_core as core;
use jig_domain_core::engine::host::{Answer, Channel, Ended, In};
use jig_domain_host as host;
use jig_ops_domain as root;
use skein_lib::{Duration, Env, Queue, Time, Token, Wall};
use std::collections::BTreeSet;

// The own worker is identified by membership, not by its channel.
const CHANNEL: Channel = Channel(Token::new(7));

pub(crate) enum Output {
    Link(In),
    Agent(host::ToAgent),
}

pub(crate) enum AgentEvent {
    Report(host::FromAgent),
    Content { owner: Token, piece: host::Piece },
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Retry {
    Turn(Token, Token, u32),
    Part(Token, Token, u32),
}

pub(crate) struct Worker {
    hub: host::Hub,
    limits: host::Limits,
    position: u32,
    opened: bool,
    retry: BTreeSet<Retry>,
    text_bytes: usize,
}

impl Worker {
    pub(crate) fn new(configuration: &root::Config, limits: &root::Limits) -> Self {
        let limits_host = crate::conformance::own_worker_limits(limits, configuration.core.hub_turns);
        Self {
            hub: host::Hub::new(&limits_host),
            limits: limits_host,
            position: configuration
                .core
                .own_worker
                .expect("configured own worker")
                .checked_sub(1)
                .expect("worker position"),
            opened: false,
            retry: BTreeSet::new(),
            text_bytes: usize::try_from(limits.engine.views.text_bytes).expect("view text bound"),
        }
    }

    fn env(&self, now: Time) -> Env<host::Limits> {
        Env { now, wall: Wall::EPOCH, limits: self.limits }
    }

    pub(crate) fn poll(&mut self, now: Time, ready: bool) -> Vec<Output> {
        if !self.opened {
            if !ready || self.limits.slots == 0 {
                return Vec::new();
            }
            self.opened = true;
            return self.step(
                now,
                host::Event::Opened {
                    stop_bound: Duration::ZERO,
                    workstreams: Box::new([]),
                    bounds: crate::agent_bounds(),
                    jobs: Box::new([]),
                    application: Box::new([]),
                },
            );
        }
        let mut out = Vec::new();
        for retry in std::mem::take(&mut self.retry) {
            let up = match retry {
                Retry::Turn(run, attempt, turn) => {
                    self.hub.turn(run, attempt, turn).map(|turn| host::LinkUp::Turn { run, attempt, turn })
                }
                Retry::Part(run, attempt, part) => {
                    self.hub.part(run, attempt, part).map(|part| host::LinkUp::Part { run, attempt, part })
                }
            };
            if let Some(up) = up {
                out.push(Output::Link(In::Up(up)));
            }
        }
        if self.hub.is_ready() {
            let env = self.env(now);
            let mut requests = Queue::uncapped();
            host::resume(&mut self.hub, &env, &mut requests);
            out.extend(self.route(now, requests));
        }
        self.hub.reclaim();
        out
    }

    pub(crate) fn deliver(&mut self, now: Time, channel: Channel, down: HostOutput) -> Vec<Output> {
        assert_eq!(channel, CHANNEL, "down on the own worker's channel");
        match down {
            HostOutput::Link(down) => return self.step(now, host::Event::Down(down)),
            HostOutput::TurnBusy { run, attempt, turn } => self.retry.insert(Retry::Turn(run, attempt, turn)),
            HostOutput::PartBusy { run, attempt, part } => self.retry.insert(Retry::Part(run, attempt, part)),
            HostOutput::Refuse { hello } => panic!("own worker refused: {hello:?}"),
        };
        Vec::new()
    }

    pub(crate) fn agent(&mut self, now: Time, event: AgentEvent) -> Vec<Output> {
        match event {
            AgentEvent::Report(report) => self.step(now, host::Event::Agent(report)),
            AgentEvent::Content { owner, piece } => self.content(owner, piece),
        }
    }

    /// A call waiting at the engine entrance has a single record on this link.
    pub(crate) fn call(&mut self, now: Time, report: host::FromAgent) -> root::Event {
        let mut outputs = self.agent(now, AgentEvent::Report(report));
        assert_eq!(outputs.len(), 1, "one call on the link");
        match outputs.pop().expect("one worker output") {
            Output::Link(value) => input(value),
            Output::Agent(_) => panic!("agent call must go over the link"),
        }
    }

    fn content(&self, owner: Token, piece: host::Piece) -> Vec<Output> {
        let Some(jig_domain_link::Hosting { run, attempt, .. }) = self.hub.hosting(owner) else { return Vec::new() };
        let mut out = Vec::new();
        if piece.kind == host::LiveKind::Text && piece.bytes.len() > self.text_bytes {
            // Split text at the receiving views' byte bound.
            let mut offset = piece.offset;
            for chunk in piece.bytes.chunks(self.text_bytes) {
                let piece = host::Piece {
                    turn: piece.turn,
                    retry: piece.retry,
                    offset,
                    kind: host::LiveKind::Text,
                    bytes: chunk.into(),
                };
                out.push(Output::Link(In::Up(host::LinkUp::Piece { run, attempt, piece })));
                offset += u64::try_from(chunk.len()).expect("piece byte limit");
            }
        } else {
            out.push(Output::Link(In::Up(host::LinkUp::Piece { run, attempt, piece })));
        }
        out
    }

    fn step(&mut self, now: Time, event: host::Event) -> Vec<Output> {
        let mut requests = Queue::uncapped();
        let env = self.env(now);
        host::step(&mut self.hub, &env, event, &mut requests);
        self.route(now, requests)
    }

    fn route(&mut self, now: Time, mut requests: Queue<host::Request>) -> Vec<Output> {
        let mut out = Vec::new();
        let env = self.env(now);
        while let Some(request) = requests.pop() {
            let event = match request {
                host::Request::Agent(request) => {
                    out.push(Output::Agent(request));
                    continue;
                }
                host::Request::Up(value) => {
                    out.push(Output::Link(arrival(value)));
                    continue;
                }
                host::Request::Hello { hello } => {
                    out.push(Output::Link(In::Hello { worker: self.position, hello }));
                    continue;
                }
                host::Request::CancelRelay { run, attempt, call } => host::Event::RelayCancelled { run, attempt, call },
                host::Request::Job(job) => {
                    let Some(answer) = job.refused() else { continue };
                    host::Event::Job(answer)
                }
                host::Request::DeliverJob { owner, .. } => host::Event::Delivered {
                    owner,
                    delivery: host::Delivery { outcome: host::DeliveryOutcome::Refused, changed: false, left: owner },
                },
                host::Request::Prepare { owner, .. } => host::Event::Unprepared {
                    owner,
                    failure: host::Preparation::Permanent { resource: None },
                    detail: Box::new([]),
                },
                host::Request::Asked { .. } | host::Request::Paused { .. } => continue,
                host::Request::ReadUsage { .. }
                | host::Request::ReadList { .. }
                | host::Request::CancelRead { .. }
                | host::Request::Source { .. }
                | host::Request::SourceFault => unreachable!("own worker has no program sources"),
                host::Request::DeliverUnchecked { .. }
                | host::Request::Deliver { .. }
                | host::Request::Abort { .. }
                | host::Request::Save { .. }
                | host::Request::FinishWorkspace { .. }
                | host::Request::Release { .. } => unreachable!("own worker has no workspace"),
            };
            host::step(&mut self.hub, &env, event, &mut requests);
        }
        while let Some(up) = self.hub.pop_activity() {
            out.push(Output::Link(In::Up(up)));
        }
        out
    }
}

pub(crate) fn input(input: In) -> root::Event {
    root::Event::Jig(core::Event::Host(CHANNEL, input))
}

pub(crate) fn up_event(up: host::LinkUp) -> root::Event {
    input(arrival(up))
}

fn arrival(up: host::LinkUp) -> In {
    let (run, attempt, answer, end) = match up {
        host::LinkUp::Answer { run, attempt, answer } => {
            let end = if let host::Ending::Ended { outcome, .. } = &answer.ending {
                Some(crate::protocol::result(outcome))
            } else {
                None
            };
            (run, attempt, Answer::Run(Box::new(answer)), end)
        }
        host::LinkUp::JobAnswer { run, attempt, answer } => (run, attempt, Answer::Job(Box::new(answer)), None),
        other => return In::Up(other),
    };
    In::Ended(Box::new(Ended {
        run,
        attempt,
        answer,
        end,
        saved: None,
        invalid_saved: false,
        invalid: false,
        part: None,
        stopped: jig_domain_core::tasks::RunStop::empty(),
    }))
}
