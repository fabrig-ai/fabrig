//! File reads against the commits returned by the forge's laying (playground-laying.md, 3.4).
use super::{change_files, piece, requested};
use crate::forge::Repository;
use alloc::boxed::Box;
use skein_fake_forge_domain::api::File;
use skein_forge::api::Commit;
use skein_lib::{Map, Writer};
use temper_engine_domain_forge_vocabulary::playground_story::{Requester, Seed, SeedFile};
use temper_engine_domain_settings::playground::laying::{Forged, ForgedChange};

// A projection of the laid file contents, not a second forge. A goal's
// merge onto main applies its child change's files to main's then tip;
// the goal's head is the already-recorded merge on its own branch.
pub(super) struct Files {
    home: Commit,
    initial: Box<[File]>,
    deltas: Map<Commit, Delta>,
}

struct Delta {
    base: Commit,
    files: Box<[SeedFile]>,
}

impl Files {
    pub(super) fn new(seed: &Seed, forged: &Forged, repository: &Repository) -> Option<Self> {
        let mut files = Self { home: forged.home, initial: repository.tree.clone()?, deltas: Map::uncapped() };
        for change in &forged.changes {
            let work = piece(seed, &change.name)?;
            if work.way.as_ref() == b"goal" {
                let child = requested(seed, &Requester::Piece(work.name.clone()), b"change")?;
                files.insert(change.merge?, change.base, change_files(child)?)?;
            } else {
                let patch = change_files(work)?;
                files.insert(change.head, change.base, patch)?;
                if let Some(merge) = change.merge {
                    files.insert(merge, change.base, patch)?;
                }
            }
        }
        Some(files)
    }

    fn insert(&mut self, commit: Commit, base: Commit, files: &[SeedFile]) -> Option<()> {
        if commit == self.home || (base != self.home && !self.deltas.contains_key(&base)) {
            return None;
        }
        let previous = self.deltas.insert(commit, Delta { base, files: Box::from(files) }).ok()?;
        if previous.is_some() { None } else { Some(()) }
    }

    pub(super) fn contains(&self, commit: Commit) -> bool {
        commit == self.home || self.deltas.contains_key(&commit)
    }

    /// A path at a known commit. Every delta leads to the starting tree.
    pub(super) fn at(&self, mut commit: Commit, path: &[u8]) -> Option<&[u8]> {
        for _ in 0..=self.deltas.len() {
            if commit == self.home {
                for file in &self.initial {
                    if file.path.as_ref() == path {
                        return Some(&file.content);
                    }
                }
                return None;
            }
            let next = self.deltas.get(&commit)?;
            for file in &next.files {
                if file.path.as_ref() == path {
                    return Some(&file.content);
                }
            }
            commit = next.base;
        }
        None
    }

    pub(super) fn pull_files(&self, change: &ForgedChange, patch: &[SeedFile]) -> Option<Box<[u8]>> {
        let mut measure = Writer::measure(skein_lib::usize_of(crate::ANSWER_BYTES));
        self.write_pull_files(change, patch, &mut measure)?;
        let mut out = Writer::new(measure.written());
        self.write_pull_files(change, patch, &mut out)?;
        Some(out.finish())
    }

    fn write_pull_files(&self, change: &ForgedChange, patch: &[SeedFile], out: &mut Writer) -> Option<()> {
        // temper-engine-smith's answers::file_text, whole before and after each path.
        for file in patch {
            let before = self.at(change.base, &file.path);
            let after = self.at(change.head, &file.path);
            if before != after {
                out.put(&file.path).ok()?;
                out.put(b"\n").ok()?;
                out.put(before.unwrap_or(b"[absent]")).ok()?;
                out.put(b"\n->\n").ok()?;
                out.put(after.unwrap_or(b"[absent]")).ok()?;
                out.put(b"\n").ok()?;
            }
        }
        Some(())
    }
}
