//! A git process reads and changes the fake machine through kernel operations.
use crate::answer::{explicit_path, path};
use crate::{Answer, Checked, Refusal, Transport, answer, check};
use skein_fake_checkout::{Checkout, Kind};
use skein_io::kernel::{self as k, Complete, Done, Exit, Fd, Op, OpenHow, Submit};
use skein_lib::{Queue, Time, Token, Wall};
use skein_shell::Host;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use temper_worker_protocol_git::{
    documents::Step as Documents,
    history::Step as History,
    invocation::{Command, CopyCommand},
};

#[derive(Debug)]
enum Job {
    Metadata(Vec<u8>),
    Scan(Vec<u8>, Option<&'static [u8]>),
    List(Vec<u8>, Fd, Option<&'static [u8]>),
    ReadOpen(Vec<u8>),
    Read(Vec<u8>, Fd, Vec<u8>),
    Input(Fd),
    Make(Vec<u8>),
    Remove(Vec<u8>, bool),
    WriteOpen(Vec<u8>, Vec<u8>, bool),
    Truncate(Fd, Vec<u8>),
    Write(Fd, Box<[u8]>, u32),
    Pipe(Fd, Box<[u8]>, u32),
    Close(Fd),
    Socket(Op),
}
#[derive(Debug)]
enum Pending {
    Socket,
    Metadata(Vec<u8>),
    Scan(Vec<u8>, Option<&'static [u8]>),
    List(Vec<u8>, Fd, Option<&'static [u8]>),
    ReadOpen(Vec<u8>),
    Read(Vec<u8>, Fd, Vec<u8>),
    Input(Fd),
    Parent(Box<Job>),
    ParentAction(Fd),
    WriteOpen(Vec<u8>),
    Truncate(Fd, Vec<u8>),
    Write(Fd),
    Pipe(Fd),
    Close(Fd),
}
/// Descriptors lent to one invocation; the program closes all of them.
#[derive(Debug)]
pub struct Start {
    /// The root beneath which working-tree paths are resolved.
    pub root: Fd,
    /// Child pipe numbers paired with the program's descriptors.
    pub pipes: Box<[(u32, Fd)]>,
    /// Every descriptor the program owns, including roots, appends and signals.
    pub owned: Box<[Fd]>,
}
/// One hosted invocation; every descriptor closes before its terminal exit.
#[derive(Debug)]
pub struct Git<T: Transport> {
    checked: Option<Checked>,
    bare: bool,
    checkout: Checkout,
    transport: T,
    connection: Option<crate::connection::Connection>,
    exchange: Option<crate::exchange::Exchange>,
    runs: u32,
    root: Fd,
    pipes: BTreeMap<u32, Fd>,
    owned: BTreeSet<Fd>,
    before: BTreeMap<Vec<u8>, k::Kind>,
    files: BTreeMap<Vec<u8>, Vec<u8>>,
    jobs: VecDeque<Job>,
    pending: Option<Pending>,
    answer: Option<Answer>,
    closing: bool,
    finished: bool,
    serial: u64,
    completions: Queue<Complete>,
    submissions: Queue<Submit>,
}
impl<T: Transport> Git<T> {
    /// A remote clone (as distinct from initializing a local repository).
    #[must_use]
    pub fn clone_remote(&self) -> Option<&[u8]> {
        if let Command::Store { remote, .. } = &self.checked.as_ref()?.command { Some(remote) } else { None }
    }

    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "the fake dispatches the git invocations accepted by both delivery paths"
    )]
    pub fn new(spawn: &k::Spawn, start: Start, transport: T) -> Self {
        let mut broken = None;
        let checked = match check(spawn) {
            Ok(value) => Some(value),
            Err(Refusal::Usage) => None,
            Err(Refusal::Broken(rule)) => {
                broken = Some(Answer {
                    exit: 125,
                    stdout: Vec::new(),
                    stderr: format!("temper fake git: broken: {rule}\n").into_bytes(),
                });
                None
            }
        };
        let root = start.root;
        let pipes: BTreeMap<_, _> = start.pipes.into_vec().into_iter().collect();
        let owned = start.owned.into_vec().into_iter().collect();
        let mut jobs = VecDeque::new();
        if let Some(checked) = &checked {
            if matches!(
                checked.command,
                Command::CommitTree { .. }
                    | Command::History(History::Batch { .. })
                    | Command::Project(temper_worker_protocol_git::invocation::Project::Make { .. })
                    | Command::Overlay(
                        temper_worker_protocol_git::overlay::Step::Make { .. }
                            | temper_worker_protocol_git::overlay::Step::Hash { .. }
                    )
                    | Command::Documents(
                        Documents::Hash { .. }
                            | Documents::Tree { .. }
                            | Documents::Blobs { .. }
                            | Documents::Commit { .. }
                    )
            ) {
                jobs.push_back(Job::Input(*pipes.get(&0).expect("git stdin")));
            }
            match &checked.command {
                Command::Tracked { .. } => unreachable!("tracked scans are not admitted by this fake"),
                Command::UpdateIndex { .. } => unreachable!("private paging is not admitted by fake git"),
                Command::Base(_) | Command::Contents(_) | Command::TreeMerge(_) => {
                    unreachable!("not admitted by fake git")
                }
                Command::Version
                | Command::CountObjects { .. }
                | Command::Repack { .. }
                | Command::MergeHistory { .. } => {}
                Command::Origin { directory } => {
                    jobs.push_back(Job::Scan(explicit_path(&checked.root, directory), None));
                }
                Command::Clone { directory, .. } | Command::Store { directory, .. } => {
                    jobs.push_back(Job::Scan(path(&checked.root, directory), None));
                }
                Command::Reds(_)
                | Command::Documents(_)
                | Command::Format
                | Command::Remote { .. }
                | Command::UpdateRef { .. }
                | Command::UpdateCounts { .. }
                | Command::DeleteCounts
                | Command::SnapshotHead
                | Command::SnapshotMerge { .. }
                | Command::SnapshotReachable { .. }
                | Command::SnapshotCheck(_)
                | Command::SnapshotReset { .. }
                | Command::SnapshotFetch { .. }
                | Command::Fetch { .. }
                | Command::FetchCounts { .. }
                | Command::Create { .. }
                | Command::Staged(_)
                | Command::Unmerged
                | Command::DiffPaths { .. }
                | Command::GoalTree { .. }
                | Command::Copy(
                    CopyCommand::Quit
                    | CopyCommand::Head
                    | CopyCommand::HookDirectory { .. }
                    | CopyCommand::HookEntries { .. }
                    | CopyCommand::HookLink { .. },
                )
                | Command::DiffIndex { .. }
                | Command::WriteTree
                | Command::Project(_)
                | Command::Overlay(_)
                | Command::CommitTree { .. }
                | Command::MergeBases { .. }
                | Command::ReadMessage { .. }
                | Command::History(_)
                | Command::BringsList { .. }
                | Command::IsAncestor { .. }
                | Command::Push { .. } => jobs.push_back(match &checked.git_dir {
                    Some(directory) => Job::Scan(directory.to_vec(), None),
                    None => Job::Metadata(checked.at.to_vec()),
                }),
                Command::CheckOut { .. }
                | Command::Clean
                | Command::Copy(CopyCommand::Clean | CopyCommand::Replay { .. } | CopyCommand::Abort { .. })
                | Command::Merge { .. }
                | Command::Add => {
                    jobs.push_back(Job::Scan(checked.at.to_vec(), None));
                    if let Some(directory) = &checked.git_dir
                        && directory.as_ref() != checked.at.as_ref()
                    {
                        jobs.push_back(Job::Scan(directory.to_vec(), None));
                    }
                }
            }
        }
        let mut checkout = Checkout::new();
        checkout.mkdir(b"");
        let connection = transport.connection();
        Self {
            connection,
            exchange: None,
            runs: 0,
            checked,
            bare: false,
            checkout,
            transport,
            root,
            pipes,
            owned,
            before: BTreeMap::new(),
            files: BTreeMap::new(),
            jobs,
            pending: None,
            answer: broken,
            closing: false,
            finished: false,
            serial: 0,
            completions: Queue::with_capacity(1),
            submissions: Queue::with_capacity(1),
        }
    }
    fn metadata(&self, checked: &Checked) -> Vec<u8> {
        checked
            .git_dir
            .as_deref()
            .map_or_else(|| if self.bare { checked.at.to_vec() } else { path(&checked.at, b".git") }, <[u8]>::to_vec)
    }
    // A command loads only the git subtrees its answer reads or changes. Unseen
    // directories stay outside both sides of the disk diff, so they stay intact.
    fn needs_directory(&self, directory: &[u8], name: &[u8]) -> bool {
        let checked = self.checked.as_ref().expect("scanning a checked invocation");
        let metadata = self.metadata(checked);
        if directory != metadata {
            return true;
        }
        match &checked.command {
            Command::Tracked { .. } => unreachable!("tracked scans are not admitted by this fake"),
            Command::UpdateIndex { .. } => unreachable!("private paging is not admitted by fake git"),
            Command::Base(_) | Command::Contents(_) | Command::TreeMerge(_) => {
                unreachable!("not admitted by fake git")
            }
            Command::Version | Command::Origin { .. } | Command::Clone { .. } | Command::Store { .. } => true,
            Command::Add if checked.private_index.is_some() => name == b"temper-index" || name == b"objects",
            Command::Clean | Command::Copy(CopyCommand::Clean) | Command::Add | Command::SnapshotReset { .. } => {
                name == b"temper-index" || name == b"temper-conflicts"
            }
            Command::CheckOut { .. }
            | Command::Copy(CopyCommand::Replay { .. } | CopyCommand::Abort { .. })
            | Command::Merge { .. } => name == b"objects" || name == b"temper-index" || name == b"temper-conflicts",
            Command::Reds(command) => match command {
                temper_worker_protocol_git::reds::CheckCommand::Pin
                | temper_worker_protocol_git::reds::CheckCommand::Base { .. } => name == b"refs",
                temper_worker_protocol_git::reds::CheckCommand::Ancestor { .. } => name == b"objects",
                temper_worker_protocol_git::reds::CheckCommand::Merge => false,
            },
            Command::CountObjects { .. }
            | Command::Repack { .. }
            | Command::Format
            | Command::Remote { .. }
            | Command::SnapshotHead
            | Command::MergeHistory { .. }
            | Command::SnapshotMerge { .. }
            | Command::Copy(CopyCommand::Quit | CopyCommand::Head)
            | Command::Staged(_)
            | Command::IsAncestor { .. } => false,
            Command::Copy(
                CopyCommand::HookDirectory { .. } | CopyCommand::HookEntries { .. } | CopyCommand::HookLink { .. },
            )
            | Command::Overlay(_) => name == b"objects" || name == b"temper-tree-links",
            Command::UpdateRef { .. }
            | Command::Fetch { .. }
            | Command::FetchCounts { .. }
            | Command::UpdateCounts { .. }
            | Command::Documents(Documents::Fetch { .. }) => name == b"objects" || name == b"refs",
            Command::DeleteCounts => name == b"refs",
            Command::SnapshotReachable { .. } => name == b"temper-delivery-heads",
            Command::SnapshotFetch { .. } => name == b"objects" || name == b"temper-delivery-heads",
            Command::Unmerged => name == b"temper-conflicts",
            Command::DiffIndex { .. } | Command::CommitTree { .. } => name == b"objects" || name == b"temper-index",
            Command::WriteTree => name == b"temper-index",
            Command::Create { .. }
            | Command::DiffPaths { .. }
            | Command::GoalTree { .. }
            | Command::MergeBases { .. }
            | Command::SnapshotCheck(_)
            | Command::ReadMessage { .. }
            | Command::History(_)
            | Command::BringsList { .. }
            | Command::Project(_)
            | Command::Documents(
                Documents::Ancestor { .. }
                | Documents::Hash { .. }
                | Documents::Tree { .. }
                | Documents::Commit { .. }
                | Documents::List { .. }
                | Documents::Blobs { .. }
                | Documents::Push { .. },
            )
            | Command::Push { .. } => name == b"objects",
        }
    }
    // A single-ref update needs the old ref and its parents for the disk diff,
    // not the rest of the ref tree. The object and alternate scans are unchanged.
    fn only_ref(&self, directory: &[u8]) -> Option<&'static [u8]> {
        let checked = self.checked.as_ref().expect("scanning a checked invocation");
        let reference = match &checked.command {
            Command::UpdateRef { into, .. } => crate::answer::updated_ref(*into),
            Command::UpdateCounts { .. } => crate::counts::REFERENCE,
            _ => return None,
        };
        if directory == self.metadata(checked) { reference.strip_prefix(b"refs/") } else { None }
    }
    fn emit(&mut self, op: Op, pending: Pending) {
        self.serial += 1;
        self.pending = Some(pending);
        self.submissions.push(Submit { op: Token::new(self.serial), kind: op });
    }
    fn next(&mut self, job: Job) {
        match job {
            Job::Socket(op) => self.emit(op, Pending::Socket),
            Job::Metadata(at) => self.emit(
                Op::Open { root: self.root, path: path(&at, b".git").into(), how: OpenHow::DirectoryNoFollow },
                Pending::Metadata(at),
            ),
            Job::Scan(path, reference) => self.emit(
                Op::Open { root: self.root, path: path.clone().into(), how: OpenHow::DirectoryNoFollow },
                Pending::Scan(path, reference),
            ),
            Job::List(path, fd, reference) => self.emit(
                Op::List { fd, entries: vec![k::Entry::BLANK; 8].into(), names: vec![0; 2040].into() },
                Pending::List(path, fd, reference),
            ),
            Job::ReadOpen(path) => self.emit(
                Op::Open { root: self.root, path: path.clone().into(), how: OpenHow::ReadNoFollow },
                Pending::ReadOpen(path),
            ),
            Job::Read(path, fd, bytes) => self.emit(
                Op::Read { fd, buf: vec![0; 4096].into(), at: skein_lib::len_u64(bytes.len()) },
                Pending::Read(path, fd, bytes),
            ),
            Job::Input(fd) => self.emit(Op::PipeRead { fd, buf: vec![0; 4096].into() }, Pending::Input(fd)),
            job @ (Job::Make(_) | Job::Remove(_, _)) => {
                let (Job::Make(name) | Job::Remove(name, _)) = &job else {
                    panic!("parent operation");
                };
                let parent = name.rsplitn(2, |b| *b == b'/').nth(1).unwrap_or(b".");
                self.emit(
                    Op::Open { root: self.root, path: parent.into(), how: OpenHow::DirectoryNoFollow },
                    Pending::Parent(Box::new(job)),
                );
            }
            Job::WriteOpen(path, bytes, exists) => {
                self.files.insert(path.clone(), bytes);
                self.emit(
                    Op::Open {
                        root: self.root,
                        path: path.clone().into(),
                        how: if exists {
                            OpenHow::WriteNoFollow
                        } else {
                            OpenHow::CreateNoFollow { mode: Some(0o600) }
                        },
                    },
                    Pending::WriteOpen(path),
                );
            }
            Job::Truncate(fd, bytes) => self.emit(Op::Truncate { fd, length: 0 }, Pending::Truncate(fd, bytes)),
            Job::Write(fd, bytes, from) => {
                self.emit(Op::Write { fd, bytes, from, at: u64::from(from) }, Pending::Write(fd));
            }
            Job::Pipe(fd, bytes, from) => self.emit(Op::PipeWrite { fd, bytes, from }, Pending::Pipe(fd)),
            Job::Close(fd) => self.emit(Op::Close { fd }, Pending::Close(fd)),
        }
    }
    fn complete(&mut self, complete: Complete) {
        let pending = self.pending.take().expect("one requested kernel operation");
        if matches!(pending, Pending::Socket) {
            self.connection.as_mut().expect("socket job's connection").complete(complete.kind, complete.result);
        } else {
            self.file_complete(pending, complete.kind, complete.result);
        }
    }
    fn scanned_directory(&mut self, mut path: &[u8]) {
        self.checkout.mkdir(path);
        // A successful no-follow open also proves the ancestors exist. They
        // must not appear to the disk diff as newly created directories.
        while !path.is_empty() && self.before.insert(path.to_vec(), k::Kind::Directory).is_none() {
            path = path.rsplitn(2, |byte| *byte == b'/').nth(1).unwrap_or(b"");
        }
    }
    #[expect(
        clippy::too_many_lines,
        reason = "the file completion table includes discovering alternate object directories"
    )]
    fn file_complete(&mut self, pending: Pending, kind: Op, result: Result<Done, k::Error>) {
        match (pending, kind, result) {
            (Pending::Metadata(at), _, Ok(Done::Fd(fd))) => {
                let git = path(&at, b".git");
                self.owned.insert(fd);
                self.scanned_directory(&git);
                self.jobs.push_front(Job::List(git, fd, None));
            }
            (Pending::Metadata(at), _, Err(k::Error::NotFound)) => {
                // Bare repositories hold their metadata directly at the command's root.
                self.bare = true;
                self.jobs.push_front(Job::Scan(at, None));
            }
            (Pending::Scan(path, reference), _, Ok(Done::Fd(fd))) => {
                self.owned.insert(fd);
                self.scanned_directory(&path);
                self.jobs.push_front(Job::List(path, fd, reference));
            }
            (Pending::Scan(..), _, Err(k::Error::NotFound)) => {}
            (Pending::List(path, fd, reference), Op::List { entries, names, .. }, Ok(Done::Count(count))) => {
                if count == 0 {
                    self.jobs.push_front(Job::Close(fd));
                } else {
                    self.jobs.push_front(Job::List(path.clone(), fd, reference));
                    for entry in entries.iter().take(usize::try_from(count).expect("eight entries")) {
                        let full = path_of_entry(&path, *entry, &names);
                        // Explicit metadata is scanned separately, never through the work tree.
                        if let Some(checked) = &self.checked
                            && checked.git_dir.is_some()
                            && full == crate::answer::path(&checked.at, b".git")
                        {
                            continue;
                        }
                        let name = entry.name(&names).expect("listed name");
                        let reference = match reference {
                            Some(reference) if name != reference => {
                                let Some(tail) = reference.strip_prefix(name).and_then(|tail| tail.strip_prefix(b"/"))
                                else {
                                    continue;
                                };
                                Some(tail)
                            }
                            None if name == b"refs" => self.only_ref(&path),
                            _ => None,
                        };
                        if entry.kind == k::Kind::Directory && !self.needs_directory(&path, name) {
                            continue;
                        }
                        self.before.insert(full.clone(), entry.kind);
                        match entry.kind {
                            k::Kind::Directory => self.jobs.push_back(Job::Scan(full, reference)),
                            k::Kind::File => self.jobs.push_back(Job::ReadOpen(full)),
                            k::Kind::Symlink | k::Kind::Other => self.checkout.special(&full),
                        }
                    }
                }
            }
            (Pending::ReadOpen(path), _, Ok(Done::Fd(fd))) => {
                self.owned.insert(fd);
                self.jobs.push_front(Job::Read(path, fd, Vec::new()));
            }
            (Pending::Read(path, fd, mut bytes), Op::Read { buf, .. }, Ok(Done::Count(count))) => {
                if count == 0 {
                    self.checkout.write(&path, &bytes);
                    if let Some(objects) = path.strip_suffix(b"/info/alternates") {
                        for alternate in skein_fake_checkout::git::alternate_directories(objects, &bytes) {
                            self.jobs.push_back(Job::Scan(alternate, None));
                        }
                    }
                    self.files.insert(path, bytes);
                    self.jobs.push_front(Job::Close(fd));
                } else {
                    bytes.extend(&buf[..usize::try_from(count).expect("read buffer")]);
                    self.jobs.push_front(Job::Read(path, fd, bytes));
                }
            }
            (Pending::Input(fd), Op::PipeRead { buf, .. }, Ok(Done::Count(count))) => {
                if count != 0 {
                    self.checked
                        .as_mut()
                        .expect("commit invocation")
                        .message
                        .extend(&buf[..usize::try_from(count).expect("read buffer")]);
                    self.jobs.push_front(Job::Input(fd));
                }
            }
            (Pending::Parent(job), _, Ok(Done::Fd(fd))) => {
                self.owned.insert(fd);
                let op = match *job {
                    Job::Make(path) => Op::MakeDirectory { dir: fd, name: basename(&path), mode: 0o700 },
                    Job::Remove(path, directory) => Op::Remove { dir: fd, name: basename(&path), directory },
                    Job::Metadata(_)
                    | Job::Scan(..)
                    | Job::List(..)
                    | Job::ReadOpen(_)
                    | Job::Read(..)
                    | Job::Input(_)
                    | Job::WriteOpen(..)
                    | Job::Truncate(..)
                    | Job::Write(..)
                    | Job::Pipe(..)
                    | Job::Socket(_)
                    | Job::Close(_) => panic!("parent operation"),
                };
                self.emit(op, Pending::ParentAction(fd));
            }
            (Pending::ParentAction(fd), _, Ok(Done::Nothing) | Err(k::Error::Exists)) => {
                self.jobs.push_front(Job::Close(fd));
            }
            (Pending::WriteOpen(path), kind, Ok(Done::Fd(fd))) => {
                self.write_open(path, fd, matches!(kind, Op::Open { how: OpenHow::CreateNoFollow { .. }, .. }));
            }
            (Pending::Truncate(fd, bytes), _, Ok(Done::Nothing)) => {
                self.jobs.push_front(if bytes.is_empty() { Job::Close(fd) } else { Job::Write(fd, bytes.into(), 0) });
            }
            (Pending::Write(fd), Op::Write { bytes, from, .. }, Ok(Done::Count(count))) => {
                assert!(count > 0, "a file write progresses");
                let from = from + count;
                self.jobs.push_front(if usize::try_from(from).expect("buffer position") == bytes.len() {
                    Job::Close(fd)
                } else {
                    Job::Write(fd, bytes, from)
                });
            }
            (Pending::Pipe(fd), Op::PipeWrite { bytes, from, .. }, Ok(Done::Count(count))) => {
                assert!(count > 0, "a pipe write progresses");
                let from = from + count;
                if usize::try_from(from).expect("buffer position") != bytes.len() {
                    self.jobs.push_front(Job::Pipe(fd, bytes, from));
                }
            }
            (Pending::Close(fd), _, Ok(Done::Nothing)) => {
                self.owned.remove(&fd);
            }
            (_, _, Err(error)) => self.failure(error),
            (_, _, Ok(_)) => panic!("kernel completion has the operation's shape"),
        }
    }
    fn write_open(&mut self, path: Vec<u8>, fd: Fd, created: bool) {
        self.owned.insert(fd);
        let bytes = self.files.remove(&path).expect("pending write bytes");
        if created {
            self.jobs.push_front(Job::WriteOpen(path, bytes, true));
            self.jobs.push_front(Job::Close(fd));
        } else {
            self.jobs.push_front(Job::Truncate(fd, bytes));
        }
    }
    fn failure(&mut self, error: k::Error) {
        self.jobs.clear();
        self.answer = Some(Answer {
            exit: 128,
            stdout: Vec::new(),
            stderr: format!("fatal: cannot access working tree: {error:?}\n").into_bytes(),
        });
        if self.closing {
            self.close_owned();
        }
    }
    fn prepare(&mut self) {
        let answer = if let Some(answer) = self.answer.take() {
            answer
        } else if self.checked.is_some() {
            if self.runs >= crate::MAX_RUNS {
                crate::exchange::broken("runs")
            } else {
                self.runs += 1;
                self.transport.begin();
                let result =
                    answer(self.checked.as_ref().expect("checked invocation"), &mut self.checkout, &mut self.transport);
                if let Some(finding) = self.transport.finding() {
                    panic!("{finding}");
                }
                match self.transport.missed() {
                    crate::Missing::None => result,
                    crate::Missing::Call(call) => {
                        self.restore();
                        self.request(call);
                        return;
                    }
                    crate::Missing::Unsendable => {
                        self.restore();
                        crate::exchange::broken("request")
                    }
                }
            }
        } else {
            Answer::usage()
        };
        if self.checked.is_some() && answer.exit <= 1 {
            self.changes();
        }
        if !answer.stdout.is_empty() {
            self.jobs.push_back(Job::Pipe(*self.pipes.get(&1).expect("stdout"), answer.stdout.clone().into(), 0));
        }
        if !answer.stderr.is_empty() {
            self.jobs.push_back(Job::Pipe(*self.pipes.get(&2).expect("stderr"), answer.stderr.clone().into(), 0));
        }
        self.answer = Some(answer);
        self.closing = true;
    }
    fn restore(&mut self) {
        let mut checkout = Checkout::new();
        checkout.mkdir(b"");
        for (path, kind) in &self.before {
            match kind {
                k::Kind::Directory => checkout.mkdir(path),
                k::Kind::File => {
                    checkout.write(path, self.files.get(path).expect("scanned file"));
                }
                k::Kind::Symlink | k::Kind::Other => checkout.special(path),
            }
        }
        self.checkout = checkout;
    }
    fn request(&mut self, call: skein_fake_forge_http::git::Call) {
        let checked = self.checked.as_ref().expect("admitted route invocation");
        let remote = crate::check::remote(&checked.command)
            .map(<[u8]>::to_vec)
            .or_else(|| {
                let directory = checked.git_dir.as_deref().unwrap_or(&checked.at);
                let work_metadata = path(&checked.at, b".git");
                let metadata = if checked.git_dir.is_some() || self.bare { directory } else { &work_metadata };
                let bare = self.bare || checked.git_dir.as_deref() == Some(checked.at.as_ref());
                self.files
                    .get(&path(metadata, b"temper-remote"))
                    .or_else(|| if bare { self.files.get(&path(metadata, b"remote")) } else { None })
                    .cloned()
            })
            .unwrap_or_default();
        let result = crate::exchange::Exchange::new(call, remote).and_then(|exchange| {
            let limits = self.transport.route_limits().expect("missing call's route limits");
            let (call, body) = exchange.request(checked.authorization.as_ref(), &limits)?;
            self.connection.as_mut().expect("missing call's connection").call(exchange.address, call, body);
            Ok(exchange)
        });
        match result {
            Ok(exchange) => self.exchange = Some(exchange),
            Err(answer) => self.answer = Some(answer),
        }
    }
    fn received(&mut self, reply: Result<crate::connection::Reply, crate::connection::Failed>) {
        let exchange = self.exchange.take().expect("one missing call in flight");
        let limits = self.transport.route_limits().expect("route limits");
        match exchange.finish(reply, &limits) {
            Ok((call, answer, authenticated)) => self.transport.receive(call, answer, authenticated),
            Err(answer) => self.answer = Some(answer),
        }
    }
    fn changes(&mut self) {
        let checked = self.checked.as_ref().expect("applying a checked invocation");
        let state = matches!(checked.command, Command::Copy(CopyCommand::Replay { .. } | CopyCommand::Abort { .. }))
            .then(|| crate::answer::meta(&self.checkout, &checked.at, crate::answer::replay::ORIGINAL_HEAD));
        let replaying = matches!(checked.command, Command::Copy(CopyCommand::Replay { .. }));
        if let Some(state) = state.as_ref().filter(|_| replaying) {
            // A cut while writing the changes must leave the original head. A
            // replay cut during a transport call has not changed the checkout.
            let head = crate::answer::meta(&self.checkout, &checked.at, b"temper-head");
            let original = self.files.get(&head).expect("replay starts from the scanned head");
            self.jobs.push_back(Job::WriteOpen(state.clone(), original.clone(), false));
        }
        let mut after = nodes(&mut self.checkout);
        for (path, kind) in &self.before {
            if after.get(path) == Some(&k::Kind::Other) && *kind == k::Kind::Symlink {
                after.insert(path.clone(), *kind);
            }
        }
        let mut remove: Vec<_> = self
            .before
            .iter()
            .filter(|(path, kind)| after.get(*path) != Some(*kind) && state.as_ref() != Some(*path))
            .map(|(path, kind)| (path.clone(), *kind == k::Kind::Directory))
            .collect();
        remove.sort_by_key(|(path, _)| std::cmp::Reverse(path.len()));
        for (path, directory) in remove {
            self.jobs.push_back(Job::Remove(path, directory));
        }
        for (path, kind) in &after {
            if *kind == k::Kind::Directory && self.before.get(path) != Some(&k::Kind::Directory) && !path.is_empty() {
                self.jobs.push_back(Job::Make(path.clone()));
            }
        }
        for (path, bytes) in self.checkout.files() {
            if self.files.get(path).map(Vec::as_slice) != Some(bytes) && !(replaying && state.as_deref() == Some(path))
            {
                self.jobs.push_back(Job::WriteOpen(
                    path.to_vec(),
                    bytes.to_vec(),
                    self.before.get(path) == Some(&k::Kind::File),
                ));
            }
        }
        if let Some(state) = state
            && !after.contains_key(&state)
        {
            self.jobs.push_back(Job::Remove(state, false));
        }
    }
    fn close_owned(&mut self) {
        for fd in &self.owned {
            self.jobs.push_back(Job::Close(*fd));
        }
    }
}
impl<T: Transport> Host for Git<T> {
    fn iterate(&mut self, now: Time, _wall: Wall) {
        self.transport.set_time(now);
        while let Some(complete) = self.completions.pop() {
            self.complete(complete);
        }
        if self.pending.is_some() {
            return;
        }
        if let Some(connection) = &mut self.connection {
            if self.closing {
                connection.close();
            }
            let op = connection.next_job();
            let result = connection.take();
            if let Some(op) = op {
                self.next(Job::Socket(op));
                return;
            }
            if let Some(result) = result {
                self.received(result);
            }
            if self.exchange.is_some() {
                return;
            }
        }
        if self.jobs.is_empty() && !self.closing {
            self.prepare();
        }
        if self.jobs.is_empty() && self.closing {
            if self.owned.is_empty() {
                self.finished = true;
            } else {
                self.close_owned();
            }
        }
        if let Some(job) = self.jobs.pop_front() {
            self.next(job);
        }
    }
    fn completions(&mut self) -> &mut Queue<Complete> {
        &mut self.completions
    }
    fn submissions(&mut self) -> &mut Queue<Submit> {
        &mut self.submissions
    }
    fn work_pending(&self, _now: Time) -> bool {
        self.pending.is_none() && !self.finished
    }
    fn next_mechanism_deadline(&self) -> Option<Time> {
        None
    }
    fn next_policy_deadline(&self) -> Option<Time> {
        None
    }
    fn is_empty(&self) -> bool {
        self.finished && self.completions.is_empty() && self.submissions.is_empty()
    }
    fn exit(&self) -> Option<Exit> {
        self.is_empty().then(|| Exit::Code(self.answer.as_ref().expect("answered invocation").exit))
    }
    fn operations(&self) -> u32 {
        1
    }
}
fn path_of_entry(at: &[u8], entry: k::Entry, names: &[u8]) -> Vec<u8> {
    path(at, entry.name(names).expect("listed name"))
}
fn basename(path: &[u8]) -> Box<[u8]> {
    path.rsplit(|b| *b == b'/').next().expect("path component").into()
}
fn nodes(checkout: &mut Checkout) -> BTreeMap<Vec<u8>, k::Kind> {
    let root = checkout.root(b"");
    let mut out = BTreeMap::new();
    let mut dirs = vec![Vec::new()];
    while let Some(at) = dirs.pop() {
        out.insert(at.clone(), k::Kind::Directory);
        for (name, kind) in checkout.scan(root, &at, usize::MAX).expect("model directory").0 {
            let path = path(&at, &name);
            let kind = match kind {
                Kind::File => k::Kind::File,
                Kind::Directory => k::Kind::Directory,
                Kind::Link | Kind::Special => k::Kind::Other,
            };
            if kind == k::Kind::Directory {
                dirs.push(path.clone());
            }
            out.insert(path, kind);
        }
    }
    out
}
