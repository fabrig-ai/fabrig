//! Make a workspace's private caches (temper/docs/design/domain/worker/reach.md, 6).
use super::{Directories, fd, mkdir, open};
use alloc::boxed::Box;
use skein_io::kernel::{Done, Error, Fd, Op, OpenHow};

#[cfg(test)]
mod tests;

#[derive(Debug)]
pub(super) struct Create {
    phase: Phase,
    kept: bool,
}

#[derive(Debug)]
enum Phase {
    Parent,
    Open,
    Cache { directory: Fd, index: usize },
    Close { directory: Fd, fault: Option<Error> },
}

pub(super) enum Step {
    Run(Op),
    Finished(Result<(), Error>),
}

impl Create {
    pub fn new(kept: bool) -> Self {
        Self { phase: Phase::Parent, kept }
    }

    pub fn first(dirs: &Directories, workspace: &[u8]) -> Op {
        mkdir(dirs.caches.expect("layout"), workspace)
    }

    pub fn opened(&self) -> Option<Fd> {
        match self.phase {
            Phase::Cache { directory, .. } | Phase::Close { directory, .. } => Some(directory),
            Phase::Parent | Phase::Open => None,
        }
    }

    pub fn complete(
        &mut self,
        result: Result<Done, Error>,
        dirs: &Directories,
        workspace: &[u8],
        names: &[Box<[u8]>],
        stop: bool,
    ) -> Step {
        let fault = if stop { Some(Error::Cancelled) } else { result.as_ref().err().copied() };
        let mkdir_fault = if self.kept && fault == Some(Error::Exists) { None } else { fault };
        match self.phase {
            Phase::Parent => {
                if let Some(error) = mkdir_fault {
                    return Step::Finished(Err(error));
                }
                self.phase = Phase::Open;
                Step::Run(open(dirs.caches.expect("layout"), workspace.into(), OpenHow::DirectoryNoFollow))
            }
            Phase::Open => match fd(result) {
                Ok(directory) => self.next(directory, 0, names, fault),
                Err(error) => Step::Finished(Err(error)),
            },
            Phase::Cache { directory, index } => {
                self.next(directory, index.checked_add(1).expect("cache count"), names, mkdir_fault)
            }
            Phase::Close { fault: previous, .. } => {
                Step::Finished(if let Some(error) = previous.or(fault) { Err(error) } else { Ok(()) })
            }
        }
    }

    fn next(&mut self, directory: Fd, index: usize, names: &[Box<[u8]>], fault: Option<Error>) -> Step {
        if fault.is_none()
            && let Some(name) = names.get(index)
        {
            self.phase = Phase::Cache { directory, index };
            Step::Run(mkdir(directory, name))
        } else {
            self.phase = Phase::Close { directory, fault };
            Step::Run(Op::Close { fd: directory })
        }
    }
}
