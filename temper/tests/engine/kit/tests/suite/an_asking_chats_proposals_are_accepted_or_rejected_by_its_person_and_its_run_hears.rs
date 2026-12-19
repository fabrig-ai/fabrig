//! An asking chat proposes a change to the settings; its person accepts one proposal, which makes the next
//! revision, and rejects another with a reason, which changes nothing and which the run hears.
//!
//! Carries the engine's half of the world's `chat_accept::an_asking_chat_accepts_its_own_proposal` and
//! `an_asking_chat_rejects_its_own_proposal`: the sheets and the chat's lines are `temper-client-view`'s
//! `a_chat_proposal_offers_rejection_with_a_reason` and `rejecting_in_the_chat_shows_the_reason_in_its_confirmation`
//! (and `temper-client-view-parts`' `cards`' accepted line), and what the acts send `temper-client-domain`'s
//! `rejecting_a_proposal_in_place_is_said_before_it_is_sent` and `temper-client-domain-pages`' `acts` tests.
use temper_engine_kit::{Act, D, Decision, Proposer, Who, chat_instructions, deploy};

#[test]
fn an_asking_chats_proposals_are_accepted_or_rejected_by_its_person_and_its_run_hears() {
    let mut d = deploy();
    let owner = d.owner();
    let revision = d.settings_revision();
    let propose =
        |against, words| Act::Call(vec![D::propose_settings(against, vec![chat_instructions(words)], "Better")]);
    d.next(Who::Charter("ask-temper"), propose(revision, "Answer briefly."));
    let chat = d.asking_chat("Change how chats answer");
    assert_eq!(d.settings_revision(), revision, "a proposal changes nothing");
    let [first] = d.proposals()[..] else { panic!("one proposal") };
    d.decide_settings(owner, Proposer::Task(chat), first, Decision::Accept { moves: false })
        .expect("the owner decides");
    assert_eq!(d.settings_revision(), revision + 1, "accepted, it makes the next revision");
    d.next(Who::Charter("ask-temper"), propose(revision + 1, "Answer at length."));
    d.tell(chat, "Another");
    d.run_until_quiet();
    let [_, second] = d.proposals()[..] else { panic!("a second proposal") };
    d.decide_settings(owner, Proposer::Task(chat), second, Decision::Reject("Keep the current ways of working."))
        .expect("the owner decides");
    assert_eq!(d.settings_revision(), revision + 1, "rejected, it makes nothing");
    let heard = d.heard_decisions(chat);
    assert_eq!(heard.len(), 2, "{heard:?}");
    assert!(heard[0].starts_with("accepted: "), "{heard:?}");
    assert!(heard[1].starts_with("rejected: ") && heard[1].contains("Keep the current ways of working."), "{heard:?}");
}
