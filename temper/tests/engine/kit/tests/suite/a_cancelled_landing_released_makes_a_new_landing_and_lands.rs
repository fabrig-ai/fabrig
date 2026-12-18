//! A goal's landing the person cancels holds its closer; a release makes a new landing, which lands the goal. When
//! main already holds the goal's work, the release lands nothing and the closer reports so.
//!
//! A port of `goal_closer.rs`'s `a_cancelled_landing_release_makes_a_new_landing` and
//! `a_cancelled_landing_release_reports_if_main_now_holds_the_goal`. The port drops the closer's rows and its retry
//! mark, the restart between the hold and the release (`an_ended_landing_release_survives_restart` stays), and the
//! landing's attempt counts: the project's bound stays with `cancelled_landings_retry_to_the_project_bound_and_release_adds_one_attempt`.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, D, GOAL, deploy_closing};

/// The project lands and closes once before its closer holds.
const ONCE: &[u8] = b"[landing]\nlanding_attempts = 1\n";

/// The goal's landing, once its closer has made it: the closer's second delegate, after the close.
fn landing_of(d: &mut D, goal: u64) -> Option<u64> {
    let [_, closer] = d.children(goal)[..] else { return None };
    let [_, landing] = d.children(closer)[..] else { return None };
    Some(landing)
}

/// The goal held at its landing, which the person cancels: the goal, its closer and its landing.
fn cancelled_landing() -> (D, u64, u64, u64) {
    let mut d = deploy_closing();
    d.add_way(&[(b".temper/landing.toml", ONCE)]);
    let goal = d.work(&GOAL, Ask::words("Add a file").file("added.md", "one"));
    d.run_until("the goal's landing", |d| landing_of(d, goal).is_some());
    let closer = d.children(goal)[1];
    let landing = landing_of(&mut d, goal).expect("the goal's landing");
    d.cancel_task(landing, "end this landing");
    d.run_until("the closer holds", |d| d.task(closer).hold.is_some());
    let hold = d.task(closer).hold.expect("the closer is held");
    let words = String::from_utf8_lossy(&hold);
    assert!(words.contains(&format!("the landing T{landing} ended cancelled")), "{words}");
    (d, goal, closer, landing)
}

#[test]
fn a_cancelled_landing_released_makes_a_new_landing_and_lands() {
    let (mut d, goal, closer, landing) = cancelled_landing();
    d.release(closer);
    d.run_until_quiet();
    let view = d.task(goal);
    assert!(matches!(view.phase, PhaseLine::Ended) && view.done, "the goal ended done: {:?}", view.result);
    assert_eq!(d.file(b"main", b"added.md").as_deref(), Some(b"one".as_slice()), "the new landing landed it");
    let new = *d.children(closer).last().expect("the closer's new landing");
    assert_ne!(new, landing, "a release made a new landing");
    assert!(d.task(new).done, "the new landing ended done");
}

#[test]
fn a_cancelled_landing_released_reports_when_main_already_holds_the_goal() {
    let (mut d, goal, closer, _) = cancelled_landing();
    d.main_takes(&format!("temper/{goal}/g{goal}"));
    d.release(closer);
    d.run_until_quiet();
    let view = d.task(goal);
    assert!(matches!(view.phase, PhaseLine::Ended) && view.done, "the goal ended done: {:?}", view.result);
    assert_eq!(d.file(b"main", b"added.md").as_deref(), Some(b"one".as_slice()), "main holds the goal's file");
    let result = String::from_utf8_lossy(&view.result.expect("the goal's result")).into_owned();
    assert!(result.contains("The landing: none, its base already held the goal's branch."), "{result}");
}
