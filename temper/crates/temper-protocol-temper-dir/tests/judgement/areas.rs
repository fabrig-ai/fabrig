//! The areas file's form and place in the judgement (temper/docs/design/protocol/areas-file.md, 8).
use super::*;
use core::fmt::Write as _;
use temper_protocol_temper_dir::{AREAS_TOML, AreasFile, FileArea, MethodFile, read_areas, write_areas};

const PATH: &str = ".temper/areas.toml";
const FIXTURE: &[u8] = include_bytes!("../../formats/areas/1/areas.toml");
const WORDS: &str = "`words`: 1 to 480 bytes of UTF-8, with no control character";
const MAX_AREAS: usize = 16;
const MAX_WORDS: usize = 480;
const MAX_NAME: usize = 32;

#[test]
fn area_faults_pin_the_rule_and_line() {
    let mut sixteen = String::new();
    for i in 0..MAX_AREAS {
        write!(sixteen, "[[areas]]\nname = 'a{i}'\nwords = 'Things'\n").expect("append a valid area");
    }
    let excess = format!("{sixteen}[[areas]]\nname = 'Invalid'\nwords = ''\n[[areas]]\nowner = 'later'\n");
    let long_words = format!("[[areas]]\nname = 'store'\nwords = '{}!'\n", "é".repeat(MAX_WORDS / 2));
    let long_name = "a".repeat(MAX_NAME + 1);
    let long_named = format!("[[areas]]\nname = '{long_name}'\nwords = 'x'\n");
    let long_name_fault = format!("`name`: `{long_name}` {BAD_NAME}");
    let bad_name = format!("`name`: `Store` {BAD_NAME}");
    let rows: &[(&[u8], u32, &str)] = &[
        (b"\nextra = true\n", 2, "unknown key `extra`"),
        (b"[[areas]]\nname = 'store'\nwords = 'x'\nextra = { nested = true }\n", 4, "unknown key `extra`"),
        (
            b"[[areas]]\nname = 'store'\nwords = 'x'\nowner = 'party 1'\n",
            4,
            "unknown key `owner`: an area's owner is a setting, kind 14's",
        ),
        (b"\n\nareas = true\n", 3, "`areas`: an array of tables"),
        (b"areas = [\n  1,\n]\n", 2, "`areas`: an array of tables"),
        (b"[[areas]]\nname = 1\nwords = 'x'\n", 2, "`name`: text"),
        (b"[[areas]]\nname = 'store'\nwords = false\n", 3, "`words`: text"),
        (b"\n[[areas]]\nwords = 'x'\n", 2, "`[[areas]]` has no `name`"),
        (b"\n[[areas]]\nname = 'store'\n", 2, "`[[areas]]` has no `words`"),
        (excess.as_bytes(), 49, "`[[areas]]`: a project holds at most 16 areas"),
        (b"[[areas]]\nname = 'Store'\nwords = 'x'\n", 2, &bad_name),
        (long_named.as_bytes(), 2, &long_name_fault),
        (
            b"[[areas]]\nname = 'store'\nwords = 'x'\n\n[[areas]]\nname = 'store'\nwords = 'y'\n",
            6,
            "`name`: `store` is given twice",
        ),
        (b"[[areas]]\nname = 'store'\nwords = ''\n", 3, WORDS),
        (long_words.as_bytes(), 3, WORDS),
        (b"[[areas]]\nname = 'store'\nwords = \"x\\n\"\n", 3, WORDS),
        (b"[[areas]]\nname = 'store'\nwords = \"x\\u0085\"\n", 3, WORDS),
        (b"extra = true\nformat = 0\n", 2, BAD_FORMAT),
        (b"extra = true\nformat = 2\n", 2, NEWER),
        (b"[[areas]\n", 1, "does not parse as TOML"),
        (b"\xff", 1, "not UTF-8"),
    ];
    assert_eq!(read_areas(sixteen.as_bytes()).expect("16 areas fit").areas.len(), MAX_AREAS);
    for (body, line, why) in rows {
        let expect = Fault { path: AREAS_TOML.into(), line: *line, why: why.as_bytes().into() };
        assert_eq!(read_areas(body).expect_err("the form or an area is refused").as_ref(), [expect], "{why}");
    }
}

fn area(name: &str, words: &str, line: u32) -> FileArea {
    FileArea { name: name.as_bytes().into(), words: words.as_bytes().into(), line }
}

#[test]
fn frozen_areas_format_one_reads_in_file_order() {
    let expected = AreasFile {
        areas: Box::new([
            area("store", "The \"journal\" and its café index.", 1),
            area("build", "Helpers under scripts\\build.", 5),
        ]),
    };
    assert_eq!(read_areas(FIXTURE), Ok(expected));
}

#[test]
fn area_writer_uses_format_one_basic_strings_and_round_trips() {
    let empty = AreasFile { areas: Box::default() };
    assert!(write_areas(&empty).is_empty());
    for text in [b"".as_slice(), b"format = 1\n", b"areas = []\n"] {
        assert_eq!(read_areas(text).as_ref(), Ok(&empty));
    }
    let words = "It covers \"café\\billing\".";
    let file = AreasFile { areas: Box::new([area("store-2", words, 0), area("a", "x", 0)]) };
    let written = write_areas(&file);
    assert_eq!(
        written.as_ref(),
        "[[areas]]\nname = \"store-2\"\nwords = \"It covers \\\"café\\\\billing\\\".\"\n\n[[areas]]\nname = \"a\"\nwords = \"x\"\n".as_bytes()
    );
    assert_eq!(read_areas(&written), Ok(AreasFile { areas: Box::new([area("store-2", words, 1), area("a", "x", 5)]) }));
    let max_area = area(&"a".repeat(MAX_NAME), &"é".repeat(MAX_WORDS / 2), 1);
    let file = AreasFile { areas: Box::new([max_area]) };
    assert_eq!(read_areas(&write_areas(&file)), Ok(file));
}

#[test]
fn an_areas_only_tree_holds_method_and_keeps_the_file() {
    let (reading, paths) = tree(&[At::File(PATH, FIXTURE)]).read(FILE_BYTES);
    assert_eq!(paths, [ROOT, PATH]);
    assert_eq!(reading.method_present(), Some(true));
    assert_eq!(reading.method_file(AREAS_TOML), Some(FIXTURE));
    let files = reading.method_files();
    assert_eq!(files.as_ref(), [MethodFile { path: AREAS_TOML.into(), bytes: FIXTURE.into() }]);
    assert_eq!(
        reading.judge(Home::Here, &deployment(), &LANDING_BOUNDS, Some(&reading)),
        Verdict { method: true, ci: false, faults: Box::default(), more: 0, warnings: Box::new([]) }
    );
    let away = reading.judge(
        Home::Elsewhere { name: b"owner/home".as_slice().into() },
        &deployment(),
        &LANDING_BOUNDS,
        Some(&reading),
    );
    assert_eq!(
        away.faults.iter().map(shown).collect::<Vec<_>>(),
        [".temper/areas.toml: a project's areas live in its home repository, owner/home"]
    );
}

#[test]
fn area_faults_follow_entry_and_file_order_with_home_faults_last() {
    let (reading, _) = tree(&[
        At::Entry(CHARTERS, EntryKind::Link),
        At::File(OFFERS, b"format = 0\n"),
        At::File(PATH, b"[[areas]]\nwords = ''\nname = 'Store'\n"),
    ])
    .read(FILE_BYTES);
    for (home, name) in
        [(Home::Elsewhere { name: b"owner/home".as_slice().into() }, "owner/home"), (Home::None, "and it has none")]
    {
        let verdict = reading.judge(home, &deployment(), &LANDING_BOUNDS, Some(&reading));
        assert_eq!(
            verdict.faults.iter().map(shown).collect::<Vec<_>>(),
            [
                ".temper/charters: a symbolic link; temper reads a directory here".to_owned(),
                format!("{PATH}:2: {WORDS}"),
                format!("{PATH}:3: `name`: `Store` {BAD_NAME}"),
                format!("{OFFERS}:1: {BAD_FORMAT}"),
                format!("{PATH}: a project's areas live in its home repository, {name}"),
                format!("{CHARTERS}: a project's ways live in its home repository, {name}"),
                format!("{OFFERS}: a project's ways live in its home repository, {name}"),
            ]
        );
    }
}

#[test]
fn a_wrong_kind_areas_entry_is_method_but_is_not_read() {
    for (kind, found) in [(EntryKind::Directory, "a directory"), (EntryKind::Link, "a symbolic link")] {
        let (reading, paths) = tree(&[At::Entry(PATH, kind)]).read(FILE_BYTES);
        assert_eq!(paths, [ROOT]);
        assert_eq!(reading.method_present(), Some(true));
        assert!(reading.method_files().is_empty());
        let verdict = reading.judge(Home::None, &deployment(), &LANDING_BOUNDS, Some(&reading));
        assert_eq!(
            verdict.faults.iter().map(shown).collect::<Vec<_>>(),
            [
                format!("{PATH}: {found}; temper reads a regular file here"),
                format!("{PATH}: a project's areas live in its home repository, and it has none"),
            ]
        );
    }
}

#[test]
fn the_areas_file_stops_at_its_byte_bound() {
    let comment = ci_comment(0);
    for (body, cut) in [(&comment, false), (&ci_comment(1), true)] {
        let (reading, _) = tree(&[At::File(PATH, body)]).read(FILE_BYTES.saturating_add(1));
        let verdict = reading.judge(Home::Here, &deployment(), &LANDING_BOUNDS, Some(&reading));
        assert_eq!(reading.method_file(AREAS_TOML).is_none(), cut);
        if cut {
            assert_eq!(verdict.faults.iter().map(shown).collect::<Vec<_>>(), [format!("{PATH}: {CUT}")]);
            assert_eq!(
                read_areas(body).expect_err("oversized TOML is refused").iter().map(shown).collect::<Vec<_>>(),
                [format!("{PATH}:1: {CUT}")]
            );
        } else {
            assert!(verdict.faults.is_empty());
        }
    }
}

#[test]
fn an_areas_path_is_a_method_touch() {
    for (path, want) in [(AREAS_TOML, Touch::Method), (b".temper/areas.toml.old".as_slice(), Touch::Temper)] {
        assert_eq!(touched(&[path.into()], true), want);
    }
}
