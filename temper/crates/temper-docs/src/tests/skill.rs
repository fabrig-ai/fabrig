//! Skill text checks (temper/docs/design/protocol/documentation.md, 4.1).
use crate::skill::text;
use alloc::boxed::Box;
use skein_lib::bytes;

const VERSION: &str = "9.9.9";
const COMMIT: &str = "abc123";
const DESCRIPTION_BYTES: usize = 512;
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
    let ctl = crate::find(b"ctl").expect("compiled ctl page");
    let opening = rendered.strip_suffix(ctl.text.as_bytes()).expect("the ctl page is the entire suffix");
    let close = b"\n---\n";
    let end = bytes::find(opening, close).expect("close of front matter");
    let head = opening.get(end.saturating_add(close.len())..).expect("skill head");
    assert!(head.starts_with(b"Written by temper 9.9.9 (abc123). "));
}
