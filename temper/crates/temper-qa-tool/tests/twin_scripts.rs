//! QA scripts decode in the box's scripts form and keep the twins' implementation turns
//! (tools/repository-step/design.md, 3).

use serde_json::{Value, json};
use skein_scratch::paths::package;
use std::fs;
use temper_recordings::{b0, b1};

#[test]
fn tui_call_held_scripts_decode_in_box_form() {
    let scripts = fs::read(package().join("setups/tui-call-held/scripts.json")).expect("tui-call-held scripts");
    temper_fake::llm::Document::decode_with_scripts(b0::LLM, Some(&scripts)).expect("box --scripts form");
}

#[test]
fn b1_plan_starts_a_goal_and_keeps_the_twins_implementation_turns() {
    plan_scripts("b1-plan", b1::LLM, b1::PERSON, 2);
}

#[test]
fn ctl_hello_scripts_are_only_the_twins_review_with_qa_verdict_text_in_box_form() {
    let twin = b0::LLM;
    let scripts = fs::read(package().join("setups/ctl-hello/scripts.json")).expect("ctl-hello scripts");
    let fixture: Value = serde_json::from_slice(twin).expect("fixture JSON");
    let setup: Value = serde_json::from_slice(&scripts).expect("setup JSON");
    let mut review = fixture["cued"]
        .as_array()
        .expect("cued")
        .iter()
        .find(|script| script["cue"] == "Review this change at the named head")
        .expect("review")
        .clone();
    let last = review["turns"].as_array_mut().expect("turns").last_mut().expect("last turn");
    let finish = last["lines"].as_array_mut().expect("lines").last_mut().expect("finish line");
    assert_eq!(finish["call"], "finish");
    finish["arguments"]["text"] =
        json!("Approve. QA's scripted review read the pull request, the files it changes and its checks.");
    assert_eq!(setup, json!({"cued": [review]}), "only B0's review, all but its verdict text");
    temper_fake::llm::Document::decode_with_scripts(twin, Some(&scripts)).expect("box --scripts form");
}

#[test]
fn b0_plan_starts_a_goal_and_keeps_the_twins_implementation_turns() {
    plan_scripts("b0-plan", b0::LLM, b0::PERSON, 3);
}

fn plan_scripts(name: &str, twin: &[u8], person: &[u8], implementation_at: usize) {
    let scripts = fs::read(package().join("setups").join(name).join("scripts.json")).expect("QA scripts");
    let fixture: Value = serde_json::from_slice(twin).expect("fixture JSON");
    let person: Value = serde_json::from_slice(person).expect("person JSON");
    let setup: Value = serde_json::from_slice(&scripts).expect("setup JSON");
    let [chat, goal, implementation @ ..] = setup["cued"].as_array().expect("cued").as_slice() else {
        panic!("chat and goal scripts")
    };
    assert_eq!(implementation, &fixture["cued"].as_array().expect("twin scripts")[implementation_at..]);
    assert_eq!(setup["asked"], json!([]));
    assert!(setup.get("otherwise").is_none(), "no fallback in a QA plan");
    let request = person["request"].as_str().expect("recorded request");
    assert_eq!(chat["cue"], format!("## Task\n\n{request}"));
    let deliver = &chat["turns"][0]["lines"][0];
    assert_eq!(deliver["call"], "deliver");
    assert_eq!(deliver["arguments"]["fields"]["way"], "goal", "offer the way the recipe accepts");
    let title = deliver["arguments"]["fields"]["title"].as_str().expect("goal title");
    assert_eq!(goal["cue"], format!("## Task\n\n{title}"));
    assert_eq!(goal["turns"][0]["lines"][0]["call"], "read");
    assert_eq!(goal["turns"][1]["lines"][1]["arguments"]["words"], person["question"]);
    let approval = goal["inputs"]
        .as_array()
        .expect("inputs")
        .iter()
        .find(|rule| rule["cue"] == person["answer"])
        .expect("the person's answer advances the goal");
    let accepted =
        &goal["turns"][usize::try_from(approval["turn"].as_u64().expect("turn")).expect("turn fits")]["lines"][0];
    assert_eq!(accepted["call"], "start");
    assert_eq!(accepted["arguments"]["recipe"], "change");
    temper_fake::llm::Document::decode_with_scripts(twin, Some(&scripts)).expect("box --scripts form");
}
