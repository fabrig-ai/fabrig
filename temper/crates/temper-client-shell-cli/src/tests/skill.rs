use super::fixtures::{Frame, charter::Case, skill};
use crate::start::skill::folder;
use skein_io::kernel::Exit;
use temper_shell::directories::EnvironmentEntry;

const SCRATCH: &[u8] = b"/scratch";
const OUT: &[&[u8]] = &[b"skill", b"--out", b"out"];
const SKILL_PATH: &[u8] = b"out/temper/SKILL.md";
const CLAUDE: &[&[u8]] = &[b"skill", b"--for", b"claude"];
const CODEX: &[&[u8]] = &[b"skill", b"--for", b"codex"];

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
    assert_eq!(frame.exit(), Some(Exit::Code(0)));
    assert_eq!(frame.stderr(), b"");
    assert_eq!(frame.stdout(), [path, b"\n"].concat());
    let tree = tree(frame);
    assert_eq!(tree.published, [path]);
    assert_eq!(tree.tree.get(path).map(Vec::as_slice), Some(skill::text().as_ref()));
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
    let home = (b"HOME".as_slice(), SCRATCH);
    for (words, vars, path) in [
        (CLAUDE, environment(&[home]), b"/scratch/.claude/skills/temper/SKILL.md".as_slice()),
        (CLAUDE, environment(&[home, (b"CLAUDE_CONFIG_DIR", b"/claude")]), b"/claude/skills/temper/SKILL.md"),
        (CODEX, environment(&[home, (b"CODEX_HOME", b"/ignored")]), b"/scratch/.agents/skills/temper/SKILL.md"),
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
    const OLD: &[u8] = b"old skill\n";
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
fn skill_reports_a_failed_rename_without_publishing() {
    let mut disk = scratch();
    disk.seed_directory(SKILL_PATH);
    let frame = installed(OUT, &[], disk);
    assert_eq!(frame.exit(), Some(Exit::Code(1)));
    assert_eq!(frame.stderr(), b"temper ctl: out/temper/SKILL.md could not be written: IsADirectory\n");
    assert_eq!(frame.stdout(), b"");
    assert_eq!(tree(&frame).published, [] as [Vec<u8>; 0]);
    assert!(tree(&frame).tree.is_empty());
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
