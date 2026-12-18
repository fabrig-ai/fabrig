//! An owner rejects an asking chat's proposal with a reason; its run hears the reason, revises and proposes again,
//! and the revision is accepted.
//! A port of `configuring.rs`'s `a_rejected_proposal_is_revised`.
use temper_engine_kit::{Act, D, Decision, Who, chat_instructions, deploy};

#[test]
fn a_rejected_proposal_is_revised() {
    let mut d = deploy();
    let revision = d.settings_revision();
    let propose = |words| D::propose_settings(revision, vec![chat_instructions(words)], "Push early");
    d.next(Who::Charter("ask-temper"), Act::Call(vec![propose("Push every edit.")]));
    d.next(Who::Charter("ask-temper"), Act::Call(vec![propose("Push each complete change.")]));
    let chat = d.asking_chat("Explain how our work runs");
    let first = d.proposals()[0];
    d.decide_settings(chat, first, Decision::Reject("Push each complete change instead."));
    assert_eq!(d.settings_revision(), revision, "rejecting changes no settings");
    assert_eq!(d.heard_decisions(chat), ["rejected: Push each complete change instead."]);
    let revised = d.proposals()[1];
    assert_ne!(revised, first);
    d.decide_settings(chat, revised, Decision::Accept { moves: false });
    assert_eq!(d.settings_revision(), revision + 1);
    let accepted = format!("accepted: revision {} made", revision + 1);
    assert_eq!(d.heard_decisions(chat).last(), Some(&accepted));
}
