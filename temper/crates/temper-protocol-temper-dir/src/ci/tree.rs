//! CI's workflow and branch evidence (temper/docs/design/protocol/ci-file.md, 5).
use crate::judge::Report;
use crate::{CI_TOML, CiBranch, CiFile};
use alloc::boxed::Box;
use skein_forge::api::{Entry, EntryKind};
use skein_lib::{Set, bytes, usize_of};

/// The forge's workflow directories, in the order they are tried.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Workflows {
    GitHub,
    Forgejo,
}

impl Workflows {
    /// The first directory to read; on Forgejo try GitHub's if this is missing.
    #[must_use]
    pub const fn directory(self) -> &'static [u8] {
        match self {
            Self::GitHub => b".github/workflows",
            Self::Forgejo => b".forgejo/workflows",
        }
    }
}

#[derive(Hash, Debug)]
pub(crate) struct CiTree {
    pub(crate) file: CiFile,
    workflows: Workflows,
    listing: Option<Listing>,
    pending_branches: Set<Box<[u8]>>,
    missing_branches: Set<Box<[u8]>>,
}

#[derive(Hash, Debug)]
enum Listing {
    Files(Set<Box<[u8]>>),
    Cut,
}

fn copy_paths(paths: &Set<Box<[u8]>>) -> Set<Box<[u8]>> {
    let mut copy = Set::with_capacity(paths.capacity());
    for path in paths {
        copy.insert(path.clone()).expect("room for the original paths");
    }
    copy
}

impl CiTree {
    pub(crate) fn evidence(&self) -> Box<Self> {
        let listing = match &self.listing {
            Some(Listing::Files(files)) => Some(Listing::Files(copy_paths(files))),
            Some(Listing::Cut) => Some(Listing::Cut),
            None => None,
        };
        Box::new(Self {
            file: self.file.clone(),
            workflows: self.workflows,
            listing,
            pending_branches: copy_paths(&self.pending_branches),
            missing_branches: copy_paths(&self.missing_branches),
        })
    }

    pub(crate) fn new(file: CiFile, workflows: Workflows) -> Self {
        let bound = u32::try_from(file.tiers.len()).expect("the file bounds its tiers");
        let mut pending_branches = Set::with_capacity(bound);
        for tier in &file.tiers {
            if let CiBranch::Named(branch) = &tier.branch {
                pending_branches.insert(branch.clone()).expect("at most one branch per tier");
            }
        }
        Self { file, workflows, listing: None, pending_branches, missing_branches: Set::with_capacity(bound) }
    }

    pub(crate) fn pending_workflows(&self) -> Option<&'static [u8]> {
        if self.listing.is_none() { Some(self.workflows.directory()) } else { None }
    }

    pub(crate) fn pending_branch(&self) -> Option<&[u8]> {
        Some(self.pending_branches.first()?.as_ref())
    }

    pub(crate) fn no_workflows(&mut self) {
        match self.workflows {
            Workflows::Forgejo => self.workflows = Workflows::GitHub,
            Workflows::GitHub => self.listing = Some(Listing::Files(Set::with_capacity(0))),
        }
    }

    pub(crate) fn keep_workflows(&mut self, entries: &[Entry], bound: u32, cut: bool) {
        let mut room = usize_of(bound);
        let mut files = Set::with_capacity(bound);
        if cut {
            self.listing = Some(Listing::Cut);
        } else {
            for entry in entries {
                let Some(left) = room.checked_sub(entry.name.len().saturating_add(1)) else {
                    self.listing = Some(Listing::Cut);
                    return;
                };
                room = left;
                if entry.kind == EntryKind::File {
                    files.insert(entry.name.clone()).expect("each entry draws at least one byte");
                }
            }
            self.listing = Some(Listing::Files(files));
        }
    }

    pub(crate) fn finish_branch(&mut self, found: bool) {
        let branch = self.pending_branches.pop_first().expect("branch read pending");
        if !found {
            self.missing_branches.insert(branch).expect("at most one branch per tier");
        }
    }

    pub(crate) fn check(&self, report: &mut Report) {
        let dir = self.workflows.directory();
        match &self.listing {
            Some(Listing::Files(files)) => self.check_workflows(dir, files, report),
            Some(Listing::Cut) => report.add(dir, 0, crate::judge::cut_words()),
            None => {}
        }
        for tier in &self.file.tiers {
            if let CiBranch::Named(branch) = &tier.branch
                && self.missing_branches.contains(branch)
            {
                report.add(
                    CI_TOML,
                    tier.line,
                    bytes::concat(&[b"`branch` names `", branch, b"`, which this repository doesn't have"]),
                );
            }
        }
    }

    fn check_workflows(&self, dir: &[u8], files: &Set<Box<[u8]>>, report: &mut Report) {
        let mut gates = self.file.gates.iter();
        let mut tiers = self.file.tiers.iter();
        let mut gate = gates.next();
        let mut tier = tiers.next();
        // The two arrays each keep their own source order; merge them by line.
        for _ in 0..self.file.gates.len().saturating_add(self.file.tiers.len()) {
            let (line, workflow) = match (gate, tier) {
                (Some(row), None) => {
                    gate = gates.next();
                    (row.line, row.workflow.as_ref())
                }
                (Some(row), Some(next)) if row.line <= next.line => {
                    gate = gates.next();
                    (row.line, row.workflow.as_ref())
                }
                (Some(_) | None, Some(row)) => {
                    tier = tiers.next();
                    (row.line, row.workflow.as_ref())
                }
                (None, None) => break,
            };
            if !files.contains(workflow) {
                report.add(
                    CI_TOML,
                    line,
                    bytes::concat(&[b"`workflow` names `", workflow, b"`, and ", dir, b"/", workflow, b" is missing"]),
                );
            }
        }
    }
}
