use super::*;

const TASK: u64 = 61;

/// A direct turn that could not push holds with the candidate and branch it tried and the words the job gave,
/// whether the push failed or its answer was lost; where the push landed or went stale, no account is given.
#[test]
fn a_direct_turns_failed_push_holds_with_its_candidate_and_branch() {
    const WHY: &[u8] = b"lease could not be pushed";
    let words = |push: Option<LandingPush>, direct: bool| {
        let mut d = domain();
        outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
        let mut row = merge_landing_row(true);
        row.landing.task = TASK;
        row.direct = direct;
        row.push = push;
        row.landing.phase =
            policy::Phase::Held { was: Box::new(policy::Phase::Turn { at: env().wall }), why: policy::Hold::Turn };
        row.landing.members[0].candidate = Some(fixtures::HEAD);
        row.landing.branch = Box::from(b"temper/1/g1".as_slice());
        outputs(&mut d, Event::Restore { record: Stored::Landing(row) });
        d.landing_hold_words(TASK)
    };
    let hex = "03".repeat(32);
    let expected = format!("turn: push of {hex} to temper/1/g1: lease could not be pushed");
    for push in [LandingPush::Failed(WHY.into()), LandingPush::Lost(WHY.into())] {
        assert_eq!(words(Some(push), true).as_deref(), Some(expected.as_bytes()));
    }
    for push in [Some(LandingPush::Landed), Some(LandingPush::Stale), None] {
        assert_eq!(words(push, true), None, "no push failed");
    }
}
