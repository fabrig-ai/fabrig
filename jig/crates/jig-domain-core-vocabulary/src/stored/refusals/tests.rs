use super::{CallPart, CallRefusal, RefusalContext as At};
use jig_domain_contract::effects::{Answer, Finding, Source};
use jig_domain_contract::ops::{Capacity, CapacityAction, CapacityCause, Problem, Refusal, Refused, Why, notes, party};

#[test]
fn every_call_refusal_reads_whole_and_rebuilds_its_part() {
    let problem = Problem {
        task: Some(7),
        why: Refusal::Kept,
        blocked_by: Some(Box::new([8, 9])),
        deferral: None,
        capacity: Some(Capacity {
            project: Some(2),
            by: jig_domain_contract::ops::Party::Task(7),
            action: CapacityAction::Message { task: 8, number: 17 },
            cause: CapacityCause::Inbox { task: 8, messages: 11, bytes: 512 },
        }),
        recipe: Some(Box::from(b"recipe words".as_slice())),
    };
    let findings: Box<[Finding]> = Box::new([Finding::Spend { source: Source::Task }, Finding::RunBudget]);
    let answer = Answer::Refuse;
    let now = party::Moved::Spec { revision: 10 };
    let owner = party::HoldOwner::Task { task: 9 };
    let note = notes::Refusal::PastBound { bytes: 61, bound: 60 };
    let settings = party::Refusal::Stale { newest: 5 };
    for (part, context, why) in [
        (CallPart::SettingsRefused(settings.clone()), At::Direct, Why::Refusal(settings)),
        (
            CallPart::HoldOwner { task: 7, hold: 29, revision: 10, owner },
            At::Direct,
            Why::HoldOwner { task: 7, hold: 29, revision: 10, owner },
        ),
        (CallPart::Again { task: 7, required: true }, At::Direct, Why::Again { task: 7, required: true }),
        (CallPart::Moved { task: 7, now }, At::Direct, Why::Moved { task: 7, now }),
        (
            CallPart::EffectDenied { answer, findings: findings.clone() },
            At::Effect,
            Why::Denied { answer, findings: findings.clone() },
        ),
        (
            CallPart::ToolDenied { answer, findings: findings.clone() },
            At::Tool,
            Why::Denied { answer, findings: findings.clone() },
        ),
        (
            CallPart::DelegationDenied { answer, findings: findings.clone() },
            At::Delegation,
            Why::Denied { answer, findings },
        ),
        (CallPart::ControlDenied { answer }, At::Control, Why::Denied { answer, findings: Box::new([]) }),
        (CallPart::EffectRefused(problem.clone()), At::Effect, Why::Problem(problem.clone())),
        (CallPart::EscalationRefused(problem.clone()), At::Escalation, Why::Problem(problem.clone())),
        (CallPart::ProposalRefused(problem.clone()), At::Proposal, Why::Problem(problem.clone())),
        (CallPart::ControlRefused(problem.clone()), At::Control, Why::Problem(problem.clone())),
        (CallPart::MessageRefused(problem.clone()), At::Message, Why::Problem(problem.clone())),
        (CallPart::SubscriptionRefused(problem.clone()), At::Subscription, Why::Problem(problem.clone())),
        (CallPart::DelegationRefused(problem.clone()), At::Delegation, Why::Problem(problem)),
        (CallPart::NoteRefused(note), At::Direct, Why::Note(Box::new(note))),
        (CallPart::Unavailable, At::Direct, Why::Unavailable),
    ] {
        let expected = CallRefusal { refused: Refused { at: None, why }, context };
        assert_eq!(part.clone().into_refusal(), Some(expected.clone()));
        assert_eq!(expected.into_part(), Some(part));
    }
    assert_eq!(CallPart::PassedUp { task: 7 }.into_refusal(), None);
}
