#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    clippy::disallowed_types,
    reason = "ordinary backend harness, programming-model.md 10.2"
)]
use super::*;
use crate::backend::fixtures::COMPLETION;
use alloc::{format, string::ToString, vec, vec::Vec};
use fixtures::records as active;
use fixtures::{env, request};
use smith_domain::tools::{Effect, Grants};

const READ: &[u8] = br#"{"type":"assistant","message":{"id":"one","content":[{"type":"tool_use","id":"r","name":"Read","input":{"file_path":"a"}}]}}"#;

const RESULT: &[u8] = br#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"r","content":[{"type":"text","text":"one"},{"type":"image"},{"type":"text","text":"two"}],"is_error":true}]}}"#;

#[test]
fn a_built_in_tool_use_is_a_builtin_call() {
    for (name, effect) in [
        ("Read", Effect::Read),
        ("Glob", Effect::Read),
        ("Grep", Effect::Read),
        ("Write", Effect::Write),
        ("Edit", Effect::Write),
        ("Bash", Effect::Write),
        ("future", Effect::Write),
        ("finish", Effect::Write),
    ] {
        let mut backend = active();
        let mut up = Queue::with_capacity(32);
        let mut below = Queue::with_capacity(64);
        let mut record: serde_json::Value = serde_json::from_slice(READ).expect("JSON");
        record["message"]["content"][0]["name"] = serde_json::json!(name);
        let bytes = serde_json::to_vec(&record).expect("JSON");
        backend.line(&env(0), &bytes, &mut up, &mut below);
        let Some(ToDomain::Completed { completion, .. }) = up.pop() else { panic!("completion") };
        let llm::Said::ToolCall { name: got, call, .. } = &completion.content[0] else { panic!("tool call") };
        assert_eq!(got.as_ref(), name.as_bytes());
        assert_eq!(*call, llm::Decoded::Builtin { effect });
    }
}

#[test]
fn a_built_in_result_follows_its_completion() {
    let mut backend = active();
    fixtures::answered_completion(&mut backend);
    let mut up = Queue::with_capacity(32);
    let mut below = Queue::with_capacity(64);
    backend.line(&env(0), READ, &mut up, &mut below);
    backend.line(&env(0), RESULT, &mut up, &mut below);
    assert!(up.is_empty(), "result waits behind queued completion");
    backend.resume(&env(0), Complete::from_request(request(&backend)), &mut up, &mut below);
    completed(up.pop(), COMPLETION);
    let Some(ToDomain::BuiltinResult { owner, id, text, error, .. }) = up.pop() else { panic!("builtin result") };
    assert_eq!(owner, COMPLETION);
    assert_eq!(id.as_ref(), b"r");
    assert_eq!(text.as_ref(), b"one\ntwo");
    assert!(error);
    backend.line(&env(0), RESULT, &mut up, &mut below);
    assert!(up.is_empty(), "repeated result is inert");
}

#[test]
fn a_complete_s_result_for_a_built_in_is_skipped() {
    let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(active());
    backend.line(&env(0), READ, &mut up, &mut below);
    up.pop();
    while backend.pop_measure().is_some() {}
    let mut next = request(&backend);
    let FromDomain::Complete { prompt, .. } = &mut next else { panic!("Complete") };
    prompt.messages = Box::new([llm::Message {
        role: llm::Role::User,
        content: Box::new([llm::Block::ToolResult {
            id: b"r".as_slice().into(),
            result: llm::Returned::Text { text: Box::from([b'x'; 8192]), error: false, replay: None },
        }]),
    }]);
    backend.resume(&env(0), Complete::from_request(next), &mut up, &mut below);
    assert!(up.is_empty());
    assert!(backend.outgoing.is_none());
    assert!(backend.ledger.get(0).expect("call").answer.is_none());
    backend.line(&env(0), RESULT, &mut up, &mut below);
    result_id(up.pop(), COMPLETION, b"r");
    let later = read_record("later", "r2");
    backend.line(&env(0), &later, &mut up, &mut below);
    completed(up.pop(), COMPLETION);
    let mut next = request(&backend);
    let FromDomain::Complete { prompt, .. } = &mut next else { panic!("Complete") };
    prompt.messages = Box::new([llm::Message {
        role: llm::Role::User,
        content: Box::new([llm::Block::ToolResult {
            id: b"r".as_slice().into(),
            result: llm::Returned::Text { text: Box::from([b'x'; 8192]), error: false, replay: None },
        }]),
    }]);
    backend.resume(&env(0), Complete::from_request(next), &mut up, &mut below);
    assert!(up.is_empty(), "historical built-in results also bypass MCP rendering");
}

#[test]
fn tools_flag_names_the_granted_families() {
    for (grants, flag) in [
        (Grants { inspect: false, modify: false, shell: false }, b"".as_slice()),
        (Grants { inspect: true, modify: false, shell: false }, b"Read,Glob,Grep"),
        (Grants { inspect: false, modify: true, shell: true }, b"Write,Edit,Bash"),
        (Grants { inspect: true, modify: true, shell: true }, b"Read,Glob,Grep,Write,Edit,Bash"),
    ] {
        assert_eq!(policy::tools_flag(grants).as_ref(), flag);
    }
}

fn init(tools: &[&str], granted: bool) -> (Backend, Queue<ToDomain>) {
    init_contract(tools, granted, false)
}

fn init_contract(tools: &[&str], granted: bool, contract: bool) -> (Backend, Queue<ToDomain>) {
    let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(active());
    fixtures::preparing(&mut backend);
    backend.settings.workspace = Some(Root { file: Token::new(50), descriptor: kernel::Fd::new(51) });
    if let Some(Complete { prompt, .. }) = backend.current.request_mut() {
        prompt.tools.inspect = granted;
        if contract {
            prompt.served = Box::new([llm::Served::Finish]);
        }
    }
    if contract {
        fixtures::retain_request(report_request(&backend), &mut backend);
    }
    let bytes = serde_json::to_vec(&serde_json::json!({"type":"system","subtype":"init","mcp_servers":[{"name":"smith","status":"connected"}],"tools":tools})).expect("init");
    backend.line(&env(0), &bytes, &mut up, &mut below);
    (backend, up)
}

#[test]
fn a_contract_init_may_list_structured_output() {
    let (backend, up) = init_contract(&["StructuredOutput"], false, true);
    assert!(up.is_empty());
    assert_eq!(backend.startup.phase(), State::Running);
}

#[test]
fn a_contract_init_may_omit_structured_output() {
    let (backend, up) = init_contract(&[], false, true);
    assert!(up.is_empty());
    assert_eq!(backend.startup.phase(), State::Running);
}

#[test]
fn structured_output_without_a_contract_fails_init() {
    let (_, mut up) = init_contract(&["StructuredOutput"], false, false);
    failed(
        up.pop(),
        llm::Failure::Program { exit: None },
        b"smith: the program offers a built-in tool the run did not grant: StructuredOutput",
    );
}

#[test]
fn a_contract_init_refuses_duplicate_structured_output() {
    let (_, mut up) = init_contract(&["StructuredOutput", "StructuredOutput"], false, true);
    failed(
        up.pop(),
        llm::Failure::Program { exit: None },
        b"smith: the program offers a built-in tool the run did not grant: StructuredOutput",
    );
}

const STRUCTURED_CALL: &[u8] = br#"{"type":"assistant","message":{"id":"structured","content":[{"type":"tool_use","id":"s","name":"StructuredOutput","input":{"outcome":{"form":"report","text":"draft","fields":{}}}}],"usage":{"input_tokens":13,"output_tokens":7}}}"#;

fn held_structured_output() -> (Backend, Queue<ToDomain>, Queue<Below>) {
    let mut backend = active();
    fixtures::retain_request(report_request(&backend), &mut backend);
    let mut up = Queue::with_capacity(32);
    let mut below = Queue::with_capacity(64);
    backend.line(&env(0), STRUCTURED_CALL, &mut up, &mut below);
    (backend, up, below)
}

#[test]
fn structured_output_is_the_finish_from_its_result() {
    use smith_domain::run::outcome::{Declared, Report};

    let (mut backend, mut up, mut below) = held_structured_output();
    assert!(up.is_empty(), "the outcome waits for its turn result");
    backend.line(&env(0), br#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"s","content":"accepted","is_error":false}]}}"#, &mut up, &mut below);
    assert!(up.is_empty(), "the program-owned result creates no domain event");
    backend.line(&env(0), br#"{"type":"result","subtype":"success","is_error":false,"structured_output":{"outcome":{"form":"report","text":"done","fields":{}}}}"#, &mut up, &mut below);
    let Some(ToDomain::Completed { owner, completion }) = up.pop() else { panic!("structured finish") };
    assert_eq!(owner, COMPLETION);
    let [llm::Said::ToolCall { name, input, call, .. }] = completion.content.as_ref() else { panic!("finish alone") };
    assert_eq!(name.as_ref(), b"finish");
    assert_eq!(input.as_ref(), br#"{"form":"report","text":"done","fields":{}}"#);
    assert_eq!(completion.usage.input_tokens, Some(13));
    assert_eq!(completion.usage.output_tokens, Some(7));
    assert_eq!(
        *call,
        llm::Decoded::Served {
            ask: smith_domain::run::Ask::Finish {
                outcome: Declared::Report(Report { text: b"done".as_slice().into(), fields: Box::default() })
            }
        }
    );
    assert!(backend.ledger.is_empty(), "no workspace call or result is owed");
    assert!(up.is_empty(), "no BuiltinResult or second completion");
    assert!(below.is_empty(), "neither a permission prompt nor an MCP answer");
    assert_eq!(backend.startup.phase(), State::Running);
}

#[test]
fn a_structured_call_without_its_wrapped_outcome_fails() {
    for result in [
        serde_json::json!({"type":"result","is_error":false}),
        serde_json::json!({"type":"result","is_error":false,"structured_output":null}),
        serde_json::json!({"type":"result","is_error":false,"structured_output":{}}),
        serde_json::json!({"type":"result","is_error":false,"structured_output":{"outcome":{},"extra":true}}),
    ] {
        let (mut backend, mut up, mut below) = held_structured_output();
        let line = serde_json::to_vec(&result).expect("result JSON");
        backend.line(&env(0), &line, &mut up, &mut below);
        let Some(ToDomain::Failed { .. }) = up.pop() else { panic!("missing outcome fails") };
        assert_eq!(backend.startup.phase(), State::Ending);
        assert!(up.is_empty(), "the held call was never delivered as a built-in");
    }
}

fn report_request(backend: &Backend) -> FromDomain {
    let mut request = request(backend);
    let FromDomain::Complete { prompt, outcome, .. } = &mut request else { panic!("complete") };
    prompt.served = Box::new([llm::Served::Finish]);
    // Same report text cap as the backend harness's max_tokens.
    outcome.report = Some(smith_domain::run::outcome::TextSpec { max: 128, fields: Box::default() });
    request
}

#[test]
fn repeated_structured_calls_use_the_last_position_and_the_result_outcome() {
    for (framed, split) in [(false, false), (false, true), (true, false), (true, true)] {
        let (mut backend, mut up, mut below) = repeated_structured_output(framed, split);
        assert!(up.is_empty(), "all calls wait for the program's outcome");
        backend.line(&env(0), br#"{"type":"result","is_error":false,"structured_output":{"outcome":{"form":"report","text":"done","fields":{}}}}"#, &mut up, &mut below);
        let text = match up.pop() {
            Some(ToDomain::Failed { detail, .. }) => panic!("{}", alloc::string::String::from_utf8_lossy(&detail)),
            event => event,
        };
        let Some(ToDomain::Text { bytes, .. }) = text else { panic!("surrounding text") };
        assert_eq!(bytes, 11, "surrounding text is counted once");
        let (owner, completion) = match up.pop() {
            Some(ToDomain::Completed { owner, completion }) => (owner, completion),
            Some(ToDomain::Failed { detail, .. }) => panic!("{}", alloc::string::String::from_utf8_lossy(&detail)),
            _ => panic!("one structured completion"),
        };
        assert_eq!(owner, COMPLETION);
        let [
            llm::Said::Text { text: before, .. },
            llm::Said::ToolCall { name: read, .. },
            llm::Said::ToolCall { name, input, call, .. },
            llm::Said::Text { text: after, .. },
        ] = completion.content.as_ref()
        else {
            panic!("last structured position and surrounding blocks")
        };
        assert_eq!(before.as_ref(), b"before");
        assert_eq!(read.as_ref(), b"Read");
        assert_eq!(name.as_ref(), b"finish");
        assert_eq!(input.as_ref(), br#"{"form":"report","text":"done","fields":{}}"#);
        let llm::Decoded::Served { ask: smith_domain::run::Ask::Finish { .. } } = call else {
            panic!("the result outcome satisfies the report contract")
        };
        assert_eq!(after.as_ref(), b"after");
        assert_eq!(completion.usage.input_tokens, Some(13));
        assert_eq!(completion.usage.output_tokens, Some(7));
        assert!(up.is_empty(), "one completion and no structured built-in results");
        assert!(below.is_empty(), "program-owned calls have no smith reply");
        assert_eq!(backend.startup.phase(), State::Running);
    }
}

#[test]
fn a_result_resolves_a_full_backlog_and_its_open_message_in_order() {
    use serde_json::json;

    let mut backend = active();
    fixtures::retain_request(report_request(&backend), &mut backend);
    let mut up = Queue::with_capacity(32);
    let mut below = Queue::with_capacity(64);
    for sequence in 1_u64..=5 {
        let record = json!({
            "type":"assistant",
            "message":{
                "id":format!("message-{sequence}"),
                "content":[
                    {"type":"text","text":format!("part {sequence}")},
                    {"type":"tool_use","id":format!("outcome-{sequence}"),"name":"StructuredOutput","input":{"outcome":{}}}
                ],
                "usage":{"input_tokens":sequence}
            }
        });
        backend.line(&env(0), &serde_json::to_vec(&record).expect("record"), &mut up, &mut below);
        assert!(up.is_empty(), "the outcome is still pending");
    }
    assert_eq!(backend.turns.ready.len(), 4);
    assert!(backend.turns.message.is_some());

    backend.line(&env(0), br#"{"type":"result","is_error":false,"structured_output":{"outcome":{"form":"report","text":"done","fields":{}}}}"#, &mut up, &mut below);
    match up.pop() {
        Some(ToDomain::Text { .. }) => {}
        Some(ToDomain::Failed { detail, .. }) => panic!("{}", alloc::string::String::from_utf8_lossy(&detail)),
        _ => panic!("first completion's text"),
    }
    let Some(ToDomain::Completed { completion: first, .. }) = up.pop() else { panic!("first completion") };
    assert!(up.is_empty());
    assert!(backend.turns.message.is_none());
    assert_eq!(backend.turns.ready.len(), 4);
    for (sequence, completion) in (1_u64..=5).zip(core::iter::once(&first).chain(backend.turns.ready.iter())) {
        assert_eq!(completion.usage.input_tokens, Some(sequence));
        let expected = format!("part {sequence}");
        let mut blocks = completion.content.iter();
        let Some(llm::Said::Text { text, .. }) = blocks.next() else { panic!("ordered text") };
        assert_eq!(text.as_ref(), expected.as_bytes());
        if sequence == 5 {
            let Some(llm::Said::ToolCall { name, input, .. }) = blocks.next() else { panic!("last outcome") };
            assert_eq!(name.as_ref(), b"finish");
            assert_eq!(input.as_ref(), br#"{"form":"report","text":"done","fields":{}}"#);
        }
        assert!(blocks.next().is_none());
    }
}

fn repeated_structured_output(framed: bool, split: bool) -> (Backend, Queue<ToDomain>, Queue<Below>) {
    use serde_json::json;

    let mut backend = active();
    fixtures::retain_request(report_request(&backend), &mut backend);
    let mut up = Queue::with_capacity(32);
    let mut below = Queue::with_capacity(64);
    let blocks = [
        json!({"type":"text","text":"before"}),
        json!({"type":"tool_use","id":"s1","name":"StructuredOutput","input":{"outcome":{}}}),
        json!({"type":"tool_use","id":"r","name":"Read","input":{"file_path":"a"}}),
        json!({"type":"tool_use","id":"s2","name":"StructuredOutput","input":{"outcome":{"form":"report","text":"draft","fields":{}}}}),
        json!({"type":"text","text":"after"}),
    ];
    if framed {
        backend.line(
            &env(0),
            br#"{"type":"stream_event","event":{"type":"message_start","message":{"id":"m"}}}"#,
            &mut up,
            &mut below,
        );
        backend.line(
            &env(0),
            br#"{"type":"stream_event","event":{"type":"content_block_start","index":4}}"#,
            &mut up,
            &mut below,
        );
    }
    for content in blocks.chunks(if split { 1 } else { blocks.len() }) {
        let record = json!({"type":"assistant","message":{"id":"m","content":content,"usage":{"input_tokens":13_u64,"output_tokens":7_u64}}});
        backend.line(&env(0), &serde_json::to_vec(&record).expect("record"), &mut up, &mut below);
    }
    if framed {
        backend.line(&env(0), br#"{"type":"stream_event","event":{"type":"message_stop"}}"#, &mut up, &mut below);
    }
    (backend, up, below)
}

#[test]
fn an_init_with_an_ungranted_built_in_fails() {
    let (_, mut up) = init(&["mcp__smith__permission_prompt", "Read"], false);
    failed(
        up.pop(),
        llm::Failure::Program { exit: None },
        b"smith: the program offers a built-in tool the run did not grant: Read",
    );
}

#[test]
fn an_init_without_a_granted_built_in_fails() {
    let (_, mut up) = init(&["mcp__smith__permission_prompt", "Read", "Glob"], true);
    failed(up.pop(), llm::Failure::Program { exit: None }, b"smith: the program lacks a granted built-in tool: Grep");
    let (backend, up) = init(&["mcp__smith__permission_prompt", "Read", "Glob", "Grep"], true);
    assert!(up.is_empty());
    assert_eq!(backend.startup.phase(), State::Running);
}

#[test]
fn a_served_sub_agent_is_listed_inspect_only() {
    let mut backend = active();
    let Some(Complete { prompt, outcome, deliver, .. }) = backend.current.request_mut() else { panic!("request") };
    prompt.served = Box::new([llm::Served::SubAgent]);
    let direct = protocol::schemas_for_contract(
        prompt,
        &backend.settings.translation.stated,
        outcome,
        deliver.as_ref(),
        backend.settings.contract_bytes,
    )
    .expect("direct schemas");
    let direct = direct.iter().find(|tool| tool.name.as_ref() == b"sub_agent").expect("direct sub_agent");
    let tools = backend.tools();
    let [tool] = tools.as_ref() else { panic!("one served sub_agent") };
    assert_eq!(tool.name.as_ref(), b"sub_agent");
    let suffix = b" On this backend a sub-agent reads only: its tools are [\"inspect\"]. Several asked in one message run side by side.";
    assert_eq!(tool.description.as_ref(), skein_lib::bytes::concat(&[&direct.description, suffix]).as_ref());
    let schema: serde_json::Value = serde_json::from_slice(&tool.input_schema).expect("schema JSON");
    assert_eq!(schema["type"], "object");
    assert_eq!(schema["properties"]["tools"]["items"]["enum"], serde_json::json!(["inspect"]));
    assert_eq!(schema["required"], serde_json::json!(["brief", "tools"]));
    for key in ["oneOf", "allOf", "anyOf"] {
        assert!(schema.get(key).is_none());
    }
    let expected = core::str::from_utf8(&direct.schema)
        .expect("direct schema UTF-8")
        .replace(r#"["inspect","modify","shell"]"#, r#"["inspect"]"#);
    assert_eq!(tool.input_schema.as_ref(), expected.as_bytes(), "only the enum changes");
    let list = mcp::json::tool_list(&tools, backend.settings.mcp.answer_bytes, backend.settings.mcp.schema_bytes)
        .expect("MCP inventory");
    let list: serde_json::Value = serde_json::from_slice(&list).expect("MCP list JSON");
    assert_eq!(list["tools"][0]["name"], "sub_agent");
    assert_eq!(list["tools"][0]["inputSchema"], schema);
    assert_eq!(list["tools"][0]["description"].as_str().expect("description").as_bytes(), tool.description.as_ref());
}

#[test]
fn an_unserved_sub_agent_is_not_listed() {
    let backend = active();
    assert!(backend.tools().iter().all(|tool| tool.name.as_ref() != b"sub_agent"));
}

#[test]
fn an_init_listing_a_served_sub_agent_is_admitted() {
    let init = br#"{"type":"system","subtype":"init","mcp_servers":[{"name":"smith","status":"connected"}],"tools":["mcp__smith__sub_agent"]}"#;
    for served in [true, false] {
        let fixtures::Harness { mut backend, mut up, mut below } = fixtures::Harness::new(active());
        let Some(Complete { prompt, .. }) = backend.current.request_mut() else { panic!("request") };
        prompt.served = if served { Box::new([llm::Served::SubAgent]) } else { Box::default() };
        fixtures::preparing(&mut backend);
        backend.line(&env(0), init, &mut up, &mut below);
        if served {
            assert!(up.is_empty());
            assert_eq!(backend.startup.phase(), State::Running);
        } else {
            failed(
                up.pop(),
                llm::Failure::Untooled,
                b"smith: the program started without smith's tools: unexpected or repeated MCP tools",
            );
            assert_eq!(backend.startup.phase(), State::Ending);
        }
    }
}

#[test]
fn the_server_keeps_only_remove_when_modify_is_granted() {
    for modify in [false, true] {
        let mut backend = active();
        let Some(Complete { prompt, .. }) = backend.current.request_mut() else { panic!("request") };
        prompt.tools = Grants { inspect: true, modify, shell: true };
        prompt.served = Box::new([llm::Served::Finish, llm::Served::Wait]);
        let expected = protocol::schemas_for_contract(
            prompt,
            &backend.settings.translation.stated,
            &smith_domain::run::outcome::OutcomeSpec {
                change: None,
                verdicts: Box::default(),
                report: None,
                failure: None,
            },
            None,
            backend.settings.contract_bytes,
        )
        .expect("schemas");
        let tools = backend.tools();
        assert_eq!(tools.len(), if modify { 3 } else { 2 });
        assert!(tools.iter().all(|tool| [b"remove".as_slice(), b"finish", b"wait"].contains(&tool.name.as_ref())));
        let remove = tools.iter().find(|tool| tool.name.as_ref() == b"remove");
        assert_eq!(remove.is_some(), modify);
        if let Some(remove) = remove {
            let descriptor = expected.iter().find(|tool| tool.name.as_ref() == b"remove").expect("remove descriptor");
            assert_eq!(remove.description, descriptor.description);
            assert_eq!(remove.input_schema, descriptor.schema);
        }
    }
}

fn host_tool(schema: &[u8]) -> llm::Served {
    llm::Served::Host(smith_domain::run::HostTool {
        reserve: false,
        name: b"host_action".as_slice().into(),
        description: b"Host action".as_slice().into(),
        schema: schema.into(),
        effect: smith_domain::run::HostEffect::Write,
        timeout: Duration::from_secs(1),
    })
}

#[test]
fn every_charter_inventory_serves_only_object_input_schemas() {
    use smith_domain::run::outcome::{ChangeSpec, FieldRule, ItemSpec, OutcomeSpec, TextSpec, VerdictRule};
    // Same text/field cap as the backend harness's max_tokens.
    const CONTRACT_VALUE_BYTES: u32 = 128;
    let empty = OutcomeSpec { change: None, verdicts: Box::default(), report: None, failure: None };
    // Exercise every final form, including the nested verdict oneOf.
    let contract = OutcomeSpec {
        change: Some(ChangeSpec {
            checks_must_pass: true,
            fields: Box::new([FieldRule {
                optional: false,
                name: b"title".as_slice().into(),
                max: CONTRACT_VALUE_BYTES,
            }]),
        }),
        verdicts: Box::new([VerdictRule {
            name: b"approved".as_slice().into(),
            text_max: CONTRACT_VALUE_BYTES,
            fields: Box::default(),
            items: ItemSpec { min: 0, max: 0, kinds: Box::default() },
        }]),
        report: Some(TextSpec { max: CONTRACT_VALUE_BYTES, fields: Box::default() }),
        failure: Some(TextSpec { max: CONTRACT_VALUE_BYTES, fields: Box::default() }),
    };
    let delivery = Some(ChangeSpec { checks_must_pass: true, fields: Box::default() });
    // Open does not offer finish; Finite does. A delivery grant is independent.
    for (served, outcome, deliver, expected_names) in [
        (
            vec![llm::Served::Wait, host_tool(br#"{"properties":{"choice":{"anyOf":[{"type":"object"}]}}}"#)],
            empty.clone(),
            None,
            vec!["wait", "host_action", "permission_prompt"],
        ),
        (
            vec![llm::Served::Wait, llm::Served::Deliver, llm::Served::Save],
            empty.clone(),
            delivery.clone(),
            vec!["wait", "deliver", "save", "permission_prompt"],
        ),
        (vec![llm::Served::Wait], contract.clone(), None, vec!["wait", "permission_prompt"]),
        (vec![llm::Served::Finish, llm::Served::Wait], empty, None, vec!["finish", "wait", "permission_prompt"]),
        (vec![llm::Served::Finish, llm::Served::Wait], contract.clone(), None, vec!["wait", "permission_prompt"]),
        (
            vec![llm::Served::Finish, llm::Served::Deliver, host_tool(b"{}")],
            contract,
            delivery,
            vec!["deliver", "host_action", "permission_prompt"],
        ),
    ] {
        let mut backend = active();
        let Some(Complete { prompt, outcome: result, deliver: grant, .. }) = backend.current.request_mut() else {
            panic!("request")
        };
        prompt.served = served.into_boxed_slice();
        *result = outcome.clone();
        *grant = deliver;
        let tools = backend.tools();
        let list = mcp::json::tool_list(&tools, backend.settings.mcp.answer_bytes, backend.settings.mcp.schema_bytes)
            .expect("inventory");
        let list: serde_json::Value = serde_json::from_slice(&list).expect("MCP list");
        assert_eq!(
            list["tools"]
                .as_array()
                .expect("tools")
                .iter()
                .map(|tool| tool["name"].as_str().expect("name"))
                .collect::<Vec<_>>(),
            expected_names
        );
        for tool in list["tools"].as_array().expect("tools") {
            assert!(tool["inputSchema"].is_object());
            for key in ["oneOf", "allOf", "anyOf"] {
                assert!(tool["inputSchema"].get(key).is_none());
            }
            assert_eq!(tool["inputSchema"]["type"], "object", "{}", tool["name"]);
        }
        let expected: serde_json::Value = serde_json::from_slice(
            &protocol::finish_schema(&outcome, backend.settings.contract_bytes).expect("finish schema"),
        )
        .expect("schema JSON");
        for tool in list["tools"].as_array().expect("tools").iter().filter(|tool| tool["name"] == "finish") {
            assert_eq!(tool["inputSchema"]["properties"]["outcome"]["oneOf"], expected["oneOf"]);
        }
        let bare = protocol::finish_schema(&outcome, backend.settings.contract_bytes).expect("finish alternatives");
        for tool in tools.iter().filter(|tool| tool.name.as_ref() == b"finish") {
            assert_eq!(
                tool.input_schema,
                mcp::json::outcome_schema(&bare, backend.settings.contract_bytes).expect("object wrapper")
            );
        }
    }
}

#[test]
fn a_host_schema_refusal_names_the_tool_at_startup() {
    let mut backend = active();
    let Some(Complete { prompt, .. }) = backend.current.request_mut() else { panic!("request") };
    prompt.served = Box::new([host_tool(br#"{"type":"string"}"#)]);
    let mut up = Queue::with_capacity(32);
    let mut below = Queue::with_capacity(64);
    backend.prepare_invocation(&env(0), &mut up, &mut below);
    failed(
        up.pop(),
        llm::Failure::Program { exit: None },
        b"smith: MCP tool input schema is not an object: host_action",
    );
    assert!(backend.startup.server().is_none());
    for request in &below {
        if let Below::Io(io::Request::Listen { .. }) = request {
            panic!("schema refusal starts no listener");
        }
    }
}

#[test]
fn queued_built_in_results_keep_their_message_owners() {
    let mut backend = active();
    fixtures::answered_completion(&mut backend);
    let mut up = Queue::with_capacity(32);
    let mut below = Queue::with_capacity(64);
    backend.line(&env(0), READ, &mut up, &mut below);
    backend.line(&env(0), RESULT, &mut up, &mut below);
    let next_call = read_record("second", "r2");
    let mut record: serde_json::Value = serde_json::from_slice(RESULT).expect("JSON");
    record["message"]["content"][0]["tool_use_id"] = serde_json::json!("r2");
    let next_result = serde_json::to_vec(&record).expect("JSON");
    backend.line(&env(0), &next_call, &mut up, &mut below);
    backend.line(&env(0), &next_result, &mut up, &mut below);
    backend.resume(&env(0), Complete::from_request(request(&backend)), &mut up, &mut below);
    completed(up.pop(), COMPLETION);
    result_id(up.pop(), COMPLETION, b"r");
    assert!(up.is_empty());
    while backend.pop_measure().is_some() {}
    let mut next = request(&backend);
    let FromDomain::Complete { owner, .. } = &mut next else { panic!("Complete") };
    *owner = Token::new(81);
    backend.resume(&env(0), Complete::from_request(next), &mut up, &mut below);
    completed(up.pop(), Token::new(81));
    result_id(up.pop(), Token::new(81), b"r2");
    assert!(up.is_empty());
}

fn completed(event: Option<ToDomain>, expected: Token) {
    let Some(ToDomain::Completed { owner, .. }) = event else { panic!("completion") };
    assert_eq!(owner, expected);
}

fn result_id(event: Option<ToDomain>, expected: Token, expected_id: &[u8]) {
    let Some(ToDomain::BuiltinResult { owner, id, .. }) = event else { panic!("builtin result") };
    assert_eq!(owner, expected);
    assert_eq!(id.as_ref(), expected_id);
}

fn failed(event: Option<ToDomain>, expected: llm::Failure, words: &[u8]) {
    let Some(ToDomain::Failed { failure, detail, .. }) = event else { panic!("failure") };
    assert_eq!(failure, expected);
    assert_eq!(detail.as_ref(), words);
}

#[test]
fn an_open_catalog_has_wait_and_refuses_unoffered_finish() {
    let mut backend = active();
    let Some(Complete { prompt, .. }) = backend.current.request_mut() else { panic!("request") };
    prompt.served = Box::new([llm::Served::Wait]);
    let tools = backend.tools();
    let [waiting] = tools.as_ref() else { panic!("one offered tool") };
    assert_eq!(waiting.name.as_ref(), b"wait");
    let mut up = Queue::with_capacity(32);
    let mut below = Queue::with_capacity(64);
    backend.line(&env(0), br#"{"type":"assistant","message":{"id":"one","content":[{"type":"tool_use","id":"f","name":"mcp__smith__finish","input":{}}]}}"#, &mut up, &mut below);
    let Some(ToDomain::Completed { completion, .. }) = up.pop() else { panic!("observed completion") };
    let [llm::Said::ToolCall { call, .. }] = completion.content.as_ref() else { panic!("one unoffered call") };
    assert_eq!(*call, llm::Decoded::Invalid { problem: llm::Problem::UnknownTool });
}

fn structured_finish(output: serde_json::Value) -> llm::Decoded {
    let mut backend = active();
    fixtures::retain_request(report_request(&backend), &mut backend);
    let mut up = Queue::with_capacity(32);
    let mut below = Queue::with_capacity(64);
    let line = serde_json::to_vec(
        &serde_json::json!({"type":"result","subtype":"success","is_error":false,"structured_output":output}),
    )
    .expect("result JSON");
    backend.line(&env(0), &line, &mut up, &mut below);
    let Some(ToDomain::Completed { completion, .. }) = up.pop() else { panic!("finish completion") };
    let mut blocks = completion.content.into_vec();
    let llm::Said::ToolCall { call, .. } = blocks.pop().expect("finish call") else { panic!("finish call") };
    assert_eq!(blocks.len(), 0);
    call
}

#[test]
fn a_wrapped_change_decodes_as_the_finish_declaration() {
    use smith_domain::run::{
        Ask,
        outcome::{Change, Declared},
    };
    assert_eq!(
        structured_finish(serde_json::json!({"outcome":{"form":"change","fields":{}}})),
        llm::Decoded::Served { ask: Ask::Finish { outcome: Declared::Change(Change { fields: Box::default() }) } }
    );
}

#[test]
fn a_wrapped_failure_decodes_as_the_finish_declaration() {
    use smith_domain::run::{
        Ask,
        outcome::{Declared, DeclaredFailure},
    };
    assert_eq!(
        structured_finish(serde_json::json!({"outcome":{"form":"failure","reason":"cannot proceed","fields":{}}})),
        llm::Decoded::Served {
            ask: Ask::Finish {
                outcome: Declared::Failure(DeclaredFailure {
                    reason: b"cannot proceed".as_slice().into(),
                    fields: Box::default()
                })
            }
        }
    );
}

#[test]
fn a_structured_result_requires_exactly_its_outcome_member() {
    for output in [
        serde_json::json!(null),
        serde_json::json!([]),
        serde_json::json!({}),
        serde_json::json!({"form":"report"}),
        serde_json::json!({"outcome":{},"extra":true}),
        serde_json::json!({"extra":true,"outcome":{}}),
    ] {
        let mut backend = active();
        fixtures::retain_request(report_request(&backend), &mut backend);
        let mut up = Queue::with_capacity(32);
        let mut below = Queue::with_capacity(64);
        let line =
            serde_json::to_vec(&serde_json::json!({"type":"result","is_error":false,"structured_output":output}))
                .expect("result JSON");
        backend.line(&env(0), &line, &mut up, &mut below);
        let Some(ToDomain::Failed { .. }) = up.pop() else { panic!("invalid wrapper fails") };
        assert_eq!(backend.startup.phase(), State::Ending);
    }
}

#[test]
fn a_no_contract_mcp_finish_unwraps_its_outcome() {
    use smith_domain::run::{
        Ask,
        outcome::{Declared, Report},
    };
    let mut backend = active();
    let Some(Complete { prompt, .. }) = backend.current.request_mut() else { panic!("request") };
    prompt.served = Box::new([llm::Served::Finish]);
    let mut up = Queue::with_capacity(32);
    let mut below = Queue::with_capacity(64);
    backend.line(&env(0), br#"{"type":"assistant","message":{"id":"open","content":[{"type":"tool_use","id":"f","name":"mcp__smith__finish","input":{"outcome":{"form":"report","text":"done","fields":{}}}}]}}"#, &mut up, &mut below);
    let Some(ToDomain::Completed { completion, .. }) = up.pop() else { panic!("MCP finish") };
    let [llm::Said::ToolCall { call, .. }] = completion.content.as_ref() else { panic!("finish") };
    assert_eq!(
        *call,
        llm::Decoded::Served {
            ask: Ask::Finish {
                outcome: Declared::Report(Report { text: b"done".as_slice().into(), fields: Box::default() })
            }
        }
    );
}

#[test]
fn a_host_combinator_is_named_before_listening() {
    for key in ["oneOf", "allOf", "anyOf"] {
        let mut backend = active();
        let Some(Complete { prompt, .. }) = backend.current.request_mut() else { panic!("request") };
        let schema = serde_json::to_vec(&serde_json::json!({"type":"object",key:[]})).expect("schema");
        prompt.served = Box::new([host_tool(&schema)]);
        let mut up = Queue::with_capacity(32);
        let mut below = Queue::with_capacity(64);
        backend.prepare_invocation(&env(0), &mut up, &mut below);
        failed(
            up.pop(),
            llm::Failure::Program { exit: None },
            b"smith: MCP tool input schema is not an object: host_action",
        );
        assert!(backend.startup.server().is_none());
    }
}

#[test]
fn launch_wraps_the_unchanged_contract_within_its_bound() {
    let mut backend = fixtures::resumable();
    fixtures::fresh_window(&mut backend);
    fixtures::retain_request(report_request(&backend), &mut backend);
    let spawn = backend.launch_spec().expect("launch");
    let flag = spawn.args.iter().position(|argument| argument.as_ref() == b"--json-schema").expect("schema flag");
    let schema: serde_json::Value = serde_json::from_slice(&spawn.args[flag + 1]).expect("schema");
    let Some(Complete { outcome, .. }) = backend.current.request() else { panic!("request") };
    let contract: serde_json::Value =
        serde_json::from_slice(&protocol::finish_schema(outcome, backend.settings.contract_bytes).expect("contract"))
            .expect("schema");
    assert_eq!(
        schema,
        serde_json::json!({"type":"object","properties":{"outcome":contract},"required":["outcome"],"additionalProperties":false})
    );
    let bound = u32::try_from(spawn.args[flag + 1].len()).expect("wrapped schema length");
    backend.settings.contract_bytes = bound;
    assert!(backend.launch_spec().is_some());
    backend.settings.contract_bytes = bound - 1;
    assert!(backend.launch_spec().is_none());
}

// Native snapshots are supplied by the file boundary, independently of the
// program's result text and the private startup files.
fn native_call(name: &str, input: serde_json::Value) -> (Backend, Queue<Below>) {
    let mut below = Queue::with_capacity(64);
    let mut backend = active();
    backend.mounts = Box::new([Mount { root: Token::new(40), host: b"/work/repo".as_slice().into(), writable: true }]);
    if let Some(Complete { prompt, .. }) = backend.current.request_mut() {
        prompt.tools = Grants { inspect: true, modify: true, shell: false };
    }
    let mut up = Queue::with_capacity(32);

    let message = serde_json::json!({"type":"assistant","message":{"id":"native","content":[
        {"type":"tool_use","id":"n","name":name,"input":input}
    ]}});
    backend.line(&env(0), &serde_json::to_vec(&message).expect("native call"), &mut up, &mut below);
    completed(up.pop(), COMPLETION);
    while backend.pop_measure().is_some() {}
    backend.resume(&env(0), Complete::from_request(request(&backend)), &mut up, &mut below);
    assert!(up.is_empty());
    if let Some(Complete { prompt, .. }) = backend.current.request_mut() {
        prompt.tools = Grants { inspect: true, modify: true, shell: false };
    }
    fixtures::connect_server(&mut backend);
    native_prompt(&mut backend, 1, "n", name, input, &mut below);
    (backend, below)
}

fn native_prompt(
    backend: &mut Backend,
    rpc: u32,
    id: &str,
    name: &str,
    input: serde_json::Value,
    below: &mut Queue<Below>,
) {
    let prompt = serde_json::json!({"jsonrpc":"2.0","id":rpc,"method":"tools/call","params":{
        "name":"permission_prompt","arguments":{"tool_name":name,"input":input,"tool_use_id":id}
    }});
    server_message(backend, &prompt, below);
    let prompt = backend.server_up.pop().expect("prompt");
    backend.permission(prompt, below);
}

fn allow_native(backend: &mut Backend, input: &serde_json::Value, below: &mut Queue<Below>) {
    let reply = fixtures::server_reply(backend, below);
    let verdict: serde_json::Value =
        serde_json::from_str(reply["result"]["content"][0]["text"].as_str().expect("text")).expect("verdict");
    assert_eq!(verdict["behavior"], "allow");
    assert_eq!(&verdict["updatedInput"], input);
}

// lifecycle_tests supplies this stated whole-file limit; oversized is one byte past it.
const NATIVE_FILE_BYTES: u32 = 128;
const OVERSIZED_FILE_BYTES: u64 = 129;

fn native_load(backend: &mut Backend, below: &mut Queue<Below>) {
    backend.load_native(below);

    let loads: Vec<_> = below
        .iter()
        .filter_map(|request| match request {
            Below::File { request, .. } => Some(request),
            Below::Io(_) => None,
        })
        .collect();
    assert_eq!(loads.len(), 1, "serialized snapshot");
    assert_eq!(
        loads[0],
        &file::Request::Load {
            owner: backend.token(Owner::Native),
            root: Token::new(40),
            path: b"a".as_slice().into(),
            max: NATIVE_FILE_BYTES,
            no_follow: false
        }
    );
    assert!(backend.owns(backend.token(Owner::Native)));
    below.clear();
}

fn native_version(event: Option<ToDomain>, owner: Token, bytes: &[u8]) {
    let Some(ToDomain::ReadVersion { owner: got, place, version }) = event else { panic!("version observation") };
    assert_eq!(got, owner);
    assert_eq!(place, smith_domain::tools::Place { root: Token::new(40), path: b"a".as_slice().into() });
    assert_eq!(version, smith_domain::tools::Version::new(skein_io::digest::digest(bytes).0));
}

fn native_result(backend: &mut Backend, error: bool, up: &mut Queue<ToDomain>, below: &mut Queue<Below>) {
    let result = serde_json::json!({"type":"user","message":{"content":[
        {"type":"tool_result","tool_use_id":"n","content":"program text","is_error":error}
    ]}});
    backend.line(&env(0), &serde_json::to_vec(&result).expect("result"), up, below);
}

#[test]
fn a_whole_native_read_snapshots_before_allow() {
    let input = serde_json::json!({"file_path":"./x/../a"});
    let (mut backend, mut below) = native_call("Read", input.clone());
    for request in below.iter().filter_map(|effect| match effect {
        Below::Io(request) => Some(request),
        Below::File { .. } => None,
    }) {
        if let io::Request::Output { .. } = request {
            panic!("no Allow before file terminal");
        }
    }
    native_load(&mut backend, &mut below);
    let mut up = Queue::with_capacity(32);
    backend.native_event(
        &env(0),
        file::Event::Loaded { owner: backend.token(Owner::Native), bytes: b"file bytes".as_slice().into() },
        &mut up,
        &mut below,
    );
    native_version(up.pop(), COMPLETION, b"file bytes");
    assert!(up.is_empty());
    allow_native(&mut backend, &input, &mut below);
}

#[test]
fn a_partial_native_read_never_snapshots_even_with_null_fields() {
    for field in ["offset", "limit"] {
        for value in [serde_json::json!(1_u32), serde_json::Value::Null] {
            let mut input = serde_json::json!({"file_path":"a"});
            input[field] = value;
            let (mut backend, mut below) = native_call("Read", input.clone());
            assert!(backend.native.is_none());
            allow_native(&mut backend, &input, &mut below);
            let mut up = Queue::with_capacity(32);
            native_result(&mut backend, false, &mut up, &mut below);
            result_id(up.pop(), COMPLETION, b"n");
            assert!(up.is_empty(), "no observation that could replace earlier knowledge");
        }
    }
}

#[test]
fn native_writes_and_edits_snapshot_after_their_results_including_errors() {
    for name in ["Write", "Edit"] {
        for error in [false, true] {
            let input = serde_json::json!({"file_path":"a"});
            let (mut backend, mut below) = native_call(name, input.clone());
            assert!(backend.native.is_none(), "no snapshot before result");
            allow_native(&mut backend, &input, &mut below);
            let mut up = Queue::with_capacity(32);
            native_result(&mut backend, error, &mut up, &mut below);
            assert!(up.is_empty(), "result waits for snapshot");
            native_load(&mut backend, &mut below);
            backend.native_event(
                &env(0),
                file::Event::Loaded { owner: backend.token(Owner::Native), bytes: b"stored bytes".as_slice().into() },
                &mut up,
                &mut below,
            );
            native_version(up.pop(), COMPLETION, b"stored bytes");
            let Some(ToDomain::BuiltinResult { text, error: got, .. }) = up.pop() else { panic!("result") };
            assert_eq!(text.as_ref(), b"program text");
            assert_eq!(got, error);
            assert!(up.is_empty());
        }
    }
}

const SNAPSHOT_ERRORS: [kernel::Error; 3] =
    [kernel::Error::NotFound, kernel::Error::Permission, kernel::Error::IsADirectory];

fn fail_native_load(backend: &mut Backend, failure: kernel::Error, up: &mut Queue<ToDomain>, below: &mut Queue<Below>) {
    native_load(backend, below);
    backend.native_event(
        &env(0),
        file::Event::Failed { owner: backend.token(Owner::Native), error: failure, committed: false, residue: None },
        up,
        below,
    );
}

#[test]
fn failed_native_read_snapshots_preserve_allow() {
    for failure in SNAPSHOT_ERRORS {
        let input = serde_json::json!({"file_path":"a"});
        let (mut backend, mut below) = native_call("Read", input.clone());
        let mut up = Queue::with_capacity(32);
        fail_native_load(&mut backend, failure, &mut up, &mut below);
        assert!(up.is_empty());
        allow_native(&mut backend, &input, &mut below);
    }
    let input = serde_json::json!({"file_path":"a"});
    let (mut backend, mut below) = native_call("Read", input.clone());
    native_load(&mut backend, &mut below);
    let mut up = Queue::with_capacity(32);
    backend.native_event(
        &env(0),
        file::Event::TooLarge { owner: backend.token(Owner::Native), size: OVERSIZED_FILE_BYTES },
        &mut up,
        &mut below,
    );
    assert!(up.is_empty());
    allow_native(&mut backend, &input, &mut below);
}

#[test]
fn failed_native_write_snapshots_preserve_result_text() {
    for failure in SNAPSHOT_ERRORS {
        let input = serde_json::json!({"file_path":"a"});
        let (mut backend, mut below) = native_call("Write", input.clone());
        allow_native(&mut backend, &input, &mut below);
        let mut up = Queue::with_capacity(32);
        native_result(&mut backend, true, &mut up, &mut below);
        fail_native_load(&mut backend, failure, &mut up, &mut below);
        let Some(ToDomain::BuiltinResult { text, error, .. }) = up.pop() else { panic!("unchanged result") };
        assert_eq!(text.as_ref(), b"program text");
        assert!(error);
        assert!(up.is_empty());
    }
}

#[test]
fn closing_settles_the_native_load_before_private_cleanup() {
    let (mut backend, mut below) = native_call("Read", serde_json::json!({"file_path":"a"}));
    native_load(&mut backend, &mut below);
    let mut up = Queue::with_capacity(32);
    let mut below = Queue::with_capacity(64);
    backend.close(&env(0), &mut up, &mut below);
    let Some(ToDomain::Cancelled { .. }) = up.pop() else { panic!("cancel terminal") };
    fixtures::settle_connected_invocation(&mut backend, &mut up, &mut below);
    assert!(!backend.closed(), "snapshot still owes its terminal");
    backend.from_io(
        &env(0),
        BelowEvent::File {
            event: file::Event::Loaded { owner: backend.token(Owner::Native), bytes: b"cancelled".as_slice().into() },
            descriptor: None,
        },
        &mut up,
        &mut below,
    );
    assert!(up.is_empty(), "cancelled snapshot teaches nothing");
    assert!(backend.closed());
}

#[test]
fn queued_native_snapshots_keep_result_order_and_message_owners() {
    let input = serde_json::json!({"file_path":"a"});
    let (mut backend, mut below) = native_call("Write", input.clone());
    allow_native(&mut backend, &input, &mut below);
    let mut second = reply_tests::call(b"second");
    second.builtin = true;
    second.owner = Some(Token::new(81));
    backend.ledger.push(second).ok().expect("second call");
    backend
        .native_writes
        .insert(
            b"second".as_slice().into(),
            smith_domain::tools::Place { root: Token::new(40), path: b"a".as_slice().into() },
        )
        .expect("second allowed write");
    let results = serde_json::json!({"type":"user","message":{"content":[
        {"type":"tool_result","tool_use_id":"n","content":"first text"},
        {"type":"tool_result","tool_use_id":"second","content":"second text","is_error":true}
    ]}});
    let mut up = Queue::with_capacity(32);
    backend.line(&env(0), &serde_json::to_vec(&results).expect("results"), &mut up, &mut below);
    assert!(up.is_empty());
    native_load(&mut backend, &mut below);
    backend.native_event(
        &env(0),
        file::Event::Loaded { owner: backend.token(Owner::Native), bytes: b"first version".as_slice().into() },
        &mut up,
        &mut below,
    );
    native_version(up.pop(), COMPLETION, b"first version");
    result_id(up.pop(), COMPLETION, b"n");
    assert!(up.is_empty(), "the second result waits behind its own snapshot");
    native_load(&mut backend, &mut below);
    backend.native_event(
        &env(0),
        file::Event::Loaded { owner: backend.token(Owner::Native), bytes: b"second version".as_slice().into() },
        &mut up,
        &mut below,
    );
    native_version(up.pop(), Token::new(81), b"second version");
    let Some(ToDomain::BuiltinResult { owner, id, text, error, .. }) = up.pop() else { panic!("second result") };
    assert_eq!(owner, Token::new(81));
    assert_eq!(id.as_ref(), b"second");
    assert_eq!(text.as_ref(), b"second text");
    assert!(error);
    assert!(up.is_empty());
}

fn server_message(backend: &mut Backend, message: &serde_json::Value, below: &mut Queue<Below>) {
    backend.startup.server_mut().expect("server").from_io(
        env(0).now,
        io::Event::Stream {
            owner: Token::new(101),
            up: skein_lib::stream::Up::Bytes(skein_lib::bytes::concat(&[
                &serde_json::to_vec(message).expect("RPC"),
                b"\n",
            ])),
        },
        &mut backend.server_up,
        below,
    );
}

fn server_call(backend: &mut Backend, id: u32, below: &mut Queue<Below>) {
    let call =
        serde_json::json!({"jsonrpc":"2.0", "id":id, "method":"tools/call", "params":{"name":"foo", "arguments":{}}});
    server_message(backend, &call, below);
    let call = backend.server_up.pop().expect("RPC");
    backend.calls.push(call).expect("held RPC");
    backend.match_calls(below);
}

fn cancel_rpc(backend: &mut Backend, id: u32, up: &mut Queue<ToDomain>, below: &mut Queue<Below>) {
    let cancel = serde_json::json!({"jsonrpc":"2.0", "method":"notifications/cancelled", "params":{"requestId":id}});
    server_message(backend, &cancel, below);
    backend.server_events(&env(0), up, below);
}

fn no_mcp_output(below: &Queue<Below>) {
    assert!(
        !below.iter().any(|effect| match effect {
            Below::Io(io::Request::Output { stream, .. }) => *stream == Token::new(201),
            Below::Io(_) | Below::File { .. } => false,
        }),
        "MCP writes nothing"
    );
}

fn server_result(backend: &mut Backend, id: &[u8], up: &mut Queue<ToDomain>, below: &mut Queue<Below>) {
    let mut next = request(backend);
    let FromDomain::Complete { prompt, .. } = &mut next else { panic!("complete") };
    prompt.messages = Box::new([llm::Message { role: llm::Role::User, content: Box::new([reply_tests::result(id)]) }]);
    backend.resume(&env(0), Complete::from_request(next), up, below);
}

fn after_partial_result() -> (Backend, Queue<Below>) {
    let input = serde_json::json!({"file_path":"a", "limit":1_u32});
    let (mut backend, mut below) = native_call("Read", input.clone());
    allow_native(&mut backend, &input, &mut below);
    let mut up = Queue::with_capacity(32);
    native_result(&mut backend, false, &mut up, &mut below);
    server_call(&mut backend, 2, &mut below);
    (backend, below)
}

#[test]
fn an_owned_remove_result_reaches_its_mcp_caller() {
    use smith_domain::tools::Outcome;
    let mut below = Queue::with_capacity(64);
    for (outcome, expected, error) in [
        (Outcome::Removed, "removed", false),
        (Outcome::NotRead, "read the file whole", true),
        (Outcome::Stale, "file changed", true),
    ] {
        let mut backend = active();
        let mut call = reply_tests::call(b"owned");
        call.name = b"foo".as_slice().into();
        backend.ledger.push(call).ok().expect("owned call");
        fixtures::connect_server(&mut backend);
        server_call(&mut backend, 1, &mut below);
        let mut next = request(&backend);
        let FromDomain::Complete { prompt, .. } = &mut next else { panic!("complete") };
        prompt.messages = Box::new([llm::Message {
            role: llm::Role::User,
            content: Box::new([llm::Block::ToolResult {
                id: b"owned".as_slice().into(),
                result: llm::Returned::Owned { outcome },
            }]),
        }]);
        backend.resume(&env(0), Complete::from_request(next), &mut Queue::with_capacity(32), &mut below);
        let reply = fixtures::server_reply(&mut backend, &mut below);
        assert!(reply["result"]["content"][0]["text"].as_str().expect("result text").contains(expected));
        assert_eq!(reply["result"]["isError"], error);
    }
}

#[test]
fn an_mcp_successor_may_arrive_before_its_next_assistant_record() {
    let (mut backend, mut below) = after_partial_result();
    let mut up = Queue::with_capacity(32);
    assert_eq!(backend.calls.len(), 1, "RPC waits for its next assistant record");
    backend.line(&env(0), br#"{"type":"assistant","message":{"id":"next-message","content":[{"type":"tool_use","id":"next","name":"mcp__smith__foo","input":{}}]}}"#,
        &mut up, &mut below);
    assert!(backend.calls.is_empty(), "the announcement correlates the RPC");
    completed(up.pop(), COMPLETION);
    let mut next = request(&backend);
    let FromDomain::Complete { prompt, .. } = &mut next else { panic!("complete") };
    prompt.messages = Box::new([llm::Message {
        role: llm::Role::User,
        content: Box::new([llm::Block::ToolResult {
            id: b"next".as_slice().into(),
            result: llm::Returned::Text { text: b"found".as_slice().into(), error: false, replay: None },
        }]),
    }]);
    backend.resume(&env(0), Complete::from_request(next), &mut up, &mut below);
    let reply = fixtures::server_reply(&mut backend, &mut below);
    assert_eq!(reply["id"], 2_u32);
    assert_eq!(reply["result"]["content"][0]["text"], "found");
    assert_eq!(reply["result"]["isError"], false);
}

#[test]
fn an_unannounced_mcp_successor_is_refused_when_the_turn_ends() {
    let (mut backend, mut below) = after_partial_result();
    let mut up = Queue::with_capacity(32);
    assert_eq!(backend.calls.len(), 1);
    backend.line(&env(0), br#"{"type":"result","is_error":false}"#, &mut up, &mut below);
    assert!(backend.calls.is_empty());
    let reply = fixtures::server_reply(&mut backend, &mut below);
    assert_eq!(reply["result"]["isError"], true);
    assert_eq!(reply["result"]["content"][0]["text"], "smith: this call was not in the model's message");
}

#[test]
fn cancelling_a_held_call_leaves_room_for_the_next_one() {
    let (mut backend, mut below) = after_partial_result();
    let mut up = Queue::with_capacity(32);
    let bound = u32::from(backend.settings.mcp.calls);
    for id in 3..=bound + 1 {
        server_call(&mut backend, id, &mut below);
    }
    assert_eq!(backend.calls.len(), bound);
    cancel_rpc(&mut backend, 2, &mut up, &mut below);
    assert_eq!(backend.calls.len(), bound - 1);
    no_mcp_output(&below);
    server_call(&mut backend, bound + 2, &mut below);
    assert_eq!(backend.calls.len(), bound);
    backend.line(&env(0), br#"{"type":"assistant","message":{"id":"next-message","content":[{"type":"tool_use","id":"next","name":"mcp__smith__foo","input":{}}]}}"#,
        &mut up, &mut below);
    completed(up.pop(), COMPLETION);
    server_result(&mut backend, b"next", &mut up, &mut below);
    let reply = fixtures::server_reply(&mut backend, &mut below);
    assert_eq!(reply["id"], 3_u32, "the first live request kept its place");
    assert_eq!(reply["result"]["content"][0]["text"], "done");
}

#[test]
fn cancelling_a_matched_call_drops_its_result_and_does_not_match_again() {
    let mut backend = active();
    let mut up = Queue::with_capacity(32);
    let mut below = Queue::with_capacity(64);
    fixtures::connect_server(&mut backend);
    server_call(&mut backend, 1, &mut below);
    backend.line(&env(0), br#"{"type":"assistant","message":{"id":"first","content":[{"type":"tool_use","id":"old","name":"mcp__smith__foo","input":{}}]}}"#,
        &mut up, &mut below);
    completed(up.pop(), COMPLETION);
    while backend.pop_measure().is_some() {}
    let entry = backend.ledger.get_mut(0).expect("correlated call");
    assert!(entry.rpc.is_some());
    entry.answer = Some(mcp::Answer::Text(b"retained answer".as_slice().into()));

    cancel_rpc(&mut backend, 1, &mut up, &mut below);
    let entry = backend.ledger.get(0).expect("retired call");
    assert!(entry.rpc.is_none() && entry.answer.is_none() && entry.answered);
    server_result(&mut backend, b"old", &mut up, &mut below);
    no_mcp_output(&below);
    server_call(&mut backend, 2, &mut below);
    assert_eq!(backend.calls.len(), 1, "must wait for the next message's call");
    backend.line(&env(0), br#"{"type":"assistant","message":{"id":"second","content":[{"type":"tool_use","id":"next","name":"mcp__smith__foo","input":{}}]}}"#,
        &mut up, &mut below);
    completed(up.pop(), COMPLETION);
    server_result(&mut backend, b"next", &mut up, &mut below);
    let reply = fixtures::server_reply(&mut backend, &mut below);
    assert_eq!(reply["id"], 2_u32);
    assert_eq!(reply["result"]["content"][0]["text"], "done");
}

fn read_record(message: &str, call: &str) -> Vec<u8> {
    let mut record: serde_json::Value = serde_json::from_slice(READ).expect("JSON");
    record["message"]["id"] = serde_json::json!(message);
    record["message"]["content"][0]["id"] = serde_json::json!(call);
    serde_json::to_vec(&record).expect("JSON")
}

// Synthetic backend records exercise the permission contract; they are not a live transcript.
fn read_turn(paths: &[&str]) -> (Backend, Queue<ToDomain>, Queue<Below>) {
    let mut backend = active();
    backend.mounts = Box::new([Mount { root: Token::new(40), host: b"/work/repo".as_slice().into(), writable: false }]);
    let content: Vec<_> = paths.iter().enumerate().map(|(index, path)| {
        serde_json::json!({"type":"tool_use","id":index.to_string(),"name":"Read","input":{"file_path":path}})
    }).collect();
    let record = serde_json::json!({"type":"assistant","message":{"id":"reads","content":content}});
    let mut up = Queue::with_capacity(32);
    let mut below = Queue::with_capacity(64);
    backend.line(&env(0), &serde_json::to_vec(&record).expect("calls"), &mut up, &mut below);
    completed(up.pop(), COMPLETION);
    while backend.pop_measure().is_some() {}
    let mut next = request(&backend);
    let FromDomain::Complete { prompt, .. } = &mut next else { panic!("Complete") };
    prompt.tools = Grants { inspect: true, modify: false, shell: false };
    backend.resume(&env(0), Complete::from_request(next), &mut up, &mut below);
    fixtures::connect_server(&mut backend);
    (backend, up, below)
}

#[test]
fn cancelling_a_held_prompt_does_not_release_its_builtin() {
    let (mut backend, mut up, mut below) = read_turn(&["/outside", "/outside"]);
    let input = serde_json::json!({"file_path":"/outside"});
    let permitted = backend.permitted_message;
    backend.permitted_message = 0;
    native_prompt(&mut backend, 1, "0", "Read", input.clone(), &mut below);
    assert_eq!(backend.calls.len(), 1, "the prompt waits for permission");
    cancel_rpc(&mut backend, 1, &mut up, &mut below);
    assert!(backend.calls.is_empty());
    no_mcp_output(&below);
    native_prompt(&mut backend, 2, "1", "Read", input, &mut below);
    backend.permitted_message = permitted;
    backend.match_calls(&mut below);
    assert!(!backend.ledger.get(0).expect("first built-in").prompted);
    assert!(backend.ledger.get(1).expect("second built-in").prompted);
    assert_eq!(fixtures::server_reply(&mut backend, &mut below)["id"], 2_u32);
}

#[test]
fn cancelling_a_prompt_waiting_on_a_native_snapshot_discards_the_load() {
    let (mut backend, mut up, mut below) = read_turn(&["a", "/outside"]);
    native_prompt(&mut backend, 1, "0", "Read", serde_json::json!({"file_path":"a"}), &mut below);
    native_load(&mut backend, &mut below);
    cancel_rpc(&mut backend, 1, &mut up, &mut below);
    let entry = backend.ledger.get(0).expect("retired built-in");
    assert!(entry.rpc.is_none() && entry.answer.is_none() && entry.answered);
    assert!(backend.native.is_some(), "the submitted load must settle");
    native_prompt(&mut backend, 2, "1", "Read", serde_json::json!({"file_path":"/outside"}), &mut below);
    assert_eq!(backend.calls.len(), 1);
    no_mcp_output(&below);
    backend.native_event(
        &env(0),
        file::Event::Loaded { owner: backend.token(Owner::Native), bytes: b"ignored".as_slice().into() },
        &mut up,
        &mut below,
    );
    assert!(up.is_empty(), "a cancelled read teaches nothing");
    assert!(backend.native.is_none() && backend.calls.is_empty());
    assert_eq!(fixtures::server_reply(&mut backend, &mut below)["id"], 2_u32);
    no_mcp_output(&below);
}

fn read_results(
    backend: &mut Backend,
    words: &[&str],
    error: bool,
    up: &mut Queue<ToDomain>,
    below: &mut Queue<Below>,
) {
    let content: Vec<_> = words.iter().enumerate().map(|(index, text)| {
        serde_json::json!({"type":"tool_result","tool_use_id":index.to_string(),"content":text,"is_error":error})
    }).collect();
    let record = serde_json::json!({"type":"user","message":{"content":content}});
    backend.line(&env(0), &serde_json::to_vec(&record).expect("results"), up, below);
    for (index, word) in words.iter().enumerate() {
        let Some(ToDomain::BuiltinResult { owner, id, text, error: got, .. }) = up.pop() else {
            panic!("recorded result")
        };
        assert_eq!(owner, COMPLETION);
        assert_eq!(id.as_ref(), index.to_string().as_bytes());
        assert_eq!(text.as_ref(), word.as_bytes());
        assert_eq!(got, error);
    }
    assert!(up.is_empty(), "one result for each read");
}

#[test]
fn several_native_read_denials_keep_their_permission_reasons_in_results() {
    let paths = ["/outside/a", "/work/repo/.git/config", "/elsewhere/b", "/work/repo/../c"];
    let words = [
        "path is outside the workspace: /outside/a",
        "git directory is protected",
        "path is outside the workspace: /elsewhere/b",
        "path is outside the workspace: /work/repo/../c",
    ];
    let (mut backend, mut up, mut below) = read_turn(&paths);
    for (index, path) in paths.iter().enumerate() {
        native_prompt(
            &mut backend,
            u32::try_from(index).expect("fixture id") + 1,
            &index.to_string(),
            "Read",
            serde_json::json!({"file_path":path}),
            &mut below,
        );
        let reply = fixtures::server_reply(&mut backend, &mut below);
        let verdict: serde_json::Value =
            serde_json::from_str(reply["result"]["content"][0]["text"].as_str().expect("text")).expect("verdict");
        assert_eq!(verdict["behavior"], "deny");
        assert_eq!(verdict["message"], words[index]);
        assert!(backend.native.is_none(), "a denied read takes no snapshot");
    }
    read_results(&mut backend, &words, true, &mut up, &mut below);
}

#[test]
fn several_native_reads_in_one_turn_allow_read_only_reviewer_mounts() {
    let paths = ["ci.yml", "CONTRIBUTING.md", "changes/2.md", "changes/3.md"];
    let (mut backend, mut up, mut below) = read_turn(&paths);
    for (index, path) in paths.iter().enumerate() {
        let input = serde_json::json!({"file_path":path});
        native_prompt(
            &mut backend,
            u32::try_from(index).expect("fixture id") + 1,
            &index.to_string(),
            "Read",
            input.clone(),
            &mut below,
        );
        assert!(backend.native.is_some(), "whole reads snapshot before allow");
        backend.load_native(&mut below);
        backend.native_event(
            &env(0),
            file::Event::Loaded { owner: backend.token(Owner::Native), bytes: b"review text".as_slice().into() },
            &mut up,
            &mut below,
        );
        let Some(ToDomain::ReadVersion { owner, place, .. }) = up.pop() else { panic!("version") };
        assert_eq!(owner, COMPLETION);
        assert_eq!(place.path.as_ref(), path.as_bytes());
        allow_native(&mut backend, &input, &mut below);
    }
    read_results(&mut backend, &["ci", "contributing", "change two", "change three"], false, &mut up, &mut below);
}

#[test]
fn only_allowed_successful_background_bash_results_carry_task_metadata() {
    use serde_json::json;
    use skein_lib::Duration;
    for (background, granted, error, id, timeout) in [
        (true, true, false, Some("b1"), Some(123_u64)),
        (true, true, false, None, None),
        (false, true, false, Some("foreground"), None),
        (true, true, true, Some("error"), None),
        (true, false, false, Some("denied"), None),
    ] {
        let mut backend = active();
        let mut up = Queue::with_capacity(32);
        let mut below = Queue::with_capacity(64);
        let mut input = json!({"command":"make test\nsecond line", "run_in_background":background});
        if let Some(timeout) = timeout {
            input["timeout"] = json!(timeout);
            input["description"] = json!(alloc::format!("{}é", "x".repeat(255)));
        }
        let assistant = json!({"type":"assistant","message":{"id":"a","content":[{"type":"tool_use","id":"cmd","name":"Bash","input":input}]}});
        backend.line(&env(1), &serde_json::to_vec(&assistant).expect("assistant"), &mut up, &mut below);
        completed(up.pop(), COMPLETION);
        let mut next = request(&backend);
        let FromDomain::Complete { prompt, .. } = &mut next else { panic!("Complete") };
        prompt.tools.shell = granted;
        backend.resume(&env(2), Complete::from_request(next), &mut up, &mut below);
        fixtures::connect_server(&mut backend);
        native_prompt(&mut backend, 1, "cmd", "Bash", input, &mut below);
        let mut result = json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"cmd","content":"reported","is_error":error}]}});
        if let Some(id) = id {
            result["tool_use_result"] = json!({"backgroundTaskId":id});
        }
        let at = env(3);
        backend.line(&at, &serde_json::to_vec(&result).expect("result"), &mut up, &mut below);
        let Some(ToDomain::BuiltinResult { background: got, error: got_error, .. }) = up.pop() else {
            panic!("built-in result")
        };
        assert_eq!(got_error, error);
        if background && granted && !error {
            let got = got.expect("successful background result");
            assert_eq!(got.task_id.as_deref(), id.map(str::as_bytes));
            if let Some(timeout) = timeout {
                assert_eq!(got.description.as_deref(), Some([b'x'; 255].as_slice()));
                assert_eq!(got.until, at.now.saturating_add(Duration::from_millis(timeout)));
            } else {
                assert!(got.description.is_none());
                assert_eq!(got.fallback.as_ref(), b"make test");
                assert_eq!(got.until, at.now.saturating_add(Duration::from_secs(30 * 60)));
            }
        } else {
            assert!(got.is_none());
        }
        backend.line(
            &env(4),
            br#"{"type":"system","subtype":"task_notification","task_id":false}"#,
            &mut up,
            &mut below,
        );
        assert!(up.is_empty(), "a malformed notice is not a failure or a task terminal");
    }
}
