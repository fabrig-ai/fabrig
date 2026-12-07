//! The landing file's check of its requested reruns (temper/docs/design/protocol/landing-file.md, 4).
use crate::settings::judge_reruns;

const RERUN_PROCESSES: u32 = 3;

#[test]
fn landing_flakes_accepts_the_deployment_bound_and_no_reruns() {
    for processes in [0, RERUN_PROCESSES] {
        assert_eq!(judge_reruns(processes, RERUN_PROCESSES), Ok(()));
    }
}

#[test]
fn landing_flakes_refuses_one_past_the_deployment_bound() {
    let past = RERUN_PROCESSES.checked_add(1).unwrap();
    let refused = judge_reruns(past, RERUN_PROCESSES).unwrap_err();
    assert_eq!(refused.words().as_ref(), b"flakes: rerun passes checkout.rerun_processes");
}
