//! A goal delivers a plan beside its code: the closer lands the code and the plan stays out of main, kept on the
//! goal's record once it ends.
//!
//! A port of `goal_plan_close.rs`'s `a_closer_lands_code_and_keeps_the_delivered_plan`. The port plays the plan as
//! this build makes it, the goal's documents, saved by the goal's designer and read as `documents show` reads
//! them; the `.goal/` plan of a hold made by the build before, and its prepared head, stay with the world's tests.
//! It drops the plan-file probes and compared tips, the pull's body and the kept record's rows.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, GOAL, deploy_closing};

#[test]
fn a_closer_lands_code_and_keeps_the_delivered_plan() {
    let mut d = deploy_closing();
    let goal = d.work(&GOAL, Ask::words("Build the feature").file("feature.rs", "code"));
    d.save_document(goal, "plan.md", "How the feature goes.\n");
    d.run_until_quiet();
    let view = d.task(goal);
    assert!(matches!(view.phase, PhaseLine::Ended) && view.done, "the goal ended done: {view:?}");
    assert_eq!(d.file(b"main", b"feature.rs").as_deref(), Some(b"code".as_slice()), "the code landed");
    assert_eq!(d.file(b"main", b"plan.md"), None, "the plan did not");
    let result = String::from_utf8_lossy(&view.result.expect("the goal's result")).into_owned();
    assert!(result.contains("The landing: pull request #"), "{result}");
    assert_eq!(d.plan(goal), [("plan.md".to_owned(), "How the feature goes.\n".to_owned())], "the plan is kept");
}
