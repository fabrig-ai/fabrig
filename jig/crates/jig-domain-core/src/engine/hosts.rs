//! Volatile host state and the engine's half of the hosts' port
//! (`jig/docs/design/domain/engine/vocabulary.md`, 2.7).

use super::{
    Out, Peer, Resume,
    host::{Assembled, Channel, Down, Hosting, In, Job},
};
use crate::{Assignment, Event, Limits, SettledCall};
use alloc::boxed::Box;
use jig_domain_fleet as fleet;
use jig_domain_link as wire;
use payload::Payload;
use skein_lib::{Map, Queue, ReplyTo, Token};

mod down;
mod payload;

pub(super) const RESUME_START: u64 = 1_u64 << 63_u32;
// A task refusal can name a root continuation or a host payload.
const PAYLOAD_NAMESPACE: u8 = 15;

/// The host-side configuration and the temporary port switch.
#[derive(Hash, Debug)]
pub(crate) struct State {
    pub(crate) versions: u32,
    pub(super) port: Option<Link>,
}

impl State {
    pub(crate) const fn new(versions: u32) -> Self {
        Self { versions, port: None }
    }

    pub(crate) const fn transcript_bytes(&self) -> u64 {
        match &self.port {
            Some(port) => port.bytes,
            None => 0,
        }
    }
}

#[derive(Hash, Debug)]
struct HostCall {
    channel: Token,
    run: Token,
    attempt: Token,
}

#[derive(Hash, Debug)]
pub(super) struct Link {
    runs: Map<u64, Box<Assignment>>,
    jobs: Map<u64, Box<Job>>,
    payloads: Map<Token, Payload>,
    receipts: Map<Token, Map<Token, Token>>,
    payload_limit: u32,
    next_payload: u64,
    bytes: u64,
    pieces_dropped: u64,
    host_calls: Map<Box<[u8]>, HostCall>,
    channels: Map<Token, ()>,
    continuations: Map<Token, fleet::Event>,
    next_resume: u64,
}

impl Link {
    pub(super) fn new(limits: &Limits) -> Self {
        Self {
            runs: Map::with_capacity(limits.tasks.tasks),
            jobs: Map::with_capacity(limits.tasks.tasks),
            // Terminals, relayed answers and words complete admitted work. Only
            // a new turn or part may be refused for want of payload room.
            payloads: Map::uncapped(),
            receipts: Map::uncapped(),
            payload_limit: limits.fleet.turns.checked_add(limits.fleet.attempts).expect("host payload room"),
            next_payload: 1,
            bytes: 0,
            pieces_dropped: 0,
            host_calls: Map::uncapped(),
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

    fn payload_room(&self) -> bool {
        self.payloads.len() < self.payload_limit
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
        let token = Token::new(self.next_resume);
        self.next_resume = self.next_resume.checked_add(1).expect("host continuation names");
        assert!(
            self.continuations.insert(token, event).expect("uncapped host continuations").is_none(),
            "fresh continuation name"
        );
        out.push(Out::Held(Peer::Resume(Resume(token))));
    }

    pub(super) fn resume(&mut self, token: Token) -> Option<fleet::Event> {
        self.continuations.remove(&token)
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

pub(super) fn hosting(link: &mut Link, input: Hosting) -> Event {
    Event::Fleet(match input {
        Hosting::Assembled(Assembled::Run { assignment, workstream, kinds, version }) => {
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
        Hosting::Assembled(Assembled::Job(job)) => {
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
        Hosting::Answered { to, answer } => relay_answer(link, to, answer),
    })
}

fn relay_answer(link: &mut Link, to: ReplyTo, answer: Option<SettledCall>) -> fleet::Event {
    let answer = link.retain(match answer {
        Some(call) => Payload::SettledCall(call),
        None => Payload::Busy,
    });
    fleet::Event::Relayed { to, answer }
}

pub(super) use down::{held, now};
