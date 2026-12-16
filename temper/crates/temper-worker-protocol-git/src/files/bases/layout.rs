//! What a restart keeps (temper/docs/design/protocol/git-bases.md, 5).
use super::{HEAD, HEAD_BYTES, Head, decode};
use crate::files::{Action, Directories, close, count, fd, open, page, read_buffer};
use crate::{Limits, invocation};
use alloc::boxed::Box;
use skein_io::kernel::{self, Error, Kind, Op, OpenHow};
use skein_lib::{Decimal, Intake, List, bytes, stream, usize_of};
use temper_worker_domain_checkout::bases;

const GIT_HEAD_BYTES: u32 = 65;

#[derive(Debug)]
pub(crate) struct Layout {
    phase: Phase,
    kept: List<bases::Kept>,
    name: Box<[u8]>,
    content: Intake,
    candidate: Option<Head>,
}

#[derive(Clone, Copy, Debug)]
enum Phase {
    List,
    File(File),
    Stat(File),
    Read(File),
    CloseFile { valid: bool, file: File },
    Directory(Directory),
    CloseDirectory(Directory),
    Aside,
}

#[derive(Clone, Copy, Debug)]
enum File {
    Head,
    GitHead,
}

impl File {
    fn name(self) -> &'static [u8] {
        match self {
            Self::Head => HEAD,
            Self::GitHead => b"git/HEAD",
        }
    }

    fn bound(self) -> u32 {
        match self {
            Self::Head => u32::try_from(HEAD_BYTES).expect("fixed head bound"),
            Self::GitHead => GIT_HEAD_BYTES,
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Directory {
    Tree,
    Git,
    Store,
}

impl Layout {
    pub fn new() -> Self {
        Self {
            phase: Phase::List,
            kept: List::uncapped(),
            name: Box::new([]),
            content: Intake::with_capacity(File::Head.bound().checked_add(1).expect("one byte past the head bound")),
            candidate: None,
        }
    }

    pub fn first(&self, dirs: &mut Directories, limits: &Limits) -> Action {
        let bases = dirs.bases.expect("bases open");
        let op = match self.phase {
            Phase::List => Op::List {
                fd: bases,
                entries: Box::new([kernel::Entry::BLANK]),
                names: bytes::zeroed(kernel::LONGEST_NAME),
            },
            Phase::File(file) => {
                open(bases, invocation::joined(&[&self.name, b"/", file.name()]), OpenHow::ReadNoFollow)
            }
            Phase::Stat(_) => Op::Stat { fd: dirs.mark_file.expect("base file open") },
            Phase::Read(file) => {
                let size = file.bound().checked_add(1).expect("one byte past the bound");
                let room = size.checked_sub(self.content.len()).expect("base file read bound");
                Op::Read {
                    fd: dirs.mark_file.expect("base file open"),
                    buf: bytes::zeroed(usize_of(room.min(limits.read_bytes))),
                    at: u64::from(self.content.len()),
                }
            }
            Phase::CloseFile { .. } | Phase::CloseDirectory(_) => {
                return close(dirs.mark_file.expect("base path open"));
            }
            Phase::Directory(Directory::Tree) => {
                open(bases, invocation::joined(&[&self.name, b"/tree"]), OpenHow::DirectoryNoFollow)
            }
            Phase::Directory(Directory::Git) => {
                open(bases, invocation::joined(&[&self.name, b"/git"]), OpenHow::DirectoryNoFollow)
            }
            Phase::Directory(Directory::Store) => {
                open(dirs.stores.expect("stores open"), self.name.clone(), OpenHow::DirectoryNoFollow)
            }
            Phase::Aside => dirs.rename(bases, self.name.clone()),
        };
        Action::Run(op)
    }

    pub fn complete(
        &mut self,
        complete: kernel::Complete,
        dirs: &mut Directories,
        limits: &Limits,
        stop: bool,
    ) -> Action {
        if stop {
            match self.phase {
                Phase::File(_) | Phase::Directory(_) => dirs.mark_file = fd(complete.result).ok(),
                Phase::CloseFile { .. } | Phase::CloseDirectory(_) => dirs.mark_file = None,
                Phase::List | Phase::Stat(_) | Phase::Read(_) | Phase::Aside => {}
            }
            return Action::Layout(Err(Error::Cancelled));
        }
        self.phase = match self.phase {
            Phase::List => {
                self.name = match page(complete) {
                    Ok(name) => name,
                    Err(error) => return Action::Layout(Err(error)),
                };
                if self.name.is_empty() {
                    let kept = core::mem::replace(&mut self.kept, List::uncapped());
                    return Action::BasesReady(kept.into_boxed());
                }
                if canonical(&self.name) { Phase::File(File::Head) } else { Phase::Aside }
            }
            Phase::File(file) => {
                dirs.mark_file = fd(complete.result).ok();
                if dirs.mark_file.is_some() { Phase::Stat(file) } else { Phase::Aside }
            }
            Phase::Stat(file) => {
                if let Ok(kernel::Done::Stat(stat)) = complete.result
                    && stat.kind == Kind::File
                    && stat.size <= u64::from(file.bound())
                {
                    Phase::Read(file)
                } else {
                    Phase::CloseFile { valid: false, file }
                }
            }
            Phase::Read(file) => self.read(complete, file),
            Phase::CloseFile { valid, file } => {
                dirs.mark_file = None;
                if valid && complete.result.is_ok() {
                    match file {
                        File::Head => Phase::File(File::GitHead),
                        File::GitHead => Phase::Directory(Directory::Tree),
                    }
                } else {
                    Phase::Aside
                }
            }
            Phase::Directory(directory) => {
                dirs.mark_file = fd(complete.result).ok();
                if dirs.mark_file.is_some() { Phase::CloseDirectory(directory) } else { Phase::Aside }
            }
            Phase::CloseDirectory(directory) => {
                dirs.mark_file = None;
                if complete.result.is_err() { Phase::Aside } else { self.checked(directory) }
            }
            Phase::Aside => {
                if let Err(error) = complete.result
                    && error != Error::NotFound
                {
                    return Action::Layout(Err(error));
                }
                self.content.clear();
                self.candidate = None;
                Phase::List
            }
        };
        self.first(dirs, limits)
    }

    fn read(&mut self, complete: kernel::Complete, file: File) -> Phase {
        let Ok(n) = count(complete.result) else {
            return Phase::CloseFile { valid: false, file };
        };
        if n == 0 {
            let input = self.content.meet(stream::Read::Fill(self.content.len())).expect("full file received");
            let valid = match file {
                File::Head => {
                    self.candidate = decode(&self.name, &input);
                    self.candidate.is_some()
                }
                File::GitHead => self.candidate.as_ref().expect("head file accepted").git_head == input,
            };
            return Phase::CloseFile { valid, file };
        }
        let buf = read_buffer(complete.kind);
        let data = buf.get(..usize_of(n)).expect("kernel read count");
        self.content.append(data).expect("bounded file read");
        if self.content.len() > file.bound() { Phase::CloseFile { valid: false, file } } else { Phase::Read(file) }
    }

    fn checked(&mut self, directory: Directory) -> Phase {
        match directory {
            Directory::Tree => Phase::Directory(Directory::Git),
            Directory::Git => Phase::Directory(Directory::Store),
            Directory::Store => {
                let head = self.candidate.take().expect("head and directories accepted");
                self.kept.push(head.kept).expect("kept bases grow with the listing");
                Phase::List
            }
        }
    }
}

fn canonical(name: &[u8]) -> bool {
    if let Some(raw) = bytes::decimal(name) { Decimal::of(raw).as_bytes() == name } else { false }
}
