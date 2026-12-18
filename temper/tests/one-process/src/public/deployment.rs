//! The public goal's scripted producer (temper/docs/design/protocol/sign-in.md, 2.5).
use crate::fixtures;
use std::cell::Cell;

pub(super) const PRIVATE_PROJECT: &str = "PRIVATE_PROJECT_NAME";
pub(super) const FORGE_WEB: &str = "https://private-forge.example.invalid";
pub(super) const CHAT_REPLY: &[u8] = b"PRIVATE_CHAT_REPLY";
pub(super) const OTHER_TASK_TITLE: &str = "PRIVATE_UNTRACKED_TASK_TITLE";
pub(super) const SCRIPTED_REPORT: &str = "PRIVATE_SCRIPTED_REPORT";
pub(super) const REPORT_WAY: &str = "private-report";
pub(super) const CARD_TITLE: &str = "Public tracked card";
const CHAT_SPEND: u64 = 2 * fixtures::PRODUCER_SPEND;
const REPORT_SPEND: u64 = 50;
// The four reports held before forming plus the turn's own branch.
const RESOURCE_REPORTS_WITH_TURN: u32 = 5;
const WAYS: &[u8] = b"offer = ['public-goal', 'private-report']\n[chat]\nexecutor = { agent = 'chat' }\ncontract = 'report'\nholds = ['copy']\nconversation = true\n";
const CHAT: &[u8] = b"+++\nsettings = 'chat'\n+++\nPlan changes the requester can accept.\n";
const IMPLEMENTER: &[u8] = b"+++\nsettings = 'implementer'\n+++\nWrite the requested change.\n";
const REVIEWER: &[u8] = b"+++\nsettings = 'reviewer'\n+++\nReview this change at the named head.\n";
const GOAL: &[u8] = br#"headline = "Public goal"
start = "plan"
takes = ["words", "documents"]
[tasks.plan]
executor = "gathering"
gathers = "change"
[tasks.change]
executor = "change"
into = "base"
producer = "build"
gates = ["review"]
landing = { ci = true, up_to_date = true }
[tasks.build]
executor = { agent = "implementer" }
contract = "change"
[tasks.review]
executor = { agent = "reviewer" }
contract = "verdict"
"#;
const REPORT: &[u8] = br#"headline = "Private report"
start = "report"
[tasks.report]
executor = { agent = "private-report" }
contract = "report"
"#;
const CHARTER: &[u8] = b"+++\nsettings = 'private-report'\n+++\nWrite the private report.\n";

pub(super) const LANDING: (&[u8], &[u8]) = (b".temper/landing.toml", b"format = 1\n\n[landing]\nby = \"turn\"\n");

pub(super) fn ways_files() -> &'static [(&'static [u8], &'static [u8])] {
    &[
        LANDING,
        (b".temper/ways.toml", WAYS),
        (b".temper/ways/public-goal.toml", GOAL),
        (b".temper/charters/chat.md", CHAT),
        (b".temper/charters/implementer.md", IMPLEMENTER),
        (b".temper/charters/reviewer.md", REVIEWER),
        (b".temper/ways/private-report.toml", REPORT),
        (b".temper/charters/private-report.md", CHARTER),
    ]
}
pub(super) const REVIEW_TITLE: &str = "PRIVATE_REVIEW_TITLE";
pub(super) const REVIEW_REPORT: &str = "PRIVATE_REVIEW_REPORT";
const REVIEW_TASK: &[u8] = b"Review this change at the named head";

thread_local! {
    pub(super) static WITH_OWNERS: Cell<bool> = const { Cell::new(false) };
    pub(super) static WITH_REVIEW: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn configure(value: &mut temper_playground::documents::Configuration) {
    if !WITH_OWNERS.get() {
        return;
    }
    // Each figure's resolution checks every family's codec bounds: give them together, resolve once.
    let mut figures: Vec<(&str, u64)> =
        vec![("tasks.tasks", 8), ("tasks.project_tasks", 8), ("tasks.tree_tasks", 8), ("people.inbox_tasks", 16)];
    if WITH_REVIEW.get() {
        figures.push(("tasks.resource_reports", u64::from(RESOURCE_REPORTS_WITH_TURN)));
        value["world_settings"]["landing"]["deployment"] = serde_json::json!([{
        "pattern": {"segments": ["forge", "127.0.0.1:3000"], "last": "open", "value": "acme"},
        "enforce": true, "ci": false, "up_to_date": false,
        "gates": [{"number": 1, "blocking": true, "freshness": "clean"}], "approvals": []
        }]);
    }
    // The parked chat still reserves its share when the person starts the report.
    let policy = &mut value["world_settings"]["policies"][0]["policy"];
    let spend = CHAT_SPEND + if WITH_REVIEW.get() { REPORT_SPEND } else { 0 };
    policy["period_spend"] = spend.into();
    policy["roles"][0]["period_spend"] = spend.into();
    // The review can overlap the conversation, the change, the producer and the turn.
    value.jig_over_all(figures);
}

pub(super) fn give_private_sources(given: &mut temper_service::stock::Given) {
    if !WITH_OWNERS.with(Cell::get) {
        return;
    }
    let temper_service::stock::Given::Own { jig, forge, .. } = given else { panic!("public forge defaults") };
    // The report uses the fixture's charter, not the stock copy chat's charter.
    let charter = jig.charters.iter_mut().find(|charter| charter.number == 11).expect("Ask temper's charter");
    charter.name = Some(REPORT_WAY.as_bytes().into());
    if !WITH_REVIEW.with(Cell::get) {
        return;
    }
    jig.rules.maximum_run_spend = REPORT_SPEND;
    // The way and the deployment floor share a review when their reviewer words match.
    // Keep both rules, with one review before the conflict and one at the resolved head.
    let reviewer =
        jig.charters.iter_mut().find(|charter| charter.name.as_deref() == Some(b"reviewer")).expect("reviewer charter");
    reviewer.policy.instructions =
        REVIEWER.strip_prefix(b"+++\nsettings = 'reviewer'\n+++\n").expect("reviewer front matter").into();
    reviewer.parts = Box::new([]);
    let review = forge.iter_mut().find(|row| (row.kind, row.scope, row.number) == (3, 0, 2)).expect("review charter");
    review.value.value = temper_engine_domain_forge::settings::Value::Charter(reviewer.number);
}

pub(super) fn provider() -> skein_fake_peers::llm::Peer {
    use skein_fake_llm_domain::api::{Finish, Line, Script, Turn};
    let call = |name: &[u8], arguments: &[u8]| Turn {
        lines: Box::new([Line::Call { name: name.into(), arguments: arguments.into() }]),
        finish: Finish::ToolCalls,
        tokens: 1,
    };
    let finish = call(b"finish", br#"{"form":"change","text":"PRIVATE_RESULT","fields":{"title":"PRIVATE_PULL_TITLE","body":"PRIVATE_PULL_BODY"}}"#);
    let mut plan = call(
        b"deliver",
        br#"{"fields":{"way":"public-goal","title":"Public tracked card","body":"Gather the private change."}}"#,
    );
    let mut lines = plan.lines.into_vec();
    lines.insert(0, Line::Text { text: CHAT_REPLY.into() });
    plan.lines = lines.into_boxed_slice();
    let review = serde_json::to_vec(&serde_json::json!({
        "form": "verdict", "label": "1", "text": format!("{REVIEW_TITLE}\n{REVIEW_REPORT}"),
        "fields": {}, "items": []
    }))
    .expect("review JSON");
    let report = serde_json::to_vec(&serde_json::json!({
        "form": "report", "text": SCRIPTED_REPORT, "fields": {}
    }))
    .expect("report JSON");
    fixtures::scripted_provider(Box::new([
        Script {
            pace: None,
            cue: b"@plan".as_slice().into(),
            turns: Box::new([
                call(b"write", br##"{"path":"/documents/goals.md","content":"# Goals\n\n## change: @edit Public change title\nBudget: 0.50\n\nPRIVATE_SPEC_BODY\nPRIVATE_PARAMETER\n"}"##),
                plan,
                call(b"wait", b"{}"),
                call(b"wait", b"{}"),
                call(b"wait", b"{}"),
            ]),
        },
        Script { pace: None, cue: OTHER_TASK_TITLE.as_bytes().into(), turns: Box::new([call(b"finish", &report)]) },
        Script {
            pace: None,
            cue: b"## Task\n\n@edit Public change title".as_slice().into(),
            turns: Box::new([call(b"shell", br#"{"command":"echo fixed > conflict.txt"}"#), finish.clone()]),
        },
        Script { pace: None, cue: REVIEW_TASK.into(), turns: Box::new([call(b"finish", &review), call(b"finish", &review)]) },
        Script {
            pace: None,
            cue: b"Resolve the merge conflict".as_slice().into(),
            turns: Box::new([call(b"shell", br#"{"command":"echo fixed > conflict.txt"}"#), finish]),
        },
    ]))
}
