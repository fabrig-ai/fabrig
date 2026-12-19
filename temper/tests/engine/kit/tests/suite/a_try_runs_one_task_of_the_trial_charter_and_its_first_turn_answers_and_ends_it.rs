//! A person's try of an account of their own runs one task of the trial charter; its run's first turn answers
//! the trial and the task ends, and a second turn makes no new run.
//! A port of the domain world's `trials.rs` `a_try_runs_one_task_of_charter_ten_naming_no_llm`, with the first
//! turn's answer ending the task. The port drops the task's own fields and the watch's rows: the trial's states
//! and their waits stay with the world's.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Who, deploy};

#[test]
fn a_try_runs_one_task_of_the_trial_charter_and_its_first_turn_answers_and_ends_it() {
    let mut d = deploy();
    d.next(Who::Charter("trial"), Act::Wait);
    let trial = d.try_account();
    assert_eq!(d.runs(trial), 1, "the try made one run");
    assert!(matches!(d.task(trial).phase, PhaseLine::Active(_)), "the trial is at work: {:?}", d.task(trial).phase);
    d.answer_trial(trial, "Word");
    assert!(matches!(d.task(trial).phase, PhaseLine::Closing(_)), "the answer ends it: {:?}", d.task(trial).phase);
    d.answer_trial(trial, "Too late");
    assert_eq!(d.runs(trial), 1, "no second run starts");
}
