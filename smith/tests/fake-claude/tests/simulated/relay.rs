//! Fake Claude, shipped relay and real MCP server (smith/docs/design/protocol/programs-claude-code.md, 1.3, 1.4, smith/docs/design/protocol/programs.md, 9).
use crate::support::relay::{self, Run};
use serde_json::{Value, json};
use smith_fake_claude::{Mcp, Step, Story, Turn};
use smith_protocol_program::mcp::Up;
fn story(steps: Vec<Step>) -> Story {
    Story { turns: vec![Turn::new(steps)], ..Story::default() }
}

fn builtin() -> Step {
    Step::Builtin { tool: "Read".into(), input: json!({"file_path":"file"}), result: "story result".into() }
}

fn result(run: &Run) -> &Value {
    &run.messages.iter().find(|message| message["type"] == "user").expect("tool result")["message"]["content"][0]
}

#[test]
fn the_relay_connects_claude_to_the_agent_s_server() {
    let run = relay::run(Story::default(), false, false);
    assert_eq!(run.messages[0]["mcp_servers"], json!([{"name":"smith","status":"connected","source":"dynamic"}]));
    let tools = run.messages[0]["tools"].as_array().expect("tools");
    assert!(tools.contains(&json!("mcp__smith__finish")));
    assert!(!tools.contains(&json!("mcp__smith__permission_prompt")));
    assert_eq!(run.seen[0], Up::Listening { port: 47100 });
    assert_eq!(run.seen[1], Up::Connected);
}

#[test]
fn a_tool_call_reaches_the_agent_then_its_answer_reaches_the_model() {
    let run =
        relay::run(story(vec![Step::Call { tool: "finish".into(), input: json!({"answer":42_u32}) }]), false, false);
    let Up::Call { tool, input, .. } = &run.seen[2] else { panic!("call") };
    assert_eq!(tool.as_ref(), b"finish");
    assert_eq!(serde_json::from_slice::<Value>(input).expect("input"), json!({"answer":42_u32}));
    assert_eq!(result(&run)["content"], "accepted");
    assert_eq!(result(&run)["is_error"], false);
}

#[test]
fn an_allowed_builtin_returns_the_story_s_result() {
    let run = relay::run(story(vec![builtin()]), false, false);
    let Up::Prompt { tool_name, input, tool_use_id, .. } = &run.seen[2] else { panic!("prompt") };
    assert_eq!(tool_name.as_ref(), b"Read");
    assert_eq!(serde_json::from_slice::<Value>(input).expect("input"), json!({"file_path":"file"}));
    assert_eq!(tool_use_id.as_deref(), Some(b"toolu_1".as_slice()));
    assert_eq!(result(&run)["content"], "story result");
    assert_eq!(result(&run)["is_error"], false);
}

#[test]
fn a_denied_builtin_returns_the_agent_s_message() {
    let run = relay::run(story(vec![builtin()]), true, false);
    assert_eq!(result(&run)["content"], "smith: no built-in tool is granted");
    assert_eq!(result(&run)["is_error"], true);
}

#[test]
fn a_relay_with_the_wrong_secret_is_refused() {
    let run = relay::run(Story::default(), false, true);
    assert!(!run.seen.iter().any(|up| matches!(up, Up::Connected)));
    assert_eq!(run.messages[0]["mcp_servers"], json!([{"name":"smith","status":"failed","source":"dynamic"}]));
    assert_eq!(run.relay_exit, Some(skein_io::kernel::Exit::Code(1)));
    assert_eq!(run.relay_detail, Some(b"smith-agent: the relay's agent refused it\n".as_slice()));
}

#[test]
fn modern_discovery_and_direct_requests_work_through_the_relay() {
    for (era, methods) in [
        (Mcp::Discover, ["server/discover", "tools/list", "tools/call", "tools/call"].as_slice()),
        (Mcp::Modern, ["tools/list", "tools/call", "tools/call"].as_slice()),
    ] {
        let run = relay::run(
            Story {
                mcp: era,
                ..story(vec![Step::Call { tool: "finish".into(), input: json!({"answer":42_u32}) }, builtin()])
            },
            false,
            false,
        );
        assert_eq!(run.messages[0]["mcp_servers"], json!([{"name":"smith","status":"connected","source":"dynamic"}]));
        assert_eq!(run.messages[0]["tools"], json!(["Read", "Bash", "mcp__smith__finish"]));
        assert_eq!(run.mcp_requests.len(), methods.len());
        for (request, method) in run.mcp_requests.iter().zip(methods) {
            assert_eq!(request["method"], *method);
            assert_eq!(request["params"]["_meta"]["io.modelcontextprotocol/protocolVersion"], "2026-07-28");
        }
        let Up::Call { tool, input, .. } = &run.seen[2] else { panic!("host call") };
        assert_eq!(tool.as_ref(), b"finish");
        assert_eq!(serde_json::from_slice::<Value>(input).expect("input"), json!({"answer":42_u32}));
        let Up::Prompt { tool_name, input, tool_use_id, .. } = &run.seen[3] else { panic!("built-in prompt") };
        assert_eq!(tool_name.as_ref(), b"Read");
        assert_eq!(serde_json::from_slice::<Value>(input).expect("input"), json!({"file_path":"file"}));
        assert_eq!(tool_use_id.as_deref(), Some(b"toolu_2".as_slice()));
        let results: Vec<_> = run
            .messages
            .iter()
            .filter(|message| message["type"] == "user")
            .map(|message| &message["message"]["content"][0])
            .collect();
        assert_eq!(results.len(), 2);
        assert_eq!(results[0]["content"], "accepted");
        assert_eq!(results[1]["content"], "story result");
        assert!(results.iter().all(|result| result["is_error"] == false));
    }
}

#[test]
fn an_interrupt_through_the_relay_frees_the_only_call_slot() {
    let call = |answer: u32| Step::Call { tool: "finish".into(), input: json!({"answer":answer}) };
    let run = relay::interrupt_first_call(Story {
        mcp: Mcp::Modern,
        turns: vec![Turn::new(vec![call(1)]), Turn::new(vec![call(2)])],
        ..Story::default()
    });
    let [
        Up::Listening { .. },
        Up::Connected,
        Up::Call { call: first, .. },
        Up::Cancel { call: cancelled },
        Up::Call { call: next, input, .. },
        Up::Ended(_),
    ] = run.seen.as_slice()
    else {
        panic!("interrupted then called again: {:?}", run.seen)
    };
    assert_eq!(first, cancelled);
    assert_ne!(first, next);
    assert_eq!(serde_json::from_slice::<Value>(input).expect("next call input"), json!({"answer":2_u32}));
    assert_eq!(run.mcp_requests[2]["method"], "notifications/cancelled");
    assert_eq!(run.mcp_requests[2]["params"]["requestId"], run.mcp_requests[1]["id"]);
    let results: Vec<_> = run.messages.iter().filter(|message| message["type"] == "result").collect();
    assert_eq!(results.len(), 2);
    assert_eq!(results[0]["terminal_reason"], "aborted_streaming");
    assert_eq!(results[1]["subtype"], "success");
    assert_eq!(run.messages.iter().filter(|message| message["type"] == "user").count(), 1);
    assert_eq!(result(&run)["content"], "accepted");
    assert_eq!(result(&run)["is_error"], false);
}
