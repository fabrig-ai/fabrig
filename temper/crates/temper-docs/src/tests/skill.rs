//! Skill text checks (temper/docs/design/protocol/documentation.md, 4.1).
use crate::skill::{BoundRefusal, bound_text, is_bound_to, text};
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

const BINDING: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const DIR: &str = "/scratch/Box's ctl/$literal`words`";
const EXAMPLE: &[u8] = b"```sh\nDIR='/scratch/Box'\\''s ctl/$literal`words`'\ntemper ctl \"$DIR\" me </dev/null\n";

fn bound(directory: &str) -> Result<Box<[u8]>, BoundRefusal> {
    bound_text(VERSION, COMMIT, directory, BINDING)
}

#[test]
fn bound_head_quotes_the_path_without_changing_yaml_or_page() {
    let bound = bound(DIR).expect("literal fits the skill");
    let ctl = crate::find(b"ctl").expect("compiled ctl page");
    let head = bound.strip_suffix(ctl.text.as_bytes()).expect("whole page in the bound skill");
    let plain = rendered();
    let end = b"\n---\n";
    let front_len = bytes::find(&plain, end).expect("front matter ends") + end.len();
    assert!(head.starts_with(&plain[..front_len]));
    assert!(bytes::find(head, EXAMPLE).is_some());
    assert!(bytes::find(head, b"Written by temper 9.9.9 (abc123). ").is_some());
    assert!(bytes::find(head, b"If signed out, stop and ask the person to rerun Box setup.").is_some());
}

#[test]
fn bound_head_contains_no_credential_or_replace_instruction() {
    const FIXTURE_BEARER: &[u8] = b"sample-bearer-not-a-real-credential";
    const FIXTURE_LINK: &[u8] = b"http://127.0.0.1:1234/sign-in?secret=sample-link";
    let bound = bound(DIR).expect("literal fits the skill");
    let ctl = crate::find(b"ctl").expect("compiled ctl page");
    let head = bound.strip_suffix(ctl.text.as_bytes()).expect("bound head");
    for forbidden in [FIXTURE_BEARER, FIXTURE_LINK, b"--replace-skill", b"allowed-tools", b"127.0.0.1"] {
        assert_eq!(bytes::find(head, forbidden), None);
    }
}

#[test]
fn bound_skill_refuses_paths_that_cannot_be_written_literally() {
    for path in ["relative", "/box\nsecond line", "/box\rreturn", "/box\0nul", "/box\u{2028}separator"] {
        assert_eq!(bound(path).err(), Some(BoundRefusal::Path), "{path:?}");
    }
}

fn path_with_rendered_size(size: usize) -> String {
    // Fixed fixture: includes an apostrophe so this measures encoded, not raw, path bytes.
    let base = bound(DIR).expect("base fits the skill");
    let mut path = String::from(DIR);
    path.push_str(&"x".repeat(size - base.len()));
    path
}

#[test]
fn bound_skill_fits_at_the_byte_limit() {
    let path = path_with_rendered_size(SKILL_BYTES);
    let rendered = bound(&path).expect("byte bound is inclusive");
    assert_eq!(rendered.len(), SKILL_BYTES);
    assert!(is_bound_to(&rendered, BINDING));
}

#[test]
fn bound_skill_refuses_a_byte_past_the_limit() {
    const ONE_BYTE_PAST: usize = SKILL_BYTES + 1;
    let path = path_with_rendered_size(ONE_BYTE_PAST);
    assert_eq!(bound(&path).err(), Some(BoundRefusal::Size));
}

#[test]
fn bound_digest_detects_edits_on_both_sides_of_marker() {
    for needle in [b"name: temper".as_slice(), b"Written by temper", b"A request is kept"] {
        let mut edited = bound(DIR).expect("literal fits the skill");
        let at = bytes::find(&edited, needle).expect("edited span in the skill");
        let byte = edited.get_mut(at).expect("edit is within the skill");
        *byte ^= 1;
        assert!(!is_bound_to(&edited, BINDING));
    }
}
