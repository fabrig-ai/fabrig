#![expect(clippy::match_like_matches_macro, reason = "I/O record filters use explicit matches in the test harness")]
#![expect(clippy::wildcard_enum_match_arm, reason = "test record filters ignore unrelated I/O effects")]
#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "unit test harnesses use ordinary Rust per programming-model.md, section 10.2"
)]

extern crate std;
use super::{ACK, Answer, CallId, Ended, Limits, PROMPT_TOOL, Refused, Server, Tool, Up, Verdict, json, secret_text};
use crate::backend::Below;
use alloc::{boxed::Box, format, string::ToString, vec, vec::Vec};
use serde_json::{Value, json as value};
use skein_io::{self as io, Addr};
use skein_lib::{
    Queue, Time, Token,
    stream::{self, Down, OutputDown, OutputOutcome, OutputUp, Read},
};

const FIRST: Token = Token::new(10);
const LISTENER: Token = Token::new(100);
const OWNER: Token = Token::new(11);
const SOCKET: Token = Token::new(101);

fn limits() -> Limits {
    super::fixture::SMALL
}

fn tool() -> Tool {
    Tool {
        name: b"finish".as_slice().into(),
        description: b"Finish the run".as_slice().into(),
        input_schema: br#"{"type":"object"}"#.as_slice().into(),
    }
}

fn address(port: u16) -> Addr {
    Addr::Ip(core::net::SocketAddr::from(([127, 0, 0, 1], port)))
}

fn pop_io(queue: &mut Queue<Below>) -> Option<io::Request> {
    queue.pop().map(|effect| match effect {
        Below::Io(request) => request,
        Below::File { .. } => panic!("MCP emits only I/O"),
    })
}

fn drain(queue: &mut Queue<Below>) -> Vec<io::Request> {
    let mut requests = Vec::new();
    while let Some(request) = pop_io(queue) {
        requests.push(request);
    }
    requests
}

struct Harness {
    server: Server,
    above: Queue<Up>,
    below: Queue<Below>,
}

impl Harness {
    fn new() -> Self {
        Self::with_limits(limits())
    }
    fn with_limits(limits: Limits) -> Self {
        Self::with_tools(limits, Box::new([tool()]))
    }
    fn with_tools(limits: Limits, tools: Box<[Tool]>) -> Self {
        let mut below = Queue::with_capacity(64);
        let server = Server::new(FIRST, 0, &[7; 32], tools, limits, &mut below).expect("tool list fits");
        Self { server, above: Queue::with_capacity(2), below }
    }
    fn event(&mut self, event: io::Event) {
        self.server.from_io(Time::ZERO, event, &mut self.above, &mut self.below);
    }
    fn listen(&mut self) {
        self.event(io::Event::Listening { owner: FIRST, listener: LISTENER, addr: address(47100) });
        assert_eq!(self.above.pop(), Some(Up::Listening { port: 47100 }));
    }
    fn accept(&mut self, socket: Token) {
        self.event(io::Event::Accepted { owner: FIRST, socket, peer: address(50000) });
    }
    fn connect(&mut self) {
        self.connect_legacy("2025-11-25");
    }
    fn connect_legacy(&mut self, version: &str) {
        self.authenticate();
        assert_eq!(self.initialize(version)["result"]["protocolVersion"], version);
    }
    fn initialize(&mut self, version: &str) -> Value {
        self.message(
            value!({"jsonrpc":"2.0","id":0_u32,"method":"initialize","params":{"protocolVersion":version}})
                .to_string()
                .as_bytes(),
        );
        self.response()
    }
    fn authenticate(&mut self) {
        self.listen();
        self.accept(SOCKET);
        let line = skein_lib::bytes::concat(&[self.server.secret(), b"\n"]);
        self.event(io::Event::Stream { owner: OWNER, up: stream::Up::Bytes(line) });
        self.acknowledge();
    }
    fn acknowledge(&mut self) {
        assert_eq!(self.above.pop(), None);
        let records = drain(&mut self.below);
        assert!(!records.iter().any(|record| match record {
            io::Request::Stream { down: Down::Demand { read: Read::Line { max: 4096 }, .. }, .. } => true,
            _ => false,
        }));
        let right = records
            .into_iter()
            .find_map(|record| match record {
                io::Request::Output { down: OutputDown::Room { right, .. }, .. } => Some(right),
                _ => None,
            })
            .expect("acknowledgement room");
        self.event(io::Event::Output {
            owner: OWNER,
            up: OutputUp::Settled { right, outcome: OutputOutcome::Granted },
        });
        assert_eq!(self.above.pop(), Some(Up::Connected));
        let records = drain(&mut self.below);
        let bytes = records
            .into_iter()
            .find_map(|record| match record {
                io::Request::Output { down: OutputDown::Send { bytes, .. }, .. } => Some(bytes),
                _ => None,
            })
            .expect("acknowledgement send");
        assert_eq!(bytes.as_ref(), ACK);
    }
    fn message(&mut self, message: &[u8]) {
        self.event(io::Event::Stream {
            owner: OWNER,
            up: stream::Up::Bytes(skein_lib::bytes::concat(&[message, b"\n"])),
        });
    }
    fn response(&mut self) -> Value {
        serde_json::from_slice(&self.response_bytes()).expect("reply JSON")
    }
    fn response_bytes(&mut self) -> Vec<u8> {
        let mut line = Vec::new();
        for _ in 0_u8..64 {
            match pop_io(&mut self.below) {
                Some(io::Request::Output { down: OutputDown::Room { right, bytes }, .. }) => {
                    assert!(
                        bytes <= self.server.limits.answer_bytes,
                        "a grant never exceeds the socket's output ceiling"
                    );
                    self.event(io::Event::Output {
                        owner: OWNER,
                        up: OutputUp::Settled { right, outcome: OutputOutcome::Granted },
                    });
                }
                Some(io::Request::Output { down: OutputDown::Send { bytes, .. }, .. }) => {
                    line.extend_from_slice(&bytes);
                    if line.last() == Some(&b'\n') {
                        return line;
                    }
                }
                Some(_) => {}
                None => break,
            }
        }
        panic!("server has a response")
    }
    fn reading(&self) -> bool {
        self.below.iter().any(|effect| match effect {
            Below::Io(io::Request::Stream { down: Down::Demand { read: Read::Line { .. }, .. }, .. }) => true,
            _ => false,
        })
    }
    fn output_count(&self) -> usize {
        self.below
            .iter()
            .filter(|effect| match effect {
                Below::Io(io::Request::Output { .. }) => true,
                _ => false,
            })
            .count()
    }
    fn silent(&self) {
        assert!(self.above.is_empty(), "no notice for this line");
        assert_eq!(self.output_count(), 0, "no wire output");
    }
    fn cancel(&mut self, request_id: &[u8]) {
        self.message(&skein_lib::bytes::concat(&[
            br#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":"#,
            request_id,
            br#", "reason":"x"}}"#,
        ]));
    }
    fn call(&mut self) -> CallId {
        self.call_with_id(br#""opaque""#)
    }
    fn call_with_id(&mut self, id: &[u8]) -> CallId {
        self.message(&skein_lib::bytes::concat(&[
            br#"{"jsonrpc":"2.0","id":"#,
            id,
            br#", "method":"tools/call","params":{"name":"finish","arguments":{"answer":42}}}"#,
        ]));
        let Some(Up::Call { call, tool, input }) = self.above.pop() else { panic!("call upward") };
        assert_eq!(tool.as_ref(), b"finish");
        assert_eq!(serde_json::from_slice::<Value>(&input).expect("input JSON"), value!({"answer":42_u32}));
        call
    }
    fn prompt(&mut self) -> CallId {
        self.message(br#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"permission_prompt","arguments":{"tool_name":"Read","input":{"file_path":"file"},"tool_use_id":"toolu_1"}}}"#);
        let Some(Up::Prompt { call, tool_name, input, tool_use_id }) = self.above.pop() else {
            panic!("prompt upward")
        };
        assert_eq!(tool_name.as_ref(), b"Read");
        assert_eq!(input.as_ref(), br#"{"file_path":"file"}"#);
        assert_eq!(tool_use_id.as_deref(), Some(b"toolu_1".as_slice()));
        call
    }
    fn end(&mut self) {
        self.event(io::Event::Closed { owner: FIRST });
        self.event(io::Event::Closed { owner: OWNER });
    }
}

#[test]
fn the_server_listens_on_loopback_only() {
    let mut h = Harness::new();
    assert_eq!(pop_io(&mut h.below), Some(io::Request::Listen { owner: FIRST, addr: address(0) }));
    assert!(h.server.owns(FIRST));
    assert!(h.server.owns(OWNER));
    assert!(h.server.owns(Token::new(12)));
    assert!(!h.server.owns(Token::new(13)));
}

#[test]
fn a_resolved_port_is_told_up() {
    Harness::new().listen();
}

#[test]
fn a_connection_without_the_secret_is_aborted() {
    for line in [b"bad\n".as_slice(), &[b'0'; 65], &[b'\n'; 65]] {
        let mut h = Harness::new();
        h.listen();
        h.accept(SOCKET);
        drain(&mut h.below);
        h.event(io::Event::Stream { owner: OWNER, up: stream::Up::Bytes(line.into()) });
        assert!(drain(&mut h.below).contains(&io::Request::Abort { entity: SOCKET }));
        assert_eq!(h.above.pop(), None);
    }
}

#[test]
fn a_silent_connection_is_aborted_at_its_deadline() {
    let mut h = Harness::new();
    h.listen();
    h.accept(SOCKET);
    drain(&mut h.below);
    assert_eq!(h.server.next_deadline(), Some(Time::from_nanos(10)));
    h.server.fire(Time::from_nanos(9), &mut h.above, &mut h.below);
    assert!(h.below.is_empty());
    h.server.fire(Time::from_nanos(10), &mut h.above, &mut h.below);
    assert_eq!(pop_io(&mut h.below), Some(io::Request::Abort { entity: SOCKET }));
    assert_eq!(h.server.next_deadline(), None);
}

#[test]
fn a_third_pending_connection_is_rejected() {
    let mut h = Harness::new();
    h.listen();
    h.accept(SOCKET);
    h.accept(Token::new(102));
    drain(&mut h.below);
    h.accept(Token::new(103));
    assert_eq!(pop_io(&mut h.below), Some(io::Request::Reject { socket: Token::new(103) }));
}

#[test]
fn the_first_authenticated_connection_closes_the_listener() {
    let mut h = Harness::new();
    h.listen();
    h.accept(SOCKET);
    h.accept(Token::new(102));
    drain(&mut h.below);
    h.event(io::Event::Stream {
        owner: OWNER,
        up: stream::Up::Bytes(skein_lib::bytes::concat(&[h.server.secret(), b"\n"])),
    });
    let requests = drain(&mut h.below);
    assert!(requests.contains(&io::Request::Close { entity: LISTENER }));
    assert!(requests.contains(&io::Request::Abort { entity: Token::new(102) }));
    assert_eq!(h.above.pop(), None);
    assert_eq!(h.server.next_deadline(), None);
}

#[test]
fn initialize_echoes_a_supported_version() {
    for version in ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"] {
        let mut h = Harness::new();
        h.authenticate();
        let response = h.initialize(version);
        assert_eq!(response["result"]["protocolVersion"], version);
        assert_eq!(response["result"]["capabilities"]["tools"]["listChanged"], false);
        assert_eq!(response["result"]["serverInfo"]["name"], "smith");
    }
}

#[test]
fn initialize_answers_its_newest_version_to_an_unknown_one() {
    let mut h = Harness::new();
    h.authenticate();
    assert_eq!(h.initialize("future")["result"]["protocolVersion"], "2025-11-25");
}

#[test]
fn legacy_tools_require_initialize() {
    let mut h = Harness::new();
    h.authenticate();
    for (method, params) in [("tools/list", value!({})), ("tools/call", value!({"name":"finish"}))] {
        h.message(value!({"jsonrpc":"2.0","id":1_u32,"method":method,"params":params}).to_string().as_bytes());
        assert_eq!(
            h.response()["error"],
            value!({
                "code":-32_602_i32,
                "message":r#"Invalid params: no params._meta["io.modelcontextprotocol/protocolVersion"]; this server serves 2026-07-28 with it, and 2025-11-25, 2025-06-18, 2025-03-26 and 2024-11-05 after initialize"#,
            })
        );
        h.silent();
    }
}

#[test]
fn a_second_initialize_is_refused() {
    let mut h = Harness::new();
    h.connect();
    assert_eq!(
        h.initialize("2025-03-26")["error"],
        value!({
            "code":-32_600_i32, "message":"Invalid Request: initialize was answered already",
        })
    );
}

#[test]
fn modern_discovery_and_tools_are_independent_of_legacy_initialize() {
    let mut h = Harness::new();
    h.authenticate();
    let server_info = "io.modelcontextprotocol/serverInfo";
    let version = env!("CARGO_PKG_VERSION");
    let modern = |method, params: Value| {
        let mut params = params;
        params["_meta"] = value!({
            "io.modelcontextprotocol/protocolVersion":"2026-07-28",
            "io.modelcontextprotocol/clientCapabilities":{},
            "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},
        });
        value!({"jsonrpc":"2.0","id":1_u32,"method":method,"params":params}).to_string()
    };
    h.message(modern("server/discover", value!({})).as_bytes());
    assert_eq!(
        h.response()["result"],
        value!({
            "resultType":"complete", "supportedVersions":["2026-07-28"], "capabilities":{"tools":{}},
            "ttlMs":300_000_u32, "cacheScope":"private", "_meta":{(server_info):{"name":"smith","version":version}},
        })
    );
    h.message(modern("tools/list", value!({})).as_bytes());
    let modern_list = h.response()["result"].clone();
    assert_eq!(modern_list["resultType"], "complete");
    assert_eq!(modern_list["ttlMs"], 300_000_u32);
    assert_eq!(modern_list["cacheScope"], "private");
    assert_eq!(modern_list["_meta"][server_info], value!({"name":"smith","version":version}));
    assert_eq!(h.initialize("2024-11-05")["result"]["protocolVersion"], "2024-11-05");
    h.message(br#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#);
    assert_eq!(h.response()["result"], value!({"tools":modern_list["tools"]}));
    h.message(modern("tools/call", value!({"name":"finish", "arguments":{"answer":42_u32}})).as_bytes());
    let Some(Up::Call { call, tool, input }) = h.above.pop() else { panic!("modern call") };
    assert_eq!(tool.as_ref(), b"finish");
    assert_eq!(input.as_ref(), br#"{"answer":42}"#);
    h.server.answer(call, Answer::Text(Box::from(b"accepted".as_slice())), &mut h.below);
    assert_eq!(
        h.response()["result"],
        value!({
            "resultType":"complete", "content":[{"type":"text","text":"accepted"}], "isError":false,
            "_meta":{(server_info):{"name":"smith","version":version}},
        })
    );
}

#[test]
fn the_recorded_list_preserves_typed_schema_bytes() {
    let schema = br#"{ "description" : "\u0078", "type" : "object" }"#;
    let mut tool = tool();
    tool.input_schema = Box::from(schema.as_slice());
    let mut h = Harness::with_tools(limits(), Box::new([tool]));
    let recorded = h.server.tool_list();
    assert!(skein_lib::bytes::find(recorded, schema).is_some());
    h.connect();
    h.message(br#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#);
    let wire = h.response_bytes();
    let compact = br#""inputSchema":{"description":"x","type":"object"}"#;
    assert!(skein_lib::bytes::find(&wire, compact).is_some());
}

#[test]
fn a_legacy_batch_waits_for_the_call_and_writes_one_ordered_line() {
    const BOUND: u32 = 1024;
    // A member fits its own envelope but not beside the tools/list reply in one grant.
    const TEXT_BYTES: usize = 800;
    let mut h = Harness::with_limits(Limits { answer_bytes: BOUND, ..limits() });
    h.connect_legacy("2025-03-26");
    h.message(br#"[{"jsonrpc":"2.0","id":1,"method":"tools/list"},{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"finish"}}]"#);
    let Some(Up::Call { call, tool, input }) = h.above.pop() else { panic!("call in the batch") };
    assert_eq!(tool.as_ref(), b"finish");
    assert_eq!(input.as_ref(), b"{}");
    h.silent();
    let text = "x".repeat(TEXT_BYTES);
    h.server.answer(call, Answer::Text(Box::from(text.as_bytes())), &mut h.below);
    h.message(br#"{"jsonrpc":"2.0","id":3,"method":"ping"}"#);
    let line = h.response_bytes();
    assert!(line.len() > usize::try_from(BOUND).expect("bound"), "batch spans more than one output grant");
    let batch: Value = serde_json::from_slice(&line).expect("one array on the wire");
    assert_eq!(batch.as_array().expect("batch answers").len(), 2);
    assert_eq!(batch[0]["id"], 1_u32);
    assert_eq!(batch[0]["result"]["tools"][0]["name"], "finish");
    assert_eq!(
        batch[1],
        value!({"jsonrpc":"2.0","id":2_u32,"result":{"content":[{"type":"text","text":text}],"isError":false}})
    );
    assert_eq!(h.response(), value!({"jsonrpc":"2.0","id":3_u32,"result":{}}));
}

#[test]
fn the_tool_list_ends_with_the_prompt_tool() {
    let mut h = Harness::new();
    h.connect();
    h.message(br#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#);
    let response = h.response();
    let tools = response["result"]["tools"].as_array().expect("tools");
    assert_eq!(tools.len(), 2);
    assert_eq!(tools[0]["name"], "finish");
    assert_eq!(tools[0]["inputSchema"], value!({"type":"object"}));
    assert_eq!(tools[1]["name"].as_str().expect("prompt").as_bytes(), PROMPT_TOOL);
    assert_eq!(tools[1]["inputSchema"]["required"], value!(["tool_name", "input"]));
}

#[test]
fn untyped_tool_schemas_gain_only_the_object_type() {
    for schema in [
        value!({}),
        value!({"properties":{"input":{"type":"string"}},"required":["input"]}),
        value!({"type":"object","properties":{"type":{"type":"string"}}}),
    ] {
        let mut tool = tool();
        tool.input_schema = serde_json::to_vec(&schema).expect("schema JSON").into();
        let mut below = Queue::with_capacity(1);
        let server = Server::new(FIRST, 0, &[7; 32], Box::new([tool]), limits(), &mut below).expect("object schema");
        let list: Value = serde_json::from_slice(server.tool_list()).expect("tool list");
        let mut expected = schema;
        expected["type"] = value!("object");
        assert_eq!(list["tools"][0]["inputSchema"], expected);
    }
}

#[test]
fn incompatible_tool_schemas_are_named_before_listening() {
    for schema in [
        br#"{"type":"string"}"#.as_slice(),
        br#"{"type":["object","null"]}"#,
        br#"{"type":"object","type":"string"}"#,
        br#"{"oneOf":[{"type":"object"}]}"#,
        br#"{"type":"object","oneOf":[]}"#,
        br#"{"type":"object","allOf":[]}"#,
        br#"{"type":"object","anyOf":[]}"#,
        b"true",
        b"[]",
        b"{",
    ] {
        let mut tool = tool();
        tool.name = b"host_action".as_slice().into();
        tool.input_schema = schema.into();
        let mut below = Queue::with_capacity(8);
        let refusal = Server::new(FIRST, 0, &[7; 32], Box::new([tool]), limits(), &mut below).expect_err("bad schema");
        match refusal {
            Refused::Schema { tool } => assert_eq!(tool.as_ref(), b"host_action"),
            Refused::TooLarge | Refused::Name { .. } => panic!("expected a schema refusal"),
        }
        assert!(below.is_empty());
    }
}

#[test]
fn normalized_schemas_stay_within_the_schema_bound() {
    let normalized = br#"{"type":"object"}"#;
    let schema_bytes = u32::try_from(normalized.len()).expect("normalized empty object length");
    let mut untyped = tool();
    untyped.input_schema = b"{}".as_slice().into();
    let mut below = Queue::with_capacity(8);
    let _server = Server::new(FIRST, 0, &[7; 32], Box::new([untyped]), Limits { schema_bytes, ..limits() }, &mut below)
        .expect("normalized schema at its bound");
    drain(&mut below);
    let mut untyped = tool();
    untyped.input_schema = b"{}".as_slice().into();
    let refusal = Server::new(
        FIRST,
        0,
        &[7; 32],
        Box::new([untyped]),
        Limits { schema_bytes: schema_bytes - 1, ..limits() },
        &mut below,
    )
    .expect_err("normalized schema one byte past its bound");
    match refusal {
        Refused::TooLarge => {}
        Refused::Schema { .. } | Refused::Name { .. } => panic!("valid schema exceeds its size bound"),
    }
    assert!(below.is_empty());
}

#[test]
fn a_call_is_told_up_then_answered() {
    let mut h = Harness::new();
    h.connect();
    let call = h.call();
    h.server.answer(call, Answer::Text(b"accepted".as_slice().into()), &mut h.below);
    let response = h.response();
    assert_eq!(response["id"], "opaque");
    assert_eq!(response["result"]["content"][0]["text"], "accepted");
    assert_eq!(response["result"]["isError"], false);
}

#[test]
fn a_prompt_is_told_up_with_its_tool_use_id() {
    let mut h = Harness::new();
    h.connect();
    h.prompt();
}

#[test]
fn an_allowed_prompt_answers_allow_with_its_input() {
    let mut h = Harness::new();
    h.connect();
    let call = h.prompt();
    h.server.verdict(
        call,
        Verdict::Allow { updated_input: br#"{"file_path":"file"}"#.as_slice().into() },
        &mut h.below,
    );
    let response = h.response();
    let text: Value =
        serde_json::from_str(response["result"]["content"][0]["text"].as_str().expect("text")).expect("verdict JSON");
    assert_eq!(text, value!({"behavior":"allow","updatedInput":{"file_path":"file"}}));
    assert_eq!(response["result"]["isError"], false);
}

#[test]
fn a_denied_prompt_answers_deny_with_its_message() {
    let mut h = Harness::new();
    h.connect();
    let call = h.prompt();
    h.server.verdict(call, Verdict::Deny { message: b"denied".as_slice().into() }, &mut h.below);
    let response = h.response();
    let text: Value =
        serde_json::from_str(response["result"]["content"][0]["text"].as_str().expect("text")).expect("verdict JSON");
    assert_eq!(text, value!({"behavior":"deny","message":"denied"}));
    assert_eq!(response["result"]["isError"], false);
}

#[test]
fn bad_prompt_arguments_are_a_tool_error_without_a_prompt() {
    let mut h = Harness::new();
    h.connect();
    h.message(br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"permission_prompt","arguments":{"tool_name":"Read","input":[]}}}"#);
    assert_eq!(h.above.pop(), None);
    assert_eq!(
        h.response()["result"],
        value!({
            "content":[{"type":"text","text":"smith: invalid permission prompt parameters"}],"isError":true,
        })
    );
}

#[test]
fn a_cancelled_bad_prompt_in_a_batch_tells_nothing() {
    let mut h = Harness::new();
    h.connect_legacy("2025-03-26");
    h.message(br#"[{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"permission_prompt"}},{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":1}}]"#);
    h.silent();
}

fn error_response(message: &[u8]) -> Value {
    let mut h = Harness::new();
    h.connect();
    h.message(message);
    h.response()
}

#[test]
fn an_unknown_method_answers_32601() {
    assert_eq!(error_response(br#"{"jsonrpc":"2.0","id":1,"method":"other"}"#)["error"]["code"], -32_601_i32);
}

#[test]
fn an_unknown_tool_answers_32602() {
    for params in [value!({"name":"unknown"}), value!({})] {
        let line = serde_json::to_vec(&value!({"jsonrpc":"2.0","id":1_u32,"method":"tools/call","params":params}))
            .expect("request JSON");
        assert_eq!(error_response(&line)["error"]["code"], -32_602_i32);
    }
}

#[test]
fn an_unreadable_line_answers_32700() {
    for line in [b"not json".as_slice(), br#"{"jsonrpc":"2.0"} true"#] {
        let response = error_response(line);
        assert_eq!(response["error"]["code"], -32_700_i32);
        assert!(response.get("id").is_none());
    }
}

#[test]
fn a_batch_answers_32600() {
    assert_eq!(error_response(b"[]")["error"]["code"], -32_600_i32);
}

#[test]
fn a_line_past_its_bound_fails_the_connection() {
    let mut h = Harness::with_limits(Limits { message_bytes: 16, ..limits() });
    h.authenticate();
    h.event(io::Event::Stream { owner: OWNER, up: stream::Up::Bytes(Box::new([b'x'; 16])) });
    assert!(drain(&mut h.below).contains(&io::Request::Abort { entity: SOCKET }));
    h.end();
    assert_eq!(h.above.pop(), Some(Up::Ended(Ended::Failed)));
}

#[test]
fn calls_past_their_bound_are_refused_without_stopping_reads() {
    let mut h = Harness::new();
    h.connect();
    let call = h.call();
    drain(&mut h.below);
    h.prompt();
    assert!(h.reading(), "the full table must not block reading");
    drain(&mut h.below);
    h.message(br#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"finish"}}"#);
    assert_eq!(h.above.pop(), None, "no slot for a third call");
    assert!(h.reading(), "room remains for the next line's answer");
    let response = h.response();
    assert_eq!(response["id"], 3_u32);
    assert_eq!(response["result"]["isError"], true);
    assert_eq!(
        response["result"]["content"][0]["text"],
        "smith: calls in flight are at their bound; call again once one is answered"
    );
    h.cancel(br#""opaque""#);
    assert_eq!(h.above.pop(), Some(Up::Cancel { call }));
    h.silent();
}

#[test]
fn a_cancel_frees_a_call_slot() {
    let mut h = Harness::new();
    h.connect();
    let cancelled = h.call_with_id(b"7");
    let other = h.call_with_id(b"8");
    h.cancel(b"7");
    assert_eq!(h.above.pop(), Some(Up::Cancel { call: cancelled }));
    let successor = h.call_with_id(b"9");
    assert_ne!(successor, cancelled, "call handles are never reused");
    h.server.answer(other, Answer::Text(b"still waiting".as_slice().into()), &mut h.below);
    assert_eq!(h.response()["id"], 8_u32, "the other slot was not touched");
}

#[test]
fn an_answer_past_its_bound_is_an_error() {
    let mut h = Harness::new();
    h.connect();
    let call = h.call();
    h.server.answer(call, Answer::Text(vec![b'x'; 4096].into_boxed_slice()), &mut h.below);
    let response = h.response();
    assert_eq!(response["result"]["isError"], true);
    assert_eq!(response["result"]["content"][0]["text"], "smith: the answer passed its bound");
}

#[test]
fn a_non_utf8_answer_keeps_the_legacy_error_fallback() {
    let mut h = Harness::new();
    h.connect();
    let call = h.call();
    h.server.answer(call, Answer::Text(Box::new([0xff])), &mut h.below);
    let response = h.response();
    assert_eq!(response["result"]["isError"], true);
    assert_eq!(response["result"]["content"][0]["text"], "smith: the answer passed its bound");
}

#[test]
fn a_tool_list_past_its_bound_is_refused() {
    let mut below = Queue::with_capacity(8);
    let result =
        Server::new(FIRST, 0, &[7; 32], Box::new([tool()]), Limits { answer_bytes: 64, ..limits() }, &mut below);
    let Err(Refused::TooLarge) = result else { panic!("tool-list answer exceeds its bound") };
    assert!(below.is_empty());
}

// MCP tool names are at most 128 bytes (smith's bound for skein-mcp).
const NAME_BYTES: usize = 128;

#[test]
fn a_tool_name_at_its_bound_is_listed() {
    let name = "x".repeat(NAME_BYTES);
    let mut host = tool();
    host.name = Box::from(name.as_bytes());
    let mut h = Harness::with_tools(limits(), Box::new([host]));
    h.connect();
    h.message(br#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#);
    assert_eq!(h.response()["result"]["tools"][0]["name"], name);
}

#[test]
fn a_tool_name_past_its_bound_is_named_before_listening() {
    let mut host = tool();
    let name = [b'x'; NAME_BYTES + 1];
    host.name = Box::from(name.as_slice());
    let mut below = Queue::with_capacity(1);
    let refusal = Server::new(FIRST, 0, &[7; 32], Box::new([host]), limits(), &mut below).expect_err("overlong name");
    let Refused::Name { tool } = refusal else { panic!("name refusal") };
    assert_eq!(tool.as_ref(), name);
    assert!(below.is_empty());
}

#[test]
fn a_tool_schema_is_bounded_before_listening() {
    let schema_bytes = u32::try_from(tool().input_schema.len()).expect("schema length");
    let mut below = Queue::with_capacity(8);
    let _server = Server::new(FIRST, 0, &[7; 32], Box::new([tool()]), Limits { schema_bytes, ..limits() }, &mut below)
        .expect("schema at its bound");
    assert!(match below.pop() {
        Some(Below::Io(io::Request::Listen { .. })) => true,
        _ => false,
    });
    let mut oversized = tool();
    oversized.input_schema = skein_lib::bytes::concat(&[&oversized.input_schema, b" "]);
    let _refusal =
        Server::new(FIRST, 0, &[7; 32], Box::new([oversized]), Limits { schema_bytes, ..limits() }, &mut below)
            .expect_err("valid schema one byte past its bound");
    assert!(below.is_empty(), "refusal starts no listener");
}

#[test]
fn a_ping_answers_empty() {
    let mut h = Harness::new();
    h.authenticate();
    h.message(br#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#);
    assert_eq!(h.response()["result"], value!({}));
}

#[test]
fn notifications_are_not_answered() {
    let mut h = Harness::new();
    h.connect();
    for message in [
        br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#.as_slice(),
        br#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":1}}"#,
    ] {
        h.message(message);
        assert!(!drain(&mut h.below).iter().any(|r| match r {
            io::Request::Output { .. } => true,
            _ => false,
        }));
        assert_eq!(h.above.pop(), None);
    }
}

#[test]
fn a_request_with_an_id_but_no_method_is_refused() {
    let response = error_response(br#"{"jsonrpc":"2.0","id":3,"result":{}}"#);
    assert_eq!(response["id"], 3_u32);
    assert_eq!(response["error"], value!({"code":-32_600_i32,"message":"Invalid Request: no method"}));
}

#[test]
fn a_late_answer_is_ignored() {
    let mut h = Harness::new();
    h.connect();
    let call = h.call();
    h.server.answer(call, Answer::Text(b"done".as_slice().into()), &mut h.below);
    h.response();
    drain(&mut h.below);
    h.server.answer(call, Answer::Text(b"late".as_slice().into()), &mut h.below);
    assert!(h.below.is_empty());
}

#[test]
fn the_secret_is_absent_from_its_debug_view() {
    let h = Harness::new();
    let debug = format!("{:?}", h.server);
    assert!(!debug.contains(core::str::from_utf8(h.server.secret()).expect("hex")));
    assert!(debug.contains("secret_length: 64"));
    assert_eq!(secret_text(&[7; 32]), *b"0707070707070707070707070707070707070707070707070707070707070707");
}

#[test]
fn the_peer_s_end_closes_the_server() {
    let mut h = Harness::new();
    h.connect();
    h.call(); // End settles the whole server, without a cancel for this call.
    h.event(io::Event::Stream { owner: OWNER, up: stream::Up::End });
    assert!(drain(&mut h.below).contains(&io::Request::Close { entity: SOCKET }));
    assert_eq!(h.above.pop(), None);
    h.end();
    assert_eq!(h.above.pop(), Some(Up::Ended(Ended::Closed)));
    h.server.close(&mut h.above, &mut h.below);
    assert_eq!(h.above.pop(), None);
}

#[test]
fn json_escaping_keeps_utf8() {
    let text = b"quote\" slash\\ controls\x00\x1f\n\r\t \xc3\xa9";
    let quoted = json::quote(text, 1024).expect("quoted");
    let decoded: alloc::string::String = serde_json::from_slice(&quoted).expect("string");
    assert_eq!(decoded.as_bytes(), text);
}

#[test]
fn nested_arguments_keep_their_values() {
    let mut h = Harness::new();
    h.connect();
    h.message(br#"{"jsonrpc":"2.0","id":"a\"b","method":"tools/call","params":{"name":"finish","arguments":{"array":[true,null,2.5,{"text":"\u00e9"}],"method":"ping"}}}"#);
    let Some(Up::Call { call, input, .. }) = h.above.pop() else { panic!("call") };
    assert_eq!(
        serde_json::from_slice::<Value>(&input).expect("input"),
        value!({"array":[true,null,2.5_f64,{"text":"é"}],"method":"ping"})
    );
    h.server.answer(call, Answer::Error(b"tool failed".as_slice().into()), &mut h.below);
    let response = h.response();
    assert_eq!(response["id"], "a\"b");
    assert_eq!(response["result"]["isError"], true);
}

#[test]
fn an_id_past_its_bound_is_omitted_from_the_refusal() {
    let message = serde_json::to_vec(&value!({"jsonrpc":"2.0","id":"x".repeat(63),"method":"ping"})).expect("request");
    let response = error_response(&message);
    assert!(response.get("id").is_none());
    assert_eq!(response["error"]["code"], -32_600_i32);
}

#[test]
fn the_server_acknowledges_an_authenticated_connection() {
    let mut h = Harness::new();
    h.authenticate();
}

#[test]
fn a_cancelled_call_receives_nothing() {
    let mut h = Harness::new();
    h.connect();
    let call = h.call_with_id(b"7");
    h.cancel(b"7");
    assert_eq!(h.above.pop(), Some(Up::Cancel { call }));
    h.silent();
    h.cancel(b"7");
    h.silent();
    h.server.answer(call, Answer::Text(b"completed".as_slice().into()), &mut h.below);
    h.silent();
}

#[test]
fn a_cancelled_prompt_receives_no_verdict() {
    let mut h = Harness::new();
    h.connect();
    let call = h.prompt();
    h.cancel(b"7");
    assert_eq!(h.above.pop(), Some(Up::Cancel { call }));
    h.silent();
    h.server.verdict(
        call,
        Verdict::Allow { updated_input: br#"{"file_path":"file"}"#.as_slice().into() },
        &mut h.below,
    );
    h.silent();
}

#[test]
fn cancellation_distinguishes_integer_ids_and_decoded_string_ids() {
    let mut h = Harness::new();
    h.connect();
    let numeric = h.call_with_id(b"7");
    let string = h.call_with_id(br#""7""#);
    h.cancel(br#""\u0037""#);
    assert_eq!(h.above.pop(), Some(Up::Cancel { call: string }));
    h.cancel(br#""7""#);
    h.silent();
    h.cancel(b"7");
    assert_eq!(h.above.pop(), Some(Up::Cancel { call: numeric }));
    h.silent();
}

#[test]
fn unknown_or_malformed_cancels_are_silent() {
    let mut h = Harness::new();
    h.connect();
    let call = h.call_with_id(b"7");
    for id in [b"8".as_slice(), b"null", b"true", b"[7]", b"{}", b"7.5"] {
        h.cancel(id);
        h.silent();
    }
    for line in [
        br#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{}}"#.as_slice(),
        br#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":7,"requestId":8}}"#,
        br#"{"jsonrpc":"1.0","method":"notifications/cancelled","params":{"requestId":7}}"#,
    ] {
        h.message(line);
        h.silent();
    }
    h.server.answer(call, Answer::Text(b"done".as_slice().into()), &mut h.below);
    assert_eq!(h.response()["id"], 7_u32);
}

#[test]
fn a_cancel_with_a_request_id_of_its_own_is_refused_without_cancelling() {
    let mut h = Harness::new();
    h.connect();
    let call = h.call_with_id(b"7");
    h.message(br#"{"jsonrpc":"2.0","id":9,"method":"notifications/cancelled","params":{"requestId":7}}"#);
    assert_eq!(h.above.pop(), None);
    let response = h.response();
    assert_eq!(response["id"], 9_u32);
    assert_eq!(response["error"], value!({"code":-32_601_i32,"message":"Method not found"}));
    h.server.answer(call, Answer::Text(b"done".as_slice().into()), &mut h.below);
    assert_eq!(h.response()["id"], 7_u32);
}

#[test]
fn a_cancel_after_the_answer_is_ignored_even_while_output_waits() {
    let mut h = Harness::new();
    h.connect();
    let call = h.call();
    h.server.answer(call, Answer::Text(b"done".as_slice().into()), &mut h.below);
    let outputs = h.output_count();
    h.cancel(br#""opaque""#);
    assert_eq!(h.above.pop(), None);
    assert_eq!(h.output_count(), outputs, "no output for the late cancel");
    assert!(h.server.output.is_empty(), "the cancel queues no second answer");
    assert_eq!(h.response()["result"]["content"][0]["text"], "done");
}

#[test]
fn queued_answers_pause_reading_until_output_room_returns() {
    let mut h = Harness::with_limits(Limits { calls: 1, ..limits() });
    h.connect();
    h.message(br#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#);
    let records = drain(&mut h.below);
    assert!(records.iter().any(|r| match r {
        io::Request::Stream { down: Down::Demand { read: Read::Line { .. }, .. }, .. } => true,
        _ => false,
    }));
    let right = records
        .into_iter()
        .find_map(|r| match r {
            io::Request::Output { down: OutputDown::Room { right, .. }, .. } => Some(right),
            _ => None,
        })
        .expect("first answer room");
    h.message(br#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#);
    assert!(!drain(&mut h.below).iter().any(|r| match r {
        io::Request::Stream { down: Down::Demand { read: Read::Line { .. }, .. }, .. } => true,
        _ => false,
    }));
    h.event(io::Event::Output { owner: OWNER, up: OutputUp::Settled { right, outcome: OutputOutcome::Granted } });
    assert!(drain(&mut h.below).iter().any(|r| match r {
        io::Request::Stream { down: Down::Demand { read: Read::Line { .. }, .. }, .. } => true,
        _ => false,
    }));
}

#[test]
fn crlf_empty_deliveries_are_skipped() {
    let mut h = Harness::new();
    h.connect();
    for bytes in [b"\r".as_slice(), b"\n"] {
        h.event(io::Event::Stream { owner: OWNER, up: stream::Up::Bytes(bytes.into()) });
        assert!(!drain(&mut h.below).iter().any(|r| match r {
            io::Request::Output { .. } => true,
            _ => false,
        }));
    }
    h.message(br#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#);
    assert_eq!(h.response()["result"], value!({}));
}

#[test]
fn member_lookup_rejects_duplicates_and_skips_nested_names() {
    let document =
        json::collect(br#"{"nested":{"name":"inner"},"name":"first","name":"second"}"#).expect("complete JSON");
    assert!(json::field(&document, 0, b"name").is_none());
    let nested = json::field(&document, 0, b"nested").expect("nested object");
    let name = json::field(&document, nested, b"name").expect("nested name");
    assert_eq!(json::text(&document, name), Some(b"inner".as_slice()));
}
