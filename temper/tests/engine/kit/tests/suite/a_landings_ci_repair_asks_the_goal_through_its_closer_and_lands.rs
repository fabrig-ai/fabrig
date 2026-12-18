//! A question the repair of a goal's landing asks goes to the goal through its closer, and the goal's answer reaches
//! the repair, which fixes the landing: the goal lands. A resolution of the landing asks the same way.
//!
//! A port of `closer_questions.rs`'s `a_landings_ci_repair_asks_the_goal_through_its_closer_and_goes_on` and
//! `a_landings_resolution_asks_the_goal_through_its_closer_and_goes_on`. The port drops the closer's relay row, its
//! links and the prefix the question carries up (`the_closer_links_its_landings_question_to_its_question_for_the_goal`
//! stays), and the restart oracle's cut between the question and its answer (`a_restart_keeps_the_closers_question_and_relays_its_answer` stays).
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, D, GOAL, Who, deploy_closing};

const QUESTION: &str = "Two reds remain: known reds, or change the golden test's policy?";

/// The goal's landing, once it exists: the closer's second delegate, after the close.
fn landing_of(d: &mut D, goal: u64) -> Option<u64> {
    let [_, closer] = d.children(goal)[..] else { return None };
    let [_, landing] = d.children(closer)[..] else { return None };
    Some(landing)
}

/// The goal ended done, its question was asked of the landing and the goal's default answer reached the asker.
fn asked_and_answered(d: &mut D, goal: u64, landing: u64) {
    let view = d.task(goal);
    assert!(matches!(view.phase, PhaseLine::Ended) && view.done, "the goal ended done: {:?}", view.result);
    assert!(d.task(landing).done, "the landing ended done");
    let [asked] = d.asked() else { panic!("one question asked: {:?}", d.asked()) };
    assert_eq!(asked.to, landing, "the repair asked its landing");
    let question = d.question(asked.to, asked.question);
    assert_eq!(question.words.as_ref(), QUESTION.as_bytes());
    assert_eq!(question.answer.as_deref(), Some(b"Proceed".as_slice()), "the goal's answer reached the repair");
}

#[test]
fn a_landings_ci_repair_asks_the_goal_through_its_closer_and_lands() {
    let mut d = deploy_closing();
    let goal = d.work(&GOAL, Ask::words("Add a file").file("added.md", "one"));
    d.run_until("the landing", |d| landing_of(d, goal).is_some());
    let landing = landing_of(&mut d, goal).expect("the goal's landing");
    d.next(Who::Task(landing), Act::Ask(QUESTION));
    d.ci_fails(landing, 1);
    d.push(b"main", "beside.md", "main moves");
    d.run_until_quiet();
    assert_eq!(d.file(b"main", b"added.md").as_deref(), Some(b"one".as_slice()));
    asked_and_answered(&mut d, goal, landing);
}

#[test]
fn a_landings_resolution_asks_the_goal_through_its_closer_and_lands() {
    let mut d = deploy_closing();
    let goal = d.work(&GOAL, Ask::words("Add a file").file("file", "the goal"));
    d.run_until("the landing", |d| landing_of(d, goal).is_some());
    let landing = landing_of(&mut d, goal).expect("the goal's landing");
    d.next(Who::Task(landing), Act::Leave);
    d.next(Who::Task(landing), Act::Ask(QUESTION));
    d.push(b"main", "file", "the owner");
    d.run_until_quiet();
    assert_eq!(
        d.file(b"main", b"file").as_deref(),
        Some(b"the goal".as_slice()),
        "the resolution kept the goal's file"
    );
    asked_and_answered(&mut d, goal, landing);
}
