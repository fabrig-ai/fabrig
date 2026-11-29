//! Volatile host state and the engine's half of the hosts' port
//! (`jig/docs/design/domain/engine/vocabulary.md`, 2.7).

use super::{
    Out, Peer, Resume,
    host::{Assembled, Channel, Down, In, Job},
};
use crate::{Assignment, Core, Event, Limits, SettledCall};
use alloc::boxed::Box;
use jig_domain_contract::{Ask, requests};
use jig_domain_fleet as fleet;
use jig_domain_link as wire;
use payload::Payload;
use skein_lib::{Map, Queue, ReplyTo, Token};

pub(super) mod calls;
mod down;
mod payload;

pub(super) const RESUME_START: u64 = 1_u64 << 63_u32;
// A task refusal can name a root continuation or a host payload.
const PAYLOAD_NAMESPACE: u8 = 15;

/// The host-side configuration and the port's volatile state.
#[derive(Hash, Debug)]
pub(crate) struct State {
    pub(crate) versions: u32,
    pub(super) port: Link,
}

impl State {
    pub(crate) fn new(limits: &Limits) -> Self {
        Self { versions: limits.settings.versions, port: Link::new(limits) }
    }

    pub(crate) const fn transcript_bytes(&self) -> u64 {
        self.port.bytes
    }
}

#[derive(Hash, Debug)]
pub(super) struct Link {
    runs: Map<u64, Box<Assignment>>,
    jobs: Map<u64, Box<Job>>,
    payloads: Map<Token, Payload>,
    receipts: Map<Token, Map<Token, Token>>,
    next_payload: u64,
    bytes: u64,
    pieces_dropped: u64,
    channels: Map<Token, ()>,
    continuations: Map<Token, (Continuation, u64)>,
    next_resume: u64,
}

#[derive(Hash, Debug)]
pub(super) enum Continuation {
    Fleet(fleet::Event),
    Relay { to: ReplyTo, call: SettledCall },
}

impl Link {
    pub(super) fn new(limits: &Limits) -> Self {
        Self {
            runs: Map::with_capacity(limits.tasks.tasks),
            jobs: Map::with_capacity(limits.tasks.tasks),
            // Terminals complete admitted work; the fleet limits new turns and parts.
            payloads: Map::uncapped(),
            receipts: Map::uncapped(),
            next_payload: 1,
            bytes: 0,
            pieces_dropped: 0,
            channels: Map::uncapped(),
            continuations: Map::uncapped(),
            // The start script numbers its continuations up from one.
            next_resume: RESUME_START,
        }
    }

    pub(super) const fn pieces_dropped(&self) -> u64 {
        self.pieces_dropped
    }

    fn connected(&self, channel: Token) -> bool {
        self.channels.contains_key(&channel)
    }

    fn retain(&mut self, value: Payload) -> Token {
        let token = Token::tagged(PAYLOAD_NAMESPACE, self.next_payload).expect("host payload names");
        self.next_payload = self.next_payload.checked_add(1).expect("host payload names");
        self.bytes = self.bytes.checked_add(value.bytes()).expect("retained host bytes fit u64");
        assert!(self.payloads.insert(token, value).expect("uncapped host payloads").is_none(), "fresh payload name");
        token
    }

    fn release_bytes(&mut self, bytes: u64) {
        self.bytes = self.bytes.checked_sub(bytes).expect("released bytes were retained");
    }

    fn take(&mut self, token: Token) -> Option<Payload> {
        let payload = self.payloads.remove(&token)?;
        self.release_bytes(payload.bytes());
        Some(payload)
    }

    fn keep_receipt(&mut self, channel: Token, payload: Token, receipt: Token) {
        if !self.receipts.contains_key(&channel) {
            self.receipts.insert(channel, Map::uncapped()).expect("uncapped receipt channels");
        }
        let receipts = self.receipts.get_mut(&channel).expect("receipt channel");
        receipts.insert(payload, receipt).expect("one receipt per answer");
    }

    fn take_receipt(&mut self, channel: Token, payload: Token) -> Option<Token> {
        let receipts = self.receipts.get_mut(&channel)?;
        let receipt = receipts.remove(&payload);
        if receipts.is_empty() {
            self.receipts.remove(&channel);
        }
        receipt
    }

    fn drop_receipt(&mut self, channel: Token, payload: Token, out: &mut Queue<Out>) {
        if let Some(receipt) = self.take_receipt(channel, payload) {
            dropped(channel, receipt, out);
        }
    }

    fn disconnect(&mut self, channel: Token, out: &mut Queue<Out>) {
        self.channels.remove(&channel);
        if let Some(receipts) = self.receipts.remove(&channel) {
            // A retained fleet answer can still be adopted, but the application
            // no longer owes any parts for this link.
            for (_, &receipt) in &receipts {
                dropped(channel, receipt, out);
            }
        }
    }

    fn hold(&mut self, event: fleet::Event, out: &mut Queue<Out>) {
        self.hold_counted(event, 0, out);
    }

    fn hold_counted(&mut self, event: fleet::Event, bytes: u64, out: &mut Queue<Out>) {
        self.keep(Continuation::Fleet(event), bytes, out);
    }

    fn hold_answer(&mut self, to: ReplyTo, call: SettledCall, out: &mut Queue<Out>) {
        let bytes = call.owned_bytes().expect("a bounded call's owned bytes");
        self.keep(Continuation::Relay { to, call }, bytes, out);
    }

    fn keep(&mut self, continuation: Continuation, bytes: u64, out: &mut Queue<Out>) {
        let token = Token::new(self.next_resume);
        self.next_resume = self.next_resume.checked_add(1).expect("host continuation names");
        self.bytes = self.bytes.checked_add(bytes).expect("held continuation bytes fit u64");
        assert!(
            self.continuations.insert(token, (continuation, bytes)).expect("uncapped host continuations").is_none(),
            "fresh continuation name"
        );
        out.push(Out::Held(Peer::Resume(Resume(token))));
    }

    pub(super) fn resume(&mut self, token: Token) -> Option<Continuation> {
        let (continuation, bytes) = self.continuations.remove(&token)?;
        self.release_bytes(bytes);
        Some(continuation)
    }
}

fn dropped(channel: Token, receipt: Token, out: &mut Queue<Out>) {
    out.push(Out::Now(Peer::Host(Channel(channel), Down::Dropped { receipt })));
}

pub(super) fn input(link: &mut Link, Channel(channel): Channel, input: In, out: &mut Queue<Out>) -> Option<Event> {
    let event = match input {
        In::Hello { worker, hello } => {
            link.channels.insert(channel, ()).expect("uncapped links");
            fleet::Event::Hello { channel, worker, hello }
        }
        In::Lost => {
            link.disconnect(channel, out);
            fleet::Event::Lost { channel }
        }
        In::Mismatch => fleet::Event::Mismatch { channel },
        In::Call(_) | In::Ask(_) => unreachable!("decoded calls and asks use their own ports"),
        In::Up(up) => return payload::up(link, channel, up, None, out),
        In::Receipted { up, receipt, invalid } => {
            return payload::up(link, channel, up, Some(payload::Receipt { receipt, invalid }), out);
        }
        In::Answer { payload, end, saved, invalid_saved } => {
            return payload::result(link, channel, payload, end, saved, invalid_saved);
        }
    };
    Some(Event::Fleet(event))
}

pub(super) fn assembled(link: &mut Link, input: Assembled) -> Event {
    Event::Fleet(match input {
        Assembled::Run { assignment, workstream, kinds, version } => {
            let task = assignment.task;
            let run = Token::new(task);
            let attempt = Token::new(assignment.attempt);
            let placement = assignment.run.placement;
            let grants = assignment.grants.clone();
            link.runs.insert(task, assignment).expect("one assembled run per claim");
            fleet::Event::Start {
                placement: Some(placement),
                grants,
                reply_to: ReplyTo::new(run),
                run,
                attempt,
                workstream,
                assignment: fleet::Assignment { turns: run, answered: run },
                kinds,
                version,
            }
        }
        Assembled::Job(job) => {
            let task = job.task;
            let run = Token::new(task);
            let attempt = Token::new(job.attempt);
            let bound = wire::JobBound {
                kind: job.kind,
                spec: u32::try_from(job.spec.len()).expect("validated job spec"),
                result: job.result,
                deadline: job.deadline,
            };
            let workstream = job.workstream;
            link.jobs.insert(task, job).expect("one assembled job per claim");
            fleet::Event::StartJob { reply_to: ReplyTo::new(run), run, attempt, workstream, job: bound, adopt: false }
        }
    })
}

/// Fence the decoded ask without retaining a call or making a decision.
pub(super) fn ask(core: &mut Core, channel: Channel, ask: super::host::Ask, out: &mut Queue<Out>) {
    use super::host::Asked;

    core.start_input();
    let super::host::Ask { run, attempt, number, decoded } = ask;
    if core.start_failure().is_none() && core.fleet.owns_attempt(channel.0, run, attempt) {
        match decoded {
            Asked::Staged { connector, owner } => {
                out.push(Out::Ask(
                    connector,
                    Ask::Requests(requests::Ask::Asked { owner, channel: channel.0, run, attempt, number }),
                ));
            }
            Asked::Answered(answer) => send_asked(channel, run, attempt, number, answer, out),
        }
        return;
    }
    send_asked(channel, run, attempt, number, wire::AskAnswer::Refused, out);
    match decoded {
        Asked::Staged { connector, owner } => {
            out.push(Out::Ask(connector, Ask::Requests(requests::Ask::Drop { owner })));
        }
        Asked::Answered(_) => {}
    }
}

fn send_asked(
    channel: Channel,
    run: Token,
    attempt: Token,
    number: u64,
    answer: wire::AskAnswer,
    out: &mut Queue<Out>,
) {
    out.push(Out::Now(Peer::Host(channel, Down::Link(wire::LinkDown::Asked { run, attempt, number, answer }))));
}

pub(super) use down::{held, now};
