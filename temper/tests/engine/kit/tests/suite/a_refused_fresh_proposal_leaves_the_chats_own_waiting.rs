//! A chat's second proposal that the call refuses (it is made against a revision not yet made) leaves its first
//! proposal waiting: the owner accepts it.
//! A port of `configuring.rs`'s `a_chats_refused_fresh_proposal_leaves_its_own_waiting`.
use temper_engine_kit::{Act, CallAnswer, D, Decision, Who, chat_instructions, deploy};

#[test]
fn a_refused_fresh_proposal_leaves_the_chats_own_waiting() {
    let mut d = deploy();
    let revision = d.settings_revision();
    let propose = |against| D::propose_settings(against, vec![chat_instructions("Push early.")], "Push early");
    d.next(Who::Charter("ask-temper"), Act::Call(vec![propose(revision), propose(revision + 1)]));
    let chat = d.asking_chat("Explain how our work runs");
    let [first] = d.proposals()[..] else { panic!("one proposal: {:?}", d.proposals()) };
    assert!(matches!(d.called()[1].answer, CallAnswer::SettingsRefused(_)), "{:?}", d.called()[1].answer);
    d.decide_settings(chat, first, Decision::Accept { moves: false });
    assert_eq!(d.settings_revision(), revision + 1);
}
