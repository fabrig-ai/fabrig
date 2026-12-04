//! A plain workspace directory and its independently saved contents (temper/docs/design/domain/documents/README.md, 3–4).
use alloc::boxed::Box;
use skein_lib::{Buffer, List, Writer, diff};

use crate::{Landing, git, goal_plan};

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Item {
    pub name: Box<[u8]>,
    pub remote: Box<[u8]>,
    pub git: Option<Box<[u8]>>,
    pub identity: u32,
    pub account: Option<u64>,
    pub reference: Box<[u8]>,
    pub destination: Option<Box<[u8]>>,
    pub start: Option<git::Commit>,
    pub writable: bool,
    pub task: u64,
    pub run: u64,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct File {
    pub name: Box<[u8]>,
    pub bytes: Box<[u8]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Place {
    pub workspace: skein_lib::Token,
    pub store: skein_lib::Token,
    pub name: Box<[u8]>,
    pub git: Option<Box<[u8]>>,
}

/// The document store is bare; `Scan` and the output of `Prepare` are the only
/// operations that touch the workspace directory.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Operation {
    Prepare {
        start: git::Commit,
        remote: Box<[u8]>,
        reference: Box<[u8]>,
        identity: u32,
        account: Option<u64>,
    },
    Empty,
    Scan,
    Commit {
        parent: Option<git::Commit>,
        files: Box<[File]>,
        title: Box<[u8]>,
        identity: u32,
    },
    Push {
        reference: Box<[u8]>,
        remote: Box<[u8]>,
        commit: git::Commit,
        expected: Option<git::Commit>,
        identity: u32,
        account: Option<u64>,
    },
    Tip {
        reference: Box<[u8]>,
        remote: Box<[u8]>,
        identity: u32,
        account: Option<u64>,
    },
}

impl Operation {
    #[must_use]
    pub const fn identity(&self) -> Option<u32> {
        match self {
            Self::Prepare { identity, .. }
            | Self::Commit { identity, .. }
            | Self::Push { identity, .. }
            | Self::Tip { identity, .. } => Some(*identity),
            Self::Empty | Self::Scan => None,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Invalid {
    pub name: Box<[u8]>,
    pub why: goal_plan::Why,
}

impl Invalid {
    #[must_use]
    pub fn words(&self) -> Box<[u8]> {
        let parts: &[&[u8]] = &[
            b"a work's documents hold regular Markdown files at their top level, within bounds: ",
            &self.name,
            b": ",
            self.why.words(),
        ];
        let mut size = 0_usize;
        for part in parts {
            size = size.checked_add(part.len()).expect("bounded name and fixed words");
        }
        let mut text = Writer::new(size);
        for part in parts {
            text.put(part).expect("measured refusal");
        }
        text.finish()
    }
}

#[derive(PartialEq, Eq, Debug)]
pub enum Saved {
    Landing(Box<Landing>),
    Invalid(Invalid),
    Untold { words: Box<[u8]> },
}

#[derive(PartialEq, Eq, Debug)]
pub struct Change {
    pub files: Box<[Edited]>,
    pub patch: Box<[u8]>,
    pub cut: u64,
}

#[derive(PartialEq, Eq, Debug)]
pub struct Edited {
    pub name: Box<[u8]>,
    pub edit: Edit,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edit {
    Added,
    Changed,
    Removed,
}

/// Both snapshots are flat, bounded, and sorted in byte order.
pub(crate) fn compare(mut before: &[File], mut after: &[File]) -> Change {
    let mut files = List::with_capacity(goal_plan::FILES.checked_mul(2).expect("bounds on both sides"));
    let mut patch = Buffer::with_capacity(16_384);
    let mut cut = 0_u64;
    for _ in 0..files.capacity() {
        let (name, old, new, edit) = match (before.first(), after.first()) {
            (None, None) => break,
            (Some(old), Some(new)) if old.name == new.name => {
                before = before.get(1..).expect("first entry present");
                after = after.get(1..).expect("first entry present");
                if old.bytes == new.bytes {
                    continue;
                }
                (&old.name, Some(old.bytes.as_ref()), Some(new.bytes.as_ref()), Edit::Changed)
            }
            (Some(old), Some(new)) if old.name > new.name => {
                after = after.get(1..).expect("first entry present");
                (&new.name, None, Some(new.bytes.as_ref()), Edit::Added)
            }
            (Some(old), _) => {
                before = before.get(1..).expect("first entry present");
                (&old.name, Some(old.bytes.as_ref()), None, Edit::Removed)
            }
            (None, Some(new)) => {
                after = after.get(1..).expect("first entry present");
                (&new.name, None, Some(new.bytes.as_ref()), Edit::Added)
            }
        };
        files.push(Edited { name: name.clone(), edit }).expect("room for both snapshots");
        if cut == 0 {
            cut = diff::unified(name, old, new, &mut patch);
        } else {
            // Once cut, no later file may fill the slack left by a whole line.
            cut = cut.saturating_add(diff::unified(name, old, new, &mut Buffer::with_capacity(0)));
        }
    }
    Change { files: files.into_boxed(), patch: patch.to_boxed(), cut }
}

#[must_use]
pub fn valid_reference(reference: &[u8]) -> bool {
    let Some(name) = reference.strip_prefix(b"refs/temper/") else { return false };
    !name.is_empty()
        && !reference.ends_with(b".")
        && skein_lib::bytes::find(reference, b"..").is_none()
        && skein_lib::bytes::find(reference, b"@{").is_none()
        && valid_components(name)
}

pub(crate) fn valid_components(name: &[u8]) -> bool {
    let mut start = 0_usize;
    for (index, byte) in name.iter().enumerate() {
        if *byte == b'/' {
            if !valid_component(name.get(start..index).expect("reference component")) {
                return false;
            }
            start = index.checked_add(1).expect("reference length");
        }
    }
    valid_component(name.get(start..).expect("last reference component"))
}

fn valid_component(part: &[u8]) -> bool {
    if part.is_empty() || part.starts_with(b".") || part.ends_with(b".lock") {
        return false;
    }
    for byte in part {
        if *byte <= b' ' || *byte == 127 || b"~^:?*[\\".contains(byte) {
            return false;
        }
    }
    true
}
