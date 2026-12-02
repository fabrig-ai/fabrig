//! Project landings, sittings and briefs (temper/docs/design/domain/forge/attention.md, 2, 3).
use alloc::boxed::Box;
use skein_lib::{Duration, Wall};

/// A new sitting past this (temper/docs/design/domain/forge/attention.md, 2).
pub const SITTING: Duration = Duration::from_secs(1800);
pub const BRIEF_POINTS: usize = 4;
pub const BRIEF_POINT_BYTES: usize = 120;
pub const BRIEF_POINT_BOUND: usize = 200;
pub const PURPOSES: usize = 4;
pub const PURPOSE_NAME_BYTES: usize = 80;
pub const PURPOSE_PIECES: usize = 16;
pub const RECENT_MAIN: usize = 512;
pub const RECENT_SPAN: Duration = Duration::from_secs(26 * 3600);

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Purpose {
    pub name: Box<[u8]>,
    pub pieces: Box<[u64]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Brief {
    pub points: Box<[Box<[u8]>]>,
    pub purposes: Box<[Purpose]>,
    pub at: Wall,
    pub landed: u64,
    pub findings: Option<[u8; 32]>,
    pub main: u64,
}
impl Brief {
    pub(crate) fn heap_bytes(&self) -> usize {
        let mut bytes = size_of_val(self.points.as_ref()).saturating_add(size_of_val(self.purposes.as_ref()));
        for point in &self.points {
            bytes = bytes.saturating_add(point.len());
        }
        for purpose in &self.purposes {
            bytes = bytes.saturating_add(purpose.name.len()).saturating_add(size_of_val(purpose.pieces.as_ref()));
        }
        bytes
    }
}
/// A status run in flight (temper/docs/design/domain/forge/attention.md, 3); task none until the root has made it.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct StatusRunning {
    pub task: Option<u64>,
    pub landed: u64,
    pub since: Wall,
    pub findings: Option<[u8; 32]>,
    pub main: u64,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ProjectFacts {
    pub project: u32,
    pub landed: u64,
    pub last_landed: Wall,
    pub main: u64,
    pub last_main: Wall,
    pub recent_main: Box<[Wall]>,
}
/// Each person's brief and run (temper/docs/design/domain/forge/attention.md, 3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct PersonBrief {
    pub party: u64,
    pub project: u32,
    pub brief: Option<Brief>,
    pub running: Option<StatusRunning>,
    pub unpaid: Option<Wall>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Looked {
    pub party: u64,
    pub project: u32,
    pub previous: Option<Wall>,
    pub latest: Wall,
    pub seen: u64,
    pub next_seen: u64,
    pub seen_main: u64,
    pub next_seen_main: u64,
    pub read: Option<Wall>,
    pub read_main: u64,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LookAct {
    Look,
    Read,
    Refresh,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum LookedAnswer {
    Looked,
    TooLarge,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct StatusView {
    pub project: u32,
    pub landed: u64,
    pub last_landed: Option<Wall>,
    pub brief: Option<Brief>,
    pub unpaid: bool,
    pub previous: Option<Wall>,
    pub seen: u64,
    pub queued: u32,
    pub red: bool,
    pub branch: Box<[u8]>,
    pub main: u64,
    pub last_main: Option<Wall>,
    pub seen_main: u64,
    pub read: Option<Wall>,
    pub read_main: u64,
    pub writing: bool,
    pub recent_main: Box<[Wall]>,
}
/// The subject status, beside `changes_subject`.
#[must_use]
pub fn status_subject(project: u32) -> u64 {
    (1 << 62) | (1 << 34) | u64::from(project)
}
/// The first paragraph and remaining words of a status report (temper/docs/design/domain/forge/attention.md, 3).
#[must_use]
pub fn status_paragraphs(words: &[u8]) -> (&[u8], &[u8]) {
    let mut from = 0;
    for (at, byte) in words.iter().enumerate() {
        if *byte != b'\n' {
            continue;
        }
        let after = at.checked_add(1).expect("bounded paragraph cursor");
        if words.get(from..at).expect("report line").trim_ascii().is_empty() {
            return (
                words.get(..from).expect("first paragraph").trim_ascii(),
                words.get(after..).expect("remaining paragraphs").trim_ascii(),
            );
        }
        from = after;
    }
    (words.trim_ascii(), b"")
}
