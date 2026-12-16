//! Set aside a workspace repository, or just its copied view (temper/docs/design/protocol/git-bases.md, 2.9).
use super::{Action, Directories, close, fd, open};
use crate::{Settings, invocation, sequence::Next};
use alloc::boxed::Box;
use skein_io::kernel::{Done, Error, Fd, OpenHow};
use skein_lib::Decimal;
use temper_worker_domain_checkout::git;

#[derive(Debug)]
pub(crate) struct Aside {
    at: git::Place,
    part: Part,
    phase: Phase,
    next: Option<Box<Next>>,
    cleanup: bool,
}

#[derive(Debug)]
pub(super) enum Part {
    Tree,
    Git,
    View,
}

#[derive(Debug)]
enum Phase {
    Open,
    Rename { parent: Fd },
    Close { failed: bool },
}

impl Aside {
    pub(super) fn new(at: git::Place, part: Part, next: Next, cleanup: bool) -> Self {
        Self { at, part, phase: Phase::Open, next: Some(Box::new(next)), cleanup }
    }

    pub fn first(&self, dirs: &Directories, settings: &Settings) -> Action {
        let workspace = Decimal::of(self.at.workspace.raw());
        let (root, path) = match self.part {
            Part::Tree => (dirs.workspaces.expect("workspaces opened"), Box::from(workspace.as_bytes())),
            Part::Git => (dirs.gitdirs.expect("gitdirs opened"), Box::from(workspace.as_bytes())),
            Part::View => (settings.root, invocation::place(&self.at)),
        };
        Action::Run(open(root, path, OpenHow::DirectoryNoFollow))
    }

    pub fn complete(
        &mut self,
        result: Result<Done, Error>,
        dirs: &mut Directories,
        settings: &Settings,
        stop: bool,
    ) -> Action {
        match self.phase {
            Phase::Open => match fd(result) {
                Ok(parent) if stop => {
                    self.phase = Phase::Close { failed: true };
                    close(parent)
                }
                Ok(parent) => {
                    self.phase = Phase::Rename { parent };
                    let name = match self.part {
                        Part::Tree | Part::Git => self.at.repository.clone(),
                        Part::View => Box::from(b".git".as_slice()),
                    };
                    Action::Run(dirs.rename(parent, name))
                }
                Err(error) => self.advance(dirs, settings, stop || error != Error::NotFound),
            },
            Phase::Rename { parent } => {
                let failed = result.is_err() && result != Err(Error::NotFound);
                self.phase = Phase::Close { failed };
                close(parent)
            }
            Phase::Close { failed } => self.advance(dirs, settings, failed || stop || result.is_err()),
        }
    }

    fn advance(&mut self, dirs: &Directories, settings: &Settings, failed: bool) -> Action {
        if failed && !self.cleanup {
            return Action::Operation(Next::End(git::Done::Failed { fault: git::Fault::Broken }));
        }
        match self.part {
            Part::Tree => {
                self.part = Part::Git;
                self.phase = Phase::Open;
                self.first(dirs, settings)
            }
            Part::Git | Part::View => Action::Operation(*self.next.take().expect("aside settles once")),
        }
    }
}
