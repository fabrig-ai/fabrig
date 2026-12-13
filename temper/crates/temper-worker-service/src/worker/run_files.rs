//! Scratch setup and disposal (temper/docs/design/domain/worker/reach.md, 5).
//! Each staged launch or retiring child owns one run directory and at most one
//! submission. Reaping puts the private directory in the worker's existing trash
//! for recursive removal; no path supplied by the agent is opened here.
use alloc::boxed::Box;
use skein_io::kernel::{Complete, Done, Error, Fd, Op, OpenHow, Submit};
use skein_lib::{Decimal, Map, Queue, Time, Token, bytes::concat};
use smith_host_protocol::ProcessEvent;

use super::reach::Plan;
use crate::worker_alone::GrantedPath;

#[derive(Debug)]
pub(super) struct Files {
    startup: Option<(Token, Startup)>,
    life: u64,
    parent: Option<Fd>,
    trash: Option<Fd>,
    runs: Map<Token, Run>,
    closing: Option<Token>,
}

#[derive(Clone, Copy, Debug)]
enum Startup {
    Trash,
    SetAside,
    Make,
    Open,
}

#[derive(Debug)]
struct Run {
    agent: Token,
    name: Box<[u8]>,
    phase: Phase,
    paths: Box<[GrantedPath]>,
}

#[derive(Debug)]
enum Phase {
    Make(Box<Starting>),
    Open(Box<Starting>),
    Scratch(Box<Starting>, Fd),
    Program(Box<Starting>, Fd),
    Close(Result<Box<Starting>, Error>),
    Running,
    Trash(ProcessEvent),
}

#[derive(Debug)]
pub(super) struct Starting {
    pub plan: Plan,
    pub run: u64,
    pub attempt: u64,
    pub deadline: Time,
}

pub(super) enum Outcome {
    Pending,
    Ready,
    Unavailable(Error),
    Spawn { owner: Token, agent: Token, start: Box<Starting> },
    End { event: ProcessEvent, unswept: Option<(Box<[u8]>, Error)>, set_aside: bool },
}

impl Files {
    pub fn new(slots: u32, life: u64) -> Self {
        Self { startup: None, life, parent: None, trash: None, runs: Map::with_capacity(slots), closing: None }
    }

    pub fn start(&mut self, root: Fd, owner: Token, below: &mut Queue<Submit>) {
        self.startup = Some((owner, Startup::Trash));
        below.push(Submit { op: owner, kind: open(root, b"trash") });
    }

    pub fn make(
        &mut self,
        owner: Token,
        agent: Token,
        name: Box<[u8]>,
        start: Box<Starting>,
        below: &mut Queue<Submit>,
    ) -> bool {
        let Some(parent) = self.parent else { return false };
        let kind = mkdir(parent, &name);
        self.runs
            .insert(owner, Run { agent, name, phase: Phase::Make(start), paths: Box::new([]) })
            .expect("one directory per hosted slot");
        below.push(Submit { op: owner, kind });
        true
    }

    pub fn rule_path(&self, owner: Token, index: u32) -> Option<&[u8]> {
        let at = usize::try_from(index).expect("a rule index fits a usize");
        Some(&self.runs.get(&owner)?.paths.get(at)?.path)
    }

    pub fn spawned(&mut self, owner: Token) {
        if let Some(run) = self.runs.get_mut(&owner) {
            run.paths = Box::new([]);
        }
    }

    pub fn retire(&mut self, agent: Token, event: ProcessEvent, below: &mut Queue<Submit>) -> Option<ProcessEvent> {
        let mut found = None;
        for (owner, run) in &self.runs {
            if run.agent == agent {
                found = Some(*owner);
                break;
            }
        }
        let Some(owner) = found else { return Some(event) };
        let run = self.runs.get_mut(&owner).expect("owned run directory");
        match &run.phase {
            Phase::Running => {}
            Phase::Make(_)
            | Phase::Open(_)
            | Phase::Scratch(..)
            | Phase::Program(..)
            | Phase::Close(_)
            | Phase::Trash(_) => {
                unreachable!("only a running agent can have a process terminal");
            }
        }
        run.phase = Phase::Trash(event);
        below.push(Submit {
            op: owner,
            kind: discard(self.parent.expect("held run parent"), self.trash.expect("held trash"), self.life, &run.name),
        });
        None
    }

    pub fn complete(
        &mut self,
        now: Time,
        root: Fd,
        stopping: bool,
        complete: Complete,
        below: &mut Queue<Submit>,
    ) -> Result<Outcome, Complete> {
        let owner = complete.op;
        if self.closing == Some(owner) {
            self.closing = None;
            return Ok(Outcome::Pending);
        }
        if let Some((pending, phase)) = self.startup
            && owner == pending
        {
            self.startup = None;
            return Ok(match self.prepare(root, owner, phase, complete.result, below) {
                Ok(outcome) => outcome,
                Err(error) => Outcome::Unavailable(error),
            });
        }
        let Some(mut run) = self.runs.remove(&owner) else { return Err(complete) };
        let Run { agent, name, phase, paths } = &mut run;
        let (next, kind) = match core::mem::replace(phase, Phase::Running) {
            Phase::Make(start) => match complete.result {
                Ok(_) => (Phase::Open(start), open(self.parent.expect("held run parent"), name)),
                Err(error) => return Ok(end(failed(*agent, error))),
            },
            Phase::Open(start) => match fd(complete.result) {
                Ok(dir) => (Phase::Scratch(start, dir), mkdir(dir, b"scratch")),
                Err(error) => (Phase::Trash(failed(*agent, error)), self.discard(name)),
            },
            Phase::Scratch(start, dir) => match complete.result {
                Ok(_) if start.plan.program_files => (Phase::Program(start, dir), mkdir(dir, b"program")),
                result => closing(start, dir, result),
            },
            Phase::Program(start, dir) => closing(start, dir, complete.result),
            Phase::Close(start) => {
                let event = match start {
                    Ok(start) if !stopping && now < start.deadline => {
                        let agent = *agent;
                        paths.clone_from(&start.plan.paths);
                        self.runs.insert(owner, run).expect("same directory slot");
                        return Ok(Outcome::Spawn { owner, agent, start });
                    }
                    Ok(_) => ProcessEvent::Unspawned {
                        agent: *agent,
                        exit: None,
                        detail: b"agent launch cancelled or expired preparing scratch".as_slice().into(),
                    },
                    Err(error) => failed(*agent, error),
                };
                (Phase::Trash(event), self.discard(name))
            }
            Phase::Trash(event) => {
                let unswept = match complete.result {
                    Err(error) if error != Error::NotFound => Some((concat(&[b"scratch/", name]), error)),
                    Ok(_) | Err(_) => None,
                };
                return Ok(Outcome::End { event, unswept, set_aside: complete.result.is_ok() });
            }
            Phase::Running => unreachable!("a running agent has no file operation pending"),
        };
        *phase = next;
        self.runs.insert(owner, run).expect("same directory slot");
        below.push(Submit { op: owner, kind });
        Ok(Outcome::Pending)
    }

    fn prepare(
        &mut self,
        root: Fd,
        owner: Token,
        phase: Startup,
        result: Result<Done, Error>,
        below: &mut Queue<Submit>,
    ) -> Result<Outcome, Error> {
        let (phase, kind) = match phase {
            Startup::Trash => {
                let trash = fd(result)?;
                self.trash = Some(trash);
                (Startup::SetAside, discard(root, trash, self.life, b"scratch"))
            }
            Startup::SetAside => {
                if result != Err(Error::NotFound) {
                    result?;
                }
                (Startup::Make, mkdir(root, b"scratch"))
            }
            Startup::Make => {
                result?;
                (Startup::Open, open(root, b"scratch"))
            }
            Startup::Open => {
                self.parent = Some(fd(result)?);
                return Ok(Outcome::Ready);
            }
        };
        self.startup = Some((owner, phase));
        below.push(Submit { op: owner, kind });
        Ok(Outcome::Pending)
    }

    fn discard(&self, name: &[u8]) -> Op {
        discard(self.parent.expect("held run parent"), self.trash.expect("held trash"), self.life, name)
    }

    pub fn idle(&self) -> bool {
        self.runs.is_empty() && self.startup.is_none()
    }

    pub fn closing(&self) -> bool {
        self.closing.is_some()
    }

    pub fn take_fd(&mut self) -> Option<Fd> {
        match self.parent.take() {
            Some(fd) => Some(fd),
            None => self.trash.take(),
        }
    }

    pub fn close_fd(&mut self, fd: Fd, owner: Token, below: &mut Queue<Submit>) {
        assert!(self.closing.is_none(), "one close at a time");
        self.closing = Some(owner);
        below.push(Submit { op: owner, kind: Op::Close { fd } });
    }
}

fn closing(start: Box<Starting>, dir: Fd, result: Result<Done, Error>) -> (Phase, Op) {
    let next = match result {
        Ok(_) => Ok(start),
        Err(error) => Err(error),
    };
    (Phase::Close(next), Op::Close { fd: dir })
}

fn fd(result: Result<Done, Error>) -> Result<Fd, Error> {
    match result {
        Ok(Done::Fd(fd)) => Ok(fd),
        Err(error) => Err(error),
        Ok(_) => unreachable!("open completion"),
    }
}

fn open(root: Fd, path: &[u8]) -> Op {
    Op::Open { root, path: path.into(), how: OpenHow::DirectoryNoFollow }
}

fn mkdir(dir: Fd, name: &[u8]) -> Op {
    Op::MakeDirectory { dir, name: name.into(), mode: 0o700 }
}

fn discard(from_dir: Fd, to_dir: Fd, life: u64, name: &[u8]) -> Op {
    let to = concat(&[b"scratch-", Decimal::of(life).as_bytes(), b"-", name]);
    Op::Rename { from_dir, from: name.into(), to_dir, to, no_replace: true }
}

fn end(event: ProcessEvent) -> Outcome {
    Outcome::End { event, unswept: None, set_aside: false }
}

#[expect(clippy::disallowed_macros, reason = "name the kernel failure in the agent's startup diagnostic")]
fn failed(agent: Token, error: Error) -> ProcessEvent {
    ProcessEvent::Unspawned {
        agent,
        exit: None,
        detail: alloc::format!("could not prepare agent scratch: {error:?}").into_bytes().into_boxed_slice(),
    }
}
