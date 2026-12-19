//! Two asking chats propose against the same revision; the owner accepts one, the other's proposal is withdrawn as
//! stale, and its run proposes afresh against the newest and hears that one accepted.
//! A port of `configuring.rs`'s `a_stale_proposal_is_withdrawn_read_again_and_proposed_afresh`: the revision moves
//! by another chat's proposal here, not by the owner's own change.
use temper_engine_kit::{Act, D, Decision, Proposer, Who, chat_instructions, deploy};

#[test]
fn a_proposal_made_stale_by_another_is_withdrawn_and_proposed_afresh() {
    let mut d = deploy();
    let owner = d.owner();
    let revision = d.settings_revision();
    let propose = |against, words| D::propose_settings(against, vec![chat_instructions(words)], "Push early");
    d.next(Who::Charter("ask-temper"), Act::Call(vec![propose(revision, "Keep commits small.")]));
    let first = d.asking_chat("Explain how our work runs");
    d.next(Who::Charter("ask-temper"), Act::Call(vec![propose(revision, "Push early.")]));
    let second = d.asking_chat("Explain how our work runs");
    d.next(Who::Task(second), Act::Call(vec![propose(revision + 1, "Keep commits small. Push early.")]));
    let [kept, stale] = d.proposals()[..] else { panic!("two proposals: {:?}", d.proposals()) };
    d.decide_settings(owner, Proposer::Task(first), kept, Decision::Accept { moves: false })
        .expect("the owner decides");
    assert_eq!(d.heard_decisions(second), [format!("withdrawn as stale: the newest is {}", revision + 1)]);
    let fresh = d.proposals()[2];
    assert_ne!(fresh, stale);
    d.decide_settings(owner, Proposer::Task(second), fresh, Decision::Accept { moves: false })
        .expect("the owner decides");
    assert_eq!(d.settings_revision(), revision + 2);
}
