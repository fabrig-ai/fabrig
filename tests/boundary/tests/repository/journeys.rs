//! The repository step's journeys checks (tools/repository-step/design.md, 3).

use serde_json::{Value, json};
use skein_scratch::paths::workspace;
use std::{fs, path::Path};
use temper_client_journeys_tool::repository;
use temper_client_walk_lines::walk::{self, Roots};

#[test]
fn the_overlay_is_empty() {
    repository::the_overlay_is_empty(&workspace());
}

#[test]
fn every_journey_has_its_description() {
    repository::every_journey_has_its_description(&workspace());
}

#[test]
fn the_tui_overlay_is_empty() {
    repository::the_tui_overlay_is_empty(&workspace());
}

#[test]
fn every_tui_journey_has_its_description() {
    repository::every_tui_journey_has_its_description(&workspace());
}

#[test]
fn committed_qa_recipes_read_chain_and_end_on_their_own_checks() {
    repository::committed_qa_recipes_read_chain_and_end_on_their_own_checks(&workspace());
}

#[test]
fn stock_landing_keeps_ctl_hellos_recipe_and_scripts_byte_for_byte() {
    repository::stock_landing_keeps_ctl_hellos_recipe_and_scripts_byte_for_byte(&workspace());
}

#[test]
fn stock_landing_keeps_turn_landings_configuration_file_for_file() {
    repository::stock_landing_keeps_turn_landings_configuration_file_for_file(&workspace());
}

#[test]
fn stock_landing_plans_its_steps_then_check_in_a_deployment_ctl_session() {
    repository::stock_landing_plans_its_steps_then_check_in_a_deployment_ctl_session(&workspace());
}

#[test]
fn turn_landing_clients_plans_a_full_deployment_walk_from_the_turn_landing_copy() {
    repository::turn_landing_clients_plans_a_full_deployment_walk_from_the_turn_landing_copy(&workspace());
}

#[test]
fn ctl_hello_reads_hashes_and_walks_its_steps_and_checks_in_a_ctl_session() {
    repository::ctl_hello_reads_hashes_and_walks_its_steps_and_checks_in_a_ctl_session(&workspace());
}

#[test]
fn chat_landed_reads_hashes_and_walks_its_steps_and_checks_in_a_ctl_session() {
    repository::chat_landed_reads_hashes_and_walks_its_steps_and_checks_in_a_ctl_session(&workspace());
}

#[test]
fn committed_qa_recipes_never_set_up_the_owned_forge() {
    repository::committed_qa_recipes_never_set_up_the_owned_forge(&workspace());
}

#[test]
fn widget_commits_the_b0_tree_before_waiting_on_checks() {
    repository::widget_commits_the_b0_tree_before_waiting_on_checks(&workspace());
}

#[test]
fn b1_plan_commits_exactly_the_twins_gate_before_waiting_on_checks() {
    repository::b1_plan_commits_exactly_the_twins_gate_before_waiting_on_checks(&workspace());
}

#[test]
fn tui_chat_waits_for_the_answer_but_checks_the_fresh_launchpad() {
    repository::tui_chat_waits_for_the_answer_but_checks_the_fresh_launchpad(&workspace());
}

#[test]
fn the_stylesheets_resolve_in_the_checkout() {
    let journey = workspace().join("temper/docs/design/client/web/journeys/example");
    for stylesheet in &temper_client_walk_lines::print::STYLESHEETS[1..3] {
        // Neither the journeys root nor a journey need exist before the first print.
        let mut path = journey.clone();
        for component in Path::new(stylesheet).components() {
            if component == std::path::Component::ParentDir {
                assert!(path.pop(), "stylesheet stays in the checkout");
            } else {
                path.push(component);
            }
        }
        assert!(path.is_file(), "stylesheet exists: {}", path.display());
    }
}

#[test]
fn moved_journeys_read_and_join_their_scripts_without_a_world() {
    let root = workspace();
    let document =
        fs::read(root.join("temper/crates/temper-playground/stories/a/llm.json")).expect("story A's LLM document");
    let client = root.join("temper/docs/design/client");
    let roots = Roots { web: client.join("web/journeys"), tui: client.join("tui/journeys") };
    for root in [&roots.web, &roots.tui] {
        let mut directories = fs::read_dir(root)
            .unwrap_or_else(|why| panic!("{}: {why}", root.display()))
            .map(|entry| entry.expect("journey directory entry").path())
            .collect::<Vec<_>>();
        directories.sort();
        for directory in directories {
            if !directory.is_dir() {
                continue;
            }
            let name = directory.file_name().expect("journey name").to_str().expect("UTF-8 journey name");
            if !walk::moved(&directory).unwrap_or_else(|why| panic!("{name}: {why}")) {
                continue;
            }
            let chain = walk::read(&roots, name).unwrap_or_else(|why| panic!("{name}: {why:?}"));
            let mut joined = temper_fake::llm::ScriptJoin::empty();
            for journey in &chain.chain {
                if let Some(scripts) = &journey.scripts {
                    joined
                        .push(&document, scripts)
                        .unwrap_or_else(|why| panic!("{name}: {} scripts.json: {why:?}", journey.name));
                }
            }
        }
    }
}

#[test]
fn print_writes_every_page_and_the_bundle() {
    let mut expected = Vec::new();
    for path in temper_client_gallery_tool::STYLESHEETS {
        expected.push(Path::new(path).file_name().expect("stylesheet basename").to_str().expect("ASCII"));
    }
    let mut actual = Vec::new();
    let bundle = fs::read_to_string(workspace().join("temper/scripts/bundle.sh")).expect("browser bundle script");
    for line in bundle.lines() {
        let line = line.trim();
        if line == "else" {
            break;
        }
        if line.starts_with("--stylesheet ") {
            let (_, path) = line.split_once("$shell/").expect("shell stylesheet");
            actual.push(path.split('"').next().expect("basename"));
        }
    }
    assert_eq!(expected, actual);
}

#[test]
fn b1_plan_scripts_are_exactly_the_twins_cued_and_asked_in_box_form() {
    let root = workspace().join("temper");
    let twin = fs::read(root.join("testing/temper-recordings/b1/llm.json")).expect("B1 twin");
    let scripts = fs::read(root.join("crates/temper-qa-tool/setups/b1-plan/scripts.json")).expect("B1 QA scripts");
    let fixture: Value = serde_json::from_slice(&twin).expect("fixture JSON");
    let setup: Value = serde_json::from_slice(&scripts).expect("setup JSON");
    assert!(
        setup == json!({"cued":fixture["cued"], "asked":fixture["asked"]}),
        "only the fixture's cued and asked, with no otherwise"
    );
    temper_fake::llm::Document::decode_with_scripts(&twin, Some(&scripts)).expect("box --scripts form");
}

#[test]
fn ctl_hello_scripts_are_only_the_twins_review_with_qa_verdict_text_in_box_form() {
    let root = workspace().join("temper");
    let twin = fs::read(root.join("testing/temper-recordings/b0/llm.json")).expect("B0 twin");
    let scripts =
        fs::read(root.join("crates/temper-qa-tool/setups/ctl-hello/scripts.json")).expect("ctl-hello scripts");
    let fixture: Value = serde_json::from_slice(&twin).expect("fixture JSON");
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
    temper_fake::llm::Document::decode_with_scripts(&twin, Some(&scripts)).expect("box --scripts form");
}

#[test]
fn b0_plan_scripts_match_the_twin_without_the_chat_wakeup() {
    let root = workspace().join("temper");
    let twin = fs::read(root.join("testing/temper-recordings/b0/llm.json")).expect("B0 twin");
    let scripts = fs::read(root.join("crates/temper-qa-tool/setups/b0-plan/scripts.json")).expect("B0 QA scripts");
    let mut fixture: Value = serde_json::from_slice(&twin).expect("fixture JSON");
    let setup: Value = serde_json::from_slice(&scripts).expect("setup JSON");
    let chat = fixture["cued"]
        .as_array_mut()
        .expect("cued")
        .iter_mut()
        .find(|script| script["cue"] == "## Replying")
        .expect("chat script");
    let turns = chat["turns"].as_array_mut().expect("chat turns");
    let wake = turns
        .iter()
        .position(|turn| {
            let line = &turn["lines"][1];
            line["call"] == "message"
                && line["arguments"]["form"] == "question"
                && line["arguments"]["target"] == "{{#WORK}}"
        })
        .expect("chat's question to the work before go-ahead");
    turns.remove(wake);
    let reply = &mut turns[wake]["lines"][0]["text"];
    let plan = reply
        .as_str()
        .and_then(|text| text.strip_suffix("I’ve asked the work to wait for your go-ahead before making any changes."))
        .expect("chat's plan reply after the question");
    *reply = json!(format!("{plan}The work waits for your go-ahead before making any changes."));
    assert!(
        setup == json!({"cued":fixture["cued"], "asked":fixture["asked"]}),
        "only the twin's cued and asked, without the chat's question to the work and with the matching plan reply"
    );
    temper_fake::llm::Document::decode_with_scripts(&twin, Some(&scripts)).expect("box --scripts form");
}
