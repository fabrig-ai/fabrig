//! Landings judged together each get the tier's word on their own pull: a landing cleared by the run is told so,
//! the landing whose tests failed is told which, and the run's verdict is a status at the last landing. A change
//! that repairs the tests is cleared by the next run, and the red landing's pull is told it was repaired.
//! A port of `post.rs`'s `red_verdict_and_named_repair_reach_each_members_pull`.
//!
//! The port starts the changes as changes, not through a chat's tool, and drops the keys that tag each comment, the
//! operation and part numbers and the rule that one comment is posted once: the world's
//! `green_verdict_status_and_member_comments_resume_once` and `runner_fault_posts_pending_before_held_then_replaces_it`
//! keep what posting retries do, and the repair that names the landing it repairs, whose comment names its pull
//! (`Repaired by #N`), which only a chat's tool can ask: here the repair is a change a person made after the red.
//! It keeps what the pulls show.
use skein_fake_forge_domain::api::Check;
use temper_engine_kit::{Ask, CHANGE, PASSING, deploy_tiered};

fn bodies(d: &temper_engine_kit::D, pull: u64) -> Vec<String> {
    d.comments_on(pull)
        .into_iter()
        .map(|comment| {
            String::from_utf8_lossy(&comment.body)
                .lines()
                .filter(|line| !line.starts_with("<!--"))
                .collect::<Vec<_>>()
                .join("\n")
        })
        .collect()
}

#[test]
fn a_red_verdict_and_its_repair_reach_each_members_pull() {
    let mut d = deploy_tiered();
    d.work(&CHANGE, Ask::words("Document it").file("docs", "only documentation"));
    d.work(&CHANGE, Ask::words("Add a test").file("failures", "suite.alpha\n"));
    d.work(&CHANGE, Ask::words("Edit it").file("file", "unrelated edit"));
    d.run_until_quiet();
    d.play_tier_runs();
    let pulls = d.pulls();
    let [clear, red, other] = &pulls[..] else { panic!("three pulls") };
    let verdict = |d: &temper_engine_kit::D, commit| {
        d.statuses_at(commit).into_iter().find(|status| status.context.as_ref() == b"temper/verdict/slow")
    };
    let last = pulls.iter().filter_map(|pull| pull.merged).max().expect("merged");
    let tip = verdict(&d, last).expect("the verdict is a status at the tip");
    assert_eq!(
        (tip.state, tip.description.as_ref()),
        (Check::Failed, b"run 2 failed: 1 blamed, 0 inherited".as_slice())
    );
    let run = String::from_utf8_lossy(&tip.link).into_owned();
    for cleared in [clear, other] {
        assert_eq!(bodies(&d, cleared.number), [format!("Cleared by slow run 2.\n\nRun: {run}")]);
    }
    assert_eq!(bodies(&d, red.number), [format!("Red: slow run 2 blames this landing for suite.alpha.\n\nRun: {run}")]);

    let repair = d.work(&CHANGE, Ask::words("Mend it").file("failures", PASSING));
    d.run_until_quiet();
    d.play_tier_runs();
    assert!(d.task(repair).done, "the repair is cleared");
    let pulls = d.pulls();
    let fixed = pulls.last().expect("the repair's pull");
    let tip = verdict(&d, fixed.merged.expect("merged")).expect("the repair's verdict");
    assert_eq!((tip.state, tip.description.as_ref()), (Check::Passed, b"run 3 passed".as_slice()));
    let run = String::from_utf8_lossy(&tip.link).into_owned();
    assert_eq!(bodies(&d, fixed.number), [format!("Cleared by slow run 3.\n\nRun: {run}")]);
    let told = bodies(&d, red.number);
    let repaired = format!("Repaired: slow run 3 passed the failures blamed on this landing.\n\nRun: {run}");
    assert_eq!(told.last(), Some(&repaired), "the red landing's pull is told: {told:?}");
}
