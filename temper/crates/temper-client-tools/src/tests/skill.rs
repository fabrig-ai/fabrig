use crate::skill::{folder, text};
use alloc::boxed::Box;
use skein_lib::bytes;

const VERSION: &str = "9.9.9";
const COMMIT: &str = "abc123";
const DESCRIPTION_BYTES: usize = 512; // temper/docs/design/protocol/documentation.md, 4.1
const SKILL_BYTES: usize = 12_288;
const SKILL_LINE_LIMIT: u32 = 500;

fn rendered() -> Box<[u8]> {
    text(VERSION, COMMIT)
}

#[test]
fn skill_has_only_name_and_plain_yaml_description() {
    let rendered = rendered();
    let rest = rendered.strip_prefix(b"---\nname: temper\ndescription: ").expect("opening and exact field names");
    let end = bytes::find(rest, b"\n").expect("description line end");
    let (description, tail) = rest.split_at_checked(end).expect("description line");
    assert!(tail.starts_with(b"\n---\n"));
    assert!((1..=DESCRIPTION_BYTES).contains(&description.len()));
    for byte in description {
        assert!((b' '..=b'~').contains(byte));
    }
    assert_eq!(bytes::find(description, b": "), None);
    assert_eq!(bytes::find(description, b" #"), None);
    let first = description.first().expect("nonempty description");
    assert!(!b" -?:,[]{}#&*!|>'\"%@`".contains(first));
}

#[test]
fn skill_fits_the_agent_skills_context_bound() {
    let rendered = rendered();
    assert!(rendered.len() <= SKILL_BYTES);
    let lines = bytes::count(&rendered, b"\n", SKILL_LINE_LIMIT).saturating_add(u32::from(!rendered.ends_with(b"\n")));
    assert!(lines < SKILL_LINE_LIMIT);
    assert!(bytes::is_utf8(&rendered));
}

#[test]
fn skill_names_its_release_then_includes_the_whole_ctl_page() {
    let rendered = rendered();
    let ctl = temper_docs::find(b"ctl").expect("compiled ctl page");
    let opening = rendered.strip_suffix(ctl.text.as_bytes()).expect("the ctl page is the entire suffix");
    let close = b"\n---\n";
    let end = bytes::find(opening, close).expect("close of front matter");
    let head = opening.get(end.saturating_add(close.len())..).expect("skill head");
    assert!(head.starts_with(b"Written by temper 9.9.9 (abc123). "));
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
