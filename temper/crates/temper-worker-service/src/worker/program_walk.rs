//! Resolve the program before preparing the attempt's directory
//! (temper/docs/design/domain/worker/reach.md, 3–4).

use alloc::boxed::Box;
use skein_io::kernel::{Complete, Done, Error, Fd, Kind, Op, OpenHow, READ_LINK_MIN, Reach, Submit};
use skein_lib::{
    Map, Queue, Time, Token,
    bytes::{concat, zeroed},
};

use super::reach::absolute;

const MAX_LINKS: u32 = 40;
const STOPPED: &[u8] = b"agent launch cancelled or expired resolving the program";
const NOT_FILE: &[u8] = b"not a regular file";

#[derive(Debug)]
pub(super) struct Walks(Map<Token, Walk>);

#[derive(Debug)]
struct Walk {
    agent: Token,
    deadline: Time,
    machine: Fd,
    configured: Box<[u8]>,
    // Absolute prefix with no links, then the still-unresolved suffix. Keep
    // its separators: a trailing slash requires the preceding entry to be a directory.
    at: Box<[u8]>,
    rest: Box<[u8]>,
    links: u32,
    phase: Phase,
}

#[derive(Debug)]
enum Phase {
    Directory,
    Link(Fd),
    File,
    Stat(Fd),
    Close(Next),
}

#[derive(Debug)]
enum Next {
    Directory,
    File,
    End(Result<Box<[u8]>, Box<[u8]>>),
}

enum Action {
    Submit(Phase, Op),
    End(Result<Box<[u8]>, Box<[u8]>>),
}

pub(super) enum Outcome {
    Pending,
    Resolved { agent: Token, deadline: Time, path: Box<[u8]> },
    Failed { agent: Token, detail: Box<[u8]> },
}

impl Walks {
    pub fn new(slots: u32) -> Self {
        Self(Map::with_capacity(slots))
    }

    pub fn idle(&self) -> bool {
        self.0.is_empty()
    }

    pub fn start(
        &mut self,
        owner: Token,
        agent: Token,
        deadline: Time,
        machine: Fd,
        configured: &[u8],
        below: &mut Queue<Submit>,
    ) -> Outcome {
        let mut walk = Walk {
            agent,
            deadline,
            machine,
            configured: configured.into(),
            at: b"/".as_slice().into(),
            rest: configured.into(),
            links: 0,
            phase: Phase::Directory,
        };
        let action = if configured.starts_with(b"/") && !configured.contains(&0) {
            walk.resume(Next::Directory)
        } else {
            Action::End(Err(detail(configured, configured, b"expected an absolute path without NUL")))
        };
        self.apply(owner, walk, action, below)
    }

    pub fn complete(
        &mut self,
        now: Time,
        aborted: bool,
        complete: Complete,
        below: &mut Queue<Submit>,
    ) -> Result<Outcome, Complete> {
        let owner = complete.op;
        let Some(mut walk) = self.0.remove(&owner) else { return Err(complete) };
        let action = walk.step(complete, aborted || now >= walk.deadline);
        Ok(self.apply(owner, walk, action, below))
    }

    fn apply(&mut self, owner: Token, mut walk: Walk, action: Action, below: &mut Queue<Submit>) -> Outcome {
        match action {
            Action::Submit(phase, kind) => {
                walk.phase = phase;
                self.0.insert(owner, walk).expect("one program walk per hosted slot");
                below.push(Submit { op: owner, kind });
                Outcome::Pending
            }
            Action::End(Ok(path)) => Outcome::Resolved { agent: walk.agent, deadline: walk.deadline, path },
            Action::End(Err(detail)) => Outcome::Failed { agent: walk.agent, detail },
        }
    }
}

impl Walk {
    fn step(&mut self, complete: Complete, stopped: bool) -> Action {
        let result = complete.result;
        match core::mem::replace(&mut self.phase, Phase::Directory) {
            Phase::Directory | Phase::File => match result {
                Ok(Done::Fd(fd)) if stopped => self.close(fd, Next::End(Err(STOPPED.into()))),
                Ok(Done::Fd(fd)) => {
                    if let Op::Open { how: OpenHow::DirectoryNoFollow, .. } = complete.kind {
                        self.read_in(fd)
                    } else {
                        Action::Submit(Phase::Stat(fd), Op::Stat { fd })
                    }
                }
                Err(error) => Action::End(Err(self.kernel_failure(&self.at, error))),
                Ok(_) => unreachable!("program path open completion"),
            },
            Phase::Link(dir) => {
                let Op::ReadLink { name, buf, .. } = complete.kind else { unreachable!("program link completion") };
                let next = if stopped { Next::End(Err(STOPPED.into())) } else { self.link(&name, &buf, result) };
                if dir == self.machine { self.resume(next) } else { self.close(dir, next) }
            }
            Phase::Stat(fd) => {
                let result = if stopped { Err(STOPPED.into()) } else { self.file(result) };
                self.close(fd, Next::End(result))
            }
            Phase::Close(next) => {
                if stopped {
                    Action::End(Err(STOPPED.into()))
                } else {
                    self.resume(next)
                }
            }
        }
    }

    fn resume(&mut self, next: Next) -> Action {
        match next {
            Next::Directory if self.at.as_ref() == b"/" => self.read_in(self.machine),
            Next::Directory => self.open(Phase::Directory, OpenHow::DirectoryNoFollow),
            Next::File => {
                if self.relative().len() > Reach::PATH {
                    return Action::End(Err(detail(&self.configured, &self.at, b"rule path exceeds 4095 bytes")));
                }
                self.open(Phase::File, OpenHow::PathNoFollow)
            }
            Next::End(result) => Action::End(result),
        }
    }

    fn read_in(&mut self, dir: Fd) -> Action {
        let mut rest = self.rest.as_ref();
        let mut at = self.at.as_ref();
        for _ in 0..=rest.len() {
            let Some((name, suffix)) = component(rest) else {
                let result = Err(detail(&self.configured, at, NOT_FILE));
                return if dir == self.machine { Action::End(result) } else { self.close(dir, Next::End(result)) };
            };
            match name {
                b"." => rest = suffix,
                b".." => {
                    at = parent(at);
                    rest = suffix;
                }
                name => {
                    if at != self.at.as_ref() {
                        self.at = at.into();
                        self.rest = rest.into();
                        return self.close(dir, Next::Directory);
                    }
                    let name = Box::from(name);
                    self.rest = rest.into();
                    return Action::Submit(Phase::Link(dir), Op::ReadLink { dir, name, buf: zeroed(READ_LINK_MIN) });
                }
            }
        }
        unreachable!("each path component consumes bytes")
    }

    fn link(&mut self, name: &[u8], buf: &[u8], result: Result<Done, Error>) -> Next {
        let (_, suffix) = component(&self.rest).expect("link has a current name");
        match result {
            Ok(Done::Count(count)) => {
                if self.links == MAX_LINKS {
                    return Next::End(Err(detail(
                        &self.configured,
                        &absolute(&self.at, name),
                        b"more than 40 symbolic links",
                    )));
                }
                self.links = self.links.checked_add(1).expect("bounded links");
                let target = buf.get(..usize::try_from(count).expect("link target length")).expect("readlink buffer");
                if target.is_empty() || target.contains(&0) {
                    return Next::End(Err(detail(
                        &self.configured,
                        &absolute(&self.at, name),
                        b"invalid symbolic link target",
                    )));
                }
                if target.starts_with(b"/") {
                    self.at = b"/".as_slice().into();
                }
                self.rest = concat(&[target, suffix]);
                Next::Directory
            }
            Err(Error::NotALink) => {
                self.at = absolute(&self.at, name);
                self.rest = suffix.into();
                if self.rest.is_empty() { Next::File } else { Next::Directory }
            }
            Err(error) => Next::End(Err(self.kernel_failure(&absolute(&self.at, name), error))),
            Ok(_) => unreachable!("program readlink completion"),
        }
    }

    fn file(&self, result: Result<Done, Error>) -> Result<Box<[u8]>, Box<[u8]>> {
        match result {
            Ok(Done::Stat(stat)) if stat.kind == Kind::File => Ok(self.at.clone()),
            Ok(Done::Stat(_)) => Err(detail(&self.configured, &self.at, NOT_FILE)),
            Err(error) => Err(self.kernel_failure(&self.at, error)),
            Ok(_) => unreachable!("program file stat completion"),
        }
    }

    fn relative(&self) -> &[u8] {
        self.at.strip_prefix(b"/").expect("absolute walked path")
    }

    fn open(&self, phase: Phase, how: OpenHow) -> Action {
        Action::Submit(phase, Op::Open { root: self.machine, path: self.relative().into(), how })
    }

    fn close(&self, fd: Fd, next: Next) -> Action {
        assert_ne!(fd, self.machine, "the worker holds the machine root");
        Action::Submit(Phase::Close(next), Op::Close { fd })
    }

    #[expect(clippy::disallowed_macros, reason = "include the kernel error in the program path diagnostic")]
    fn kernel_failure(&self, at: &[u8], error: Error) -> Box<[u8]> {
        if error == Error::NotFound {
            detail(&self.configured, at, b"no such file or directory")
        } else if error == Error::NotADirectory {
            detail(&self.configured, at, b"not a directory")
        } else {
            detail(&self.configured, at, alloc::format!("{error:?}").as_bytes())
        }
    }
}

fn parent(path: &[u8]) -> &[u8] {
    for (offset, &byte) in path.iter().enumerate().rev() {
        if byte == b'/' {
            return path.get(..offset.max(1)).expect("walked path parent");
        }
    }
    unreachable!("an absolute prefix starts with a slash")
}

fn component(path: &[u8]) -> Option<(&[u8], &[u8])> {
    let mut start = None;
    for (offset, &byte) in path.iter().enumerate() {
        if byte == b'/' {
            if let Some(start) = start {
                return Some((path.get(start..offset)?, path.get(offset..)?));
            }
        } else if start.is_none() {
            start = Some(offset);
        }
    }
    Some((path.get(start?..)?, b""))
}

pub(super) fn detail(configured: &[u8], at: &[u8], why: &[u8]) -> Box<[u8]> {
    concat(&[b"program path ", configured, b" reached ", at, b": ", why])
}
