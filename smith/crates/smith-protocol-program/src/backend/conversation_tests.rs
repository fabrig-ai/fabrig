use super::*;
use crate::backend::fixtures::COMPLETION;
use alloc::format;
use fixtures::records as active;
use fixtures::{env, records_with as running, request};
use smith_domain::run;

#[test]
fn an_unframed_tool_message_completes_without_any_partial() {
    let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(active());
    backend.line(&env(0),br#"{"type":"assistant","message":{"id":"unframed","content":[{"type":"tool_use","id":"t","name":"mcp__smith__finish","input":{}}],"usage":{"input_tokens":17,"output_tokens":3}}}"#,&mut up,&mut below);
    let Some(ToDomain::Completed { owner, completion }) = up.pop() else {
        panic!("unframed completion");
    };
    assert_eq!(owner, COMPLETION);
    assert_eq!(completion.usage.input_tokens, Some(17));
    assert!(backend.turns.message.is_none());
}

#[test]
fn an_open_next_message_does_not_receive_a_duplicate_nudge() {
    let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(active());
    backend.line(
        &env(0),
        br#"{"type":"assistant","message":{"id":"one","content":[{"type":"text","text":"thinking"}]}}"#,
        &mut up,
        &mut below,
    );
    backend.line(
        &env(0),
        br#"{"type":"stream_event","event":{"type":"message_start","message":{"id":"next"}}}"#,
        &mut up,
        &mut below,
    );
    assert!(backend.current.owner().is_none(), "the first message was delivered");
    let mut next = request(&backend);
    let FromDomain::Complete { prompt, owner, .. } = &mut next else {
        panic!("next completion");
    };
    *owner = Token::new(81);
    prompt.messages = Box::new([llm::Message {
        role: llm::Role::User,
        content: Box::new([llm::Block::Text { text: b"finish now".as_slice().into(), replay: None }]),
    }]);
    backend.resume(&env(0), Complete::from_request(next), &mut up, &mut below);
    assert!(backend.outgoing.is_none());
    assert_eq!(backend.current.owner(), Some(Token::new(81)));
    assert!(below.is_empty());
}

#[test]
fn a_line_outside_the_stream_grammar_is_a_program_failure() {
    let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(active());
    backend.line(&env(0), br#"{"other":true}"#, &mut up, &mut below);
    let Some(ToDomain::Failed { failure, .. }) = up.pop() else {
        panic!("program failure");
    };
    assert_eq!(failure, llm::Failure::Program { exit: None });
}
#[test]
fn a_result_without_an_assistant_hands_the_nudge_to_the_domain() {
    let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(active());
    backend.line(&env(0), br#"{"type":"result","subtype":"success","is_error":false}"#, &mut up, &mut below);
    let Some(ToDomain::Completed { completion, .. }) = up.pop() else {
        panic!("no-tool completion");
    };
    assert!(completion.content.is_empty());
    assert_eq!(completion.stop, llm::Stop::EndTurn);
    assert_eq!(completion.usage, llm::Usage::ZERO);
}

fn sub_agent_call(input: &[u8], served: bool) -> llm::Decoded {
    let mut backend = active();
    let Some(Complete { prompt, .. }) = backend.current.request_mut() else {
        panic!("completion");
    };
    prompt.served = if served { Box::new([llm::Served::SubAgent]) } else { Box::default() };
    let mut up = Queue::with_capacity(32);
    let mut below = Queue::with_capacity(64);
    let line = skein_lib::bytes::concat(&[
        br#"{"type":"assistant","message":{"id":"unframed","content":[{"type":"tool_use","id":"t","name":"mcp__smith__sub_agent","input":"#,
        input,
        b"}]}}",
    ]);
    backend.line(&env(0), &line, &mut up, &mut below);
    let Some(ToDomain::Completed { completion, .. }) = up.pop() else {
        panic!("completion");
    };
    let mut content = completion.content.into_iter();
    let llm::Said::ToolCall { call, .. } = content.next().expect("one tool call") else {
        panic!("tool call");
    };
    assert!(content.next().is_none());
    call
}

#[test]
fn a_served_sub_agent_call_decodes_inspect_only() {
    assert_eq!(
        sub_agent_call(br#"{"brief":"Read lib.rs","tools":["inspect"]}"#, true),
        llm::Decoded::Served {
            ask: run::Ask::SubAgent {
                brief: b"Read lib.rs".as_slice().into(),
                families: run::charter::Families {
                    tools: run::charter::Tools { inspect: true, modify: false, shell: false },
                    agents: false,
                },
                llm: None,
                share: run::Share { turns: None, time: None },
            }
        }
    );
}

#[test]
fn a_sub_agent_asking_to_write_is_invalid_naming_tools() {
    for input in [
        br#"{"brief":"Read lib.rs","tools":["inspect","modify"]}"#.as_slice(),
        br#"{"brief":"Read lib.rs","tools":["shell"]}"#,
    ] {
        assert_eq!(
            sub_agent_call(input, true),
            llm::Decoded::Invalid { problem: llm::Problem::BadValue { field: b"tools".as_slice().into() } }
        );
    }
}

#[test]
fn a_sub_agent_call_without_a_brief_is_missing_it() {
    assert_eq!(
        sub_agent_call(br#"{"tools":["inspect"]}"#, true),
        llm::Decoded::Invalid { problem: llm::Problem::Missing { field: b"brief".as_slice().into() } }
    );
}

#[test]
fn the_unoffered_sub_agent_tool_is_not_executed() {
    assert_eq!(
        sub_agent_call(br#"{"brief":"Read lib.rs","tools":["inspect"]}"#, false),
        llm::Decoded::Invalid { problem: llm::Problem::UnknownTool }
    );
}

fn delivery_batch(native: Option<&str>, native_first: bool) -> llm::Completion {
    use serde_json::{Value, json};
    let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(active());
    let Some(Complete { prompt, deliver, .. }) = backend.current.request_mut() else { panic!("completion") };
    prompt.served = Box::new([llm::Served::Deliver]);
    *deliver = Some(run::outcome::ChangeSpec { checks_must_pass: true, fields: Box::default() });
    let delivery = json!({"type":"tool_use","id":"delivery","name":"mcp__smith__deliver","input":{"fields":{}}});
    let content = Value::Array(match native {
        Some(name) => {
            let native = json!({"type":"tool_use","id":"native","name":name,"input":{}});
            if native_first { [native, delivery].into() } else { [delivery, native].into() }
        }
        None => [delivery].into(),
    });
    let line = json!({"type":"assistant","message":{"id":"batch","content":content}});
    backend.line(&env(0), &serde_json::to_vec(&line).expect("assistant record"), &mut up, &mut below);
    let Some(ToDomain::Completed { completion, .. }) = up.pop() else { panic!("completion") };
    completion
}

#[test]
fn a_mutating_native_call_refuses_delivery_in_either_order() {
    for native in ["Write", "Edit", "Bash"] {
        for native_first in [true, false] {
            let completion = delivery_batch(Some(native), native_first);
            let (native_block, delivery_block) = if native_first { (0, 1) } else { (1, 0) };
            let Some(llm::Said::ToolCall { call: llm::Decoded::Builtin { effect }, name, .. }) =
                completion.content.get(native_block)
            else {
                panic!("expected a native call: {:?}", completion.content);
            };
            assert_eq!(name.as_ref(), native.as_bytes());
            assert_eq!(*effect, smith_domain::tools::Effect::Write);
            let Some(llm::Said::ToolCall { call: llm::Decoded::Refused { text }, name, .. }) =
                completion.content.get(delivery_block)
            else {
                panic!("{native} native_first={native_first}: {:?}", completion.content);
            };
            assert_eq!(name.as_ref(), b"deliver");
            assert_eq!(text.as_ref(), b"Wait for the mutation result, verify the intended change, then retry deliver in a separate assistant message.");
        }
    }
}

#[test]
fn delivery_without_a_native_mutation_decodes_as_a_run_ask() {
    for native in [None, Some("Read"), Some("Glob"), Some("Grep")] {
        let completion = delivery_batch(native, false);
        let Some(llm::Said::ToolCall { call: llm::Decoded::Served { ask: run::Ask::Deliver { .. } }, .. }) =
            completion.content.first()
        else {
            panic!("{native:?}: {:?}", completion.content);
        };
    }
}

#[test]
fn arrays_keep_both_boundary_tokens() {
    // Reader records count both opening and closing container brackets.
    for (bytes, count) in [
        (b"[]".as_slice(), 2),
        (b"[[]]".as_slice(), 4),
        (b"[[[]]]".as_slice(), 6),
        (b"[0]".as_slice(), 3),
        (b"[0,0]".as_slice(), 4),
    ] {
        let length = u32::try_from(bytes.len()).unwrap();
        let document = stream::collect(bytes, length, Settings::stream_tokens(length)).expect("bounded JSON");
        assert_eq!(document.len(), count);
    }
}

// The review's observed service ceiling: six escapes per 65,536 answer bytes,
// plus the existing 65,536-byte line framing allowance. This is never enlarged
// to accommodate a token-derived fixture.
const REVIEW_LINE_BYTES: u32 = 458_752;

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "ordinary JSON fixture builder, programming-model.md, section 10.2"
)]
fn dense_result(element: &[u8], length: u32) -> alloc::vec::Vec<u8> {
    const PREFIX: &[u8] = br#"{"type":"result","padding":["#;
    const SUFFIX: &[u8] = b"]}";
    let length = usize::try_from(length).unwrap();
    let room = length.checked_sub(PREFIX.len()).unwrap().checked_sub(SUFFIX.len()).unwrap();
    let width = element.len().checked_add(1).unwrap();
    let count = room.checked_add(1).unwrap().checked_div(width).unwrap();
    let mut bytes = PREFIX.to_vec();
    let mut elements = [element, b",".as_slice()].concat().repeat(count);
    elements.pop();
    bytes.append(&mut elements);
    bytes.extend_from_slice(SUFFIX);
    bytes.resize(length, b' ');
    bytes
}

fn result_in_stdout(element: &[u8], length: u32) -> Queue<ToDomain> {
    // Backend::new owns one 4096-byte deferred stdout intake.
    const READ_BYTES: usize = 4096;
    let mut backend = running(fixtures::backend_with_line_bytes(REVIEW_LINE_BYTES));
    let mut bytes = dense_result(element, length);
    bytes.push(b'\n');
    let mut up = Queue::with_capacity(32);
    let mut below = Queue::with_capacity(64);
    // The real stdout entrance retains at most one 4096-byte read at a time.
    for chunk in bytes.chunks(READ_BYTES) {
        for byte in chunk {
            backend.intake.push(*byte).unwrap();
        }
        backend.consume_stdout(&env(0), &mut up, &mut below);
    }
    up
}

#[test]
fn a_dense_result_at_the_line_bound_decodes() {
    // Empty arrays hold more tokens and depth per byte: the line bound's worst case.
    let mut up = result_in_stdout(b"[]", REVIEW_LINE_BYTES);
    let Some(ToDomain::Completed { completion, .. }) = up.pop() else { panic!("result at line bound") };
    assert_eq!(completion.stop, llm::Stop::EndTurn);
}

#[test]
fn a_result_past_the_line_bound_is_refused() {
    let mut up = result_in_stdout(b"0", REVIEW_LINE_BYTES.checked_add(1).unwrap());
    let Some(ToDomain::Failed { failure, detail, .. }) = up.pop() else { panic!("line overflow") };
    assert_eq!(failure, llm::Failure::Program { exit: None });
    assert_eq!(detail.as_ref(), b"smith: the program stream exceeds its line bound");
}

#[test]
fn a_result_with_the_reviews_ignored_array_decodes() {
    // The review's 131,610 zeros plus seven container/key/value records:
    // 131,617 tokens, encoded in 263,249 bytes, below REVIEW_LINE_BYTES.
    const REVIEW_RESULT_BYTES: u32 = 263_249;
    let mut up = result_in_stdout(b"0", REVIEW_RESULT_BYTES);
    let Some(ToDomain::Completed { completion, .. }) = up.pop() else { panic!("review result") };
    assert_eq!(completion.stop, llm::Stop::EndTurn);
}

// Queue capacities used by the existing conversation step harness.
const UP_EVENTS: u32 = 32;
const BELOW_EFFECTS: u32 = 64;

const STATUS: &[u8] = br#"{"type":"system","subtype":"status","status":null}"#;
const REPLY: &[u8] = br#"{"type":"assistant","message":{"id":"reply","content":[{"type":"text","text":"Hello."}]}}"#;
const RESULT: &[u8] = br#"{"type":"result","is_error":false,"terminal_reason":"completed","stop_reason":"end_turn"}"#;

fn active_with_queues() -> (Backend, Queue<ToDomain>, Queue<Below>) {
    (active(), Queue::with_capacity(UP_EVENTS), Queue::with_capacity(BELOW_EFFECTS))
}

fn expected_reply() -> Box<[llm::Said]> {
    Box::new([llm::Said::Text { text: b"Hello.".as_slice().into(), replay: None }])
}

fn finished_reply(up: &Queue<ToDomain>) -> &llm::Completion {
    for event in up {
        match event {
            ToDomain::Completed { completion, .. } => return completion,
            ToDomain::BuiltinResult { .. }
            | ToDomain::ProgramBackgroundEnded { .. }
            | ToDomain::ReadVersion { .. }
            | ToDomain::Usage { .. }
            | ToDomain::Failed { .. }
            | ToDomain::Cancelled { .. }
            | ToDomain::Text { .. } => {}
        }
    }
    panic!("completed reply")
}

fn reply_after_notice(notice: &[u8]) -> (Backend, Queue<ToDomain>) {
    let (mut backend, mut up, mut below) = active_with_queues();
    backend.line(&env(0), notice, &mut up, &mut below);
    backend.line(&env(0), REPLY, &mut up, &mut below);
    backend.line(&env(0), RESULT, &mut up, &mut below);
    (backend, up)
}

#[test]
fn status_before_a_completion_preserves_the_reply() {
    let (backend, up) = reply_after_notice(STATUS);
    assert_eq!(finished_reply(&up).content, expected_reply());
    assert_eq!(backend.startup.phase(), State::Running);
}

#[test]
fn status_after_a_tool_result_preserves_the_next_completion() {
    let (mut backend, mut up, mut below) = active_with_queues();
    backend.line(&env(0), br#"{"type":"assistant","message":{"id":"call","content":[{"type":"tool_use","id":"read","name":"Read","input":{}}]}}"#, &mut up, &mut below);
    backend.line(
        &env(0),
        br#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"read","content":"file text"}]}}"#,
        &mut up,
        &mut below,
    );
    while backend.pop_measure().is_some() {}
    backend.resume(&env(0), Complete::from_request(request(&backend)), &mut up, &mut below);
    up = Queue::with_capacity(UP_EVENTS);
    backend.line(&env(0), STATUS, &mut up, &mut below);
    backend.line(&env(0), REPLY, &mut up, &mut below);
    backend.line(&env(0), RESULT, &mut up, &mut below);
    assert_eq!(finished_reply(&up).content, expected_reply());
    assert_eq!(backend.startup.phase(), State::Running);
}

fn second_turn() -> (Backend, Queue<ToDomain>, Queue<Below>) {
    let (mut backend, mut up, mut below) = active_with_queues();
    let Some(Complete { prompt, .. }) = backend.current.request_mut() else { panic!("complete") };
    prompt.served = Box::new([llm::Served::Finish]);
    backend.line(&env(0), REPLY, &mut up, &mut below);
    backend.line(&env(0), RESULT, &mut up, &mut below);
    while backend.pop_measure().is_some() {}
    let mut next = request(&backend);
    let FromDomain::Complete { prompt, .. } = &mut next else { panic!("complete") };
    prompt.served = Box::new([llm::Served::Finish]);
    prompt.messages = Box::new([llm::Message {
        role: llm::Role::User,
        content: Box::new([llm::Block::Text { text: b"second message".as_slice().into(), replay: None }]),
    }]);
    backend.resume(&env(0), Complete::from_request(next), &mut up, &mut below);
    up = Queue::with_capacity(UP_EVENTS);
    (backend, up, below)
}

#[test]
fn a_valid_later_init_allows_the_second_turn() {
    let (mut backend, mut up, mut below) = second_turn();
    let line = stream::tests::init_line(&["mcp__smith__finish"]);
    backend.line(&env(0), &line, &mut up, &mut below);
    backend.line(&env(0), STATUS, &mut up, &mut below);
    backend.line(&env(0), REPLY, &mut up, &mut below);
    backend.line(&env(0), RESULT, &mut up, &mut below);
    assert_eq!(finished_reply(&up).stop, llm::Stop::EndTurn);
    assert_eq!(backend.startup.phase(), State::Running);
}

fn init_failure(mut up: Queue<ToDomain>) -> (llm::Failure, Box<[u8]>) {
    let Some(ToDomain::Failed { failure, detail, .. }) = up.pop() else { panic!("init failure: {up:?}") };
    assert!(up.is_empty(), "startup failure has no other domain event");
    (failure, detail)
}

fn stdout(backend: &mut Backend, bytes: Box<[u8]>, up: &mut Queue<ToDomain>, below: &mut Queue<Below>) {
    backend.from_io(
        &env(1),
        BelowEvent::Io(io::Event::Stream {
            owner: backend.process.pipes().output.expect("stdout"),
            up: skein_lib::stream::Up::Bytes(bytes),
        }),
        up,
        below,
    );
}

fn assert_init_failure(line: &[u8], failure: llm::Failure, detail: &[u8]) {
    let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(fixtures::starting());
    backend.current.request_mut().expect("startup request").prompt.served = Box::new([llm::Served::Finish]);
    let valid = stream::tests::init_line(&["mcp__smith__finish"]);
    stdout(&mut backend, skein_lib::bytes::concat(&[STATUS, b"\n", line, b"\n", &valid, b"\n"]), &mut up, &mut below);
    while backend.pop_measure().is_some() {}
    backend.fire(&env(1), &mut up, &mut below);
    assert_eq!(backend.startup.phase(), State::Ending, "a following valid init cannot rescue startup");
    assert_eq!(init_failure(up), (failure, detail.into()));

    let (mut later, mut up, mut below) = second_turn();
    later.line(&env(1), line, &mut up, &mut below);
    assert_eq!(init_failure(up), (failure, detail.into()));
}

const CONNECTED_SERVER: &[u8] = br#"[{"name":"smith","status":"connected"}]"#;
const FINISH_LISTED: &[u8] = br#"["mcp__smith__finish"]"#;

fn inventory_line(servers: &[u8], tools: &[u8]) -> Box<[u8]> {
    skein_lib::bytes::concat(&[
        br#"{"type":"system","subtype":"init","payload":"private fixture payload","mcp_servers":"#,
        servers,
        br#", "tools":"#,
        tools,
        b"}",
    ])
}

#[test]
fn a_later_init_checks_the_same_mcp_handshake_as_startup() {
    let cases: &[(&[u8], &[u8], &[u8])] = &[
        (b"[]", FINISH_LISTED, b"no MCP server listed"),
        (
            br#"[{"name":"smith","status":"private fixture status"}]"#,
            FINISH_LISTED,
            b"smith's MCP server is not connected",
        ),
        (br#"[{"name":"private fixture server","status":"connected"}]"#, FINISH_LISTED, b"unexpected MCP server set"),
        (
            br#"[{"name":"smith","status":"connected"},{"name":"private fixture extra server","status":"connected"}]"#,
            FINISH_LISTED,
            b"unexpected MCP server set",
        ),
        (CONNECTED_SERVER, b"[]", b"missing MCP tools"),
        (
            CONNECTED_SERVER,
            br#"["mcp__smith__finish","mcp__smith__private fixture tool"]"#,
            b"unexpected or repeated MCP tools",
        ),
        (CONNECTED_SERVER, br#"["mcp__smith__finish","mcp__smith__finish"]"#, b"unexpected or repeated MCP tools"),
    ];
    for (servers, tools, reason) in cases {
        let line = inventory_line(servers, tools);
        let detail = skein_lib::bytes::concat(&[b"smith: the program started without smith's tools: ", reason]);
        assert_init_failure(&line, llm::Failure::Untooled, &detail);
    }
}

#[test]
fn a_malformed_inventory_is_not_an_mcp_handshake_failure() {
    for (servers, tools) in [
        (b"[]".as_slice(), b"[42]".as_slice()),
        (b"{}", FINISH_LISTED),
        (CONNECTED_SERVER, b"\"private fixture tools\""),
        (br#"[{"name":"smith","status":false}]"#, FINISH_LISTED),
        (br#"[{"name":"smith"}]"#, FINISH_LISTED),
    ] {
        assert_init_failure(
            &inventory_line(servers, tools),
            llm::Failure::Program { exit: None },
            b"smith: the program sent a malformed system/init inventory",
        );
    }
}

#[test]
fn pre_init_notices_never_replace_init_or_extend_startup() {
    let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(fixtures::starting());
    let until = backend.startup.startup_deadline().expect("startup deadline");
    let notices = skein_lib::bytes::concat(&[
        STATUS,
        b"\n",
        br#"{"type":"system","subtype":"thinking_tokens"}
{"type":"system","subtype":"new_notice"}
{"type":"new_notice"}
"#,
    ]);
    stdout(&mut backend, notices, &mut up, &mut below);
    assert!(up.is_empty());
    assert_eq!(backend.startup.phase(), State::Starting);
    assert_eq!(backend.startup.startup_deadline(), Some(until));
    let mut at_deadline = env(1);
    at_deadline.now = until;
    backend.fire(&at_deadline, &mut up, &mut below);
    assert_eq!(
        init_failure(up),
        (llm::Failure::Program { exit: None }, b"smith: the program did not initialize".as_slice().into()),
    );
}

#[test]
fn startup_refuses_bad_frames_and_premature_records() {
    const DECODE: &[u8] = b"smith: the program stream does not decode";
    let cases: &[(&[u8], &[u8])] = &[
        (b"\n", DECODE),
        (b"{\"private fixture payload\":\n", DECODE),
        (br#"{"type":"new_notice"}{"type":"new_notice"}
"#, DECODE),
        (b"{\"type\":42}\n", b"smith: program record: decode fields: malformed record"),
        (b"{\"type\":\"system\"}\n", b"smith: program system: decode fields: malformed record"),
        (b"{\"type\":\"system\",\"subtype\":\"api_retry\"}\n", b"smith: the program sent system before system/init"),
        (b"{\"type\":\"system\",\"subtype\":\"compact_boundary\"}\n", b"smith: the program sent system before system/init"),
        (b"{\"type\":\"control_response\"}\n", b"smith: the program sent control_response before system/init"),
        (b"{\"type\":\"stream_event\"}\n", b"smith: the program sent stream_event before system/init"),
        (b"{\"type\":\"user\",\"message\":{\"content\":\"tool answer\"}}\n", b"smith: the program sent user before system/init"),
        (b"{\"type\":\"assistant\",\"message\":{\"id\":\"reply\",\"content\":[{\"type\":\"text\",\"text\":\"reply\"}]}}\n", b"smith: the program sent assistant before system/init"),
        (b"{\"type\":\"result\",\"is_error\":false}\n", b"smith: the program sent result before system/init"),
        (
            br#"{"type":"rate_limit_event","rate_limit_info":{"status":"rejected","rateLimitType":"five_hour"}}
"#,
            b"smith: the program sent rate_limit_event before system/init",
        ),
    ];
    for (line, detail) in cases {
        let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(fixtures::starting());
        stdout(&mut backend, (*line).into(), &mut up, &mut below);
        assert_eq!(init_failure(up), (llm::Failure::Program { exit: None }, (*detail).into()));
    }
}

#[test]
fn a_summary_init_offering_tools_is_a_program_fault() {
    let line = stream::tests::init_line(&["mcp__smith__finish"]);
    for later in [false, true] {
        let (mut backend, mut up, mut below) = second_turn();
        let Some(Complete { prompt, .. }) = backend.current.request_mut() else { panic!("request") };
        prompt.purpose = llm::Purpose::Compaction { room: 1000 };
        if !later {
            fixtures::preparing(&mut backend);
        }
        backend.line(&env(0), &line, &mut up, &mut below);
        assert_eq!(
            init_failure(up),
            (llm::Failure::Program { exit: None }, b"smith: summary program offered tools".as_slice().into()),
        );
    }
}

#[test]
fn a_later_init_rechecks_the_runs_builtin_grants() {
    let (mut backend, mut up, mut below) = second_turn();
    let line = stream::tests::init_line(&["mcp__smith__finish", "Read"]);
    backend.line(&env(0), &line, &mut up, &mut below);
    assert_eq!(
        init_failure(up),
        (
            llm::Failure::Program { exit: None },
            b"smith: the program offers a built-in tool the run did not grant: Read".as_slice().into()
        )
    );
}

#[test]
fn an_unknown_builtin_is_not_repeated_in_the_detail() {
    assert_init_failure(
        &inventory_line(b"[]", br#"["mcp__smith__finish","private fixture builtin"]"#),
        llm::Failure::Program { exit: None },
        b"smith: the program offers a built-in tool the run did not grant",
    );
}

#[test]
fn an_unknown_system_subtype_preserves_the_reply() {
    let (backend, up) = reply_after_notice(br#"{"type":"system","subtype":"something_new"}"#);
    assert_eq!(finished_reply(&up).content, expected_reply());
    assert_eq!(backend.startup.phase(), State::Running);
}

#[test]
fn thinking_tokens_is_a_notice_without_state_or_measure() {
    let (mut backend, mut up, mut below) = active_with_queues();
    backend.line(
        &env(0),
        br#"{"type":"system","subtype":"thinking_tokens","estimated_tokens":50,"estimated_tokens_delta":50}"#,
        &mut up,
        &mut below,
    );
    assert_eq!(backend.startup.phase(), State::Running);
    assert!(backend.turns.message.is_none());
    assert_eq!(backend.turns.closed, 0);
    assert!(backend.pop_measure().is_none());
    assert!(up.is_empty());
    assert!(below.is_empty());
}

fn advisor_request(backend: &Backend, owner: u64) -> Complete {
    let mut complete = Complete::from_request(request(backend));
    complete.owner = Token::new(owner);
    complete.prompt.served = Box::new([llm::Served::Finish]);
    complete.prompt.tools.inspect = true;
    complete.outcome.report = Some(run::outcome::TextSpec { max: 128, fields: Box::default() });
    complete
}

#[test]
fn unknown_top_level_records_preserve_the_active_turn() {
    let mut harness = fixtures::Harness::new(active());
    let first = advisor_request(&harness.backend, COMPLETION.raw());
    harness.backend.current.retain(first, &mut harness.up);
    unknown_notices(&mut harness);
    harness.backend.line(&env(0), TOOL_RECORD, &mut harness.up, &mut harness.below);
    let Some(ToDomain::Completed { owner, completion }) = harness.up.pop() else { panic!("tool completion") };
    assert_eq!(owner, COMPLETION);
    let [llm::Said::ToolCall { id, name, call: llm::Decoded::Builtin { .. }, .. }] = completion.content.as_ref() else {
        panic!("built-in call")
    };
    assert_eq!(id.as_ref(), b"t");
    assert_eq!(name.as_ref(), b"Read");
    unknown_notices(&mut harness);
    harness.backend.line(
        &env(0),
        br#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t","content":"file text"}]}}"#,
        &mut harness.up,
        &mut harness.below,
    );
    let Some(ToDomain::BuiltinResult { owner, id, text, error, .. }) = harness.up.pop() else {
        panic!("paired built-in result")
    };
    assert_eq!(owner, COMPLETION);
    assert_eq!(id.as_ref(), b"t");
    assert_eq!(text.as_ref(), b"file text");
    assert!(!error);
    assert!(harness.up.is_empty());
    while harness.backend.pop_measure().is_some() {}
    let next = advisor_request(&harness.backend, OUTCOME_OWNER);
    harness.backend.resume(&env(0), next, &mut harness.up, &mut harness.below);
    harness.backend.line(&env(0), OUTCOME_MESSAGE, &mut harness.up, &mut harness.below);
    harness.backend.line(&env(0), OUTCOME_RESULT, &mut harness.up, &mut harness.below);
    advisor_finish(&harness.up);
    assert_eq!(harness.backend.startup.phase(), State::Running);
    assert!(harness.backend.turns.result);
    assert!(harness.backend.turns.ready.is_empty());
    assert!(harness.backend.turns.message.is_none());
    assert!(harness.below.is_empty(), "no interrupt, restart or extra input");
}

fn unknown_notices(harness: &mut fixtures::Harness) {
    // Synthetic future kinds: the live rejected record is unknown.
    for notice in [
        br#"{"type":"future_notice"}"#.as_slice(),
        br#"{"type":"future_progress","message":{"content":[]},"usage":{"output_tokens":999}}"#,
    ] {
        let owner = harness.backend.current.owner();
        let closed = harness.backend.turns.closed;
        let calls = harness.backend.ledger.len();
        let measures = harness.backend.measures.len();
        harness.backend.line(&env(0), notice, &mut harness.up, &mut harness.below);
        assert!(harness.up.is_empty(), "unknown notice emitted {:?}", harness.up.pop());
        assert!(harness.below.is_empty(), "unknown notice changed the process");
        assert_eq!(harness.backend.measures.len(), measures);
        assert_eq!(harness.backend.startup.phase(), State::Running);
        assert_eq!(harness.backend.current.owner(), owner);
        assert_eq!(harness.backend.turns.closed, closed);
        assert_eq!(harness.backend.ledger.len(), calls);
    }
}

// The advisor fixture's completion after its two tool messages.
const OUTCOME_OWNER: u64 = 82;
const OUTCOME_MESSAGE: &[u8] = br#"{"type":"assistant","message":{"id":"outcome","content":[{"type":"text","text":"before"},{"type":"tool_use","id":"s","name":"StructuredOutput","input":{}},{"type":"text","text":"after"}],"usage":{"input_tokens":17,"output_tokens":3}}}"#;
const OUTCOME_RESULT: &[u8] =
    br#"{"type":"result","structured_output":{"outcome":{"form":"report","text":"done","fields":{}}}}"#;

fn advisor_tools(harness: &mut fixtures::Harness, assistant: &[u8], results: &[u8], owner: u64, calls: usize) {
    harness.backend.line(&env(0), assistant, &mut harness.up, &mut harness.below);
    let Some(ToDomain::Completed { owner: got, completion }) = harness.up.pop() else { panic!("tool completion") };
    assert_eq!(got, Token::new(owner));
    assert_eq!(completion.content.len(), calls);
    harness.backend.line(&env(0), results, &mut harness.up, &mut harness.below);
    for _ in 0..calls {
        let Some(ToDomain::BuiltinResult { owner: got, .. }) = harness.up.pop() else { panic!("built-in result") };
        assert_eq!(got, Token::new(owner));
    }
    assert!(harness.up.is_empty());
    while harness.backend.pop_measure().is_some() {}
    let next = advisor_request(&harness.backend, owner.checked_add(1).unwrap());
    harness.backend.resume(&env(0), next, &mut harness.up, &mut harness.below);
}

#[test]
fn advisor_two_reads_reaches_next_completion() {
    for framed in [false, true] {
        advisor_two_reads(framed);
    }
}

fn advisor_two_reads(framed: bool) {
    // The tool order is retained evidence. The post-tool StructuredOutput boundary
    // is a reachable design-admitted transition, not walk-79's proven rejected record.
    let mut harness = fixtures::Harness::new(active());
    let first = advisor_request(&harness.backend, 80);
    harness.backend.current.retain(first, &mut harness.up);
    advisor_tools(&mut harness,
        br#"{"type":"assistant","message":{"id":"one","content":[{"type":"tool_use","id":"a","name":"Read","input":{"file_path":"src/main.rs"}},{"type":"tool_use","id":"b","name":"Glob","input":{"pattern":"*"}},{"type":"tool_use","id":"c","name":"Read","input":{"file_path":".forgejo/workflows/ci.yml"}}]}}"#,
        br#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"a","content":"source"},{"type":"tool_result","tool_use_id":"b","content":"paths"},{"type":"tool_result","tool_use_id":"c","content":"workflow"}]}}"#, 80, 3);
    advisor_tools(&mut harness,
        br#"{"type":"assistant","message":{"id":"two","content":[{"type":"tool_use","id":"d","name":"Read","input":{"file_path":"CONTRIBUTING.md"}},{"type":"tool_use","id":"e","name":"Read","input":{"file_path":"README.md"}}]}}"#,
        br#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"d","content":"contributing"},{"type":"tool_result","tool_use_id":"e","content":"readme"}]}}"#, 81, 2);
    for record in [
        OUTCOME_MESSAGE,
        br#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"s","content":"accepted"}]}}"#,
    ] {
        harness.backend.line(&env(0), record, &mut harness.up, &mut harness.below);
        assert!(harness.up.is_empty(), "held outcome, got {:?}", harness.up.pop());
    }
    advisor_tail(&mut harness, framed);
    harness.backend.line(&env(0), OUTCOME_RESULT, &mut harness.up, &mut harness.below);
    advisor_finish(&harness.up);
    assert_eq!(harness.backend.turns.closed, 4);
    assert_eq!(harness.backend.turns.ready.len(), 1);
    assert_eq!(harness.backend.current.owner(), None);
    while harness.backend.pop_measure().is_some() {}
    harness.up = Queue::with_capacity(UP_EVENTS);
    let next = advisor_request(&harness.backend, 83);
    harness.backend.resume(&env(0), next, &mut harness.up, &mut harness.below);
    let tail = finished_reply(&harness.up);
    assert_eq!(tail.usage.input_tokens, Some(19));
    assert_eq!(tail.usage.output_tokens, Some(2));
    assert!(harness.backend.turns.ready.is_empty());
}

fn advisor_finish(up: &Queue<ToDomain>) {
    let completion = finished_reply(up);
    let [
        llm::Said::Text { text: before, .. },
        llm::Said::ToolCall { name, call, .. },
        llm::Said::Text { text: after, .. },
    ] = completion.content.as_ref()
    else {
        panic!("finish in held position")
    };
    assert_eq!(before.as_ref(), b"before");
    assert_eq!(after.as_ref(), b"after");
    assert_eq!(name.as_ref(), b"finish");
    let llm::Decoded::Served { ask: run::Ask::Finish { .. } } = call else { panic!("decoded finish") };
    assert_eq!(completion.usage.input_tokens, Some(17));
    assert_eq!(completion.usage.output_tokens, Some(3));
    let mut completions = 0_u32;
    for event in up {
        match event {
            ToDomain::Completed { owner, .. } => {
                assert_eq!(*owner, Token::new(OUTCOME_OWNER));
                completions = completions.checked_add(1).unwrap();
            }
            ToDomain::Text { .. } => {}
            ToDomain::BuiltinResult { .. }
            | ToDomain::ProgramBackgroundEnded { .. }
            | ToDomain::ReadVersion { .. }
            | ToDomain::Usage { .. }
            | ToDomain::Failed { .. }
            | ToDomain::Cancelled { .. } => panic!("only the held completion"),
        }
    }
    assert_eq!(completions, 1);
}

#[test]
fn rejected_records_name_the_kind_and_condition_without_payloads() {
    let cases: &[(&[u8], &[u8])] = &[
        (br#"{"private":"never repeat this"}"#, b"record: decode fields: malformed record"),
        (br#"{"type":null,"private":"never repeat this"}"#, b"record: decode fields: malformed record"),
        (br#"{"type":42,"private":"never repeat this"}"#, b"record: decode fields: malformed record"),
        (br#"{"type":{},"private":"never repeat this"}"#, b"record: decode fields: malformed record"),
        (br#"{"type":"system","private":"never repeat this"}"#, b"system: decode fields: malformed record"),
        (
            br#"{"type":"stream_event","event":{"type":"never repeat this"}}"#,
            b"stream_event: dispatch: unsupported record",
        ),
        (br#"{"type":"stream_event"}"#, b"stream_event: decode fields: malformed record"),
        (
            br#"{"type":"stream_event","event":{"type":"message_stop"}}"#,
            b"stream_event: close message: incomplete message boundary",
        ),
        (
            br#"{"type":"assistant","message":{"id":"m","content":[{"type":"never repeat this"}]}}"#,
            b"assistant: dispatch: unsupported record",
        ),
        (
            br#"{"type":"assistant","message":{"id":"m","content":[{"type":"tool_use","name":"Read","input":{}}]}}"#,
            b"assistant: decode fields: malformed record",
        ),
        (
            br#"{"type":"user","message":{"content":[{"type":"tool_result"}]}}"#,
            b"user: decode fields: malformed record",
        ),
    ];
    for (record, reason) in cases {
        let (mut backend, mut up, mut below) = active_with_queues();
        backend.line(&env(0), record, &mut up, &mut below);
        let Some(ToDomain::Failed { failure, detail, .. }) = up.pop() else { panic!("record rejected") };
        assert_eq!(failure, llm::Failure::Program { exit: None });
        assert_eq!(detail.as_ref(), skein_lib::bytes::concat(&[b"smith: program ", reason]).as_ref());
        assert!(detail.len() <= 256);
    }
}

fn advisor_tail(harness: &mut fixtures::Harness, framed: bool) {
    if framed {
        harness.backend.line(
            &env(0),
            br#"{"type":"stream_event","event":{"type":"message_start","message":{"id":"tail"}}}"#,
            &mut harness.up,
            &mut harness.below,
        );
        harness.backend.line(
            &env(0),
            br#"{"type":"stream_event","event":{"type":"content_block_start","index":0}}"#,
            &mut harness.up,
            &mut harness.below,
        );
    }
    harness.backend.line(&env(0), br#"{"type":"assistant","message":{"id":"tail","content":[{"type":"text","text":"Done."}],"usage":{"input_tokens":19,"output_tokens":2}}}"#, &mut harness.up, &mut harness.below);
    if framed {
        harness.backend.line(
            &env(0),
            br#"{"type":"stream_event","event":{"type":"message_stop"}}"#,
            &mut harness.up,
            &mut harness.below,
        );
    }
    assert!(harness.up.is_empty(), "outcome and tail wait for the result");
}

#[test]
fn unresolved_outcomes_release_on_retry_and_interrupt() {
    for interrupt in [false, true] {
        let mut harness = fixtures::Harness::new(active());
        let first = advisor_request(&harness.backend, 80);
        harness.backend.current.retain(first, &mut harness.up);
        harness.backend.line(&env(0), br#"{"type":"assistant","message":{"id":"outcome","content":[{"type":"tool_use","id":"s","name":"StructuredOutput","input":{}}]}}"#, &mut harness.up, &mut harness.below);
        advisor_tail(&mut harness, false);
        assert_eq!(harness.backend.turns.ready.len(), 1);
        if interrupt {
            harness.backend.turns.interrupted();
            assert_eq!(harness.backend.turns.closed, 1);
            let completion = harness.backend.turns.ready.pop().expect("interrupt terminal");
            assert!(completion.content.is_empty());
            assert_eq!(completion.usage, llm::Usage::ZERO);
        } else {
            harness.backend.turns.retry();
            assert_eq!(harness.backend.turns.closed, 0);
        }
        assert!(harness.backend.turns.ready.is_empty());
        assert!(harness.backend.turns.message.is_none());
    }
}

#[test]
fn an_unresolved_outcome_waits_for_stdout_without_polling() {
    let mut harness = fixtures::Harness::new(fixtures::running(fixtures::backend()));
    let first = advisor_request(&harness.backend, 80);
    harness.backend.current.retain(first, &mut harness.up);
    harness.backend.line(&env(0), br#"{"type":"assistant","message":{"id":"outcome","content":[{"type":"tool_use","id":"s","name":"StructuredOutput","input":{}}]}}"#, &mut harness.up, &mut harness.below);
    advisor_tail(&mut harness, false);
    while harness.backend.pop_measure().is_some() {}
    assert_eq!(harness.backend.turns.ready.len(), 1);
    for _ in 0_u32..2 {
        harness.backend.consume_stdout(&env(0), &mut harness.up, &mut harness.below);
        assert_eq!(harness.backend.intake_due, None, "only more stdout can resolve the held outcome");
        assert!(harness.backend.stdout_demanding);
        assert!(harness.up.is_empty());
    }
    for byte in br#"{"type":"result","structured_output":{"outcome":{"form":"report","text":"done","fields":{}}}}
"# {
        harness.backend.intake.push(*byte).unwrap();
    }
    harness.backend.consume_stdout(&env(0), &mut harness.up, &mut harness.below);
    assert_eq!(finished_reply(&harness.up).stop, llm::Stop::ToolUse);
}

fn rejected_record(mut backend: Backend, record: &[u8]) -> Box<[u8]> {
    let mut up = Queue::with_capacity(32);
    let mut below = Queue::with_capacity(64);
    backend.line(&env(0), record, &mut up, &mut below);
    let Some(ToDomain::Failed { detail, .. }) = up.pop() else { panic!("rejected record") };
    assert!(detail.len() <= 256);
    assert!(skein_lib::bytes::find(&detail, b"private-payload").is_none());
    detail
}

#[test]
fn program_failures_name_the_rejected_record_and_bound() {
    let syntax = rejected_record(active(), b"{");
    assert_eq!(syntax.as_ref(), b"smith: the program stream does not decode");
    let malformed = rejected_record(active(), br#"{"type":"assistant","message":{"id":"private-payload"}}"#);
    assert_eq!(malformed.as_ref(), b"smith: program assistant: decode fields: malformed record");
    receiving_bound_diagnostics();
    backlog_diagnostics();
    boundary_diagnostics();
    partial_bound_diagnostics();
    reply_bound_diagnostics();
    input_bound_diagnostics();
    id_bound_diagnostics();
    builtin_text_diagnostics();
    result_diagnostics();
    framed_block_diagnostics();
    let detail = rejected_record(active(), br#"{"type":"stream_event","event":{"type":"private-payload"}}"#);
    assert_eq!(detail.as_ref(), b"smith: program stream_event: dispatch: unsupported record");
}

const TEXT_RECORD: &[u8] =
    br#"{"type":"assistant","message":{"id":"m","content":[{"type":"text","text":"private-payload"}]}}"#;
const TOOL_RECORD: &[u8] =
    br#"{"type":"assistant","message":{"id":"m","content":[{"type":"tool_use","id":"t","name":"Read","input":{}}]}}"#;

fn accepted_record(mut backend: Backend, record: &[u8]) {
    let mut up = Queue::with_capacity(32);
    let mut below = Queue::with_capacity(64);
    backend.line(&env(0), record, &mut up, &mut below);
    for _ in 0..up.len() {
        if let Some(ToDomain::Failed { detail, .. }) = up.pop() {
            panic!("record at the bound: {detail:?}");
        }
    }
}

#[expect(clippy::disallowed_macros, reason = "ordinary record fixtures, programming-model.md 10.2")]
fn receiving_bound_diagnostics() {
    let held = skein_lib::len_u64(size_of::<llm::Said>()).checked_add(15).unwrap();
    for (which, bound, label, value) in
        [(0_u8, 1, "completion blocks", 1), (1, 15, "raw completion bytes", 15), (2, held, "completion bytes", held)]
    {
        for accepted in [true, false] {
            let mut backend = active();
            let maximum = if accepted { bound } else { bound.checked_sub(1).unwrap() };
            match which {
                0 => backend.turns.blocks = u32::try_from(maximum).unwrap(),
                1 => backend.turns.maximum_raw = u32::try_from(maximum).unwrap(),
                2 => backend.turns.maximum = maximum,
                _ => unreachable!(),
            }
            if accepted {
                accepted_record(backend, TEXT_RECORD);
            } else {
                let detail = rejected_record(backend, TEXT_RECORD);
                let expected = format!("smith: program assistant: {label}: value {value}, bound {maximum}");
                assert_eq!(detail.as_ref(), expected.as_bytes());
            }
        }
    }
}

fn backlog_diagnostics() {
    for count in [3, 4] {
        let mut backend = active();
        for _ in 0..count {
            backend.turns.ready.push(llm::Completion {
                served: llm::ServedSpeed::Unreported,
                reasoning_dropped: Box::default(),
                display_replay: Box::default(),
                content: Box::default(),
                stop: llm::Stop::EndTurn,
                usage: llm::Usage::ZERO,
            });
        }
        backend.turns.closed = count;
        if count == 3 {
            accepted_record(backend, TOOL_RECORD);
        } else {
            let detail = rejected_record(backend, TOOL_RECORD);
            assert_eq!(detail.as_ref(), b"smith: program assistant: completion backlog: value 5, bound 4");
        }
    }
}

fn boundary_diagnostics() {
    let mut backend = active();
    let mut up = Queue::with_capacity(32);
    let mut below = Queue::with_capacity(64);
    backend.line(
        &env(0),
        br#"{"type":"stream_event","event":{"type":"message_start","message":{"id":"m"}}}"#,
        &mut up,
        &mut below,
    );
    let detail = rejected_record(backend, br#"{"type":"result"}"#);
    assert_eq!(detail.as_ref(), b"smith: program result: close message: incomplete message boundary");
}

#[expect(clippy::disallowed_macros, reason = "ordinary record fixtures, programming-model.md 10.2")]
fn partial_bound_diagnostics() {
    let record = br#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"private-payload"}}}"#;
    for (bound, accepted) in [(15, true), (14, false)] {
        let mut backend = active();
        backend.settings.translation.client.answer = bound;
        backend.current.request_mut().unwrap().deltas.text = true;
        if accepted {
            accepted_record(backend, record);
        } else {
            let detail = rejected_record(backend, record);
            assert_eq!(detail.as_ref(), b"smith: program stream_event: partial text bytes: value 15, bound 14");
        }
    }
    for (index, accepted) in [(7_u32, true), (8, false)] {
        let mut backend = active();
        backend.current.request_mut().unwrap().deltas.text = true;
        let record = format!(
            r#"{{"type":"stream_event","event":{{"type":"content_block_delta","index":{index},"delta":{{"type":"text_delta","text":"x"}}}}}}"#
        );
        if accepted {
            accepted_record(backend, record.as_bytes());
        } else {
            let detail = rejected_record(backend, record.as_bytes());
            assert_eq!(detail.as_ref(), b"smith: program stream_event: completion blocks: value 9, bound 8");
        }
    }
}

#[expect(clippy::disallowed_macros, reason = "ordinary record fixtures, programming-model.md 10.2")]
fn reply_bound_diagnostics() {
    let record = br#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t","content":"private-payload"}]}}"#;
    for (held, accepted) in [(25, true), (26, false)] {
        let mut backend = active();
        backend.settings.translation.rendered_result = 1;
        let mut call = reply_tests::call(b"held");
        call.builtin = true;
        call.answer = Some(mcp::Answer::Text(alloc::vec![b'x'; held].into_boxed_slice()));
        backend.ledger.push(call).ok().unwrap();
        let mut call = reply_tests::call(b"t");
        call.builtin = true;
        backend.ledger.push(call).ok().unwrap();
        if accepted {
            accepted_record(backend, record);
        } else {
            let detail = rejected_record(backend, record);
            assert_eq!(detail.as_ref(), b"smith: program user: retained reply bytes: value 41, bound 40");
        }
    }
}

fn input_bound_diagnostics() {
    for (bound, accepted) in [(2, true), (1, false)] {
        let mut backend = active();
        backend.settings.translation.client.input = bound;
        assert!(backend.settings.translation.client.answer > 2);
        if accepted {
            accepted_record(backend, TOOL_RECORD);
        } else {
            let detail = rejected_record(backend, TOOL_RECORD);
            assert_eq!(detail.as_ref(), b"smith: program assistant: tool input bytes: value 2, bound 1");
        }
    }
}

#[expect(clippy::disallowed_macros, reason = "ordinary record fixtures, programming-model.md 10.2")]
fn id_bound_diagnostics() {
    for (length, accepted) in [(1024, true), (1025, false)] {
        let record = format!(r#"{{"type":"assistant","message":{{"id":"{}","content":[]}}}}"#, "x".repeat(length));
        if accepted {
            accepted_record(active(), record.as_bytes());
        } else {
            let detail = rejected_record(active(), record.as_bytes());
            assert_eq!(detail.as_ref(), b"smith: program assistant: message id bytes: value 1025, bound 1024");
        }
    }
}

#[expect(clippy::disallowed_macros, reason = "ordinary record fixtures, programming-model.md 10.2")]
fn builtin_text_diagnostics() {
    for text in [r#""private-payload""#, r#"[{"type":"text","text":"private-payload"}]"#] {
        let record = format!(
            r#"{{"type":"user","message":{{"content":[{{"type":"tool_result","tool_use_id":"t","content":{text}}}]}}}}"#
        );
        for (bound, accepted) in [(15, true), (14, false)] {
            let mut backend = active();
            backend.settings.line_bytes = bound;
            let mut call = reply_tests::call(b"t");
            call.builtin = true;
            backend.ledger.push(call).ok().unwrap();
            if accepted {
                accepted_record(backend, record.as_bytes());
            } else {
                let detail = rejected_record(backend, record.as_bytes());
                assert_eq!(detail.as_ref(), b"smith: program user: built-in result bytes: value 15, bound 14");
            }
        }
    }
}

fn report_backend() -> Backend {
    let mut backend = active();
    let request = backend.current.request_mut().unwrap();
    request.prompt.served = Box::new([llm::Served::Finish]);
    request.outcome.report = Some(run::outcome::TextSpec { max: 128, fields: Box::default() });
    backend
}

fn result_diagnostics() {
    for (bound, accepted) in [(2, true), (1, false)] {
        let mut backend = report_backend();
        backend.settings.translation.client.input = bound;
        assert!(backend.settings.translation.client.answer > 2);
        let record = br#"{"type":"result","structured_output":{"outcome":{}}}"#;
        if accepted {
            accepted_record(backend, record);
        } else {
            let detail = rejected_record(backend, record);
            assert_eq!(detail.as_ref(), b"smith: program result: tool input bytes: value 2, bound 1");
        }
    }
    let detail = rejected_record(report_backend(), br#"{"type":"result","structured_output":{}}"#);
    assert_eq!(detail.as_ref(), b"smith: program result: decode fields: malformed record");
    let mut backend = report_backend();
    let mut up = Queue::with_capacity(32);
    let mut below = Queue::with_capacity(64);
    backend.line(&env(0), br#"{"type":"assistant","message":{"id":"m","content":[{"type":"tool_use","id":"s","name":"StructuredOutput","input":{}}]}}"#, &mut up, &mut below);
    assert!(up.is_empty());
    let detail = rejected_record(backend, br#"{"type":"result"}"#);
    assert_eq!(detail.as_ref(), b"smith: program result: close message: incomplete structured output boundary");
}

#[expect(clippy::disallowed_macros, reason = "ordinary record fixtures, programming-model.md 10.2")]
fn framed_block_diagnostics() {
    for (index, accepted) in [(7_u32, true), (8, false)] {
        let mut backend = active();
        let mut up = Queue::with_capacity(32);
        let mut below = Queue::with_capacity(64);
        backend.line(
            &env(0),
            br#"{"type":"stream_event","event":{"type":"message_start","message":{"id":"m"}}}"#,
            &mut up,
            &mut below,
        );
        let record = format!(r#"{{"type":"stream_event","event":{{"type":"content_block_start","index":{index}}}}}"#);
        if accepted {
            accepted_record(backend, record.as_bytes());
        } else {
            let detail = rejected_record(backend, record.as_bytes());
            assert_eq!(detail.as_ref(), b"smith: program stream_event: completion blocks: value 9, bound 8");
        }
    }
}
