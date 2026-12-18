//! A change's claims are checked in one fixed order, and counted before the findings they name are looked up
//! (temper/docs/design/domain/finding-proofs.md, 3–4).
use super::*;
use crate::change_claims::{AdmitClaims, ClaimLine};

const SUITE: &[u8] = b"suite.findings::claimed";
const REVERTED: api::Commit = [41; 32];

type Sent<'a> = &'a [(u32, Option<&'a [u8]>)];

/// A landed project with findings 4 (QA) and 5 (feedback); its tier reports `JUnit` when `junit`.
fn project(junit: bool) -> Domain {
    let mut d = restoring(None);
    let format = if junit { p::Format::Junit } else { p::Format::Lines };
    configure_tiers(&mut d, Box::new([Tier { format, ..browser_tier(Follows::Landing) }]));
    for (number, kind) in [(4, FindingKind::Qa), (5, FindingKind::Feedback)] {
        let mut row = proofs::file(&mut d, kind);
        row.number = number;
        d.commit_finding(&LIMITS, FindingWrite { row, erase: None }, &mut Queue::uncapped());
    }
    d
}

fn change(body: &[u8]) -> ChangeRow {
    let mut change = fixtures::opening_row();
    change.task = CHANGE;
    change.repository = REPO;
    change.body = body.into();
    change
}

fn lines(lines: Sent<'_>) -> AdmitClaims {
    AdmitClaims {
        lines: lines.iter().map(|&(finding, test)| ClaimLine { finding, test: test.map(Box::from) }).collect(),
        reverts: Box::new([REVERTED]),
    }
}

fn refusal(d: &Domain, body: &[u8], sent: Sent<'_>) -> String {
    let refused = d.check_change_claims(5, &change(body), REPO, lines(sent)).expect_err("the claims are refused");
    String::from_utf8(refused.into_vec()).expect("refusal words")
}

#[test]
fn admission_checks_orphans_existence_and_conflicts_in_order() {
    let d = project(true);
    let body = b"Repair checkout\n\nFixes-finding: 4\nFinding-test: 4 body.T";
    let cases: [(Sent<'_>, &str); 3] = [
        (&[(98, None), (99, Some(SUITE))], "Finding-test names finding 99, which no Fixes-finding line claims"),
        (&[(98, None), (4, Some(SUITE))], "finding 5/98 does not exist"),
        (&[(4, Some(SUITE))], "finding 5/4 is named with two tests: body.T and suite.findings::claimed"),
    ];
    for (sent, why) in cases {
        assert_eq!(refusal(&d, body, sent), format!("the change's claims: {why}"));
    }
}

#[test]
fn admission_counts_distinct_body_and_sent_claims_before_checking_existence() {
    let d = project(true);
    let body: Vec<u8> = (1_u32..=8)
        .fold(b"Repair checkout\n".to_vec(), |body, n| [body, format!("\nFixes-finding: {n}").into_bytes()].concat());
    assert_eq!(
        refusal(&d, &body, &[(4, None), (9, None)]),
        "the change's claims: a change claims at most 8 findings; this one claims 9: 1, 2, 3, 4, 5, 6, 7, 8, 9"
    );
}

#[test]
fn admission_requires_a_test_and_a_lines_report_is_not_enumeration() {
    let d = project(true);
    assert_eq!(
        refusal(&d, b"Repair checkout", &[(4, None)]),
        "the change's claims: finding 5/4 is proved by a test: name it in a line Finding-test: 4 TEST"
    );
    let d = project(false);
    let repository = d.repository(REPO).unwrap();
    let name = format!("{}/{}", String::from_utf8_lossy(&repository.owner), String::from_utf8_lossy(&repository.name));
    assert_eq!(
        refusal(&d, b"Repair checkout", &[(4, None), (4, Some(SUITE))]),
        format!("the change's claims: finding 5/4's test: no gate or tier of {name} lists the tests it runs")
    );
}
