//! The role's limits and links in a whole tree (temper/docs/design/protocol/role-file.md, 3–4).
use super::*;
use temper_engine_domain_forge_vocabulary::settings::Bounds;
use temper_protocol_temper_dir::{MethodFile, ROLES};

const PATH: &str = ".temper/roles/triager.toml";
const ROLE_DIR: &str = ".temper/roles";
const CHARTER_FILE: &str = ".temper/charters/triager.md";
const ROLE: &str = "# A role\ncharter = 'triager'\nbrief = 'Triage.'\nbudget = '25'\n";
const ROOMY: &[u8] = include_bytes!("../../formats/roles/1/.temper/charters/triager.md");
const NO_FILE: &str = ".temper/roles/triager.toml:2: `charter`: `triager` has no file: .temper/charters/triager.md";

fn roles_deployment(name: &[u8]) -> DeploymentCharters {
    DeploymentCharters {
        offered: Box::new([CharterRoom { name: name.into(), bytes: Some(4096), parts: 8, wakes: WakeRoom::UNBOUNDED }]),
        limit: 32,
        reviewer: None,
    }
}

#[test]
fn roles_are_home_method_and_are_retained() {
    let (reading, paths) = tree(&[At::Listing(ROLE_DIR), At::File(PATH, ROLE.as_bytes())]).read(FILE_BYTES);
    assert_eq!(paths, [ROOT, ROLE_DIR, PATH]);
    assert_eq!(reading.method_present(), Some(true));
    assert_eq!(reading.method_file(PATH.as_bytes()), Some(ROLE.as_bytes()));
    assert_eq!(
        reading.method_files().as_ref(),
        [MethodFile { path: PATH.as_bytes().into(), bytes: ROLE.as_bytes().into() }]
    );
    assert_eq!(touched(&[ROLES.into()], true), Touch::Method);
    assert_eq!(touched(&[PATH.as_bytes().into()], false), Touch::Method);
    for (home, other) in [
        (Home::Here, None),
        (
            Home::Elsewhere { name: b"owner/home".as_slice().into() },
            Some(".temper/roles: a project's roles live in its home repository, owner/home"),
        ),
        (Home::None, Some(".temper/roles: a project's roles live in its home repository, and it has none")),
    ] {
        let judged = reading.judge(home, &roles_deployment(b"standing-role"), &LANDING_BOUNDS, None);
        assert!(judged.method && !judged.ci);
        let mut expected = vec![NO_FILE];
        expected.extend(other);
        assert_eq!(judged.faults.iter().map(shown).collect::<Vec<_>>(), expected);
    }
    let (empty, reads) = tree(&[At::Listing(ROLE_DIR)]).read(FILE_BYTES);
    assert_eq!(reads, [ROOT, ROLE_DIR]);
    assert_eq!(empty.method_present(), Some(true));
    assert!(empty.method_files().is_empty());

    let files = [(PATH.as_bytes(), ROLE.as_bytes()), (CHARTER_FILE.as_bytes(), ROOMY)];
    let deployment = roles_deployment(b"standing-role");
    let retained = Reading::from_files(&files);
    let from_files = retained.judge(Home::Here, &deployment, &LANDING_BOUNDS, None);
    assert!(from_files.method && from_files.faults.is_empty());
    let (charters, _) = tree(&[At::Listing(CHARTERS), At::File(CHARTER_FILE, ROOMY)]).read(FILE_BYTES);
    assert!(charters.can_compose(PATH.as_bytes()));
    let composed = charters.with_composed_files(reading.method_files());
    assert_eq!(composed.method_files(), retained.method_files());
    assert_eq!(composed.judge(Home::Here, &deployment, &LANDING_BOUNDS, None), from_files);
}

#[test]
fn role_entries_are_regular_named_files_and_cuts_are_not_parsed() {
    let (reading, paths) = tree(&[
        At::Listing(ROLE_DIR),
        At::Entry(PATH, EntryKind::Link),
        At::Entry(".temper/roles/dir.toml", EntryKind::Directory),
        At::Entry(".temper/roles/submodule.toml", EntryKind::Submodule),
        At::File(".temper/roles/notes.md", b"format = 2"),
        At::File(".temper/roles/Wrong.toml", b"format = 2"),
        At::File(".temper/roles/cut.toml", b"format = 2"),
        At::CutFile(".temper/roles/cut.toml"),
    ])
    .read(FILE_BYTES);
    assert_eq!(paths, [ROOT, ROLE_DIR, ".temper/roles/cut.toml"]);
    assert!(reading.method_files().is_empty());
    let deployment = roles_deployment(b"standing-role");
    let verdict = reading.judge(Home::Here, &deployment, &LANDING_BOUNDS, None);
    assert_eq!(
        verdict.faults.iter().map(shown).collect::<Vec<_>>(),
        [
            format!(".temper/roles/Wrong.toml: `Wrong` {BAD_NAME}"),
            ".temper/roles/dir.toml: a directory; temper reads a NAME.toml regular file here".into(),
            ".temper/roles/notes.md: temper reads a NAME.toml regular file here".into(),
            ".temper/roles/submodule.toml: a submodule; temper reads a NAME.toml regular file here".into(),
            format!("{PATH}: a symbolic link; temper reads a NAME.toml regular file here"),
            format!(".temper/roles/cut.toml: {CUT}"),
        ]
    );
    let (wrong_root, reads) = tree(&[At::Entry(ROLE_DIR, EntryKind::Link)]).read(FILE_BYTES);
    assert_eq!(reads, [ROOT]);
    let verdict = wrong_root.judge(Home::Here, &deployment, &LANDING_BOUNDS, None);
    assert!(verdict.method);
    assert_eq!(
        verdict.faults.iter().map(shown).collect::<Vec<_>>(),
        [".temper/roles: a symbolic link; temper reads a directory here"]
    );
}

#[test]
fn role_charter_must_be_a_project_file_run_by_an_offered_charter() {
    let missing_settings = b"Own the findings.\n";
    for (settings, file, expected) in [
        (b"triager".as_slice(), None, vec![NO_FILE]),
        (
            b"standing-role".as_slice(),
            Some(missing_settings.as_slice()),
            vec![
                ".temper/charters/triager.md: no `settings`, and this deployment offers no charter `triager`",
                ".temper/roles/triager.toml:2: `charter`: .temper/charters/triager.md names no settings, and the deployment has no charter triager: write settings = \"standing-role\"",
            ],
        ),
        (b"standing-role".as_slice(), Some(ROOMY), vec![]),
        (
            b"different".as_slice(),
            Some(ROOMY),
            vec![
                ".temper/charters/triager.md:2: `settings` names `standing-role`, which this deployment's settings don't offer",
            ],
        ),
        (b"triager".as_slice(), Some(missing_settings.as_slice()), vec![]),
    ] {
        let mut tree = tree(&[At::Listing(ROLE_DIR), At::File(PATH, ROLE.as_bytes())]);
        if let Some(file) = file {
            tree.dir(CHARTERS);
            tree.file(CHARTER_FILE, file);
        }
        let (reading, _) = tree.read(FILE_BYTES);
        let verdict = reading.judge(Home::Here, &roles_deployment(settings), &LANDING_BOUNDS, None);
        assert_eq!(verdict.faults.iter().map(shown).collect::<Vec<_>>(), expected);
    }
}

#[test]
fn role_ways_are_named_by_the_written_offer_or_stock() {
    let cases = [
        (None, "change", None),
        (None, "porting", Some("porting")),
        (Some(GOOD_OFFERS), "pair", None),
        (Some(GOOD_OFFERS), "porting", Some("porting")),
        (Some(GOOD_OFFERS), "change", Some("change")),
    ];
    for (offers, way, fault) in cases {
        let role = format!("{ROLE}\n\nways = ['{way}']\n");
        let mut tree = tree_with_role_and_charter(role.as_bytes());
        if let Some(offers) = offers {
            tree.dir(WAYS);
            tree.file(OFFERS, offers);
            tree.file(PAIR, GOOD_WAY);
            // Its file alone does not make `change` part of the project's offer.
            tree.file(".temper/ways/change.toml", GOOD_WAY);
        }
        let (reading, _) = tree.read(FILE_BYTES);
        let verdict = reading.judge(Home::Here, &roles_deployment(b"standing-role"), &LANDING_BOUNDS, None);
        let expected = fault.map(|way| format!("{PATH}:7: `ways` names `{way}`, which the project doesn't offer"));
        assert_eq!(verdict.faults.iter().map(shown).collect::<Vec<_>>(), expected.into_iter().collect::<Vec<_>>());
    }
}

#[test]
fn role_budget_uses_the_live_figure_and_amount_words() {
    for (amount, limit, why) in [
        ("250", LANDING_BOUNDS.role_budget, Some("250 is past this deployment's forge.role_budget, 100")),
        ("100", LANDING_BOUNDS.role_budget, None),
        ("100.05", 9_901, Some("100.05 is past this deployment's forge.role_budget, 99.01")),
        ("250", 25_001, None),
    ] {
        let text = ROLE.replace("'25'", &format!("'{amount}'"));
        let files = [(PATH.as_bytes(), text.as_bytes()), (CHARTER_FILE.as_bytes(), ROOMY)];
        let (reading, _) = tree_with_role_and_charter(text.as_bytes()).read(FILE_BYTES);
        let deployment = roles_deployment(b"standing-role");
        let bounds = Bounds { role_budget: limit, ..LANDING_BOUNDS };
        let actual = reading.judge(Home::Here, &deployment, &bounds, None);
        assert_eq!(judge_files(&files, &deployment, &bounds, &[]), actual);
        let expected = why.map(|why| format!("{PATH}:4: `budget`: {why}"));
        assert_eq!(actual.faults.iter().map(shown).collect::<Vec<_>>(), expected.into_iter().collect::<Vec<_>>());
    }
}

#[test]
fn role_faults_follow_entries_other_files_and_source_lines() {
    let role = "ways = ['porting']\ncharter = 'triager'\nbudget = '250'\nbrief = 'Triage.'\n";
    let other = ".temper/roles/last.toml";
    let (reading, _) = tree(&[
        At::Listing(ROLE_DIR),
        At::File(PATH, role.as_bytes()),
        At::File(other, b"unexpected = 0\nformat = 2\n"),
        At::File(".temper/roles/zzz.md", b""),
        At::File(".temper/areas.toml", b"format = 0\n"),
    ])
    .read(FILE_BYTES);
    let verdict = reading.judge(Home::None, &roles_deployment(b"standing-role"), &LANDING_BOUNDS, None);
    assert_eq!(
        verdict.faults.iter().map(shown).collect::<Vec<_>>(),
        [
            ".temper/roles/zzz.md: temper reads a NAME.toml regular file here".into(),
            format!(".temper/areas.toml:1: {BAD_FORMAT}"),
            format!("{other}:2: {NEWER}"),
            format!("{PATH}:1: `ways` names `porting`, which the project doesn't offer"),
            NO_FILE.into(),
            format!("{PATH}:3: `budget`: 250 is past this deployment's forge.role_budget, 100"),
            ".temper/areas.toml: a project's areas live in its home repository, and it has none".into(),
            ".temper/roles: a project's roles live in its home repository, and it has none".into(),
        ]
    );
}

#[test]
fn obsolete_questions_grant_warns_and_gives_no_value() {
    let role = format!("{ROLE}ways = ['change']\nmay_set = ['questions']\n");
    let (reading, _) = tree_with_role_and_charter(role.as_bytes()).read(FILE_BYTES);
    let verdict = reading.judge(Home::Here, &roles_deployment(b"standing-role"), &LANDING_BOUNDS, None);
    assert!(verdict.faults.is_empty());
    assert_eq!(
        verdict.warnings.iter().map(shown).collect::<Vec<_>>(),
        [format!("{PATH}:6: `questions`: questions always go up; read and ignored"),]
    );
    let read = temper_protocol_temper_dir::read_role_file(b"triager", role.as_bytes()).unwrap();
    assert_eq!(read.spec.as_ref(), b"Triage.\n\nWays: change\n");
}

fn tree_with_role_and_charter(role: &[u8]) -> Tree {
    tree(&[At::Listing(ROLE_DIR), At::File(PATH, role), At::Listing(CHARTERS), At::File(CHARTER_FILE, ROOMY)])
}
