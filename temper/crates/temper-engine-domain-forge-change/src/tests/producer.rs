//! A conflict met while a producer lives waits for its terminal.
use super::*;

/// What the change decides when its waiting conflict next steps, and what it keeps.
type Outcome = (Decision, State, Option<[u8; 32]>, u32);

/// A change that waits for its producer, with the producer's final push on the branch.
fn waiting(way: crate::Way, mergeable: Status, merge_job: bool, live: bool) -> Outcome {
    let mut c = change(State::WaitingProducer { base: BASE });
    c.way = way;
    let f = Facts { branch: Some(NEW), mergeable, merge_job, ..facts() };
    let h = Heard { delegate_live: live, ..heard() };
    let next = decide(&c, &f, &h);
    (next.decision, next.change.state, next.change.last_head, next.change.resolutions)
}

/// The conflict is judged at the producer's final head, and only once the producer has ended.
#[test]
fn a_conflict_waits_for_its_producers_terminal_and_is_judged_at_its_final_head() {
    let waiting_state = State::WaitingProducer { base: BASE };
    let resolving = State::Resolving { requested: true, base: BASE };
    let preparing = State::Preparing { from: NEW, main: BASE, ready_since: at(1) };
    let wait = (Decision::Wait { until: None }, waiting_state, Some(HEAD), 0);
    for (way, mergeable, merge_job, live, expected) in [
        // A live producer keeps the conflict waiting, whatever the branch shows.
        (crate::Way::Queue, Status::Failed, true, true, wait.clone()),
        (crate::Way::Queue, Status::Passed, true, true, wait),
        // Its last push cleans the conflict: no job and no resolution, the head is checked afresh.
        (crate::Way::Queue, Status::Passed, true, false, (Decision::None, State::Checking { head: NEW }, Some(NEW), 0)),
        // Its last push leaves the conflict: the merge job takes it at that head, or a resolution where there is none.
        (
            crate::Way::Queue,
            Status::Failed,
            true,
            false,
            (Decision::Delegate(Delegate::Merge { base: BASE, from: Some(NEW) }), resolving.clone(), Some(NEW), 1),
        ),
        (
            crate::Way::Queue,
            Status::Failed,
            false,
            false,
            (Decision::Delegate(Delegate::Resolve { base: BASE }), resolving, Some(NEW), 1),
        ),
        // A turn prepares again at that head to judge the conflict.
        (
            crate::Way::Turn,
            Status::Failed,
            true,
            false,
            (Decision::Effect(Effect::Prepare { head: NEW, main: BASE }), preparing, Some(NEW), 0),
        ),
    ] {
        let got = waiting(way, mergeable, merge_job, live);
        assert_eq!(got, expected, "{way:?}, {mergeable:?}, job {merge_job}, live {live}");
    }
}
