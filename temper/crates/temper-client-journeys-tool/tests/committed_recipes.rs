//! Checks of the committed QA setups (tools/repository-step/design.md, 3).

use skein_scratch::paths::workspace;
use temper_client_journeys_tool::{
    line::{Line, Record, Web},
    recipe::{Chain, SETUPS, Source, WalkLine},
    repository,
};
use temper_client_tools::{jig::call::Parsed, table};
use temper_recordings::{b0, b1};

#[test]
fn committed_qa_recipes_read_chain_and_end_on_their_own_checks() {
    repository::committed_qa_recipes_read_chain_and_end_on_their_own_checks(&workspace());
}

#[test]
fn handed_work_recipes_keep_their_source_key_and_checks() {
    const LANDED: &str = "ctl change show 1 --until landed --timeout 900";
    const HISTORY: &str = "ctl landing history --project Hello --change 1";
    const PULL: &str = "ctl change show 1 --until pull --timeout 600";
    const INBOX: &str = "ctl inbox --until waiting --timeout 300";
    let setups = workspace().join(SETUPS);
    for (name, from, key, text, controls, waits, checks) in [
        (
            "ctl-landed",
            "qa-landing-check",
            "qa-land-2",
            "Landing check",
            &["--as-allowed"][..],
            &[][..],
            &[LANDED, HISTORY][..],
        ),
        (
            "hello-own-ways",
            "qa-own-ways",
            "qa-own-ways-1",
            "Own ways",
            &["--as-allowed"][..],
            &[][..],
            &[LANDED, HISTORY, "ctl way list --project Hello"][..],
        ),
        (
            "so-asked",
            "qa-so",
            "qa-so-1",
            "Checks in .temper",
            &["--as-allowed"][..],
            &[][..],
            &[PULL, INBOX, "ctl waits --project Hello --kind sign-off", "ctl task show 3"][..],
        ),
        (
            "so-signed",
            "qa-so",
            "qa-so-1",
            "Checks in .temper",
            &["--as-allowed"][..],
            &[PULL, INBOX, "ctl task take 3 --key qa-so-take", "ctl task answer 3 --rev 0 --approve "][..],
            &[LANDED, "ctl waits --project Hello"][..],
        ),
        (
            "turn-a-latched",
            "qa/turn-a",
            "open-a",
            "Write turn-a.txt",
            &["--repository", "work/hello", "--budget", "400"][..],
            &[
                "ctl change show 4 --until pull --timeout 240s",
                r#"ctl task amend 4 --rev 0 --dependency 2 "Wait for the batch latch" --key keep-a"#,
                r#"ctl task message 5 "Approve now" --key approve-a"#,
                "ctl task show 5 --until ended --timeout 300s",
                r#"ctl task message 6 "Approve now" --key approve-a2"#,
                "ctl task show 6 --until ended --timeout 300s",
            ][..],
            &["ctl task show 4", "ctl change show 4", "ctl landing list --project Hello"][..],
        ),
    ] {
        let chain = Chain::read(&setups, name).unwrap_or_else(|why| panic!("{name}: {why}"));
        let own: Vec<_> = chain
            .lines(None)
            .expect("walkable chain")
            .into_iter()
            .filter(|line| matches!(&line.source, Source::Recipe { name: member, .. } if member == name))
            .collect();
        let mut argv = vec!["work", "start", "--project", "Hello", "--from", from];
        argv.extend_from_slice(controls);
        argv.extend_from_slice(&["--key", key, text]);
        let after_start = &own[work_start_index(&own, &argv) + 1..];
        assert_eq!(after_start.len(), waits.len() + checks.len(), "{name}");
        for (line, expected) in after_start.iter().zip(waits) {
            assert!(line.line.starts_with(expected.as_bytes()), "{}: expected {expected}", line.source);
        }
        let restored = chain.lines(Some(name)).expect("restored check");
        assert_eq!(restored, after_start[waits.len()..], "{name} checks without starting work again");
        assert_eq!(
            restored.iter().map(|line| line.line.as_ref()).collect::<Vec<_>>(),
            checks.iter().map(|check| check.as_bytes()).collect::<Vec<_>>(),
            "{name} waits for the intended state"
        );
    }
}

fn work_start_index(lines: &[WalkLine], expected: &[&str]) -> usize {
    let mut start = None;
    for (index, line) in lines.iter().enumerate() {
        let parsed = Line::parse(&line.line).expect("walk line");
        if let Record::Ctl(args) = parsed.record() {
            let args: Vec<_> = args.iter().map(AsRef::as_ref).collect();
            let Parsed::Call { call, json: false } =
                table::parse(&args).unwrap_or_else(|why| panic!("{}: ctl grammar: {why:?}", line.source))
            else {
                panic!("{}: expected a ctl call", line.source)
            };
            if call.tool == table::WORK_START_AT {
                assert_eq!(args, expected.iter().map(|arg| arg.as_bytes()).collect::<Vec<_>>(), "{}", line.source);
                assert!(start.replace(index).is_none(), "{} starts work a second time", line.source);
            }
        }
    }
    start.expect("one work start")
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
    repository::widget_commits_the_b0_tree_before_waiting_on_checks(&workspace(), b0::FORGE);
}

#[test]
fn b1_plan_commits_exactly_the_twins_gate_before_waiting_on_checks() {
    repository::b1_plan_commits_exactly_the_twins_gate_before_waiting_on_checks(&workspace(), b1::FORGE);
}

#[test]
fn b1_plan_reads_the_full_question_in_its_steps_not_its_restored_check() {
    let chain = Chain::read(&workspace().join(SETUPS), "b1-plan").expect("B1 plan chain");
    let restored = chain.lines(Some("b1-plan")).expect("restored check");
    assert_eq!(
        restored.iter().map(|line| line.line.as_ref()).collect::<Vec<_>>(),
        [b"ctl inbox --until waiting".as_slice(), br#"web see "Projects""#, br#"web see "widget""#],
        "the restored check sees the waiting inbox and widget on Home"
    );
    let own: Vec<_> = chain
        .lines(None)
        .expect("walkable chain")
        .into_iter()
        .filter(|line| matches!(&line.source, Source::Recipe { name, .. } if name == "b1-plan"))
        .collect();
    let (steps, check) = own.split_at(own.len() - restored.len());
    assert_eq!(check, restored, "restoring runs only the check");
    let [open, see] = &steps[steps.len() - 2..] else { panic!("the plan ends by reading the question") };
    assert_eq!(
        Line::parse(&open.line).expect("open line").record(),
        &Record::Web(Web::Reload(b"/needs/1?at=question-1".as_slice().into())),
        "open the question that b1-landed answers"
    );
    let person: serde_json::Value = serde_json::from_slice(b1::PERSON).expect("B1 person fixture");
    let question = person["question"].as_str().expect("full question in the fixture");
    assert_eq!(
        Line::parse(&see.line).expect("see line").record(),
        &Record::Web(Web::See(question.as_bytes().into())),
        "witness the whole question on its detail page"
    );
}

#[test]
fn tui_call_held_waits_for_the_live_call_and_reply_before_checking_the_launchpad() {
    repository::tui_call_held_waits_for_the_live_call_and_reply_before_checking_the_launchpad(&workspace());
}

#[test]
fn tui_chat_waits_for_the_answer_but_checks_the_fresh_launchpad() {
    repository::tui_chat_waits_for_the_answer_but_checks_the_fresh_launchpad(&workspace());
}
