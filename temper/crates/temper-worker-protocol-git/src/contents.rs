//! Filling a blob-less checkout without checking out another tree
//! (temper/docs/design/protocol/git-operations.md, 1.15; temper/docs/design/domain/worker/jobs.md, 2).
use crate::{
    invocation,
    invocation::Command,
    output,
    sequence::{self, Next},
};
use alloc::boxed::Box;
use skein_lib::{List, Writer, usize_of};
use temper_worker_domain_checkout::git;

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Step {
    Bases { theirs: git::Commit },
    Missing { roots: Roots, previous: Option<git::Commit> },
    Fetch { input: Box<[u8]>, roots: Roots, again: Option<git::Commit> },
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Roots {
    Merge(Box<[git::Commit]>),
    Projected(git::Commit),
    Base(git::Commit),
}

impl Roots {
    pub(crate) fn commits(&self) -> &[git::Commit] {
        match self {
            Self::Merge(commits) => commits,
            Self::Projected(commit) | Self::Base(commit) => core::slice::from_ref(commit),
        }
    }

    fn done(&self) -> Next {
        Next::End(match self {
            Self::Merge(_) | Self::Base(_) => git::Done::Succeeded,
            Self::Projected(commit) => git::Done::Committed { commit: *commit },
        })
    }
}

/// One invocation at a time: retain one page of missing ids while draining
/// the listing. If it ran past the page, list again after fetching the page.
pub(crate) const BATCH: u32 = 1024;

#[derive(Debug)]
pub(crate) struct Listing {
    line: [u8; 65],
    used: usize,
    invalid: bool,
    width: Option<invocation::Format>,
    page: List<git::Commit>,
    more: bool,
    previous: Option<git::Commit>,
}

impl Listing {
    pub fn new(previous: Option<git::Commit>) -> Listing {
        Listing {
            line: [0; 65],
            used: 0,
            invalid: false,
            width: None,
            page: List::with_capacity(BATCH),
            more: false,
            previous,
        }
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        for byte in bytes {
            if self.invalid {
                return;
            }
            if *byte == b'\n' {
                self.invalid = self.line().is_none();
                self.used = 0;
            } else if let Some(slot) = self.line.get_mut(self.used) {
                *slot = *byte;
                self.used = self.used.checked_add(1).expect("fixed object line");
            } else {
                self.invalid = true;
            }
        }
    }

    fn line(&mut self) -> Option<()> {
        let line = self.line.get(..self.used)?;
        let missing = line.strip_prefix(b"?");
        let digits = missing.unwrap_or(line);
        let (id, width) = invocation::object_with_format(digits)?;
        if self.width.is_some() && self.width != Some(width) {
            return None;
        }
        self.width = Some(width);
        if missing.is_some() {
            if self.previous == Some(id) {
                // A completed fetch must have supplied this object.
                return None;
            }
            if self.page.len() == BATCH {
                self.more = true;
            } else {
                self.page.push(id).expect("room in the page");
            }
        }
        Some(())
    }

    pub fn finish(&self, roots: &Roots, tail: &[u8], cut: u64) -> Next {
        if self.invalid || self.used != 0 {
            return sequence::failed(git::Fault::Broken, tail, cut);
        }
        let Some(first) = self.page.get(0) else { return roots.done() };
        let width = self.width.expect("object ids have a width");
        let line = width.digits().checked_add(1).expect("fixed object line");
        let mut input = Writer::new(usize_of(self.page.len()).checked_mul(line).expect("bounded fetch page"));
        for id in &self.page {
            input.put(&invocation::hex_at(*id, width)).expect("measured fetch page");
            input.put(b"\n").expect("measured fetch page");
        }
        Next::Run(Command::Contents(Step::Fetch {
            input: input.finish(),
            roots: roots.clone(),
            again: if self.more { Some(*first) } else { None },
        }))
    }
}

pub(crate) fn after(step: &Step, code: u8, stdout: &[u8], tail: &[u8], cut: u64) -> Next {
    match step {
        Step::Bases { theirs } => {
            if let Some(roots) = roots(*theirs, code, stdout) {
                return Next::Run(Command::Contents(Step::Missing { roots: Roots::Merge(roots), previous: None }));
            }
        }
        Step::Fetch { roots, again, .. } => {
            return if code != 0 {
                sequence::failed(output::classify(tail, git::Kind::Contents), tail, cut)
            } else if again.is_some() {
                Next::Run(Command::Contents(Step::Missing { roots: roots.clone(), previous: *again }))
            } else {
                roots.done()
            };
        }
        // The invocation consumes this stdout as a stream, not a captured value.
        Step::Missing { .. } => {}
    }
    sequence::failed(git::Fault::Broken, tail, cut)
}

fn roots(theirs: git::Commit, code: u8, stdout: &[u8]) -> Option<Box<[git::Commit]>> {
    let mut roots = List::uncapped();
    roots.push(theirs).expect("uncapped tree roots");
    match code {
        0 if !stdout.is_empty() => {
            let mut start = 0;
            for (at, byte) in stdout.iter().enumerate() {
                if *byte == b'\n' {
                    let id = invocation::object(stdout.get(start..at)?)?;
                    roots.push(id).expect("bounded merge base output");
                    start = at.checked_add(1)?;
                }
            }
            if start != stdout.len() {
                return None;
            }
        }
        1 if stdout.is_empty() => {}
        _ => return None,
    }
    Some(roots.into_boxed())
}
