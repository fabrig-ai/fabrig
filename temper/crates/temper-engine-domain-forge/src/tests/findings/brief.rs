//! The findings section of a goal's brief: whole lines, whole characters, the count of the rest, and the budget
//! it is cut to.
use super::*;
use crate::BriefSource;
use crate::brief_findings::{CLOSE, OPEN, render};
use crate::findings::routed_brief_line;
use skein_lib::bytes::concat;

const GOAL: u64 = 7;
const LINE_BYTES: usize = 256; // The stored line's bound.

fn routed(number: u32, title: &str) -> Finding {
    let mut row = blamed_red(number, FindingState::Routed);
    row.kind = FindingKind::Qa;
    row.blame = None;
    row.goal = Some(GOAL);
    row.title = title.as_bytes().into();
    row
}

fn snapped(rows: impl IntoIterator<Item = Finding>, budget: usize) -> Option<(Box<[u8]>, u64)> {
    let mut d = domain();
    for row in rows {
        d.keep_finding_row(&LIMITS, row);
    }
    let source = d.findings_brief(1, GOAL, u32::try_from(budget).expect("small budget"))?;
    let BriefSource::Findings { lines, count } = source else { panic!("the findings section's source") };
    Some((lines, count))
}

fn line(row: &Finding) -> Box<[u8]> {
    concat(&[routed_brief_line(row).as_ref(), b"\n"])
}

fn section(lines: &[u8], more: &str) -> Box<[u8]> {
    concat(&[OPEN, lines, more.as_bytes(), CLOSE])
}

fn rows() -> [Finding; 3] {
    [routed(3, "Third"), routed(1, "First"), routed(2, "Second")]
}

#[test]
fn a_section_keeps_only_the_goals_uncleared_routed_findings_in_order() {
    let mut other = routed(4, "Of another goal");
    other.goal = Some(GOAL + 1);
    let mut cleared = routed(5, "Cleared");
    cleared.cleared = Some(FindingCleared { run: 1, at: Wall::from_nanos(1) });
    let mut dropped = routed(6, "Dropped");
    dropped.state = FindingState::Dropped;
    let [third, first, second] = rows();
    let expected = concat(&[&line(&first), &line(&second), &line(&third)]);
    assert_eq!(snapped([cleared.clone(), dropped.clone(), other.clone()], 10_000), None, "nothing left to fix");
    let (lines, count) = snapped([third, first, second, other, cleared, dropped], 10_000).expect("routed findings");
    assert_eq!((lines, count), (expected, 3));
    assert_eq!(snapped([], 10_000), None, "no findings, no section");
}

#[test]
fn a_line_names_the_finding_its_kind_severity_proof_and_title() {
    use crate::{FindingProof, ProofChoice};
    let person = ProofChoice { proof: FindingProof::Person, why: Some(b"Needs demonstration".as_slice().into()) };
    // A red's proof is its runs unless chosen; every other kind's is its test.
    for (number, kind, severity, proof, title, expected) in [
        (1, FindingKind::Qa, Severity::High, None, "Broken test", "finding 1/1: qa, high, proof test: Broken test"),
        (
            2,
            FindingKind::Red,
            Severity::High,
            None,
            "Red after landing on main: tier slow",
            "finding 1/2: red, high, proof runs: Red after landing on main: tier slow",
        ),
        (
            3,
            FindingKind::Qa,
            Severity::High,
            Some(person),
            "Broken test",
            "finding 1/3: qa, high, proof person: Broken test",
        ),
    ] {
        let mut row = routed(number, title);
        row.kind = kind;
        row.severity = severity;
        row.proof = proof;
        assert_eq!(routed_brief_line(&row).as_ref(), expected.as_bytes(), "{expected}");
    }
}

#[test]
fn a_cut_keeps_whole_lines_and_counts_the_findings_left_out() {
    let [third, first, second] = rows();
    let kept = line(&first);
    // Room for the first line, and one byte short of the second.
    let budget = OPEN.len() + CLOSE.len() + kept.len() + line(&second).len() - 1;
    let (lines, count) = snapped([third, first, second], budget).expect("routed findings");
    assert_eq!((lines.clone(), count), (kept.clone(), 3));
    assert_eq!(render(&lines, count, 10_000).expect("it fits"), section(&kept, "and 2 more.\n"));
}

#[test]
fn the_total_budget_cuts_again_by_whole_lines() {
    let [third, first, second] = rows();
    let (lines, count) = snapped([third, first.clone(), second.clone()], 10_000).expect("routed findings");
    let both = concat(&[&line(&first), &line(&second)]);
    let one = line(&first);
    let all = render(&lines, count, 10_000).expect("it fits");
    assert_eq!(all, section(&lines, ""), "no marker where nothing is left out");
    let marker = |left: &str| OPEN.len() + CLOSE.len() + left.len();
    let two = render(&lines, count, u32::try_from(marker("and 1 more.\n") + both.len()).expect("small")).expect("fits");
    assert_eq!(two, section(&both, "and 1 more.\n"));
    let first_only = marker("and 2 more.\n") + one.len();
    let cut = render(&lines, count, u32::try_from(first_only).expect("small")).expect("fits");
    assert_eq!(cut, section(&one, "and 2 more.\n"));
    let short = render(&lines, count, u32::try_from(first_only - 1).expect("small")).expect("the marker alone fits");
    assert_eq!(short, section(b"", "and 3 more.\n"));
}

#[test]
fn a_budget_below_its_framing_is_refused_for_good() {
    let (lines, count) = snapped(rows(), 10_000).expect("routed findings");
    let unread =
        render(&lines, count, u32::try_from(OPEN.len() + CLOSE.len() - 1).expect("small")).expect_err("refused");
    assert_eq!(unread.fate, BriefFate::Permanent);
    assert_eq!(unread.words.as_ref(), b"does not fit the brief's budget");
}

#[test]
fn a_line_never_splits_a_utf8_character() {
    const PREFIX: &str = "finding 4294967295/4294967295: feedback, medium, proof test: ";
    let kept = "x".repeat(LINE_BYTES - 1 - PREFIX.len()); // A multibyte character starts at the last byte.
    let mut row = routed(u32::MAX, &format!("{kept}é"));
    row.project = u32::MAX;
    row.kind = FindingKind::Feedback;
    row.severity = Severity::Medium;
    assert_eq!(routed_brief_line(&row).as_ref(), format!("{PREFIX}{kept}").as_bytes());
}
