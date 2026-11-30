//! Read and replace the plain documents directory without following its entries
//! (temper/docs/design/domain/documents/README.md, 3).
use alloc::boxed::Box;
use skein_io::kernel::{self, Complete, Error, Fd, Kind, LONGEST_NAME, Op, OpenHow};
use skein_lib::{Buffer, Decimal, List, Map, bytes, usize_of};
use temper_worker_domain_checkout::{
    documents::{File, Invalid, Place},
    git,
    goal_plan::{self, Bounds, Why},
};

use super::{Action, Directories, close, count, fd, mkdir, open};
use crate::{Limits, sequence::Next};

const ENTRIES: usize = 16;
const FIRST_REFUSAL: u32 = goal_plan::FILES + 1;
const READ_CAP: u32 = goal_plan::FILE_BYTES + 1;

#[derive(Debug)]
pub(crate) struct Directory {
    phase: Phase,
    at: Place,
    parent: Option<Fd>,
    root: Option<Fd>,
    file: Option<Fd>,
    names: Map<Box<[u8]>, Kind>,
    files: List<File>,
    write: Option<Box<[File]>>,
    writing: bool,
    index: u32,
    name: Box<[u8]>,
    bytes: Buffer,
    bounds: Bounds,
    at_byte: u32,
    invalid: Option<Invalid>,
    failed: bool,
}

#[derive(Clone, Copy, Debug)]
enum Phase {
    Parent,
    Aside,
    Make,
    Directory,
    List,
    File,
    Read,
    Write,
    CloseFile,
    CloseDirectory,
    CloseParent,
}

impl Directory {
    pub fn new(at: Place, write: Option<Box<[File]>>) -> Self {
        Self {
            phase: Phase::Parent,
            at,
            parent: None,
            root: None,
            file: None,
            writing: write.is_some(),
            names: Map::with_capacity(FIRST_REFUSAL),
            files: List::with_capacity(goal_plan::FILES),
            write,
            index: 0,
            name: Box::new([]),
            bytes: Buffer::with_capacity(0),
            bounds: Bounds::empty(),
            at_byte: 0,
            invalid: None,
            failed: false,
        }
    }

    pub fn writing(&self) -> bool {
        self.writing
    }

    pub fn first(&self, dirs: &Directories) -> Action {
        Action::Run(open(
            dirs.workspaces.expect("workspace layout"),
            Decimal::of(self.at.workspace.raw()).as_bytes().into(),
            OpenHow::DirectoryNoFollow,
        ))
    }

    #[expect(
        clippy::too_many_lines,
        reason = "each documents filesystem phase drains its owned descriptor before ending"
    )]
    pub fn complete(&mut self, complete: Complete, dirs: &mut Directories, limits: &Limits, stop: bool) -> Action {
        let result = complete.result;
        match self.phase {
            Phase::Parent => {
                self.parent = fd(result).ok();
                self.failed = self.parent.is_none();
                if self.failed || stop {
                    return self.drain();
                }
                if self.write.is_some() {
                    self.phase = Phase::Aside;
                    return Action::Run(dirs.rename(self.parent.expect("workspace parent"), self.at.name.clone()));
                }
                self.open_directory()
            }
            Phase::Aside => {
                self.failed = result.is_err() && result != Err(Error::NotFound);
                if self.failed || stop {
                    return self.drain();
                }
                self.phase = Phase::Make;
                Action::Run(mkdir(self.parent.expect("workspace parent"), &self.at.name))
            }
            Phase::Make => {
                self.failed = result.is_err();
                if self.failed || stop {
                    return self.drain();
                }
                self.open_directory()
            }
            Phase::Directory => {
                self.root = fd(result).ok();
                self.failed = self.root.is_none();
                if self.failed || stop {
                    return self.drain();
                }
                if self.write.is_some() { self.next_write() } else { self.list() }
            }
            Phase::List => {
                if stop {
                    return self.drain();
                }
                let Ok(number) = count(result) else {
                    self.failed = true;
                    return self.drain();
                };
                if number == 0 {
                    return self.next_read();
                }
                let Op::List { entries, names, .. } = complete.kind else { unreachable!("listed documents") };
                for entry in entries.get(..usize_of(number)).expect("listed entry page") {
                    self.keep(entry.name(&names).expect("listed name"), entry.kind);
                }
                self.list()
            }
            Phase::File => {
                self.file = fd(result).ok();
                self.failed = self.file.is_none();
                if self.failed || stop {
                    return self.drain();
                }
                if self.write.is_some() { self.write_file() } else { self.read_file(limits) }
            }
            Phase::Read => {
                if stop {
                    return self.drain();
                }
                let Ok(number) = count(result) else {
                    self.failed = true;
                    return self.drain();
                };
                let Op::Read { buf, .. } = complete.kind else { unreachable!("read document") };
                let content = buf.get(..usize_of(number)).expect("read documents count");
                self.bytes.put(content).expect("read only remaining room");
                if number != 0 && self.bytes.room() != 0 {
                    return self.read_file(limits);
                }
                if let Some(why) = self.bounds.regular(&self.name, u64::from(self.bytes.len())) {
                    self.refuse(why);
                } else {
                    self.files
                        .push(File {
                            name: core::mem::replace(&mut self.name, Box::new([])),
                            bytes: self.bytes.to_boxed(),
                        })
                        .expect("bounds checked");
                }
                self.drain()
            }
            Phase::Write => {
                if stop {
                    return self.drain();
                }
                let Ok(number) = count(result) else {
                    self.failed = true;
                    return self.drain();
                };
                if number == 0 {
                    self.failed = true;
                    return self.drain();
                }
                self.at_byte = self.at_byte.checked_add(number).expect("bounded documents file");
                self.write_file()
            }
            Phase::CloseFile => {
                self.file = None;
                self.failed |= result.is_err();
                if self.failed || stop || self.invalid.is_some() {
                    return self.drain();
                }
                if self.write.is_some() {
                    self.index = self.index.checked_add(1).expect("bounded documents count");
                    self.next_write()
                } else {
                    self.next_read()
                }
            }
            Phase::CloseDirectory => {
                self.root = None;
                self.failed |= result.is_err();
                self.drain()
            }
            Phase::CloseParent => {
                self.parent = None;
                self.failed |= result.is_err();
                self.drain()
            }
        }
    }

    fn open_directory(&mut self) -> Action {
        self.phase = Phase::Directory;
        Action::Run(open(self.parent.expect("workspace parent"), self.at.name.clone(), OpenHow::DirectoryNoFollow))
    }

    fn list(&mut self) -> Action {
        self.phase = Phase::List;
        Action::Run(Op::List {
            fd: self.root.expect("documents directory"),
            entries: Box::new([kernel::Entry::BLANK; ENTRIES]),
            names: bytes::zeroed(ENTRIES.checked_mul(LONGEST_NAME).expect("directory page")),
        })
    }

    fn keep(&mut self, name: &[u8], kind: Kind) {
        // No valid listing reaches its 34th entry. Keep the smallest 33 even
        // when the filesystem doesn't return them in name order.
        if self.names.len() == FIRST_REFUSAL {
            let (last, _) = self.names.last().expect("full names");
            if last.as_ref() <= name {
                return;
            }
            let last = last.clone();
            self.names.remove(&last);
        }
        self.names.insert(name.into(), kind).expect("only the first 33 names");
    }

    fn next_read(&mut self) -> Action {
        let Some((name, kind)) = self.names.first() else { return self.drain() };
        self.name = name.clone();
        let kind = *kind;
        self.names.remove(&self.name);
        let why = match kind {
            Kind::File => goal_plan::regular_name(&self.name),
            Kind::Symlink => Some(Why::Link),
            Kind::Directory => Some(Why::Directory),
            Kind::Other => Some(Why::NotRegular),
        };
        if let Some(why) = why {
            self.refuse(why);
            return self.drain();
        }
        self.bytes = Buffer::with_capacity(READ_CAP);
        self.phase = Phase::File;
        Action::Run(open(self.root.expect("documents directory"), self.name.clone(), OpenHow::ReadNoFollow))
    }

    fn refuse(&mut self, why: Why) {
        self.invalid = Some(Invalid { name: core::mem::replace(&mut self.name, Box::new([])), why });
    }

    fn read_file(&mut self, limits: &Limits) -> Action {
        self.phase = Phase::Read;
        Action::Run(Op::Read {
            fd: self.file.expect("document open"),
            at: u64::from(self.bytes.len()),
            buf: bytes::zeroed(usize_of(self.bytes.room().min(limits.read_bytes))),
        })
    }

    fn next_write(&mut self) -> Action {
        let Some(file) = self.write.as_ref().expect("output snapshot").get(usize_of(self.index)) else {
            return self.drain();
        };
        self.phase = Phase::File;
        self.at_byte = 0;
        Action::Run(open(
            self.root.expect("documents directory"),
            file.name.clone(),
            OpenHow::CreateNoFollow { mode: Some(0o600) },
        ))
    }

    fn write_file(&mut self) -> Action {
        let file = self.write.as_ref().expect("output snapshot").get(usize_of(self.index)).expect("document to write");
        let remaining = file.bytes.get(usize_of(self.at_byte)..).expect("written prefix");
        if remaining.is_empty() {
            return self.drain();
        }
        self.phase = Phase::Write;
        Action::Run(Op::Write {
            fd: self.file.expect("document open"),
            at: u64::from(self.at_byte),
            bytes: remaining.into(),
            from: 0,
        })
    }

    fn drain(&mut self) -> Action {
        if let Some(fd) = self.file {
            self.phase = Phase::CloseFile;
            return close(fd);
        }
        if let Some(fd) = self.root {
            self.phase = Phase::CloseDirectory;
            return close(fd);
        }
        if let Some(fd) = self.parent {
            self.phase = Phase::CloseParent;
            return close(fd);
        }
        let done = if self.failed {
            git::Done::Failed { fault: git::Fault::Broken }
        } else if let Some(invalid) = self.invalid.take() {
            git::Done::InvalidDocuments(invalid)
        } else if let Some(files) = self.write.take() {
            git::Done::DocumentFiles { files }
        } else {
            git::Done::DocumentFiles { files: core::mem::replace(&mut self.files, List::with_capacity(0)).into_boxed() }
        };
        Action::Operation(Next::End(done))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skein_lib::Token;

    fn next(action: Action) -> Op {
        let Action::Run(op) = action else { panic!("documents kernel step: {action:?}") };
        op
    }

    fn completed(kind: Op, done: kernel::Done) -> Complete {
        Complete { op: Token::new(1), kind, result: Ok(done) }
    }

    #[test]
    fn documents_scan_refuses_the_first_sorted_link_without_opening_it() {
        let mut dirs = Directories::new(1);
        dirs.workspaces = Some(Fd::new(10));
        let limits = crate::testing::fixtures::limits();
        let mut scan = Directory::new(
            Place { workspace: Token::new(3), store: Token::new(2), name: b"notes".as_slice().into(), git: None },
            None,
        );
        let parent = Fd::new(11);
        let root = Fd::new(12);
        let open_parent = next(scan.first(&dirs));
        assert_eq!(open_parent, open(Fd::new(10), b"3".as_slice().into(), OpenHow::DirectoryNoFollow));
        let open_root =
            next(scan.complete(completed(open_parent, kernel::Done::Fd(parent)), &mut dirs, &limits, false));
        assert_eq!(open_root, open(parent, b"notes".as_slice().into(), OpenHow::DirectoryNoFollow));
        let mut listing = next(scan.complete(completed(open_root, kernel::Done::Fd(root)), &mut dirs, &limits, false));
        let Op::List { entries, names, .. } = &mut listing else { panic!("list documents") };
        for (to, from) in names.iter_mut().zip(b"z.mda.md") {
            *to = *from;
        }
        *entries.get_mut(0).expect("first entry") = kernel::Entry { kind: Kind::File, start: 0, len: 4 };
        *entries.get_mut(1).expect("second entry") = kernel::Entry { kind: Kind::Symlink, start: 4, len: 4 };
        let listing = next(scan.complete(completed(listing, kernel::Done::Count(2)), &mut dirs, &limits, false));
        let close_root = next(scan.complete(completed(listing, kernel::Done::Count(0)), &mut dirs, &limits, false));
        assert_eq!(close_root, Op::Close { fd: root }, "do not open or read the refused link");
        let close_parent = next(scan.complete(completed(close_root, kernel::Done::Nothing), &mut dirs, &limits, false));
        assert_eq!(close_parent, Op::Close { fd: parent });
        let end = scan.complete(completed(close_parent, kernel::Done::Nothing), &mut dirs, &limits, false);
        let Action::Operation(Next::End(git::Done::InvalidDocuments(invalid))) = end else {
            panic!("link refusal: {end:?}")
        };
        assert_eq!(invalid, Invalid { name: b"a.md".as_slice().into(), why: Why::Link });
    }
}
