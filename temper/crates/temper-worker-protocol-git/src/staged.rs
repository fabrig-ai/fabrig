//! A prepare settlement commits the run's staged tree, but uses the worker's
//! original unmerged paths to check that no conflict marker was staged
//! (temper/docs/design/domain/worker/jobs.md, 2, kind 1; protocol/git-operations.md, 1.7).
use crate::{
    invocation::{self, Command},
    output,
    sequence::{self, Next},
};
use alloc::boxed::Box;
use skein_lib::List;
use temper_worker_domain_checkout::git;

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Step {
    Unmerged,
    Scan { files: Box<[Box<[u8]>]>, cut: bool },
    Remove { paths: Box<[u8]> },
    WriteTree,
    Import { tree: git::Commit },
}

impl Step {
    pub(crate) const fn word(&self) -> &'static [u8] {
        match self {
            Self::Unmerged => b"ls-files",
            Self::Scan { .. } => b"grep",
            Self::Remove { .. } => b"update-index",
            Self::WriteTree => b"write-tree",
            Self::Import { .. } => b"pack-objects",
        }
    }

    pub(crate) const fn run_index(&self) -> bool {
        match self {
            Self::Unmerged | Self::Scan { .. } | Self::WriteTree => true,
            Self::Remove { .. } | Self::Import { .. } => false,
        }
    }

    pub(crate) const fn run_objects(&self) -> bool {
        match self {
            Self::Scan { .. } | Self::WriteTree | Self::Import { .. } => true,
            Self::Unmerged | Self::Remove { .. } => false,
        }
    }

    pub(crate) const fn has_input(&self) -> bool {
        match self {
            Self::Remove { .. } | Self::Import { .. } => true,
            Self::Unmerged | Self::Scan { .. } | Self::WriteTree => false,
        }
    }

    pub(crate) fn input(&self) -> Box<[u8]> {
        match self {
            Self::Remove { paths } => paths.clone(),
            Self::Import { tree } => invocation::joined(&[&invocation::hex(*tree), b"\n"]),
            Self::Unmerged | Self::Scan { .. } | Self::WriteTree => Box::new([]),
        }
    }
}

pub(crate) fn arguments(step: &Step, git_dir: Option<&[u8]>, out: &mut List<Box<[u8]>>) {
    use invocation::{joined, words};
    match step {
        Step::Unmerged => words(out, &[b"ls-files", b"--unmerged", b"-z"]),
        Step::Scan { files, .. } => {
            words(
                out,
                &[
                    b"grep",
                    b"--cached",
                    b"--quiet",
                    b"--text",
                    b"-E",
                    b"-e",
                    b"^(<<<<<<< |=======\r?$|>>>>>>> )",
                    b"--",
                ],
            );
            for path in files {
                out.push(joined(&[b":(literal)", path])).expect("measured scan arguments");
            }
        }
        Step::Remove { .. } => words(out, &[b"update-index", b"--force-remove", b"-z", b"--stdin"]),
        Step::WriteTree => words(out, &[b"write-tree"]),
        Step::Import { .. } => invocation::pack_local(out, git_dir),
    }
}

pub(crate) fn after(op: &git::Op, step: &Step, code: u8, stdout: &[u8]) -> Option<Next> {
    match (step, code) {
        (Step::Unmerged, 0) => Some(if stdout.is_empty() { Next::Run(Command::Unmerged) } else { unresolved() }),
        (Step::Scan { .. }, 0) => Some(unresolved()),
        (Step::Scan { files, cut: true }, 1) => {
            Some(Next::Run(Command::Staged(Step::Remove { paths: output::path_input(files) })))
        }
        (Step::Scan { cut: false, .. }, 1) => Some(Next::Run(Command::Staged(Step::WriteTree))),
        (Step::Remove { .. }, 0) => Some(Next::Run(Command::Unmerged)),
        (Step::WriteTree, 0) => Some(Next::Run(Command::Staged(Step::Import { tree: sequence::id(stdout)? }))),
        (Step::Import { tree }, 0) => {
            let git::Op::Commit { parent, merging, .. } = op else { unreachable!("staged commit") };
            Some(Next::Run(Command::CommitTree { tree: *tree, parent: *parent, merging: *merging }))
        }
        (Step::Unmerged | Step::Scan { .. } | Step::Remove { .. } | Step::WriteTree | Step::Import { .. }, _) => None,
    }
}

fn unresolved() -> Next {
    // The classified conflict, not this verification, supplies the prepare's files.
    Next::End(git::Done::conflicted(Box::new([]), false))
}
