//! NUL records from the committed-tree comparisons (temper/docs/design/domain/forge/goal-plan.md, 3).
use crate::{
    capped::Capped,
    invocation::{self, Command},
    sequence::Next,
};
use alloc::boxed::Box;
use skein_lib::{bytes, usize_of};
use temper_worker_domain_checkout::{git, goal_plan};

#[derive(Debug)]
pub(crate) struct Stream {
    record: Capped,
    cap: u32,
    path_bytes: u32,
    invalid: bool,
    listing: Listing,
}

#[derive(Debug)]
enum Listing {
    Diff(Diff),
    Goal(goal_plan::Scan),
}

#[derive(Debug)]
struct Diff {
    after: git::Commit,
    deletion: Option<bool>,
    compare: goal_plan::Compare,
}

impl Stream {
    pub(crate) fn for_command(command: &Command, op: &git::Op, path_bytes: u32) -> Option<Box<Self>> {
        let git::Op::DiffPaths { markdown, .. } = op else { return None };
        let (listing, cap) = if let Command::DiffPaths { after, .. } = command {
            (
                Listing::Diff(Diff { after: *after, deletion: None, compare: goal_plan::Compare::new(*markdown) }),
                path_bytes.max(1),
            )
        } else if let Command::GoalTree { .. } = command {
            // ls-tree's mode, type, object name, size, spaces and tab before the path.
            (Listing::Goal(goal_plan::Scan::empty()), path_bytes.saturating_add(100))
        } else {
            return None;
        };
        Some(Box::new(Self { record: Capped::new(cap), cap, path_bytes, invalid: false, listing }))
    }

    pub(crate) fn feed(&mut self, mut input: &[u8]) {
        while !self.invalid && !input.is_empty() {
            let Some(end) = bytes::find(input, b"\0") else {
                self.invalid = self.record.write(input).is_err();
                return;
            };
            let (part, rest) = input.split_at_checked(end).expect("found NUL");
            let record = if self.record.as_bytes().is_empty() {
                part
            } else {
                if self.record.write(part).is_err() {
                    self.invalid = true;
                    return;
                }
                self.record.as_bytes()
            };
            self.invalid = record.len() > usize_of(self.cap)
                || match &mut self.listing {
                    Listing::Diff(diff) => !diff.record(record, self.path_bytes),
                    Listing::Goal(plan) => tree_entry(plan, record, self.path_bytes).is_none(),
                };
            if !self.record.as_bytes().is_empty() {
                self.record = Capped::new(self.cap);
            }
            input = rest.get(1..).expect("found NUL");
        }
    }

    pub(crate) fn finish(&self) -> Option<Next> {
        if self.invalid || !self.record.as_bytes().is_empty() {
            return None;
        }
        match &self.listing {
            Listing::Diff(diff) => diff.finish(),
            Listing::Goal(plan) => Some(Next::End(plan.done())),
        }
    }
}

impl Diff {
    fn record(&mut self, record: &[u8], path_bytes: u32) -> bool {
        if let Some(deletion) = self.deletion.take() {
            if record.is_empty() || record.len() > usize_of(path_bytes) {
                return false;
            }
            self.compare.path(record, deletion);
        } else {
            self.deletion = Some(match record {
                b"A" | b"M" | b"T" => false,
                b"D" => true,
                _ => return false,
            });
        }
        true
    }

    fn finish(&self) -> Option<Next> {
        if self.deletion.is_some() {
            return None;
        }
        Some(match self.compare.result() {
            goal_plan::Compared::First { path } => Next::End(git::Done::paths(Box::new([path.clone()]))),
            goal_plan::Compared::CheckPlan => Next::Run(Command::GoalTree { commit: self.after }),
            goal_plan::Compared::Neither => Next::End(git::Done::paths(Box::new([]))),
        })
    }
}

fn tree_entry(plan: &mut goal_plan::Scan, record: &[u8], path_bytes: u32) -> Option<()> {
    let (metadata, path) = field(record, b'\t')?;
    if path.len() > usize_of(path_bytes) {
        return None;
    }
    let (mode, metadata) = field(metadata, b' ')?;
    let (kind, metadata) = field(metadata, b' ')?;
    let (object, size) = field(metadata, b' ')?;
    invocation::object(object)?;
    let size = size.trim_ascii_start();
    let entry = match (mode, kind, size) {
        (b"100644" | b"100755", b"blob", size) => goal_plan::Entry::Regular { bytes: bytes::decimal(size)? },
        (b"120000", b"blob", size) => {
            bytes::decimal(size)?;
            goal_plan::Entry::Link
        }
        (b"160000", b"commit", b"-") => goal_plan::Entry::Submodule,
        (b"040000", b"tree", b"-") => goal_plan::Entry::Directory,
        _ => return None,
    };
    if path == b".goal" && entry == goal_plan::Entry::Directory {
        return Some(());
    }
    let name = path.strip_prefix(b".goal/")?;
    if name.is_empty() {
        return None;
    }
    plan.entry(path, entry);
    Some(())
}

fn field(input: &[u8], delimiter: u8) -> Option<(&[u8], &[u8])> {
    let end = bytes::find(input, &[delimiter])?;
    let (word, rest) = input.split_at_checked(end)?;
    Some((word, rest.get(1..)?))
}
