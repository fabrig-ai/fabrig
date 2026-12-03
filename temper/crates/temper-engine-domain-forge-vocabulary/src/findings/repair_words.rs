//! Repair goals keep the act whole and omit only whole findings (domain/red-repairs.md, 4.4).
use super::{Finding, FindingWrite};
use alloc::boxed::Box;
use skein_lib::{Decimal, List, Set, bytes};

const TITLE_CHARACTERS: usize = 60;

/// The title and remaining words, if the admitted UTF-8 opens with a title and an empty line.
#[must_use]
pub fn repair_title(words: &[u8]) -> Option<(&[u8], &[u8])> {
    let end = bytes::find(words, b"\n")?;
    let line = words.get(..end)?;
    let title = line.strip_suffix(b"\r").unwrap_or(line);
    if title.is_empty() || characters_in(title) > TITLE_CHARACTERS {
        return None;
    }
    let rest = words.get(end.saturating_add(1)..)?;
    let body = rest.strip_prefix(b"\n").or(rest.strip_prefix(b"\r\n"))?;
    Some((title, body))
}

pub fn repair_words(
    repository: &[u8],
    findings: &[FindingWrite],
    words: &[u8],
    attempts: u8,
    limit: u32,
) -> Option<Box<[u8]>> {
    let mut tiers = List::with_capacity(16);
    let mut ids = Set::with_capacity(16_u32.saturating_mul(super::FindingSignature::IDS));
    let mut many = false;
    for write in findings {
        let signature = write.row.signature.as_ref().expect("landed red signature");
        if !tiers.as_slice().contains(&signature.source) {
            tiers.push(signature.source.clone()).expect("sixteen tiers");
        }
        many |= signature.many;
        for id in &signature.ids {
            ids.insert(id.clone()).expect("distinct test ids");
        }
    }
    let mut tier = List::uncapped();
    for (index, name) in tiers.as_slice().iter().enumerate() {
        if index != 0 {
            append(&mut tier, b", ");
        }
        append(&mut tier, name);
    }
    let tier = tier.into_boxed();
    let mut out = List::uncapped();
    let body = match repair_title(words) {
        Some((title, body)) => {
            append(&mut out, title);
            body
        }
        None => {
            fallback_title(&mut out, &tier, ids.len(), many);
            words
        }
    };
    append(&mut out, b"\n\n");
    if !body.is_empty() {
        append(&mut out, body);
        append(&mut out, b"\n\n");
    }
    for part in [
        b"Repository: ".as_slice(),
        repository,
        b". Tier: ",
        &tier,
        b".\nName each finding a change repairs in its pull request's body, by its line:\n",
    ] {
        append(&mut out, part);
    }
    for write in findings {
        append(&mut out, b"Fixes-finding: ");
        append(&mut out, Decimal::of(u64::from(write.row.number)).as_bytes());
        append(&mut out, b"\n");
    }
    let mut sections = List::with_capacity(16);
    let mut length = out.as_slice().len();
    for write in findings {
        let section = finding(&write.row, attempts);
        length = length.saturating_add(section.len());
        sections.push(section).expect("sixteen findings");
    }
    let mut kept = findings.len();
    let mut suffix: Box<[u8]> = Box::new([]);
    if length > skein_lib::usize_of(limit) {
        for index in (0..findings.len()).rev() {
            let section = sections.as_slice().get(index).expect("one section per finding");
            length = length.saturating_sub(section.len());
            kept = index;
            suffix = omitted(findings.get(index..).expect("omitted suffix"));
            if length.saturating_add(suffix.len()) <= skein_lib::usize_of(limit) {
                break;
            }
        }
    }
    if length.saturating_add(suffix.len()) > skein_lib::usize_of(limit) {
        return None;
    }
    for section in sections.as_slice().get(..kept).expect("kept prefix") {
        append(&mut out, section);
    }
    append(&mut out, &suffix);
    Some(out.into_boxed())
}
fn fallback_title(out: &mut List<u8>, tier: &[u8], ids: u32, many: bool) {
    append(out, b"Repair ");
    if many {
        append(out, b"many tests");
    } else {
        append(out, Decimal::of(u64::from(ids)).as_bytes());
        append(out, if ids == 1 { b" test" } else { b" tests" });
    }
    append(out, b" failing in ");
    let room = TITLE_CHARACTERS.saturating_sub(out.as_slice().len());
    if characters_in(tier) <= room {
        append(out, tier);
    } else {
        let mut kept = 0_usize;
        for &byte in tier {
            if byte & 0xc0 != 0x80 {
                if kept == room.saturating_sub(1) {
                    break;
                }
                kept = kept.saturating_add(1);
            }
            out.push(byte).expect("bounded tier title");
        }
        append(out, "…".as_bytes());
    }
}

fn characters_in(utf8: &[u8]) -> usize {
    let mut count = 0_usize;
    for &byte in utf8 {
        if byte & 0xc0 != 0x80 {
            count = count.saturating_add(1);
        }
    }
    count
}

fn finding(row: &Finding, attempts: u8) -> Box<[u8]> {
    let mut out = List::uncapped();
    append(&mut out, b"\nFinding ");
    address(&mut out, row);
    for part in [b": ".as_slice(), &row.title, b"\nAttempt "] {
        append(&mut out, part);
    }
    let attempt = match &row.repair {
        Some(repair) => repair.attempts.saturating_add(1),
        None => 1,
    };
    append(&mut out, Decimal::of(u64::from(attempt)).as_bytes());
    append(&mut out, b" of ");
    append(&mut out, Decimal::of(u64::from(attempts)).as_bytes());
    append(&mut out, b".\n");
    if let Some(repair) = &row.repair {
        append(&mut out, b"Still failing after goal ");
        append(&mut out, Decimal::of(repair.goal).as_bytes());
        append(&mut out, b": ");
        append(&mut out, Decimal::of(skein_lib::len_u64(repair.failing.len())).as_bytes());
        append(&mut out, b" of its tests.\n");
        for id in &repair.failing {
            append(&mut out, id);
            append(&mut out, b"\n");
        }
    }
    append(&mut out, &row.body);
    append(&mut out, b"\n");
    out.into_boxed()
}
fn omitted(findings: &[FindingWrite]) -> Box<[u8]> {
    let mut out = List::uncapped();
    append(&mut out, b"\nand more: ");
    for (index, write) in findings.iter().enumerate() {
        if index != 0 {
            append(&mut out, b", ");
        }
        append(&mut out, b"finding ");
        address(&mut out, &write.row);
    }
    out.into_boxed()
}
fn address(out: &mut List<u8>, row: &Finding) {
    append(out, Decimal::of(u64::from(row.project)).as_bytes());
    append(out, b"/");
    append(out, Decimal::of(u64::from(row.number)).as_bytes());
}
fn append(out: &mut List<u8>, words: &[u8]) {
    for &byte in words {
        out.push(byte).expect("repair goal words");
    }
}
