//! A member leaving a proving landing, and the round it leaves behind.
use super::{HEAD, NEW, close_round, decide, facts, keyed};
use crate::{Decision, Leave, Phase};

const REFUSING_GATE: u64 = 9;

#[test]
fn a_member_leaves_for_its_cause_and_its_round_closes_with_nobody_landed() {
    let mut held = facts();
    held.members[0].held = true;
    let mut cancelled = facts();
    cancelled.members[0].cancelled = true;
    let mut moved = facts();
    moved.members[0].head = NEW;
    let mut refused = facts();
    refused.members[0].refused = Some(REFUSING_GATE);
    let cases = [
        ("held by a person", held, Leave::Held),
        ("cancelled", cancelled, Leave::Cancelled),
        ("its head moved", moved, Leave::HeadMoved { head: NEW }),
        ("its review refused the prefix", refused, Leave::Refused { gate: REFUSING_GATE }),
    ];
    for (name, f, why) in cases {
        let landing = keyed();
        let left = decide(&landing, &f);
        assert_eq!(left.decision, Decision::Leave { member: 0, why }, "{name}");
        assert_eq!(left.landing.members[0].left, Some(why), "{name}");
        assert_eq!(left.landing.members[0].change, 8, "{name}: the result keeps the member's identity");
        assert_eq!(left.landing.members[0].candidate, Some(HEAD), "{name}: its candidate stays until cleanup");
        let ended = close_round(&left.landing, &f);
        assert_eq!(ended.decision, Decision::Finish, "{name}");
        assert_eq!(ended.landing.phase, Phase::Landed, "{name}");
        assert!(ended.landing.members[0].landed.is_none(), "{name}: nothing of it lands");
        assert_eq!(ended.landing.members[0].left, Some(why), "{name}");
    }
}
