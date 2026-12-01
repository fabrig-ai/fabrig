//! Tier run task specification and result words (temper/docs/design/domain/after-landing-storage.md, 1).
use alloc::boxed::Box;
use skein_lib::List;
use temper_engine_domain_forge as forge;

/// Merge observed tier execution words into the task specification without repeating a run.
#[must_use]
pub fn projected_words(current: &[u8], projection: &[u8]) -> Option<Box<[u8]>> {
    let bound = u32::try_from(current.len().checked_add(projection.len())?.checked_add(1)?).ok()?;
    let mut combined = List::with_capacity(bound);
    for byte in current {
        combined.push(*byte).expect("measured words");
    }
    if combined.as_slice().last() != Some(&b'\n') {
        combined.push(b'\n').expect("separator");
    }
    for byte in projection {
        combined.push(*byte).expect("measured projection");
    }
    let combined = combined.as_slice();
    let mut words = List::with_capacity(bound);
    let mut from = 0;
    for at in 0..combined.len() {
        if combined.get(at) != Some(&b'\n') {
            continue;
        }
        let line = combined.get(from..=at).expect("bounded projection line");
        from = at.checked_add(1).expect("bounded line cursor");
        if has_run(combined, line) {
            continue;
        }
        if skein_lib::bytes::find(words.as_slice(), line).is_none() {
            for byte in line {
                words.push(*byte).expect("measured projection");
            }
        }
    }
    Some(words.into_boxed())
}

fn has_run(words: &[u8], line: &[u8]) -> bool {
    let stem = line.get(..line.len().checked_sub(1).expect("nonempty line")).expect("line without newline");
    let suffix = b", forge run ";
    for earlier in words.windows(stem.len().checked_add(suffix.len()).expect("bounded line")) {
        if earlier.starts_with(stem) && earlier.ends_with(suffix) {
            return true;
        }
    }
    false
}

/// Fit whole verdict lines and retain the counts of findings waiting or dropped.
#[must_use]
pub fn report_words(words: &[u8], bound: u32) -> Box<[u8]> {
    let mut offset = 0_usize;
    while let Some(rest) = words.get(offset..) {
        let length = skein_lib::bytes::find(rest, b"\n").unwrap_or(rest.len());
        let line = rest.get(..length).expect("report line");
        if line.ends_with(b" red filings wait for room in the project's findings.")
            || line.ends_with(b" red filings were dropped for want of room.")
        {
            let end = offset.saturating_sub(1);
            let tail = words.get(end..).expect("report tail");
            let reserve = u32::try_from(tail.len()).expect("bounded filing counts");
            let head = forge::tier_report_words(words.get(..end).expect("report head"), bound.saturating_sub(reserve));
            let mut result = List::uncapped();
            for part in [head.as_ref(), tail] {
                for byte in part {
                    result.push(*byte).expect("report words");
                }
            }
            return result.into_boxed();
        }
        if length == rest.len() {
            break;
        }
        offset = offset.saturating_add(length).saturating_add(1);
    }
    forge::tier_report_words(words, bound)
}
