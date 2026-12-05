//! Scripted chat openings over committed fixtures.
use serde_json::Value;
use smith_domain_run as run;
use std::path::Path;
use temper_box_kit::{
    cluster::{self, Cluster},
    fake_opening::{answer, calls, says},
    github,
    github_land::overlay_llm,
};
use temper_recordings::{b0, b1};

fn llm_fixture(directory: &Path) -> Value {
    let mut description = Cluster::description_from(Path::new("/fixture/opening"), directory);
    description.bind("proc.forge.ready.address", "127.0.0.1:12345");
    let path = description.dir("llm").join("llm.json");
    let (_, bytes) =
        description.render_files("llm").files.into_iter().find(|(file, _)| *file == path).expect("LLM member");
    serde_json::from_slice(&bytes).expect("rendered LLM JSON")
}

#[test]
fn github_coder_fixture_keeps_its_finite_system_cue() {
    let value = llm_fixture(&github::fixture());
    calls(&answer(&value, github::WORK_WORDS, run::Mode::Finite), "read");
    let accepted = format!("{}\n\nUpdate the README.", github::WORK_WORDS);
    calls(&answer(&value, &accepted, run::Mode::Finite), "read");
}

#[test]
fn github_review_fixture_selects_its_finite_review_cue() {
    calls(
        &answer(&llm_fixture(&github::fixture()), "Review this change at the named head", run::Mode::Finite),
        "finish",
    );
}

#[test]
fn github_landing_fixture_offers_a_change_from_the_copy_brief() {
    let mut value = llm_fixture(&github::fixture());
    overlay_llm(&mut value);
    calls(&answer(&value, "@forge_chat Update README", run::Mode::Finite), "deliver");
}

#[test]
fn cluster_chat_fixtures_select_their_opening_requests() {
    let value = llm_fixture(&cluster::fixture());
    for (words, expected) in
        [("cluster-first-chat", "First worker replied."), ("cluster-second-chat", "Second worker replied.")]
    {
        says(&answer(&value, words, run::Mode::Finite), expected);
    }
}

#[test]
fn recorded_walk_chat_fixtures_select_their_opening_requests() {
    for (person, llm) in [(b0::PERSON, b0::LLM), (b1::PERSON, b1::LLM)] {
        let words: Value = serde_json::from_slice(person).expect("person recording");
        let scripts = serde_json::from_slice(llm).expect("LLM recording");
        calls(&answer(&scripts, words["request"].as_str().expect("person request"), run::Mode::Open), "goal");
    }
}

#[test]
fn demo_chat_fixtures_select_their_opening_requests() {
    let value: Value = serde_json::from_slice(temper_fake::demo::WIDGET_SCRIPTS).expect("binary scripts");
    let value = &value;
    for (words, prefix) in [
        ("Add CSV export to widget", "Start a playground chat in its own copy"),
        ("Add a dark theme to widget", "I would give widget a dark theme"),
        ("Fix widget's empty search state", "I would have widget say"),
    ] {
        says(&answer(value, words, run::Mode::Open), prefix);
    }
    // Give each copy brief the system-text placement it has in the playground.
    for (brief, prefix) in [
        ("Add a dark theme to widget\n[Report: at most 128 bytes]", "I would give widget a dark theme"),
        ("Fix widget's empty search state\n[Report: at most 128 bytes]", "I would have widget say"),
    ] {
        says(&answer(value, brief, run::Mode::Finite), prefix);
    }
    for (words, mode, tool) in [
        ("Add CSV export to widget\n[Report: at most 128 bytes]", run::Mode::Finite, "write"),
        ("Export widget's table as CSV", run::Mode::Finite, "read"),
        (
            "Review this change at the named head\nChange words:\nExport widget's table as CSV",
            run::Mode::Finite,
            "finish",
        ),
    ] {
        calls(&answer(value, words, mode), tool);
    }
}
