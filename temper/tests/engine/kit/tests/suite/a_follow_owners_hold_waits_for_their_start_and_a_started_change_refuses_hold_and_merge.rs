//! An owner's hold keeps a follow's change from starting until their own start lifts it; once the change has
//! started producing, the follow refuses a hold and a merge of it, in the words the owner's command shows.
//! A port of `follow_changes.rs`'s `owner_hold_is_lifted_by_start_and_started_changes_refuse_hold_and_merge`.
//!
//! The port drops the check that a held change has no delegate (the page shows the hold, which says as much).
use temper_engine_kit::{Ask, CHANGE, FollowStart, FollowState, OwnerAct, deploy_following};

#[test]
fn a_follow_owners_hold_waits_for_their_start_and_a_started_change_refuses_hold_and_merge() {
    let mut d = deploy_following();
    let owner = d.owner();
    d.offer_follow(owner, FollowStart::Owner, None);
    for words in ["Fix handoff", "Fix build"] {
        d.work(&CHANGE, Ask::words(words).file(format!("src/{}.c", words.len()), "int x;\n"));
        d.run_until_quiet();
    }
    let page = d.follow();
    let [first, second] = page.queue.as_slice() else { panic!("two landings queued: {page:?}") };
    d.follow_act(owner, &OwnerAct::Hold(first.after, "waits for the handoff fix")).expect("the owner holds");
    let held = FollowState::HeldByOwner(b"waits for the handoff fix".as_slice().into());
    assert_eq!(d.follow().queue[0].state, held);
    d.follow_act(owner, &OwnerAct::Start(first.after)).expect("their start lifts the hold");
    d.run_until_quiet();
    assert_eq!(d.follow().queue[0].state, FollowState::Producing);
    for act in [OwnerAct::Hold(first.after, "too late"), OwnerAct::Merge(vec![first.after, second.after])] {
        let refused = d.follow_act(owner, &act).expect_err("a started change refuses");
        assert!(refused.ends_with("the change has started producing"), "{refused}");
    }
    d.close();
}
