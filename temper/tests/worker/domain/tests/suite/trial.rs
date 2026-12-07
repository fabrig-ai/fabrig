//! Trial jobs run fresh hooks at the pinned revision (temper/docs/design/domain/worker/jobs.md, 2).

use temper_worker_domain_world::whole::trial::{Case, run};

#[test]
fn five_trials_pass_at_the_pinned_commit_and_sum_cpu() {
    run(29, Case::Done).expect("the trial world settles");
}

#[test]
fn the_third_trial_fails_with_the_bounded_output_tail() {
    run(31, Case::Failed).expect("the trial world settles");
}

#[test]
fn exit_three_returns_the_bounded_last_line() {
    run(37, Case::Unrun).expect("the trial world settles");
}

#[test]
fn a_missing_or_refused_trial_hook_is_unrun_with_its_reason() {
    run(41, Case::Missing).expect("the trial world settles");
    run(43, Case::Refused).expect("the trial world settles");
}

#[test]
fn a_timed_out_trial_fails_with_the_reason_at_the_end() {
    run(47, Case::TimedOut).expect("the trial world settles");
}

#[test]
fn a_trial_job_returns_its_passes_when_the_next_trial_no_longer_fits() {
    run(53, Case::Time).expect("the trial world settles");
}
