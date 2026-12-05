//! The files of a gallery way (temper/docs/design/client/ctl/ways.md, 3;
//! temper/docs/design/domain/agent/tools-ways.md, 4).
use alloc::boxed::Box;
use skein_lib::{List, bytes};

use crate::{GalleryEntry, GalleryFile, GalleryKind, Name, charter_names, gallery, read_way};

/// What `way copy NAME` writes except `ways.toml`.
#[derive(Debug)]
pub struct WayCopy {
    /// The gallery's entry: the way's file, then its own charter files.
    pub entry: &'static GalleryEntry,
    /// The charters its recipes name that the entry doesn't supply, in
    /// `charter_names` order. These come from the deployment.
    pub charters: Box<[Name]>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum NoWayCopy {
    /// The gallery holds no entry of that name.
    Unknown,
    /// An entry that is no way.
    NotAWay { kind: GalleryKind },
    /// A held way, and what it needs.
    Held { needs: &'static [u8] },
}

impl NoWayCopy {
    /// `way copy`'s words, without a caller's prefix. `help` names the page
    /// that shows the gallery entry's files.
    #[must_use]
    pub fn words(&self, name: &[u8], help: &[u8]) -> Box<[u8]> {
        match self {
            Self::Unknown => unknown_words(name),
            Self::NotAWay { kind } => {
                bytes::concat(&[name, b" is ", kind.words(), b", not a way; ", help, b" shows its files"])
            }
            Self::Held { needs } => bytes::concat(&[b"way ", name, b" isn't in this build: it needs ", needs]),
        }
    }
}

/// The gallery's way `name` and the charters it names.
/// # Errors
/// The name is unknown, the entry is not a way, or the way is held.
pub fn way_copy(name: &[u8]) -> Result<WayCopy, NoWayCopy> {
    copy_from(gallery(), name)
}

fn copy_from(entries: &'static [GalleryEntry], name: &[u8]) -> Result<WayCopy, NoWayCopy> {
    for entry in entries {
        if entry.name != name {
            continue;
        }
        if entry.kind != GalleryKind::Way {
            return Err(NoWayCopy::NotAWay { kind: entry.kind });
        }
        if let Some(needs) = entry.needs {
            return Err(NoWayCopy::Held { needs });
        }
        let (file, supplied) = entry.files.split_first().expect("the built way's file comes first");
        let way = read_way(name, file.text).expect("the built-in way reads");
        let names = charter_names(&way);
        let mut charters = List::with_capacity(names.len());
        for name in names.into_boxed() {
            if !supplies(supplied, &name) {
                charters.push(name).expect("at most the way's charter names");
            }
        }
        return Ok(WayCopy { entry, charters: charters.into_boxed() });
    }
    Err(NoWayCopy::Unknown)
}

fn supplies(files: &[GalleryFile], name: &[u8]) -> bool {
    for file in files {
        if let Some(leaf) = file.path.strip_prefix(b".temper/charters/")
            && leaf.strip_suffix(b".md") == Some(name)
        {
            return true;
        }
    }
    false
}

fn unknown_words(name: &[u8]) -> Box<[u8]> {
    let mut parts = List::<&[u8]>::uncapped();
    parts.push(b"the gallery has no way named ").expect("bounded refusal parts");
    parts.push(name).expect("bounded refusal parts");
    parts.push(b"; its ways: ").expect("bounded refusal parts");
    let mut first = true;
    for entry in gallery() {
        if entry.kind != GalleryKind::Way || entry.needs.is_some() {
            continue;
        }
        if !first {
            parts.push(b", ").expect("bounded refusal parts");
        }
        parts.push(entry.name).expect("bounded refusal parts");
        first = false;
    }
    bytes::concat(parts.as_slice())
}

#[cfg(test)]
mod tests {
    use super::{GalleryEntry, GalleryKind, copy_from};

    #[test]
    fn names_what_a_held_way_needs() {
        const HELD: GalleryEntry = GalleryEntry {
            name: b"handoff",
            kind: GalleryKind::Way,
            line: b"Hand off the chat's notes.",
            needs: Some(b"document exits"),
            files: &[],
        };
        let refusal = copy_from(&[HELD], b"handoff").expect_err("the handoff is held in the gallery");
        assert_eq!(
            refusal.words(b"handoff", b"temper help way-gallery").as_ref(),
            b"way handoff isn't in this build: it needs document exits",
        );
    }
}
