//! A rejected escalation remains visible while it waits for nobody (domain/people/acts.md, 1).
use super::*;

#[test]
fn a_rejected_escalation_still_held_offers_not_waiting() {
    // A caller can admit a person's rejection reason within its result bound.
    const MESSAGE_BYTES: u32 = 106_462;
    let (mut core, mut limits) = tree_core();
    limits.people.words = MESSAGE_BYTES;
    limits.tasks.message_bytes = MESSAGE_BYTES;
    limits.tasks.result_bytes = MESSAGE_BYTES;
    limits.escalation_reason_bytes = limits.people.words.min(limits.tasks.result_bytes);
    sign_in(&mut core, &limits);
    let chat = new_row(&core, 1, tasks::Funder::Period { project: 1, period: 1 }, None);
    send_task(
        &mut core,
        &limits,
        tasks::Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: ReplyTo::new(Token::new(110)),
            creator: tasks::Party::Person(1),
            batch: Box::new([chat]),
        },
    );
    send_task(&mut core, &limits, tasks::Event::HoldTask { task: 1, why: tasks::Hold::Uncertain { entry: 1 } });
    let revision = core.tasks.escalation(1).unwrap().escalation.revision();
    send_task(
        &mut core,
        &limits,
        tasks::Event::RoutedEscalation { task: 1, revision, holder: tasks::EscalationHolder::Person(1), entry: 1 },
    );
    let mut reason = skein_lib::bytes::zeroed(100_000);
    reason.fill(b'r');
    let decision = jig_domain_people::PartyIntent::one(
        jig_domain_contract::requests::ApplicationScope::Project(1),
        ops::Op::DecideEscalation {
            task: 1,
            revision,
            decision: people::EscalationDecision::Reject { reason: reason.clone() },
        },
    );
    let people::Outcome::EscalationDecided { .. } = ask_now(&mut core, &limits, 2, decision) else {
        unreachable!("the setup decides the escalation");
    };
    let tasks::Escalation::Rejected { reason: kept, .. } = core.tasks.escalation(1).unwrap().escalation else {
        panic!("retained rejection");
    };
    assert_eq!(kept, reason);
    for act in [Act::Release, Act::LeaveHeld, Act::PassUp] {
        assert_eq!(
            offers::admit(&core, &limits, 1, act, &Subject::Escalation { task: 1 }, Wall::EPOCH),
            Admission::Refused(people::Refusal::NotWaiting)
        );
    }
}
