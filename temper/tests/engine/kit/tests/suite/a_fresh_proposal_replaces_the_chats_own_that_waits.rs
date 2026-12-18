//! A chat that proposes again replaces its own proposal that still waits: the owners can accept only the fresh one,
//! and the run hears that one accepted.
//! A port of `configuring.rs`'s `a_chats_fresh_proposal_replaces_its_own_that_waits`.
use temper_engine_kit::{Act, D, Decision, Who, chat_instructions, deploy};

#[test]
fn a_fresh_proposal_replaces_the_chats_own_that_waits() {
    let mut d = deploy();
    let revision = d.settings_revision();
    let propose = |words| D::propose_settings(revision, vec![chat_instructions(words)], "Push early");
    let calls = vec![propose("Push each complete change."), propose("Push each complete change. Keep commits small.")];
    d.next(Who::Charter("ask-temper"), Act::Call(calls));
    let chat = d.asking_chat("Explain how our work runs");
    let [first, fresh] = d.proposals()[..] else { panic!("two proposals: {:?}", d.proposals()) };
    let owner = d.owner();
    let refused = d.try_decide_settings(owner, chat, first, Decision::Accept { moves: false });
    assert!(refused.is_err(), "the replaced proposal cannot be accepted");
    assert_eq!(d.settings_revision(), revision);
    d.decide_settings(chat, fresh, Decision::Accept { moves: false });
    assert_eq!(d.settings_revision(), revision + 1);
    assert_eq!(d.heard_decisions(chat), [format!("accepted: revision {} made", revision + 1)]);
}
