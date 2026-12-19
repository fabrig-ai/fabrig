//! What `read_ci what=tests` says of a landing's named tests, from what each tier's evidence and artifact read gave.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "ordinary expectations compose test text and rows"
)]
use super::*;
use skein_forge::api::{self, Commit};
use temper_engine_domain_forge::test_results::{Answer, Artifact, Entry, Evidence, Results};
use temper_engine_domain_forge::{ReceiptRun, TierExecution};

const ROOM: u32 = 8192;
const LANDING: Commit = [0x93; 32];
const IDS: [&str; 4] = ["suite.P", "suite.F", "suite.S", "suite.U"];
const NOT_OBSERVED: &str = "not observed: suite.P\nnot observed: suite.F\nnot observed: suite.S\nnot observed: suite.U";
const COMPACT: &[u8] = br"<testsuite><testcase classname='suite' name='F'><failure/></testcase></testsuite>";
const FULL: &[u8] = br"<testsuite>
    <testcase classname='suite' name='P'/>
    <testcase classname='suite' name='F'><failure/></testcase>
    <testcase classname='suite' name='S'><skipped/></testcase>
</testsuite>";
const CUT: &[u8] = br"<testsuite><testcase classname='suite' name='P'/><testcase classname='suite' name='F'><failure/>";

fn hex(commit: &Commit) -> String {
    String::from_utf8(temper_engine_domain_forge::commit_text(commit).into_vec()).expect("commit in hex")
}

fn tests(ids: &[&str]) -> Box<[Box<[u8]>]> {
    ids.iter().map(|id| Box::from(id.as_bytes())).collect()
}

fn whole() -> TierExecution {
    TierExecution {
        run: ReceiptRun { id: 91, number: 7, url: b"http://forge/org/repo/actions/runs/7".as_slice().into() },
        commit: [0x42; 32],
    }
}

/// The tier's entry once its artifact read answered `read`.
fn read(name: &str, ids: &[&str], read: Result<api::Answer, api::Error>) -> Entry {
    let mut artifact = Artifact { run: 2, whole: whole(), name: name.as_bytes().into(), observed: None };
    artifact.answered(&tests(ids), read);
    Entry { tier: b"slow".as_slice().into(), evidence: Evidence::Artifact(Box::new(artifact)) }
}

fn file(bytes: &[u8], truncated: bool) -> api::Answer {
    api::Answer::File { head: whole().commit, path: b"report.xml".as_slice().into(), bytes: bytes.into(), truncated }
}

fn entry(evidence: Evidence) -> Entry {
    Entry { tier: b"slow".as_slice().into(), evidence }
}

fn heading(artifact: &str) -> String {
    let run = whole();
    format!(
        "slow run 2, its whole run: forge run 7 http://forge/org/repo/actions/runs/7, run id 91, at {}, artifact {artifact}:",
        hex(&run.commit)
    )
}

fn said(named: Answer, room: u32) -> (String, bool) {
    let rendered = answer(&engine::CallAnswer::ReadNamedTests { answer: Box::new(named), room });
    (String::from_utf8(rendered.text().to_vec()).expect("UTF-8 words"), rendered.error())
}

fn results(ids: &[&str], entries: Vec<Entry>) -> Answer {
    Answer::Results(Results { tests: tests(ids), entries: entries.into() })
}

#[test]
fn named_outcomes_say_what_each_tiers_evidence_observed() {
    let missing = "slow: no observed result: the forge no longer has artifact results of forge run 7, or never had it.";
    let rows: Vec<(&str, Entry, String)> = vec![
        (
            "a whole report names each test as it ran",
            read("results", &IDS, Ok(file(FULL, false))),
            format!(
                "{}\npassed: suite.P\nfailed: suite.F\nskipped: suite.S\nnot observed: suite.U",
                heading("results")
            ),
        ),
        (
            "a report cut at the read's bound observes only the cases it closed, and says so",
            read("results", &IDS, Ok(file(CUT, true))),
            format!(
                "{}\npassed: suite.P\nnot observed: suite.F\nnot observed: suite.S\nnot observed: suite.U\nIts artifact was cut at the read's bound: a test past the cut is not observed.",
                heading("results")
            ),
        ),
        (
            "a compact report observes only its listed failure, under the tier's own artifact",
            read("report", &IDS, Ok(file(COMPACT, false))),
            format!(
                "{}\nnot observed: suite.P\nfailed: suite.F\nnot observed: suite.S\nnot observed: suite.U",
                heading("report")
            ),
        ),
        (
            "an artifact the forge no longer has",
            read("results", &IDS, Err(api::Error::Missing)),
            format!("{missing}\n{NOT_OBSERVED}"),
        ),
        (
            "an artifact that is no JUnit report",
            read("results", &IDS, Ok(file(b"not a JUnit report", false))),
            format!("slow: no observed result: artifact results is no JUnit report temper reads.\n{NOT_OBSERVED}"),
        ),
        (
            "an artifact the forge refuses",
            read("results", &IDS, Err(api::Error::Forbidden)),
            format!("slow: no observed result: artifact results could not be read: forbidden.\n{NOT_OBSERVED}"),
        ),
        (
            "a landing its tier has not judged",
            entry(Evidence::Verifying),
            format!("slow: no observed result: it has not judged this landing yet.\n{NOT_OBSERVED}"),
        ),
        (
            "a judged landing whose run keeps no whole run",
            entry(Evidence::NoWhole(2)),
            format!("slow: no observed result: run 2 keeps no whole run.\n{NOT_OBSERVED}"),
        ),
        (
            "a tier the project no longer configures",
            entry(Evidence::NotConfigured),
            format!("slow: no observed result: it is no longer configured.\n{NOT_OBSERVED}"),
        ),
        (
            "a tier that names no JUnit results",
            entry(Evidence::NoJunit),
            format!("slow: no observed result: it names no JUnit results.\n{NOT_OBSERVED}"),
        ),
    ];
    for (case, entry, expected) in rows {
        assert_eq!(said(results(&IDS, vec![entry]), ROOM), (expected, false), "{case}");
    }
}

#[test]
fn each_tier_of_a_landing_is_told_in_its_turn_and_a_refused_read_leaves_the_next_its_words() {
    let first = read("first", &["suite.P"], Err(api::Error::Missing));
    let mut second = read("second", &["suite.P"], Ok(file(FULL, false)));
    second.tier = b"second".as_slice().into();
    let words = said(results(&["suite.P"], vec![first, second]), ROOM);
    let second_heading = heading("second").replacen("slow run", "second run", 1);
    assert_eq!(
        words,
        (
            format!(
                "slow: no observed result: the forge no longer has artifact first of forge run 7, or never had it.\nnot observed: suite.P\n{second_heading}\npassed: suite.P"
            ),
            false
        )
    );
}

#[test]
fn named_outcomes_without_a_landing_or_past_the_id_bound_are_refused_in_words() {
    assert_eq!(
        said(Answer::NoLanding(LANDING), ROOM),
        (format!("The landing log holds no landing at {}: no tier's outcome is kept for it.", hex(&LANDING)), false)
    );
    assert_eq!(
        said(Answer::IdTooLong { limit: 512 }, ROOM),
        ("Invalid host call: tests is out of range; each id is at most 512 bytes.".to_owned(), true)
    );
}

#[test]
fn named_outcomes_keep_whole_lines_and_count_the_omitted_suffix() {
    const ID_BYTES: usize = 120; // A heading, three IDs and the omitted count fit in 512 bytes, four IDs do not.
    let ids = ["p", "f", "s", "u"].map(|id| id.repeat(ID_BYTES));
    let names = ids.each_ref().map(String::as_str);
    let expected = format!(
        "slow: no observed result: it has not judged this landing yet.\nnot observed: {}\nnot observed: {}\nnot observed: {}\n1 more lines not shown.",
        ids[0], ids[1], ids[2]
    );
    assert_eq!(said(results(&names, vec![entry(Evidence::Verifying)]), 512), (expected, false));
}
