//! A merge of supplied trees, with the checkout's real parents
//! (temper/docs/design/protocol/git-operations.md, 1.6).
use crate::{
    invocation::{self, Command, Format},
    output,
    sequence::{self, Next},
};
use temper_worker_domain_checkout::git;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RealHead {
    pub commit: git::Commit,
    pub format: Format,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Base,
    Head { base: git::Commit },
    Theirs { base: git::Commit, head: git::Commit },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    Head,
    Types { trees: git::Trees, real: RealHead },
    Import { trees: git::Trees, real: RealHead },
    Connected { trees: git::Trees, real: RealHead },
    Commit { tree: git::Commit, side: Side, real: RealHead },
    Checkout { head: git::Commit, theirs: git::Commit, real: RealHead },
    Merge { theirs: git::Commit, real: RealHead },
    Restore { real: RealHead, conflict: bool },
}

fn next(step: Step) -> Next {
    Next::Run(Command::TreeMerge(step))
}

pub(crate) fn after(op: &git::Op, step: Step, code: u8, stdout: &[u8], tail: &[u8], cut: u64) -> Next {
    let git::Op::Merge { theirs, trees: Some(trees), .. } = op else { unreachable!("supplied tree merge") };
    match step {
        Step::Head if code == 0 => {
            if let Some((commit, format)) = id(stdout) {
                return next(Step::Types { trees: *trees, real: RealHead { commit, format } });
            }
        }
        Step::Types { real, .. } if code == 0 && stdout == b"tree\ntree\ntree\n" => {
            return next(Step::Import { trees: *trees, real });
        }
        Step::Import { real, .. } if code == 0 => return next(Step::Connected { trees: *trees, real }),
        Step::Connected { real, .. } if code == 0 => {
            return next(Step::Commit { tree: trees.base, side: Side::Base, real });
        }
        Step::Commit { side, real, .. } if code == 0 => {
            if let Some((commit, format)) = id(stdout)
                && format == real.format
            {
                return match side {
                    Side::Base => next(Step::Commit { tree: trees.head, side: Side::Head { base: commit }, real }),
                    Side::Head { base } => {
                        next(Step::Commit { tree: trees.theirs, side: Side::Theirs { base, head: commit }, real })
                    }
                    Side::Theirs { head, .. } => next(Step::Checkout { head, theirs: commit, real }),
                };
            }
        }
        Step::Checkout { theirs, real, .. } if code == 0 => return next(Step::Merge { theirs, real }),
        Step::Merge { real, .. } if code <= 1 => return next(Step::Restore { real, conflict: code == 1 }),
        Step::Merge { .. } => return sequence::failed(output::classify(tail, git::Kind::Merge), tail, cut),
        Step::Restore { real, conflict } if code == 0 => {
            return Next::WriteMergeHead { merging: *theirs, format: real.format, conflict };
        }
        Step::Head
        | Step::Types { .. }
        | Step::Import { .. }
        | Step::Connected { .. }
        | Step::Commit { .. }
        | Step::Checkout { .. }
        | Step::Restore { .. } => {}
    }
    sequence::failed(git::Fault::Broken, tail, cut)
}

fn id(stdout: &[u8]) -> Option<(git::Commit, Format)> {
    invocation::object_with_format(stdout.strip_suffix(b"\n")?)
}
