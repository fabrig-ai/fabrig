//! Scripted-provider checks over typed world configuration.
use super::{PACE_MAX_MS, SCRIPT_BOUND};
use crate::{demo, llm};
use jig_protocol_config::{self as config, Path};
use serde_json::{Value, json};
use skein_fake_llm_domain::api::{self, Finish, Message, Part, Role};
use skein_lib::{Duration, Env, Queue, ReplyTo, Time, Token, Wall};
use smith_domain_run::{self as run, charter};

type Row = (Vec<(&'static str, Option<Value>)>, &'static str);

pub(super) fn fixture() -> Value {
    let mut d: Value = serde_json::from_slice(temper_service_core::startup::OWNED.as_bytes()).unwrap();
    d["world_providers"] = temper_agent_fixtures::providers::stock();
    d["world_providers"]["providers"].as_array_mut().unwrap().truncate(1);
    d["world_providers"]["endpoints"].as_array_mut().unwrap().truncate(1);
    d["world_providers"]["endpoints"].as_array_mut().unwrap().push(json!({
        "name":"demo", "number":3, "dialect":3, "provider":"demo",
        "address":{"socket":"127.0.0.1:8370"}, "transport":"plaintext", "headers":[],
        "connect_ms":10000, "handshake_ms":10000
    }));
    d["world_providers"]["providers"].as_array_mut().unwrap().push(json!({
        "name":"demo", "number":3, "endpoint":"demo", "sources":{"keys":true}
    }));
    d["scripts"] = json!({
        "listen":{"socket":"127.0.0.1:8370"}, "provider":3, "key":"demo/llm.key",
        "asked":[{"cue":"Add CSV export to widget","turns":["Export CSV",{
            "lines":[{"text":"Done"}],"finish":"stop","tokens":1
        }]}],"otherwise":["demo model"]});
    d
}
fn member(d: &skein_json::Document, at: u32, name: &[u8]) -> u32 {
    config::read::Object::new(d, at).unwrap().member(d, name).unwrap()
}
fn engine(value: &Value, document: &skein_json::Document, directories: &config::Directories) -> config::Engine {
    let given = temper_engine_service_stock::stock::Given::Stock
        .with_providers(temper_agent_fixtures::providers::values(&value["world_providers"]), Box::new([]));
    temper_engine_service_startup::startup::engine_with(document, member(document, 0, b"engine"), directories, &given)
        .unwrap()
}
pub(super) fn read(value: &Value) -> Result<Option<llm::Document>, crate::Refusal> {
    let bytes = serde_json::to_vec(value).unwrap();
    let d = config::document(&bytes, &config::DocumentLimits { bytes: 1 << 20, tokens: 1 << 20, depth: 32 }).unwrap();
    let directories = config::Directories::given(b"/config", b"/data", b"/cache").unwrap();
    let engine = engine(value, &d, &directories);
    let app = member(&d, 0, b"application");
    let mut ps = config::Problems::empty();
    let mut listeners: Vec<_> = [b"clients".as_slice(), b"webhooks"]
        .iter()
        .map(|name| {
            let at = member(&d, member(&d, app, name), b"listener");
            match config::address::read(&d, at, &Path::root(), &mut ps).unwrap() {
                config::Address::Addr(a) => a.socket().unwrap(),
                config::Address::Host { .. } => panic!("fixture socket"),
            }
        })
        .collect();
    assert!(ps.is_empty());
    listeners.push("127.0.0.1:3000".parse().unwrap());
    let Some(checked) =
        demo::read(&demo::Facts { llm: &engine.llm, listeners: &listeners, directories: &directories })?
    else {
        return Ok(None);
    };
    // Script-edge tests use the same decoder as the embedded constant, without a startup member.
    let m = &value["scripts"];
    if m.is_null() {
        return Ok(None);
    }
    let mut scripts = m.clone();
    for name in ["listen", "provider", "key"] {
        scripts.as_object_mut().unwrap().remove(name);
    }
    let scripts = demo::decode_scripts(&serde_json::to_vec(&scripts).unwrap())?;
    Ok(Some(llm::Document::embedded(
        checked.llm().listen(),
        checked.llm().key().into(),
        checked.llm().models().into(),
        scripts,
    )))
}
#[test]
fn demo_refusals() {
    let sign_in = json!({"issuer":"https://issuer.example", "client":"client", "scopes":[],
        "authorization":"https://issuer.example/auth", "token":"https://issuer.example/token",
        "keys":"https://issuer.example/keys", "transport":"tls", "server_name":"issuer.example",
        "must_grant":[], "redirect_path":"callback"});
    let scripts = json!([{"cue":"x","turns":["x"]}]);
    // Each row edits a fresh document before either real parser sees it.
    let mut rows: Vec<Row> = vec![
        (
            vec![
                ("/world_providers/providers/1/sources/sign_in", Some(sign_in.clone())),
                ("/world_providers/providers/1/signed_in_plan", Some(json!(false))),
            ],
            "demo: must offer a key alone\n",
        ),
        (
            vec![
                ("/world_providers/providers/1/sources/programs", Some(json!(["claude_code"]))),
                ("/world_providers/providers/1/manage_usage", Some(json!("https://example.test/usage"))),
            ],
            "demo: must offer a key alone\n",
        ),
        (
            vec![("/world_providers/providers/1/sources/keys", Some(json!(false)))],
            "demo: must offer a key alone\n",
        ),
        (
            vec![("/world_providers/endpoints/1/address/socket", Some(json!("127.0.0.1:7100")))],
            "demo: must be unique\n",
        ),
        (
            vec![
                ("/world_providers/endpoints/1/transport", Some(json!("tls"))),
                ("/world_providers/endpoints/1/server_name", Some(json!("localhost"))),
            ],
            "demo: names an endpoint with TLS\n",
        ),
        (
            vec![("/world_providers/endpoints/1/dialect", Some(json!(2)))],
            "demo: names an endpoint not in OpenAI's dialect\n",
        ),
        (
            vec![("/scripts/asked", Some(json!(vec![scripts[0].clone(); SCRIPT_BOUND + 1])))],
            "demo.asked: past its bound\n",
        ),
        (
            vec![("/scripts/asked", Some(json!([scripts[0].clone(), scripts[0].clone()])))],
            "demo.asked[1].cue: must be unique\n",
        ),
        (
            vec![("/scripts/otherwise", Some(json!([])))],
            "demo.otherwise: must be non-empty\n",
        ),
        (
            vec![(
                "/scripts/asked",
                Some(json!(
                    (0..8)
                        .map(
                            |i| json!({"cue":i.to_string(),"turns":(0..8).map(|_|"x".repeat(8_500)).collect::<Vec<_>>()})
                        )
                        .collect::<Vec<_>>()
                )),
            )],
            "demo.otherwise: scripts past their joint byte bound\n",
        ),
    ];
    rows.push((
        vec![
            ("/world_providers/providers/1/sources/sign_in", Some(sign_in)),
            ("/world_providers/providers/1/signed_in_plan", Some(json!(true))),
            ("/world_providers/providers/1/manage_usage", Some(json!("https://example.test/usage"))),
        ],
        "demo: must offer a key alone\n",
    ));
    for (changes, expected) in rows {
        let mut d = fixture();
        for (path, value) in &changes {
            let (parent, field) = path.rsplit_once('/').unwrap();
            let parent = d.pointer_mut(parent).unwrap();
            match value {
                Some(v) => {
                    if let Some(o) = parent.as_object_mut() {
                        o.insert(field.into(), v.clone());
                    } else {
                        parent[field.parse::<usize>().unwrap()] = v.clone();
                    }
                }
                None => {
                    parent.as_object_mut().unwrap().remove(field);
                }
            }
        }
        assert_eq!(read(&d).unwrap_err().line().as_ref(), expected.as_bytes(), "{changes:?}");
    }
}
#[test]
fn demo_acceptance() {
    for (enabled, cued) in [(false, false), (true, false), (true, true)] {
        let mut value = fixture();
        if cued {
            value["scripts"]["cued"] = json!([
                {"cue":"coding brief","turns":["coding answer"]}
            ]);
        }
        if !enabled {
            value["scripts"] = Value::Null;
        }
        let demo = read(&value).unwrap();
        if !enabled {
            assert!(demo.is_none());
            continue;
        }
        let demo = demo.unwrap();
        let m = &value["scripts"];
        let standalone = json!({"listen":m["listen"], "key":"/data/demo/llm.key", "tls":null,
            "models":[{"name":"demo","window":1_048_576,"output":8192}], "cued":m.get("cued").cloned().unwrap_or(json!([])),
            "asked":m["asked"], "otherwise":m["otherwise"]});
        assert_eq!(&demo, &llm::Document::decode(&serde_json::to_vec(&standalone).unwrap()).unwrap());
        let route = crate::wire::llm_config(demo.models());
        let body = route.list.expect("the fake route serves its advertised list");
        assert_eq!(
            serde_json::from_slice::<Value>(&body).unwrap(),
            json!({"models":[{"slug":"demo","display_name":"demo","visibility":"list"}]})
        );
        let listed = skein_llm::list::parse(skein_llm::Provider::OpenAi, &body, &skein_llm::list::Limits::DEFAULT)
            .expect("the fake's plan list reads");
        assert_eq!(
            listed.as_ref(),
            &[skein_llm::list::Listed {
                name: b"demo".as_slice().into(),
                shown: Some(b"demo".as_slice().into()),
                window: None,
                output: None,
                efforts: Box::new([]),
            }]
        );
        let bytes = serde_json::to_vec(&value).unwrap();
        let document =
            config::document(&bytes, &config::DocumentLimits { bytes: 1 << 20, tokens: 1 << 20, depth: 32 }).unwrap();
        let engine = engine(&value, &document, &config::Directories::working());
        let model = engine.llm.models.iter().find(|entry| entry.number == 8).unwrap();
        assert_eq!(model.model.window, demo::SCRIPTED_WINDOW);
        assert_eq!(model.model.output, demo::SCRIPTED_OUTPUT);
        assert_eq!(model.model.name.as_ref(), b"demo");
    }
}

#[test]
fn both_readers_set_the_default_reply_range() {
    for (pace, min, max) in [
        (None, 0_u64, 0_u64),
        (Some(json!({"reply_ms":1200})), 1200, 1200),
        (Some(json!({"reply_ms":{"min":1200,"max":PACE_MAX_MS}})), 1200, PACE_MAX_MS),
    ] {
        let mut embedded = fixture();
        let mut standalone = super::llm_document();
        if let Some(pace) = pace {
            embedded["scripts"]["pace"] = pace.clone();
            standalone["pace"] = pace;
        }
        let embedded = read(&embedded).unwrap().unwrap();
        let standalone = llm::Document::decode(&serde_json::to_vec(&standalone).unwrap()).unwrap();
        for document in [embedded, standalone] {
            let limits = llm::configuration(&document, b"key", 23).limits;
            assert_eq!(limits.latency_min, Duration::from_millis(min));
            assert_eq!(limits.latency_max, Duration::from_millis(max));
        }
    }
}

#[test]
fn cued_scripts_keep_their_system_placement() {
    let mut value = fixture();
    value["scripts"]["cued"] = json!([
        {"cue":"coding brief","turns":["coding answer"]}
    ]);
    let demo = read(&value).unwrap().unwrap();
    let m = &value["scripts"];
    let standalone = json!({"listen":m["listen"], "key":"/data/demo/llm.key", "tls":null,
        "models":[{"name":"demo","window":1_048_576,"output":8192}],
        "cued":m["cued"],"asked":m["asked"],"otherwise":m["otherwise"]});
    assert_eq!(&demo, &llm::Document::decode(&serde_json::to_vec(&standalone).unwrap()).unwrap());
    let answer = super::answer(&demo, 23, super::query(b"coding brief", b"Begin"));
    assert_eq!(answer.parts.as_ref(), &[Part::Text { text: b"coding answer".as_slice().into() }]);
}

#[test]
fn cued_refusals_and_shared_bounds() {
    let scripts: Vec<_> = (0..SCRIPT_BOUND).map(|i| json!({"cue":i.to_string(),"turns":["x"]})).collect();
    for (cued, expected) in [
        (json!(null), "demo.cued: wrong value kind\n"),
        (json!({}), "demo.cued: wrong value kind\n"),
        (json!([{"cue":"","turns":["x"]}]), "demo.cued[0].cue: must be non-empty\n"),
        (json!([{"cue":"x".repeat(257),"turns":["x"]}]), "demo.cued[0].cue: past its bound\n"),
        (json!([{"cue":"x","turns":[]}]), "demo.cued[0].turns: must be non-empty\n"),
        (json!([{"cue":"x","turns":vec!["x";17]}]), "demo.cued[0].turns: past its bound\n"),
        (json!([{"cue":"Add CSV export to widget","turns":["x"]}]), "demo.cued[0].cue: must be unique\n"),
        (json!([scripts[0], scripts[0]]), "demo.cued[1].cue: must be unique\n"),
        (
            json!((0..7).map(|i| json!({"cue":i.to_string(),"turns":vec!["x".repeat(10_000);8]})).collect::<Vec<_>>()),
            "demo.otherwise: scripts past their joint byte bound\n",
        ),
        (json!(scripts), "demo.cued: past its bound\n"),
        (json!(vec![scripts[0].clone(); SCRIPT_BOUND + 1]), "demo.cued: past its bound\n"),
    ] {
        let mut value = fixture();
        value["scripts"]["cued"] = cued;
        assert_eq!(read(&value).unwrap_err().line().as_ref(), expected.as_bytes());
    }
    for cued in [json!([]), json!(&scripts[..SCRIPT_BOUND - 1]), json!([{"cue":"x".repeat(256),"turns":vec!["x";8]}])] {
        let mut value = fixture();
        value["scripts"]["cued"] = cued;
        assert!(read(&value).unwrap().is_some());
    }
    for (full, empty) in [("cued", "asked"), ("asked", "cued")] {
        let mut value = fixture();
        value["scripts"][empty] = json!([]);
        value["scripts"][full] = json!(scripts);
        assert!(read(&value).unwrap().is_some());
    }
}

#[test]
fn key_file() {
    let hex = b"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let bound = usize::try_from(demo::KEY_FILE_BYTES - 1).unwrap();
    // The engine's Keyed.value is a secret, not text: every byte is admitted.
    let bytes: Vec<u8> = (0..=255).collect();
    for (file, expected) in [
        ([hex.as_slice(), b"\n"].concat(), Ok(hex.as_slice().to_vec())),
        (hex.to_vec(), Ok(hex.to_vec())),
        ([hex.as_slice(), b"\n\n"].concat(), Ok([hex.as_slice(), b"\n"].concat())),
        (b"\n".to_vec(), Err("holds no key")),
        (vec![], Err("holds no key")),
        (vec![b'k'; bound + 1], Err("key past 4096 bytes")),
        ([vec![b'k'; bound + 1], vec![b'\n']].concat(), Err("key past 4096 bytes")),
        (vec![b'k'; bound], Ok(vec![b'k'; bound])),
        ([vec![b'k'; bound], vec![b'\n']].concat(), Ok(vec![b'k'; bound])),
        (bytes.clone(), Ok(bytes)),
    ] {
        assert_eq!(demo::key(&file).map(<[u8]>::to_vec).map_err(demo::KeyRefused::reason), expected);
    }
}

#[test]
fn demo_answers_the_latest_request() {
    let mut value = fixture();
    // These fixtures are the fake's own and need not be the template's.
    value["scripts"]["asked"] = json!([
        {"cue":"Add CSV export to widget","turns":[{
            "lines":[{"text":"Export CSV"},{"call":"finish","arguments":{
                "form":"report","text":"The playground changes nothing.","fields":{}
            }}],"finish":"tool_calls","tokens":3
        }]},
        {"cue":"Add a dark theme to widget","turns":[{
            "lines":[{"text":"Use dark colours"},{"call":"finish","arguments":{
                "form":"report","text":"The playground changes nothing.","fields":{}
            }}],"finish":"tool_calls","tokens":4
        }]}
    ]);
    let demo = read(&value).unwrap().unwrap();
    for (name, system, user, said, text, tokens, finish) in [
        ("CSV request", "Instructions", "Add CSV export to widget", false, "Export CSV", 3, Finish::ToolCalls),
        ("dark request", "Instructions", "Add a dark theme to widget", false, "Use dark colours", 4, Finish::ToolCalls),
        ("system cue only", "Add CSV export to widget", "Begin", false, "demo model", 3, Finish::Stop),
        ("past last turn", "Instructions", "Add CSV export to widget", true, "done", 1, Finish::Stop),
        (
            "earliest cue",
            "Instructions",
            "Add a dark theme to widget; Add CSV export to widget",
            false,
            "Use dark colours",
            4,
            Finish::ToolCalls,
        ),
    ] {
        let mut query = super::query(system.as_bytes(), user.as_bytes());
        if said {
            let previous = super::answer(&demo, 23, query.clone());
            query.messages = after_answer(query.messages, &previous).into_boxed_slice();
        }
        let answer = super::answer(&demo, 23, query);
        let mut parts = vec![Part::Text { text: text.as_bytes().into() }];
        if finish == Finish::ToolCalls {
            parts.push(Part::ToolCall {
                id: b"call_0000000000000001".as_slice().into(),
                name: b"finish".as_slice().into(),
                arguments:
                    br#"{"fields":{},"form":"report","text":"The playground changes nothing."}"#.as_slice().into(),
            });
        }
        assert_eq!(answer.parts.as_ref(), parts.as_slice(), "{name}");
        assert_eq!(answer.finish, finish, "{name}");
        assert_eq!(answer.usage.output, Some(tokens), "{name}");
    }
}

fn template() -> Value {
    let mut value = fixture();
    let scripts: Value = serde_json::from_slice(demo::WIDGET_SCRIPTS).unwrap();
    for name in ["asked", "cued", "otherwise"] {
        value["scripts"][name] = scripts[name].clone();
    }
    value
}

const CHAT: &str = "Add CSV export to widget";
const COPY_CHAT: &str =
    "Add CSV export to widget\n[Report: at most 128 bytes]\n[This task: 2, in project 1]\n[Requested by person 1]\n";

const CODING: &str = "Read only what the change needs, then write it in its files: your turns are few. Finish with a clear change summary. You can run nothing; a file the change drops, remove once you have read it. The change has no pull request yet: once you finish, your work is committed, its pull request opened and its checks run; what fails there, or needs the pull request's number, comes back as a repair that names it. So write only files the change keeps, and no placeholder for what you can't know yet. Change only what your words ask: if what they name as broken or to fix is not in the code, write nothing and finish with a failure saying what the code has instead; never add a feature in a fix's place. Where your words describe the code otherwise than it is, build what they ask to add in the code there is, under its names; finish with a failure only when it cannot be built there.\n\n## Task\n\nExport widget's table as CSV\n[Change connector 1, kind 2, at most 4096 bytes]\n[This task: 3, in project 1]\n[Requested by task 2]\n\n";

const DARK: &str = "Add a dark theme to widget";
const SEARCH: &str = "Fix widget's empty search state";
const DARK_COPY: &str = "Add a dark theme to widget\n[Report: at most 128 bytes]";
const SEARCH_COPY: &str = "Fix widget's empty search state\n[Report: at most 128 bytes]";
const REVIEW: &str = "Review the change with read-only authority.\n\n## Task\n\nReview this change at the named head\nChange words:\nExport widget's table as CSV\n[This task: 4, in project 1]\n[Requested by task 2]\n";

#[test]
fn the_binary_scripts_fit_the_fakes_bounds_and_keep_the_cues_in_order() {
    let scripts = demo::widget_scripts().unwrap();
    assert_eq!(
        scripts.asked.iter().map(|s| s.cue.as_ref()).collect::<Vec<_>>(),
        [b"Add CSV export to widget".as_slice(), b"Add a dark theme to widget", b"Fix widget's empty search state",]
    );
    assert_eq!(scripts.asked[0].turns.len(), 1);
    assert_eq!(scripts.cued.len(), 5);
    let value = template();
    let scripts = &value["scripts"];
    for (asked, cued) in [(1, 3), (2, 4)] {
        assert_eq!(scripts["asked"][asked]["turns"], scripts["cued"][cued]["turns"]);
    }
    for turn in scripts["asked"]
        .as_array()
        .unwrap()
        .iter()
        .chain(scripts["cued"].as_array().unwrap())
        .flat_map(|script| script["turns"].as_array().unwrap())
        .chain(scripts["otherwise"].as_array().unwrap())
    {
        assert!(turn["lines"].as_array().unwrap().iter().all(|line| line["call"] != "delegate"));
    }
    assert!(read(&template()).unwrap().is_some());
}

fn answers(words: &str, mode: run::Mode, count: usize) -> Vec<api::Answer> {
    let demo = read(&template()).unwrap().unwrap();
    let opening = opening(words, mode);
    let mut query = super::query(&opening.system, &opening.prompt);
    query.model = b"demo".as_slice().into();
    query.max_tokens = 8192;
    let mut answers = Vec::new();
    for _ in 0..count {
        let answer = super::answer(&demo, 23, query.clone());
        query.messages = after_answer(query.messages, &answer).into_boxed_slice();
        answers.push(answer);
    }
    answers
}

fn after_answer(messages: Box<[Message]>, answer: &api::Answer) -> Vec<Message> {
    let mut messages = messages.into_vec();
    messages.push(Message { role: Role::Assistant, parts: answer.parts.clone() });
    for part in &answer.parts {
        if let Part::ToolCall { id, .. } = part {
            messages.push(Message {
                role: Role::User,
                parts: Box::new([Part::ToolOutput {
                    id: id.clone(),
                    output: b"Completed".as_slice().into(),
                    is_error: false,
                }]),
            });
        }
    }
    messages
}

fn call(answer: &api::Answer, name: &[u8]) -> Value {
    assert_eq!(answer.finish, Finish::ToolCalls);
    let Some(Part::ToolCall { id, name: called, arguments }) = answer.parts.last() else { panic!("tool call") };
    assert_eq!(id.as_ref(), b"call_0000000000000001");
    assert_eq!(called.as_ref(), name);
    serde_json::from_slice(arguments).unwrap()
}

#[test]
fn the_csv_copy_chat_writes_offers_waits_and_reports_landing_before_waiting_again() {
    let answers = answers(COPY_CHAT, run::Mode::Finite, 4);
    assert_eq!(answers[0].parts.len(), 1);
    assert_eq!(
        call(&answers[0], b"write"),
        json!({
            "path": "/documents/csv-export-plan.md",
            "content": "Add a --csv option to print the table with a header.\n"
        })
    );
    assert_eq!(answers[1].parts.len(), 1);
    assert_eq!(
        call(&answers[1], b"deliver"),
        json!({"fields":{
            "way":"change", "title":"Export widget's table as CSV", "body":"Add a --csv option to widget."
        }})
    );
    assert_eq!(answers[2].parts.len(), 1);
    assert_eq!(call(&answers[2], b"wait"), json!({}));
    assert_eq!(answers[3].parts.len(), 2);
    assert_eq!(answers[3].parts[0], Part::Text { text: "CSV export is available from widget’s table. The change landed on Playground forge. This was a scripted change.".as_bytes().into() });
    assert_eq!(call(&answers[3], b"wait"), json!({}));
}

#[test]
fn the_csv_chat_answers_done_past_its_last_turn() {
    let answers = answers(COPY_CHAT, run::Mode::Finite, 5);
    assert_eq!(answers[4].parts.as_ref(), &[Part::Text { text: b"done".as_slice().into() }]);
    assert_eq!(answers[4].finish, Finish::Stop);
    assert_eq!(answers[4].usage.output, Some(1));
}

#[test]
fn the_csv_coding_agent_reads_edits_and_finishes_the_change() {
    let answers = answers(CODING, run::Mode::Finite, 3);
    for answer in &answers {
        assert_eq!(answer.parts.len(), 1);
    }
    assert_eq!(call(&answers[0], b"read"), json!({"path":"src/main.rs"}));
    let edit = call(&answers[1], b"edit");
    assert_eq!(edit["path"], "src/main.rs");
    assert_eq!(edit["edits"].as_array().unwrap().len(), 1);
    assert!(edit["edits"][0]["old"].as_str().unwrap().ends_with("}\n"));
    assert!(edit["edits"][0]["new"].as_str().unwrap().contains("println!(\"name,count\");"));
    assert_eq!(
        call(&answers[2], b"finish"),
        json!({"form":"change","fields":{
            "title":"Add CSV export to widget",
            "body":"widget --csv prints the table as CSV: a header line, then a line for each row. This was a scripted change."
        }})
    );
    assert_eq!(answers.iter().map(|a| a.usage.output).collect::<Vec<_>>(), [Some(7), Some(116), Some(47)]);
}

#[test]
fn each_cue_selects_only_its_own_brief() {
    // The test uses Smith's two opening placements: the template chat puts its
    // words in the user prompt, copies and agents in the system text.
    let briefs = [
        ("asked", 0, CHAT, run::Mode::Open),
        ("asked", 1, DARK, run::Mode::Open),
        ("asked", 2, SEARCH, run::Mode::Open),
        ("cued", 0, CODING, run::Mode::Finite),
        ("cued", 1, REVIEW, run::Mode::Finite),
        ("cued", 2, COPY_CHAT, run::Mode::Finite),
        ("cued", 3, DARK_COPY, run::Mode::Finite),
        ("cued", 4, SEARCH_COPY, run::Mode::Finite),
    ];
    let value = template();
    for (group, index, own, _) in briefs {
        let script = &value["scripts"][group][index];
        let mut only = value.clone();
        only["scripts"]["asked"] = json!([]);
        only["scripts"]["cued"] = json!([]);
        only["scripts"][group] = json!([script]);
        let demo = read(&only).unwrap().unwrap();
        for (_, _, words, mode) in briefs {
            let opening = opening(words, mode);
            let cue = script["cue"].as_str().unwrap().as_bytes();
            let place = if group == "asked" { &opening.prompt } else { &opening.system };
            assert_eq!(
                skein_lib::bytes::find(place, cue).is_some(),
                words == own,
                "{group}[{index}] against {words:?}"
            );
            let mut query = super::query(&opening.system, &opening.prompt);
            query.model = b"demo".as_slice().into();
            query.max_tokens = 8192;
            let answer = super::answer(&demo, 23, query);
            let first = &script["turns"][0]["lines"][0];
            if words != own {
                let [Part::Text { text }] = answer.parts.as_ref() else {
                    panic!("the fallback's text alone for {words:?}")
                };
                assert!(text.starts_with(b"I am the scripted model"));
                assert_eq!(answer.finish, Finish::Stop);
            } else if let Some(text) = first["text"].as_str() {
                assert_eq!(answer.parts.as_ref(), &[Part::Text { text: text.as_bytes().into() }]);
                assert_eq!(answer.finish, Finish::Stop);
            } else {
                assert_eq!(call(&answer, first["call"].as_str().unwrap().as_bytes()), first["arguments"]);
            }
        }
    }
}

#[test]
fn the_csv_review_uses_its_verdict_script_with_the_changes_words_quoted() {
    let answers = answers(REVIEW, run::Mode::Finite, 1);
    let verdict = call(&answers[0], b"finish");
    assert_eq!(verdict["form"], "verdict");
    assert_eq!(verdict["label"], "1");
}

fn opening(words: &str, mode: run::Mode) -> run::Opening {
    let limits = smith_agent_world::LIMITS.run;
    let budget = run::Budget { turns: 4, spend: 10, time: Duration::from_secs(60) };
    let charter = run::Charter {
        check_timeout: None,
        more: None,
        mode,
        conversation: false,
        resume: false,
        waiting: Duration::ZERO,
        instructions: b"Help the person plan their work.".as_slice().into(),
        brief: run::Brief {
            sections: Box::new([run::Section { title: b"Task".as_slice().into(), text: words.as_bytes().into() }]),
        },
        conventions: None,
        grants: charter::Grants {
            contract: 1,
            wait: true,
            deliver: None,
            save: false,
            tools: charter::Tools { inspect: false, modify: false, shell: false },
            agents: false,
            host_tools: Box::new([]),
        },
        outcome: run::outcome::OutcomeSpec {
            change: None,
            verdicts: Box::new([]),
            report: Some(run::outcome::TextSpec { max: 128, fields: Box::new([]) }),
            failure: None,
        },
        budget,
        reserve: charter::Reserve { turns: 0, time: Duration::ZERO },
        llm: charter::Llm {
            context_reference: None,
            effort: None,
            speed: None,
            prices: run::Prices { input: 1, cached: 1, cache_write: None, output: 1, unit: 1_000_000 },
            account: None,
            endpoint: charter::Endpoint(1),
            model: b"fake".as_slice().into(),
            window: 1_048_576,
            output: 512,
            dialect: 3,
        },
        models: Box::new([]),
    };
    let mut domain = run::Domain::new(&limits, true, 7);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut out = Queue::uncapped();
    run::step(
        &mut domain,
        &env,
        run::Event::Start {
            reply_to: ReplyTo::new(Token::new(1)),
            host_run: Token::new(1),
            activation: 1,
            identity: None,
            window: run::Window { turns: 4, bytes: 65_536, largest_turn: 1 },
            messages: Box::new([]),
            charter,
            workspace: None,
            transcript: None,
            resumed: false,
            tell_parts: false,
        },
        &mut out,
    );
    let Some(run::Request::Admitted { .. }) = out.pop() else { panic!("run admitted: {out:?}") };
    let Some(run::Request::Open { opening, .. }) = out.pop() else { panic!("main opening: {out:?}") };
    assert!(out.is_empty());
    opening
}

#[test]
fn suggested_chats_select_their_scripts_from_smiths_opening() {
    for (words, prefix) in [
        (CHAT, "Start a playground chat in its own copy"),
        (DARK, "I would give widget a dark theme"),
        (SEARCH, "I would have widget say"),
    ] {
        let answer = answers(words, run::Mode::Open, 1).remove(0);
        let [Part::Text { text }] = answer.parts.as_ref() else { panic!("{words}: {answer:?}") };
        assert!(text.starts_with(prefix.as_bytes()), "{words}: {answer:?}");
        assert_eq!(answer.finish, Finish::Stop);
    }
}

#[test]
fn a_persons_new_request_restarts_the_chat_script() {
    let demo = read(&template()).unwrap().unwrap();
    let opening = opening(CHAT, run::Mode::Open);
    let mut query = super::query(&opening.system, &opening.prompt);
    query.max_tokens = 8192;
    let first = super::answer(&demo, 23, query.clone());
    let mut messages = after_answer(query.messages, &first);
    messages.push(Message { role: Role::User, parts: Box::new([Part::Text { text: opening.prompt }]) });
    query.messages = messages.into_boxed_slice();
    let restarted = super::answer(&demo, 23, query);
    assert_eq!(restarted.parts, first.parts);
    assert_eq!(restarted.finish, first.finish);
    assert_eq!(restarted.usage.output, first.usage.output);
}
