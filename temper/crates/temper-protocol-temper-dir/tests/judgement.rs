#![cfg(test)]
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "ordinary test fixtures drive and inspect the forge requests and judgement"
)]

extern crate alloc;

#[path = "judgement/areas.rs"]
mod areas;
#[path = "judgement/ci_tree.rs"]
mod ci_tree;
#[path = "judgement/landing.rs"]
mod landing;
#[path = "judgement/landing_reader.rs"]
mod landing_reader;
#[path = "judgement/role.rs"]
mod role;
#[path = "judgement/role_reader.rs"]
mod role_reader;
mod support;

use skein_forge::api::{EntryKind, Error};
use skein_lib::Writer;
use std::path::Path;
use support::*;
use temper_engine_domain_room::{Measure, WAKES, Wake, WakeRoom};
use temper_protocol_temper_dir::{
    CharterRoom, DeploymentCharters, Fault, Home, Reading, Touch, Unread, Verdict, Workflows, judge_files,
    read_project_charter, touched,
};

const GOOD_WAY: &[u8] = b"headline = 'A way'\nstart = 'ask'\n[tasks.ask]\nexecutor = 'person'\n";
const GOOD_OFFERS: &[u8] = b"offer = [\"pair\"]\n";
const GOOD_HOOKS: &[u8] = b"[close]\ntimeout_seconds = 1800\n";
const NEWER: &str = "format 2; this temper-engine reads format 1: upgrade it, or write the file at format 1";
const CUT: &str = "past what temper reads, 65,536 bytes";
const PAST: &str = ".temper/: past what temper reads: 64 files";
const BAD_FORMAT: &str = "format: a whole number from 1";
const UNKNOWN_FRONT_KEY: &str =
    "unknown key `extra`: a charter's file holds words alone; models, tools, wakes and budgets are settings";
const IMPLEMENTER_WORDS: u64 = 52_000;
const BAD_NAME: &str = "is no name: 1 to 32 lowercase letters, digits and `-`, from a letter";
const CHARTER: &str = ".temper/charters/pair.md";
const CI: &str = ".temper/ci.toml";

fn deployment() -> DeploymentCharters {
    DeploymentCharters {
        reviewer: None,
        offered: Box::new([
            CharterRoom {
                name: b"implementer".as_slice().into(),
                bytes: Some(IMPLEMENTER_WORDS),
                parts: 8,
                wakes: WakeRoom::UNBOUNDED,
            },
            CharterRoom {
                name: b"reviewer".as_slice().into(),
                bytes: Some(1024),
                parts: 1,
                wakes: WakeRoom::UNBOUNDED,
            },
        ]),
        limit: 32,
    }
}

fn shown(fault: &Fault) -> String {
    let mut measure = Writer::measure(usize::MAX);
    fault.write(&mut measure).expect("measure the fault");
    let mut out = Writer::new(measure.written());
    fault.write(&mut out).expect("the measured fault fits");
    String::from_utf8(out.finish().into_vec()).expect("this fault uses UTF-8 names and words")
}

#[derive(Clone, Copy)]
enum At<'a> {
    Listing(&'a str),
    CutListing(&'a str),
    Entry(&'a str, EntryKind),
    File(&'a str, &'a [u8]),
    CutFile(&'a str),
}

fn tree(parts: &[At<'_>]) -> Tree {
    use At::{CutFile, CutListing, Entry, File, Listing};
    let mut tree = Tree::default();
    for part in parts {
        match part {
            Listing(path) => tree.dir(path),
            Entry(path, kind) => tree.entry(path, *kind),
            File(path, body) => tree.file(path, body),
            CutListing(path) | CutFile(path) => tree.cut(path),
        }
    }
    tree
}

#[test]
#[expect(clippy::too_many_lines, reason = "one table of trees checks all faults with the same assertion")]
fn faults_name_the_entry_or_file_and_line() {
    use At::{CutFile, CutListing, Entry, File, Listing};
    use EntryKind::{Directory, Link, Submodule};
    // A row describes a complete forge tree; only its expected fault is synthesized here.
    type Case<'a> = (&'a [At<'a>], Home, (&'a str, u32, &'a str));
    let cases: &[Case<'_>] = &[
        (
            &[File(OFFERS, GOOD_OFFERS)],
            Home::Here,
            (OFFERS, 1, "`offer` names `pair`, and `.temper/ways/pair.toml` is missing"),
        ),
        (
            &[Listing(WAYS), Entry(PAIR, EntryKind::File), File(OFFERS, GOOD_OFFERS)],
            Home::Here,
            (OFFERS, 1, "`offer` names `pair`, and `.temper/ways/pair.toml` is missing"),
        ),
        (&[File(OFFERS, b"format = 2\nfuture_key = true\n")], Home::Here, (OFFERS, 1, NEWER)),
        (&[File(OFFERS, b"future_key = true\nformat = 0\n")], Home::Here, (OFFERS, 2, BAD_FORMAT)),
        (&[File(OFFERS, b"format = 1.0\n")], Home::Here, (OFFERS, 1, BAD_FORMAT)),
        (&[File(OFFERS, b"format = 0x1\n")], Home::Here, (OFFERS, 1, BAD_FORMAT)),
        (&[Listing(WAYS), File(PAIR, b"other = 3\nformat = 2\n")], Home::Here, (PAIR, 2, NEWER)),
        (&[Listing(WAYS), File(PAIR, b"format = \"1\"\n")], Home::Here, (PAIR, 1, BAD_FORMAT)),
        (&[Listing(WAYS), File(PAIR, b"# way\nnot toml\n")], Home::Here, (PAIR, 2, "does not parse as TOML")),
        (&[Listing(WAYS), File(PAIR, b"# way\n\xff\n")], Home::Here, (PAIR, 2, "not UTF-8")),
        (&[Listing(WAYS), File(PAIR, b"name = 2\nname = 3\n")], Home::Here, (PAIR, 2, "a TOML key is defined twice")),
        (&[Listing(WAYS), File(PAIR, b"[task]\n[task]\n")], Home::Here, (PAIR, 2, "a TOML table is defined twice")),
        (
            &[Listing(WAYS), File(PAIR, b"name = 9223372036854775808\n")],
            Home::Here,
            (PAIR, 1, "a TOML value is outside its range"),
        ),
        (&[Entry(OFFERS, Link)], Home::Here, (OFFERS, 0, "a symbolic link; temper reads a regular file here")),
        (&[Entry(OFFERS, Directory)], Home::Here, (OFFERS, 0, "a directory; temper reads a regular file here")),
        (&[Entry(CHARTERS, Submodule)], Home::Here, (CHARTERS, 0, "a submodule; temper reads a directory here")),
        (&[Entry(WAYS, EntryKind::File)], Home::Here, (WAYS, 0, "a regular file; temper reads a directory here")),
        (&[Entry(HOOKS, Link)], Home::Here, (HOOKS, 0, "a symbolic link; temper reads a directory here")),
        (
            &[Listing(WAYS), Entry(PAIR, Link)],
            Home::Here,
            (PAIR, 0, "a symbolic link; temper reads a regular file here"),
        ),
        (
            &[Listing(CHARTERS), Entry(CHARTER, Directory)],
            Home::Here,
            (CHARTER, 0, "a directory; temper reads a regular file here"),
        ),
        (
            &[Listing(WAYS), Entry(PAIR, Submodule)],
            Home::Here,
            (PAIR, 0, "a submodule; temper reads a regular file here"),
        ),
        (
            &[Listing(WAYS), File(".temper/ways/pair.txt", b"")],
            Home::Here,
            (".temper/ways/pair.txt", 0, "a regular file; temper reads a NAME.toml regular file here"),
        ),
        (
            &[Listing(CHARTERS), File(".temper/charters/pair.txt", b"")],
            Home::Here,
            (".temper/charters/pair.txt", 0, "a regular file; temper reads a NAME.md regular file here"),
        ),
        (
            &[Listing(WAYS), File(".temper/ways/Hand-over.toml", b"")],
            Home::Here,
            (
                ".temper/ways/Hand-over.toml",
                0,
                "`Hand-over` is no name: 1 to 32 lowercase letters, digits and `-`, from a letter",
            ),
        ),
        (
            &[Listing(CHARTERS), File(".temper/charters/9.md", b"")],
            Home::Here,
            (".temper/charters/9.md", 0, "`9` is no name: 1 to 32 lowercase letters, digits and `-`, from a letter"),
        ),
        (&[File(OFFERS, b"# offer not given\n")], Home::Here, (OFFERS, 0, "missing key `offer`")),
        (&[File(OFFERS, b"# wrong type\noffer = 3\n")], Home::Here, (OFFERS, 2, "`offer`: an array of way names")),
        (&[File(OFFERS, b"offer = []\n")], Home::Here, (OFFERS, 1, "`offer`: at least one way name")),
        (&[File(OFFERS, b"offer = [\n 7,\n]\n")], Home::Here, (OFFERS, 2, "`offer`: an array of way names")),
        (
            &[File(OFFERS, b"offer = [\"Bad\"]\n")],
            Home::Here,
            (OFFERS, 1, "`Bad` is no name: 1 to 32 lowercase letters, digits and `-`, from a letter"),
        ),
        (
            &[Listing(WAYS), File(PAIR, GOOD_WAY), File(OFFERS, b"offer = [\"pair\",\n\"pair\"]\n")],
            Home::Here,
            (OFFERS, 2, "`offer` names `pair` twice"),
        ),
        (
            &[Listing(WAYS), File(PAIR, GOOD_WAY), File(OFFERS, b"offer = [\"pair\"]\ndefault = \"x\"\n")],
            Home::Here,
            (OFFERS, 2, "`default` names `x`, which `offer` doesn't"),
        ),
        (
            &[Listing(WAYS), File(PAIR, GOOD_WAY), File(OFFERS, b"offer = [\"pair\"]\ndefault = 3\n")],
            Home::Here,
            (OFFERS, 2, "`default`: a way's name"),
        ),
        (
            &[Listing(WAYS), File(PAIR, GOOD_WAY), File(OFFERS, b"offer = [\"pair\"]\ndefault = \"Bad\"\n")],
            Home::Here,
            (OFFERS, 2, "`Bad` is no name: 1 to 32 lowercase letters, digits and `-`, from a letter"),
        ),
        (
            &[Listing(WAYS), File(PAIR, GOOD_WAY), File(OFFERS, b"offer = [\"pair\"]\ndefaults = true\n")],
            Home::Here,
            (OFFERS, 2, "`defaults`: a table of project defaults"),
        ),
        (
            &[Listing(CHARTERS)],
            Home::Elsewhere { name: b"owner/repo".as_slice().into() },
            (CHARTERS, 0, "a project's ways live in its home repository, owner/repo"),
        ),
        (
            &[Listing(CHARTERS)],
            Home::None,
            (CHARTERS, 0, "a project's ways live in its home repository, and it has none"),
        ),
        (
            &[Listing(HOOKS), Entry(CONFIG, Link)],
            Home::Here,
            (CONFIG, 0, "a symbolic link; temper reads a regular file here"),
        ),
        (
            &[Listing(HOOKS), File(CONFIG, b"# hook config\nformat = 2\n[close]\ntimeout_seconds = 2\n")],
            Home::Here,
            (CONFIG, 2, NEWER),
        ),
        (&[Listing(HOOKS), File(CONFIG, b"format = 0\n")], Home::Here, (CONFIG, 1, BAD_FORMAT)),
        (&[Listing(HOOKS), File(CONFIG, b"[merge]\ntimeout_seconds = 0\n")], Home::Here, (CONFIG, 2, "a value of 0")),
        (
            &[Listing(HOOKS), File(CONFIG, b"[merge]\ndeadline = 2\n")],
            Home::Here,
            (CONFIG, 2, "unknown key `deadline`"),
        ),
        (&[Listing(CHARTERS), File(CHARTER, b"# Pair\n\xff\n")], Home::Here, (CHARTER, 2, "not UTF-8")),
        (
            &[Listing(CHARTERS), File(CHARTER, b"+++\nformat = 1\nextra = 1\n+++\n")],
            Home::Here,
            (CHARTER, 3, UNKNOWN_FRONT_KEY),
        ),
        (&[Listing(CHARTERS), File(CHARTER, b"+++\nextra = 1\n+++\n")], Home::Here, (CHARTER, 2, UNKNOWN_FRONT_KEY)),
        (
            &[Listing(CHARTERS), File(CHARTER, b"+++\nformat = 1\n")],
            Home::Here,
            (CHARTER, 1, "front matter: no closing `+++`"),
        ),
        (&[Listing(CHARTERS), File(CHARTER, b"+++\nformat = 0\n+++\n")], Home::Here, (CHARTER, 2, BAD_FORMAT)),
        (&[Listing(CHARTERS), File(CHARTER, b"+++\nformat = 2\n+++\n")], Home::Here, (CHARTER, 2, NEWER)),
        (&[File(OFFERS, b"this would not parse"), CutFile(OFFERS)], Home::Here, (OFFERS, 0, CUT)),
        (&[Listing(ROOT), CutListing(ROOT)], Home::Here, (ROOT, 0, CUT)),
        (&[Listing(WAYS), CutListing(WAYS), File(OFFERS, GOOD_OFFERS)], Home::Here, (WAYS, 0, CUT)),
    ];
    for (parts, home, (path, line, why)) in cases {
        let (reading, _) = tree(parts).read(FILE_BYTES);
        let home = match home {
            Home::Here => Home::Here,
            Home::None => Home::None,
            Home::Elsewhere { name } => Home::Elsewhere { name: name.clone() },
        };
        let verdict = reading.judge(home, &deployment(), &LANDING_BOUNDS, Some(&reading));
        let expected_fault = Fault { path: path.as_bytes().into(), line: *line, why: why.as_bytes().into() };
        assert_eq!(verdict.faults.as_ref(), [expected_fault], "{path}: {why}");
        assert_eq!(verdict.more, 0);
    }
}

#[test]
fn a_non_home_ci_file_at_the_bound_is_not_method() {
    let body = ci_comment(0);
    let (reading, paths) = tree(&[At::File(CI, &body)]).read(FILE_BYTES);
    let verdict = reading.judge(
        Home::Elsewhere { name: b"org/home".as_slice().into() },
        &deployment(),
        &LANDING_BOUNDS,
        Some(&reading),
    );
    assert_eq!(verdict, Verdict { method: false, ci: true, faults: Box::new([]), more: 0, warnings: Box::new([]) });
    assert_eq!(paths, [ROOT, CI, ".forgejo/workflows", ".github/workflows"]);
    assert_eq!(reading.ci(), Some(body.as_slice()));
    assert!(reading.method_files().is_empty());
}

#[test]
fn a_good_ci_file_is_admitted_without_forge_accounts() {
    const GATE: &[u8] = b"[[gates]]\nname = 'check'\nworkflow = 'check.yml'\nblocking = true\n";
    for (workflows, path) in
        [(Workflows::Forgejo, ".forgejo/workflows/check.yml"), (Workflows::GitHub, ".github/workflows/check.yml")]
    {
        let (reading, _) = tree(&[At::File(CI, GATE), At::File(path, b"")]).read_with_workflows(FILE_BYTES, workflows);
        let verdict = reading.judge(Home::None, &deployment(), &LANDING_BOUNDS, Some(&reading));
        assert_eq!(
            verdict,
            Verdict { method: false, ci: true, faults: Box::new([]), more: 0, warnings: Box::new([]) },
            "{workflows:?}"
        );
    }
}

#[test]
fn ci_of_the_wrong_entry_kind_is_present_but_not_read() {
    for (kind, words) in [(EntryKind::Directory, "a directory"), (EntryKind::Link, "a symbolic link")] {
        let (reading, paths) = tree(&[At::Entry(CI, kind)]).read(FILE_BYTES);
        let verdict = reading.judge(Home::None, &deployment(), &LANDING_BOUNDS, Some(&reading));
        let why = format!("{words}; temper reads a regular file here");
        let faults =
            Box::new([Fault { path: CI.as_bytes().into(), line: 0, why: why.into_bytes().into_boxed_slice() }]);
        assert_eq!(verdict, Verdict { method: false, ci: true, faults, more: 0, warnings: Box::new([]) });
        assert_eq!(paths, [ROOT]);
        assert_eq!(reading.ci(), None);
    }
}

#[test]
fn ci_form_faults_join_file_faults_in_path_order() {
    let (reading, _) = tree(&[
        At::Listing(CHARTERS),
        At::File(CHARTER, b"+++\nformat = 0\n+++\n"),
        At::File(CI, b"unknown = true\n\nformat = 0\n"),
        At::File(OFFERS, b"format = 0\n"),
    ])
    .read(FILE_BYTES);
    let verdict = reading.judge(Home::Here, &deployment(), &LANDING_BOUNDS, Some(&reading));
    let faults = Box::new([(CHARTER, 2), (CI, 3), (OFFERS, 1)].map(|(path, line)| Fault {
        path: path.as_bytes().into(),
        line,
        why: BAD_FORMAT.as_bytes().into(),
    }));
    assert_eq!(verdict, Verdict { method: true, ci: true, faults, more: 0, warnings: Box::new([]) });
}

#[test]
fn a_ci_file_past_the_byte_bound_is_cut() {
    let (reading, _) = tree(&[At::File(CI, &ci_comment(1))]).read(FILE_BYTES);
    let verdict = reading.judge(Home::Here, &deployment(), &LANDING_BOUNDS, Some(&reading));
    let faults = Box::new([Fault { path: CI.as_bytes().into(), line: 0, why: CUT.as_bytes().into() }]);
    assert_eq!(verdict, Verdict { method: false, ci: true, faults, more: 0, warnings: Box::new([]) });
    assert_eq!(reading.ci(), None);
}

fn ci_comment(past: usize) -> Vec<u8> {
    // A whole comment at the bound, or that many bytes past it.
    let bytes = usize::try_from(FILE_BYTES).expect("file limit fits usize");
    vec![b'#'; bytes.checked_add(past).expect("bounded fixture")]
}

#[test]
fn charter_faults_follow_format_lines_settings_room_count_and_home() {
    const CAREFUL: &str = ".temper/charters/careful.md";
    const IMPLEMENTER: &str = ".temper/charters/implementer.md";
    const REVIEWER: &str = ".temper/charters/reviewer.md";
    let mut deployment = deployment();
    let cases: &[(&[u8], u32, &str)] = &[
        (b"+++\nmodel = 3\nformat = 2\n+++\n", 3, NEWER),
        (
            b"+++\nmodel = 3\n+++\n",
            2,
            "unknown key `model`: a charter's file holds words alone; models, tools, wakes and budgets are settings",
        ),
        (b"+++\nsettings = false\n+++\n", 2, "`settings`: a charter name"),
        (b"+++\nline = ''\n+++\n", 2, "`line`: one line of 1 to 184 bytes"),
        (b"+++\nline = \"one\\ntwo\"\n+++\n", 2, "`line`: one line of 1 to 184 bytes"),
        (b"+++\nsettings = '9'\n+++\n", 2, "`9` is no name: 1 to 32 lowercase letters, digits and `-`, from a letter"),
        (
            b"+++\nsettings = 'missing'\n+++\n## part, on: frist\n",
            4,
            "`## part, on: frist`: `frist` is no reason a part is selected by",
        ),
        (b"## part, on:\n", 1, "`## part, on:`: a part needs at least one reason"),
        (b"## part, on: first,,timer\n", 1, "`## part, on: first,,timer`: a reason is empty"),
        (b"## part, on: first,first\n", 1, "`## part, on: first,first`: `first` is repeated"),
        (
            b"+++\nsettings = 'careful-impl'\n+++\n",
            2,
            "`settings` names `careful-impl`, which this deployment's settings don't offer",
        ),
        (
            b"+++\n# before the key\nformat = 1\n\"settings\" = 'careful-impl'\n+++\n",
            4,
            "`settings` names `careful-impl`, which this deployment's settings don't offer",
        ),
        (b"Follow the brief.\n", 0, "no `settings`, and this deployment offers no charter `careful`"),
    ];
    for &(body, line, why) in cases {
        let (reading, _) = tree(&[At::Listing(CHARTERS), At::File(CAREFUL, body)]).read(FILE_BYTES);
        let verdict = reading.judge(Home::Here, &deployment, &LANDING_BOUNDS, Some(&reading));
        assert_eq!(
            verdict.faults.as_ref(),
            &[Fault { path: CAREFUL.as_bytes().into(), line, why: why.as_bytes().into() }]
        );
        assert_eq!(verdict.more, 0);
    }

    let before = vec![b'x'; usize::try_from(IMPLEMENTER_WORDS).expect("fixture fits usize")];
    let mut past = before.clone();
    past.push(b'x');
    let reviewers_parts =
        b"+++\nformat = 1\nsettings = 'reviewer'\n+++\n## part, on: first, result\nOne\n## part, on: timer\nTwo\n";
    deployment.limit = 2;
    let (at, _) = tree(&[
        At::Listing(CHARTERS),
        At::File(IMPLEMENTER, &before),
        At::File(REVIEWER, b"+++\nsettings = 'reviewer'\nformat = 1\n+++\n## part, on: first, result\nOne\n"),
    ])
    .read(FILE_BYTES);
    assert_eq!(
        at.judge(Home::Here, &deployment, &LANDING_BOUNDS, Some(&at)),
        Verdict { method: true, ci: false, faults: Box::new([]), more: 0, warnings: Box::new([]) }
    );
    let (reading, _) = tree(&[
        At::Listing(CHARTERS),
        At::File(REVIEWER, reviewers_parts),
        At::File(IMPLEMENTER, &past),
        At::File(CAREFUL, b"+++\nsettings = 'careful-impl'\n+++\n"),
    ])
    .read(FILE_BYTES);
    let verdict = reading.judge(Home::None, &deployment, &LANDING_BOUNDS, Some(&reading));
    assert_eq!(verdict.more, 0);
    let part_words = 2_usize.checked_mul(size_of::<jig_domain_core_vocabulary::CharterPart>() + 2 + 3).unwrap();
    assert_eq!(
        verdict.faults.iter().map(shown).collect::<Vec<_>>(),
        [
            format!("{CAREFUL}:2: `settings` names `careful-impl`, which this deployment's settings don't offer"),
            format!(
                "{IMPLEMENTER}: its words take 52,001 bytes and 0 parts on every wake, as jig counts a run's; charter `implementer` leaves them 52,000 bytes and 8 parts"
            ),
            format!(
                "{REVIEWER}: its words take {part_words} bytes and 2 parts on every wake, as jig counts a run's; charter `reviewer` leaves them 1,024 bytes and 1 parts"
            ),
            ".temper/charters/: 3 charters; this deployment's tasks hold at most 2".to_owned(),
            ".temper/charters: a project's ways live in its home repository, and it has none".to_owned(),
        ]
    );
}

#[test]
fn charter_runs_faults_name_the_file_and_key_line() {
    const SHAPE: &str = "`runs`: an inline table of two names, `first` and `later`";
    for (keys, why) in [
        ("runs = 'designer'\n", SHAPE),
        ("[runs]\nfirst = 'designer'\nlater = 'coordinator'\n", SHAPE),
        ("runs.first = 'designer'\nruns.later = 'coordinator'\n", SHAPE),
        ("runs = { first = 'designer' }\n", SHAPE),
        ("runs = { first = 'a', later = 'b', other = 'c' }\n", SHAPE),
        ("runs = { first = 'designer', later = false }\n", SHAPE),
        (
            "runs = { first = 'Designer', later = 'coordinator' }\n",
            "`runs.first`: `Designer` is no name: 1 to 32 lowercase letters, digits and `-`, from a letter",
        ),
        ("runs = { first = 'designer', later = 'job' }\n", "`runs.later`: `job` names jobs"),
    ] {
        let file = format!("+++\nsettings = 'implementer'\n# Before the key\n{keys}+++\n");
        let (reading, _) = tree(&[At::Listing(CHARTERS), At::File(GOAL, file.as_bytes())]).read(FILE_BYTES);
        let verdict = reading.judge(Home::Here, &deployment(), &LANDING_BOUNDS, Some(&reading));
        assert_eq!(verdict.faults.iter().map(shown).collect::<Vec<_>>(), [format!("{GOAL}:4: {why}")]);
        assert_eq!(verdict.more, 0);
    }
}

const NAMED_RUNS: &str = "+++\nruns = { first = 'designer', later = 'coordinator' }\n+++\n";

#[test]
fn read_project_charter_carries_optional_run_names() {
    use jig_domain_core_vocabulary::RunNames;

    let expected = RunNames { first: b"designer".as_slice().into(), later: b"coordinator".as_slice().into() };
    for (text, runs) in [("", None), (NAMED_RUNS, Some(expected))] {
        assert_eq!(read_project_charter(b"goal", text).unwrap().runs, runs);
    }
}

#[test]
fn charter_run_names_use_none_of_the_charters_room() {
    let (reading, _) = tree(&[At::Listing(CHARTERS), At::File(GOAL, NAMED_RUNS.as_bytes())]).read(FILE_BYTES);
    let deployment = DeploymentCharters { reviewer: None, offered: Box::new([charter_room(0, 0, 0)]), limit: 1 };
    let verdict = reading.judge(Home::Here, &deployment, &LANDING_BOUNDS, Some(&reading));
    assert!(verdict.faults.is_empty(), "{:?}", verdict.faults);
    assert_eq!(verdict.more, 0);
}

fn charter_room(whole: u64, first: u64, later: u64) -> CharterRoom {
    CharterRoom {
        name: b"goal".as_slice().into(),
        bytes: Some(whole),
        parts: 8,
        wakes: [
            WakeRoom { wake: Wake::First, bytes: Some(first), measure: Measure::Owned },
            WakeRoom { wake: Wake::Later, bytes: Some(later), measure: Measure::Encoded },
        ],
    }
}

const GOAL: &str = ".temper/charters/goal.md";

#[test]
fn charter_words_are_judged_whole_then_on_each_wake() {
    const WHOLE: usize = 60_112;
    let mut room = charter_room(65_536, 25_081, 25_081);
    let disjoint =
        format!("## part, on: first\n{}\n## part, on: nothing_awaited\n{}", "a".repeat(14_000), "b".repeat(14_000));
    let overlap = format!("{disjoint}\n## part, on: words, first\n{}", "c".repeat(13_574));
    let judge = |file: &str, room| {
        let tree = tree(&[At::Listing(CHARTERS), At::File(GOAL, file.as_bytes())]);
        let read = tree.read(FILE_BYTES).0;
        let verdict = read.judge(
            Home::Here,
            &DeploymentCharters { reviewer: None, offered: Box::new([room]), limit: 1 },
            &LANDING_BOUNDS,
            Some(&read),
        );
        assert_eq!(verdict.more, 0);
        verdict.faults.iter().map(shown).collect::<Vec<_>>()
    };
    assert_eq!(judge(&disjoint, charter_room(65_536, 25_081, 25_081)), Vec::<String>::new());
    assert_eq!(
        judge(&overlap, charter_room(65_536, 25_081, 25_081)),
        [
            ".temper/charters/goal.md: on a first wake its words take 27,578 bytes owned; charter `goal` leaves them 25,081",
        ]
    );
    assert_eq!(
        judge(&overlap, charter_room(65_536, 27_578, 25_081)),
        [
            ".temper/charters/goal.md: on a later wake its words take 27,578 bytes encoded; charter `goal` leaves them 25,081",
        ]
    );
    room.wakes[0].bytes = None;
    assert_eq!(
        judge("", room),
        [".temper/charters/goal.md: on a first wake its words take 0 bytes owned; charter `goal` leaves them 0"]
    );

    // Stay within the file's read bound; jig also charges each part's allocation.
    let overhead = 3 * (size_of::<jig_domain_core_vocabulary::CharterPart>() + 2);
    let whole = format!("{}\n{overlap}", "x".repeat(WHOLE - overhead - 14_000 - 14_000 - 13_574));
    let mut room = charter_room(IMPLEMENTER_WORDS, 25_081, 25_081);
    room.name = b"implementer".as_slice().into();
    let path = ".temper/charters/implementer.md";
    let (read, _) = tree(&[At::Listing(CHARTERS), At::File(path, whole.as_bytes())]).read(FILE_BYTES);
    let verdict = read.judge(
        Home::Here,
        &DeploymentCharters { reviewer: None, offered: Box::new([room]), limit: 1 },
        &LANDING_BOUNDS,
        Some(&read),
    );
    assert_eq!(
        verdict.faults.iter().map(shown).collect::<Vec<_>>(),
        [
            ".temper/charters/implementer.md: its words take 60,112 bytes and 3 parts on every wake, as jig counts a run's; charter `implementer` leaves them 52,000 bytes and 8 parts",
        ]
    );
    assert_eq!(verdict.more, 0);
}

#[test]
fn accepts_pre_merge_hook_times_in_format_one() {
    const CONFIG_WITH_PRE_MERGE: &[u8] = b"format = 1\n[pre-merge]\ntimeout_seconds = 300\n";
    let (reading, _) = tree(&[At::Listing(HOOKS), At::File(CONFIG, CONFIG_WITH_PRE_MERGE)]).read(FILE_BYTES);
    assert_eq!(
        reading.judge(Home::Here, &deployment(), &LANDING_BOUNDS, Some(&reading)),
        Verdict { method: false, ci: false, faults: Box::new([]), more: 0, warnings: Box::new([]) }
    );
}

#[test]
fn accepts_warm_hook_times_in_format_one() {
    const CONFIG_WITH_WARM: &[u8] = b"format = 1\n[warm]\ntimeout_seconds = 3600\n";
    let (reading, _) = tree(&[At::Listing(HOOKS), At::File(CONFIG, CONFIG_WITH_WARM)]).read(FILE_BYTES);
    assert_eq!(
        reading.judge(Home::Here, &deployment(), &LANDING_BOUNDS, Some(&reading)),
        Verdict { method: false, ci: false, faults: Box::new([]), more: 0, warnings: Box::new([]) }
    );
}

#[test]
fn method_means_any_listed_method_entry_not_hooks() {
    use At::{Entry, File, Listing};
    let cases: &[(&[At<'_>], bool)] = &[
        (&[Listing(CHARTERS)], true),
        (&[Entry(OFFERS, EntryKind::Link)], true),
        (&[Listing(WAYS), File(PAIR, b"")], true),
        (&[Listing(HOOKS), File(CONFIG, GOOD_HOOKS)], false),
        (&[Listing(HOOKS), Entry(".temper/hooks/pre-pr", EntryKind::Link)], false),
        (&[Entry(".temper/README.md", EntryKind::File)], false),
        (&[Entry(WAYS, EntryKind::Directory)], false), // The listed directory is Missing.
        (&[], false),
    ];
    for (parts, method) in cases {
        let (reading, _) = tree(parts).read(FILE_BYTES);
        let verdict = reading.judge(Home::Here, &deployment(), &LANDING_BOUNDS, Some(&reading));
        assert_eq!(verdict.method, *method);
        if !method {
            assert!(verdict.faults.is_empty() && verdict.more == 0, "{verdict:?}");
        }
    }
}

#[test]
fn the_delivery_hint_is_a_file_or_link_in_the_hooks_listing_only() {
    use At::{Entry, File, Listing};
    const DELIVER: &str = ".temper/hooks/deliver";
    for (kind, present) in
        [(EntryKind::File, true), (EntryKind::Link, true), (EntryKind::Directory, false), (EntryKind::Submodule, false)]
    {
        let (reading, reads) = tree(&[Listing(HOOKS), Entry(DELIVER, kind), File(CONFIG, GOOD_HOOKS)]).read(FILE_BYTES);
        assert_eq!(reading.delivery_hook(), present, "{kind:?}");
        assert_eq!(reads, [ROOT, HOOKS, CONFIG], "the hook body isn't read or followed");
        assert!(reading.method_files().is_empty(), "the hint isn't a method file");
    }
}

#[test]
fn reading_requests_sorted_listings_then_sorted_regular_files() {
    use At::{Entry, File, Listing};
    const ANSWER_BUDGET: u32 = 8_192;
    let tree = tree(&[
        File(OFFERS, GOOD_OFFERS),
        Listing(WAYS),
        File(PAIR, b""),
        File(".temper/ways/hand-it-over.toml", b""),
        Entry(".temper/ways/link.toml", EntryKind::Link),
        Listing(HOOKS),
        File(CONFIG, GOOD_HOOKS),
        Entry(".temper/hooks/pre-pr", EntryKind::Link),
        Listing(CHARTERS),
        File(CHARTER, b"Charter"),
        Entry(".temper/ignored", EntryKind::Directory),
    ]);
    for budget in [HOOK_BYTES / 2, ANSWER_BUDGET, FILE_BYTES + 1] {
        let mut reading = Reading::new(HEAD, budget, Workflows::Forgejo);
        for (path, limit) in [
            (ROOT, FILE_BYTES),
            (CHARTERS, FILE_BYTES),
            (HOOKS, FILE_BYTES),
            (WAYS, FILE_BYTES),
            (CHARTER, FILE_BYTES),
            (CONFIG, HOOK_BYTES),
            // '.' sorts before '/'.
            (OFFERS, FILE_BYTES),
            (".temper/ways/hand-it-over.toml", FILE_BYTES),
            (PAIR, FILE_BYTES),
        ] {
            let request = reading.next().expect("more paths to read");
            assert_eq!(request_file(request), (HEAD, path.to_owned(), limit.min(budget)));
            reading.take(&tree.answer(HEAD, path, limit.min(budget))).expect("matching answer");
        }
        assert!(reading.next().is_none());
        let method = reading.method_files();
        let files: Vec<_> = method.iter().map(|item| (item.path.as_ref(), item.bytes.as_ref())).collect();
        assert_eq!(
            files,
            [
                (CHARTER.as_bytes(), b"Charter".as_slice()),
                (OFFERS.as_bytes(), GOOD_OFFERS),
                (b".temper/ways/hand-it-over.toml", b""),
                (PAIR.as_bytes(), b""),
            ]
        );
    }
}

#[test]
fn wrong_answer_does_not_advance_the_pending_read() {
    const OTHER_HEAD: [u8; 32] = [0x37; 32];
    let mut reading = Reading::new(HEAD, FILE_BYTES, Workflows::Forgejo);
    let initial = reading.next();
    for response in [
        Ok(directory(OTHER_HEAD, ROOT, &[], false)),
        Ok(directory(HEAD, CHARTERS, &[], false)),
        Ok(file(HEAD, ROOT, b"", false)),
        Ok(skein_forge::api::Answer::Done),
        Err(Error::Forbidden),
    ] {
        assert_eq!(reading.take(&response), Err(Unread));
        assert_eq!(reading.next(), initial);
    }
    let tree = tree(&[At::File(OFFERS, GOOD_OFFERS)]);
    reading.take(&tree.answer(HEAD, ROOT, FILE_BYTES)).expect("matching listing");
    let pending = reading.next();
    for response in [
        Ok(file(OTHER_HEAD, OFFERS, b"", false)),
        Ok(file(HEAD, PAIR, b"", false)),
        Ok(directory(HEAD, OFFERS, &[], false)),
    ] {
        assert_eq!(reading.take(&response), Err(Unread));
        assert_eq!(reading.next(), pending);
    }
    reading.take(&Err(Error::Missing)).expect("Missing answers a pending file");
    assert!(reading.next().is_none());
    assert_eq!(reading.take(&Err(Error::Missing)), Err(Unread));
}

#[test]
fn exact_file_count_holds_and_next_does_not_overread() {
    for (count, expected) in [(MAX_FILES, &[][..]), (MAX_FILES + 1, &[PAST][..])] {
        let mut tree = tree(&[At::Listing(WAYS)]);
        for index in (0..count).rev() {
            tree.file(&format!("{WAYS}/way-{index:02}.toml"), GOOD_WAY);
        }
        let (reading, paths) = tree.read(FILE_BYTES);
        assert_eq!(paths.len(), MAX_FILES + 2, "64 files and two listings");
        assert_eq!(paths.last().expect("last requested file"), ".temper/ways/way-63.toml");
        let faults: Vec<_> = reading
            .judge(Home::Here, &deployment(), &LANDING_BOUNDS, Some(&reading))
            .faults
            .iter()
            .map(shown)
            .collect();
        assert_eq!(faults, expected);
    }
}

#[test]
fn total_bytes_hold_at_the_bound_but_not_past() {
    const FULL_FILE: usize = 65_536;
    const FULL_FILES: usize = MAX_TOTAL / FULL_FILE;
    let body = vec![b' '; FULL_FILE];
    for (last, more, requests, kept, expected) in [
        (FULL_FILE, &[][..], FULL_FILES, FULL_FILES, &[][..]),
        (FULL_FILE, &[b"".as_slice()][..], FULL_FILES + 1, FULL_FILES + 1, &[][..]),
        (FULL_FILE, &[b"x".as_slice(), b"later"][..], FULL_FILES + 1, FULL_FILES, &[PAST][..]),
        (FULL_FILE - 1, &[b"xy".as_slice(), b"later"][..], FULL_FILES + 1, FULL_FILES, &[PAST][..]),
    ] {
        let mut tree = tree(&[At::Listing(CHARTERS)]);
        for index in 0..FULL_FILES - 1 {
            tree.file(&format!("{CHARTERS}/a-{index}.md"), &body);
        }
        tree.file(&format!("{CHARTERS}/b.md"), &body[..last]);
        for (index, bytes) in more.iter().enumerate() {
            tree.file(&format!("{CHARTERS}/c-{index}.md"), bytes);
        }
        let (reading, paths) = tree.read(FILE_BYTES);
        assert_eq!(paths.len(), requests + 2, "requests, including two listings");
        assert_eq!(reading.method_files().len(), kept);
        // Every retained stem has a deployment charter. Only the read budget can refuse this tree.
        let offered = (0..FULL_FILES - 1)
            .map(|index| format!("a-{index}"))
            .chain(["b".to_owned()])
            .chain((0..more.len()).map(|index| format!("c-{index}")))
            .map(|name| CharterRoom {
                name: name.into_bytes().into(),
                bytes: Some(skein_lib::len_u64(FULL_FILE)),
                parts: 0,
                wakes: WakeRoom::UNBOUNDED,
            })
            .collect();
        let deployment = DeploymentCharters {
            reviewer: None,
            offered,
            limit: u32::try_from(MAX_FILES).expect("fixture file count"),
        };
        let faults: Vec<_> =
            reading.judge(Home::Here, &deployment, &LANDING_BOUNDS, Some(&reading)).faults.iter().map(shown).collect();
        assert_eq!(faults, expected);
    }
}

#[test]
fn first_sixteen_faults_are_kept_in_judgement_order() {
    const NAME_FAULTS: usize = 12;
    const FILE_FAULTS: usize = 6;
    const HOME_FAULTS: usize = 2;
    let mut tree = tree(&[At::Listing(CHARTERS), At::Listing(WAYS)]);
    for index in (0..NAME_FAULTS).rev() {
        tree.entry(&format!("{WAYS}/Not-{index:02}.toml"), EntryKind::File);
    }
    for index in (0..FILE_FAULTS).rev() {
        tree.file(&format!("{CHARTERS}/a-{index}.md"), b"+++\nformat = 0\n+++\n");
    }
    let (reading, _) = tree.read(FILE_BYTES);
    let verdict = reading.judge(Home::None, &deployment(), &LANDING_BOUNDS, Some(&reading));
    let expected: Vec<_> = (0..NAME_FAULTS)
        .map(|i| format!("{WAYS}/Not-{i:02}.toml: `Not-{i:02}` {BAD_NAME}"))
        .chain((0..MAX_FAULTS - NAME_FAULTS).map(|i| format!("{CHARTERS}/a-{i}.md:2: {BAD_FORMAT}")))
        .collect();
    assert_eq!(verdict.faults.iter().map(shown).collect::<Vec<_>>(), expected);
    assert_eq!(verdict.more, u32::try_from(NAME_FAULTS + FILE_FAULTS + HOME_FAULTS - MAX_FAULTS).expect("small table"));
}

#[test]
fn faults_within_offers_follow_lines_then_home_is_last() {
    use At::{File, Listing};
    let (reading, _) = tree(&[
        Listing(WAYS),
        File(OFFERS, b"unknown = true\noffer = [\n  \"pair\",\n  \"Wrong\",\n]\ndefault = \"x\"\n"),
    ])
    .read(FILE_BYTES);
    let verdict = reading.judge(Home::None, &deployment(), &LANDING_BOUNDS, Some(&reading));
    assert_eq!(
        verdict.faults.iter().map(shown).collect::<Vec<_>>(),
        [
            ".temper/ways.toml:1: unknown key `unknown`",
            ".temper/ways.toml:3: `offer` names `pair`, and `.temper/ways/pair.toml` is missing",
            ".temper/ways.toml:4: `Wrong` is no name: 1 to 32 lowercase letters, digits and `-`, from a letter",
            ".temper/ways.toml:6: `default` names `x`, which `offer` doesn't",
            ".temper/ways: a project's ways live in its home repository, and it has none",
            ".temper/ways.toml: a project's ways live in its home repository, and it has none",
        ]
    );
}

#[test]
fn touched_uses_paths_and_the_comparisons_completeness() {
    for (paths, whole, want) in [
        (&[CONFIG, OFFERS][..], false, Touch::Method),
        (&[OFFERS, CI][..], false, Touch::Ci),
        (&[PAIR][..], true, Touch::Method),
        (&[CHARTER][..], false, Touch::Method),
        (&[CONFIG][..], true, Touch::Temper),
        (&[".temper/ways-other/x.toml"][..], false, Touch::Temper),
        (&["src/.temper/ways.toml", ".temper-other/ways.toml"][..], true, Touch::None),
        (&["README.md"][..], false, Touch::Unknown),
        (&[][..], false, Touch::Unknown),
        (&[][..], true, Touch::None),
    ] {
        let input: Vec<_> = paths.iter().map(|path| path.as_bytes().into()).collect();
        assert_eq!(touched(&input, whole), want, "{paths:?}, whole: {whole}");
    }
}

fn load_fixture(tree: &mut Tree, path: &str, dir: &Path) {
    tree.dir(path);
    for entry in dir.read_dir().expect("open fixture directory") {
        let entry = entry.expect("read fixture directory entry");
        let path = format!("{path}/{}", entry.file_name().to_str().expect("frozen fixture name is UTF-8"));
        let full = entry.path();
        if entry.file_type().expect("read fixture entry kind").is_dir() {
            load_fixture(tree, &path, &full);
        } else {
            tree.file(&path, &std::fs::read(full).expect("read fixture bytes"));
        }
    }
}

#[test]
fn frozen_temper_dir_fixture_names_only_the_ways_faults() {
    let root = skein_scratch::paths::package().join("formats/temper-dir/1");
    let mut tree = Tree::default();
    load_fixture(&mut tree, ROOT, &root);
    let (reading, _) = tree.read(FILE_BYTES);
    let deployment = DeploymentCharters {
        reviewer: None,
        offered: Box::new([
            CharterRoom {
                name: b"implementer".as_slice().into(),
                bytes: Some(IMPLEMENTER_WORDS),
                parts: 8,
                wakes: WakeRoom::UNBOUNDED,
            },
            CharterRoom {
                name: b"chat".as_slice().into(),
                bytes: Some(IMPLEMENTER_WORDS),
                parts: 8,
                wakes: WakeRoom::UNBOUNDED,
            },
            CharterRoom {
                name: b"pair".as_slice().into(),
                bytes: Some(IMPLEMENTER_WORDS),
                parts: 8,
                wakes: WakeRoom::UNBOUNDED,
            },
        ]),
        limit: 32,
    };
    let judged = reading.judge(Home::Here, &deployment, &LANDING_BOUNDS, Some(&reading));
    assert!(judged.method);
    assert_eq!(judged.more, 0);
    assert_eq!(
        judged.faults.iter().map(shown).collect::<Vec<_>>(),
        [
            ".temper/ways/hand-it-over.toml: missing key `headline`",
            ".temper/ways/hand-it-over.toml:13: `reviewer` has no file: .temper/charters/reviewer.md",
            ".temper/ways/pair.toml: missing key `headline`",
            ".temper/ways/pair.toml:7: `holds`: a copy is the chat's alone, `[chat]` in ways.toml",
            ".temper/ways/pair.toml:8: `offers`: a chat's exits are the ways `offer` names that have `takes`"
        ]
    );
}

#[test]
fn retained_files_and_forge_read_give_the_same_judgement() {
    let deployment = deployment();
    for (settings, expected) in [
        ("implementer", None),
        (
            "retired",
            Some(
                ".temper/charters/pair.md:2: `settings` names `retired`, which this deployment's settings don't offer",
            ),
        ),
    ] {
        let charter = format!("+++\nsettings = '{settings}'\nline = 'Readies the work.'\n+++\nRead the brief.\n");
        let files =
            [(PAIR.as_bytes(), GOOD_WAY), (OFFERS.as_bytes(), GOOD_OFFERS), (CHARTER.as_bytes(), charter.as_bytes())];
        let (reading, _) = tree(&[
            At::Listing(CHARTERS),
            At::Listing(WAYS),
            At::File(PAIR, GOOD_WAY),
            At::File(OFFERS, GOOD_OFFERS),
            At::File(CHARTER, charter.as_bytes()),
        ])
        .read(FILE_BYTES);
        let verdict = judge_files(&files, &deployment, &LANDING_BOUNDS, &[]);
        assert_eq!(verdict, reading.judge(Home::Here, &deployment, &LANDING_BOUNDS, Some(&reading)));
        assert!(verdict.method);
        assert_eq!(verdict.more, 0);
        assert_eq!(verdict.faults.iter().map(shown).collect::<Vec<_>>(), expected.into_iter().collect::<Vec<_>>());
    }
}

#[path = "ways/mod.rs"]
mod ways;

mod fuzzy {
    mod landing_reader;
    mod role_reader;

    use super::*;
    use core::fmt::Write as _;
    use skein_lib::Rng;

    const SEEDS: u64 = 128;
    const BODY_BYTES: u64 = 192;
    const KINDS: &[EntryKind] = &[EntryKind::File, EntryKind::Directory, EntryKind::Link, EntryKind::Submodule];
    const NAMES: &[&str] = &["way", "a-9", "Way", "3", "-", "é", "", "long-and-longer-than-thirty-two-bytes"];

    fn pick<T: Copy>(rng: &mut Rng, items: &[T]) -> T {
        let count = u64::try_from(items.len()).expect("small fixture table");
        items[usize::try_from(rng.below(count)).expect("index in fixture table")]
    }

    #[test]
    fn area_values_round_trip_without_their_source_lines() {
        use temper_protocol_temper_dir::{AreasFile, FileArea, read_areas, write_areas};

        const CODEPOINTS: u64 = 0x11_0000;
        const MAX_AREAS: u64 = 16;
        const MAX_NAME_BYTES: u64 = 32;
        const MAX_WORD_BYTES: u64 = 480;
        for seed in 0..SEEDS {
            let mut rng = Rng::new(seed);
            let count = rng.below(MAX_AREAS + 1);
            let mut areas = Vec::new();
            for index in (0..count).rev() {
                // The final base-16 digit makes each name unique without sorting the areas.
                let mut name = String::from(pick(&mut rng, &["a", "d", "x"]));
                for _ in 0..rng.below(MAX_NAME_BYTES - 1) {
                    name.push(pick(&mut rng, &['a', 'z', '5', '-']));
                }
                write!(name, "{index:x}").expect("append the area's digit");
                let length = usize::try_from(1 + rng.below(MAX_WORD_BYTES)).expect("bounded word length");
                let mut words = String::new();
                while words.len() < length {
                    let point = u32::try_from(rng.below(CODEPOINTS)).expect("Unicode code point");
                    let character = char::from_u32(point).filter(|c| !c.is_control());
                    if let Some(character) = character.filter(|c| c.len_utf8() <= length - words.len()) {
                        words.push(character);
                    } else {
                        words.push(pick(&mut rng, &['"', '\\', 'x', ' ']));
                    }
                }
                areas.push(FileArea { name: name.into_bytes().into(), words: words.into_bytes().into(), line: 0 });
            }
            let file = AreasFile { areas: areas.into() };
            let read = read_areas(&write_areas(&file)).unwrap_or_else(|faults| panic!("seed {seed}: {faults:?}"));
            assert_eq!(read.areas.len(), file.areas.len(), "seed {seed}");
            for (actual, expected) in read.areas.iter().zip(&file.areas) {
                assert_eq!(actual.name, expected.name, "seed {seed}");
                assert_eq!(actual.words, expected.words, "seed {seed}");
            }
        }
    }

    fn random_tree(seed: u64) -> Tree {
        let mut rng = Rng::new(seed);
        let mut tree = Tree::default();
        for (directory, suffix) in [(CHARTERS, "md"), (HOOKS, "sh"), (WAYS, "toml")] {
            let kind = pick(&mut rng, KINDS);
            if kind != EntryKind::Directory {
                tree.entry(directory, kind);
                continue;
            }
            tree.dir(directory);
            for index in 0..rng.below(u64::try_from(MAX_FILES / 3).expect("small file count")) {
                let name = pick(&mut rng, NAMES);
                let path = format!("{directory}/{name}-{index}.{suffix}");
                let kind = pick(&mut rng, KINDS);
                if kind == EntryKind::File {
                    let body = if directory == CHARTERS { charter_body(&mut rng) } else { random_body(&mut rng) };
                    tree.file(&path, &body);
                } else {
                    tree.entry(&path, kind);
                }
            }
            if directory == HOOKS {
                tree.file(CONFIG, &random_body(&mut rng));
            }
        }
        if rng.chance(500) {
            tree.file(OFFERS, &random_body(&mut rng));
        }
        tree
    }

    fn regular_files(seed: u64) -> Vec<(String, Vec<u8>)> {
        let mut rng = Rng::new(seed);
        let mut files = Vec::new();
        for (directory, suffix) in [(CHARTERS, "md"), (WAYS, "toml")] {
            for index in 0..rng.below(6) {
                let name = pick(&mut rng, NAMES);
                let suffix = if rng.chance(900) { suffix } else { "txt" };
                let body = if directory == CHARTERS { charter_body(&mut rng) } else { random_body(&mut rng) };
                files.push((format!("{directory}/{name}-{index}.{suffix}"), body));
            }
        }
        if rng.chance(500) {
            files.push((OFFERS.to_owned(), random_body(&mut rng)));
        }
        files
    }

    fn random_body(rng: &mut Rng) -> Vec<u8> {
        match rng.below(6) {
            0 => GOOD_OFFERS.to_vec(),
            1 => b"format = 2\n".to_vec(),
            2 => b"+++\nformat = 1\n+++\n".to_vec(),
            3 => GOOD_HOOKS.to_vec(),
            4 => Vec::new(),
            choice => {
                assert_eq!(choice, 5, "choice is the random-body case");
                (0..rng.below(BODY_BYTES)).map(|_| rng.next_u64().to_le_bytes()[0]).collect()
            }
        }
    }

    fn charter_body(rng: &mut Rng) -> Vec<u8> {
        let mut body = match rng.below(5) {
            0 => return random_body(rng),
            1 => String::new(),
            2 => "+++\n# front\nformat = 1\n+++\n".to_owned(),
            3 => format!(
                "+++\nsettings = '{}'\n{}+++\n",
                pick(rng, &["implementer", "reviewer", "unknown"]),
                pick(rng, &["", "format = 1\n", "format = 2\n", "model = 7\n"])
            ),
            4 => "+++\nsettings = 5\n".to_owned(),
            other => unreachable!("bounded alternative: {other}"),
        };
        body.push_str(pick(rng, &["", "Follow the brief.\n", "## Other heading\n"]));
        for _ in 0..rng.below(5) {
            let reasons = pick(rng, &["first", "timer, result", "", "news,,words", "frist", "first, first"]);
            let text = pick(rng, &["", "Consider the new information.\n", "\nWords.\n## Other heading\n"]);
            body.push_str("## part, on: ");
            body.push_str(reasons);
            body.push('\n');
            body.push_str(text);
        }
        body.into_bytes()
    }

    fn random_deployment(seed: u64) -> DeploymentCharters {
        let mut rng = Rng::new(seed);
        let mut offered = Vec::new();
        for name in ["implementer", "reviewer", "way-0", "a-9-1"] {
            if rng.chance(750) {
                let bytes = if rng.chance(900) { Some(rng.below(200)) } else { None };
                offered.push(CharterRoom {
                    name: name.as_bytes().into(),
                    bytes,
                    parts: u32::try_from(rng.below(5)).unwrap(),
                    wakes: WAKES.map(|wake| WakeRoom {
                        wake,
                        bytes: rng.chance(900).then(|| rng.below(200)),
                        measure: pick(&mut rng, &[Measure::Owned, Measure::Encoded, Measure::Rendered]),
                    }),
                });
            }
        }
        DeploymentCharters {
            reviewer: None,
            offered: offered.into_boxed_slice(),
            limit: u32::try_from(rng.below(32)).unwrap(),
        }
    }

    #[test]
    fn bounded_trees_and_verdicts_replay_from_the_seed() {
        for seed in 0..SEEDS {
            let (reading, reads) = random_tree(seed).read(FILE_BYTES);
            let (again, read_again) = random_tree(seed).read(FILE_BYTES);
            let deployment = random_deployment(seed);
            let verdict = reading.judge(Home::None, &deployment, &LANDING_BOUNDS, Some(&reading));
            assert_eq!(reads, read_again, "seed {seed}");
            assert_eq!(
                verdict,
                reading.judge(Home::None, &deployment, &LANDING_BOUNDS, Some(&reading)),
                "seed {seed}: judgement changed"
            );
            assert_eq!(
                verdict,
                again.judge(Home::None, &random_deployment(seed), &LANDING_BOUNDS, Some(&again)),
                "seed {seed}: tree did not replay"
            );
            assert!(verdict.faults.len() <= MAX_FAULTS, "seed {seed}: too many faults");
            assert!(reads.len() <= MAX_FILES + 4, "seed {seed}: too many reads");
            let files = reading.method_files();
            let retained: usize = files.iter().map(|file| file.bytes.len()).sum();
            assert!(retained <= MAX_TOTAL, "seed {seed}: retained too many bytes");

            let files = regular_files(seed);
            let mut regular = Tree::default();
            for dir in [CHARTERS, WAYS] {
                if files.iter().any(|(path, _)| path.starts_with(dir) && path != OFFERS) {
                    regular.dir(dir);
                }
            }
            for (path, body) in &files {
                regular.file(path, body);
            }
            let (regular, _) = regular.read(FILE_BYTES);
            let files: Vec<_> = files.iter().rev().map(|(path, body)| (path.as_bytes(), body.as_slice())).collect();
            assert_eq!(
                judge_files(&files, &deployment, &LANDING_BOUNDS, &[]),
                regular.judge(Home::Here, &deployment, &LANDING_BOUNDS, Some(&regular)),
                "seed {seed}"
            );
        }
    }

    #[test]
    fn charter_room_admits_each_exact_bound_and_refuses_a_byte_past_it() {
        for seed in 0..SEEDS {
            let mut rng = Rng::new(seed);
            let words = |n: u64| "x".repeat(usize::try_from(n).unwrap());
            // Positive instructions let each failing case be exactly one byte over.
            let instructions = 1 + rng.below(150);
            let mut file = words(instructions);
            let mut wake_bytes = [instructions; 2];
            let mut whole = instructions;
            for (heading, first, later) in
                [("first", true, false), ("nothing_awaited", false, true), ("words, news", true, true)]
            {
                // Draw both the selected kinds and the lengths, including an empty part.
                if !rng.chance(750) {
                    continue;
                }
                let bytes = rng.below(BODY_BYTES);
                write!(file, "\n## part, on: {heading}\n{}", words(bytes)).unwrap();
                let joined = bytes + 2;
                whole += joined + u64::try_from(size_of::<jig_domain_core_vocabulary::CharterPart>()).unwrap();
                wake_bytes[0] += u64::from(first) * joined;
                wake_bytes[1] += u64::from(later) * joined;
            }
            let [first, later] = wake_bytes;
            let (read, _) = tree(&[At::Listing(CHARTERS), At::File(GOAL, file.as_bytes())]).read(FILE_BYTES);
            for (whole, first, later, fault_start) in [
                (whole, first, later, None),
                (whole - 1, first, later, Some(b"its words take ".as_slice())),
                (whole, first - 1, later, Some(b"on a first wake ".as_slice())),
                (whole, first, later - 1, Some(b"on a later wake ".as_slice())),
            ] {
                let room = charter_room(whole, first, later);
                let deployment = DeploymentCharters { reviewer: None, offered: Box::new([room]), limit: 1 };
                let verdict = read.judge(Home::Here, &deployment, &LANDING_BOUNDS, Some(&read));
                assert_eq!(verdict.more, 0, "seed {seed}");
                if let Some(prefix) = fault_start {
                    let [fault] = verdict.faults.as_ref() else { panic!("seed {seed}: {verdict:?}") };
                    assert!(fault.why.starts_with(prefix), "seed {seed}: {verdict:?}");
                } else {
                    assert!(verdict.faults.is_empty(), "seed {seed}: {verdict:?}");
                }
            }
        }
    }

    fn good_tree_with_way(seed: u64, kind: EntryKind) -> (Tree, String) {
        let path = format!("{WAYS}/way-{:02x}.toml", Rng::new(seed).next_u64());
        let mut tree =
            tree(&[At::Listing(CHARTERS), At::Listing(WAYS), At::File(PAIR, GOOD_WAY), At::File(OFFERS, GOOD_OFFERS)]);
        if kind == EntryKind::File {
            tree.file(&path, GOOD_WAY);
        } else {
            tree.entry(&path, kind);
        }
        (tree, path)
    }

    #[test]
    fn changing_one_entry_adds_its_fault_to_a_good_tree() {
        for seed in 0..SEEDS {
            let (good, _) = good_tree_with_way(seed, EntryKind::File);
            let (reading, _) = good.read(FILE_BYTES);
            assert_eq!(
                reading.judge(Home::Here, &deployment(), &LANDING_BOUNDS, Some(&reading)),
                Verdict { method: true, ci: false, faults: Box::new([]), more: 0, warnings: Box::new([]) }
            );

            let (kind, why) = pick(
                &mut Rng::new(seed),
                &[
                    (EntryKind::Directory, "a directory; temper reads a regular file here"),
                    (EntryKind::Link, "a symbolic link; temper reads a regular file here"),
                    (EntryKind::Submodule, "a submodule; temper reads a regular file here"),
                ],
            );
            let (bad, path) = good_tree_with_way(seed, kind);
            let (reading, _) = bad.read(FILE_BYTES);
            let verdict = reading.judge(Home::Here, &deployment(), &LANDING_BOUNDS, Some(&reading));
            assert_eq!(verdict.faults.iter().map(shown).collect::<Vec<_>>(), [format!("{path}: {why}")], "seed {seed}");
            assert_eq!(verdict.more, 0);
        }
    }

    #[test]
    fn a_model_member_mutated_to_a_fault_is_judged_at_its_line() {
        for seed in 0..SEEDS {
            let mut rng = Rng::new(seed);
            let model = format!("any-model-{:x}", rng.next_u64());
            let base = format!(
                "headline = 'Fast'\nstart = 'build'\n[tasks.build.executor]\nagent = 'implementer'\nmodel = '{model}'\n"
            );
            let (good, changed, why) = pick(
                &mut rng,
                &[
                    (
                        "speed = 'standard'",
                        "speed = 'too:fast'",
                        "`speed`: a speed's name is 1 to 32 bytes with no colon",
                    ),
                    (
                        "sub_agents = [{ model = 'one' }, { model = 'two' }]",
                        "sub_agents = [{ model = 'one' }, { model = 'one' }]",
                        "`sub_agents` names `one` twice",
                    ),
                    (
                        "later = { effort = 'medium' }",
                        "later = { later = {} }",
                        "`later`: a later choice cannot name another `later`",
                    ),
                    (
                        "effort = 'high'",
                        "effort = 3",
                        "`effort`: an effort's name is 1 to 32 bytes with no control character",
                    ),
                ],
            );
            let deployment = deployment();
            let (before, _) = ways::project(format!("{base}{good}\n").as_bytes()).read(FILE_BYTES);
            let verdict = before.judge(Home::Here, &deployment, &LANDING_BOUNDS, Some(&before));
            assert_eq!(
                verdict,
                Verdict { method: true, ci: false, faults: Box::new([]), more: 0, warnings: Box::new([]) },
                "seed {seed}"
            );
            assert_eq!(verdict, before.judge(Home::Here, &deployment, &LANDING_BOUNDS, Some(&before)), "seed {seed}");
            let (after, _) = ways::project(format!("{base}{changed}\n").as_bytes()).read(FILE_BYTES);
            let verdict = after.judge(Home::Here, &deployment, &LANDING_BOUNDS, Some(&after));
            assert_eq!(
                verdict.faults.iter().map(shown).collect::<Vec<_>>(),
                [format!(".temper/ways/fast.toml:6: {why}")],
                "seed {seed}"
            );
            assert_eq!(verdict.more, 0);
        }
    }

    #[test]
    fn arbitrary_way_files_within_the_bound_judge_deterministically() {
        for seed in 0..SEEDS {
            let mut rng = Rng::new(seed);
            let bound = u64::from(FILE_BYTES);
            let len = if seed == 0 { bound } else { rng.below(bound) };
            let body: Vec<_> = (0..len).map(|_| rng.next_u64().to_le_bytes()[0]).collect();
            let (reading, _) = ways::project(&body).read(FILE_BYTES);
            let deployment = deployment();
            let judged = reading.judge(Home::Here, &deployment, &LANDING_BOUNDS, Some(&reading));
            assert!(judged.faults.len() <= MAX_FAULTS, "seed {seed}");
            assert_eq!(judged, reading.judge(Home::Here, &deployment, &LANDING_BOUNDS, Some(&reading)), "seed {seed}");
        }
        // A valid TOML file with many unknown keys exercises the bounded semantic pass too.
        let mut source = ways::BASE.to_owned();
        for i in 0..24_u32 {
            writeln!(&mut source, "unknown-{i} = 0").expect("writing into memory");
        }
        let (reading, _) = ways::project(source.as_bytes()).read(FILE_BYTES);
        let judged = reading.judge(Home::Here, &deployment(), &LANDING_BOUNDS, Some(&reading));
        assert_eq!(judged.faults.len(), MAX_FAULTS);
        assert_eq!(judged.more, 8);
        assert_eq!(judged.faults[0].why.as_ref(), b"unknown key `unknown-0`");
        assert_eq!(judged.faults[15].why.as_ref(), b"unknown key `unknown-15`");
    }

    #[test]
    fn arbitrary_long_way_lines_read_as_a_utf8_prefix_then_an_ellipsis() {
        const CHARACTERS: [char; 4] = ['x', 'é', '界', '𐍈'];
        for seed in 0..SEEDS {
            let mut rng = Rng::new(seed);
            let written: String = (0..rng.between(161, 600)).map(|_| pick(&mut rng, &CHARACTERS)).collect();
            let source = format!("line = '{written}'\n{}", ways::BASE);
            let way = temper_protocol_ways::read_way(b"fast", source.as_bytes()).expect("unheld line reads");
            let line = core::str::from_utf8(way.line.as_deref().expect("line present")).expect("line is UTF-8");
            let prefix = line.strip_suffix('…').expect("cut ends in an ellipsis");
            assert!(line.len() <= 160 && written.starts_with(prefix), "seed {seed}");
            let next = written.strip_prefix(prefix).unwrap().chars().next().unwrap();
            assert!(prefix.len() + next.len_utf8() > 157, "seed {seed}: the cut took too little");
        }
    }

    #[test]
    fn a_running_word_judges_whole_or_names_its_fault() {
        use temper_protocol_temper_dir::{DOING_BYTES, read_way, write_doing};

        use ways::{PRODUCED_CHANGE, PRODUCER_FIRST};
        let deployment = deployment();
        let word_line = PRODUCER_FIRST.lines().count() + 1;
        let after_change = word_line + PRODUCED_CHANGE.lines().count();
        for seed in 0..SEEDS {
            let mut rng = Rng::new(seed);
            let word = running_word(&mut rng, DOING_BYTES);
            let member = write_doing(word.as_bytes());
            let member = str::from_utf8(&member).expect("a word written in TOML");
            let good = format!("{PRODUCER_FIRST}{member}{PRODUCED_CHANGE}");
            let (before, _) = ways::project(good.as_bytes()).read(FILE_BYTES);
            let verdict = before.judge(Home::Here, &deployment, &LANDING_BOUNDS, Some(&before));
            assert!(verdict.faults.is_empty(), "seed {seed}: {verdict:?}");
            let way = read_way(b"fast", good.as_bytes()).expect("the judged word reads");
            assert_eq!(way.tasks[0].doing.as_deref(), Some(word.as_bytes()), "seed {seed}");

            let (bad, at, why) = pick(
                &mut rng,
                &[
                    (Some("'abcdefghijklmno'"), word_line, ways::DOING_FORM),
                    (Some("''"), word_line, ways::DOING_FORM),
                    (Some(r#""bad\u0085""#), word_line, ways::DOING_FORM),
                    (Some("'Bad'"), word_line, ways::DOING_FORM),
                    (None, after_change, ways::DOING_CHANGE),
                ],
            );
            let changed = match bad {
                Some(value) => format!("{PRODUCER_FIRST}doing = {value}\n{PRODUCED_CHANGE}"),
                None => format!("{PRODUCER_FIRST}{PRODUCED_CHANGE}{member}"),
            };
            let (after, _) = ways::project(changed.as_bytes()).read(FILE_BYTES);
            // A word has the same bounds even in a file this revision hasn't edited.
            let verdict = after.judge(Home::Here, &deployment, &LANDING_BOUNDS, Some(&after));
            assert_eq!(
                verdict.faults.iter().map(shown).collect::<Vec<_>>(),
                [format!(".temper/ways/fast.toml:{at}: {why}")],
                "seed {seed}"
            );
            assert_eq!(verdict.more, 0, "seed {seed}");
        }
    }

    fn running_word(rng: &mut Rng, bound: usize) -> String {
        const CODEPOINTS: u64 = 0x11_0000;
        let target = usize::try_from(rng.between(1, u64::try_from(bound).expect("the word bound fits a u64")))
            .expect("a length within the word bound fits a usize");
        let mut word = String::new();
        while word.len() < target {
            let raw = u32::try_from(rng.below(CODEPOINTS)).expect("the codepoints fit a u32");
            let sampled = char::from_u32(raw).filter(|ch| {
                !ch.is_ascii_uppercase() && !ch.is_control() && ch.len_utf8() <= target.saturating_sub(word.len())
            });
            word.push(sampled.unwrap_or_else(|| pick(rng, &['a', ' ', '"', '\\'])));
        }
        word
    }

    #[test]
    fn mutating_one_good_member_names_its_one_fault() {
        const GATE: &str = "holds = ['branch']\ncatch_up = 'after-each-landing'\ngates = ['review']\n[tasks.review]\nexecutor = { agent = 'reviewer' }\ncontract = 'verdict'\nlens = 'data safety'\nadvisory = true\nfreshness = 'exact'\n";
        const DEFAULTS: &str = "offer = ['fast']\n[[defaults.sets]]\nname = 'docs'\npatterns = ['docs/**']\n[[defaults.rules]]\nsets = ['docs']\nci = true\nunless_only = true\n";
        for seed in 0..SEEDS {
            let mut rng = Rng::new(seed);
            let good = format!(
                "{}budget = {}.5\ndeadline = 60\npriority = 0\nwakes = ['words']\nconversation = false\ntracked = true\n",
                ways::BASE,
                rng.below(100_000)
            );
            let deployment = deployment();
            let old_member = pick(
                &mut rng,
                &[
                    ("deadline = 60", "deadline = 59", 6, "`deadline`: whole seconds from 60 to 31,536,000"),
                    ("priority = 0", "priority = -1", 7, "`priority`: a whole number from 0 to 4,294,967,295"),
                    (
                        "tracked = true",
                        "tracked = false",
                        7,
                        "`priority`: only tracked work has a priority; `build` isn't tracked",
                    ),
                    ("wakes = ['words']", "wakes = ['words', 'words']", 8, "`wakes` names `words` twice"),
                    ("conversation = false", "conversation = 2", 9, "`conversation`: a boolean"),
                    ("start = 'build'", "start = 'other'", 2, "`start` names `other`, which is no recipe of this way"),
                ],
            );
            // Gate member lines follow the build recipe; defaults are in a separate file.
            let gate_offset = u32::try_from(good.lines().count()).expect("short way fixture");
            let new_member = pick(
                &mut rng,
                &[
                    (
                        "lens = 'data safety'",
                        "lens = ''",
                        gate_offset.saturating_add(7),
                        "`lens`: 1 to 120 bytes of text with no control character",
                    ),
                    ("advisory = true", "advisory = 'yes'", gate_offset.saturating_add(8), "`advisory`: a boolean"),
                    (
                        "freshness = 'exact'",
                        "freshness = 'stale'",
                        gate_offset.saturating_add(9),
                        "`freshness`: `exact` or `clean`",
                    ),
                    ("unless_only = true", "unless_only = 1", 8, "`unless_only`: a boolean"),
                    (
                        "catch_up = 'after-each-landing'",
                        "catch_up = 'all-the-time'",
                        gate_offset.saturating_add(2),
                        "`catch_up`: `when-needed` or `after-each-landing`",
                    ),
                ],
            );
            let with_gate = format!("{good}{GATE}");
            let land = format!(
                "headline = 'Ship {seed}'\nstart = 'land'\ntakes = ['diff']\n[tasks.land]\nexecutor = 'change'\nproducer = 'handed'\ninto = 'base'\n"
            );
            let take_member = pick(
                &mut rng,
                &[
                    ("['diff']", "['diff', 'diff']", 3, "`takes` names `diff` twice"),
                    (
                        "['diff']",
                        "['words']",
                        6,
                        "`producer`: a handed change must be the start of a way taking `[\"diff\"]`",
                    ),
                    ("['diff']", "'diff'", 3, "`takes`: an array of distinct offer input names"),
                ],
            );
            let person =
                format!("headline = 'Ask {seed}'\nstart = 'ask'\ntakes = []\n[tasks.ask]\nexecutor = 'person'\n");
            let person_takes = (
                "takes = []",
                pick(&mut rng, &["takes = ['words']", "takes = ['words', 'documents']"]),
                3,
                "`takes`: an accept can't start a person, so no chat offers this way; `ask` is a person",
            );
            for (way, defaults, (from, to, line, why)) in [
                (good.as_str(), None, old_member),
                (with_gate.as_str(), Some(DEFAULTS), new_member),
                (land.as_str(), None, take_member),
                (person.as_str(), None, person_takes),
            ] {
                let (reading, _) = project_with_defaults(way, defaults).read(FILE_BYTES);
                let judged = reading.judge(Home::Here, &deployment, &LANDING_BOUNDS, Some(&reading));
                assert_eq!(
                    judged,
                    Verdict { method: true, ci: false, faults: Box::new([]), more: 0, warnings: Box::new([]) },
                    "seed {seed}: original"
                );
                assert_eq!(
                    judged,
                    reading.judge(Home::Here, &deployment, &LANDING_BOUNDS, Some(&reading)),
                    "seed {seed}: replay"
                );

                let changed = way.replace(from, to);
                let changed_defaults = defaults.map(|text| text.replace(from, to));
                let (candidate, _) = project_with_defaults(&changed, changed_defaults.as_deref()).read(FILE_BYTES);
                let judged = candidate.judge(Home::Here, &deployment, &LANDING_BOUNDS, Some(&reading));
                assert_eq!(judged.faults.len(), 1, "seed {seed}: {judged:?}");
                assert_eq!(
                    (judged.faults[0].line, judged.faults[0].why.as_ref()),
                    (line, why.as_bytes()),
                    "seed {seed}"
                );
                assert_eq!(judged.more, 0, "seed {seed}");
            }
        }
    }

    fn project_with_defaults(way: &str, defaults: Option<&str>) -> Tree {
        let mut tree = ways::project(way.as_bytes());
        if let Some(defaults) = defaults {
            tree.file(OFFERS, defaults.as_bytes());
        }
        tree
    }
}
