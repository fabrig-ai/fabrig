//! Preparing a workspace from a base (temper/docs/design/protocol/git-bases.md, 2.9–2.10).
use crate::{
    base,
    files::bases::kept_dir,
    invocation::{self, BaseCommand, Format},
    sequence::{self, Next},
};
use alloc::boxed::Box;
use skein_lib::{List, Token};
use temper_worker_domain_checkout::{bases, git};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Command {
    Tree { store: Token, by: bases::Copies, tree: Box<[u8]> },
    Objects { store: Token, by: bases::Copies, directory: Box<[u8]>, format: Format },
    Head { head: git::Commit, format: Format },
    Refresh,
}

impl Command {
    pub(crate) const fn word(&self) -> &'static [u8] {
        match self {
            Self::Tree { .. } | Self::Objects { .. } => b"cp",
            Self::Head { .. } => b"update-ref",
            Self::Refresh => b"update-index",
        }
    }

    pub(crate) const fn is_cp(&self) -> bool {
        match self {
            Self::Tree { .. } | Self::Objects { .. } => true,
            Self::Head { .. } | Self::Refresh => false,
        }
    }

    pub(crate) fn cp_arguments(&self) -> Option<Box<[Box<[u8]>]>> {
        match self {
            Self::Tree { store, by, tree } => {
                let source = invocation::joined(&[&kept_dir(*store), b"/tree"]);
                Some(base::copy_arguments(*by, &[&source, tree]))
            }
            Self::Objects { store, by, directory, .. } => {
                let source = kept_dir(*store);
                let index = invocation::joined(&[&source, b"/git/index"]);
                let objects = invocation::joined(&[&source, b"/git/objects"]);
                Some(base::copy_arguments(*by, &[&index, &objects, directory]))
            }
            Self::Head { .. } | Self::Refresh => None,
        }
    }

    pub(crate) fn git_arguments(&self, out: &mut List<Box<[u8]>>) {
        use invocation::{hex_at, words};
        match self {
            Self::Head { head, format } => {
                words(out, &[b"update-ref", b"--no-deref", b"HEAD", &hex_at(*head, *format)]);
            }
            Self::Refresh => words(out, &[b"update-index", b"-q", b"--refresh"]),
            Self::Tree { .. } | Self::Objects { .. } => unreachable!("cp has its own argument vector"),
        }
    }
}

pub(crate) fn run(step: Command) -> Next {
    Next::Run(invocation::Command::Base(BaseCommand::Workspace(step)))
}

pub(crate) fn after(step: &Command, code: u8, tail: &[u8], cut: u64) -> Next {
    if code != 0 {
        return sequence::failed(git::Fault::Broken, tail, cut);
    }
    match step {
        Command::Tree { .. } => Next::CopyViewAside,
        Command::Objects { format, .. } => Next::Alternates { format: *format },
        Command::Head { format, .. } => Next::InitView { done: Box::new(git::Done::Succeeded), format: Some(*format) },
        Command::Refresh => Next::End(git::Done::Succeeded),
    }
}
