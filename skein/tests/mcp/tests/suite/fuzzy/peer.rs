//! Drive the public step API, counting work and holding each call until its answer.

use std::collections::BTreeSet;

use serde_json::{Value, json};
use skein_lib::{Queue, Rng};
use skein_mcp::{About, Answer, Bounds, CallId, Line, Out, Server, Tool};

use super::{
    corpus::WEATHER,
    wire::{Id, Input, Member, Reply},
};

pub(super) const LINE_BYTES: u32 = 512;
pub(super) const ANSWER_BYTES: u32 = 1024;
pub(super) const DEPTH: u32 = 8;
pub(super) const ID_BYTES: u32 = 16;
pub(super) const CALLS: usize = BOUNDS.calls as usize;
pub(super) const BATCH: u32 = 6;

const BOUNDS: Bounds = Bounds {
    line_bytes: LINE_BYTES,
    answer_bytes: ANSWER_BYTES,
    depth: DEPTH,
    name_bytes: 32,
    id_bytes: ID_BYTES,
    calls: 3,
    batch: BATCH,
};

#[derive(Clone, Copy)]
pub(super) enum State {
    Unsettled,
    Settled(&'static str),
    Ended,
}

pub(super) const STATES: [State; 6] = [
    State::Unsettled,
    State::Settled("2024-11-05"),
    State::Settled("2025-03-26"),
    State::Settled("2025-06-18"),
    State::Settled("2025-11-25"),
    State::Ended,
];

pub(super) fn pick(rng: &mut Rng, bound: usize) -> usize {
    usize::try_from(rng.below(u64::try_from(bound).expect("bounded sample"))).expect("sample fits its bound")
}

#[derive(Debug, Default)]
pub(super) struct Step {
    pub(super) write: Option<Reply>,
    pub(super) calls: Vec<CallId>,
    pub(super) cancels: Vec<CallId>,
}

impl Step {
    pub(super) fn quiet(&self) {
        assert!(self.write.is_none() && self.calls.is_empty() && self.cancels.is_empty(), "expected silence: {self:?}");
    }

    pub(super) fn check_write(&self, input: &Input, batching: bool, cancelled: Option<usize>) {
        if let Some(reply) = &self.write {
            input.check(reply, batching, cancelled);
        }
    }
}

pub(super) struct Peer {
    server: Server,
    out: Queue<Out>,
    seen: BTreeSet<CallId>,
    in_flight: BTreeSet<CallId>,
    pub(super) batching: bool,
    ended: bool,
}

impl Peer {
    pub(super) fn new(state: State) -> Self {
        let server = Server::new(
            About { name: b"fuzzy".as_slice().into(), version: b"1".as_slice().into(), instructions: None, ttl_ms: 10 },
            Box::new([Tool {
                name: WEATHER.as_bytes().into(),
                description: b"Get current weather for a location".as_slice().into(),
                input_schema: br#"{"type":"object"}"#.as_slice().into(),
                read_only: Some(true),
                destructive: None,
                idempotent: None,
                open_world: None,
            }]),
            BOUNDS,
        )
        .expect("the test server's own responses fit");
        let mut peer = Self {
            server,
            out: Queue::uncapped(),
            seen: BTreeSet::new(),
            in_flight: BTreeSet::new(),
            batching: false,
            ended: false,
        };
        match state {
            State::Unsettled => {}
            State::Settled(revision) => {
                let request = json!({
                    "jsonrpc": "2.0", "id": "setup", "method": "initialize", "params": {"protocolVersion": revision}
                });
                let step = peer.send(&request);
                assert!(step.calls.is_empty() && step.cancels.is_empty());
                let response = step.write.expect("initialize was answered").single();
                assert_eq!(response.body["result"]["protocolVersion"], revision);
                peer.batching = revision == "2025-03-26";
            }
            State::Ended => assert_eq!(peer.end(), []),
        }
        peer
    }

    pub(super) fn line(&mut self, line: Line, input: &Input) -> Step {
        self.server.line(line, &mut self.out);
        let step = self.take();
        if self.ended {
            step.quiet();
        }
        let limit = if input.accepted_batch(self.batching) { input.members().len() } else { 1 };
        assert!(step.calls.len() + step.cancels.len() <= limit, "too many events for {input:?}: {step:?}");
        step
    }

    pub(super) fn send(&mut self, request: &Value) -> Step {
        let line = Line::Message(serde_json::to_vec(request).expect("encode one request").into_boxed_slice());
        let input = Input::read(&line);
        let step = self.line(line, &input);
        step.check_write(&input, self.batching, None);
        step
    }

    pub(super) fn cancel(&mut self, id: &Id) -> Step {
        // A cancel can flush its call's earlier batch. The caller checks any
        // Write against that batch, not against this notification.
        let request =
            json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": id.json()}});
        let line = Line::Message(serde_json::to_vec(&request).expect("encode cancel").into_boxed_slice());
        self.line(line, &Input::Single(Member::default()))
    }

    pub(super) fn answer(&mut self, call: CallId, rng: &mut Rng) -> Option<Reply> {
        assert!(self.in_flight.remove(&call), "answer each emitted Call exactly once");
        let text: &[u8] = if rng.chance(200) { &[b'\n'; ANSWER_BYTES as usize] } else { b"weather\nfor today" };
        let answer = Answer { text: text.into(), error: rng.chance(500), structured: Some(b"{}".as_slice().into()) };
        self.server.answer(call, answer, &mut self.out);
        let step = self.take();
        assert!(step.calls.is_empty() && step.cancels.is_empty(), "answer can only write: {step:?}");
        step.write
    }

    pub(super) fn end(&mut self) -> Vec<CallId> {
        self.server.end(&mut self.out);
        self.ended = true;
        let step = self.take();
        assert!(step.write.is_none() && step.calls.is_empty() && step.cancels.len() <= CALLS);
        step.cancels
    }

    fn take(&mut self) -> Step {
        let mut step = Step::default();
        while let Some(event) = self.out.pop() {
            match event {
                Out::Write(bytes) => {
                    assert!(step.write.is_none(), "a step wrote more than once");
                    step.write = Some(Reply::read(&bytes));
                }
                Out::Call { call, tool, arguments } => {
                    assert_eq!(&*tool, WEATHER.as_bytes());
                    assert!(serde_json::from_slice::<Value>(&arguments).expect("JSON Call arguments").is_object());
                    assert!(self.seen.insert(call), "server reused a CallId");
                    assert!(self.in_flight.insert(call));
                    assert!(self.in_flight.len() <= CALLS, "too many calls in flight");
                    step.calls.push(call);
                }
                Out::Cancel { call } => {
                    assert!(self.in_flight.contains(&call), "cancelled an unknown or answered call");
                    step.cancels.push(call);
                }
            }
        }
        step
    }
}
