//! A merge into a goal's branch beside the keep's observations: the merge's own tip is no drift, a move is.
use super::*;

/// A goal watching its branch, its merge handed to the forge and not answered.
fn merging_goal(design: bool) -> (Domain, Token) {
    let mut d = if design {
        watched_design_goal()
    } else {
        let mut d = fresh();
        take(&mut d);
        fixtures::answer_next(&mut d, Ok(Answer::Commit(TIP)));
        outputs(&mut d, Event::Names { task: GOAL, resources: Box::new([name(GOAL_BRANCH)]) });
        fixtures::answer_next(&mut d, Ok(Answer::Commit(TIP)));
        d
    };
    let merge = delayed_goal_merge(&mut d);
    (d, merge)
}

/// The keep reads the branch, which the forge shows at `tip`.
fn keep_reads(d: &mut Domain, tip: Commit) -> Box<[Request]> {
    let (call, op) = goal_read(d);
    assert_eq!(op, Op::Read(Read::Branch { branch: GOAL_BRANCH.into() }));
    fixtures::answer(d, call, Ok(Answer::Commit(tip)))
}

#[test]
fn a_goal_merge_observed_before_or_after_its_answer_is_not_drift() {
    for answered_first in [false, true] {
        let (mut d, merge) = merging_goal(false);
        if answered_first {
            finish_goal_merge(&mut d, merge);
            assert_no_goal_drift(&keep_reads(&mut d, MERGED));
        } else {
            assert_no_goal_drift(&keep_reads(&mut d, MERGED));
            assert!(d.hold(&name(GOAL_BRANCH)).unwrap().drift.is_none());
            // The comparison reads the merge's pull back before the merge's own answer comes.
            answer_merge_readback(&mut d);
            finish_goal_merge(&mut d, merge);
        }
        assert_goal_head(&d, MERGED);
        assert_no_goal_drift(&keep_reads(&mut d, MERGED));
        assert_goal_head(&d, MERGED);
    }
}

#[test]
fn a_goal_merge_confirmed_while_its_observation_is_being_compared_is_not_drift() {
    let (mut d, _merge) = merging_goal(false);
    assert_no_goal_drift(&keep_reads(&mut d, MERGED));
    // The keep compares the observed tip with the merge's pull; the merge is answered before the pull's answer.
    let (compare, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(Read::Pull { number: 1, ci: false }));
    let mut out = Queue::uncapped();
    domain::scripted_outcome(
        &mut d,
        &env(),
        MERGING,
        fixtures::CHANGE,
        skein_forge_client::Outcome::Made { made: skein_forge_client::Made::Merged(MERGED), found: false },
        &mut out,
    );
    let mut merged = fixtures::open_pull();
    merged.base = GOAL_BRANCH.into();
    merged.state = skein_forge::api::State::Closed;
    merged.merged = Some(MERGED);
    assert_no_goal_drift(&fixtures::answer(&mut d, compare, Ok(Answer::Pull(merged))));
    assert_no_goal_drift(&keep_reads(&mut d, MERGED));
    assert_goal_head(&d, MERGED);
}

#[test]
fn a_move_of_a_goal_branch_beside_its_merge_is_drift_naming_what_was_expected_and_found() {
    const OLDER: Commit = [3; 32];
    const OUTSIDE: Commit = [6; 32];
    // (move, what the keep finds, the identity named by the forge's news, whether the merge is answered first)
    for (case, found, actor, answered) in [
        ("an outside push", Some(OUTSIDE), 8, false),
        ("a backward move", Some(OLDER), 8, false),
        ("a deletion", None, 0, false),
        ("a forward move with no writer on the branch", Some(OUTSIDE), 8, true),
    ] {
        let (mut d, merge) = merging_goal(!answered);
        if answered {
            finish_goal_merge(&mut d, merge);
            assert!(d.hold(&name(GOAL_BRANCH)).unwrap().design_writers.is_empty(), "{case}");
            assert_no_goal_drift(&keep_reads(&mut d, MERGED));
        } else {
            assert_no_goal_drift(&keep_reads(&mut d, MERGED));
            answer_merge_readback(&mut d);
        }
        let requests = match found {
            Some(head) => observe_goal(&mut d, head, actor),
            None => {
                let (call, _) = goal_read(&mut d);
                fixtures::answer(&mut d, call, Err(Error::Missing))
            }
        };
        assert!(requests.contains(&Request::Drift { task: GOAL, resource: name(GOAL_BRANCH) }), "{case}: {requests:?}");
        let drift = d.hold(&name(GOAL_BRANCH)).unwrap().drift.as_ref().expect("the move is retained");
        assert_eq!(drift.change, DriftChange::Branch { expected: MERGED, observed: found }, "{case}");
    }
}
