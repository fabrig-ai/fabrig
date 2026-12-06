#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "ordinary Rust step harness, programming-model.md 10.2"
)]
#![expect(clippy::match_like_matches_macro, reason = "the no_std test harness uses explicit record filters")]
use super::*;
use crate::backend::fixtures::COMPLETION;
use alloc::format;
use fixtures::window as active;
use fixtures::{connect_server, env, request, server_reply};
use serde_json::json;

fn feed(backend: &mut Backend, value: serde_json::Value, up: &mut Queue<ToDomain>, below: &mut Queue<Below>) {
    backend.line(&env(0), &serde_json::to_vec(&value).expect("fixture JSON"), up, below);
}
#[test]
fn usage_events_validate_labels_and_statuses() {
    for (info, expected) in [
        (json!({"status":"allowed"}), None),
        (json!({"status":"allowed", "rateLimitType":""}), None),
        (json!({"status":"allowed", "rateLimitType":"a".repeat(33)}), None),
        (json!({"status":"allowed", "rateLimitType":"bad\u{7f}"}), None),
        (json!({"status":"allowed", "rateLimitType":"bad\n"}), None),
        (json!({"status":"allowed", "rateLimitType":"é"}), None),
        (json!({"status":"other", "rateLimitType":"five_hour"}), None),
        (json!({"rateLimitType":"five_hour"}), None),
        (
            json!({"status":"allowed", "rateLimitType":"five_hour"}),
            Some((Some(18_000), smith_domain::UsageState::Open)),
        ),
        (
            json!({"status":"allowed_warning", "rateLimitType":"seven_day_opus"}),
            Some((Some(604_800), smith_domain::UsageState::Warned)),
        ),
        (json!({"status":"allowed", "rateLimitType":" ~".repeat(16)}), Some((None, smith_domain::UsageState::Open))),
    ] {
        let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(active());
        // Equal observations are each forwarded, not coalesced in the backend.
        for _ in 0_u8..2_u8 {
            feed(&mut backend, json!({"type":"rate_limit_event", "rate_limit_info":info}), &mut up, &mut below);
            match expected {
                Some((seconds, state)) => {
                    let Some(ToDomain::Usage { owner, window }) = up.pop() else { panic!("usage for {info}") };
                    assert_eq!(owner, COMPLETION);
                    assert_eq!(window.label.as_ref(), info["rateLimitType"].as_str().expect("label").as_bytes());
                    assert_eq!(window.length, seconds.map(Duration::from_secs));
                    assert_eq!(window.state, state);
                }
                None => assert!(up.is_empty(), "invalid window: {info}"),
            }
        }
    }
}

#[test]
fn usage_events_read_decimal_shares_and_integer_resets() {
    for (fields, used, resets) in [
        ("", None, None),
        (",\"utilization\":1.2", None, None),
        (",\"utilization\":-0.1", None, None),
        (",\"utilization\":8.1e-1", None, None),
        (",\"utilization\":\"0.81\"", None, None),
        (",\"utilization\":1", Some(10_000), None),
        (",\"utilization\":1.0", Some(10_000), None),
        (",\"utilization\":0.00005", Some(0), None),
        (",\"utilization\":0.123456", Some(1234), None),
        (",\"utilization\":1.00001", None, None),
        (",\"resetsAt\":-1", None, None),
        (",\"resetsAt\":1.0", None, None),
        (",\"resetsAt\":1e2", None, None),
        (",\"resetsAt\":\"123\"", None, None),
        (",\"resetsAt\":0", None, Some(0)),
        (",\"resetsAt\":1781845200", None, Some(1_781_845_200)),
    ] {
        let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(active());
        let record = format!(
            "{{\"type\":\"rate_limit_event\",\"rate_limit_info\":{{\"status\":\"allowed\",\"rateLimitType\":\"five_hour\"{fields}}}}}"
        );
        backend.line(&env(0), record.as_bytes(), &mut up, &mut below);
        let Some(ToDomain::Usage { owner, window }) = up.pop() else { panic!("usage for {fields}") };
        assert_eq!(owner, COMPLETION);
        assert_eq!((window.used, window.resets), (used, resets), "{fields}");
        assert!(up.is_empty(), "an allowed notice does not end the call");
    }
}

fn text() -> serde_json::Value {
    json!({"type":"assistant","message":{"id":"text","content":[{"type":"text","text":"thinking"}]}})
}
fn tool(id: &str, input: serde_json::Value) -> serde_json::Value {
    json!({"type":"assistant","message":{"id":id,"content":[{"type":"tool_use","id":id,"name":"mcp__smith__foo","input":input}]}})
}
#[test]
fn a_nudge_after_stdin_closes_fails_with_the_exit() {
    let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(active());
    backend.from_io(
        &env(0),
        BelowEvent::Io(io::Event::Exited { owner: backend.token(Owner::Program), exit: kernel::Exit::Code(7) }),
        &mut up,
        &mut below,
    );
    backend.from_io(&env(0), BelowEvent::Io(io::Event::Closed { owner: Token::new(31) }), &mut up, &mut below);
    feed(&mut backend, text(), &mut up, &mut below);
    feed(&mut backend, json!({"type":"result","is_error":false}), &mut up, &mut below);
    let Some(ToDomain::Text { .. }) = up.pop() else { panic!("text event") };
    let Some(ToDomain::Completed { .. }) = up.pop() else { panic!("completion event") };
    let mut next = request(&backend);
    let FromDomain::Complete { prompt, .. } = &mut next else { panic!("completion") };
    prompt.messages = Box::new([llm::Message {
        role: llm::Role::User,
        content: Box::new([llm::Block::Text { text: b"continue".as_slice().into(), replay: None }]),
    }]);
    backend.resume(&env(0), Complete::from_request(next), &mut up, &mut below);
    let Some(ToDomain::Failed { failure, .. }) = up.pop() else { panic!("exit terminal") };
    assert_eq!(failure, llm::Failure::Program { exit: Some(7) });
}
#[test]
fn assistant_text_redacts_private_values_before_completion() {
    let mut backend = active();
    let secret = mcp::secret_text(backend.names.mcp.expose().try_into().expect("entropy"));
    let path = backend.run_path(b"mcp.json");
    let input = skein_lib::bytes::concat(&[b"program error ", &path, b" ", &secret, b" end"]);
    let mut value = text();
    value["message"]["content"][0]["text"] = json!(core::str::from_utf8(&input).expect("fixture text"));
    let mut up = Queue::with_capacity(32);
    let mut below = Queue::with_capacity(64);
    feed(&mut backend, value, &mut up, &mut below);
    feed(&mut backend, json!({"type":"result","is_error":false}), &mut up, &mut below);
    let Some(ToDomain::Text { bytes, .. }) = up.pop() else { panic!("text count") };
    assert_eq!(usize::try_from(bytes).expect("count"), input.len());
    let Some(ToDomain::Completed { completion, .. }) = up.pop() else { panic!("completion") };
    let llm::Said::Text { text, .. } = &completion.content[0] else { panic!("text") };
    assert!(skein_lib::bytes::find(text, &secret).is_none());
    assert!(skein_lib::bytes::find(text, &path).is_none());
    assert!(skein_lib::bytes::find(text, &backend.names.run).is_none());
    assert!(text.ends_with(b" end"));
}
#[test]
fn an_open_call_matches_before_the_closed_name_fallback() {
    let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(active());
    feed(&mut backend, tool("a", json!({"value":"A"})), &mut up, &mut below);
    feed(
        &mut backend,
        json!({"type":"stream_event","event":{"type":"message_start","message":{"id":"b"}}}),
        &mut up,
        &mut below,
    );
    feed(&mut backend, tool("b", json!({"value":"B"})), &mut up, &mut below);
    let index = calls::find(&backend.ledger, b"foo", br#"{"value":"B"}"#, 32, 256).expect("open match");
    assert_eq!(backend.ledger.get(index).expect("call").id.as_ref(), b"b");
}
#[test]
fn cancelling_an_unjudged_finish_never_accepts_it() {
    let mut backend = active();
    backend
        .ledger
        .push(calls::Call {
            id: b"finish".as_slice().into(),
            name: b"finish".as_slice().into(),
            input: b"{}".as_slice().into(),
            rpc: None,
            answer: None,
            background_input: None,
            background: None,
            answered: false,
            prompted: false,
            eligible: true,
            message: 1,
            builtin: false,
            owner: None,
        })
        .ok()
        .expect("ledger room");
    let mut up = Queue::with_capacity(32);
    let mut below = Queue::with_capacity(64);
    backend.from_domain(&env(0), FromDomain::Cancel { owner: COMPLETION }, &mut up, &mut below);
    assert!(backend.ledger.get(0).expect("finish").answer.is_none(), "the program cancels its held call");
}
#[test]
fn a_delivered_assistant_is_not_charged_again_at_result() {
    let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(active());
    feed(&mut backend, tool("a", json!({})), &mut up, &mut below);
    let Some(ToDomain::Completed { .. }) = up.pop() else { panic!("completion event") };
    backend.from_domain(&env(0), request(&backend), &mut up, &mut below);
    feed(&mut backend, json!({"type":"result","is_error":false}), &mut up, &mut below);
    assert!(up.is_empty(), "result has no second API message");
    assert_eq!(backend.current.owner(), Some(COMPLETION));
    assert!(backend.outgoing.is_some(), "pending Complete resumes the ended program turn");
}
#[test]
fn a_silent_completion_obeys_its_head_deadline() {
    let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(active());
    backend.from_domain(&env(0), request(&backend), &mut up, &mut below);
    backend.fire(&env(1), &mut up, &mut below);
    let Some(ToDomain::Failed { failure, .. }) = up.pop() else { panic!("head deadline") };
    assert_eq!(failure, llm::Failure::TimedOut { phase: llm::CompletionPhase::Head });
}
#[test]
fn an_incomplete_message_obeys_its_idle_deadline() {
    let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(active());
    backend.from_domain(&env(0), request(&backend), &mut up, &mut below);
    feed(
        &mut backend,
        json!({"type":"stream_event","event":{"type":"message_start","message":{"id":"b"}}}),
        &mut up,
        &mut below,
    );
    backend.fire(&env(1), &mut up, &mut below);
    let Some(ToDomain::Failed { failure, .. }) = up.pop() else { panic!("idle deadline") };
    assert_eq!(failure, llm::Failure::TimedOut { phase: llm::CompletionPhase::Idle });
}
#[test]
fn a_text_message_without_result_obeys_its_idle_deadline() {
    let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(active());
    backend.from_domain(&env(0), request(&backend), &mut up, &mut below);
    feed(&mut backend, text(), &mut up, &mut below);
    backend.fire(&env(1), &mut up, &mut below);
    let Some(ToDomain::Failed { failure, .. }) = up.pop() else { panic!("idle terminal") };
    assert_eq!(failure, llm::Failure::TimedOut { phase: llm::CompletionPhase::Idle });
}

#[test]
fn an_unmatched_call_after_text_closes_is_rejected_immediately() {
    let mut backend = active();
    connect_server(&mut backend);
    let mut up = Queue::with_capacity(32);
    let mut below = Queue::with_capacity(64);
    feed(&mut backend, text(), &mut up, &mut below);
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
    backend.calls.push(call).expect("held room");
    backend.match_calls(&mut below);
    assert!(backend.calls.is_empty(), "closed text must not hold unmatched calls waiting for result");
    let reply = server_reply(&mut backend, &mut below);
    assert_eq!(reply["id"], json!(1_u32));
    assert_eq!(reply["result"]["isError"], true);
    assert_eq!(reply["result"]["content"][0]["text"], "smith: this call was not in the model's message");
}

#[test]
fn closed_text_expires_the_preceding_messages_calls() {
    let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(active());
    feed(&mut backend, tool("a", json!({})), &mut up, &mut below);
    feed(&mut backend, text(), &mut up, &mut below);
    assert_eq!(calls::find(&backend.ledger, b"foo", b"{}", 32, 256), None);
}

#[test]
fn an_accepted_finish_receives_its_acceptance_reply() {
    let mut backend = active();
    backend
        .ledger
        .push(calls::Call {
            id: b"finish".as_slice().into(),
            name: b"finish".as_slice().into(),
            input: b"{}".as_slice().into(),
            rpc: None,
            answer: None,
            background_input: None,
            background: None,
            answered: false,
            prompted: false,
            eligible: true,
            message: 1,
            builtin: false,
            owner: None,
        })
        .ok()
        .expect("ledger room");
    finish_verdict(&mut backend, b"finish", b"accepted", false, &mut Queue::with_capacity(64));
    backend.close(&env(0), &mut Queue::with_capacity(32), &mut Queue::with_capacity(64));
    let Some(mcp::Answer::Text(text)) = backend.ledger.get(0).expect("finish").answer.as_ref() else {
        panic!("accepted finish")
    };
    assert_eq!(text.as_ref(), b"accepted");
}

#[test]
fn a_result_before_resume_does_not_charge_another_completion() {
    let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(active());
    feed(&mut backend, tool("a", json!({})), &mut up, &mut below);
    let Some(ToDomain::Completed { .. }) = up.pop() else { panic!("completion event") };
    feed(&mut backend, json!({"type":"result","is_error":false}), &mut up, &mut below);
    backend.from_domain(&env(0), request(&backend), &mut up, &mut below);
    assert!(up.is_empty());
    assert_eq!(backend.current.owner(), Some(COMPLETION));
    assert!(backend.outgoing.is_some());
}

#[test]
fn stdout_progress_replaces_the_head_with_an_idle_deadline() {
    let mut backend = active();
    let mut next = request(&backend);
    let FromDomain::Complete { deadlines, .. } = &mut next else { panic!("completion") };
    deadlines.head = Duration::from_secs(3);
    deadlines.idle = Duration::from_secs(2);
    let mut up = Queue::with_capacity(32);
    let mut below = Queue::with_capacity(64);
    backend.resume(&env(0), Complete::from_request(next), &mut up, &mut below);
    assert_eq!(backend.next_deadline(), Some(env(3).now));
    backend.from_io(
        &env(2),
        BelowEvent::Io(io::Event::Stream {
            owner: Token::new(32),
            up: skein_lib::stream::Up::Bytes(b"{".as_slice().into()),
        }),
        &mut up,
        &mut below,
    );
    assert_eq!(backend.next_deadline(), Some(env(4).now));
    backend.fire(&env(3), &mut up, &mut below);
    assert!(up.is_empty());
    backend.fire(&env(4), &mut up, &mut below);
    let Some(ToDomain::Failed { failure, .. }) = up.pop() else { panic!("idle terminal") };
    assert_eq!(failure, llm::Failure::TimedOut { phase: llm::CompletionPhase::Idle });
}

#[test]
fn failure_never_accepts_an_unjudged_finish() {
    let mut backend = active();
    backend
        .ledger
        .push(calls::Call {
            id: b"finish".as_slice().into(),
            name: b"finish".as_slice().into(),
            input: b"{}".as_slice().into(),
            rpc: None,
            answer: None,
            background_input: None,
            background: None,
            answered: false,
            prompted: false,
            eligible: true,
            message: 1,
            builtin: false,
            owner: None,
        })
        .ok()
        .expect("ledger room");
    feed(
        &mut backend,
        json!({"type":"result","is_error":true}),
        &mut Queue::with_capacity(32),
        &mut Queue::with_capacity(64),
    );
    assert!(backend.ledger.get(0).expect("finish").answer.is_none(), "the failed turn's held call is dropped");
}

#[test]
fn an_input_grant_after_stdin_closes_fails_without_writing() {
    let mut backend = active();
    fixtures::attach_pipes(Pipes { input: None, ..backend.process.pipes() }, &mut backend);
    fixtures::exited_process(Some(7), &mut backend);
    backend.outgoing = Some(b"pending".as_slice().into());
    let mut up = Queue::with_capacity(32);
    let mut below = Queue::with_capacity(64);
    backend.from_io(
        &env(0),
        BelowEvent::Io(io::Event::Output {
            owner: Token::new(31),
            up: skein_lib::stream::OutputUp::Settled {
                right: Token::new(1),
                outcome: skein_lib::stream::OutputOutcome::Granted,
            },
        }),
        &mut up,
        &mut below,
    );
    let Some(ToDomain::Failed { failure, .. }) = up.pop() else { panic!("program terminal") };
    assert_eq!(failure, llm::Failure::Program { exit: Some(7) });
    assert!(!below.iter().any(|request| {
        if let Below::Io(io::Request::Output { down: skein_lib::stream::OutputDown::Send { .. }, .. }) = request {
            true
        } else {
            false
        }
    }));
}

#[test]
fn accepting_one_finish_does_not_accept_an_unjudged_finish() {
    let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(active());
    feed(
        &mut backend,
        json!({"type":"assistant","message":{"id":"two-finishes","content":[
            {"type":"tool_use","id":"first","name":"mcp__smith__finish","input":{}},
            {"type":"tool_use","id":"second","name":"mcp__smith__finish","input":{}}
        ]}}),
        &mut up,
        &mut below,
    );
    let Some(ToDomain::Completed { completion, .. }) = up.pop() else { panic!("one API completion") };
    assert_eq!(completion.content.len(), 2);
    // The first call alone carries an accepted per-call verdict. Closing an
    // accepted run must not extend that verdict to its unjudged neighbour.
    finish_verdict(&mut backend, b"first", b"accepted", false, &mut below);
    backend.close(&env(0), &mut up, &mut below);
    let Some(mcp::Answer::Text(text)) = backend.ledger.get(0).expect("first finish").answer.as_ref() else {
        panic!("accepted verdict")
    };
    assert_eq!(text.as_ref(), b"accepted");
    assert!(backend.ledger.get(1).expect("second finish").answer.is_none(), "unjudged call is dropped");
}

#[test]
fn bytes_after_init_in_the_same_read_start_the_idle_deadline() {
    let mut backend = active();
    fixtures::preparing(&mut backend);
    let Some(Complete { deadlines, .. }) = backend.current.request_mut() else { panic!("completion") };
    deadlines.head = Duration::from_secs(30);
    deadlines.idle = Duration::from_secs(2);
    deadlines.whole = env(60).now;
    let mut up = Queue::with_capacity(32);
    let mut below = Queue::with_capacity(64);
    let bytes = br#"{"type":"system","subtype":"init","mcp_servers":[{"name":"smith","status":"connected"}],"tools":["mcp__smith__permission_prompt"]}
{"#;
    backend.from_io(
        &env(0),
        BelowEvent::Io(io::Event::Stream {
            owner: Token::new(32),
            up: skein_lib::stream::Up::Bytes(bytes.as_slice().into()),
        }),
        &mut up,
        &mut below,
    );
    assert_eq!(backend.next_deadline(), Some(env(2).now));
    backend.fire(&env(1), &mut up, &mut below);
    assert!(up.is_empty());
    backend.fire(&env(2), &mut up, &mut below);
    let Some(ToDomain::Failed { failure, .. }) = up.pop() else { panic!("idle failure") };
    assert_eq!(failure, llm::Failure::TimedOut { phase: llm::CompletionPhase::Idle });
}

fn finish_verdict(backend: &mut Backend, id: &[u8], text: &[u8], error: bool, below: &mut Queue<Below>) {
    use smith_domain::session::llm as session;
    backend.settled(
        &[session::Message {
            role: session::Role::User,
            content: Box::new([session::Block::ToolResult {
                id: id.into(),
                result: session::Returned::Text { text: text.into(), error, replay: None },
            }]),
        }],
        below,
    );
}

#[test]
fn failed_startup_results_keep_the_typed_failure_and_status() {
    for (fields, failure, status) in [
        (json!({"api_error_status":401_u16}), llm::Failure::SignedOut, Some(401)),
        (json!({"api_error_status":429_u16}), llm::Failure::Exhausted { retry_after: None }, Some(429)),
        (json!({"api_error_status":503_u16}), llm::Failure::Unavailable, Some(503)),
        (json!({}), llm::Failure::Invalid, None),
    ] {
        let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(fixtures::starting());
        let mut result = json!({"type":"result","is_error":true,"result":"private startup text"});
        result.as_object_mut().expect("result object").extend(fields.as_object().expect("fields").clone());
        feed(&mut backend, result, &mut up, &mut below);
        let Some(ToDomain::Failed { owner, failure: got, evidence, detail, report }) = up.pop() else {
            panic!("startup failure {fields}")
        };
        assert_eq!(owner, COMPLETION);
        assert_eq!(got, failure, "{fields}");
        assert_eq!(evidence, llm::Evidence::Unsent);
        assert_eq!(detail.as_ref(), b"smith: the program reported a failed result before system/init");
        assert_eq!(report, llm::Report { status, ..llm::Report::none() });
        assert!(up.is_empty());
    }
}

#[test]
fn a_missing_resume_on_stdout_carries_over_without_stderr_or_init() {
    let session_id = [1; 16];
    let uuid = session::uuid(session_id);
    let uuid = core::str::from_utf8(&uuid).expect("fixture UUID");
    let missing = format!("No conversation found with session ID: {uuid}");
    for (resume, errors, status, expected, detail) in [
        (true, json!([missing]), None, llm::Failure::SessionGone, "smith: the program session is missing at startup"),
        (
            false,
            json!([missing]),
            None,
            llm::Failure::Invalid,
            "smith: the program reported a failed result before system/init",
        ),
        (
            true,
            json!(["No conversation found with session ID: 02020202-0202-0202-0202-020202020202"]),
            None,
            llm::Failure::Invalid,
            "smith: the program reported a failed result before system/init",
        ),
        (
            true,
            json!([missing]),
            Some(401),
            llm::Failure::SignedOut,
            "smith: the program reported a failed result before system/init",
        ),
    ] {
        let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(fixtures::starting());
        if resume {
            fixtures::resume_window(session_id, &mut backend);
        } else {
            fixtures::new_window(session_id, &mut backend);
        }
        let mut result = json!({
            "type": "result", "subtype": "error_during_execution", "is_error": true, "errors": errors,
        });
        if let Some(status) = status {
            result["api_error_status"] = json!(status);
        }
        feed(&mut backend, result, &mut up, &mut below);
        let Some(ToDomain::Failed { owner, failure, evidence, detail: got, report }) = up.pop() else {
            panic!("startup failure")
        };
        assert_eq!(owner, COMPLETION);
        assert_eq!(failure, expected);
        assert_eq!(evidence, llm::Evidence::Unsent);
        assert_eq!(got.as_ref(), detail.as_bytes());
        assert_eq!(report, llm::Report { status, ..llm::Report::none() });
        assert!(up.is_empty());
    }
}

#[test]
fn failed_results_keep_status_and_classify_without_transport_evidence() {
    for (extra, expected, status) in [
        (
            json!({"api_error_status":403_u16,"result":"API Error: 403 <!DOCTYPE html><title>Attention Required! | Cloudflare</title>"}),
            llm::Failure::Unavailable,
            Some(403),
        ),
        (
            json!({"api_error_status":403_u16,"errors":["other", "API Error: 403 {\"type\":\"error\",\"error\":{\"type\":\"permission_error\",\"message\":\"denied\"}}"]}),
            llm::Failure::Invalid,
            Some(403),
        ),
        (
            json!({"api_error_status":403_u16,"result":"API Error: 403 {\"error\" \t: \n{\"message\":\"denied\"}}"}),
            llm::Failure::Invalid,
            Some(403),
        ),
        (json!({"api_error_status":403_u16,"errors":["{\"error\":\"denied\"}"]}), llm::Failure::Unavailable, Some(403)),
        (json!({"api_error_status":403_u16}), llm::Failure::Unavailable, Some(403)),
        (json!({"api_error_status":500_u16}), llm::Failure::Unavailable, Some(500)),
        (json!({"api_error_status":502_u16}), llm::Failure::Unavailable, Some(502)),
        (json!({"api_error_status":503_u16}), llm::Failure::Unavailable, Some(503)),
        (json!({"api_error_status":529_u16}), llm::Failure::Overloaded, Some(529)),
        (json!({"api_error_status":400_u16}), llm::Failure::Invalid, Some(400)),
        (json!({"api_error_status":401_u16}), llm::Failure::SignedOut, Some(401)),
        (
            json!({"api_error_status":429_u16,"rate_limit_info":{"resetsAt":120_u16}}),
            llm::Failure::Exhausted { retry_after: Some(Duration::from_secs(120)) },
            Some(429),
        ),
        (json!({"terminal_reason":"usage_limit"}), llm::Failure::Exhausted { retry_after: None }, None),
        (
            json!({"api_error_status":503_u16,"terminal_reason":"usage_limit"}),
            llm::Failure::Exhausted { retry_after: None },
            Some(503),
        ),
        (json!({}), llm::Failure::Invalid, None),
    ] {
        let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(active());
        let mut result = json!({"type":"result","is_error":true});
        result.as_object_mut().expect("result object").extend(extra.as_object().expect("fields").clone());
        feed(&mut backend, result, &mut up, &mut below);
        let Some(ToDomain::Failed { owner, failure, evidence, report, .. }) = up.pop() else {
            panic!("failed result {extra}")
        };
        assert_eq!(owner, COMPLETION);
        assert_eq!(failure, expected, "{extra}");
        assert_eq!(evidence, llm::Evidence::Unsent, "{extra}");
        assert_eq!(report, llm::Report { status, ..llm::Report::none() }, "{extra}");
    }
}

#[test]
fn a_result_without_an_owner_keeps_its_report_until_the_next_completion() {
    let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(active());
    // A delivered tool message has no current completion while its result arrives.
    feed(&mut backend, tool("a", json!({})), &mut up, &mut below);
    let Some(ToDomain::Completed { .. }) = up.pop() else { panic!("delivered completion") };
    feed(&mut backend, json!({"type":"result","is_error":true,"api_error_status":403_u16}), &mut up, &mut below);
    assert!(up.is_empty());
    backend.from_domain(&env(0), request(&backend), &mut up, &mut below);
    let Some(ToDomain::Failed { owner, failure, evidence, detail, report }) = up.pop() else {
        panic!("pending failure")
    };
    assert_eq!(owner, COMPLETION);
    assert_eq!(failure, llm::Failure::Unavailable);
    assert_eq!(evidence, llm::Evidence::Unknown);
    assert_eq!(report, llm::Report { status: Some(403), ..llm::Report::none() });
    assert_eq!(detail.as_ref(), b"smith: the program reported a failed result");
}
