use super::{Filer, Holder, forge, people, triage_kept};
use forge::{Finding, FindingHolding, FindingKind, FindingState, HoldingState, Severity};
use jig_domain_contract::settings::{Member, PartyKind, Roster};
use skein_lib::Wall;

#[test]
fn a_task_holding_reaches_only_project_owners_when_raised() {
    const OWNER: u64 = 1;
    const MEMBER: u64 = 2;
    const TASK: u64 = 42;
    let roster = Roster {
        scope: 7,
        members: [
            Member {
                number: OWNER,
                role: people::Role::Owner,
                kind: PartyKind::Person,
                identity: jig_domain_contract::lifecycle::IdentityKey {
                    provider: 1,
                    subject: b"owner".as_slice().into(),
                },
            },
            Member {
                number: MEMBER,
                role: people::Role::Member,
                kind: PartyKind::Person,
                identity: jig_domain_contract::lifecycle::IdentityKey {
                    provider: 1,
                    subject: b"member".as_slice().into(),
                },
            },
        ]
        .into(),
    };
    let mut row = Finding {
        filed_tests: None,
        proof: None,
        claims: 0,
        claim: None,
        rate: None,
        trials: None,
        ask: None,
        proved: None,
        project: roster.scope,
        number: 1,
        kind: FindingKind::Qa,
        severity: Severity::High,
        area: None,
        state: FindingState::Routed,
        title: b"Broken test".as_slice().into(),
        body: b"Reproduces from a fresh start".as_slice().into(),
        filer: Filer::Party(OWNER),
        at: Wall::EPOCH,
        why: None,
        hander: None,
        goal: Some(TASK),
        reason: None,
        signature: None,
        seen: None,
        blame: None,
        cleared: None,
        repair: None,
        escalation: None,
        holding: None,
    };
    // The routed task's holding can name a different holder than the area's rule.
    let held = Holder::Party(MEMBER);
    for (state, raised) in [(HoldingState::Blocked, true), (HoldingState::Delivered, false)] {
        row.holding = Some(FindingHolding {
            generation: 1,
            holder: Some(TASK),
            since: row.at,
            state,
            due: None,
            raised,
            heard: None,
        });
        for filter in [
            None,
            Some(FindingState::New),
            Some(FindingState::Routed),
            Some(FindingState::Backlog),
            Some(FindingState::Dropped),
        ] {
            for (party, expected) in [(OWNER, raised), (MEMBER, false)] {
                assert_eq!(
                    triage_kept(&row, filter, true, held, party, Some(&roster)),
                    expected,
                    "{filter:?}, party {party}, raised {raised}"
                );
            }
            assert_eq!(
                triage_kept(&row, filter, false, held, MEMBER, Some(&roster)),
                filter.is_none() || filter == Some(row.state)
            );
        }
    }
}
