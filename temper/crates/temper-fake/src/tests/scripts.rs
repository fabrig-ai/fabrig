//! Given scripts and strict coverage (protocol/setup/playground.md, document form).
use super::*;

fn decode(value: &Value, scripts: &Value) -> llm::Document {
    llm::Document::decode_with_scripts(
        &serde_json::to_vec(value).expect("document JSON"),
        Some(&serde_json::to_vec(scripts).expect("scripts JSON")),
    )
    .expect("given scripts")
}

#[test]
fn given_scripts_replace_all_document_scripts_before_checks() {
    let mut value = llm_document();
    value["cued"] = json!([{"cue":"Plan a farewell line for hello.","turns":["Farewell."]}]);
    value["asked"] = json!([{"cue":"old request","turns":["old answer"]}]);
    let given = decode(
        &value,
        &json!({
            "cued":[{"cue":"Plan the widget","turns":["Planned."]}],
            "asked":[{"cue":"new request","turns":["Asked."]}],
            "otherwise":["Given fallback."]
        }),
    );
    for (system, request, text) in [
        ("Plan the widget", "", "Planned."),
        ("", "new request", "Asked."),
        ("Plan a farewell line for hello.", "old request", "Given fallback."),
    ] {
        let result = answer(&given, 23, query(system.as_bytes(), request.as_bytes()));
        assert_eq!(result.parts.as_ref(), &[api::Part::Text { text: text.as_bytes().into() }]);
    }
    // Replaced members are not checked; absent replacement members are empty, not inherited.
    value["asked"] = json!("not a script list");
    let given = decode(&value, &json!({"cued":[{"cue":"Plan the widget","turns":["Planned."]}]}));
    assert_eq!(
        answer(&given, 23, query(b"Plan the widget", b"")).parts.as_ref(),
        &[api::Part::Text { text: b"Planned.".as_slice().into() }],
    );
    let miss = call(&given.with_strict(true), query(b"Plan a farewell line for hello.", b"old request"))
        .expect_err("no inherited scripts or fallback");
    assert_eq!(miss.report.code.as_ref(), b"no_script");
}

#[test]
fn given_scripts_use_document_checks_and_allow_empty_otherwise() {
    let mut value = llm_document();
    value["otherwise"] = json!([]);
    llm::Document::decode(&serde_json::to_vec(&value).expect("JSON")).expect("empty document fallback");
    for given in [json!({}), json!({"otherwise":[]})] {
        let document = decode(&value, &given).with_strict(true);
        assert_eq!(
            call(&document, query(b"", b"unmatched")).expect_err("empty fallback").report.code.as_ref(),
            b"no_script"
        );
    }
    for (given, expected) in [
        (json!({"mystery":[]}), "mystery: unknown member\n"),
        (json!({"pace":{"reply_ms":12}}), "pace: unknown member\n"),
        (json!({"cued":[{"cue":"x","turns":[]}]}), "cued[0].turns: must be non-empty\n"),
        (
            json!({"asked":[{"cue":"x","turns":["yes"],"inputs":[{"cue":"","turn":1}]}]}),
            "asked[0].inputs[0].turn: must index this script's turns\n",
        ),
        (
            json!({"otherwise":[{"lines":[{"pieces":[{"text":"held","hold":"gate"}]}],"finish":"stop","tokens":1}]}),
            "control: required when a piece has a hold\n",
        ),
    ] {
        let error = llm::Document::decode_with_scripts(
            &serde_json::to_vec(&value).expect("document JSON"),
            Some(&serde_json::to_vec(&given).expect("scripts JSON")),
        )
        .expect_err("document checks apply to given scripts");
        assert_eq!(error.line().as_ref(), expected.as_bytes());
    }
}

#[test]
fn invalid_script_ranges_name_the_nested_member() {
    for (range, suffix) in [
        (json!({"min":2,"max":1}), "max: must be at least min\n"),
        (json!({"min":0,"max":PACE_MAX_MS + 1}), "max: past its bound\n"),
        (json!({"min":PACE_MAX_MS + 1,"max":PACE_MAX_MS}), "min: past its bound\n"),
        (json!({"min":0,"max":1,"other":0}), "other: unknown member\n"),
        (json!({"min":0}), "max: missing\n"),
        (json!({"min":0,"max":1.5}), "max: past its bound\n"),
    ] {
        let script = json!([{"cue":"request", "turns":["answer"], "pace":{"reply_ms":range}}]);
        let embedded = json!({"asked": script, "otherwise": ["fallback"]});
        let error = crate::demo::decode_scripts(&serde_json::to_vec(&embedded).unwrap()).unwrap_err();
        let mut standalone = llm_document();
        standalone["asked"] = script;
        assert_eq!(error.line().as_ref(), format!("demo.asked[0].pace.reply_ms.{suffix}").as_bytes());
        let error = llm::Document::decode(&serde_json::to_vec(&standalone).unwrap()).unwrap_err();
        assert_eq!(error.line().as_ref(), format!("asked[0].pace.reply_ms.{suffix}").as_bytes());
    }
}

#[test]
fn standalone_accepts_both_cue_groups_at_the_bound() {
    let mut value = llm_document();
    let group: Vec<_> = (0..SCRIPT_BOUND).map(|i| json!({"cue":i.to_string(), "turns":["answer"]})).collect();
    // Standalone bounds each group independently and allows a cue in both groups.
    value["asked"] = json!(group);
    value["cued"] = json!(group);
    value["otherwise"] = json!([]);
    let checked = llm::Document::decode(&serde_json::to_vec(&value).unwrap()).unwrap();
    assert_eq!(checked.asked().len(), SCRIPT_BOUND);
    assert_eq!(checked.domain(23).scripts().len(), SCRIPT_BOUND * 2);
}

pub(super) fn call(document: &llm::Document, query: api::Query) -> Result<api::Answer, api::Failure> {
    let configuration = llm::configuration(document, b"key", 23);
    let mut domain = configuration.domain;
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: configuration.limits };
    let mut out = Queue::uncapped();
    skein_fake_llm_domain::step(
        &mut domain,
        &env,
        skein_fake_llm_domain::Event::Call { reply_to: ReplyTo::new(Token::new(1)), call: Token::new(2), query },
        &mut out,
    );
    skein_fake_llm_domain::fire(&mut domain, &env, &mut out);
    let Some(skein_fake_llm_domain::Request::Reply { result, .. }) = out.pop() else {
        panic!("one whole reply");
    };
    result
}

#[test]
fn strict_document_fails_when_a_script_runs_out() {
    let document = decode(&llm_document(), &json!({"cued":[{"cue":"Plan the widget","turns":["Planned."]}]}));
    let mut query = query(b"Plan the widget", b"Build it");
    call(&document, query.clone()).expect("first scripted turn");
    let mut history = query.messages.into_vec();
    history.push(api::Message {
        role: api::Role::Assistant,
        parts: Box::new([api::Part::Text { text: b"Planned.".as_slice().into() }]),
    });
    history.push(api::Message {
        role: api::Role::User,
        parts: Box::new([api::Part::Text { text: b"Continue".as_slice().into() }]),
    });
    query.messages = history.into_boxed_slice();
    call(&document, query.clone()).expect("strict is off by default");
    let document = document.with_strict(true);
    assert!(document.limits().strict);
    let failure = call(&document, query).expect_err("strict exhausted script");
    assert_eq!(failure.error, api::Error::InvalidRequest);
    assert_eq!(failure.report.code.as_ref(), b"no_script");
    assert!(failure.message.starts_with(b"no script answers: past the 1 turns"));
}

#[test]
fn joined_cued_and_asked_concatenate_in_source_order() {
    let document = serde_json::to_vec(&llm_document()).expect("model");
    let mut joined = llm::ScriptJoin::empty();
    let first = json!({
        "cued":[{"cue":"first","turns":["a"],"pace":{"reply_ms":{"min":0,"max":12}}}],
        "asked":[{"cue":"request one","turns":["one"]}]
    });
    joined.push(&document, &serde_json::to_vec(&first).unwrap()).expect("first");
    joined
        .push(
            &document,
            br#"{"cued":[{"cue":"second","turns":["b"]}],"asked":[{"cue":"request two","turns":["two"]}]}"#,
        )
        .expect("second");
    let value: Value = serde_json::from_slice(&joined.into_bytes()).expect("joined JSON");
    assert_eq!(value["cued"], json!([first["cued"][0], {"cue":"second","turns":["b"]}]));
    assert_eq!(value["asked"], json!([first["asked"][0], {"cue":"request two","turns":["two"]}]));
}
#[test]
fn joined_otherwise_last_present_wins_and_absence_keeps_it() {
    let document = serde_json::to_vec(&llm_document()).expect("model");
    let mut joined = llm::ScriptJoin::empty();
    joined.push(&document, br#"{"otherwise":["old"]}"#).expect("first");
    joined.push(&document, br#"{"otherwise":["new"]}"#).expect("replacement");
    joined.push(&document, b"{}").expect("absent");
    let value: Value = serde_json::from_slice(&joined.into_bytes()).expect("joined JSON");
    assert_eq!(value["otherwise"], json!(["new"]));
}
#[test]
fn script_join_checks_each_source_and_the_running_join() {
    let document = serde_json::to_vec(&llm_document()).expect("model");
    let mut joined = llm::ScriptJoin::empty();
    let source = br#"{"cued":[{"cue":"same","turns":["yes"]}]}"#;
    joined.push(&document, source).expect("first");
    let duplicate = joined.push(&document, source).expect_err("joint cues must be unique");
    assert_eq!(duplicate.line().as_ref(), b"cued[1].cue: must be unique\n");
    let invalid = joined.push(&document, br#"{"unknown":[]}"#).expect_err("unknown member");
    assert_eq!(invalid.line().as_ref(), b"unknown: unknown member\n");
    let value: Value = serde_json::from_slice(&joined.into_bytes()).expect("previous join intact");
    assert_eq!(value["cued"], json!([{"cue":"same","turns":["yes"]}]));
}
