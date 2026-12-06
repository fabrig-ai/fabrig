//! Plain chat directories below a held workspace (temper/docs/design/domain/copies/files.md, 2).
use alloc::boxed::Box;
use skein_io::kernel::{self, Complete, Error, Fd, Kind, LONGEST_NAME, Op, OpenHow};
use skein_lib::{Decimal, List, Writer, bytes, usize_of};
use temper_worker_domain_checkout::{
    files::{Done, Entry, Operation, PIECE_BYTES, Place},
    git,
};

use super::{Action, Directories, close, count, fd, mkdir, open};
use crate::sequence::Next;

const ENTRIES: usize = 32;

#[derive(Debug)]
pub(crate) struct Directory {
    at: Place,
    operation: Operation,
    phase: Phase,
    workspace: Option<Fd>,
    root: Option<Fd>,
    file: Option<Fd>,
    created: bool,
    entries: List<Entry>,
    content: Box<[u8]>,
    reading: Option<Writer>,
    position: u32,
    done: git::Done,
}

#[derive(Clone, Copy, Debug)]
enum Phase {
    Workspace,
    Make,
    Directory,
    Entry,
    List,
    Stat,
    Read,
    Write,
    Change,
    CloseFile,
    Cleanup,
    CloseDirectory,
    CloseWorkspace,
}

impl Directory {
    pub fn new(at: Place, operation: Operation) -> Self {
        Self {
            at,
            operation,
            phase: Phase::Workspace,
            workspace: None,
            root: None,
            file: None,
            created: false,
            entries: List::uncapped(),
            content: Box::new([]),
            reading: None,
            position: 0,
            done: git::Done::Succeeded,
        }
    }

    pub fn first(&self, dirs: &Directories) -> Action {
        Action::Run(open(
            dirs.workspaces.expect("workspace layout"),
            Decimal::of(self.at.workspace.raw()).as_bytes().into(),
            OpenHow::DirectoryNoFollow,
        ))
    }

    pub fn complete(&mut self, complete: Complete, read_bytes: u32, stop: bool) -> Action {
        let result = complete.result;
        match self.phase {
            Phase::Workspace => {
                self.workspace = fd(result).ok();
                let Some(workspace) = self.workspace else { return self.fail(stop) };
                if stop {
                    return self.fail(true);
                }
                if let Operation::Make = self.operation {
                    self.phase = Phase::Make;
                    Action::Run(mkdir(workspace, &self.at.directory))
                } else {
                    self.open_directory()
                }
            }
            Phase::Make => {
                if stop || (result.is_err() && result != Err(Error::Exists)) {
                    return self.fail(stop);
                }
                self.open_directory()
            }
            Phase::Directory => {
                self.root = fd(result).ok();
                let Some(root) = self.root else { return self.fail(stop) };
                if stop {
                    return self.fail(true);
                }
                self.in_directory(root)
            }
            Phase::Entry => {
                self.file = fd(result).ok();
                let Some(file) = self.file else { return self.fail(stop) };
                self.created = creates(&self.operation);
                if stop {
                    return self.fail(true);
                }
                if let Operation::Write { bytes, .. } = &mut self.operation {
                    self.content = core::mem::replace(bytes, Box::new([]));
                    if self.content.is_empty() { self.drain() } else { self.write() }
                } else {
                    self.phase = Phase::Stat;
                    Action::Run(Op::Stat { fd: file })
                }
            }
            Phase::List => self.listed(result, complete.kind, stop),
            Phase::Stat => self.statted(result, read_bytes, stop),
            Phase::Read => self.read_part(result, complete.kind, read_bytes, stop),
            Phase::Write => self.wrote(result, complete.kind, stop),
            Phase::Change => {
                // A rename or removal that won the race has happened.
                if result.is_ok() || (result == Err(Error::NotFound) && removing(&self.operation)) {
                    self.drain()
                } else {
                    self.fail(stop)
                }
            }
            Phase::CloseFile => {
                if self.created && stop {
                    return self.fail(true);
                }
                self.drain()
            }
            Phase::Cleanup | Phase::CloseDirectory | Phase::CloseWorkspace => self.drain(),
        }
    }

    fn open_directory(&mut self) -> Action {
        self.phase = Phase::Directory;
        Action::Run(open(
            self.workspace.expect("open workspace"),
            self.at.directory.clone(),
            OpenHow::DirectoryNoFollow,
        ))
    }

    fn in_directory(&mut self, root: Fd) -> Action {
        match &self.operation {
            Operation::Make => self.drain(),
            Operation::List => self.list(),
            Operation::Read { name, .. } => {
                self.phase = Phase::Entry;
                Action::Run(open(root, name.clone(), OpenHow::ReadNoFollow))
            }
            Operation::Write { name, offset, .. } => {
                self.phase = Phase::Entry;
                let how = if *offset == 0 { OpenHow::CreateNoFollow { mode: None } } else { OpenHow::WriteNoFollow };
                Action::Run(open(root, name.clone(), how))
            }
            Operation::Rename { from, to } => {
                self.phase = Phase::Change;
                Action::Run(Op::Rename {
                    from_dir: root,
                    from: from.clone(),
                    to_dir: root,
                    to: to.clone(),
                    no_replace: false,
                })
            }
            Operation::Remove { name } => {
                self.phase = Phase::Change;
                Action::Run(Op::Remove { dir: root, name: name.clone(), directory: false })
            }
        }
    }

    fn list(&mut self) -> Action {
        self.phase = Phase::List;
        Action::Run(Op::List {
            fd: self.root.expect("open directory"),
            entries: Box::new([kernel::Entry::BLANK; ENTRIES]),
            names: bytes::zeroed(ENTRIES.checked_mul(LONGEST_NAME).expect("directory page size")),
        })
    }

    fn listed(&mut self, result: Result<kernel::Done, Error>, kind: Op, stop: bool) -> Action {
        if stop {
            return self.fail(true);
        }
        let Ok(total) = count(result) else { return self.fail(false) };
        if total == 0 {
            let mut entries = core::mem::replace(&mut self.entries, List::uncapped()).into_boxed();
            entries.sort_unstable();
            self.done = git::Done::ChatFiles(Done::Listed(entries));
            return self.drain();
        }
        let Op::List { entries, names, .. } = kind else { unreachable!("list completion") };
        for entry in entries.get(..usize_of(total)).expect("the listed page") {
            let name = entry.name(&names).expect("the listed name");
            if name != b"." && name != b".." {
                self.entries
                    .push(Entry { name: name.into(), regular: entry.kind == Kind::File })
                    .expect("room for names on disk");
            }
        }
        self.list()
    }

    fn statted(&mut self, result: Result<kernel::Done, Error>, read_bytes: u32, stop: bool) -> Action {
        if stop {
            return self.fail(true);
        }
        let Ok(kernel::Done::Stat(stat)) = result else { return self.fail(false) };
        let Operation::Read { file_bytes, turn_bytes, .. } = self.operation else {
            unreachable!("stat before reading")
        };
        let why = if stat.kind != Kind::File {
            Done::NotRegular
        } else if stat.size > u64::from(file_bytes) {
            Done::TooLarge
        } else if let Some(left) = turn_bytes
            && stat.size <= u64::from(left)
        {
            self.reading = Some(Writer::new(usize_of(u32::try_from(stat.size).expect("checked file bound"))));
            return self.read(read_bytes);
        } else {
            Done::PastTurn
        };
        self.done = git::Done::ChatFiles(why);
        self.drain()
    }

    fn read(&mut self, read_bytes: u32) -> Action {
        self.phase = Phase::Read;
        let reader = self.reading.as_ref().expect("reading a checked file size");
        // The extra read detects growth (including an initially empty file).
        let room = if reader.room() == 0 { 1 } else { reader.room().min(usize_of(PIECE_BYTES.min(read_bytes))) };
        Action::Run(Op::Read {
            fd: self.file.expect("open entry"),
            at: u64::try_from(reader.written()).expect("within the file"),
            buf: bytes::zeroed(room),
        })
    }

    fn read_part(&mut self, result: Result<kernel::Done, Error>, kind: Op, read_bytes: u32, stop: bool) -> Action {
        if stop {
            return self.fail(true);
        }
        let Ok(total) = count(result) else { return self.fail(false) };
        if total == 0 {
            let reader = self.reading.take().expect("checked file size");
            if reader.room() != 0 {
                return self.fail(false);
            }
            self.done = git::Done::ChatFiles(Done::Read(reader.finish()));
            return self.drain();
        }
        let Op::Read { buf, .. } = kind else { unreachable!("read completion") };
        let bytes = buf.get(..usize_of(total)).expect("bytes read");
        if self.reading.as_mut().expect("checked file size").put(bytes).is_err() {
            return self.fail(false);
        }
        self.read(read_bytes)
    }

    fn write(&mut self) -> Action {
        let Operation::Write { offset, .. } = self.operation else { unreachable!("writing a received piece") };
        self.phase = Phase::Write;
        Action::Run(Op::Write {
            fd: self.file.expect("open temporary file"),
            bytes: core::mem::replace(&mut self.content, Box::new([])),
            from: self.position,
            at: u64::from(offset).checked_add(u64::from(self.position)).expect("offset within the file"),
        })
    }

    fn wrote(&mut self, result: Result<kernel::Done, Error>, kind: Op, stop: bool) -> Action {
        if stop {
            return self.fail(true);
        }
        let Ok(total) = count(result) else { return self.fail(false) };
        if total == 0 {
            return self.fail(false);
        }
        self.position = self.position.checked_add(total).expect("bytes written within the piece");
        let Op::Write { bytes, .. } = kind else { unreachable!("write completion") };
        if usize_of(self.position) < bytes.len() {
            self.content = bytes;
            return self.write();
        }
        self.drain()
    }

    fn fail(&mut self, stopped: bool) -> Action {
        self.done = git::Done::Failed { fault: if stopped { git::Fault::Cancelled } else { git::Fault::Broken } };
        self.drain()
    }

    fn drain(&mut self) -> Action {
        if let Some(file) = self.file.take() {
            self.phase = Phase::CloseFile;
            return close(file);
        }
        if self.created && self.done != git::Done::Succeeded {
            let Operation::Write { name, .. } = &self.operation else { unreachable!("created a temporary file") };
            self.created = false;
            self.phase = Phase::Cleanup;
            return Action::Run(Op::Remove {
                dir: self.root.expect("open directory"),
                name: name.clone(),
                directory: false,
            });
        }
        if let Some(root) = self.root.take() {
            self.phase = Phase::CloseDirectory;
            return close(root);
        }
        if let Some(workspace) = self.workspace.take() {
            self.phase = Phase::CloseWorkspace;
            return close(workspace);
        }
        Action::Operation(Next::End(core::mem::replace(&mut self.done, git::Done::Succeeded)))
    }
}

fn removing(operation: &Operation) -> bool {
    match operation {
        Operation::Remove { .. } => true,
        Operation::Make
        | Operation::List
        | Operation::Read { .. }
        | Operation::Write { .. }
        | Operation::Rename { .. } => false,
    }
}

fn creates(operation: &Operation) -> bool {
    match operation {
        Operation::Write { offset, .. } => *offset == 0,
        Operation::Make
        | Operation::List
        | Operation::Read { .. }
        | Operation::Rename { .. }
        | Operation::Remove { .. } => false,
    }
}
