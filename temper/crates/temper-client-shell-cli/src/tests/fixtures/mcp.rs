//! Fake MCP peer over the ctl fixtures' fake kernel and HTTP engine.
use super::{
    Frame, startup,
    values::{FDS_PER_CALL, PARENT},
    w,
};
use crate::{
    calls::{Calls, Number},
    mcp::Stdio,
};
use jig_client_protocol_wire::{Hello, Record as _};
use serde_json::{Value, json};
use skein_io::kernel::{Complete, Done, Exit, Fd, Op, ServiceSignal, Signalled, Submit};
use skein_lib::{Duration, Reader, Secret, Time, Wall};
use skein_shell::Host;
use std::collections::{BTreeMap, VecDeque};

#[derive(Clone, Copy)]
pub enum Era {
    Modern,
    Legacy,
}

#[derive(Debug)]
pub struct Answer {
    pub text: String,
    pub is_error: bool,
    pub structured: Option<Value>,
}

pub struct Client {
    pub engine: Frame,
    pub stdin_reads: u32,
    pub output_stalled: bool,
    host: Stdio,
    ports: BTreeMap<Number, Port>,
    current: Option<Number>,
    input: VecDeque<u8>,
    input_op: Option<Submit>,
    ended: bool,
    output_at: usize,
}

/// One party's retained ordinary answers, keyed as in jig's request contract.
pub(super) struct Replay {
    withhold_first: bool,
    first_task: u64,
    answer: Option<w::KeyedAnswer>,
    decided: BTreeMap<[u8; 16], (Box<[u8]>, w::KeyedAnswer)>,
}

impl Frame {
    pub fn retain_chat_answers(&mut self, first_task: u64, withhold_first: bool) {
        self.replay = Some(Replay { withhold_first, first_task, answer: None, decided: BTreeMap::new() });
    }

    pub fn retain_act_answer(&mut self, answer: w::KeyedAnswer) {
        self.replay =
            Some(Replay { withhold_first: false, first_task: 0, answer: Some(answer), decided: BTreeMap::new() });
    }

    pub fn decided_request(&self) -> &[u8] {
        let decided = &self.replay.as_ref().expect("retaining answers").decided;
        assert_eq!(decided.len(), 1, "one act decided");
        &decided.values().next().expect("the decided act").0
    }

    pub fn decided_acts(&self) -> usize {
        self.replay.as_ref().expect("retaining answers").decided.len()
    }

    pub(super) fn replay_reply(&mut self, fd: Fd, body: &[u8]) {
        let keyed = w::Keyed::decode(&w::CEILINGS, &mut Reader::new(body)).expect("keyed chat");
        self.acts.push(keyed.key);
        let replay = self.replay.as_mut().expect("retaining answers");
        let answer = if let Some((request, answer)) = replay.decided.get(&keyed.key) {
            assert_eq!(request, &keyed.request, "a retry sends the same ask under its key");
            answer.clone()
        } else {
            let answer = replay.answer.clone().unwrap_or_else(|| {
                let task = replay.first_task + u64::try_from(replay.decided.len()).expect("decision count");
                document_reply(w::DocumentOutcome::Created(w::OutcomeCreated { first: task, last: task, given: None }))
            });
            let withhold = replay.withhold_first && replay.decided.is_empty();
            replay.decided.insert(keyed.key, (keyed.request, answer.clone()));
            if withhold {
                return; // The decision is durable; the first exchange has no reply yet.
            }
            answer
        };
        self.reply(fd, &encode!(answer));
    }

    pub fn answer_with_service_credential(&mut self, party: u64, credential: &[u8]) {
        let service = w::MadeService { party, credential: Secret::new(credential.into()) };
        self.act_retry = Some(jig_answer(w::Outcome::Made(w::OutcomeMade { what: w::Made::Service(service) })));
    }
}

pub(crate) fn document_reply(value: w::DocumentOutcome) -> w::KeyedAnswer {
    jig_answer(w::Outcome::Document(w::OutcomeDocument { value }))
}

fn jig_answer(outcome: w::Outcome) -> w::KeyedAnswer {
    let answer = w::Final::Done(w::Done { outcome });
    w::KeyedAnswer::FinalAnswer(w::Owned { owner: w::Owner::Jig, version: w::VERSION, record: encode!(answer) })
}

/// The engine, lock and store are shared, its stream cursors and the fake
/// file/socket descriptors local to each call.
struct Port {
    base: i32,
    next_socket: i32,
    opening: Option<Hello>,
    stream: Option<Fd>,
    watch: Option<u64>,
    wait_task: Option<u64>,
}

impl Client {
    pub fn new(wait_most: Duration) -> Self {
        Self::with_engine(Frame::act(&[b"me"]), wait_most)
    }

    pub fn with_engine(mut engine: Frame, wait_most: Duration) -> Self {
        engine.party = Some(b"7\n");
        engine.deliver = Some(());
        let host = Stdio::new(startup(Some(PARENT), None), b"directory".as_slice().into(), wait_most, b"1.2.3")
            .expect("MCP server with shipped limits");
        Self {
            engine,
            host,
            stdin_reads: 0,
            output_stalled: false,
            ports: BTreeMap::new(),
            current: None,
            input: VecDeque::new(),
            input_op: None,
            ended: false,
            output_at: 0,
        }
    }

    pub fn request(&mut self, era: Era, id: u64, method: &str, mut params: Value) {
        if matches!(era, Era::Modern) {
            params["_meta"] = json!({
                "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                "io.modelcontextprotocol/clientCapabilities": {},
            });
        }
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
    }

    pub fn call(&mut self, era: Era, id: u64, name: &str, arguments: &Value) {
        self.request(era, id, "tools/call", json!({"name": name, "arguments": arguments}));
    }

    pub fn cancel(&mut self, id: u64) {
        self.send(&json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": id}}));
    }

    pub fn send(&mut self, message: &Value) {
        let mut line = serde_json::to_vec(message).expect("encode MCP request");
        line.push(b'\n');
        self.send_bytes(&line);
    }

    pub fn send_bytes(&mut self, bytes: &[u8]) {
        assert!(!self.ended);
        self.input.extend(bytes);
        self.run();
    }

    /// Take one complete reply line, whether it is a result, refusal or batch.
    pub fn next_line(&mut self) -> Option<Value> {
        Some(serde_json::from_slice(self.take_line()?).expect("stdout contains only MCP JSON"))
    }

    pub fn drop_line(&mut self) {
        self.take_line().expect("one complete line to lose");
    }

    fn take_line(&mut self) -> Option<&[u8]> {
        let rest = &self.engine.stdout()[self.output_at..];
        let width = rest.iter().position(|byte| *byte == b'\n')? + 1;
        self.output_at += width;
        Some(&rest[..width])
    }

    pub fn answer(&mut self, id: u64) -> Answer {
        let line = self.next_line().expect("tool answer");
        assert_eq!(line["id"], id);
        let result = &line["result"];
        assert_eq!(result["content"].as_array().expect("content blocks").len(), 1);
        assert_eq!(result["content"][0]["type"], "text");
        Answer {
            text: result["content"][0]["text"].as_str().expect("tool answer text").to_owned(),
            is_error: result["isError"].as_bool().expect("tool answer error bit"),
            structured: result.get("structuredContent").cloned(),
        }
    }

    pub fn end(&mut self) {
        self.ended = true;
        self.run();
    }

    pub fn signal(&mut self, signal: ServiceSignal) {
        self.run();
        let Submit { op, kind } = self.engine.signal.take().expect("armed signal read");
        self.host.completions().push(Complete {
            op,
            kind,
            result: Ok(Done::Signalled(Signalled::Termination { signal, sender: None })),
        });
        self.run();
    }

    pub fn exit(&self) -> Option<Exit> {
        self.host.exit()
    }

    pub fn deadline(&self) -> Option<Time> {
        self.host.next_policy_deadline()
    }

    pub fn advance(&mut self, duration: Duration) {
        self.engine.now = self.engine.now.saturating_add(duration);
        self.run();
    }

    pub fn install_shell_party(&mut self, shell: &Frame) {
        self.engine
            .stored
            .insert(b"party".as_slice().into(), shell.stored(b"party").expect("shell wrote party").into());
    }

    pub fn run(&mut self) {
        for _ in 0..4000 {
            self.deliver_input();
            self.engine.reap_held();
            self.deliver_output();
            while let Some(complete) = self.engine.ready.pop() {
                self.host.completions().push(complete);
            }
            self.host.iterate(self.engine.now, Wall::EPOCH);
            while let Some(submit) = self.host.submissions().pop() {
                self.submit(submit);
            }
            if self.engine.ready.is_empty() && !self.host.work_pending(self.engine.now) && !self.input_ready() {
                if self.exit().is_some() {
                    assert!(self.engine.held.is_empty() && self.engine.signal.is_none() && self.input_op.is_none());
                    assert!(self.engine.sockets.values().all(|socket| socket.closed));
                    assert!(self.engine.locked.is_none());
                }
                return;
            }
        }
        panic!("the MCP host did not settle");
    }

    pub fn calls_with_io(&self) -> usize {
        self.ports.len()
    }

    pub fn stdin_buffered(&self) -> usize {
        self.input.len()
    }

    fn deliver_output(&mut self) {
        if !self.output_stalled
            && let Some(at) = self.engine.held.iter().position(|write| matches!(write.kind, Op::PipeWrite { .. }))
        {
            let write = self.engine.held.remove(at);
            self.engine.submit(write);
        }
    }

    fn input_ready(&self) -> bool {
        self.input_op.is_some() && (self.ended || !self.input.is_empty())
    }

    fn deliver_input(&mut self) {
        if !self.input_ready() {
            return;
        }
        let Submit { op, mut kind } = self.input_op.take().expect("stdin read");
        let Op::PipeRead { buf, .. } = &mut kind else { unreachable!("stdin operation") };
        let count = buf.len().min(self.input.len());
        for (byte, input) in buf.iter_mut().zip(self.input.drain(..count)) {
            *byte = input;
        }
        self.host.completions().push(Complete {
            op,
            kind,
            result: Ok(Done::Count(u32::try_from(count).expect("read size"))),
        });
    }

    fn submit(&mut self, submit: Submit) {
        if let Some(number) = Calls::owner(submit.op) {
            self.select(number);
            self.engine.check_value_operation(number, &submit);
            let publish = matches!(&submit.kind, Op::Rename { to, .. } if to.as_ref() == b"store");
            self.engine.submit(submit);
            if publish {
                self.engine.store = self.engine.stored(b"store").map(Into::into);
            }
            return;
        }
        if self.output_stalled && matches!(submit.kind, Op::PipeWrite { .. }) {
            self.engine.held.push(submit);
        } else if let Op::PipeRead { fd, .. } = submit.kind {
            assert_eq!(fd, startup(Some(PARENT), None).stdin);
            assert!(self.input_op.replace(submit).is_none());
            self.stdin_reads += 1;
        } else {
            if let Op::Cancel { target } = submit.kind
                && self.input_op.as_ref().is_some_and(|read| read.op == target)
            {
                self.engine.held.push(self.input_op.take().expect("cancelled stdin read"));
            }
            self.engine.submit(submit);
        }
    }

    fn select(&mut self, number: Number) {
        if self.current == Some(number) {
            return;
        }
        if let Some(old) = self.current.replace(number) {
            let held = self.ports.get_mut(&old).expect("previous call's port");
            held.next_socket = self.engine.next_socket;
            held.opening = self.engine.opening.take();
            held.stream = self.engine.stream.take();
            held.watch = self.engine.watch.take();
            held.wait_task = self.engine.wait_task.take();
        }
        let next_base = i32::try_from(self.ports.len() + 1).expect("fixture port count") * FDS_PER_CALL;
        let port = self.ports.entry(number).or_insert(Port {
            base: next_base,
            next_socket: next_base + 100,
            opening: None,
            stream: None,
            watch: None,
            wait_task: None,
        });
        self.engine.descriptor_base = port.base;
        self.engine.next_socket = port.next_socket;
        self.engine.opening = port.opening.take();
        self.engine.stream = port.stream.take();
        self.engine.watch = port.watch.take();
        self.engine.wait_task = port.wait_task.take();
    }
}
