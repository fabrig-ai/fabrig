//! Landing is a home method file in the common tree judgement.
use super::*;
use temper_protocol_temper_dir::{LANDING_TOML, MethodFile, judge_files_with_omissions};

const PATH: &str = ".temper/landing.toml";
const GOOD: &[u8] = b"[landing]\nbatch = 4\nflakes = { rerun = 2 }\n";

#[test]
fn a_landing_only_tree_is_method_and_keeps_its_file() {
    let (reading, paths) = tree(&[At::File(PATH, GOOD)]).read(FILE_BYTES);
    assert_eq!(paths, [ROOT, PATH]);
    assert_eq!(reading.method_present(), Some(true));
    assert_eq!(reading.method_file(LANDING_TOML), Some(GOOD));
    assert_eq!(reading.method_files().as_ref(), [MethodFile { path: LANDING_TOML.into(), bytes: GOOD.into() }]);
    assert_eq!(touched(&[LANDING_TOML.into()], true), Touch::Method);
    assert_eq!(touched(&[b".temper/landing.toml/child".as_slice().into()], true), Touch::Method);
    for (home, faults) in [
        (Home::Here, Vec::new()),
        (
            Home::Elsewhere { name: b"owner/home".as_slice().into() },
            vec!["a project's landing lives in its home repository, owner/home"],
        ),
        (Home::None, vec!["a project's landing lives in its home repository, and it has none"]),
    ] {
        let judgement = reading.judge(home, &deployment(), &LANDING_BOUNDS, Some(&reading));
        assert!(judgement.method && !judgement.ci);
        assert_eq!(
            judgement.faults.iter().map(|fault| core::str::from_utf8(&fault.why).unwrap()).collect::<Vec<_>>(),
            faults
        );
    }
}

#[test]
fn wrong_kind_or_cut_landing_file_is_not_parsed() {
    for (kind, found) in [
        (EntryKind::Directory, "a directory"),
        (EntryKind::Link, "a symbolic link"),
        (EntryKind::Submodule, "a submodule"),
    ] {
        let (reading, paths) = tree(&[At::Entry(PATH, kind)]).read(FILE_BYTES);
        assert_eq!(paths, [ROOT]);
        assert_eq!(reading.method_present(), Some(true));
        assert!(reading.method_files().is_empty());
        let verdict = reading.judge(Home::Here, &deployment(), &LANDING_BOUNDS, Some(&reading));
        assert_eq!(
            verdict.faults.iter().map(shown).collect::<Vec<_>>(),
            [format!("{PATH}: {found}; temper reads a regular file here")]
        );
    }
    let mut tree = tree(&[At::File(PATH, b"format = 2\n")]);
    tree.cut(PATH);
    let (reading, _) = tree.read(FILE_BYTES);
    assert!(reading.method_files().is_empty());
    let verdict = reading.judge(Home::Here, &deployment(), &LANDING_BOUNDS, Some(&reading));
    assert_eq!(verdict.faults.iter().map(shown).collect::<Vec<_>>(), [format!("{PATH}: {CUT}")]);
}

#[test]
fn landing_form_or_figure_faults_are_ordered_with_the_tree_and_retained_judgements() {
    for (body, why) in [
        (b"format = 2\n[landing]\nbatch = 5\n".as_slice(), format!("{PATH}:1: {NEWER}")),
        (b"[landing]\nbatch = 5\nretries = 1\n".as_slice(), format!("{PATH}:3: unknown key `retries`")),
        (
            b"[landing]\nbatch = 5\n".as_slice(),
            format!("{PATH}:2: `batch`: 5 is past this deployment's forge.landing_members, 4"),
        ),
    ] {
        let files = [
            (LANDING_TOML, body),
            (b".temper/areas.toml".as_slice(), b"format = 0\n".as_slice()),
            (OFFERS.as_bytes(), b"format = 0\n".as_slice()),
        ];
        let (reading, _) = tree(&[
            At::File(PATH, body),
            At::File(".temper/areas.toml", b"format = 0\n"),
            At::File(OFFERS, b"format = 0\n"),
            At::Entry(CHARTERS, EntryKind::Link),
        ])
        .read(FILE_BYTES);
        let deployment = deployment();
        let verdict = reading.judge(Home::None, &deployment, &LANDING_BOUNDS, Some(&reading));
        let expected = [format!(".temper/areas.toml:1: {BAD_FORMAT}"), why, format!("{OFFERS}:1: {BAD_FORMAT}")];
        let mut ordered = vec![".temper/charters: a symbolic link; temper reads a directory here".to_owned()];
        ordered.extend(expected.clone());
        ordered.extend([
            ".temper/areas.toml: a project's areas live in its home repository, and it has none".into(),
            ".temper/charters: a project's ways live in its home repository, and it has none".into(),
            format!("{PATH}: a project's landing lives in its home repository, and it has none"),
            format!("{OFFERS}: a project's ways live in its home repository, and it has none"),
        ]);
        assert_eq!(verdict.faults.iter().map(shown).collect::<Vec<_>>(), ordered);
        let retained = judge_files(&files, &deployment, &LANDING_BOUNDS, &[]);
        let (batch, omitted) = judge_files_with_omissions(&files, &deployment, &LANDING_BOUNDS, &[], &files);
        assert_eq!(retained.faults.iter().map(shown).collect::<Vec<_>>(), expected);
        assert_eq!(batch, retained);
        assert!(omitted.is_empty());
    }
}
