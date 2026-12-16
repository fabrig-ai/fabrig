//! Shared objects and private workspace references (protocol/git-operations.md, 1.1–1.3 and 1.11).
#[cfg(test)]
mod tests;
use super::{Action, Directories, close, fd, mkdir, open};
use crate::{
    Settings,
    invocation::{self, Command},
    sequence::Next,
};
use alloc::boxed::Box;
use skein_io::kernel::{Done, Error, Fd, Op, OpenHow};
use skein_lib::{Decimal, Token};
use temper_worker_domain_checkout::git;
fn broken() -> Action {
    Action::Operation(Next::End(git::Done::Failed { fault: git::Fault::Broken }))
}
fn name(token: Token) -> Box<[u8]> {
    Box::from(Decimal::of(token.raw()).as_bytes())
}
#[derive(Debug)]
pub(crate) struct Make {
    workspace: Box<[u8]>,
    stores: Box<[Token]>,
    index: usize,
    phase: MakePhase,
    fd: Option<Fd>,
    failed: bool,
}
#[derive(Debug)]
enum MakePhase {
    Aside,
    AsideGitdirs,
    Create,
    CreateGitdirs,
    Open,
    Move,
    Close,
}
impl Make {
    pub fn new(workspace: Token, stores: Box<[Token]>) -> Self {
        Self { workspace: name(workspace), stores, index: 0, phase: MakePhase::Aside, fd: None, failed: false }
    }
    pub fn first(&self, dirs: &mut Directories) -> Action {
        Action::Run(dirs.rename(dirs.workspaces.expect("layout"), self.workspace.clone()))
    }
    fn next(&mut self, settings: &Settings, stop: bool) -> Action {
        if self.failed {
            return broken();
        }
        let Some(store) = self.stores.get(self.index) else {
            return Action::Operation(Next::End(git::Done::Succeeded));
        };
        if stop {
            return broken();
        }
        self.phase = MakePhase::Open;
        Action::Run(open(
            settings.root,
            invocation::joined(&[b"stores/", &name(*store), b"/refs/temper"]),
            OpenHow::DirectoryNoFollow,
        ))
    }
    pub fn complete(
        &mut self,
        result: Result<Done, Error>,
        dirs: &mut Directories,
        settings: &Settings,
        stop: bool,
    ) -> Action {
        match self.phase {
            MakePhase::Aside => {
                if result.is_err() && result != Err(Error::NotFound) {
                    return broken();
                }
                if stop {
                    return broken();
                }
                self.phase = MakePhase::AsideGitdirs;
                Action::Run(dirs.rename(dirs.gitdirs.expect("layout"), self.workspace.clone()))
            }
            MakePhase::AsideGitdirs => {
                if (result.is_err() && result != Err(Error::NotFound)) || stop {
                    return broken();
                }
                self.phase = MakePhase::Create;
                Action::Run(mkdir(dirs.workspaces.expect("layout"), &self.workspace))
            }
            MakePhase::Create => {
                if result.is_err() || stop {
                    return broken();
                }
                self.phase = MakePhase::CreateGitdirs;
                Action::Run(mkdir(dirs.gitdirs.expect("layout"), &self.workspace))
            }
            MakePhase::CreateGitdirs => {
                if result.is_err() {
                    return broken();
                }
                self.next(settings, stop)
            }
            MakePhase::Open => {
                if result == Err(Error::NotFound) {
                    self.index = self.index.checked_add(1).expect("spec length");
                    return self.next(settings, stop);
                }
                let Ok(fd) = fd(result) else {
                    return broken();
                };
                self.fd = Some(fd);
                if stop {
                    self.phase = MakePhase::Close;
                    return close(fd);
                }
                self.phase = MakePhase::Move;
                Action::Run(dirs.rename(fd, self.workspace.clone()))
            }
            MakePhase::Move => {
                self.failed = result.is_err() && result != Err(Error::NotFound);
                self.phase = MakePhase::Close;
                close(self.fd.expect("reference directory"))
            }
            MakePhase::Close => {
                self.fd = None;
                self.failed |= result.is_err();
                self.index = self.index.checked_add(1).expect("spec length");
                self.next(settings, stop)
            }
        }
    }
}
#[derive(Debug)]
pub(crate) struct Store {
    token: Token,
    temporary: Box<[u8]>,
    remote: Box<[u8]>,
    phase: StorePhase,
    done: Box<git::Done>,
}
#[derive(Debug)]
enum StorePhase {
    Aside(Token),
    AsideBase(Token),
    AsideWarming { token: Token, failed: bool },
    Find,
    Close(Fd),
    Create,
    Install,
    Discard,
}
impl Store {
    pub fn new(store: Token, aside: Option<Token>, remote: Box<[u8]>) -> Self {
        let phase = match aside {
            Some(aside) => StorePhase::Aside(aside),
            None => StorePhase::Find,
        };
        Self { token: store, temporary: Box::new([]), remote, phase, done: Box::new(git::Done::Succeeded) }
    }
    pub fn install(store: Token, directory: &[u8], done: Box<git::Done>) -> Self {
        let phase = if *done == git::Done::Succeeded { StorePhase::Install } else { StorePhase::Discard };
        Self {
            token: store,
            temporary: Box::from(directory.strip_prefix(b"making/").expect("store path")),
            remote: Box::new([]),
            phase,
            done,
        }
    }
    pub fn settling_aside(&self) -> bool {
        match self.phase {
            StorePhase::AsideBase(_) | StorePhase::AsideWarming { .. } => true,
            StorePhase::Aside(_)
            | StorePhase::Find
            | StorePhase::Close(_)
            | StorePhase::Create
            | StorePhase::Install
            | StorePhase::Discard => false,
        }
    }
    pub fn first(&self, dirs: &mut Directories) -> Action {
        let stores = dirs.stores.expect("layout");
        Action::Run(match self.phase {
            StorePhase::Aside(aside) => dirs.rename(stores, name(aside)),
            StorePhase::AsideBase(aside) => dirs.rename(dirs.bases.expect("layout"), name(aside)),
            StorePhase::AsideWarming { token, .. } => dirs.rename(dirs.warming.expect("layout"), name(token)),
            StorePhase::Find => open(stores, name(self.token), OpenHow::DirectoryNoFollow),
            StorePhase::Close(fd) => Op::Close { fd },
            StorePhase::Create => mkdir(dirs.making.expect("layout"), &self.temporary),
            StorePhase::Install => Op::Rename {
                from_dir: dirs.making.expect("layout"),
                from: self.temporary.clone(),
                to_dir: stores,
                to: name(self.token),
                no_replace: true,
            },
            StorePhase::Discard => dirs.rename(dirs.making.expect("layout"), self.temporary.clone()),
        })
    }
    pub fn complete(&mut self, result: Result<Done, Error>, dirs: &mut Directories, stop: bool) -> Action {
        match self.phase {
            StorePhase::Aside(token) => {
                if aside_failed(result) {
                    return broken();
                }
                self.phase = StorePhase::AsideBase(token);
                self.first(dirs)
            }
            StorePhase::AsideBase(token) => {
                self.phase = StorePhase::AsideWarming { token, failed: aside_failed(result) };
                self.first(dirs)
            }
            StorePhase::AsideWarming { failed, .. } => {
                if stop || failed || aside_failed(result) {
                    return broken();
                }
                self.phase = StorePhase::Find;
                self.first(dirs)
            }
            StorePhase::Find => match fd(result) {
                Ok(fd) => {
                    self.phase = StorePhase::Close(fd);
                    self.first(dirs)
                }
                Err(Error::NotFound) => {
                    if stop {
                        return broken();
                    }
                    self.temporary = temporary(dirs);
                    self.phase = StorePhase::Create;
                    self.first(dirs)
                }
                Err(_) => broken(),
            },
            StorePhase::Close(_) => {
                if result.is_err() || stop {
                    return broken();
                }
                Action::Operation(Next::End(git::Done::Succeeded))
            }
            StorePhase::Create => {
                if result.is_err() {
                    return broken();
                }
                if stop {
                    *self.done = git::Done::Failed { fault: git::Fault::Broken };
                    self.phase = StorePhase::Discard;
                    return self.first(dirs);
                }
                Action::Operation(Next::Run(Command::Store {
                    directory: invocation::joined(&[b"making/", &self.temporary]),
                    remote: self.remote.clone(),
                }))
            }
            StorePhase::Install => {
                if result.is_ok() {
                    return Action::Operation(Next::End(git::Done::Succeeded));
                }
                if result != Err(Error::Exists) {
                    *self.done = git::Done::Failed { fault: git::Fault::Broken };
                }
                self.phase = StorePhase::Discard;
                self.first(dirs)
            }
            StorePhase::Discard => {
                if result.is_err() {
                    return broken();
                }
                Action::Operation(Next::End(*self.done.clone()))
            }
        }
    }
}
/// A kept work tree is taken on without opening anything in its run's directory
/// (protocol/git.status.md, Departs on 2, 4).
#[derive(Debug)]
pub(crate) struct Look {
    directory: Box<[u8]>,
    closing: bool,
    stopped: bool,
}
impl Look {
    pub fn new(directory: Box<[u8]>) -> Self {
        Self { directory, closing: false, stopped: false }
    }
    pub fn first(&self, settings: &Settings) -> Action {
        Action::Run(open(settings.root, self.directory.clone(), OpenHow::DirectoryNoFollow))
    }
    pub fn complete(&mut self, result: Result<Done, Error>, stop: bool) -> Action {
        self.stopped |= stop;
        if self.closing {
            return if result.is_err() || self.stopped {
                broken()
            } else {
                Action::Operation(Next::Run(Command::Format))
            };
        }
        match fd(result) {
            Ok(fd) => {
                self.closing = true;
                close(fd)
            }
            Err(Error::NotFound) if !self.stopped => Action::Operation(Next::End(git::Done::Looked { holds: false })),
            Err(_) => broken(),
        }
    }
}

#[derive(Debug)]
pub(crate) struct WriteFile {
    path: Box<[u8]>,
    bytes: Box<[u8]>,
    next: Option<Box<Next>>,
    fd: Option<Fd>,
    written: u32,
    mode: WriteMode,
    phase: WritePhase,
}
#[derive(Debug)]
enum WriteMode {
    Create,
    Replace,
    CopyAlternates,
}
#[derive(Debug)]
enum WritePhase {
    Open,
    Write,
    Truncate,
    Close { failed: bool },
}
impl WriteFile {
    pub fn alternates(
        at: &git::Place,
        store: Token,
        remote: Box<[u8]>,
        format: invocation::Format,
        copied: bool,
    ) -> Self {
        let path = invocation::joined(&[&invocation::git_dir(at), b"/objects/info/alternates"]);
        let bytes = invocation::joined(&[b"../../../../stores/", &name(store), b"/objects\n"]);
        let mode = if copied { WriteMode::CopyAlternates } else { WriteMode::Create };
        Self::new(path, bytes, Next::Run(Command::Remote { remote, format }), mode)
    }
    pub fn create(path: Box<[u8]>, bytes: Box<[u8]>, next: Next) -> Self {
        Self::new(path, bytes, next, WriteMode::Create)
    }
    pub fn replace(path: Box<[u8]>, bytes: Box<[u8]>, next: Next) -> Self {
        Self::new(path, bytes, next, WriteMode::Replace)
    }
    fn new(path: Box<[u8]>, bytes: Box<[u8]>, next: Next, mode: WriteMode) -> Self {
        Self { path, bytes, next: Some(Box::new(next)), fd: None, written: 0, mode, phase: WritePhase::Open }
    }
    pub fn first(&self, settings: &Settings) -> Action {
        self.first_at(settings.root)
    }
    pub fn first_at(&self, root: Fd) -> Action {
        let how = match self.mode {
            WriteMode::Create => OpenHow::CreateNoFollow { mode: Some(0o600) },
            WriteMode::Replace | WriteMode::CopyAlternates => OpenHow::WriteNoFollow,
        };
        Action::Run(open(root, self.path.clone(), how))
    }
    pub fn complete(&mut self, result: Result<Done, Error>, root: Fd, stop: bool) -> Action {
        let failed = match self.phase {
            WritePhase::Open => {
                if result == Err(Error::NotFound)
                    && !stop
                    && let WriteMode::CopyAlternates = self.mode
                {
                    self.mode = WriteMode::Create;
                    return self.first_at(root);
                }
                let Ok(fd) = fd(result) else { return broken() };
                self.fd = Some(fd);
                false
            }
            WritePhase::Write => match super::count(result) {
                Ok(0) | Err(_) => true,
                Ok(count) => {
                    self.written = self.written.checked_add(count).expect("bounded file length");
                    false
                }
            },
            WritePhase::Truncate => return self.close(stop || result.is_err()),
            WritePhase::Close { failed } => {
                self.fd = None;
                return if failed || result.is_err() || stop {
                    broken()
                } else {
                    Action::Operation(*self.next.take().expect("file written once"))
                };
            }
        };
        if stop || failed {
            return self.close(true);
        }
        let fd = self.fd.expect("file opened");
        if skein_lib::usize_of(self.written) == self.bytes.len() {
            if let WriteMode::Replace | WriteMode::CopyAlternates = self.mode {
                self.phase = WritePhase::Truncate;
                return Action::Run(Op::Truncate { fd, length: u64::from(self.written) });
            }
            return self.close(false);
        }
        self.phase = WritePhase::Write;
        Action::Run(Op::Write { fd, bytes: self.bytes.clone(), from: self.written, at: u64::from(self.written) })
    }
    fn close(&mut self, failed: bool) -> Action {
        self.phase = WritePhase::Close { failed };
        close(self.fd.expect("file opened"))
    }
}

fn aside_failed(result: Result<Done, Error>) -> bool {
    result.is_err() && result != Err(Error::NotFound)
}

fn temporary(dirs: &mut Directories) -> Box<[u8]> {
    let result = Box::from(Decimal::of(dirs.serial).as_bytes());
    dirs.serial = dirs.serial.checked_add(1).expect("serial lifetime");
    result
}
