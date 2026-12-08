//! The standalone handed-file address shared by reader startup and serving (temper/docs/design/client/web/addresses.md, 1).

use alloc::boxed::Box;
use skein_lib::{Decimal, bytes};

const CHAT: &[u8] = b"/chats/";
const FILES: &[u8] = b"/files/";
const PREVIEW: &[u8] = b"/preview";
const DECIMAL_BYTES: usize = 20;
const PATH_BYTES: usize = CHAT.len() + DECIMAL_BYTES + FILES.len() + DECIMAL_BYTES + PREVIEW.len() + 1; // optional trailing slash

/// The standalone reader path for one numbered handed file.
#[must_use]
pub fn print_handed_preview(task: u64, number: u64) -> Box<[u8]> {
    bytes::concat(&[CHAT, Decimal::of(task).as_bytes(), FILES, Decimal::of(number).as_bytes(), PREVIEW])
}

/// The chat and file numbers named by a standalone reader path, not an ordinary navigation address.
#[must_use]
pub fn parse_handed_preview(path: &[u8]) -> Option<(u64, u64)> {
    // Look no farther than the first possible query separator after the longest path.
    let prefix = path.get(..=PATH_BYTES).unwrap_or(path);
    let end = bytes::find(prefix, b"?").unwrap_or(path.len());
    if end > PATH_BYTES {
        return None;
    }
    let path = path.get(..end)?;
    let path = path.strip_suffix(b"/").unwrap_or(path);
    let path = path.strip_prefix(CHAT)?.strip_suffix(PREVIEW)?;
    let split = bytes::find(path, FILES)?;
    let task = decimal(path.get(..split)?)?;
    let number = decimal(path.get(split..)?.strip_prefix(FILES)?)?;
    Some((task, number))
}

fn decimal(digits: &[u8]) -> Option<u64> {
    if digits.len() > DECIMAL_BYTES || (digits.len() > 1 && digits.starts_with(b"0")) {
        return None;
    }
    bytes::decimal(digits)
}
