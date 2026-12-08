use super::fixtures::{Frame, charter::Case, skill};
use crate::start::skill::folder;
use skein_io::kernel::Exit;
use temper_shell::directories::EnvironmentEntry;

const SCRATCH: &[u8] = b"/scratch";
const OUT: &[&[u8]] = &[b"skill", b"--out", b"out"];
const SKILL_PATH: &[u8] = b"out/temper/SKILL.md";
const CLAUDE: &[&[u8]] = &[b"skill", b"--for", b"claude"];
const CODEX: &[&[u8]] = &[b"skill", b"--for", b"codex"];
const CLAUDE_PATH: &[u8] = b"/scratch/.claude/skills/temper/SKILL.md";
const CODEX_PATH: &[u8] = b"/scratch/.agents/skills/temper/SKILL.md";
const OLD: &[u8] = b"old skill\n";
const EDIT: &[u8] = b"person's new words\n";
const HOME: (&[u8], &[u8]) = (b"HOME", SCRATCH);
const DESTINATION_LOCKS: u32 = 1;

fn scratch() -> Case {
    let mut disk = Case::destination();
    disk.seed_directory(SCRATCH);
    disk
}

fn environment(values: &[(&[u8], &[u8])]) -> Vec<EnvironmentEntry> {
    values.iter().map(|(key, value)| (Box::from(*key), Box::from(*value))).collect()
}

fn installed(words: &[&[u8]], environment: &[EnvironmentEntry], disk: Case) -> Frame {
    let mut frame = skill::frame(words, environment, disk).expect("skill starts");
    frame.drain();
    frame
}

fn tree(frame: &Frame) -> &Case {
    frame.charter.as_ref().expect("skill's fake tree")
}

fn published(frame: &Frame, path: &[u8]) {
    published_bytes(frame, path, &skill::text());
}

fn published_bytes(frame: &Frame, path: &[u8], bytes: &[u8]) {
    assert_eq!(frame.exit(), Some(Exit::Code(0)));
    assert_eq!(frame.stderr(), b"");
    assert_eq!(frame.stdout(), [path, b"\n"].concat());
    let tree = tree(frame);
    assert_eq!(tree.published, [path]);
    assert_eq!(tree.tree.get(path).map(Vec::as_slice), Some(bytes));
    assert_eq!(frame.locks, DESTINATION_LOCKS);
    assert_eq!(frame.first_connect, None);
    assert_eq!(frame.requests(), 0);
    assert!(!frame.opened(b"directory"));
}

#[test]
fn skill_on_stdout_opens_nothing_and_sends_nothing() {
    let frame = installed(&[b"skill"], &[], scratch());
    assert_eq!(frame.exit(), Some(Exit::Code(0)));
    assert_eq!(frame.stdout(), skill::text().as_ref());
    assert_eq!(frame.stderr(), b"");
    assert!(frame.no_directory());
    assert!(tree(&frame).tree.is_empty());
    assert_eq!(frame.requests(), 0);
}

#[test]
fn skill_makes_missing_folders_and_prints_its_path() {
    let frame = installed(OUT, &[], scratch());
    published(&frame, SKILL_PATH);
    assert!(tree(&frame).directories().contains(b"out".as_slice()));
    assert!(tree(&frame).directories().contains(b"out/temper".as_slice()));
}

#[test]
fn skill_uses_each_programs_personal_folder() {
    for (words, vars, path) in [
        (CLAUDE, environment(&[HOME]), CLAUDE_PATH),
        (CLAUDE, environment(&[HOME, (b"CLAUDE_CONFIG_DIR", b"/claude")]), b"/claude/skills/temper/SKILL.md"),
        (CODEX, environment(&[HOME, (b"CODEX_HOME", b"/ignored")]), CODEX_PATH),
    ] {
        let frame = installed(words, &vars, scratch());
        published(&frame, path);
    }
}

#[test]
fn skill_follows_an_existing_linked_folder() {
    const GIVEN: &[u8] = b"/scratch/skills";
    const REAL: &[u8] = b"/other/skills";
    const WRITTEN: &[u8] = b"/other/skills/temper/SKILL.md";
    let mut disk = scratch();
    disk.seed_directory(REAL);
    disk.startup_link = Some((GIVEN, REAL));
    let frame = installed(&[b"skill", b"--out", GIVEN], &[], disk);
    assert_eq!(frame.exit(), Some(Exit::Code(0)));
    assert_eq!(frame.stdout(), b"/scratch/skills/temper/SKILL.md\n");
    assert_eq!(tree(&frame).published, [WRITTEN]);
    assert_eq!(tree(&frame).tree.get(WRITTEN).map(Vec::as_slice), Some(skill::text().as_ref()));
}

#[test]
fn skill_replaces_only_its_file_after_the_sync() {
    const OTHER_PATH: &[u8] = b"out/temper/mine";
    const OTHER: &[u8] = b"leave this alone\n";
    let mut disk = scratch();
    disk.seed_file(SKILL_PATH, OLD);
    disk.seed_file(OTHER_PATH, OTHER);
    let mut frame = skill::frame(OUT, &[], disk).expect("skill starts");
    frame.hold_stores = Some(());
    frame.drain();
    assert_eq!(frame.exit(), None);
    assert_eq!(tree(&frame).tree.get(SKILL_PATH).map(Vec::as_slice), Some(OLD));
    assert_eq!(frame.stdout(), b"");
    frame.hold_stores = None;
    frame.drain();
    published(&frame, SKILL_PATH);
    assert_eq!(tree(&frame).tree.get(OTHER_PATH).map(Vec::as_slice), Some(OTHER));
}

fn refused(words: &[&[u8]], vars: &[EnvironmentEntry], disk: Case, line: &str) {
    let Err((status, why)) = skill::frame(words, vars, disk) else { panic!("skill should refuse: {line}") };
    assert_eq!((status, why.as_str()), (1, line));
}

#[test]
fn skill_refuses_invalid_flags_before_starting_the_host() {
    const USAGE: &str = "usage: temper ctl skill [--for claude|codex | --out DIR]";
    for words in [
        &[b"skill".as_slice(), b"--for", b"claude", b"--out", b"out"][..],
        &[b"skill", b"--for", b"claude", b"--for", b"codex"],
        &[b"skill", b"--out", b"out", b"--out", b"other"],
        &[b"skill", b"--for"],
        &[b"skill", b"--out"],
        &[b"skill", b"another"],
        &[b"skill", b"--json"],
    ] {
        refused(words, &[], scratch(), USAGE);
    }
}

#[test]
fn skill_refuses_unusable_program_folders_before_starting_the_host() {
    for (words, environment, why) in [
        (
            &[b"skill".as_slice(), b"--for", b"cursor"][..],
            Vec::new(),
            "skill: no program cursor; --for takes claude or codex",
        ),
        (CLAUDE, Vec::new(), "skill: HOME is not set; name the folder with --out DIR"),
        (CODEX, environment(&[(b"HOME", b"relative")]), "skill: HOME is not an absolute path"),
        (
            CLAUDE,
            environment(&[(b"CLAUDE_CONFIG_DIR", b"relative"), (b"HOME", SCRATCH)]),
            "skill: CLAUDE_CONFIG_DIR is not an absolute path",
        ),
    ] {
        refused(words, &environment, scratch(), why);
    }
}

#[test]
fn skill_names_the_first_file_blocking_a_folder() {
    let mut disk = scratch();
    disk.seed_file(b"/scratch/block", b"not a folder");
    refused(
        &[b"skill", b"--out", b"/scratch/block/skills"],
        &[],
        disk,
        "/scratch/block could not be made: NotADirectory",
    );
}

#[test]
fn skill_refuses_a_directory_at_the_leaf() {
    let mut disk = scratch();
    disk.seed_directory(SKILL_PATH);
    refused(OUT, &[], disk, "out/temper/SKILL.md could not be written: IsADirectory");
}

fn existing(path: &[u8], bytes: &[u8]) -> Case {
    let mut disk = scratch();
    disk.seed_file(path, bytes);
    disk
}

fn bound_frame(disk: Case, replace: bool) -> Frame {
    skill::bound(b"claude", &environment(&[HOME]), disk, replace).expect("bound preflight succeeded")
}

fn installed_bound(frame: &mut Frame, path: &[u8]) {
    frame.drain();
    published_bytes(frame, path, &skill::current_bound());
}

#[test]
fn bound_skill_uses_the_two_personal_folders() {
    for (program, path) in [(b"claude".as_slice(), CLAUDE_PATH), (b"codex", CODEX_PATH)] {
        let mut frame = skill::bound(program, &environment(&[HOME, (b"CODEX_HOME", b"/ignored")]), scratch(), false)
            .expect("bound preflight succeeded");
        installed_bound(&mut frame, path);
    }
}

#[test]
fn bound_skill_refreshes_the_same_binding_across_releases() {
    let previous = skill::bound_text("8.0.0", skill::BINDING);
    let mut frame = bound_frame(existing(CLAUDE_PATH, &previous), false);
    installed_bound(&mut frame, CLAUDE_PATH);
}

#[test]
fn bound_preflight_refuses_unrecognized_skills_without_explicit_replacement() {
    const NOT_LIVE: &[u8] = b"fixture skill content, never printed in a refusal";
    let mut edited = skill::current_bound().into_vec();
    edited.extend_from_slice(NOT_LIVE);
    for prior in
        [edited.into_boxed_slice(), skill::bound_text("8.0.0", skill::OTHER_BINDING), skill::text(), OLD.into()]
    {
        let disk = existing(CLAUDE_PATH, &prior);
        let Err((status, why)) = skill::bound(b"claude", &environment(&[HOME]), disk, false) else {
            panic!("a divergent skill must be refused before installation");
        };
        assert_eq!(status, 1);
        assert_eq!(
            why,
            "/scratch/.claude/skills/temper/SKILL.md conflicts with this Box's skill; --replace-skill replaces this program's one Temper skill without changing either Box or signing out the other directory"
        );
    }
}

#[test]
fn explicit_replacement_publishes_over_another_boxes_skill() {
    let previous = skill::bound_text("8.0.0", skill::OTHER_BINDING);
    let mut frame = bound_frame(existing(CLAUDE_PATH, &previous), true);
    installed_bound(&mut frame, CLAUDE_PATH);
}

#[test]
fn bound_install_resolves_linked_ancestors() {
    const GIVEN: &[u8] = b"/scratch/.claude/skills";
    const REAL: &[u8] = b"/other/skills";
    const WRITTEN: &[u8] = b"/other/skills/temper/SKILL.md";
    let old = skill::bound_text("8.0.0", skill::BINDING);
    let mut disk = existing(WRITTEN, &old);
    disk.seed_directory(b"/scratch/.claude");
    disk.startup_link = Some((GIVEN, REAL));
    let mut frame = bound_frame(disk, false);
    frame.drain();
    assert_eq!(frame.exit(), Some(Exit::Code(0)));
    assert_eq!(frame.stdout(), [CLAUDE_PATH, b"\n"].concat());
    assert_eq!(tree(&frame).published, [WRITTEN]);
    assert_eq!(tree(&frame).tree.get(WRITTEN).map(Vec::as_slice), Some(skill::current_bound().as_ref()));
}

#[test]
fn neither_installer_follows_a_linked_leaf() {
    const LINE: &str = "/scratch/.claude/skills/temper/SKILL.md could not be written: TooManyLinks";
    let vars = environment(&[HOME]);
    let linked = || {
        let mut disk = scratch();
        disk.seed_directory(b"/scratch/.claude/skills/temper");
        disk.skill_link = Some(CLAUDE_PATH);
        disk
    };
    refused(CLAUDE, &vars, linked(), LINE);
    let Err((status, why)) = skill::bound(b"claude", &vars, linked(), true) else {
        panic!("explicit replacement must not follow the leaf");
    };
    assert_eq!((status, why.as_str()), (1, LINE));
}

fn with_installers(path_contents: Option<&[u8]>) -> impl Iterator<Item = Frame> {
    [false, true].into_iter().map(move |bound| {
        let disk = path_contents.map_or_else(scratch, |bytes| existing(CLAUDE_PATH, bytes));
        if bound {
            bound_frame(disk, true)
        } else {
            skill::frame(CLAUDE, &environment(&[HOME]), disk).expect("standalone preflight succeeded")
        }
    })
}

fn failed_install(frame: &Frame, line: &[u8]) {
    assert_eq!(frame.exit(), Some(Exit::Code(1)));
    assert_eq!(frame.stderr(), line);
    assert_eq!(frame.stdout(), b"");
}

#[test]
fn both_installers_refuse_a_busy_destination() {
    for mut frame in with_installers(Some(OLD)) {
        frame.busy = true;
        frame.drain();
        failed_install(&frame, b"temper ctl: /scratch/.claude/skills/temper/SKILL.md could not be written: Busy\n");
        assert_eq!(tree(&frame).published, [] as [Vec<u8>; 0]);
    }
}

#[test]
fn both_installers_recheck_absence_or_contents_after_sync() {
    for previous in [None, Some(OLD)] {
        for mut frame in with_installers(previous) {
            frame.hold_stores = Some(());
            frame.drain();
            frame.charter.as_mut().expect("shared fake destination").seed_file(CLAUDE_PATH, EDIT);
            frame.hold_stores = None;
            frame.drain();
            failed_install(&frame, b"temper ctl: /scratch/.claude/skills/temper/SKILL.md changed after skill preflight; check it before retrying\n");
            assert_eq!(tree(&frame).tree.get(CLAUDE_PATH).map(Vec::as_slice), Some(EDIT));
            assert_eq!(tree(&frame).published, [] as [Vec<u8>; 0]);
        }
    }
}

#[test]
fn a_failed_rename_preserves_the_complete_previous_skill() {
    let mut disk = existing(CLAUDE_PATH, OLD);
    disk.fail_skill_rename = true;
    let mut frame = bound_frame(disk, true);
    frame.drain();
    failed_install(&frame, b"temper ctl: /scratch/.claude/skills/temper/SKILL.md could not be written: Permission\n");
    assert_eq!(tree(&frame).tree.get(CLAUDE_PATH).map(Vec::as_slice), Some(OLD));
    assert_eq!(tree(&frame).published, [] as [Vec<u8>; 0]);
}

#[test]
fn a_sync_failure_after_rename_reports_uncertain_durability() {
    let mut disk = existing(CLAUDE_PATH, OLD);
    disk.fail_skill_directory_sync = true;
    let mut frame = bound_frame(disk, true);
    frame.drain();
    failed_install(&frame, b"temper ctl: /scratch/.claude/skills/temper/SKILL.md could not be written: Permission (renamed; durability is unknown)\n");
    assert_eq!(tree(&frame).tree.get(CLAUDE_PATH).map(Vec::as_slice), Some(skill::current_bound().as_ref()));
}

#[test]
fn program_folders_follow_the_values_each_program_uses() {
    let home = Some(b"/h".as_slice());
    let config = Some(b"/c".as_slice());
    let empty = Some(b"".as_slice());
    for (program, config, home, expected) in [
        (b"claude".as_slice(), config, home, b"/c/skills".as_slice()),
        (b"claude", config, None, b"/c/skills"),
        (b"claude", None, home, b"/h/.claude/skills"),
        (b"claude", empty, home, b"/h/.claude/skills"),
        (b"codex", config, home, b"/h/.agents/skills"),
        (b"codex", Some(b"relative"), home, b"/h/.agents/skills"),
        (b"codex", None, home, b"/h/.agents/skills"),
        (b"codex", empty, home, b"/h/.agents/skills"),
    ] {
        assert_eq!(folder(program, config, home).expect("program folder").as_ref(), expected);
    }
}

#[test]
fn program_folders_refuse_unknown_programs_and_unusable_bases() {
    const MISSING_HOME: &[u8] = b"skill: HOME is not set; name the folder with --out DIR";
    for (program, config, home, expected) in [
        (b"claude".as_slice(), None, None, MISSING_HOME),
        (b"claude", Some(b"".as_slice()), Some(b"".as_slice()), MISSING_HOME),
        (b"codex", Some(b"/c"), None, MISSING_HOME),
        (b"codex", None, Some(b""), MISSING_HOME),
        (b"codex", None, Some(b"h"), b"skill: HOME is not an absolute path"),
        (b"claude", None, Some(b"h"), b"skill: HOME is not an absolute path"),
        (b"claude", Some(b"c"), Some(b"/h"), b"skill: CLAUDE_CONFIG_DIR is not an absolute path"),
        (b"cursor", None, None, b"skill: no program cursor; --for takes claude or codex"),
    ] {
        assert_eq!(folder(program, config, home).expect_err("unusable program folder").as_ref(), expected);
    }
}
