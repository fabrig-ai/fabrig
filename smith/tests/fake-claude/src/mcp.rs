//! One stdio MCP child for smith/docs/design/protocol/programs-claude-code.md, section 1, and smith/docs/design/protocol/programs.md, section 8. Keeps
//! framing and request IDs, never credentials or observations. The driver
//! routes owned I/O events here; notices settle startup or calls matched by ID.

use crate::{Mcp, output::Output};
use serde_json::{Value, json};
use skein_io::{
    Event, Request,
    kernel::{Fd, Pipe, Spawn, Way},
};
use skein_lib::{
    Queue, Token,
    stream::{Delimiter, Down, Read, Up},
};
use std::collections::{BTreeMap, VecDeque};

pub(crate) fn schema_problem(schema: &Value) -> Option<&'static str> {
    if !schema.is_object() || schema["type"] != "object" {
        Some("input_schema.type: Field required")
    } else if ["oneOf", "allOf", "anyOf"].iter().any(|key| schema.get(key).is_some()) {
        Some("input_schema: input_schema does not support oneOf, allOf, or anyOf at the top level")
    } else {
        None
    }
}

const OWNER: Token = Token::new(100);
const MODERN_VERSION: &str = "2026-07-28";

#[derive(Debug)]
pub(crate) enum Notice {
    Settled { connected: bool, tools: Vec<String>, schema_error: Option<String> },
    Reply { id: String, reply: Result<Value, String> },
}

#[derive(Debug)]
enum Pending {
    Discover,
    Initialize,
    List,
    Call(String),
}

#[derive(Debug)]
pub(crate) struct Client {
    era: Mcp,
    child: Option<Token>,
    input: Option<Token>,
    output: Output,
    bytes: Vec<u8>,
    reading: bool,
    sequence: u64,
    pending: BTreeMap<u64, Pending>,
    spawning: bool,
    settled: bool,
    connected: bool,
    ending: bool,
    pub notices: VecDeque<Notice>,
}

impl Client {
    pub fn new() -> Self {
        Self {
            era: Mcp::Legacy,
            child: None,
            input: None,
            output: Output::new(None),
            bytes: Vec::new(),
            reading: false,
            sequence: 0,
            pending: BTreeMap::new(),
            spawning: false,
            settled: false,
            connected: false,
            ending: false,
            notices: VecDeque::new(),
        }
    }

    pub fn start(
        &mut self,
        configuration: Value,
        root: Fd,
        directory: &[u8],
        environment: &[Box<[u8]>],
        era: Mcp,
        requests: &mut Queue<Request>,
    ) {
        self.era = era;
        let mut env: BTreeMap<Vec<u8>, Vec<u8>> = environment
            .iter()
            .filter_map(|entry| {
                let split = entry.iter().position(|byte| *byte == b'=')?;
                Some((entry[..split].to_vec(), entry[split + 1..].to_vec()))
            })
            .collect();
        if let Some(extra) = configuration["env"].as_object() {
            for (name, value) in extra {
                env.insert(name.as_bytes().to_vec(), value.as_str().expect("checked environment").as_bytes().to_vec());
            }
        }
        self.spawning = true;
        requests.push(Request::Spawn {
            owner: OWNER,
            spawn: Spawn {
                reach: None,
                program: configuration["command"].as_str().expect("checked command").as_bytes().into(),
                args: configuration["args"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|argument| argument.as_str().expect("checked argument").as_bytes().into())
                    .collect(),
                env: env
                    .into_iter()
                    .map(|(name, value)| [name.as_slice(), b"=", value.as_slice()].concat().into_boxed_slice())
                    .collect(),
                root,
                dir: directory.into(),
                pipes: vec![
                    Pipe { child: 0, way: Way::In, parent: None },
                    Pipe { child: 1, way: Way::Out, parent: None },
                ]
                .into_boxed_slice(),
            },
        });
    }

    pub fn owns(&self, event: &Event) -> bool {
        match event {
            Event::Spawned { owner, .. }
            | Event::Exited { owner, .. }
            | Event::Failed { owner, .. }
            | Event::Closed { owner } => {
                *owner == OWNER || Some(*owner) == self.input || Some(*owner) == self.output.token()
            }
            Event::Stream { owner, .. } => Some(*owner) == self.input || Some(*owner) == self.output.token(),
            _ => false,
        }
    }

    pub fn event(&mut self, event: Event, requests: &mut Queue<Request>) {
        match event {
            Event::Spawned { child, pipes, .. } => {
                self.spawning = false;
                self.child = Some(child);
                self.output = Output::new(Some(pipes[0]));
                self.input = Some(pipes[1]);
                if !self.ending {
                    match self.era {
                        Mcp::Legacy => self.initialize(),
                        Mcp::Discover => self.request("server/discover", json!({}), Pending::Discover),
                        Mcp::Modern => self.request("tools/list", json!({}), Pending::List),
                    }
                }
                self.read(requests);
            }
            Event::Stream { owner, up } if Some(owner) == self.output.token() => {
                let failed = matches!(up, Up::Failed(_));
                self.output.event(up, requests);
                if failed {
                    self.failed();
                }
            }
            Event::Stream { up, .. } => match up {
                Up::Bytes(bytes) => {
                    self.reading = false;
                    self.bytes.extend_from_slice(&bytes);
                    if self.bytes.len() > super::fake::MCP_INPUT_BYTES as usize {
                        self.failed();
                        self.bytes.clear();
                    } else if self.bytes.last() == Some(&b'\n') {
                        let value = serde_json::from_slice::<Value>(&self.bytes);
                        self.bytes.clear();
                        match value {
                            Ok(value) => self.message(value),
                            Err(_) => self.failed(),
                        }
                    }
                    self.read(requests);
                }
                Up::End | Up::Failed(_) => {
                    if let Some(input) = self.input {
                        requests.push(Request::Abort { entity: input });
                    }
                    self.failed();
                }
                Up::Room => {}
            },
            Event::Exited { .. } => {
                self.failed();
                if let Some(child) = self.child {
                    requests.push(Request::Close { entity: child });
                }
                // The relay's final response may still be in the pipe. Keep
                // the outstanding read, draining through EOF before closure.
            }
            Event::Failed { .. } => {
                self.spawning = false;
                self.failed();
            }
            Event::Closed { owner } if owner == OWNER => {
                self.child = None;
                self.spawning = false;
            }
            Event::Closed { owner } if Some(owner) == self.output.token() => self.output.closed(),
            Event::Closed { .. } => self.input = None,
            _ => {}
        }
    }

    fn read(&mut self, requests: &mut Queue<Request>) {
        // Finish sending a group before accepting any of its answers.
        if self.reading || !self.output.drained() || (self.pending.is_empty() && !self.ending) {
            return;
        }
        if let Some(input) = self.input {
            self.reading = true;
            requests.push(Request::Stream {
                stream: input,
                down: Down::Demand { read: Read::Scan { until: Delimiter::LF, max: crate::fake::FILE_BYTES }, room: 0 },
            });
        }
    }

    fn send(&mut self, value: Value) {
        let mut bytes = serde_json::to_vec(&value).expect("MCP JSON");
        bytes.push(b'\n');
        self.output.push(&bytes);
    }

    fn initialize(&mut self) {
        self.era = Mcp::Legacy;
        self.request(
            "initialize",
            json!({"protocolVersion":"2025-06-18", "capabilities":{}, "clientInfo":client_info()}),
            Pending::Initialize,
        );
    }

    fn request(&mut self, method: &str, mut params: Value, pending: Pending) {
        if self.era != Mcp::Legacy {
            params["_meta"] = json!({
                "io.modelcontextprotocol/protocolVersion":MODERN_VERSION,
                "io.modelcontextprotocol/clientCapabilities":{},
                "io.modelcontextprotocol/clientInfo":client_info(),
            });
        }
        self.sequence = self.sequence.checked_add(1).expect("MCP request ID fits");
        self.pending.insert(self.sequence, pending);
        self.send(json!({"jsonrpc":"2.0", "id":self.sequence, "method":method, "params":params}));
    }

    fn message(&mut self, value: Value) {
        if self.ending {
            return;
        }
        let Some(pending) = value["id"].as_u64().and_then(|id| self.pending.remove(&id)) else { return };
        match pending {
            Pending::Discover => {
                // A modern refusal is not an invitation to retry in the legacy era.
                if matches!(value["error"]["code"].as_i64(), Some(-32022..=-32020)) {
                    self.failed();
                } else if value.get("error").is_none()
                    && value["result"]["supportedVersions"]
                        .as_array()
                        .is_some_and(|versions| versions.iter().any(|version| version == MODERN_VERSION))
                {
                    self.request("tools/list", json!({}), Pending::List);
                } else {
                    self.initialize();
                }
            }
            Pending::Initialize => {
                if value.get("error").is_some() || !value["result"].is_object() {
                    self.failed();
                    return;
                }
                self.send(json!({"jsonrpc":"2.0", "method":"notifications/initialized"}));
                self.request("tools/list", json!({}), Pending::List);
            }
            Pending::List => {
                let schema_error = value["result"]["tools"].as_array().and_then(|tools| {
                    tools.iter().enumerate().find_map(|(index, tool)| {
                        schema_problem(&tool["inputSchema"])
                            .map(|problem| format!("API Error: 400 tools.{index}.custom.{problem}"))
                    })
                });
                let tools = value["result"]["tools"].as_array().and_then(|tools| {
                    let names = tools
                        .iter()
                        .map(|tool| tool["name"].as_str().map(str::to_owned))
                        .collect::<Option<Vec<_>>>()?;
                    // Claude Code drops the whole server's inventory if even one
                    // schema lacks the MCP-required top-level object type.
                    Some(
                        if tools
                            .iter()
                            .all(|tool| tool["inputSchema"].is_object() && tool["inputSchema"]["type"] == "object")
                        {
                            names
                        } else {
                            Vec::new()
                        },
                    )
                });
                match tools {
                    Some(tools) if value.get("error").is_none() => {
                        self.settled = true;
                        self.connected = true;
                        self.notices.push_back(Notice::Settled { connected: true, tools, schema_error });
                    }
                    _ => self.failed(),
                }
            }
            Pending::Call(id) => {
                let reply = match value.get("result") {
                    Some(result) if value.get("error").is_none() => Ok(result.clone()),
                    _ => Err(value["error"]["message"].as_str().unwrap_or("MCP call failed").into()),
                };
                self.notices.push_back(Notice::Reply { id, reply });
            }
        }
    }

    fn failed(&mut self) {
        for pending in std::mem::take(&mut self.pending).into_values() {
            if let Pending::Call(id) = pending {
                self.notices.push_back(Notice::Reply { id, reply: Err("MCP server ended".into()) });
            }
        }
        self.connected = false;
        self.ending = true;
        if !self.settled {
            self.settled = true;
            self.notices.push_back(Notice::Settled { connected: false, tools: Vec::new(), schema_error: None });
        }
    }

    pub fn call(&mut self, id: String, tool: String, input: Value) {
        if !self.connected {
            self.notices.push_back(Notice::Reply { id, reply: Err("MCP server unavailable".into()) });
        } else {
            self.request("tools/call", json!({"name":tool, "arguments":input}), Pending::Call(id));
        }
    }

    pub fn cancel(&mut self) {
        for (request_id, pending) in std::mem::take(&mut self.pending) {
            match pending {
                Pending::Call(_) => self.send(json!({
                    "jsonrpc":"2.0",
                    "method":"notifications/cancelled",
                    "params":{"requestId":request_id, "reason":"interrupted"},
                })),
                Pending::Discover | Pending::Initialize | Pending::List => {
                    self.pending.insert(request_id, pending);
                }
            }
        }
    }

    pub fn stop(&mut self) {
        self.ending = true;
        self.pending.clear();
    }

    pub fn progress(&mut self, requests: &mut Queue<Request>) {
        self.output.progress(self.ending, requests);
        self.read(requests);
    }

    pub fn is_empty(&self) -> bool {
        !self.spawning && self.child.is_none() && self.input.is_none() && self.output.is_empty()
    }
}

fn client_info() -> Value {
    json!({"name":"fake-claude", "version":"1"})
}

#[cfg(test)]
mod tests {
    use super::{Client, Mcp, Notice, Pending};
    use serde_json::{Value, json};
    use skein_io::{Event, Request};
    use skein_lib::{
        Queue, Token,
        stream::{Down, Held, Up},
    };

    #[test]
    fn discover_sends_only_modern_client_metadata() {
        let output = Token::new(1);
        let mut client = Client::new();
        client.era = Mcp::Discover;
        client.output = crate::output::Output::new(Some(output));
        client.request("server/discover", json!({}), Pending::Discover);
        let mut requests = Queue::with_capacity(2);
        client.progress(&mut requests);
        assert!(matches!(requests.pop(), Some(Request::Stream { down: Down::Demand { .. }, .. })));
        client.event(Event::Stream { owner: output, up: Up::Room }, &mut requests);
        let Some(Request::Stream { down: Down::Send(bytes), .. }) = requests.pop() else {
            panic!("discover request on the wire");
        };
        let value: Value = serde_json::from_slice(&bytes).expect("discover request JSON");
        assert_eq!(
            value,
            json!({"jsonrpc":"2.0", "id":1, "method":"server/discover", "params":{"_meta":{
                "io.modelcontextprotocol/protocolVersion":"2026-07-28",
                "io.modelcontextprotocol/clientCapabilities":{},
                "io.modelcontextprotocol/clientInfo":{"name":"fake-claude", "version":"1"},
            }}})
        );
    }

    #[test]
    fn discover_only_falls_back_on_non_modern_errors() {
        for (code, falls_back) in [(-32603, true), (-32020, false), (-32021, false), (-32022, false)] {
            let mut client = Client::new();
            client.era = Mcp::Discover;
            client.request("server/discover", json!({}), Pending::Discover);
            client.message(json!({"jsonrpc":"2.0", "id":1, "error":{"code":code, "message":"refused"}}));
            if falls_back {
                assert_eq!(client.era, Mcp::Legacy);
                assert!(matches!(client.pending.get(&2), Some(Pending::Initialize)));
                assert!(client.notices.is_empty());
            } else {
                assert!(client.pending.is_empty(), "no legacy retry for {code}");
                assert!(matches!(client.notices.pop_front(), Some(Notice::Settled { connected: false, .. })));
            }
        }
    }

    #[test]
    fn a_group_is_sent_before_any_answer_is_read() {
        for count in [1, 2, 6] {
            let input = Token::new(1);
            let output = Token::new(2);
            let mut mcp = Client::new();
            mcp.connected = true;
            mcp.input = Some(input);
            mcp.output = crate::output::Output::new(Some(output));
            for id in 0..count {
                mcp.call(id.to_string(), "lookup".into(), json!({}));
            }
            let mut requests = Queue::with_capacity(8);
            for sent in 0..count {
                mcp.progress(&mut requests);
                assert!(
                    matches!(requests.pop(), Some(Request::Stream { stream, down: Down::Demand { room, .. } }) if stream == output && room > 0)
                );
                assert!(requests.is_empty(), "no answer read before all {count} sends: sent {sent}");
                mcp.event(Event::Stream { owner: output, up: Up::Room }, &mut requests);
                assert!(
                    matches!(requests.pop(), Some(Request::Stream { stream, down: Down::Send(_) }) if stream == output)
                );
                assert!(requests.is_empty());
            }
            mcp.progress(&mut requests);
            assert!(
                matches!(requests.pop(), Some(Request::Stream { stream, down: Down::Demand { room: 0, .. } }) if stream == input)
            );
            assert!(requests.is_empty());
        }
    }

    #[test]
    fn outstanding_calls_match_once_by_id_and_cancel_together() {
        for (order, cancel, failed, expected) in [
            (vec![2, 1], false, false, vec!["second", "first"]),
            (vec![9, 1, 1, 2], false, false, vec!["first", "second"]),
            (vec![2, 1], true, false, vec![]),
            (vec![], false, true, vec!["first", "second"]),
        ] {
            let mut mcp = Client::new();
            mcp.connected = true;
            mcp.call("first".into(), "lookup".into(), json!({}));
            mcp.call("second".into(), "lookup".into(), json!({}));
            if cancel {
                mcp.cancel();
            }
            if failed {
                mcp.failed();
                mcp.failed();
            }
            for id in order {
                mcp.message(json!({"id":id, "result":{"content":[{"text":format!("answer-{id}")}]}}));
            }
            let replies: Vec<_> = mcp
                .notices
                .drain(..)
                .filter_map(|notice| match notice {
                    Notice::Reply { id, reply } => Some((id, reply)),
                    Notice::Settled { .. } => None,
                })
                .collect();
            assert_eq!(replies.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), expected);
            for (id, reply) in replies {
                if failed {
                    assert_eq!(reply, Err("MCP server ended".into()));
                } else {
                    let wire = if id == "first" { 1 } else { 2 };
                    assert_eq!(reply.expect("answer")["content"][0]["text"], format!("answer-{wire}"));
                }
            }
            assert!(mcp.pending.is_empty());
        }
    }

    // T1's measured relay tools/list wire size, including LF.
    const RELAY_LIST_BYTES: usize = 25_566;
    // One complete JSON line should require one delivery, regardless of its size.
    const MAX_DELIVERIES: usize = 1;

    #[test]
    fn a_relay_sized_tool_list_arrives_in_one_delivery() {
        let input = Token::new(1);
        let mut mcp = Client::new();
        mcp.input = Some(input);
        mcp.pending.insert(1, Pending::List);
        let mut value = json!({"jsonrpc":"2.0", "id":1, "result":{"tools":[{"name":"finish","inputSchema":{"type":"object"}}]}, "padding":""});
        let envelope = serde_json::to_vec(&value).expect("JSON").len() + 1;
        value["padding"] = json!("x".repeat(RELAY_LIST_BYTES - envelope));
        let mut bytes = serde_json::to_vec(&value).expect("JSON");
        bytes.push(b'\n');
        let mut stream = Held::new(bytes.into_boxed_slice());
        let mut requests = Queue::with_capacity(8);
        mcp.read(&mut requests);
        let mut deliveries = 0;
        while mcp.notices.is_empty() {
            let Request::Stream { down: Down::Demand { read, .. }, .. } = requests.pop().expect("read demand") else {
                panic!("MCP reads its response");
            };
            let up = stream.answer(read).expect("response available");
            assert!(matches!(up, Up::Bytes(_)), "a complete response is delivered");
            deliveries += 1;
            mcp.event(Event::Stream { owner: input, up }, &mut requests);
        }
        assert!(deliveries <= MAX_DELIVERIES, "tool-list deliveries: {deliveries}");
        assert!(
            matches!(mcp.notices.pop_front(), Some(Notice::Settled { connected: true, tools, schema_error: None }) if tools == ["finish"])
        );
    }
}
