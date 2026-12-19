//! A landing rule that asks people to approve is refused at the call where the roster cannot supply them.
use super::{restore_forge, two_forges};
use crate::KindValue;
use jig_domain_contract::settings::{Member, PartyKind, Roster};
use jig_domain_people as people;
use temper_engine_domain_forge::{self as forge, settings};
use temper_engine_domain_settings::kinds::call_approval_refusal;

const PROJECT: u32 = 5;

fn rule(people: u32, pull_request: bool) -> settings::LandingRule {
    settings::LandingRule {
        sets: Box::new([]),
        pattern: forge::GatePattern {
            segments: Box::new([b"forge".as_slice().into()]),
            last: forge::GateLast::Open(Box::new([])),
        },
        enforce: true,
        ci: pull_request,
        up_to_date: pull_request,
        pull_request,
        gates: Box::new([]),
        approvals: Box::new([settings::RuleApproval { role: 0, people, freshness: forge::JudgeFreshness::Clean }]),
    }
}

fn member(number: u64, kind: PartyKind, subject: &[u8]) -> Member {
    Member {
        number,
        kind,
        role: people::Role::Owner,
        identity: people::IdentityKey { provider: 3, subject: subject.into() },
    }
}

/// A rule asking approvals of a role counts the roster's people in temper where it asks no pull request, and
/// refuses it where the forge is the playground's, which has no accounts to approve from.
#[test]
fn an_approval_rule_is_judged_against_the_roster_at_the_call() {
    const ONE_SHORT: &str = "project 5 role 0 requires 2 distinct people in temper; currently 1 eligible. Add people with that role, then propose afresh, or remove the approval requirement.";
    const FAKE: &str = "project 5: the playground's forge has no accounts, so no one can approve there. Name a branch pattern or a project that leaves its repository out, or remove the approval requirement.";
    let (mut domain, env) = two_forges();
    let roster = Roster {
        scope: PROJECT,
        members: Box::new([member(1, PartyKind::Person, b"owner"), member(2, PartyKind::Service, b"service")]),
    };
    let refusal = |domain: &crate::Domain, rule: settings::LandingRule| {
        let value = KindValue {
            kind: 1,
            scope: 0,
            number: 1,
            value: settings::SizedValue { value: settings::Value::Rule(rule), size: 128 },
        };
        call_approval_refusal(&domain.forge, &roster, &[value])
            .map(|words| String::from_utf8_lossy(&words).into_owned())
    };
    // The service does not count: one person where two are asked.
    assert_eq!(refusal(&domain, rule(2, false)).as_deref(), Some(ONE_SHORT));
    assert_eq!(refusal(&domain, rule(1, false)), None);
    let mut playground = temper_engine_step_kit::project_charters::connected_forge_record(1, None);
    playground.mode = forge::Mode::Fake;
    restore_forge(&mut domain, &env, forge::Stored::Forge(playground));
    assert_eq!(refusal(&domain, rule(1, false)), None, "no pull request, no forge account is asked");
    assert_eq!(refusal(&domain, rule(1, true)).as_deref(), Some(FAKE));
}
