#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "ordinary Rust deterministic harness, programming-model.md 10.2"
)]
use super::*;
use crate::backend::fixtures::COMPLETION;
use fixtures::{env, observed as active, request};
use protocol::{Measure, Observation};
use smith_events::{Block, Role};

#[test]
fn a_complete_measures_its_user_messages() {
    let mut backend = active(true);
    backend.first_prompt_measure(Time::ZERO);
    backend.flush_prompt_measure(Time::ZERO);
    let Some(Measure::Prompt { owner, prompt, .. }) = backend.pop_measure() else { panic!("prompt") };
    assert_eq!(owner, COMPLETION);
    assert_eq!(prompt.system.as_deref(), Some(b"system".as_slice()));
    assert_eq!(prompt.messages.get(0).unwrap().role, Role::User);
    assert_eq!(
        prompt.messages.get(0).unwrap().blocks.as_slice(),
        &[Block::Text { text: b"start text".as_slice().into() }]
    );
    assert!(prompt.tools.unwrap().iter().any(|name| name.as_ref() == b"Read"));
    let Some(Complete { observation, .. }) = backend.current.request_mut() else { panic!("complete") };
    *observation = Some(Observation { first: false, messages: 2 });
    backend.prompt_due = true;
    backend.prompt_measure(Time::ZERO, None);
    backend.flush_prompt_measure(Time::ZERO);
    let Some(Measure::Prompt { prompt, .. }) = backend.pop_measure() else { panic!("prompt") };
    assert!(prompt.messages.is_empty());
    assert_eq!(prompt.system, None);
    assert_eq!(prompt.tools, None);
}

#[test]
fn a_partial_text_is_a_delta() {
    let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(active(true));
    backend.line(&env(0), br#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"piece"}}}"#, &mut up, &mut below);
    let Some(Measure::Prompt { .. }) = backend.pop_measure() else { panic!("prompt first") };
    let Some(Measure::Delta { owner, block, text, .. }) = backend.pop_measure() else { panic!("delta") };
    assert_eq!(owner, COMPLETION);
    assert_eq!(block, 0);
    assert_eq!(text.as_ref(), b"piece");
}

const MESSAGE_START: &[u8] = br#"{"type":"stream_event","event":{"type":"message_start","message":{"id":"a"}}}"#;

#[test]
fn partial_text_and_input_are_selected_independently() {
    for (text, input) in [(false, false), (true, false), (false, true), (true, true)] {
        let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(active(false));
        backend.current.request_mut().unwrap().deltas = protocol::Deltas { text, input };
        let now = env(0);
        for line in [
            MESSAGE_START,
            br#"{"type":"stream_event","event":{"type":"content_block_start","index":0,"content_block":{"type":"thinking"}}}"#,
            br#"{"type":"stream_event","event":{"type":"content_block_start","index":1,"content_block":{"type":"text","text":""}}}"#,
        ] {
            backend.line(&now, line, &mut up, &mut below);
            assert!(backend.pop_measure().is_none());
            assert!(up.is_empty());
        }
        backend.line(&now, br#"{"type":"stream_event","event":{"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"piece!"}}}"#, &mut up, &mut below);
        if text {
            let Some(Measure::Delta { owner, block: 1, text, .. }) = backend.pop_measure() else {
                panic!("text delta")
            };
            assert_eq!(owner, COMPLETION);
            assert_eq!(text.as_ref(), b"piece!");
        }
        assert!(backend.pop_measure().is_none());
        backend.line(&now, br#"{"type":"stream_event","event":{"type":"content_block_start","index":2,"content_block":{"type":"tool_use","id":"toolu_1","name":"mcp__smith__deliver","input":{}}}}"#, &mut up, &mut below);
        if input {
            let Some(Measure::Call { at, owner, index: 2, id, name }) = backend.pop_measure() else {
                panic!("call start")
            };
            assert_eq!(at, now.now);
            assert_eq!(owner, COMPLETION);
            assert_eq!(id.as_ref(), b"toolu_1");
            assert_eq!(name.as_ref(), b"deliver");
        }
        assert!(backend.pop_measure().is_none());
        for partial_json in ["{\"title\":\"caf", "é\"}"] {
            let line = serde_json::json!({"type":"stream_event","event":{
                "type":"content_block_delta","index":2_u32,"delta":{"type":"input_json_delta","partial_json":partial_json}
            }});
            backend.line(&now, &serde_json::to_vec(&line).unwrap(), &mut up, &mut below);
            if input {
                let Some(Measure::Arguments { at, owner, index: 2, bytes }) = backend.pop_measure() else {
                    panic!("call input")
                };
                assert_eq!(at, now.now);
                assert_eq!(owner, COMPLETION);
                assert_eq!(bytes.as_ref(), partial_json.as_bytes());
            }
            assert!(backend.pop_measure().is_none());
            assert!(up.is_empty());
        }
    }
}

#[test]
fn partial_input_obeys_the_stream_bounds() {
    for (index, fragment, refused) in [
        (7_u32, "{}", None),
        (7, "{ }", Some(b"smith: program stream_event: partial text bytes: value 3, bound 2".as_slice())),
        (8, "{}", Some(b"smith: program stream_event: completion blocks: value 9, bound 8".as_slice())),
    ] {
        let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(active(false));
        backend.current.request_mut().unwrap().deltas.input = true;
        backend.settings.translation.client.answer = 2;
        let now = env(0);
        let start = serde_json::json!({"type":"stream_event","event":{
            "type":"content_block_start","index":7_u32,"content_block":{"type":"tool_use","id":"t","name":"Read"}
        }});
        backend.line(&now, MESSAGE_START, &mut up, &mut below);
        backend.line(&now, &serde_json::to_vec(&start).unwrap(), &mut up, &mut below);
        let Some(Measure::Call { index: 7, .. }) = backend.pop_measure() else { panic!("start at block bound") };
        let delta = serde_json::json!({"type":"stream_event","event":{
            "type":"content_block_delta","index":index,"delta":{"type":"input_json_delta","partial_json":fragment}
        }});
        backend.line(&now, &serde_json::to_vec(&delta).unwrap(), &mut up, &mut below);
        if let Some(refused) = refused {
            let Some(ToDomain::Failed { detail, .. }) = up.pop() else { panic!("refusal at the stream bound") };
            assert_eq!(detail.as_ref(), refused);
            let Some(Measure::Terminal { .. }) = backend.pop_measure() else {
                panic!("terminal without the oversized delta")
            };
        } else {
            let Some(Measure::Arguments { index: 7, bytes, .. }) = backend.pop_measure() else {
                panic!("delta at bounds")
            };
            assert_eq!(bytes.as_ref(), fragment.as_bytes());
        }
        assert!(backend.pop_measure().is_none());
        assert!(up.is_empty());
    }
}

#[test]
fn fake_claude_names_the_call_before_input_and_completion() {
    let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(active(true));
    backend.current.request_mut().unwrap().deltas.input = true;
    let assistant = serde_json::from_slice(
        br#"{"type":"assistant","message":{"id":"a","model":"fake","content":[
        {"type":"tool_use","id":"t","name":"Read","input":{"file_path":"note.txt"}}
    ],"usage":{"input_tokens":10,"output_tokens":5}},"parent_tool_use_id":null}"#,
    )
    .unwrap();
    let records = smith_fake_claude::assistant_records(assistant, None, true);
    let mut measures = alloc::vec::Vec::new();
    for (index, record) in records.iter().enumerate() {
        backend.line(&env(0), &serde_json::to_vec(record).unwrap(), &mut up, &mut below);
        while let Some(measure) = backend.pop_measure() {
            measures.push((index, measure));
        }
    }
    let [
        (_, Measure::Prompt { .. }),
        (start, Measure::Call { index: 0, id, name, .. }),
        (input, Measure::Arguments { index: 0, bytes, .. }),
        (done, Measure::Completion { completion, .. }),
        (_, Measure::Terminal { .. }),
    ] = measures.as_slice()
    else {
        panic!("expected prompt, call, arguments, completion and terminal: {measures:?}");
    };
    let assistant = records.iter().position(|record| record["type"] == "assistant").unwrap();
    assert!(start < input && *input < assistant && assistant < *done);
    assert_eq!(records[*start]["event"]["type"], "content_block_start");
    assert_eq!(records[*input]["event"]["type"], "content_block_delta");
    assert_eq!(id.as_ref(), b"t");
    assert_eq!(name.as_ref(), b"Read");
    assert_eq!(bytes.as_ref(), br#"{"file_path":"note.txt"}"#);
    assert_eq!(
        completion.blocks.as_slice(),
        &[Block::Call { call: id.clone(), tool: name.clone(), input: bytes.clone() }]
    );
    let Some(ToDomain::Completed { owner, .. }) = up.pop() else { panic!("completion") };
    assert_eq!(owner, COMPLETION);
}

#[test]
fn an_api_retry_is_a_retry_measure() {
    let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(active(true));
    backend.line(
        &env(0),
        br#"{"type":"system","subtype":"api_retry","error_status":503,"retry_delay_ms":250}"#,
        &mut up,
        &mut below,
    );
    let Some(Measure::Prompt { .. }) = backend.pop_measure() else { panic!("prompt first") };
    let Some(Measure::Retried { owner, status, retry_ms, .. }) = backend.pop_measure() else { panic!("retry") };
    assert_eq!(owner, COMPLETION);
    assert_eq!(status, Some(503));
    assert_eq!(retry_ms, Some(250));
    assert!(up.is_empty());
}

#[test]
fn no_measure_without_an_observation() {
    let mut backend = active(false);
    backend.first_prompt_measure(Time::ZERO);
    backend.prompt_measure(Time::ZERO, Some(b"not captured"));
    assert!(backend.pop_measure().is_none());
    let mut up = Queue::with_capacity(32);
    let mut below = Queue::with_capacity(64);
    backend.line(&env(0), br#"{"type":"assistant","message":{"id":"one","content":[{"type":"tool_use","id":"f","name":"mcp__smith__finish","input":{}}]}}"#, &mut up, &mut below);
    let Some(Measure::Terminal { .. }) = backend.pop_measure() else {
        panic!("terminal with absent transport observations")
    };
    assert!(backend.pop_measure().is_none());
}

#[test]
fn a_shared_stdout_read_waits_for_the_next_owner() {
    let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(active(true));
    let bytes = br#"{"type":"assistant","message":{"id":"one","content":[{"type":"tool_use","id":"f","name":"mcp__smith__finish","input":{}}]}}
{"type":"system","subtype":"api_retry","error_status":503}
"#;
    for byte in bytes {
        backend.intake.push(*byte).unwrap();
    }
    backend.consume_stdout(&env(0), &mut up, &mut below);
    assert!(backend.current.owner().is_some());
    let Some(Measure::Prompt { .. }) = backend.pop_measure() else { panic!("prompt first") };
    backend.consume_stdout(&env(0), &mut up, &mut below);
    assert!(backend.current.owner().is_none());
    let Some(Measure::Completion { .. }) = backend.pop_measure() else { panic!("completion") };
    let Some(Measure::Terminal { .. }) = backend.pop_measure() else { panic!("terminal") };
    backend.consume_stdout(&env(0), &mut up, &mut below);
    assert!(backend.pop_measure().is_none());
    fixtures::claim_completion(Token::new(81), &mut backend);
    backend.consume_stdout(&env(0), &mut up, &mut below);
    let Some(Measure::Retried { owner, .. }) = backend.pop_measure() else { panic!("retry") };
    assert_eq!(owner, Token::new(81));
}

#[test]
fn a_continuation_is_measured_as_user_text() {
    let mut backend = active(true);
    backend.turns.result = true;
    let mut next = request(&backend);
    let FromDomain::Complete { observation, .. } = &mut next else { panic!("complete") };
    *observation = Some(Observation { first: false, messages: 2 });
    let mut up = Queue::with_capacity(32);
    let mut below = Queue::with_capacity(64);
    backend.resume(&env(0), Complete::from_request(next), &mut up, &mut below);
    backend.flush_prompt_measure(Time::ZERO);
    let Some(Measure::Prompt { prompt, .. }) = backend.pop_measure() else { panic!("prompt") };
    assert_eq!(
        prompt.messages.get(0).unwrap().blocks.as_slice(),
        &[Block::Text { text: b"Continue with the tool results.".as_slice().into() }]
    );
}

#[test]
fn a_wind_down_measures_the_encoded_user_text() {
    let mut backend = active(true);
    let mut next = request(&backend);
    let FromDomain::Complete { prompt, observation, .. } = &mut next else { panic!("complete") };
    *observation = Some(Observation { first: false, messages: 2 });
    prompt.choice = llm::ToolChoice::Only(Box::new([llm::Served::Finish]));
    prompt.messages = Box::new([llm::Message {
        role: llm::Role::User,
        content: Box::new([llm::Block::Text { text: b"finish \"now\"\n".as_slice().into(), replay: None }]),
    }]);
    let mut up = Queue::with_capacity(32);
    let mut below = Queue::with_capacity(64);
    backend.resume(&env(0), Complete::from_request(next), &mut up, &mut below);
    backend.line(
        &env(0),
        br#"{"type":"control_response","response":{"subtype":"success","request_id":"smith-1"}}"#,
        &mut up,
        &mut below,
    );
    backend.line(&env(0), br#"{"type":"result","subtype":"error_during_execution","is_error":true,"terminal_reason":"aborted_streaming"}"#, &mut up, &mut below);
    backend.flush_prompt_measure(Time::ZERO);
    let Some(Measure::Prompt { prompt, .. }) = backend.pop_measure() else { panic!("prompt") };
    let sent: serde_json::Value = serde_json::from_slice(backend.outgoing.as_ref().unwrap()).unwrap();
    let Block::Text { text } = prompt.messages.get(0).unwrap().blocks.get(0).unwrap() else { panic!("text") };
    assert_eq!(text.as_ref(), sent["message"]["content"].as_str().unwrap().as_bytes());
    assert_eq!(text.as_ref(), b"(The agent paused your last turn to send the finishing note.)\nfinish \"now\"\n\n");
}

#[test]
fn an_empty_prompt_defers_until_its_release() {
    let mut backend = active(true);
    backend.prompt_measure(env(1).now, None);
    assert!(backend.pop_measure().is_none());
    backend.prompt_measure(env(2).now, Some(b"later text"));
    backend.flush_prompt_measure(env(3).now);
    let Some(Measure::Prompt { at, prompt, .. }) = backend.pop_measure() else { panic!("prompt") };
    assert_eq!(at, env(3).now);
    assert_eq!(
        prompt.messages.get(0).unwrap().blocks.as_slice(),
        &[Block::Text { text: b"later text".as_slice().into() }]
    );
    assert!(backend.pop_measure().is_none());
}

#[test]
fn the_first_prompt_prices_every_program_tool() {
    let mut backend = active(true);
    let Some(Complete { prompt, .. }) = backend.current.request_mut() else { panic!("request") };
    prompt.tools = smith_domain::tools::Grants { inspect: true, modify: true, shell: true };
    backend.first_prompt_measure(Time::ZERO);
    assert_eq!(backend.measures.room(), measures::capacity(&backend.settings).unwrap());
    backend.flush_prompt_measure(Time::ZERO);
    assert_eq!(backend.measures.room(), measures::capacity(&backend.settings).unwrap() - 1);
    let Some(Measure::Prompt { prompt, .. }) = backend.pop_measure() else { panic!("prompt") };
    let tools = prompt.tools.unwrap();
    assert_eq!(tools.len(), 8);
    for name in [b"Read".as_slice(), b"Glob", b"Grep", b"Write", b"Edit", b"Bash", b"remove", b"permission_prompt"] {
        assert!(tools.iter().any(|tool| tool.as_ref() == name));
    }
}

fn delta(backend: &mut Backend, text: &[u8]) {
    let bytes = serde_json::to_vec(&serde_json::json!({"type":"stream_event","event":{
        "type":"content_block_delta","index":0_u32,"delta":{"type":"text_delta","text":core::str::from_utf8(text).unwrap()}
    }}))
    .unwrap();
    backend.line(&env(0), &bytes, &mut Queue::with_capacity(32), &mut Queue::with_capacity(64));
}

fn delta_text(backend: &mut Backend) -> alloc::vec::Vec<u8> {
    let mut text = alloc::vec::Vec::new();
    while let Some(measure) = backend.pop_measure() {
        if let Measure::Delta { text: piece, .. } = measure {
            text.extend_from_slice(&piece);
        }
    }
    text
}

#[test]
fn private_text_is_redacted_across_delta_boundaries() {
    for width in [1, 3, 64] {
        let mut backend = active(true);
        let secret = mcp::secret_text(backend.names.mcp.expose().try_into().unwrap());
        let mut text = alloc::vec::Vec::new();
        if width == 3 {
            delta(&mut backend, &secret[..3]);
            text.extend(delta_text(&mut backend));
            delta(&mut backend, &secret[3..]);
        } else {
            for piece in secret.chunks(width) {
                delta(&mut backend, piece);
                text.extend(delta_text(&mut backend));
            }
        }
        backend.line(
            &env(0),
            br#"{"type":"stream_event","event":{"type":"content_block_stop","index":0}}"#,
            &mut Queue::with_capacity(32),
            &mut Queue::with_capacity(64),
        );
        text.extend(delta_text(&mut backend));
        assert_eq!(text.len(), secret.len());
        assert!(skein_lib::bytes::find(&text, &secret).is_none());
        assert!(text.iter().all(|byte| *byte == b'*'));
    }
}

#[test]
fn ordinary_delta_text_passes_without_delay() {
    let mut backend = active(true);
    delta(&mut backend, b"ordinary words!");
    assert_eq!(delta_text(&mut backend), b"ordinary words!");
    let secret = mcp::secret_text(backend.names.mcp.expose().try_into().unwrap());
    delta(&mut backend, &secret[..3]);
    assert_eq!(delta_text(&mut backend).len(), 0);
    delta(&mut backend, b"!");
    assert_eq!(delta_text(&mut backend), [secret[..3].as_ref(), b"!"].concat());
}

#[test]
fn private_carries_flush_at_every_terminal_boundary() {
    for boundary in 0_u32..5 {
        let mut backend = active(true);
        let secret = mcp::secret_text(backend.names.mcp.expose().try_into().unwrap());
        delta(&mut backend, &secret[..10]);
        assert_eq!(delta_text(&mut backend).len(), 0);
        let mut up = Queue::with_capacity(32);
        let mut below = Queue::with_capacity(64);
        match boundary {
            0 => backend.line(
                &env(1),
                br#"{"type":"stream_event","event":{"type":"message_stop"}}"#,
                &mut up,
                &mut below,
            ),
            1 => backend.line(
                &env(1),
                br#"{"type":"system","subtype":"api_retry","error_status":503}"#,
                &mut up,
                &mut below,
            ),
            2 => backend.close(&env(1), &mut up, &mut below),
            3 => backend.fail(&env(1), llm::Failure::Invalid, b"failure", &mut up, &mut below),
            4 => backend.stop(&env(1), true, true, &mut up, &mut below),
            _ => unreachable!(),
        }
        assert_eq!(delta_text(&mut backend), b"**********", "boundary {boundary}");
    }
}

#[test]
fn a_retry_discards_the_unfinished_message() {
    let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(active(true));
    for line in [
        br#"{"type":"stream_event","event":{"type":"message_start","message":{"id":"a"}}}"#.as_slice(),
        br#"{"type":"stream_event","event":{"type":"content_block_start","index":7}}"#,
        br#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"discarded"}}}"#,
        br#"{"type":"system","subtype":"api_retry","error_status":503}"#,
        br#"{"type":"stream_event","event":{"type":"message_start","message":{"id":"b"}}}"#,
        br#"{"type":"stream_event","event":{"type":"content_block_start","index":0}}"#,
        br#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"second"}}}"#,
        br#"{"type":"assistant","message":{"id":"b","content":[{"type":"text","text":"second"}]}}"#,
        br#"{"type":"stream_event","event":{"type":"content_block_stop","index":0}}"#,
        br#"{"type":"stream_event","event":{"type":"message_stop"}}"#,
        br#"{"type":"result","is_error":false}"#,
    ] {
        backend.line(&env(0), line, &mut up, &mut below);
        while backend.pop_measure().is_some() {}
        backend.progress(&env(0), &mut up, &mut below);
    }
    let mut completions = 0_u32;
    while let Some(event) = up.pop() {
        match event {
            ToDomain::Completed { completion, .. } => {
                completions += 1;
                let llm::Said::Text { text, .. } = &completion.content[0] else { panic!("text") };
                assert_eq!(text.as_ref(), b"second");
            }
            ToDomain::Text { .. } => {}
            event @ (ToDomain::BuiltinResult { .. }
            | ToDomain::ProgramBackgroundEnded { .. }
            | ToDomain::ReadVersion { .. }
            | ToDomain::Usage { .. }
            | ToDomain::Failed { .. }
            | ToDomain::Cancelled { .. }) => {
                panic!("unexpected {event:?}");
            }
        }
    }
    assert_eq!(completions, 1);
    assert_eq!(backend.startup.phase(), State::Running);
}

#[test]
fn held_call_user_text_is_captured() {
    for with_text in [false, true] {
        let mut below = Queue::with_capacity(64);
        let mut backend = active(true);
        let mut held = reply_tests::call(b"held");
        held.name = b"foo".as_slice().into();
        assert!(backend.ledger.push(held).is_ok());
        fixtures::connect_server(&mut backend);
        let server = backend.startup.server_mut().expect("server");
        server.from_io(
            env(0).now,
            io::Event::Stream {
                owner: Token::new(101),
                up: skein_lib::stream::Up::Bytes(
                    br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"foo","arguments":{}}}
"#
                    .as_slice()
                    .into(),
                ),
            },
            &mut backend.server_up,
            &mut below,
        );
        let call = backend.server_up.pop().expect("MCP call");
        backend.calls.push(call).expect("held call room");
        backend.match_calls(&mut below);
        let mut next = request(&backend);
        let FromDomain::Complete { prompt, observation, .. } = &mut next else { panic!("complete") };
        *observation = Some(Observation { first: false, messages: 2 });
        let mut content = alloc::vec::Vec::new();
        content.push(reply_tests::result(b"held"));
        if with_text {
            content.push(llm::Block::Text { text: b"new user text".as_slice().into(), replay: None });
        }
        prompt.messages = Box::new([llm::Message { role: llm::Role::User, content: content.into_boxed_slice() }]);
        backend.resume(&env(0), Complete::from_request(next), &mut Queue::with_capacity(32), &mut below);
        let reply = fixtures::server_reply(&mut backend, &mut below);
        let received = reply["result"]["content"][0]["text"].as_str().expect("received reply text");
        assert_eq!(received, if with_text { "done\nnew user text" } else { "done" });
        backend.flush_prompt_measure(Time::ZERO);
        let Some(Measure::Prompt { prompt, .. }) = backend.pop_measure() else { panic!("prompt") };
        if with_text {
            assert_eq!(
                prompt.messages.get(0).unwrap().blocks.as_slice(),
                &[Block::Text { text: b"done\nnew user text".as_slice().into() }]
            );
        } else {
            assert!(prompt.messages.is_empty());
        }
    }
}

#[test]
fn a_results_only_complete_offers_one_prompt() {
    let mut backend = active(true);
    backend.turns.closed = 1;
    backend.turns.assistant_events = 1;
    assert!(backend.ledger.push(reply_tests::call(b"held")).is_ok());
    let mut next = request(&backend);
    let FromDomain::Complete { prompt, observation, .. } = &mut next else { panic!("complete") };
    *observation = Some(Observation { first: false, messages: 2 });
    prompt.messages =
        Box::new([llm::Message { role: llm::Role::User, content: Box::new([reply_tests::result(b"held")]) }]);
    let mut up = Queue::with_capacity(32);
    let mut below = Queue::with_capacity(64);
    backend.resume(&env(0), Complete::from_request(next), &mut up, &mut below);
    backend.line(
        &env(1),
        br#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"held","content":"done"}]}}"#,
        &mut up,
        &mut below,
    );
    assert!(backend.pop_measure().is_none());
    backend.line(&env(2), br#"{"type":"result","is_error":false}"#, &mut up, &mut below);
    backend.line(
        &env(3),
        br#"{"type":"stream_event","event":{"type":"message_start","message":{"id":"next"}}}"#,
        &mut up,
        &mut below,
    );
    let Some(Measure::Prompt { at, prompt, .. }) = backend.pop_measure() else { panic!("prompt") };
    assert_eq!(at, env(3).now);
    assert_eq!(
        prompt.messages.get(0).unwrap().blocks.as_slice(),
        &[Block::Text { text: b"Continue with the tool results.".as_slice().into() }]
    );
    backend.prompt_measure(env(4).now, Some(b"a second offer"));
    backend.flush_prompt_measure(env(4).now);
    assert!(backend.pop_measure().is_none());
    assert_eq!(backend.startup.phase(), State::Running);
}
