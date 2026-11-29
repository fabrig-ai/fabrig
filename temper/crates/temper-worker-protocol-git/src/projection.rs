//! Set a prepared landing's root tree without a work tree or index
//! (temper/docs/design/domain/worker/jobs.md, 2).
use alloc::boxed::Box;
use skein_lib::{Writer, bytes};
use temper_worker_domain_checkout::git;

use crate::invocation::{self, Command};
use crate::sequence::{self, Next};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Step {
    Base { commit: git::Commit },
    Source { commit: git::Commit, goal: Box<[u8]> },
    Make { entries: Box<[u8]> },
    Tip { commit: git::Commit, tree: git::Commit },
    Contains { tip: git::Commit, source: git::Commit, tree: git::Commit },
}

impl Step {
    pub(crate) const fn word(&self) -> &'static [u8] {
        match self {
            Self::Base { .. } | Self::Source { .. } => b"ls-tree",
            Self::Make { .. } => b"mktree",
            Self::Tip { .. } => b"rev-parse",
            Self::Contains { .. } => b"merge-base",
        }
    }

    pub(crate) const fn delimiter(&self) -> u8 {
        match self {
            Self::Base { .. } | Self::Source { .. } => 0,
            Self::Make { .. } | Self::Tip { .. } | Self::Contains { .. } => b'\n',
        }
    }

    pub(crate) fn arguments(&self, out: &mut skein_lib::List<Box<[u8]>>) {
        use invocation::{hex, words};
        match self {
            Self::Base { commit } => {
                let commit = bytes::concat(&[&hex(*commit), b"^{commit}"]);
                words(out, &[b"ls-tree", b"--full-tree", b"-z", &commit, b"--", b".goal"]);
            }
            Self::Source { commit, .. } => {
                let commit = bytes::concat(&[&hex(*commit), b"^{commit}"]);
                words(out, &[b"ls-tree", b"--full-tree", b"-z", &commit, b"--"]);
            }
            Self::Make { .. } => words(out, &[b"mktree", b"-z", b"--missing"]),
            Self::Tip { commit, .. } => {
                let tree = bytes::concat(&[&hex(*commit), b"^{tree}"]);
                words(out, &[b"rev-parse", b"--verify", &tree]);
            }
            Self::Contains { tip, source, .. } => {
                words(out, &[b"merge-base", b"--is-ancestor", &hex(*source), &hex(*tip)]);
            }
        }
    }
}

pub(crate) fn after(op: &git::Op, step: &Step, code: u8, stdout: &[u8], tail: &[u8], cut: u64) -> Next {
    let git::Op::ProjectHead { tip, source, .. } = *op else { unreachable!("the projection sequence") };
    match step {
        Step::Base { .. } if code == 0 && (stdout.is_empty() || goal_entry(stdout)) => {
            return run(Step::Source { commit: source, goal: Box::from(stdout) });
        }
        Step::Source { goal, .. } if code == 0 => {
            if let Some(entries) = replace(stdout, goal) {
                return run(Step::Make { entries });
            }
        }
        Step::Make { .. } if code == 0 => {
            if let Some(tree) = tree_id(stdout) {
                return run(Step::Tip { commit: tip, tree });
            }
        }
        Step::Tip { tree, .. } if code == 0 => {
            if let Some(current) = tree_id(stdout) {
                if source == tip || current != *tree {
                    return commit(*tree, tip, source);
                }
                return run(Step::Contains { tip, source, tree: *tree });
            }
        }
        Step::Contains { tree, .. } if code <= 1 => {
            return if code == 0 { Next::End(git::Done::Unchanged) } else { commit(*tree, tip, source) };
        }
        Step::Base { .. } | Step::Source { .. } | Step::Make { .. } | Step::Tip { .. } | Step::Contains { .. } => {}
    }
    sequence::failed(git::Fault::Broken, tail, cut)
}

fn run(step: Step) -> Next {
    Next::Run(Command::Project(step))
}

fn commit(tree: git::Commit, tip: git::Commit, source: git::Commit) -> Next {
    Next::Run(Command::CommitTree { tree, parent: tip, merging: if tip == source { None } else { Some(source) } })
}

fn tree_id(stdout: &[u8]) -> Option<git::Commit> {
    invocation::object(stdout.strip_suffix(b"\n")?)
}

fn goal_entry(entry: &[u8]) -> bool {
    let Some(tab) = bytes::find(entry, b"\t") else { return false };
    entry.get(tab.saturating_add(1)..) == Some(b".goal\0")
}

/// `ls-tree -z` and `mktree -z` use the same records. Copy the root entries
/// byte for byte, except for the one exact name. `mktree` sorts the result.
fn replace(listing: &[u8], goal: &[u8]) -> Option<Box<[u8]>> {
    let mut before = listing;
    let mut after = b"".as_slice();
    let mut cursor = 0;
    for _ in 0..listing.len() {
        if cursor == listing.len() {
            break;
        }
        let end = bytes::find_from(listing, b"\0", cursor)?.checked_add(1)?;
        let entry = listing.get(cursor..end)?;
        if goal_entry(entry) {
            before = listing.get(..cursor)?;
            after = listing.get(end..)?;
            break;
        }
        cursor = end;
    }
    let mut input = Writer::new(before.len().checked_add(after.len())?.checked_add(goal.len())?);
    input.put(before).ok()?;
    input.put(after).ok()?;
    input.put(goal).ok()?;
    Some(input.finish())
}
