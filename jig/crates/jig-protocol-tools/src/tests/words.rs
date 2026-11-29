use super::fixtures::{self, PROPOSAL, SUBSCRIPTION, TARGET};
use jig_domain_tasks::{MessageKind, NoticeState, SubscriptionKind};

#[test]
fn an_escalation_reads_with_its_task_and_hold_revision() {
    let word = fixtures::word(MessageKind::Escalation { task: TARGET, revision: 2 });
    assert_eq!(crate::words(&word).as_ref(), b"Escalation: task 3 is held at hold revision 2:\nHello");
}
#[test]
fn a_held_notice_reads_with_its_hold_revision() {
    let word = fixtures::word(MessageKind::Notice {
        subscription: SUBSCRIPTION,
        target: TARGET,
        state: NoticeState::Held { revision: 2 },
    });
    assert_eq!(crate::words(&word).as_ref(), b"Task 3 is held at hold revision 2:\nHello");
}
#[test]
fn an_unreadable_notice_explains_why_the_watch_ended() {
    let word = fixtures::word(MessageKind::Notice {
        subscription: SUBSCRIPTION,
        target: TARGET,
        state: NoticeState::Unreadable,
    });
    assert_eq!(
        crate::words(&word).as_ref(),
        b"The watch on task 3 ended because your tree's requester no longer reads it."
    );
}

const DECISIONS: [(bool, &[u8]); 2] =
    [(true, b"Proposal accepted 2:\nHello".as_slice()), (false, b"Proposal rejected 2:\nHello".as_slice())];
#[test]
fn a_proposal_decision_reads_as_inbox_words_did() {
    for (accepted, expected) in DECISIONS {
        let word = fixtures::word(MessageKind::ProposalDecision { proposal: PROPOSAL, accepted });
        assert_eq!(crate::words(&word).as_ref(), expected, "accepted: {accepted}");
    }
}
#[test]
fn a_subscribe_call_may_ask_to_hear_a_tasks_holds() {
    match crate::decode(b"subscribe", br#"{"kind":"task","target":3,"held":true}"#, &fixtures::LIMITS) {
        crate::Decoded::Action(jig_domain_core_vocabulary::NamedAction::Subscribe { kind }) => {
            assert_eq!(kind, SubscriptionKind::Task { target: TARGET, held: true, result: true });
        }
        other @ (crate::Decoded::Action(_)
        | crate::Decoded::Read(_)
        | crate::Decoded::Settings { .. }
        | crate::Decoded::Delegate(_)
        | crate::Decoded::Problem(_)
        | crate::Decoded::NotMine) => panic!("unexpected subscription {other:?}"),
    }
}

#[test]
fn a_settings_outcome_reads_its_revision_or_stale_newest_and_rejection_words() {
    use jig_domain_tasks::SettingsOutcome;
    for (outcome, text) in [
        (SettingsOutcome::Accepted { revision: 3 }, b"Settings proposal 2 accepted at revision 3:\nHello".as_slice()),
        (SettingsOutcome::Rejected, b"Settings proposal 2 rejected:\nHello".as_slice()),
        (SettingsOutcome::Stale { newest: 4 }, b"Settings proposal 2 withdrawn as stale; newest 4:\nHello".as_slice()),
    ] {
        assert_eq!(
            crate::words(&fixtures::word(MessageKind::SettingsDecision { proposal: PROPOSAL, outcome })).as_ref(),
            text
        );
    }
}

#[test]
fn an_owing_notice_tells_the_run_to_ask_its_requester() {
    let mut word = fixtures::word(MessageKind::QuestionOwed);
    word.words =
        b"You owe your requester a question: ask your plan with message, as a question, and wait.".as_slice().into();
    assert_eq!(
        crate::words(&word).as_ref(),
        b"You owe your requester a question: ask your plan with message, as a question, and wait."
    );
}

#[test]
fn a_verdict_message_names_its_code_even_without_reason_words() {
    for (words, expected) in [
        (b"bold".as_slice(), b"Result from task 3:\nverdict 2:\nbold".as_slice()),
        (b"".as_slice(), b"Result from task 3:\nverdict 2".as_slice()),
    ] {
        let mut word = fixtures::word(MessageKind::Result(jig_domain_tasks::ResultKind::Verdict {
            code: 2,
            fields: Box::new([]),
        }));
        word.words = words.into();
        assert_eq!(crate::words(&word).as_ref(), expected);
    }
}
