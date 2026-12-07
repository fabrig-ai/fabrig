use super::{Client, Era, Frame, WAIT_MOST, WAIT_TASK, json};
use crate::tests::fixtures::{mcp::document_reply, small_store};
use jig_client_protocol_wire::{self as w, Record as _};
use skein_lib::Reader;
use temper_client_protocol_wire::{self as wire, v1 as f};

const PROJECT: u32 = 3; // The shop in the engine's me record.
const INLINE_SPEC: &str = "Build without assuming a checkout.\n";
const INLINE_BODY: &str = "Boot twice, then check the log.\n";
const RULES: &str = r#"{"items":[{"setting":{"kind":"rules"},"edit":"reset"}]}"#;

fn client_with_answer(answer: w::KeyedAnswer, offer: Option<w::ActKind>) -> Client {
    let mut engine = Frame::act_with(small_store(&[]));
    engine.task_offer = offer;
    engine.retain_act_answer(answer);
    Client::with_engine(engine, WAIT_MOST)
}

fn jig_ask(client: &Client) -> w::Ask {
    w::Ask::decode(&w::CEILINGS, &mut Reader::new(client.engine.decided_request())).expect("wire ask")
}

#[test]
fn a_words_only_message_sends_one_keyed_ask() {
    const WORDS: &str = "Use the checked revision.";
    const MESSAGE: u64 = 12;
    let outcome = w::DocumentOutcome::Said(w::OutcomeSaid { task: WAIT_TASK, message: MESSAGE });
    let mut client = client_with_answer(document_reply(outcome), Some(w::ActKind::Message));
    client.call(
        Era::Modern,
        1,
        "act",
        &json!({
            "tool": "task message", "arguments": {"task": WAIT_TASK, "text": WORDS, "key": "checked-revision"},
        }),
    );
    let answer = client.answer(1);
    assert!(!answer.is_error, "{}", answer.text);
    assert_eq!(answer.text, format!("done: task {WAIT_TASK}, message\n"));
    assert_eq!(client.engine.act_keys().len(), 1);
    assert_eq!(
        jig_ask(&client),
        w::Ask::Message(w::Message { project: PROJECT, task: WAIT_TASK, words: WORDS.as_bytes().into() })
    );
    client.end();
}

#[test]
fn an_inline_spec_is_decided_once_under_its_key() {
    const REV: u64 = 7; // The revision in the fake task's document.
    let outcome = w::DocumentOutcome::Amended(w::OutcomeAmended { task: WAIT_TASK });
    let mut client = client_with_answer(document_reply(outcome), Some(w::ActKind::Amend));
    let input = json!({
        "tool": "task amend",
        "arguments": {"task": WAIT_TASK, "rev": REV, "spec": INLINE_SPEC, "reason": "keep this version", "key": "amend-spec"},
    });
    let done = format!("done: task {WAIT_TASK}, amend\n");
    for id in [1, 2] {
        client.call(Era::Modern, id, "act", &input);
        let answer = client.answer(id);
        assert!(!answer.is_error, "{}", answer.text);
        assert_eq!(answer.text, done);
    }
    let [first, retry] = client.engine.act_keys() else { panic!("one keyed exchange and its retry") };
    assert_eq!(first, retry);
    assert_eq!(client.engine.decided_acts(), 1);
    let w::Ask::Amend(amend) = jig_ask(&client) else { panic!("amend ask") };
    assert_eq!(amend.change.spec.expect("inline specification").words.as_ref(), INLINE_SPEC.as_bytes());
    client.end();
}

#[test]
fn a_settings_proposal_carries_its_inline_items() {
    const REVISION: u32 = 5;
    const PROPOSAL: u64 = 12;
    const OWNER: u32 = 8;
    let outcome = w::DocumentOutcome::Proposed(w::OutcomeProposed { proposal: PROPOSAL, to: OWNER });
    let mut client = client_with_answer(document_reply(outcome), None);
    client.call(
        Era::Modern,
        1,
        "act",
        &json!({
            "tool": "settings propose", "arguments": {"items": RULES, "against": REVISION, "key": "reset-rules"},
        }),
    );
    let answer = client.answer(1);
    assert!(!answer.is_error, "{}", answer.text);
    assert!(answer.text.starts_with("proposed: "), "{}", answer.text);
    assert_eq!(client.engine.act_keys().len(), 1);
    let w::Ask::Propose(propose) = jig_ask(&client) else { panic!("settings proposal ask") };
    let w::ProposeAction::Settings(settings) = propose.action else { panic!("settings proposal action") };
    assert_eq!(settings.against, REVISION);
    let mut items = Reader::new(&settings.items);
    let size = items.u32().expect("item length");
    let mut item = Reader::new(items.bytes(size).expect("one settings item"));
    assert_eq!(
        w::SettingItem::decode(&w::CEILINGS, &mut item).expect("rules reset"),
        w::SettingItem { setting: w::Setting::Rules, edit: w::SettingEdit::Reset }
    );
    assert!(items.is_empty(), "only the inline item");
    client.end();
}

#[test]
fn a_finding_is_filed_with_its_inline_body() {
    const FINDING: u32 = 12;
    const HOLDER: u64 = 40;
    const TITLE: &str = "Flaky boot";
    let outcome = f::Outcome::Filed(f::Filed { number: FINDING });
    let answer = w::KeyedAnswer::FinalAnswer(w::Owned {
        owner: w::Owner::Family(w::Family { number: wire::FORGE }),
        version: wire::CLIENT_VERSION,
        record: wire::answer(&f::Answer { outcome }),
    });
    let mut client = client_with_answer(answer, None);
    client.engine.finding = Some(f::FindingDetail {
        row: f::FindingRow {
            number: FINDING,
            kind: f::FindingKind::Red,
            severity: f::Severity::Medium,
            area: None,
            state: f::FindingState::New,
            title: TITLE.as_bytes().into(),
            holder: f::Holder::Task(f::HolderTask { number: HOLDER }),
            at: 77,
            why: None,
            hander: None,
            goal: None,
            reason: None,
            cleared: None,
            no_longer_run: None,
            delivery: None,
            tests: None,
            proof: f::FindingProof::Runs,
            proof_why: None,
            claim: None,
            ask: None,
            proved: None,
        },
        body: INLINE_BODY.as_bytes().into(),
        filer: f::Filer::Party(f::HolderParty { number: 7 }),
        blame: None,
        outlook: Box::new([]),
        rate: None,
        trials: None,
    });
    client.call(
        Era::Modern,
        1,
        "act",
        &json!({
            "tool": "finding file",
            "arguments": {"project": PROJECT, "kind": "red", "title": TITLE, "body": INLINE_BODY, "key": "file-boot"},
        }),
    );
    let answer = client.answer(1);
    assert!(!answer.is_error, "{}", answer.text);
    assert_eq!(answer.text, format!("filed: {PROJECT}/{FINDING}, held by task {HOLDER}\n"));
    assert_eq!(client.engine.act_keys().len(), 1);
    let family = w::FamilyRequest::decode(&w::CEILINGS, &mut Reader::new(client.engine.decided_request()))
        .expect("family request");
    let request = wire::decode_requesting(&family.record, &f::CEILINGS).expect("finding request");
    let f::Request::FileFinding(file) = request.request else { panic!("file finding") };
    assert_eq!(file.body.as_ref(), INLINE_BODY.as_bytes());
    client.end();
}

#[test]
fn a_settings_upgrade_returns_json_without_opening_files() {
    const OLD: &str = r#"{"format":1,"items":[{"setting":{"kind":"charter","number":5},"overlay":{"charters":["/mcp-fixture/overlay"]}}]}"#;
    const NEW: &str = "{\"items\":[{\"setting\":{\"kind\":\"charter\",\"number\":5},\"overlay\":{\"charters\":[\"/mcp-fixture/overlay\"]}}]}\n";
    let (mut client, calls_at_start) = pinned_client();
    client.call(
        Era::Modern,
        1,
        "read",
        &json!({"tool": "settings upgrade", "arguments": {"items": OLD}, "json": true}),
    );
    let answer = client.answer(1);
    assert!(!answer.is_error, "{}", answer.text);
    assert_eq!(answer.text, NEW);
    assert_eq!(answer.structured, Some(serde_json::from_str(NEW).expect("upgraded fixture JSON")));
    assert!(!client.engine.opened(b"overlay"));
    assert_no_call_io(&client, calls_at_start);
    client.end();
}

#[test]
fn a_message_with_a_path_is_refused_before_call_io() {
    let (mut client, calls_at_start) = pinned_client();
    client.call(
        Era::Modern,
        1,
        "act",
        &json!({
            "tool": "task message",
            "arguments": {"task": WAIT_TASK, "text": "hi", "file": ["/mcp-fixture/log"], "key": "message"},
        }),
    );
    let answer = client.answer(1);
    assert!(answer.is_error);
    assert_eq!(answer.text, "task message's file is a path: the shell's alone, temper ctl DIR task message ...");
    assert!(!client.engine.opened(b"log"));
    assert_no_call_io(&client, calls_at_start);
    client.end();
}

fn pinned_client() -> (Client, usize) {
    let mut client = Client::new(WAIT_MOST);
    client.run();
    let calls = client.calls_with_io();
    (client, calls)
}

fn assert_no_call_io(client: &Client, calls_at_start: usize) {
    assert_eq!(client.calls_with_io(), calls_at_start);
    assert_eq!(client.engine.token_reads, 1, "only the server's startup pin");
    assert_eq!(client.engine.requests(), 0);
    assert_eq!(client.engine.locks, 0);
    assert_eq!(client.engine.file_mutations, 0);
}
