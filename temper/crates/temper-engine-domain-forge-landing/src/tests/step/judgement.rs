//! Judgement at a round's prefix: asked once per prefix, and again for a rebuilt one.
use super::{NEW, at, decide, prefix, stacked};
use crate::{Combine, Decision, Phase, RoundEnd, Settlement, Status};

const REBUILT: [u8; 32] = [40; 32];

#[test]
fn a_prefix_rebuilt_in_a_new_round_forgets_its_settlement_and_is_judged_again() {
    let (mut landing, mut f) = stacked(1);
    landing.members[0].settled = Some(Settlement { earlier: false, count: 1, files: Box::new([]), cut: false });
    f.members[0].judgement = Status::Pending;
    let asked = decide(&landing, &f);
    assert_eq!(asked.decision, Decision::Judge { member: 0 });
    assert_eq!(asked.landing.members[0].candidate, Some(prefix(0)));
    assert_ne!(decide(&asked.landing, &f).decision, Decision::Judge { member: 0 }, "the first prefix is asked once");

    // Main moves before the turn: the round ends and its prefix is rebuilt.
    let mut stale = asked.landing;
    stale.phase = Phase::Turn { at: at(4) };
    f.members[0].main = NEW;
    let ending = decide(&stale, &f);
    assert_eq!(ending.landing.round.ending, Some(RoundEnd::Stale));
    f.closed = Status::Passed;
    assert_eq!(decide(&ending.landing, &f).decision, Decision::Delete { member: 0 });
    f.members[0].deleted = Status::Passed;
    let clean = decide(&ending.landing, &f);
    assert_eq!(clean.decision, Decision::Stale);
    let member = &clean.landing.members[0];
    assert_eq!((member.settled.as_ref(), member.judging, member.asked), (None, false, None));

    f.members[0].candidate = None;
    let prepare = decide(&clean.landing, &f);
    assert_eq!(prepare.decision, Decision::Prepare { member: 0, head: f.members[0].head, main: NEW });
    f.members[0].candidate = Some((REBUILT, Combine::Merge));
    f.opened = Some(100);
    f.members[0].judgement = Status::Pending;
    let proving = decide(&prepare.landing, &f);
    assert_eq!(proving.landing.members[0].candidate, Some(REBUILT));
    assert_eq!(proving.landing.members[0].settled, None, "the clean job report leaves nothing settled");
    let again = decide(&proving.landing, &f);
    assert_eq!(again.decision, Decision::Judge { member: 0 }, "the rebuilt prefix is judged again");
    assert_eq!(again.landing.preparation, 2);
}
