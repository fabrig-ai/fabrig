//! The retired family 41 row and its key validation (temper/docs/design/protocol/store.md, 2).
use alloc::boxed::Box;
use skein_forge::api::{self, Commit};
use skein_lib::Wall;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct LandedDraft {
    pub repository: api::Repository,
    pub path: Box<[u8]>,
    pub project: u32,
    pub branch: Box<[u8]>,
    pub commit: Commit,
    pub title: Box<[u8]>,
    pub writer: u64,
    pub at: Wall,
    pub chat: Option<u64>,
    pub goal: Option<u64>,
    pub ready: bool,
}

#[must_use]
#[expect(clippy::disallowed_methods, reason = "the store key requires a UTF-8 path")]
pub fn draft_path(path: &[u8]) -> bool {
    if path.is_empty() || path.len() > 1024 || !path.ends_with(b".md") || core::str::from_utf8(path).is_err() {
        return false;
    }
    let mut start = 0;
    for (index, byte) in path.iter().enumerate() {
        if *byte == b'/' {
            if !segment(path.get(start..index).expect("path segment")) {
                return false;
            }
            start = index.saturating_add(1);
        }
    }
    segment(path.get(start..).expect("last segment"))
}
fn segment(bytes: &[u8]) -> bool {
    !bytes.is_empty() && bytes != b"." && bytes != b".."
}
