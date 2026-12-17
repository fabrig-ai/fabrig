//! A goal's design delivery (temper/docs/design/domain/agent/README.md, 5 and 7;
//! domain/forge/branches.md, 3) uses the repository's checks (domain/worker/checkouts.md).
use super::{World, call};
use skein_fake_forge_domain::Observation;
use skein_fake_llm_domain::api::{Part, Script};
use temper_fake_checkout::git::Remote;

const README: &[u8] = b"# app\n";
const EDITED: &[u8] = b"# app\nGoal design\n";
const REPORT: &str = "The design landed in the goal branch.";

fn delivery(passes: bool) -> World {
    let turns = vec![
        call(b"read", br#"{"path":"README.md"}"#),
        call(b"edit", br##"{"path":"README.md","edits":[{"old":"# app\n","new":"# app\nGoal design\n"}]}"##),
        call(b"deliver", br#"{"fields":{"title":"Design","body":"Write the goal design."}}"#),
        call(b"finish", &serde_json::to_vec(&serde_json::json!({"report":REPORT})).expect("report JSON")),
    ];
    let script = Script { pace: None, cue: b"You run one goal.".as_slice().into(), turns: turns.into() };
    let mut world = World::configured_with(925, script, true, super::agreement::config);
    world.work_start.entry = Some(super::work_start::work(b"goal", b"Deliver the design", 300));
    world.lanes[0].process.held_query = Some(4);
    world.forge.advance(b"org/repo", b"main", b"README.md", README);
    world.forge.advance(b"org/repo", b"main", b".temper/hooks/deliver", b"#!checks\nsrc/lib.rs 43\n");
    if passes {
        world.forge.advance(b"org/repo", b"main", b"src/lib.rs", b"pub fn answer() -> u32 { 43 }\n");
    }
    world
}

fn await_feedback(world: &mut World) {
    for _ in 0..super::STEPS {
        world.wait_tick();
        if world.lanes[0].process.model_held() {
            return;
        }
    }
    panic!("the delivery's reply did not reach the designer");
}

#[test]
fn a_design_delivery_runs_the_repository_deliver_hook_before_pushing() {
    let mut world = delivery(true);
    let main = world.forge.branch(b"org/repo", b"main").expect("landing branch before the goal runs");
    assert_eq!(world.forge.tree(main).get(b"README.md".as_slice()), Some(&README.to_vec()));
    await_feedback(&mut world);

    let task = world.assignment().task;
    let goal_branch = format!("temper/1/g{task}").into_bytes();
    let run_prefix = b"temper/1/r".to_vec();
    // The forge keeps every drained write, including a branch created and later deleted.
    assert!(
        !world.forge.observations().iter().any(|observation| matches!(
            observation, Observation::Moved { repository, branch, .. }
                if repository.as_ref() == b"org/repo" && branch.starts_with(&run_prefix)
        )),
        "no run branch was ever written"
    );
    let repository = &world.assignment().workspace.repositories[0];
    assert_eq!(repository.push, repository.landing, "the assignment delivers design straight to g");
    assert_eq!(repository.push.as_deref(), Some(goal_branch.as_slice()));
    assert_eq!(world.agent().checked(), [true], "the repository's check ran");
    assert_eq!(world.agent().delivery_submissions().len(), 1);
    let head = world.forge.branch(b"org/repo", repository.push.as_ref().expect("g")).expect("delivered branch");
    let [(run, attempt, number, ask)] = world.observed.push_asks.as_slice() else {
        panic!("one design delivery admission: {:?}", world.observed.push_asks);
    };
    assert_eq!(run.raw(), task);
    assert_eq!(attempt.raw(), world.assignment().attempt);
    assert_eq!(ask.tag, repository.tag);
    assert_eq!(ask.branch.as_ref(), goal_branch);
    assert_eq!(ask.expected, Some(temper_worker_checkout_world::translate::commit(main).raw()));
    assert_eq!(ask.commit, temper_worker_checkout_world::translate::commit(head).raw());
    assert_eq!(world.observed.push_answers.as_slice(), [(*run, *attempt, *number)]);
    assert_eq!(world.forge.tree(head).get(b"README.md".as_slice()), Some(&EDITED.to_vec()));
    assert_eq!(world.forge.branch(b"org/repo", b"main"), Some(main), "the landing branch did not move");
    assert_eq!(world.forge.tree(main).get(b"README.md".as_slice()), Some(&README.to_vec()));

    let mut delivered = false;
    for prompt in world.agent().prompts() {
        let parts = || prompt.messages.iter().flat_map(|message| &message.parts);
        for part in parts() {
            if let Part::ToolOutput { id, output, is_error } = part {
                assert!(
                    !is_error && !output.starts_with(b"Error:"),
                    "tool refused: {}",
                    String::from_utf8_lossy(output)
                );
                if parts().any(|part| {
                    matches!(part, Part::ToolCall { id: called, name, .. }
                    if called == id && name.as_ref() == b"deliver")
                }) {
                    assert!(
                        output.starts_with(b"delivered\nreceipt directory="),
                        "delivery answer: {}",
                        String::from_utf8_lossy(output)
                    );
                    assert!(output.windows(goal_branch.len()).any(|bytes| bytes == goal_branch), "the receipt names g");
                    delivered = true;
                }
            }
        }
    }
    assert!(delivered, "the model received its goal branch's delivery receipt");
    world.lanes[0].process.release_model();
    world.run();
    assert!(matches!(world.agent().answer(), super::run::Answer::Accepted {
        outcome: super::run::outcome::Declared::Report(report), ..
    } if report.text.as_ref() == REPORT.as_bytes()));
}

#[test]
fn a_red_repository_deliver_hook_refuses_a_design_delivery() {
    let mut world = delivery(false);
    await_feedback(&mut world);
    assert_eq!(world.agent().checked(), [false], "the repository's red check ran");
    assert!(world.agent().delivery_submissions().is_empty(), "a red deliver hook prevents the push");
    let repository = &world.assignment().workspace.repositories[0];
    assert_eq!(repository.push, repository.landing, "the assignment delivers design straight to g");
    let head = world.forge.branch(b"org/repo", repository.push.as_ref().expect("g")).expect("goal branch");
    assert_eq!(world.forge.tree(head).get(b"README.md".as_slice()), Some(&README.to_vec()));
    let feedback = world
        .agent()
        .prompts()
        .iter()
        .flat_map(|prompt| &prompt.messages)
        .flat_map(|message| &message.parts)
        .find_map(|part| match part {
            Part::ToolOutput { output, is_error: true, .. } if output.starts_with(b"checks-failed ") => Some(output),
            _ => None,
        })
        .expect("the model hears the repository deliver hook failure");
    let feedback = std::str::from_utf8(feedback).expect("check feedback is text");
    assert!(feedback.contains(r#" check=".temper/hooks/deliver" "#), "the feedback names the deliver hook: {feedback}");
    assert!(
        feedback.ends_with(r#" cut=0 tail="FAILED: src/lib.rs does not hold 43\x0a""#),
        "the feedback tail holds the full check output: {feedback}"
    );
}
