//! Summary init accepts only tool-free sessions (smith/docs/design/protocol/programs-claude-code.md, 1.8).
#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_types,
    reason = "ordinary Rust fixtures, programming-model.md 10.2"
)]

use super::super::{State, fixtures};
use serde_json::{Value, json};
use smith_domain::llm;
use smith_protocol_llm::ToDomain;

fn init() -> Value {
    let mut init: Value =
        serde_json::from_slice(&super::super::stream::tests::init_line(&[])).expect("recorded init JSON");
    init["mcp_servers"] = json!([]);
    init
}

fn admit(init: &Value) -> fixtures::Harness {
    let mut harness = fixtures::Harness::new(fixtures::starting());
    harness.backend.current.request_mut().expect("summary request").prompt.purpose =
        llm::Purpose::Compaction { room: 1000 };
    let line = serde_json::to_vec(init).expect("summary init JSON");
    harness.backend.line(&fixtures::env(0), &line, &mut harness.up, &mut harness.below);
    harness
}

#[test]
fn a_summary_init_with_no_tools_and_no_servers_passes() {
    let fixtures::Harness { backend, up, .. } = admit(&init());
    assert!(up.is_empty());
    assert_eq!(backend.startup.phase(), State::Running);
}

#[test]
fn a_summary_init_with_a_tool_or_a_server_fails() {
    for (tools, servers) in [
        (json!(["Read"]), json!([])),
        (json!([]), json!([{"name":"smith","status":"connected","source":"dynamic"}])),
        (json!(["mcp__smith__finish"]), json!([{"name":"smith","status":"connected","source":"dynamic"}])),
    ] {
        let mut init = init();
        init["tools"] = tools;
        init["mcp_servers"] = servers;
        let fixtures::Harness { backend, mut up, .. } = admit(&init);
        let Some(ToDomain::Failed { failure, detail, .. }) = up.pop() else {
            panic!("summary init tools={}, mcp_servers={}", init["tools"], init["mcp_servers"]);
        };
        assert_eq!(failure, llm::Failure::Program { exit: None });
        assert_eq!(detail.as_ref(), b"smith: summary program offered tools");
        assert_eq!(backend.startup.phase(), State::Ending);
    }
}
