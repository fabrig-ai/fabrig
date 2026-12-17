//! Paths, records and file operations for a repository's base (temper/docs/design/protocol/git-bases.md, 1–5).
use super::{Action, Directories, close, fd, mkdir, objects::WriteFile, open};
use crate::{invocation, sequence::Next};
use alloc::boxed::Box;
use skein_io::kernel::{self, Error, Fd, Op, OpenHow};
use skein_lib::{Decimal, Token, bytes};
use temper_worker_domain_checkout::{bases, git};

mod layout;
pub(crate) use layout::Layout;

pub(crate) const PROBE: &[u8] = b"warming/probe";
pub(crate) const PROBE_CLONE: &[u8] = b"warming/probe-clone";
const HEAD: &[u8] = b"head";
const VERSION: &[u8] = b"temper-base 1\n";
const HEAD_BYTES: usize = 4096;

fn name(base: Token) -> Box<[u8]> {
    Box::from(Decimal::of(base.raw()).as_bytes())
}

pub(crate) fn kept_dir(base: Token) -> Box<[u8]> {
    invocation::joined(&[b"bases/", Decimal::of(base.raw()).as_bytes()])
}

pub(crate) fn directory(base: Token) -> Box<[u8]> {
    invocation::joined(&[b"warming/", Decimal::of(base.raw()).as_bytes()])
}

pub(crate) fn git_dir(base: Token) -> Box<[u8]> {
    invocation::joined(&[&directory(base), b"/git"])
}

pub(crate) fn tree(base: Token) -> Box<[u8]> {
    invocation::joined(&[&directory(base), b"/tree"])
}

pub(super) fn alternates(base: Token, next: Next) -> WriteFile {
    let path = invocation::joined(&[&git_dir(base), b"/objects/info/alternates"]);
    let content = invocation::joined(&[b"../../../../", &invocation::store_dir(base), b"/objects\n"]);
    WriteFile::create(path, content, next)
}

fn remote_ok(remote: &[u8]) -> bool {
    !remote.is_empty() && !remote.contains(&b'\n') && !remote.contains(&0)
}

fn encode(remote: &[u8], head: git::Commit, when: u64) -> Option<Box<[u8]>> {
    let head = invocation::hex(head);
    let digits = Decimal::of(when);
    let size = VERSION
        .len()
        .checked_add(remote.len())?
        .checked_add(head.len())?
        .checked_add(digits.as_bytes().len())?
        .checked_add(3)?;
    if size > HEAD_BYTES || !remote_ok(remote) {
        return None;
    }
    Some(invocation::joined(&[VERSION, remote, b"\n", &head, b"\n", digits.as_bytes(), b"\n"]))
}

#[derive(Debug)]
struct Head {
    kept: bases::Kept,
    git_head: Box<[u8]>,
}

fn decode(name: &[u8], content: &[u8]) -> Option<Head> {
    if content.len() > HEAD_BYTES {
        return None;
    }
    let content = content.strip_prefix(VERSION)?;
    let (remote, after) = line(content)?;
    let (hex, when) = line(after)?;
    let when = bytes::decimal(when.strip_suffix(b"\n")?)?;
    let head = invocation::object(hex)?;
    if !remote_ok(remote) || Decimal::of(remote_token(remote).raw()).as_bytes() != name {
        return None;
    }
    Some(Head {
        kept: bases::Kept { remote: Box::from(remote), head, when },
        git_head: invocation::joined(&[hex, b"\n"]),
    })
}

fn line(input: &[u8]) -> Option<(&[u8], &[u8])> {
    let end = bytes::find(input, b"\n")?;
    let before = input.get(..end)?;
    let after = input.get(end.checked_add(1)?..)?;
    Some((before, after))
}

fn remote_token(remote: &[u8]) -> Token {
    let digest = skein_lib::sha256::digest(remote);
    Token::new(u64::from_be_bytes(*digest.first_chunk::<8>().expect("SHA-256 has eight bytes")))
}

#[derive(Debug)]
pub(crate) struct Prepare {
    name: Box<[u8]>,
    next: Option<Box<Next>>,
    phase: PreparePhase,
}

#[derive(Debug)]
enum PreparePhase {
    Aside { make: bool },
    Make,
    Open,
    Home { dir: Fd },
    Close { failed: bool },
}

impl Prepare {
    pub fn new(base: Token, next: Next, make: bool) -> Self {
        Self { name: name(base), next: Some(Box::new(next)), phase: PreparePhase::Aside { make } }
    }

    pub fn first(&self, dirs: &mut Directories) -> Action {
        Action::Run(dirs.rename(dirs.warming.expect("warming open"), self.name.clone()))
    }

    pub fn complete(&mut self, result: Result<kernel::Done, Error>, dirs: &Directories, stop: bool) -> Action {
        let warming = dirs.warming.expect("warming open");
        match self.phase {
            PreparePhase::Aside { make } => {
                if stop || !moved(&result) {
                    return broken();
                }
                if make {
                    self.phase = PreparePhase::Make;
                    Action::Run(mkdir(warming, &self.name))
                } else {
                    self.end()
                }
            }
            PreparePhase::Make => {
                if stop || result.is_err() {
                    return broken();
                }
                self.phase = PreparePhase::Open;
                Action::Run(open(warming, self.name.clone(), OpenHow::DirectoryNoFollow))
            }
            PreparePhase::Open => {
                let Ok(dir) = fd(result) else { return broken() };
                if stop {
                    return self.close(dir, true);
                }
                self.phase = PreparePhase::Home { dir };
                Action::Run(mkdir(dir, b"home"))
            }
            PreparePhase::Home { dir } => self.close(dir, stop || result.is_err()),
            PreparePhase::Close { failed } => {
                if failed || stop || result.is_err() {
                    broken()
                } else {
                    self.end()
                }
            }
        }
    }

    fn close(&mut self, dir: Fd, failed: bool) -> Action {
        self.phase = PreparePhase::Close { failed };
        close(dir)
    }

    fn end(&mut self) -> Action {
        Action::Operation(*self.next.take().expect("prepared once"))
    }
}

#[derive(Debug)]
pub(crate) struct Place {
    name: Box<[u8]>,
    content: Option<Box<[u8]>>,
    phase: PlacePhase,
}

#[derive(Debug)]
enum PlacePhase {
    Open,
    Remove { dir: Fd },
    Write { dir: Fd, file: WriteFile },
    Close { failed: bool },
    Old,
    Publish,
}

impl Place {
    pub fn new(base: Token, remote: &[u8], head: git::Commit, when: u64) -> Self {
        let content =
            if remote.len() <= HEAD_BYTES && remote_token(remote) == base { encode(remote, head, when) } else { None };
        Self { name: name(base), content, phase: PlacePhase::Open }
    }

    pub fn first(&self, dirs: &Directories) -> Action {
        if self.content.is_none() {
            return broken();
        }
        Action::Run(open(dirs.warming.expect("warming open"), self.name.clone(), OpenHow::DirectoryNoFollow))
    }

    pub fn complete(&mut self, result: Result<kernel::Done, Error>, dirs: &mut Directories, stop: bool) -> Action {
        match &mut self.phase {
            PlacePhase::Open => {
                let Ok(dir) = fd(result) else { return broken() };
                if stop {
                    return self.close(dir, true);
                }
                self.phase = PlacePhase::Remove { dir };
                Action::Run(Op::Remove { dir, name: Box::from(HEAD), directory: false })
            }
            PlacePhase::Remove { dir } => {
                let dir = *dir;
                if stop || !moved(&result) {
                    return self.close(dir, true);
                }
                let content = self.content.take().expect("measured head");
                let file = WriteFile::create(Box::from(HEAD), content, Next::End(git::Done::Succeeded));
                let action = file.first_at(dir);
                self.phase = PlacePhase::Write { dir, file };
                action
            }
            PlacePhase::Write { dir, file } => {
                let dir = *dir;
                match file.complete(result, dir, stop) {
                    Action::Run(op) => Action::Run(op),
                    Action::Operation(next) => self.close(dir, next != Next::End(git::Done::Succeeded)),
                    Action::Layout(_) | Action::BasesReady(_) | Action::Swept { .. } | Action::Closed => {
                        unreachable!("head write is an operation file task")
                    }
                }
            }
            PlacePhase::Close { failed } => {
                if *failed || stop || result.is_err() {
                    return broken();
                }
                self.phase = PlacePhase::Old;
                Action::Run(dirs.rename(dirs.bases.expect("bases open"), self.name.clone()))
            }
            PlacePhase::Old => {
                if !moved(&result) {
                    return broken();
                }
                self.phase = PlacePhase::Publish;
                Action::Run(Op::Rename {
                    from_dir: dirs.warming.expect("warming open"),
                    from: self.name.clone(),
                    to_dir: dirs.bases.expect("bases open"),
                    to: self.name.clone(),
                    no_replace: true,
                })
            }
            PlacePhase::Publish => {
                if result.is_ok() {
                    succeeded()
                } else {
                    broken()
                }
            }
        }
    }

    pub fn moving(&self) -> bool {
        match self.phase {
            PlacePhase::Old | PlacePhase::Publish => true,
            PlacePhase::Open | PlacePhase::Remove { .. } | PlacePhase::Write { .. } | PlacePhase::Close { .. } => false,
        }
    }

    fn close(&mut self, dir: Fd, failed: bool) -> Action {
        self.phase = PlacePhase::Close { failed };
        close(dir)
    }
}

#[derive(Debug)]
pub(crate) struct Aside {
    phase: AsidePhase,
    name: Box<[u8]>,
    failed: bool,
}

#[derive(Debug)]
enum AsidePhase {
    Base,
    Warming,
    Probe,
    ProbeClone,
}

impl Aside {
    pub fn base(base: Token, retire: bool) -> Self {
        Self { phase: if retire { AsidePhase::Base } else { AsidePhase::Warming }, name: name(base), failed: false }
    }

    pub fn probe() -> Self {
        Self { phase: AsidePhase::Probe, name: Box::new([]), failed: false }
    }

    pub fn first(&self, dirs: &mut Directories) -> Action {
        let warming = dirs.warming.expect("warming open");
        Action::Run(match self.phase {
            AsidePhase::Base => dirs.rename(dirs.bases.expect("bases open"), self.name.clone()),
            AsidePhase::Warming => dirs.rename(warming, self.name.clone()),
            AsidePhase::Probe => dirs.rename(warming, Box::from(PROBE.strip_prefix(b"warming/").expect("probe path"))),
            AsidePhase::ProbeClone => {
                dirs.rename(warming, Box::from(PROBE_CLONE.strip_prefix(b"warming/").expect("probe path")))
            }
        })
    }

    pub fn complete(&mut self, result: Result<kernel::Done, Error>, dirs: &mut Directories, stop: bool) -> Action {
        self.failed |= !moved(&result);
        if stop {
            return broken();
        }
        self.phase = match self.phase {
            AsidePhase::Base => AsidePhase::Warming,
            AsidePhase::Probe => AsidePhase::ProbeClone,
            AsidePhase::Warming | AsidePhase::ProbeClone => {
                return if self.failed { broken() } else { succeeded() };
            }
        };
        self.first(dirs)
    }
}

fn moved(result: &Result<kernel::Done, Error>) -> bool {
    result.is_ok() || *result == Err(Error::NotFound)
}

fn succeeded() -> Action {
    Action::Operation(Next::End(git::Done::Succeeded))
}

fn broken() -> Action {
    Action::Operation(Next::End(git::Done::Failed { fault: git::Fault::Broken }))
}

#[cfg(test)]
mod tests;
