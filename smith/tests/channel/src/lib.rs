//! Opening the host and agent halves over in-memory pipes and a socket-like
//! stream (protocol/channel.md, sections 2 and 10). The composed story routes
//! a real host Start and agent answer through both domains and both halves.

use smith_charter::Record;
use std::collections::VecDeque;

pub mod fixture;

use skein_channel::{Closed, Lower, LowerEvent, StreamMode};
use skein_lib::stream::{self, OutputOutcome};
use skein_lib::{Queue, Token};
use smith_host_protocol as host;
use smith_protocol_channel as agent;

pub mod referee;

/// The current bearer grant fixture.
#[must_use]
pub fn initial_grant() -> smith_protocol_translate::GrantValue {
    smith_protocol_translate::GrantValue::Bearer(Box::from(b"secret".as_slice()))
}
/// The first refreshed bearer grant fixture.
#[must_use]
pub fn refreshed_grant() -> smith_protocol_translate::GrantValue {
    smith_protocol_translate::GrantValue::Bearer(Box::from(b"new-secret".as_slice()))
}
/// The second refreshed bearer grant fixture.
#[must_use]
pub fn latest_grant() -> smith_protocol_translate::GrantValue {
    smith_protocol_translate::GrantValue::Bearer(Box::from(b"latest".as_slice()))
}

/// An opening observation independent of which half emitted it.
#[derive(Debug, PartialEq, Eq)]
pub enum Observation {
    /// The scripted host domain submitted this run's one Start.
    HostStarted,
    /// The kinds the host asked to receive.
    HostLiveAsked {
        text: bool,
        reasoning: bool,
        input: bool,
    },
    /// The scripted agent domain issued one durable operation name.
    AgentIssuedCall {
        name: smith_host_domain::channel::CallName,
    },
    /// The scripted host domain supplied one terminal for a live call.
    HostSettledCall {
        call: skein_lib::Token,
    },
    /// Host completed the opening.
    HostOpened(u16),
    /// Agent completed the opening.
    AgentOpened(u16),
    /// Host's channel ended.
    HostEnded(Closed),
    /// Host's Start was admitted to the output queue.
    HostSent(skein_lib::Token),
    /// Host's Start could not enter the output queue.
    HostUnsent(skein_lib::Token, skein_channel::Unsent),
    /// Agent's channel ended.
    AgentEnded(Closed),
    /// Agent received a valid Start body.
    AgentStart,
    /// Agent Start kept mount paths, post-transcript answers and credential values below the domain.
    AgentContext {
        path: Box<[u8]>,
        answered: usize,
        window: u32,
    },
    /// The agent received a grant name and relative validity without its value.
    AgentGrant {
        account: u32,
        generation: u64,
        valid: skein_lib::Duration,
    },
    /// The host's renewal availability reached the domain.
    AgentRenewals {
        held: bool,
    },
    /// An already installed generation reached the domain without another installation.
    AgentGrantResent {
        account: u32,
        generation: u64,
    },
    /// A settled oversized answer survived Start translation.
    AgentSavedTooLarge,
    /// A saved host decision reached the domain vocabulary with its stable name.
    AgentSavedHost {
        activation: u64,
        tool: Box<[u8]>,
        text: Box<[u8]>,
        error: bool,
    },
    /// Host's sender label and message text reached the agent's domain face.
    AgentMessage {
        finish_requested: bool,
        name: skein_lib::Token,
        label: Box<[u8]>,
        text: Box<[u8]>,
    },
    /// The host saw the run wait after reading a named message.
    HostWaiting {
        read: Option<skein_lib::Token>,
    },
    /// The host received a long operation's bounded span.
    HostLong {
        operation: smith_domain::Operation,
        span: skein_lib::Duration,
    },
    /// The host received the end of the long operation.
    HostLongDone,
    /// A reported command started in this activation.
    HostBackground {
        number: u32,
        description: Option<Box<[u8]>>,
    },
    /// A reported command ended before the activation did.
    HostBackgroundEnded {
        number: u32,
    },
    /// The agent left a termination signal to its host.
    HostSignalled {
        signal: smith_host_domain::parent::Signal,
        from: Option<u32>,
    },
    /// A named message ended refused at the agent ingress.
    HostMessageRefused {
        name: Token,
        reason: smith_host_domain::MessageRefusal,
    },
    /// The host received a numbered durable transcript body.
    HostTurn {
        number: u32,
        spent: u64,
        read: Option<skein_lib::Token>,
        opens_window: bool,
        body: Box<[u8]>,
    },
    /// A checked live piece reached the host owner.
    HostLive {
        turn: u32,
        retry: u32,
        kind: smith_channel::LiveKind,
        offset: u64,
        bytes: Box<[u8]>,
        call: Option<smith_channel::LiveCall>,
    },
    /// A best-effort content-free fact reached the host.
    HostPrepared {
        guides: Box<[smith_host_domain::Guide]>,
    },
    HostFact {
        kind: smith_channel::FactKind,
        elapsed: skein_lib::Duration,
        count: u64,
    },
    /// The host received a credential rejection notice.
    HostUnauthorized {
        account: u32,
        generation: u64,
    },
    /// The host received one allowance window.
    HostUsage {
        account: u32,
        window: smith_host_domain::UsageWindow,
    },
    /// The host received an account exhaustion notice.
    HostLimited {
        account: u32,
        reset: Option<skein_lib::Duration>,
    },
    /// The host received an account refusal without any credential.
    HostRefused {
        account: u32,
        code: Box<[u8]>,
        reason: Box<[u8]>,
    },
    /// The agent received the host's one polite cancellation.
    AgentCancel,
    /// Host asked for the current turn to finish whole.
    AgentDrain,
    /// A nonempty drain grace carried to the agent.
    AgentDrainGrace(skein_lib::Duration),
    /// A checked part delivered to the host.
    HostPart {
        number: u32,
        turn: u32,
    },
    /// A part prefix kept by the host.
    AgentPartKept(u32),
    /// The agent's write stream failed while its read side may continue.
    AgentWriteFailed,
    /// The host's write stream failed while its read side may continue.
    HostWriteFailed,
    /// The agent received exact durable commitment for one turn.
    AgentAcknowledged {
        turn: u32,
    },
    /// The host received one named call with its deadline and metadata.
    HostCall {
        call: skein_lib::Token,
        name: smith_host_domain::channel::CallName,
        deadline: skein_lib::Time,
        ask: Box<smith_host_domain::channel::Ask>,
    },
    /// The host received a withdrawal for a live call.
    HostWithdraw {
        call: skein_lib::Token,
    },
    /// The agent received the host tool's settled terminal under its relay.
    AgentHostReturned {
        relay: smith_domain::run::RelayName,
        reply: smith_domain::run::HostReply,
    },
    /// The agent received a checked delivery terminal.
    AgentDelivered {
        owner: skein_lib::Token,
        delivery: Box<smith_domain::run::Delivery>,
    },
    /// A delivery frame did not enter the stream.
    AgentDeliveryUnsent {
        owner: skein_lib::Token,
    },
    /// Host received an invalid Start answer.
    InvalidStart {
        why: smith_channel::InvalidStart,
        turns: u32,
        spent: u64,
    },
    /// Host received admission before the final answer.
    HostAdmitted,
    /// Host received the agent's parked last word.
    HostParked {
        turns: u32,
        spent: u64,
    },
    /// The host received the agent's one final answer envelope.
    HostAnswer {
        turns: u32,
        spent: u64,
    },
    /// Agent translated a saved turn into concrete session history.
    AgentHistory {
        turns: usize,
        place: u32,
    },
    /// A saved turn could not enter the domain as concrete history.
    TranscriptFailed(smith_channel::TranscriptRefusal),
}

enum Half {
    Host(Box<host::Component>),
    Agent(Box<agent::Component>),
}

struct RawStart {
    charter: Box<[u8]>,
    transcript: Option<Box<[Box<[u8]>]>>,
}

enum HostReads {
    Automatic,
    Held,
}

struct Peer {
    half: Half,
    below: Queue<Lower>,
    host_events: Queue<host::Received>,
    agent_events: Queue<agent::Heard>,
    incoming: VecDeque<u8>,
    incoming_ended: bool,
    end_reported: bool,
    fail_next_write: bool,
    pending: Option<usize>,
    cut_after: Option<usize>,
    received_bytes: usize,
    host_answer: Option<smith_host_domain::channel::Answer>,
    agent_start: Option<Box<smith_protocol_translate::DecodedStart>>,
    raw_start: Option<RawStart>,
    host_reads: HostReads,
    host_read_count: u64,
}

impl Peer {
    fn host(limits: &host::Limits, mode: StreamMode) -> Peer {
        let mut peer = Peer {
            half: Half::Host(Box::new(
                host::Component::new(limits, mode, test_endpoints()).expect("checked host channel"),
            )),
            below: Queue::with_capacity(64),
            host_events: Queue::with_capacity(16),
            agent_events: Queue::with_capacity(16),
            incoming: VecDeque::new(),
            incoming_ended: false,
            end_reported: false,
            fail_next_write: false,
            pending: None,
            cut_after: None,
            received_bytes: 0,
            host_answer: None,
            agent_start: None,
            raw_start: None,
            host_reads: HostReads::Automatic,
            host_read_count: 0,
        };
        if let Half::Host(host) = &mut peer.half {
            host.open(&mut peer.host_events, &mut peer.below);
        }
        peer
    }

    fn agent(limits: &agent::Limits, mode: StreamMode) -> Peer {
        Peer {
            half: Half::Agent(Box::new(
                agent::Component::new(limits, mode, test_endpoints()).expect("checked agent channel"),
            )),
            below: Queue::with_capacity(64),
            host_events: Queue::with_capacity(16),
            agent_events: Queue::with_capacity(16),
            incoming: VecDeque::new(),
            incoming_ended: false,
            end_reported: false,
            fail_next_write: false,
            pending: None,
            cut_after: None,
            received_bytes: 0,
            host_answer: None,
            agent_start: None,
            raw_start: None,
            host_reads: HostReads::Automatic,
            host_read_count: 0,
        }
    }

    fn read_host(&mut self) {
        if let Half::Host(host) = &mut self.half {
            self.host_read_count = self.host_read_count.checked_add(1).expect("bounded application demands");
            host.read(&mut self.host_events, &mut self.below);
        }
    }

    fn fire(&mut self) {
        match &mut self.half {
            Half::Host(host) => host.fire(&mut self.host_events, &mut self.below),
            Half::Agent(agent) => agent.fire(&mut self.agent_events, &mut self.below),
        }
    }

    fn receive(&mut self, event: LowerEvent) {
        match &mut self.half {
            Half::Host(host) => host.from_below(event, &mut self.host_events, &mut self.below),
            Half::Agent(agent) => agent.from_below(event, &mut self.agent_events, &mut self.below),
        }
    }

    fn step(&mut self, other: &mut Peer) {
        self.fire();
        while let Some(lower) = self.below.pop() {
            match lower {
                Lower::Read(stream::Down::Demand { read: stream::Read::Fill(count), room: 0 }) => {
                    self.pending = Some(usize::try_from(count).expect("bounded read"));
                }
                Lower::Read(stream::Down::Demand { read: stream::Read::Nothing, room: 0 }) => self.pending = None,
                Lower::Read(stream::Down::Finish) | Lower::Write(stream::OutputDown::Release { .. }) => {}
                Lower::FinishWrite => other.incoming_ended = true,
                Lower::Read(other) => panic!("unexpected read demand: {other:?}"),
                Lower::Write(stream::OutputDown::Room { right, .. }) => {
                    let outcome = if self.fail_next_write {
                        self.fail_next_write = false;
                        OutputOutcome::Failed(stream::Fault::Other)
                    } else {
                        OutputOutcome::Granted
                    };
                    self.receive(LowerEvent::Write(stream::OutputUp::Settled { right, outcome }));
                }
                Lower::Write(stream::OutputDown::Send { bytes, .. }) => {
                    let bytes = match self.raw_start.take() {
                        Some(RawStart { charter, transcript }) => {
                            let start = smith_channel::Start::decode(
                                &smith_channel::CEILINGS,
                                &mut skein_lib::Reader::new(&bytes[8..]),
                            )
                            .expect("host Start frame");
                            let mut parts = start;
                            parts.charter = charter;
                            parts.transcript =
                                smith_protocol_translate::transcript_piece(&transcript.unwrap_or_default())
                                    .expect("fixture piece");
                            let start = parts;
                            let bytes = start.encode(&smith_channel::CEILINGS).expect("wire fixture");
                            let length = u32::try_from(bytes.len()).expect("bounded body");
                            let mut frame = skein_channel::frame_writer(0x0100, length).expect("Start frame");
                            frame.put(&bytes).expect("frame body");
                            frame.finish().expect("frame").bytes().into()
                        }
                        None => bytes,
                    };
                    if !other.incoming_ended {
                        let keep = other.cut_after.map_or(bytes.len(), |remaining| remaining.min(bytes.len()));
                        other.incoming.extend(bytes[..keep].iter().copied());
                        other.received_bytes += keep;
                        if let Some(remaining) = &mut other.cut_after {
                            *remaining -= keep;
                            if *remaining == 0 {
                                other.incoming_ended = true;
                            }
                        }
                    }
                }
                Lower::Write(stream::OutputDown::Cancel { right }) => {
                    self.receive(LowerEvent::Write(stream::OutputUp::Settled {
                        right,
                        outcome: OutputOutcome::Cancelled,
                    }));
                }
            }
        }
        if let Some(count) = self.pending
            && self.incoming.len() >= count
        {
            let bytes: Box<[u8]> = (0..count).map(|_| self.incoming.pop_front().expect("enough input")).collect();
            self.pending = None;
            self.receive(LowerEvent::Read(stream::Up::Bytes(bytes)));
        }
        if self.pending.is_some() && self.incoming_ended && !self.end_reported {
            self.incoming.clear();
            self.pending = None;
            self.end_reported = true;
            self.receive(LowerEvent::Read(stream::Up::End));
        }
    }

    #[expect(clippy::too_many_lines, reason = "the world collects both channel halves' ordered events")]
    fn observations(&mut self, output: &mut Vec<Observation>) {
        while let Some(event) = self.host_events.pop() {
            let read_next = match &event {
                host::Received::Hangup { .. }
                | host::Received::Sent { .. }
                | host::Received::Unsent { .. }
                | host::Received::WriteFailed => false,
                host::Received::Opened { .. }
                | host::Received::Message { .. }
                | host::Received::Live { .. }
                | host::Received::Answer { .. } => true,
            };
            match event {
                host::Received::Opened { version } => output.push(Observation::HostOpened(version)),
                host::Received::Hangup { why } => output.push(Observation::HostEnded(why)),
                host::Received::Sent { token } => output.push(Observation::HostSent(token)),
                host::Received::Unsent { token, why } => output.push(Observation::HostUnsent(token, why)),
                host::Received::Message { message: smith_host_domain::Up::MessageRefused { name, reason } } => {
                    output.push(Observation::HostMessageRefused { name, reason });
                }
                host::Received::Message { message: smith_host_domain::Up::Admitted } => {
                    output.push(Observation::HostAdmitted);
                }
                host::Received::Message { message: smith_host_domain::Up::Waiting { read } } => {
                    output.push(Observation::HostWaiting { read });
                }
                host::Received::Message { message: smith_host_domain::Up::Long { operation, span } } => {
                    output.push(Observation::HostLong { operation, span });
                }
                host::Received::Message { message: smith_host_domain::Up::Signalled { signal, from } } => {
                    output.push(Observation::HostSignalled { signal, from });
                }
                host::Received::Message { message: smith_host_domain::Up::Background { number, description } } => {
                    output.push(Observation::HostBackground { number, description });
                }
                host::Received::Message { message: smith_host_domain::Up::BackgroundEnded { number } } => {
                    output.push(Observation::HostBackgroundEnded { number });
                }
                host::Received::Message { message: smith_host_domain::Up::LongDone } => {
                    output.push(Observation::HostLongDone);
                }
                host::Received::Message { message: smith_host_domain::Up::Part { part } } => {
                    output.push(Observation::HostPart { number: part.number, turn: part.turn });
                }
                host::Received::Message { message: smith_host_domain::Up::Turn { turn } } => {
                    output.push(Observation::HostTurn {
                        opens_window: turn.opens_window,
                        number: turn.number,
                        spent: turn.spent,
                        read: turn.read,
                        body: smith_protocol_translate::encode_turn(
                            turn.body.value(),
                            &smith_transcript::CEILINGS,
                            &test_endpoints(),
                        )
                        .expect("store codec"),
                    });
                }
                host::Received::Live { turn, retry, kind, offset, bytes, call } => {
                    output.push(Observation::HostLive { turn, retry, kind, offset, bytes, call });
                }
                host::Received::Message { message: smith_host_domain::Up::Prepared { guides } } => {
                    output.push(Observation::HostPrepared { guides });
                }
                host::Received::Message { message: smith_host_domain::Up::Fact { body } } => {
                    let fact =
                        smith_channel::Fact::decode(&smith_channel::CEILINGS, &mut skein_lib::Reader::new(&body))
                            .expect("validated fact");
                    output.push(Observation::HostFact {
                        kind: fact.kind.clone(),
                        elapsed: fact.elapsed,
                        count: fact.count,
                    });
                }
                host::Received::Message { message: smith_host_domain::Up::Unauthorized { account, generation } } => {
                    output.push(Observation::HostUnauthorized { account, generation });
                }
                host::Received::Message { message: smith_host_domain::Up::Usage { account, window } } => {
                    output.push(Observation::HostUsage { account, window });
                }
                host::Received::Message { message: smith_host_domain::Up::Limited { account, reset } } => {
                    output.push(Observation::HostLimited { account, reset });
                }
                host::Received::Message { message: smith_host_domain::Up::Refused { account, code, reason } } => {
                    output.push(Observation::HostRefused { account, code, reason });
                }
                host::Received::WriteFailed => output.push(Observation::HostWriteFailed),
                host::Received::Message { message: smith_host_domain::Up::Call { call, name, deadline, ask } } => {
                    output.push(Observation::HostCall { call, name, deadline, ask: Box::new(ask) });
                }
                host::Received::Message { message: smith_host_domain::Up::Withdraw { call } } => {
                    output.push(Observation::HostWithdraw { call });
                }
                host::Received::Message { message: smith_host_domain::Up::Answer { .. } } => {
                    unreachable!("answer retains its audit record")
                }
                host::Received::Answer { answer, record } => {
                    assert_eq!((answer.turns, answer.spent), (record.turns, record.spent));
                    output.push(Observation::HostAnswer { turns: answer.turns, spent: answer.spent });
                    if let smith_channel::RunResult::Refused(refused) = (&record.result)
                        && let smith_channel::StartRefusal::Invalid(invalid) = (&refused.reason)
                    {
                        output.push(Observation::InvalidStart {
                            why: invalid.value.clone(),
                            turns: answer.turns,
                            spent: answer.spent,
                        });
                    }
                    if let smith_channel::RunResult::Parked = &record.result {
                        output.push(Observation::HostParked { turns: answer.turns, spent: answer.spent });
                    }
                    if let smith_channel::RunResult::Failed(failed) = (&record.result)
                        && let smith_channel::RunFailure::Transcript(reason) = (&failed.reason)
                    {
                        output.push(Observation::TranscriptFailed(reason.value.clone()));
                    }
                    assert!(self.host_answer.replace(answer).is_none(), "one typed host last word");
                }
            }
            if read_next {
                match self.host_reads {
                    HostReads::Automatic => self.read_host(),
                    HostReads::Held => {}
                }
            }
        }
        while let Some(event) = self.agent_events.pop() {
            match event {
                agent::Heard::Opened { version } => output.push(Observation::AgentOpened(version)),
                agent::Heard::Start { start } => {
                    output.push(Observation::AgentStart);
                    if let Some(transcript) = &start.transcript
                        && let Some(turn) = transcript.turns.first()
                    {
                        output.push(Observation::AgentHistory { turns: transcript.turns.len(), place: turn.sequence });
                    }
                    if start.answered.iter().any(|call| matches!(call.answer, smith_domain::Answered::TooLarge)) {
                        output.push(Observation::AgentSavedTooLarge);
                    }
                    for call in &start.answered {
                        if let smith_domain::Answered::Host(answer) = &call.answer {
                            output.push(Observation::AgentSavedHost {
                                activation: call.name.activation,
                                tool: call.tool.clone(),
                                text: Box::from(answer.text()),
                                error: answer.error(),
                            });
                        }
                    }
                    if let Some(mounts) = &start.mounts
                        && let Some(mount) = mounts.first()
                    {
                        output.push(Observation::AgentContext {
                            path: mount.path.clone(),
                            answered: start.answered.len(),
                            window: start.window.turns,
                        });
                    }
                    assert!(self.agent_start.replace(start).is_none(), "one decoded Start per channel");
                }
                agent::Heard::Ended { why } => output.push(Observation::AgentEnded(why)),
                agent::Heard::Message { finish_requested, name, label, text } => {
                    output.push(Observation::AgentMessage { finish_requested, name, label, text });
                }
                agent::Heard::Event { event } => match *event {
                    smith_domain::Event::HostReturned { relay, reply } => {
                        output.push(Observation::AgentHostReturned { relay, reply });
                    }
                    smith_domain::Event::Renewals { held } => output.push(Observation::AgentRenewals { held }),
                    smith_domain::Event::Grant { grant } => output.push(Observation::AgentGrantResent {
                        account: grant.name.account,
                        generation: grant.name.generation,
                    }),
                    smith_domain::Event::Delivered { owner, delivery } => {
                        output.push(Observation::AgentDelivered { owner, delivery: Box::new(delivery) });
                    }
                    _ => panic!("channel emits only host and delivery terminals as domain events"),
                },
                agent::Heard::DeliveryUnsent { owner } => output.push(Observation::AgentDeliveryUnsent { owner }),
                agent::Heard::Acknowledged { turn } => output.push(Observation::AgentAcknowledged { turn }),
                agent::Heard::Grant { grant } => output.push(Observation::AgentGrant {
                    account: grant.name.account,
                    generation: grant.name.generation,
                    valid: grant.valid,
                }),
                agent::Heard::Cancel => output.push(Observation::AgentCancel),
                agent::Heard::Drain { grace } => output.push(match grace {
                    Some(grace) => Observation::AgentDrainGrace(grace),
                    None => Observation::AgentDrain,
                }),
                agent::Heard::PartKept { number } => output.push(Observation::AgentPartKept(number)),
                agent::Heard::WriteFailed => output.push(Observation::AgentWriteFailed),
            }
        }
    }
}

/// The shared endpoint names and dialect used by channel stories.
#[must_use]
pub fn test_endpoints() -> smith_protocol_translate::Endpoints {
    let mut entries = skein_lib::List::with_capacity(1);
    entries
        .push(smith_protocol_translate::Endpoint { name: Box::default(), number: 0, dialect: 0 })
        .expect("one endpoint");
    smith_protocol_translate::Endpoints::new(entries)
}

fn channel_limits(bodies: smith_channel::Limits) -> skein_channel::Limits {
    let schema = smith_channel::schema(&bodies).expect("bounded bodies");
    let largest = schema.kinds.iter().map(|kind| kind.largest).max().expect("kinds");
    skein_channel::Limits {
        chunk: 4096,
        credential: 0,
        skip: 4096,
        output_bytes: largest.checked_add(8).expect("frame fits"),
        output_frames: 4,
        kinds: u32::try_from(smith_channel::V14.len()).expect("channel kinds fit"),
    }
}

/// A deterministic pair of channels, with independent bytes each way.
pub struct World {
    host: Peer,
    agent: Peer,
    observed: Vec<Observation>,
}

impl World {
    /// Open both halves and deliver the smallest valid Start.
    #[must_use]
    pub fn started() -> World {
        let mut world = World::new(smith_channel::CEILINGS, smith_channel::CEILINGS, StreamMode::Two);
        world.settle();
        world.send_start(smallest_charter());
        world.settle();
        world
    }

    /// Open, start and admit the smallest valid run.
    #[must_use]
    pub fn admitted() -> World {
        let mut world = Self::started();
        world.agent_admits();
        world.settle();
        world
    }

    /// Build both halves with independent receiving limits.
    #[must_use]
    pub fn new(host_bodies: smith_channel::Limits, agent_bodies: smith_channel::Limits, mode: StreamMode) -> World {
        let channel = channel_limits(smith_channel::CEILINGS);
        let host = Peer::host(
            &host::Limits {
                bodies: host_bodies,
                channel,
                start_bytes: u32::try_from(
                    smith_channel::Start::encoded_bound(&host_bodies).expect("fixture Start bound"),
                )
                .expect("fixture frame"),
                ..smith_host_protocol_fixtures::small()
            },
            mode,
        );
        let agent = Peer::agent(
            &agent::Limits {
                bodies: agent_bodies,
                start_bytes: u32::try_from(
                    smith_channel::Start::encoded_bound(&agent_bodies).expect("fixture Start bound"),
                )
                .expect("fixture frame"),
                resume_turns: 256,
                channel,
                endpoints: 1,
                calls: 8,
                turns: 8,
                grants: 8,
                ..smith_protocol_channel_fixtures::small()
            },
            mode,
        );
        World { host, agent, observed: Vec::new() }
    }

    /// Open the two halves at the agent fixture's derived deployment bounds.
    #[must_use]
    pub fn with_agent_limits(limits: agent::Limits, mode: StreamMode) -> World {
        let mut host_limits = {
            let mut fixture_limits = smith_host_protocol_fixtures::small();
            fixture_limits.bodies = limits.bodies;
            fixture_limits.charter = limits.charter;
            fixture_limits.transcript = limits.transcript;
            fixture_limits.endpoints = limits.endpoints;
            fixture_limits.channel = limits.channel;
            fixture_limits.start_bytes = limits.start_bytes;
            fixture_limits.calls = limits.calls;
            fixture_limits
        };
        host_limits.channel.output_bytes = host::output_bytes(&host_limits).expect("host directional frame");
        World { host: Peer::host(&host_limits, mode), agent: Peer::agent(&limits, mode), observed: Vec::new() }
    }

    /// Hold future automatic reads without revoking an outstanding demand.
    pub fn host_holds_reads(&mut self) {
        self.host.host_reads = HostReads::Held;
    }

    /// Demand one host terminal, leaving future automatic reads held.
    pub fn host_reads(&mut self) {
        self.host_holds_reads();
        self.host.read_host();
    }

    /// Observed application demands, excluding opening and control continuation.
    #[must_use]
    pub fn host_read_count(&self) -> u64 {
        self.host.host_read_count
    }

    /// Drive the finite opening until no new bytes remain.
    pub fn settle(&mut self) {
        for _ in 0..1000 {
            self.host.step(&mut self.agent);
            self.agent.step(&mut self.host);
            self.host.observations(&mut self.observed);
            self.agent.observations(&mut self.observed);
        }
    }

    /// End one input stream after exactly this many more wire bytes arrive.
    pub fn cut_agent_input_after(&mut self, bytes: usize) {
        self.agent.cut_after = Some(bytes);
        if bytes == 0 {
            self.agent.incoming_ended = true;
        }
    }

    /// End the host input stream after exactly this many more wire bytes arrive.
    pub fn cut_host_input_after(&mut self, bytes: usize) {
        self.host.cut_after = Some(bytes);
        if bytes == 0 {
            self.host.incoming_ended = true;
        }
    }

    /// Observed bytes each side received from the wire, including opening bytes.
    #[must_use]
    pub fn received_bytes(&self) -> (usize, usize) {
        (self.host.received_bytes, self.agent.received_bytes)
    }

    /// Send one Start with the supplied opaque charter bytes.
    pub fn send_start(&mut self, charter: Box<[u8]>) {
        self.send_start_with_turns(charter, None);
    }

    /// Send a Start carrying saved turn bytes, if present.
    pub fn send_start_with_turns(&mut self, charter: Box<[u8]>, transcript: Option<Box<[Box<[u8]>]>>) {
        self.send_start_with_identity(charter, transcript, None);
    }

    /// Send saved turn bytes and the host's optional stable run identity.
    pub fn send_start_with_identity(
        &mut self,
        charter: Box<[u8]>,
        transcript: Option<Box<[Box<[u8]>]>>,
        identity: Option<smith_domain::run::Identity>,
    ) {
        self.send_start_with_ask(charter, transcript, identity, None);
    }

    /// Send a Start carrying the host's ask for live content.
    pub fn send_start_asking(&mut self, charter: Box<[u8]>, live: Option<smith_host_domain::channel::LiveAsk>) {
        self.send_start_with_ask(charter, None, None, live);
    }

    fn send_start_with_ask(
        &mut self,
        charter: Box<[u8]>,
        transcript: Option<Box<[Box<[u8]>]>>,
        identity: Option<smith_domain::run::Identity>,
        live: Option<smith_host_domain::channel::LiveAsk>,
    ) {
        if let Some(ask) = live {
            self.observed.push(Observation::HostLiveAsked {
                text: ask.text,
                reasoning: ask.reasoning,
                input: ask.input,
            });
        }
        let typed_charter = typed_charter(&charter);
        let typed_transcript = smith_protocol_translate::decode_transcript(
            &smith_protocol_translate::transcript_piece(transcript.as_deref().unwrap_or(&[])).expect("fixture piece"),
            256,
            u32::MAX,
            &smith_transcript::CEILINGS,
            &test_endpoints(),
        )
        .ok()
        .flatten()
        .filter(|value| value.endpoint.is_some() && value.dialect == 0)
        .map(|value| smith_host_domain::Transcript::new(value, u64::MAX).expect("fixture ownership"));
        self.host.raw_start = Some(RawStart { charter, transcript });
        let start = smith_host_domain::channel::Start {
            parts: Box::default(),
            tell_parts: false,
            live,
            messages: Box::default(),
            logical_run: skein_lib::Token::new(1),
            identity,
            activation: 1,
            workspace: None,
            charter: typed_charter,
            transcript: typed_transcript,
            answered: Box::default(),
            directories: Box::default(),
            grants: Box::default(),
        };
        self.send_domain_start(
            start,
            smith_host_domain::channel::Window { turns: 1, bytes: 1_000_000_000 },
            smith_host_protocol::Values { paths: Box::default(), credentials: Box::default() },
        );
    }

    /// Route the host domain's observed first Send through the host protocol half.
    pub fn send_domain_start(
        &mut self,
        start: smith_host_domain::channel::Start,
        window: smith_host_domain::channel::Window,
        values: smith_host_protocol::Values,
    ) {
        self.observed.push(Observation::HostStarted);
        if let Half::Host(host) = &mut self.host.half {
            host.send_start(
                start,
                window,
                values,
                skein_lib::Token::new(2),
                &mut self.host.host_events,
                &mut self.host.below,
            )
            .expect("bounded Start");
        }
    }

    /// Send one Start with a mount, a saved host decision and a grant value.
    pub fn send_start_with_context(&mut self, charter: Box<[u8]>, reply: smith_host_domain::SavedReply) {
        self.send_start_with_context_and_turns(charter, reply, None);
    }

    /// Send one resumed Start with saved turns and a later host decision.
    pub fn send_start_with_context_and_turns(
        &mut self,
        charter: Box<[u8]>,
        reply: smith_host_domain::SavedReply,
        transcript: Option<Box<[Box<[u8]>]>>,
    ) {
        self.observed.push(Observation::HostStarted);
        let typed_charter = typed_charter(&charter);
        let typed_transcript = smith_protocol_translate::decode_transcript(
            &smith_protocol_translate::transcript_piece(transcript.as_deref().unwrap_or(&[])).expect("fixture piece"),
            256,
            u32::MAX,
            &smith_transcript::CEILINGS,
            &test_endpoints(),
        )
        .ok()
        .flatten()
        .filter(|value| value.endpoint.is_some() && value.dialect == 0)
        .map(|value| smith_host_domain::Transcript::new(value, u64::MAX).expect("fixture ownership"));
        self.host.raw_start = Some(RawStart { charter, transcript });
        let start = smith_host_domain::channel::Start {
            parts: Box::default(),
            tell_parts: false,
            live: None,
            messages: Box::default(),
            logical_run: skein_lib::Token::new(1),
            identity: None,
            activation: 7,
            workspace: Some(skein_lib::Token::new(2)),
            charter: typed_charter,
            transcript: typed_transcript,
            answered: Box::from([smith_host_domain::channel::AnsweredCall {
                name: smith_host_domain::channel::CallName { activation: 6, completion: 1, position: 0 },
                tool: Box::from(*b"check"),
                reply,
            }]),
            directories: Box::from([smith_host_domain::channel::Directory {
                results: None,
                hooks: None,
                host: Box::from(b"/host".as_slice()),
                root: Token::new(1),
                name: Box::from(*b"src"),
                writable: true,
                git: true,
                conflicts: Box::default(),
            }]),
            grants: Box::from([smith_host_domain::channel::Grant {
                account: 3,
                generation: 4,
                valid: skein_lib::Duration::from_nanos(5),
                form: smith_host_domain::Form::Credential(smith_host_domain::Scheme::Bearer),
            }]),
        };
        if let Half::Host(host) = &mut self.host.half {
            host.send_start(
                start,
                smith_host_domain::channel::Window { turns: 2, bytes: 1_000_000_000 },
                smith_host_protocol::Values {
                    paths: Box::from([Box::from(*b"/tmp/src")]),
                    credentials: Box::from([initial_grant()]),
                },
                skein_lib::Token::new(2),
                &mut self.host.host_events,
                &mut self.host.below,
            )
            .expect("bounded Start");
        }
    }

    /// Supply a truncated Start body inside a valid channel frame.
    pub fn agent_hears_malformed_start(&mut self) {
        let mut frame = skein_channel::frame_writer(0x0100, 2).expect("bounded Start frame");
        frame.put(&[0, 1]).expect("measured body");
        let frame = frame.finish().expect("complete frame");
        self.agent.incoming.extend(frame.bytes().iter().copied());
    }

    /// Have the scripted domain admit the Start and park without a turn.
    pub fn agent_admits_and_parks(&mut self) {
        if let Half::Agent(agent) = &mut self.agent.half {
            agent
                .send_admitted(skein_lib::Token::new(3), &mut self.agent.agent_events, &mut self.agent.below)
                .expect("bounded admitted");
            agent
                .send_answer(
                    skein_lib::Time::ZERO,
                    smith_domain::run::Answer::Parked { budget: None, spent: smith_domain::run::Spend::ZERO, turns: 0 },
                    None,
                    Box::default(),
                    skein_lib::Token::new(4),
                    &mut self.agent.agent_events,
                    &mut self.agent.below,
                )
                .expect("bounded answer");
        }
    }

    /// Have the admitted scripted domain park after its effects settle.
    pub fn agent_parks(&mut self) {
        self.agent_answers(smith_domain::run::Answer::Parked {
            budget: None,
            spent: smith_domain::run::Spend::ZERO,
            turns: 0,
        });
    }

    /// Send one observed typed domain answer through the agent half.
    pub fn agent_answers(&mut self, answer: smith_domain::run::Answer) {
        self.agent_answers_with_fence(answer, None);
    }

    /// Send the final fence with its one observed domain terminal.
    pub fn agent_answers_with_fence(&mut self, answer: smith_domain::run::Answer, read: Option<Token>) {
        self.agent_answers_with_work(answer, read, Box::default());
    }

    /// Send the final answer with the commands its end cut short.
    pub fn agent_answers_with_work(
        &mut self,
        answer: smith_domain::run::Answer,
        read: Option<Token>,
        cut_short: Box<[Box<[u8]>]>,
    ) {
        if let Half::Agent(agent) = &mut self.agent.half {
            agent
                .send_answer(
                    skein_lib::Time::ZERO,
                    answer,
                    read,
                    cut_short,
                    skein_lib::Token::new(33),
                    &mut self.agent.agent_events,
                    &mut self.agent.below,
                )
                .expect("bounded parked answer");
        }
    }

    /// Have the scripted domain admit without ending the run.
    pub fn agent_admits(&mut self) {
        if let Half::Agent(agent) = &mut self.agent.half {
            agent
                .send_admitted(skein_lib::Token::new(3), &mut self.agent.agent_events, &mut self.agent.below)
                .expect("bounded admitted");
        }
    }

    /// Tell one observed run refusal through the agent half.
    pub fn agent_refuses_message(&mut self, name: Token, reason: smith_domain::run::MessageRefusal) {
        if let Half::Agent(agent) = &mut self.agent.half {
            agent
                .send_message_refused(name, reason, Token::new(34), &mut self.agent.agent_events, &mut self.agent.below)
                .expect("bounded message refusal");
        }
    }

    /// Relay one named message through the host's half.
    pub fn send_message(&mut self, name: skein_lib::Token, label: Box<[u8]>, text: Box<[u8]>, finish_requested: bool) {
        if let Half::Host(host) = &mut self.host.half {
            host.send_message(
                smith_host_domain::Message { finish_requested, name, label, text },
                skein_lib::Token::new(5),
                &mut self.host.host_events,
                &mut self.host.below,
            )
            .expect("bounded message");
        }
    }

    /// Tell the host that the run waits after its latest read message.
    pub fn agent_waits(&mut self, read: Option<skein_lib::Token>) {
        if let Half::Agent(agent) = &mut self.agent.half {
            agent
                .send_waiting(read, skein_lib::Token::new(6), &mut self.agent.agent_events, &mut self.agent.below)
                .expect("bounded waiting");
        }
    }

    /// Try to leave a termination signal to the admitted host.
    pub fn agent_signalled(&mut self, signal: smith_channel::Signal, from: Option<u32>) -> bool {
        if let Half::Agent(agent) = &mut self.agent.half {
            return agent
                .send_signalled(
                    smith_channel::Signalled { signal, from },
                    Token::new(31),
                    &mut self.agent.agent_events,
                    &mut self.agent.below,
                )
                .is_ok();
        }
        false
    }

    /// Tell the host that one command runs on beside main.
    pub fn agent_background(&mut self, number: u32, description: Option<Box<[u8]>>) {
        if let Half::Agent(agent) = &mut self.agent.half {
            agent
                .send_background(
                    number,
                    description,
                    Token::new(34),
                    &mut self.agent.agent_events,
                    &mut self.agent.below,
                )
                .expect("bounded background notice");
        }
    }

    /// Tell the host that a background command ended.
    pub fn agent_background_ended(&mut self, number: u32) {
        if let Half::Agent(agent) = &mut self.agent.half {
            agent
                .send_background_ended(number, Token::new(35), &mut self.agent.agent_events, &mut self.agent.below)
                .expect("bounded background end notice");
        }
    }

    /// Tell the host that checks begin with this progress extension.
    pub fn agent_starts_long(&mut self, operation: smith_domain::Operation, span: skein_lib::Duration) {
        if let Half::Agent(agent) = &mut self.agent.half {
            agent
                .send_long(
                    operation,
                    span,
                    skein_lib::Token::new(26),
                    &mut self.agent.agent_events,
                    &mut self.agent.below,
                )
                .expect("bounded long span");
        }
    }

    /// Try to end one observed open span; false means an ordering refusal.
    pub fn agent_try_ends_long(&mut self) -> bool {
        if let Half::Agent(agent) = &mut self.agent.half {
            return agent
                .send_long_done(skein_lib::Token::new(27), &mut self.agent.agent_events, &mut self.agent.below)
                .is_ok();
        }
        false
    }

    /// Tell the host that one begun span has ended.
    pub fn agent_ends_long(&mut self) {
        assert!(self.agent_try_ends_long(), "one begun span owns the terminal");
    }

    /// Offer one content-free domain fact through the agent's bounded output.
    pub fn agent_sends_fact(&mut self, fact: &smith_domain::Fact, started: skein_lib::Time) -> bool {
        if let Half::Agent(agent) = &mut self.agent.half {
            return agent
                .send_fact(
                    fact,
                    started,
                    skein_lib::Token::new(30),
                    &mut self.agent.agent_events,
                    &mut self.agent.below,
                )
                .expect("bounded fact");
        }
        false
    }

    /// Offer one live piece through the real agent half.
    pub fn agent_sends_live(
        &mut self,
        turn: u32,
        retry: u32,
        offset: u64,
        kind: agent::PieceKind<'_>,
        bytes: &[u8],
    ) -> bool {
        if let Half::Agent(agent) = &mut self.agent.half {
            return agent
                .send_live(
                    agent::Piece { turn, retry, offset, kind, bytes },
                    Token::new(33),
                    &mut self.agent.agent_events,
                    &mut self.agent.below,
                )
                .expect("bounded piece");
        }
        false
    }

    /// Live bytes dropped at the channel boundary.
    #[must_use]
    pub fn lost_live_bytes(&self) -> u64 {
        if let Half::Agent(agent) = &self.agent.half {
            return agent.lost_live_bytes();
        }
        0
    }

    /// Projectable facts omitted by phase or reserved output room.
    #[must_use]
    pub fn lost_facts(&self) -> u64 {
        if let Half::Agent(agent) = &self.agent.half {
            return agent.lost_facts();
        }
        0
    }

    /// Have the scripted domain tell one concrete turn to the host.
    pub fn agent_tells_turn(
        &mut self,
        number: u32,
        read: Option<skein_lib::Token>,
        turn: &smith_domain_session::record::Turn,
    ) {
        self.try_agent_tells_turn(number, read, turn).expect("bounded turn");
    }

    /// Attempt a scripted turn while the host may still hold all its credit.
    /// # Errors
    /// Returns the channel's flow-control or encoding error.
    pub fn try_agent_tells_turn(
        &mut self,
        number: u32,
        read: Option<skein_lib::Token>,
        turn: &smith_domain_session::record::Turn,
    ) -> Result<(), agent::Error> {
        if let Half::Agent(agent) = &mut self.agent.half {
            let mut spent = smith_domain::run::Spend::ZERO;
            spent.units = turn.spent;
            agent.send_turn(
                number,
                read,
                spent,
                turn.kind.opens_window(),
                turn,
                skein_lib::Token::new(28),
                &mut self.agent.agent_events,
                &mut self.agent.below,
            )?;
        }
        Ok(())
    }

    /// Have the scripted host acknowledge its exact durable turn.
    pub fn host_acknowledges(&mut self, turn: u32) {
        if let Half::Host(host) = &mut self.host.half {
            host.send_acknowledge(turn, skein_lib::Token::new(29), &mut self.host.host_events, &mut self.host.below)
                .expect("bounded acknowledgement");
        }
    }

    /// Send the host's renewal availability to the agent half.
    pub fn host_renewals(&mut self, held: bool) {
        if let Half::Host(host) = &mut self.host.half {
            host.send_renewals(held, skein_lib::Token::new(40), &mut self.host.host_events, &mut self.host.below)
                .expect("renewals on a live channel");
        }
    }

    /// Refresh one service-owned credential under a new generation.
    pub fn host_refreshes_grant(
        &mut self,
        account: u32,
        generation: u64,
        credential: smith_protocol_translate::GrantValue,
    ) {
        if let Half::Host(host) = &mut self.host.half {
            host.send_grant(
                smith_host_domain::channel::Grant {
                    account,
                    generation,
                    valid: skein_lib::Duration::from_nanos(50),
                    form: smith_host_protocol::grant_form(&credential).expect("refresh value has a form"),
                },
                credential,
                skein_lib::Token::new(32),
                &mut self.host.host_events,
                &mut self.host.below,
            )
            .expect("bounded grant");
        }
    }

    /// Read the agent half's credential table as a service would during LLM preparation.
    #[must_use]
    pub fn agent_grant_value(&self, account: u32, generation: u64) -> Option<smith_protocol_translate::GrantValue> {
        if let Half::Agent(agent) = &self.agent.half {
            let name = smith_domain::GrantName { account, generation };
            return agent.grant_value(name).cloned();
        }
        None
    }

    /// Forward one provider rejection from the scripted agent domain.
    pub fn agent_reports_unauthorized(&mut self, account: u32, generation: u64) {
        if let Half::Agent(agent) = &mut self.agent.half {
            agent
                .send_unauthorized(
                    smith_domain::GrantName { account, generation },
                    skein_lib::Token::new(34),
                    &mut self.agent.agent_events,
                    &mut self.agent.below,
                )
                .expect("bounded rejected notice");
        }
    }

    /// Forward one allowance observation from the scripted agent domain.
    pub fn agent_reports_usage(&mut self, account: u32, window: smith_domain::UsageWindow) {
        if let Half::Agent(agent) = &mut self.agent.half {
            agent
                .send_usage(account, window, Token::new(39), &mut self.agent.agent_events, &mut self.agent.below)
                .expect("bounded usage notice");
        }
    }

    /// Forward one account cooldown from the scripted agent domain.
    pub fn agent_reports_limited(&mut self, account: u32, reset: Option<skein_lib::Duration>) {
        if let Half::Agent(agent) = &mut self.agent.half {
            agent
                .send_limited(
                    account,
                    reset,
                    skein_lib::Token::new(35),
                    &mut self.agent.agent_events,
                    &mut self.agent.below,
                )
                .expect("bounded exhaustion notice");
        }
    }

    /// Forward one bounded account refusal from the scripted agent.
    pub fn agent_reports_refused(&mut self, account: u32, code: &[u8], reason: &[u8]) {
        if let Half::Agent(agent) = &mut self.agent.half {
            agent
                .send_refused(
                    account,
                    code,
                    reason,
                    Token::new(37),
                    &mut self.agent.agent_events,
                    &mut self.agent.below,
                )
                .expect("bounded refused notice");
        }
    }

    /// Ask the agent to finish its current turn, once before cancellation.
    pub fn host_drains(&mut self) {
        if let Half::Host(host) = &mut self.host.half {
            host.send_drain(None, skein_lib::Token::new(38), &mut self.host.host_events, &mut self.host.below)
                .expect("one drain before cancel");
        }
    }

    /// Ask the admitted agent to cancel once.
    pub fn host_cancels(&mut self) {
        if let Half::Host(host) = &mut self.host.half {
            host.send_cancel(skein_lib::Token::new(36), &mut self.host.host_events, &mut self.host.below)
                .expect("one cancel");
        }
    }

    /// Make the agent's next output-room operation fail without ending input.
    pub fn agent_next_write_fails(&mut self) {
        self.agent.fail_next_write = true;
    }

    /// Have the scripted domain relay a declared host tool under a durable name.
    pub fn agent_calls_host(&mut self, name: smith_domain::run::CallName, relay: smith_domain::run::RelayName) {
        if let Half::Agent(agent) = &mut self.agent.half {
            agent
                .send_host_call(
                    skein_lib::Time::ZERO,
                    name,
                    relay,
                    Box::from(*b"check"),
                    smith_domain::run::HostEffect::Read,
                    smith_domain::run::HostInput::attested(Box::from(*b"{}")).expect("attested object"),
                    skein_lib::Time::from_nanos(100),
                    skein_lib::Token::new(20),
                    &mut self.agent.agent_events,
                    &mut self.agent.below,
                )
                .expect("bounded host call");
            self.observed.push(Observation::AgentIssuedCall {
                name: smith_host_domain::channel::CallName {
                    activation: name.activation,
                    completion: name.completion,
                    position: name.position,
                },
            });
        }
    }

    /// Have the scripted domain submit checked change fields for delivery.
    pub fn agent_delivers(&mut self, name: smith_domain::run::CallName, owner: skein_lib::Token) {
        if let Half::Agent(agent) = &mut self.agent.half {
            agent
                .send_delivery(
                    skein_lib::Time::ZERO,
                    name,
                    owner,
                    smith_domain::run::outcome::Change {
                        fields: Box::from([smith_domain::run::outcome::Field {
                            name: Box::from(*b"title"),
                            value: Box::from(*b"Fix"),
                        }]),
                    },
                    skein_lib::Time::from_nanos(100),
                    skein_lib::Token::new(23),
                    &mut self.agent.agent_events,
                    &mut self.agent.below,
                )
                .expect("bounded delivery call");
            self.observed.push(Observation::AgentIssuedCall {
                name: smith_host_domain::channel::CallName {
                    activation: name.activation,
                    completion: name.completion,
                    position: name.position,
                },
            });
        }
    }

    /// Withdraw the scripted live relay while its terminal remains owed.
    pub fn agent_withdraws(&mut self, relay: smith_domain::run::RelayName) {
        if let Half::Agent(agent) = &mut self.agent.half {
            agent
                .send_withdraw(relay, skein_lib::Token::new(21), &mut self.agent.agent_events, &mut self.agent.below)
                .expect("bounded withdraw");
        }
    }

    /// Have the scripted host settle one live call through its half.
    pub fn host_answers(&mut self, call: skein_lib::Token, reply: smith_host_domain::channel::Reply) {
        if let Half::Host(host) = &mut self.host.half {
            host.send_reply(call, reply, skein_lib::Token::new(22), &mut self.host.host_events, &mut self.host.below)
                .expect("bounded host answer");
            self.observed.push(Observation::HostSettledCall { call });
        }
    }

    /// Opening results in wire order.
    #[must_use]
    pub fn observations(&self) -> &[Observation] {
        &self.observed
    }

    /// Take the typed last word for a real host domain or a boundary assertion.
    pub fn take_host_answer(&mut self) -> Option<smith_host_domain::channel::Answer> {
        self.host.host_answer.take()
    }

    /// Take the agent protocol half's translated Start for the real agent domain.
    pub fn take_agent_start(&mut self) -> Option<Box<smith_protocol_translate::DecodedStart>> {
        self.agent.agent_start.take()
    }
}

/// Decode fixture policy for the typed host boundary; malformed wire fixtures use a neutral fallback.
#[must_use]
pub fn typed_charter(bytes: &[u8]) -> smith_host_domain::Charter {
    let value = smith_protocol_translate::decode_charter(bytes, &smith_charter::CEILINGS, &test_endpoints())
        .unwrap_or_else(|_| {
            smith_protocol_translate::decode_charter(&smallest_charter(), &smith_charter::CEILINGS, &test_endpoints())
                .expect("fallback fixture policy")
        });
    smith_host_domain::Charter::new(value, u64::MAX).expect("fixture ownership")
}

/// Decode a valid history fixture before a typed host Start.
#[must_use]
pub fn typed_transcript(bytes: &[Box<[u8]>]) -> Option<smith_host_domain::Transcript> {
    smith_protocol_translate::decode_transcript(
        &smith_protocol_translate::transcript_piece(bytes).expect("fixture piece"),
        256,
        u32::MAX,
        &smith_transcript::CEILINGS,
        &test_endpoints(),
    )
    .expect("typed fixture history")
    .map(|value| smith_host_domain::Transcript::new(value, u64::MAX).expect("fixture ownership"))
}

/// One concrete first turn shared by channel stories.
#[must_use]
pub fn window_turn_fixture() -> smith_domain_session::record::Turn {
    use smith_domain_session::{llm, record};
    let affinity = llm::Affinity { key: [0; 16], thread: 0 };
    smith_domain_session_fixtures::turn(
        b"model".as_slice().into(),
        record::Kind::First(Box::new(record::Opener {
            system: None,
            affinity,
            account: None,
            backend: record::Backend::Direct,
        })),
        Box::new([llm::Message {
            role: llm::Role::User,
            content: Box::new([llm::Block::Text { text: b"the task and summary".as_slice().into(), replay: None }]),
        }]),
    )
}

fn smallest_charter() -> Box<[u8]> {
    use skein_lib::{Duration, List};
    use smith_charter as c;

    let families = c::Families { inspect: false, modify: false, shell: false, agents: false };
    let tools =
        c::Tools { families, wait: false, deliver: None, save: false, host: List::with_capacity(0), contract: 0 };
    let contract = c::Contract { report: None, verdicts: List::with_capacity(0), change: None, failure: None };
    let reserve = c::Reserve { turns: 0, time: Duration::ZERO };
    let budget = c::Budget { turns: 0, spend: 0, time: Duration::ZERO, reserve };
    let prices = c::Prices { input: 0, cached: 0, cache_write: None, output: 0, unit: 0 };
    let main = c::Llm {
        context_reference: None,
        endpoint: Box::default(),
        account: None,
        model: Box::default(),
        effort: None,
        speed: None,
        window: 0,
        output: 0,
        prices,
    };
    let charter = c::Charter {
        instructions: Box::default(),
        brief: List::with_capacity(0),
        tools,
        contract,
        conventions: None,
        budget,
        main,
        models: List::with_capacity(0),
        waiting: Duration::ZERO,
        resume: false,
        mode: c::Mode::Finite,
        conversation: false,
        check_timeout: None,
        more: None,
    };
    charter.encode(&c::CEILINGS).expect("bounded charter")
}

#[cfg(test)]
mod parts_tests;

#[cfg(test)]
mod read_tests {
    use super::*;
    use skein_channel::{Control, control_frame};

    #[test]
    fn channel_controls_continue_the_same_application_read() {
        let mut world = World::new(smith_channel::CEILINGS, smith_channel::CEILINGS, StreamMode::Two);
        world.host_holds_reads();
        world.settle();
        world.send_start(smallest_charter());
        world.settle();
        let limits = channel_limits(smith_channel::CEILINGS);
        for control in [Control::Ping, Control::Unsupported { kind: 0x010f }] {
            let frame = control_frame(&control, &limits).expect("bounded channel control");
            world.host.incoming.extend(frame.bytes().iter().copied());
        }
        world.agent_admits();
        world.host_reads();
        world.settle();
        assert_eq!(world.host_read_count(), 1, "controls continue the existing demand");
        assert_eq!(world.observations().iter().filter(|event| **event == Observation::HostAdmitted).count(), 1);
        world.agent_waits(None);
        world.settle();
        assert!(!world.observations().contains(&Observation::HostWaiting { read: None }));
        world.host_reads();
        world.settle();
        assert_eq!(world.host_read_count(), 2);
        assert_eq!(
            world.observations().iter().filter(|event| **event == Observation::HostWaiting { read: None }).count(),
            1
        );
    }

    #[test]
    fn clean_eof_between_reads_answers_the_next_read_once() {
        let mut world = World::new(smith_channel::CEILINGS, smith_channel::CEILINGS, StreamMode::Two);
        world.host_holds_reads();
        world.settle();
        world.host.receive(LowerEvent::Read(stream::Up::End));
        world.settle();
        assert_eq!(world.host_read_count(), 0);
        assert!(!world.observations().iter().any(|event| matches!(event, Observation::HostEnded(_))));
        world.host_reads();
        world.host.receive(LowerEvent::Read(stream::Up::End));
        world.settle();
        assert_eq!(world.host_read_count(), 1);
        assert_eq!(
            world.observations().iter().filter(|event| **event == Observation::HostEnded(Closed::Stream)).count(),
            1
        );
    }
    fn inject_agent(world: &mut World, body: smith_channel::Body) {
        let frame = smith_channel::frame(body).expect("bounded scripted peer frame");
        world.agent.incoming.extend(frame.bytes().iter().copied());
        world.settle();
    }

    #[test]
    fn a_second_cancel_is_refused_without_a_second_terminal() {
        let mut world = World::started();
        for _ in 0..2 {
            let record = smith_channel::Cancel {};
            inject_agent(&mut world, smith_channel::Body::Cancel(record));
        }
        assert_eq!(world.observations().iter().filter(|event| **event == Observation::AgentCancel).count(), 1);
        assert_eq!(world.observations().iter().filter(|event| matches!(event, Observation::AgentEnded(_))).count(), 1);
    }

    #[test]
    fn answered_turn_credit_accepts_a_late_acknowledgement() {
        let mut world = World::admitted();
        world.agent_tells_turn(1, None, &window_turn_fixture());
        world.settle();
        world.agent_parks();
        world.settle();
        let record = smith_channel::Acknowledge { number: 1 };
        inject_agent(&mut world, smith_channel::Body::Acknowledge(record));
        assert_eq!(
            world.observations().iter().filter(|event| **event == Observation::AgentAcknowledged { turn: 1 }).count(),
            1
        );
    }

    #[test]
    fn a_cancel_before_start_is_refused_without_reaching_the_service() {
        let mut world = World::new(smith_channel::CEILINGS, smith_channel::CEILINGS, StreamMode::Two);
        world.settle();
        let record = smith_channel::Cancel {};
        inject_agent(&mut world, smith_channel::Body::Cancel(record));
        assert!(!world.observations().contains(&Observation::AgentCancel));
        assert_eq!(world.observations().iter().filter(|event| matches!(event, Observation::AgentEnded(_))).count(), 1);
    }

    #[test]
    fn drain_crosses_both_halves_before_or_after_admission_then_cancel_follows() {
        for admitted in [false, true] {
            let mut world = if admitted { World::admitted() } else { World::started() };
            world.host_drains();
            world.settle();
            assert_eq!(world.observations().iter().filter(|event| **event == Observation::AgentDrain).count(), 1);
            if let Half::Host(host) = &mut world.host.half {
                assert!(
                    host.send_drain(None, Token::new(39), &mut world.host.host_events, &mut world.host.below).is_err()
                );
            }
            world.host_cancels();
            world.settle();
            assert_eq!(world.observations().iter().filter(|event| **event == Observation::AgentCancel).count(), 1);
            let record = smith_channel::Drain { grace: None };
            inject_agent(&mut world, smith_channel::Body::Drain(record));
            assert_eq!(world.observations().iter().filter(|event| **event == Observation::AgentDrain).count(), 1);
            assert!(world.observations().iter().any(|event| matches!(event, Observation::AgentEnded(_))));
        }
    }

    #[test]
    fn a_second_wire_drain_is_a_rule_fault() {
        let mut world = World::started();
        for _ in 0..2 {
            let record = smith_channel::Drain { grace: None };
            inject_agent(&mut world, smith_channel::Body::Drain(record));
        }
        assert_eq!(world.observations().iter().filter(|event| **event == Observation::AgentDrain).count(), 1);
        assert!(world.observations().iter().any(|event| matches!(event, Observation::AgentEnded(_))));
    }
}
