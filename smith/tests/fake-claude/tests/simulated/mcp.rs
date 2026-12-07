//! The fake and its MCP child hosted together, per smith/docs/design/protocol/programs-claude-code.md, section 1, and smith/docs/design/protocol/programs.md, section 8
//! . Referee signals reach the fake rather than its peer.

use crate::support;

use crate::support::print::{self, messages};
use serde_json::{Value, json};
use skein_io::kernel::{Exit, ServiceSignal};
use smith_fake_claude::{
    Answer, Decision, Mcp, Seen, ServerScript, Step, Story, Tool, Turn, Verdict, WireMessage, seen,
};

const MODERN: Option<&str> = Some("2026-07-28");

fn request(id: u64, method: &str, protocol: Option<&str>) -> WireMessage {
    WireMessage::Request { method: method.into(), id: Some(id), protocol: protocol.map(str::to_owned) }
}

fn story(steps: Vec<Step>) -> Story {
    Story { turns: vec![Turn::new(steps)], ..Story::default() }
}

fn script(answer: Answer) -> ServerScript {
    ServerScript { tools: vec![Tool { name: "finish".into(), answer }], ..ServerScript::default() }
}

fn builtin() -> Step {
    Step::Builtin { tool: "Read".into(), input: json!({"file_path":"private-value"}), result: "scripted result".into() }
}

fn tool_result(run: &support::Run) -> Value {
    messages(run).into_iter().find(|message| message["type"] == "user").expect("tool result")["message"]["content"][0]
        .clone()
}

#[test]
fn init_reports_the_configured_server_connected_with_its_tools() {
    let run = print::with_server(Story::default(), print::invocation(0), script(Answer::Text("done".into())));
    let init = &messages(&run)[0];
    assert_eq!(init["mcp_servers"], json!([{"name":"smith", "status":"connected", "source":"dynamic"}]));
    assert_eq!(init["tools"], json!(["Read", "Bash", "mcp__smith__finish"]));
    assert_eq!(run.server_exit, Some(Exit::Code(0)));
}

fn schema_script(schema: Value) -> ServerScript {
    ServerScript {
        tools: vec![
            Tool { name: "echo".into(), answer: Answer::default() },
            Tool { name: "finish".into(), answer: Answer::default() },
        ],
        input_schemas: [("finish".into(), schema)].into(),
        ..ServerScript::default()
    }
}

#[test]
fn one_non_object_schema_hides_every_server_tool_at_init() {
    for schema in [json!({"oneOf":[{"type":"object","required":["answer"]}]}), json!({"type":"string"}), json!(true)] {
        let run = print::with_server(Story::default(), print::invocation(0), schema_script(schema));
        let init = &messages(&run)[0];
        assert_eq!(init["tools"], json!(["Read", "Bash"]));
        assert_eq!(init["mcp_servers"], json!([{"name":"smith", "status":"connected", "source":"dynamic"}]));
    }
}

#[test]
fn object_schemas_expose_every_server_tool_at_init() {
    let run = print::with_server(
        Story::default(),
        print::invocation(0),
        schema_script(json!({"type":"object","oneOf":[{"type":"object","required":["answer"]}]})),
    );
    assert_eq!(messages(&run)[0]["tools"], json!(["Read", "Bash", "mcp__smith__echo", "mcp__smith__finish"]));
}

#[test]
fn a_server_that_cannot_start_is_reported_failed() {
    let config = br#"{"mcpServers":{"smith":{"command":"missing"}}}"#;
    let run = print::run(Story::default(), print::invocation(0), None, Some(config));
    assert_eq!(messages(&run)[0]["mcp_servers"], json!([{"name":"smith","status":"failed","source":"dynamic"}]));
    assert_eq!(messages(&run)[0]["tools"], json!(["Read", "Bash"]));
    assert_eq!(run.records[0].exit, Some(Exit::Code(0)));
}

#[test]
fn a_silent_server_withholds_the_init() {
    let invocation = print::signal(print::invocation(0), ServiceSignal::Terminate, "server");
    let run =
        print::with_server(Story::default(), invocation, ServerScript { connects: false, ..ServerScript::default() });
    assert!(run.signalled);
    assert!(run.records[0].stdout.is_empty());
    assert_eq!(run.records[0].exit, Some(Exit::Code(143)));
    assert_eq!(run.server_exit, Some(Exit::Code(0)));
}

#[test]
fn a_server_tool_call_returns_its_answer_to_the_model() {
    let run = print::with_server(
        story(vec![Step::Call { tool: "finish".into(), input: json!({"answer":"private-value"}) }]),
        print::invocation(1),
        script(Answer::Text("accepted".into())),
    );
    let message = &messages(&run)[2]["message"];
    assert_eq!(
        message["content"][0],
        json!({"type":"tool_use", "id":"toolu_1", "name":"mcp__smith__finish", "input":{"answer":"private-value"}, "caller":{"type":"direct"}})
    );
    assert_eq!(
        tool_result(&run),
        json!({"type":"tool_result", "tool_use_id":"toolu_1", "content":"accepted", "is_error":false})
    );
    assert_eq!(run.calls, ["finish"]);
    assert_eq!(
        run.wire,
        [
            request(1, "initialize", None),
            WireMessage::Initialized,
            request(2, "tools/list", None),
            request(3, "tools/call", None),
        ]
    );
    let result = messages(&run).pop().expect("result");
    assert_eq!(result["usage"]["input_tokens"], 10);
}

fn call_with_era(era: Mcp, supported_versions: Option<Vec<String>>) -> support::Run {
    let mut story = story(vec![Step::Call { tool: "finish".into(), input: json!({}) }]);
    story.mcp = era;
    let mut server = script(Answer::Text("accepted".into()));
    server.supported_versions = supported_versions;
    let run = print::with_server(story, print::invocation(1), server);
    assert_eq!(messages(&run)[0]["tools"], json!(["Read", "Bash", "mcp__smith__finish"]));
    assert_eq!(tool_result(&run)["content"], "accepted");
    assert_eq!(tool_result(&run)["is_error"], false);
    run
}

#[test]
fn discover_uses_the_modern_era_when_the_server_advertises_it() {
    let run = call_with_era(Mcp::Discover, Some(vec!["2099-01-01".into(), "2026-07-28".into()]));
    assert_eq!(
        run.wire,
        [request(1, "server/discover", MODERN), request(2, "tools/list", MODERN), request(3, "tools/call", MODERN),]
    );
}

fn assert_legacy_fallback(supported_versions: Option<Vec<String>>) {
    let run = call_with_era(Mcp::Discover, supported_versions);
    assert_eq!(
        run.wire,
        [
            request(1, "server/discover", MODERN),
            request(2, "initialize", None),
            WireMessage::Initialized,
            request(3, "tools/list", None),
            request(4, "tools/call", None),
        ]
    );
}

#[test]
fn discover_falls_back_to_legacy_when_the_method_is_unknown() {
    assert_legacy_fallback(None);
}

#[test]
fn discover_falls_back_to_legacy_when_the_version_is_not_advertised() {
    assert_legacy_fallback(Some(vec!["2099-01-01".into()]));
}

#[test]
fn modern_lists_and_calls_tools_without_discover() {
    let run = call_with_era(Mcp::Modern, Some(vec!["2026-07-28".into()]));
    assert_eq!(run.wire, [request(1, "tools/list", MODERN), request(2, "tools/call", MODERN)]);
}

#[test]
fn concurrent_calls_keep_their_own_answers_and_checks() {
    for concurrent in [false, true] {
        let calls = vec![
            Step::CallChecked { tool: "first".into(), input: json!({}), contains: "alpha".into() },
            Step::CallChecked { tool: "second".into(), input: json!({}), contains: "alpha".into() },
        ];
        let step = if concurrent { Step::AllAtOnce(calls) } else { Step::Together(calls) };
        let run = print::with_server(
            story(vec![step]),
            print::invocation(1),
            ServerScript {
                tools: vec![
                    Tool { name: "first".into(), answer: Answer::Text("alpha".into()) },
                    Tool { name: "second".into(), answer: Answer::Text("beta".into()) },
                ],
                ..ServerScript::default()
            },
        );
        let messages = messages(&run);
        let assistants: Vec<_> = messages.iter().filter(|message| message["type"] == "assistant").collect();
        assert_eq!(assistants.len(), 1);
        assert_eq!(assistants[0]["message"]["content"].as_array().expect("calls").len(), 2);
        let results: Vec<_> = messages
            .iter()
            .filter(|message| message["type"] == "user")
            .map(|message| &message["message"]["content"][0])
            .collect();
        assert_eq!(results.len(), 2);
        for (id, text, error) in [("toolu_1", "alpha", false), ("toolu_2", "beta", true)] {
            let result = results.iter().find(|result| result["tool_use_id"] == id).expect("matched answer");
            assert_eq!(result["content"], text);
            assert_eq!(result["is_error"], error);
        }
        assert_eq!(run.calls, ["first", "second"]);
        assert_eq!(run.records[0].exit, Some(Exit::Code(0)));
    }
}

#[test]
fn a_builtin_call_asks_the_prompt_tool_first() {
    let run = print::with_server(story(vec![builtin()]), print::invocation(1), ServerScript::default());
    assert_eq!(run.calls, ["prompt"]);
    let message = &messages(&run)[2]["message"]["content"][0];
    assert_eq!(message["name"], "Read");
    assert_eq!(message["id"], tool_result(&run)["tool_use_id"]);
    assert_eq!(
        seen(&run.observations.expect("observations"))[1],
        Seen::Prompted { tool: "Read".into(), decision: Decision::Allow { unchanged: true } }
    );
}

#[test]
fn an_allowed_builtin_returns_the_story_s_result() {
    let run = print::with_server(story(vec![builtin()]), print::invocation(1), ServerScript::default());
    assert_eq!(tool_result(&run)["content"], "scripted result");
    assert_eq!(tool_result(&run)["is_error"], false);
}

#[test]
fn a_denied_builtin_returns_the_denial_to_the_model() {
    let run = print::with_server(
        story(vec![builtin(), builtin()]),
        print::invocation(1),
        ServerScript { verdicts: vec![Verdict::Deny("outside workspace".into())], ..ServerScript::default() },
    );
    assert_eq!(tool_result(&run)["content"], "outside workspace");
    assert_eq!(tool_result(&run)["is_error"], true);
    let results: Vec<_> = messages(&run).into_iter().filter(|message| message["type"] == "user").collect();
    assert_eq!(results[1]["message"]["content"][0]["is_error"], false, "verdicts default to allow after the script");
}

#[test]
fn an_unreadable_prompt_answer_is_an_error_for_the_model() {
    let run = print::with_server(
        story(vec![builtin()]),
        print::invocation(1),
        ServerScript {
            prompt: "other".into(),
            tools: vec![Tool { name: "prompt".into(), answer: Answer::Text("not JSON".into()) }],
            ..ServerScript::default()
        },
    );
    assert_eq!(tool_result(&run)["is_error"], true);
    assert_eq!(
        seen(&run.observations.expect("observations"))[1],
        Seen::Prompted { tool: "Read".into(), decision: Decision::Unreadable }
    );
}

#[test]
fn an_interrupt_during_a_server_call_ends_the_turn() {
    for (era, count, first_id) in [(Mcp::Legacy, 1, 3), (Mcp::Legacy, 2, 3), (Mcp::Modern, 2, 2)] {
        let invocation = print::signal(print::invocation(1), ServiceSignal::Interrupt, "call");
        let mut story = story(vec![Step::AllAtOnce(
            (0..count).map(|_| Step::Call { tool: "finish".into(), input: json!({}) }).collect(),
        )]);
        story.mcp = era;
        let mut server = script(Answer::Never);
        if era == Mcp::Modern {
            server.supported_versions = Some(vec!["2026-07-28".into()]);
        }
        let run = print::with_server(story, invocation, server);
        assert!(run.signalled);
        let messages = messages(&run);
        assert!(!messages.iter().any(|message| message["type"] == "user"));
        let results: Vec<_> = messages.iter().filter(|message| message["type"] == "result").collect();
        assert_eq!(results[0]["terminal_reason"], "aborted_streaming");
        assert_eq!(results.len(), 1);
        assert_eq!(run.records[0].exit, Some(skein_io::kernel::Exit::Code(0)));
        assert_eq!(run.calls, vec!["finish"; count]);
        let protocol = if era == Mcp::Modern { MODERN } else { None };
        let ids = first_id..first_id + u64::try_from(count).expect("wire request count");
        let calls_and_cancels: Vec<_> = ids
            .clone()
            .map(|id| request(id, "tools/call", protocol))
            .chain(ids.map(|request_id| WireMessage::Cancelled { request_id }))
            .collect();
        assert!(run.wire.ends_with(&calls_and_cancels), "{era:?}: {:?}", run.wire);
        assert_eq!(
            seen(run.observations.as_ref().expect("observations"))
                .iter()
                .filter(|seen| **seen == Seen::Called { tool: "finish".into(), error: true })
                .count(),
            count
        );
    }
}

#[test]
fn a_termination_ends_the_server_first() {
    let invocation = print::signal(print::invocation(1), ServiceSignal::Terminate, "call");
    let run = print::with_server(
        story(vec![Step::Call { tool: "finish".into(), input: json!({}) }]),
        invocation,
        script(Answer::Never),
    );
    assert_eq!(run.server_exit, Some(Exit::Code(0)));
    assert_eq!(run.records[0].exit, Some(Exit::Code(143)));
    assert_eq!(run.wire.last(), Some(&request(3, "tools/call", None)));
    assert_eq!(
        seen(run.observations.as_ref().expect("observations"))[2],
        Seen::Called { tool: "finish".into(), error: true }
    );
}

#[test]
fn each_call_is_observed_without_its_values() {
    let run = print::with_server(
        story(vec![Step::Call { tool: "finish".into(), input: json!({"secret":"private-value"}) }, builtin()]),
        print::invocation(1),
        script(Answer::Error("private-value".into())),
    );
    let bytes = run.observations.expect("observations");
    assert!(!String::from_utf8_lossy(&bytes).contains("private-value"));
    assert_eq!(
        &seen(&bytes)[1..],
        [
            Seen::Called { tool: "finish".into(), error: true },
            Seen::Prompted { tool: "Read".into(), decision: Decision::Allow { unchanged: true } }
        ]
    );
    assert_eq!(smith_fake_claude::observations(&bytes).len(), 1);
}

#[test]
fn a_late_server_answer_is_dropped() {
    let first = Step::Call { tool: "finish".into(), input: json!({}) };
    let mut story = story(vec![first.clone()]);
    story.turns.push(Turn::new(vec![first]));
    let invocation = print::control(print::invocation(2), "call");
    let run = print::with_server(story, invocation, script(Answer::Text("late".repeat(256))));
    let messages = messages(&run);
    assert_eq!(messages.iter().filter(|message| message["type"] == "user").count(), 1);
    assert_eq!(tool_result(&run)["tool_use_id"], "toolu_2");
    assert_eq!(run.calls, ["finish", "finish"]);
}

// T1 measured a relay tools/list line of 25,566 bytes. A long tool name
// exercises that scale through the hosted fake and its I/O driver.
const RELAY_LIST_BYTES: usize = 25_566;

#[test]
fn a_relay_sized_tool_list_fits_the_memory_envelope() {
    let run = print::with_server(
        Story::default(),
        print::invocation(0),
        ServerScript {
            tools: vec![Tool { name: "x".repeat(RELAY_LIST_BYTES), answer: Answer::default() }],
            ..ServerScript::default()
        },
    );
    assert_eq!(messages(&run)[0]["mcp_servers"], json!([{"name":"smith","status":"connected","source":"dynamic"}]));
    let peaks = run.peaks.expect("world checks memory");
    eprintln!("relay-sized tool list process peaks: {peaks:?}");
    assert!(peaks.iter().all(|peak| *peak > 0));
}

#[test]
fn an_invalid_mcp_schema_fails_the_first_model_call() {
    for schema in [
        json!({}),
        json!({"type":"object","oneOf":[]}),
        json!({"type":"object","allOf":[]}),
        json!({"type":"object","anyOf":[]}),
    ] {
        let run = print::with_server(Story::default(), print::invocation(1), schema_script(schema));
        let records = messages(&run);
        let assistant = records.iter().find(|record| record["type"] == "assistant").expect("assistant error");
        assert!(
            assistant["message"]["content"][0]["text"].as_str().expect("error text").starts_with("API Error: 400 ")
        );
        let result = records.iter().find(|record| record["type"] == "result").expect("error result");
        assert_eq!(result["is_error"], true);
        assert_eq!(result["terminal_reason"], "api_error");
        assert_eq!(result["api_error_status"], 400);
        assert_eq!(result["result"], assistant["message"]["content"][0]["text"]);
        assert!(run.calls.is_empty());
    }
}
