//! A retained escalation decision keeps the reason the core admitted.
use super::kit;
use jig_client::contract as c;
use jig_client_protocol_link::translate::reads as client;
use jig_client_protocol_wire::Record as _;
use jig_domain_core::{EscalationDecisionRecord, reads};
use jig_domain_people::EscalationDecision;
use jig_protocol_engine_clients::{Private, translate as engine};
use skein_lib::Wall;

#[test]
fn a_retained_escalation_keeps_the_whole_rejection_reason() {
    let task = kit::task_document();
    let shells = kit::links();
    for profile in kit::profiles() {
        let reason = vec![b'x'; skein_lib::usize_of(profile.core.escalation_reason_bytes)].into_boxed_slice();
        let value = reads::Answer::Ended(Box::new(reads::Ended {
            value: reads::EndedValue::Escalation {
                task: Box::new(task.clone()),
                decision: EscalationDecisionRecord {
                    project: task.project,
                    requester: 1,
                    task: task.chip.number,
                    revision: 1,
                    by: 2,
                    at: Wall::EPOCH,
                    decision: EscalationDecision::Reject { reason: reason.clone() },
                },
                hold: None,
            },
            at: Some(Wall::EPOCH),
            by: None,
        }));
        let wire = &profile.jig.clients.wire;
        let record =
            engine::document(&value, &[], &Private::none(), wire).expect("engine projects the retained decision");
        let bytes = record.encode(wire).expect("engine encodes the retained decision");
        for (shell, limits) in &shells {
            let decoded = client::value(&bytes, limits).unwrap_or_else(|why| {
                panic!("{} {shell}: refusal reading a {}-byte rejection reason: {why:?}", profile.name, reason.len())
            });
            let c::ReadValue::Ended(ended) = decoded else { panic!("{shell}: expected a retained decision") };
            let c::EndedValue::Escalation { decision, .. } = ended.value else {
                panic!("{shell}: expected a retained escalation")
            };
            let c::EscalationDecision::Reject { reason: received } = decision.decision else {
                panic!("{shell}: expected the rejection")
            };
            assert!(received.bytes() == reason.as_ref(), "{} {shell}: receive the whole reason", profile.name);
        }
    }
}
