//! A chat that proposes again while its first proposal waits replaces it: the owner can decide only the fresh one,
//! and the run hears that one accepted and nothing of the first.
//!
//! A port of `configuring.rs`'s `a_chats_fresh_proposal_replaces_its_own_that_waits`. That the run may not withdraw
//! a proposal itself is `temper-engine-smith`'s (`a_refused_message_says_where_its_requester_is`, a `withdraw` row).
use temper_engine_kit::{Act, D, Decision, Proposer, Who, chat_instructions, deploy};

#[test]
fn a_chats_fresh_proposal_replaces_its_own_that_waits() {
    let mut d = deploy();
    let revision = d.settings_revision();
    let propose = |words| D::propose_settings(revision, vec![chat_instructions(words)], "Push each complete change");
    let calls = vec![propose("Push each complete change."), propose("Push each complete change. Keep commits small.")];
    d.next(Who::Charter("ask-temper"), Act::Call(calls));
    let chat = d.asking_chat("Explain how our work runs");
    let [first, fresh] = d.proposals()[..] else { panic!("two proposals: {:?}", d.proposals()) };
    assert_ne!(first, fresh);
    assert_eq!(d.settings_revision(), revision, "a proposal changes nothing");
    let owner = d.owner();
    let replaced = d.decide_settings(owner, Proposer::Task(chat), first, Decision::Accept { moves: false });
    assert!(replaced.is_err(), "the replaced proposal no longer waits: {replaced:?}");
    assert_eq!(d.settings_revision(), revision, "its late acceptance changed nothing");
    d.decide_settings(owner, Proposer::Task(chat), fresh, Decision::Accept { moves: false })
        .expect("the fresh proposal can be accepted");
    d.run_until_quiet();
    assert_eq!(d.settings_revision(), revision + 1);
    assert_eq!(
        d.heard_decisions(chat),
        [format!("accepted: revision {} made", revision + 1)],
        "the run hears the fresh proposal accepted and no withdrawal of the first"
    );
}
