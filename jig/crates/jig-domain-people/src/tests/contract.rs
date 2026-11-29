use jig_domain_contract::{effects, ops::party};

use super::fixtures;

#[test]
fn party_payloads_share_the_contracts_types() {
    const PERSON: u64 = 1;
    const PROVIDER: u32 = 2;
    const TEMPLATE: u32 = 1;
    const RECALLED: u32 = 1;
    const CONNECTOR: u16 = 1;
    const REQUIREMENT: u16 = 1;
    const PARAMETERS: u32 = 1;

    // Each explicit type fails to compile if the old path stops being an alias.
    let member: party::Member = fixtures::member(b"work");
    drop::<party::Action>(crate::Action::Batch(Box::new([member])));
    drop::<party::Amendment>(fixtures::unchanged(b"reason"));
    let _: party::Flags = crate::Flags::PLAIN;
    let _: party::Models = crate::Models::ALL;
    drop::<party::PolicyChange>(crate::PolicyChange::Templates {
        overrides: Box::new([crate::TemplateOverride {
            template: TEMPLATE,
            executor: Some(crate::TemplateExecutor::Chosen),
            budget: None,
            deadline: None,
            priority: None,
        }]),
    });
    let _: effects::Judge = crate::Judge { connector: CONNECTOR, requirement: REQUIREMENT, parameters: PARAMETERS };
    let _: party::AccountHolder = crate::AccountHolder::Own;
    drop::<party::AccountChange>(crate::AccountChange::ReadLists { provider: PROVIDER });
    let _: party::Holding = crate::Holding { person: PERSON, role: crate::Role::Owner };
    drop::<party::NoteScope>(crate::NoteScope::Party { party: PERSON });
    drop::<party::NoteChange>(crate::NoteChange::Delete { recalled: RECALLED });
    drop::<party::PersonResult>(crate::PersonResult::Report { words: Box::from(&b"report"[..]) });
    drop::<party::ProposalDecision>(crate::ProposalDecision::Accept);
    drop::<party::EscalationDecision>(crate::EscalationDecision::Release);
    let _: party::Running = crate::Running::Stays;
}
