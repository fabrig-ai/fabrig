//! Take spelling and playback across script sources (protocol/setup/playground.md, 4 and 9).
use super::*;

fn taking() -> Value {
    json!({"lines":[{"take":"pull","before":"pull request #","after":" opened"},
        {"call":"read_pull","arguments":{"number":"{{#pull}}"}}],"finish":"tool_calls","tokens":1})
}

#[test]
fn standalone_and_given_documents_read_take_lines() {
    let value = taking();
    let d = crate::read::document(&serde_json::to_vec(&value).unwrap()).unwrap();
    let checked = turn::into_skein(turn::Turn::read_script(&d, 0, &Path::root(), Some(1)).unwrap());
    assert_eq!(
        checked.lines.first(),
        Some(&api::Line::Take {
            name: b"pull".as_slice().into(),
            before: b"pull request #".as_slice().into(),
            after: b" opened".as_slice().into(),
            source: api::TakeSource::Conversation,
        })
    );
    let mut document = llm_document();
    document["otherwise"] = json!([value]);
    let given = json!({"otherwise":[taking()]});
    let bytes = serde_json::to_vec(&document).unwrap();
    for scripts in [None, Some(serde_json::to_vec(&given).unwrap())] {
        let document = llm::Document::decode_with_scripts(&bytes, scripts.as_deref()).unwrap();
        let answer = answer(&document, 23, query(b"", b"pull request #7 opened"));
        assert_call(&answer, b"read_pull", br#"{"number":7}"#);
    }
}

#[test]
fn embedded_takes_use_the_conversation_by_default() {
    let mut document = demo::fixture();
    document["scripts"]["otherwise"] = json!([taking()]);
    let document = demo::read(&document).unwrap().unwrap();
    let answer = answer(&document, 23, query(b"", b"pull request #7 opened"));
    assert_call(&answer, b"read_pull", br#"{"number":7}"#);
}

fn assert_call(answer: &api::Answer, tool: &[u8], args: &[u8]) {
    let Some(api::Part::ToolCall { name, arguments, .. }) = answer.parts.first() else { panic!("call") };
    assert_eq!(name.as_ref(), tool);
    assert_eq!(arguments.as_ref(), args);
    assert_eq!(answer.parts.len(), 1);
}

#[test]
fn both_readers_play_the_same_system_take_at_zero_pace() {
    let script = json!({
        "cue":"widget brief", "pace":{"reply_ms":0},
        "inputs":[{"cue":"Read it", "turn":1}, {"cue":"", "turn":0}],
        "turns":["wrong turn", {"lines":[
            {"take":"task", "before":"[This task: ", "after":",", "source":"system"},
            {"call":"read_task", "arguments":{"number":"{{#task}}"}}
        ], "finish":"tool_calls", "tokens":1}]
    });
    let cued = json!([script]);
    let pace = json!({"reply_ms":{"min":1200, "max":1500}});
    let mut embedded = demo::fixture();
    embedded["scripts"]["cued"] = cued.clone();
    embedded["scripts"]["pace"] = pace.clone();
    let mut standalone = llm_document();
    standalone["cued"] = cued;
    standalone["pace"] = pace;
    let embedded = demo::read(&embedded).unwrap().unwrap();
    let standalone = llm::Document::decode(&serde_json::to_vec(&standalone).unwrap()).unwrap();
    for document in [embedded, standalone] {
        let answer = scripts::call(
            &document,
            query(b"widget brief\n[This task: 123, in project 1]", b"Read it\n[This task: 456, in project 1]"),
        )
        .expect("the input-selected reply is due without advancing time");
        assert_eq!(answer.finish, api::Finish::ToolCalls);
        assert_call(&answer, b"read_task", br#"{"number":123}"#);
    }
}

#[test]
fn take_document_refusals_name_the_turn() {
    for (take, expected) in [
        (json!({"take":"pull","before":"","after":" opened"}), "otherwise[0].lines[0].before: must be non-empty\n"),
        (
            json!({"take":"pull","before":"pull request #","after":""}),
            "otherwise[0].lines[0].after: must be non-empty\n",
        ),
        (json!({"take":"bad-name","before":"<","after":">"}), "otherwise[0]: invalid turn\n"),
        (json!({"take":"pull","before":"<"}), "otherwise[0].lines[0].after: missing\n"),
        (json!({"take":1,"before":"<","after":">"}), "otherwise[0].lines[0].take: wrong value kind\n"),
        (
            json!({"take":"pull","before":"<","after":">","source":"conversation"}),
            "otherwise[0].lines[0].source: expected system\n",
        ),
        (
            json!({"take":"pull","before":"<","after":">","source":null}),
            "otherwise[0].lines[0].source: wrong value kind\n",
        ),
        (
            json!({"take":"pull","before":"<","after":">","text":"mixed"}),
            "otherwise[0].lines[0]: expected take, before and after alone\n",
        ),
    ] {
        let mut document = llm_document();
        document["otherwise"] = json!([{"lines":[take],"finish":"stop","tokens":1}]);
        let error = llm::Document::decode(&serde_json::to_vec(&document).unwrap()).unwrap_err();
        assert_eq!(error.line().as_ref(), expected.as_bytes());
        let embedded = json!({"asked":[], "otherwise":document["otherwise"]});
        let error = crate::demo::decode_scripts(&serde_json::to_vec(&embedded).unwrap()).unwrap_err();
        assert_eq!(error.line().as_ref(), format!("demo.{expected}").as_bytes());
    }
}
