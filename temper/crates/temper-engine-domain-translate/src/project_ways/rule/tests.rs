//! A landing rule's card says what it covers, asks, gates and approves, whoever reads it.
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the tests build and read bounded fixture cards"
)]
use super::{card, ways};
use temper_engine_domain_forge::{GateLast, GatePattern, JudgeFreshness, settings};

fn inputs(roles: &[(u32, &[u8], bool)]) -> ways::Inputs {
    ways::Inputs {
        branch: b"main".as_slice().into(),
        repository: None,
        rules: Box::default(),
        sets: Box::default(),
        start: ways::Start::Chat,
        producer: 1,
        reviewer: 2,
        by: temper_engine_domain_forge_change::Way::Turn,
        roles: roles
            .iter()
            .map(|(number, name, yours)| ways::Role {
                number: *number,
                name: (*name).into(),
                yours: *yours,
                holders: 1,
            })
            .collect(),
        agents: Box::default(),
        models: Box::default(),
    }
}

fn rule(segments: &[&[u8]], last: GateLast, enforce: bool) -> settings::LandingRule {
    settings::LandingRule {
        sets: Box::default(),
        pattern: GatePattern { segments: segments.iter().map(|segment| Box::from(*segment)).collect(), last },
        enforce,
        ci: false,
        up_to_date: false,
        pull_request: true,
        gates: Box::default(),
        approvals: Box::default(),
    }
}

fn facts(card: &ways::Card) -> Vec<(&str, &str)> {
    card.facts
        .iter()
        .map(|fact| {
            (
                core::str::from_utf8(&fact.label).expect("fact label"),
                core::str::from_utf8(&fact.value).expect("fact value"),
            )
        })
        .collect()
}

#[test]
fn a_rule_card_names_what_the_rule_covers_asks_gates_and_approves() {
    let exact = |name: &[u8]| GateLast::Exact(name.into());
    let open = |prefix: &[u8]| GateLast::Open(prefix.into());
    let branch = [b"branch".as_slice()];
    let repository = [b"forge".as_slice(), b"host", b"org", b"repo"];
    // An advice rule with two gates and two approvals, over each way a pattern covers branches; the deployment's
    // (kind 1) and a project's (kind 2) cards differ only in their names.
    let advice = |segments: &[&[u8]], last| {
        let mut advice = rule(segments, last, false);
        advice.gates = Box::new([
            settings::RuleGate { number: 1, blocking: true, freshness: JudgeFreshness::Exact },
            settings::RuleGate { number: 2, blocking: false, freshness: JudgeFreshness::Clean },
        ]);
        advice.approvals = Box::new([
            settings::RuleApproval { role: 0, people: 2, freshness: JudgeFreshness::Clean },
            settings::RuleApproval { role: 1, people: 1, freshness: JudgeFreshness::Exact },
        ]);
        advice
    };
    for (kind, rule, covers) in [
        (2, advice(&branch, exact(b"main")), "the branch main"),
        (2, advice(&branch, open(b"temper")), "branches beginning temper"),
        (1, advice(&repository, exact(b"main")), "org/repo's branch main"),
        (1, advice(&repository, open(b"")), "org/repo's every branch"),
        (1, advice(&repository, open(b"temper")), "org/repo's branches beginning temper"),
    ] {
        let drawn = card(&rule, kind, 1, &inputs(&[(0, b"owner", false)]));
        assert_eq!(drawn.who.as_ref(), "a landing rule · advice, enforcing nothing".as_bytes());
        assert_eq!(
            drawn.name.as_ref(),
            if kind == 1 { "the deployment's rule 1" } else { "the project's rule 1" }.as_bytes()
        );
        assert_eq!(
            facts(&drawn),
            [
                ("Covers", covers),
                ("Gates", "the reviewer, advice; the reviewer, advice, at a clean head"),
                // A role the project's policy does not hold is named by its number.
                ("Approvals", "an owner approves ×2; a role 1 approves"),
            ],
            "{kind}: {covers}"
        );
    }
}

#[test]
fn an_enforcing_rule_card_holds_a_merge_and_names_the_readers_part_in_its_approvals() {
    let mut rule = rule(&[b"branch"], GateLast::Open(Box::default()), true);
    rule.ci = true;
    rule.up_to_date = true;
    let drawn = card(&rule, 2, 1, &inputs(&[]));
    assert_eq!(drawn.who.as_ref(), "a landing rule · holds a merge until it is met".as_bytes());
    assert_eq!(facts(&drawn), [("Covers", "every branch"), ("Asks", "CI, up to date")]);
    rule.approvals = Box::new([settings::RuleApproval { role: 0, people: 1, freshness: JudgeFreshness::Clean }]);
    for (yours, approves) in [(true, "you approve"), (false, "an owner approves")] {
        let drawn = card(&rule, 2, 1, &inputs(&[(0, b"owner", yours)]));
        assert_eq!(facts(&drawn)[2], ("Approvals", approves), "yours: {yours}");
    }
}
