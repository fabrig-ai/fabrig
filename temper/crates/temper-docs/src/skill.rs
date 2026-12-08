//! The external agent's skill (temper/docs/design/protocol/documentation.md, 4.1).
use alloc::boxed::Box;
use skein_lib::{Overflow, Writer, bytes, sha256::Sha256};

/// Whole-file bound for either generated skill.
pub const MAX_BYTES: usize = 12_288;
const MAX_LINES: u32 = 500;
const MARK: &[u8] = b"<!-- temper-box-binding-v1: ";
const HEX_LEN: usize = 64;
const HOLE: &[u8; HEX_LEN] = &[b'0'; HEX_LEN];
const MARK_END: &[u8] = b" -->\n";
const FRONT: &[u8] = b"---\nname: temper\ndescription: Work in a temper deployment for the person through temper ctl. Use this skill to read what the deployment holds, ask, answer, decide, and wait there.\n---\n";
const HEAD: &[u8] = b"Run the same `temper ctl skill` command after an upgrade to write this file again.\n\n\
DIR is the person's private directory for this deployment. The person names it and\n\
signs it in. Never choose, create or sign in a DIR yourself. Keep credentials in\n\
files. Never print or copy DIR's token, a sign-in link or a service credential file,\n\
or pass any of them as an argument. The engine's address must be on loopback where\n\
ctl runs.\n\n\
```sh\n\
temper ctl DIR me\n\
temper ctl help\n\
```\n\n\
Read `temper ctl help GROUP [VERB]` for a group's tools or a tool's arguments,\n\
and `temper help NAME` or `temper help --search WORDS` for the other pages.\n\n";

/// The skill for this release, including the compiled ctl page without changes.
#[must_use]
pub fn text(version: &str, commit: &str) -> Box<[u8]> {
    let page = crate::find(b"ctl").expect("compiled ctl page");
    let mut measured = Writer::measure(MAX_BYTES);
    write(version, commit, page.text, &mut measured).expect("release and ctl page fit the skill");
    let mut exact = Writer::new(measured.written());
    write(version, commit, page.text, &mut exact).expect("skill fits its measured length");
    exact.finish()
}

fn write(version: &str, commit: &str, page: &str, out: &mut Writer) -> Result<(), Overflow> {
    out.put(FRONT)?;
    stamp(version, commit, out)?;
    out.put(HEAD)?;
    out.put(page.as_bytes())
}

fn stamp(version: &str, commit: &str, out: &mut Writer) -> Result<(), Overflow> {
    out.put(b"Written by temper ")?;
    out.put(version.as_bytes())?;
    out.put(b" (")?;
    out.put(commit.as_bytes())?;
    out.put(b"). ")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoundRefusal {
    Path,
    Key,
    Size,
}

/// The release's skill for one absolute Box-bound ctl directory.
pub fn bound_text(version: &str, commit: &str, directory: &str, key: &str) -> Result<Box<[u8]>, BoundRefusal> {
    if !directory.starts_with('/') {
        return Err(BoundRefusal::Path);
    }
    if directory.len() > MAX_BYTES {
        return Err(BoundRefusal::Size);
    }
    for c in directory.chars() {
        if c.is_control() || c == '\u{2028}' || c == '\u{2029}' {
            return Err(BoundRefusal::Path);
        }
    }
    if !valid_key(key.as_bytes()) {
        return Err(BoundRefusal::Key);
    }
    let page = crate::find(b"ctl").expect("compiled ctl page");
    let mut measured = Writer::measure(MAX_BYTES);
    if write_bound(version, commit, directory, key, page.text, &mut measured).is_err() {
        return Err(BoundRefusal::Size);
    }
    let mut exact = Writer::new(measured.written());
    write_bound(version, commit, directory, key, page.text, &mut exact).expect("bound skill fits its measured length");
    let mut text = exact.finish();
    if !within_lines(&text) {
        return Err(BoundRefusal::Size);
    }
    let field_offset = FRONT.len().saturating_add(MARK.len()).saturating_add(HEX_LEN).saturating_add(1);
    let (before, tail) = text.split_at_mut_checked(field_offset).expect("digest follows the binding key");
    let (field, after) = tail.split_at_mut_checked(HEX_LEN).expect("bound renderer left room for the digest");
    let encoded = digest_field(before, after);
    for (byte, digit) in field.iter_mut().zip(encoded) {
        *byte = digit;
    }
    Ok(text)
}

fn write_bound(
    version: &str,
    commit: &str,
    directory: &str,
    key: &str,
    page: &str,
    out: &mut Writer,
) -> Result<(), Overflow> {
    out.put(FRONT)?;
    out.put(MARK)?;
    out.put(key.as_bytes())?;
    out.put(b" ")?;
    out.put(HOLE)?;
    out.put(MARK_END)?;
    out.put(b"\n")?;
    stamp(version, commit, out)?;
    out.put(
        b"The person can rerun `temper box connect` after an upgrade to write this file again.\n\n\
Use this Box's ctl directory. Never choose, create or sign in a DIR yourself.\n\
If signed out, stop and ask the person to rerun Box setup. Never print or copy\n\
credentials or pass them as arguments.\n\n\
```sh\nDIR='",
    )?;
    // Quote every apostrophe by ending the literal, escaping it, then resuming the literal.
    for byte in directory.as_bytes() {
        if *byte == b'\'' {
            out.put(b"'\\''")?;
        } else {
            out.put(core::slice::from_ref(byte))?;
        }
    }
    out.put(
        b"'\ntemper ctl \"$DIR\" me </dev/null\ntemper ctl help\n```\n\n\
Where the page below writes `DIR`, use `\"$DIR\"`. Read `temper ctl help GROUP\n\
[VERB]` for a group's tools or a tool's arguments, and `temper help NAME` or\n\
`temper help --search WORDS` for the other pages.\n\n",
    )?;
    out.put(page.as_bytes())
}

/// Whether a skill still has the complete generated bytes for this binding,
/// independent of which release wrote it. The digest detects edits, not authorship.
#[must_use]
pub fn is_bound_to(text: &[u8], key: &str) -> bool {
    if text.len() > MAX_BYTES || !within_lines(text) || !bytes::is_utf8(text) || !valid_key(key.as_bytes()) {
        return false;
    }
    let Some(offset) = marker_field(text, key.as_bytes()) else { return false };
    let Some((before, tail)) = text.split_at_checked(offset) else { return false };
    let Some((field, after)) = tail.split_at_checked(HEX_LEN) else { return false };
    after.starts_with(MARK_END) && field == digest_field(before, after)
}

fn marker_field(text: &[u8], key: &[u8]) -> Option<usize> {
    let front = text.strip_prefix(b"---\n")?;
    let end = b"\n---\n";
    let yaml = bytes::find(front, end)?;
    let marker_start = text.len().saturating_sub(front.len()).saturating_add(yaml).saturating_add(end.len());
    let tail = text.get(marker_start..)?.strip_prefix(MARK)?.strip_prefix(key)?.strip_prefix(b" ")?;
    text.len().checked_sub(tail.len())
}

fn valid_key(key: &[u8]) -> bool {
    if key.len() != HEX_LEN {
        return false;
    }
    for byte in key {
        if !byte.is_ascii_digit() && !(b'a'..=b'f').contains(byte) {
            return false;
        }
    }
    true
}

fn within_lines(text: &[u8]) -> bool {
    let newlines = bytes::count(text, b"\n", MAX_LINES);
    newlines.saturating_add(u32::from(!text.ends_with(b"\n"))) < MAX_LINES
}

fn digest_field(before: &[u8], after: &[u8]) -> [u8; HEX_LEN] {
    let mut digest = Sha256::new();
    digest.update(before);
    digest.update(after);
    let mut hex = [0; HEX_LEN];
    for (byte, pair) in digest.finish().into_iter().zip(hex.as_chunks_mut::<2>().0) {
        let [high, low] = pair;
        *high = bytes::hex_digit(byte >> 4);
        *low = bytes::hex_digit(byte & 0x0f);
    }
    hex
}
