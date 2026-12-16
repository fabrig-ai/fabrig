use super::{HEAD_BYTES, decode};
use crate::files::{Action, Directories, Phase, Task};
use crate::invocation::{self, Command, Format};
use crate::sequence::Next;
use crate::testing::fixtures;
use skein_io::kernel::{Complete, Done, Entry, Error, Fd, Kind, Op, OpenHow, Stat};
use skein_lib::Token;
use temper_worker_domain_checkout::{bases, git};

const ROOT: Fd = Fd::new(3);
const TRASH: Fd = Fd::new(4);
const BASES: Fd = Fd::new(5);
const WARMING: Fd = Fd::new(6);
const STORES: Fd = Fd::new(7);
const MAKING: Fd = Fd::new(8);
const BASE_DIR: Fd = Fd::new(9);
const FILE: Fd = Fd::new(10);
const KEPT: Fd = Fd::new(11);
const SCAN: Fd = Fd::new(12);
const REMOTE: &[u8] = b"https://forge.example/repo";
const OTHER_REMOTE: &[u8] = b"https://forge.example/other";
const OTHER_NAME: &[u8] = b"16786576012725841832";
// The first eight bytes of SHA-256 of REMOTE, big-endian.
const BASE: Token = Token::new(14_433_024_953_363_751_130);
const NAME: &[u8] = b"14433024953363751130";
const NEW_STORE: Token = Token::new(12);
const NEW_NAME: &[u8] = b"12";
const WHEN: u64 = 123;
const SHA1: &[u8] = b"1111111111111111111111111111111111111111";
const SHA256: &[u8] = b"1111111111111111111111111111111111111111000000000000000000000000";
const CREATE: OpenHow = OpenHow::CreateNoFollow { mode: Some(0o600) };
const NOTHING: Result<Done, Error> = Ok(Done::Nothing);
const MISSING: Result<Done, Error> = Err(Error::NotFound);
const BROKEN: git::Done = git::Done::Failed { fault: git::Fault::Broken };
const FIRST: &[u8] = b"1000";
const SECOND: &[u8] = b"1001";
const THIRD: &[u8] = b"1002";
const FOURTH: &[u8] = b"1003";

fn head() -> git::Commit {
    let mut raw = [0; 32];
    raw.get_mut(..20).expect("first twenty bytes are SHA-1").fill(0x11);
    git::Commit::new(raw)
}

fn mark(remote: &[u8], oid: &[u8], time: &[u8], tail: &[u8]) -> Box<[u8]> {
    invocation::joined(&[b"temper-base 1\n", remote, b"\n", oid, b"\n", time, tail])
}

fn opened(root: Fd, path: &[u8], how: OpenHow) -> Op {
    Op::Open { root, path: path.into(), how }
}

fn aside(from_dir: Fd, from: &[u8], to: &[u8]) -> Op {
    Op::Rename { from_dir, from: from.into(), to_dir: TRASH, to: to.into(), no_replace: true }
}

fn mkdir(dir: Fd, name: &[u8]) -> Op {
    Op::MakeDirectory { dir, name: name.into(), mode: 0o700 }
}

struct Files {
    task: Task,
    dirs: Directories,
    settings: crate::Settings,
    limits: crate::Limits,
    action: Action,
    candidate: Box<[u8]>,
}

impl Files {
    fn new(task: Task) -> Self {
        let mut dirs = Directories::new(fixtures::SERIAL);
        dirs.trash = Some(TRASH);
        dirs.bases = Some(BASES);
        dirs.warming = Some(WARMING);
        dirs.stores = Some(STORES);
        Self::with_dirs(task, dirs)
    }

    fn with_dirs(mut task: Task, mut dirs: Directories) -> Self {
        let settings = crate::Settings { root: ROOT, ..fixtures::settings() };
        let limits = fixtures::limits();
        let action = task.first(&mut dirs, &settings, &limits);
        Self { task, dirs, settings, limits, action, candidate: Box::new([]) }
    }

    fn scan() -> Self {
        Self::new(Task::new(None, Phase::BaseLayout(super::Layout::new())))
    }

    fn pending(&mut self) -> Op {
        let action = core::mem::replace(&mut self.action, Action::Closed);
        let Action::Run(kind) = action else { panic!("expected a file operation, received {action:?}") };
        assert!(kind.is_valid(), "valid file operation: {kind:?}");
        kind
    }

    fn settle(&mut self, kind: Op, result: Result<Done, Error>, stop: bool) {
        self.action = self.task.complete(
            Complete { op: Token::new(0), kind, result },
            &mut self.dirs,
            &self.settings,
            &self.limits,
            stop,
        );
    }

    fn step(&mut self, expected: Op, result: Result<Done, Error>) {
        let kind = self.pending();
        assert_eq!(kind, expected);
        self.settle(kind, result, false);
    }

    fn steps<const N: usize>(&mut self, script: [(Op, Result<Done, Error>); N]) {
        for (op, result) in script {
            self.step(op, result);
        }
    }

    fn stop(&mut self, expected: Op, result: Result<Done, Error>) {
        let kind = self.pending();
        assert_eq!(kind, expected);
        self.settle(kind, result, true);
    }

    fn end(&self, expected: Next) {
        let Action::Operation(next) = &self.action else { panic!("expected a terminal, received {:?}", self.action) };
        assert_eq!(*next, expected);
    }

    fn list(&mut self, name: &[u8]) {
        self.candidate = name.into();
        self.list_from(BASES, name);
    }

    fn list_from(&mut self, dir: Fd, name: &[u8]) {
        let mut kind = self.pending();
        let Op::List { fd, entries, names } = &mut kind else { panic!("expected a listing, received {kind:?}") };
        assert_eq!(*fd, dir);
        let count = u32::from(!name.is_empty());
        if count > 0 {
            let len = name.len();
            for (slot, byte) in names.get_mut(..len).expect("entry fits").iter_mut().zip(name) {
                *slot = *byte;
            }
            *entries.first_mut().expect("room for an entry") =
                Entry { kind: Kind::Directory, start: 0, len: u32::try_from(len).expect("short name") };
        }
        self.settle(kind, Ok(Done::Count(count)), false);
    }

    fn stat(&mut self, kind: Kind, size: usize) {
        self.step(
            Op::Stat { fd: FILE },
            Ok(Done::Stat(Stat {
                kind,
                size: u64::try_from(size).expect("file fits"),
                mode: 0o600,
                owner: 1000,
                links: 1,
            })),
        );
    }

    fn read_file(&mut self, name: &[u8], content: &[u8]) {
        self.open_file(name, Ok(Done::Fd(FILE)));
        self.stat(Kind::File, content.len());
        let mut offset = 0;
        // Each read returns either at least one byte or EOF.
        for _ in 0..=content.len() {
            let mut kind = self.pending();
            let Op::Read { fd, ref mut buf, at } = kind else { panic!("expected a read, received {kind:?}") };
            assert_eq!(fd, FILE);
            assert_eq!(at, u64::try_from(offset).expect("short input"));
            let rest = content.get(offset..).expect("offset in file");
            let n = rest.len().min(buf.len());
            for (slot, byte) in buf.get_mut(..n).expect("fits buffer").iter_mut().zip(rest) {
                *slot = *byte;
            }
            self.settle(kind, Ok(Done::Count(u32::try_from(n).expect("bounded read"))), false);
            if n == 0 {
                break;
            }
            offset = offset.checked_add(n).expect("short file");
        }
        self.step(Op::Close { fd: FILE }, NOTHING);
    }

    fn open_file(&mut self, name: &[u8], result: Result<Done, Error>) {
        let path = invocation::joined(&[&self.candidate, b"/", name]);
        self.step(opened(BASES, &path, OpenHow::ReadNoFollow), result);
    }

    fn directory(&mut self, root: Fd, name: &[u8], result: Result<Done, Error>) {
        self.step(opened(root, name, OpenHow::DirectoryNoFollow), result.clone());
        if let Ok(Done::Fd(fd)) = result {
            self.step(Op::Close { fd }, NOTHING);
        }
    }

    fn kept(&mut self, expected: &[bases::Kept]) {
        self.list(b"");
        let Action::BasesReady(kept) = &self.action else { panic!("layout did not settle: {:?}", self.action) };
        assert_eq!(kept.as_ref(), expected);
        assert!(self.dirs.mark_file.is_none());
    }
}

#[test]
fn layout_keeps_bases_and_replaces_warming_with_private_directory() {
    let mut files = Files::with_dirs(Task::layout(fixtures::checkout()), Directories::new(fixtures::SERIAL));
    files.steps([
        (mkdir(ROOT, b"trash"), Err(Error::Exists)),
        (opened(ROOT, b"trash", OpenHow::DirectoryNoFollow), Ok(Done::Fd(TRASH))),
        (aside(ROOT, b"making", FIRST), MISSING),
        (aside(ROOT, b"home", SECOND), MISSING),
        (mkdir(ROOT, b"workspaces"), Err(Error::Exists)),
        (mkdir(ROOT, b"gitdirs"), Err(Error::Exists)),
        (mkdir(ROOT, b"stores"), Err(Error::Exists)),
        (mkdir(ROOT, b"making"), NOTHING),
        (mkdir(ROOT, b"home"), NOTHING),
        (opened(ROOT, b"workspaces", OpenHow::DirectoryNoFollow), Ok(Done::Fd(BASE_DIR))),
        (opened(ROOT, b"gitdirs", OpenHow::DirectoryNoFollow), Ok(Done::Fd(FILE))),
        (opened(ROOT, b"stores", OpenHow::DirectoryNoFollow), Ok(Done::Fd(STORES))),
        (opened(ROOT, b"making", OpenHow::DirectoryNoFollow), Ok(Done::Fd(MAKING))),
        (aside(ROOT, b"warming", THIRD), NOTHING),
        (mkdir(ROOT, b"warming"), NOTHING),
        (opened(ROOT, b"warming", OpenHow::DirectoryNoFollow), Ok(Done::Fd(WARMING))),
        (mkdir(ROOT, b"bases"), Err(Error::Exists)),
        (opened(ROOT, b"bases", OpenHow::DirectoryNoFollow), Ok(Done::Fd(BASES))),
        (mkdir(ROOT, b"kept"), Err(Error::Exists)),
        (opened(ROOT, b"kept", OpenHow::DirectoryNoFollow), Ok(Done::Fd(KEPT))),
    ]);
    files.list_from(KEPT, b"");
    for path in [b"stores".as_slice(), b"workspaces", b"gitdirs"] {
        files.step(opened(ROOT, path, OpenHow::DirectoryNoFollow), Ok(Done::Fd(SCAN)));
        files.list_from(SCAN, b"");
        files.step(Op::Close { fd: SCAN }, NOTHING);
    }
    files.kept(&[]);
    assert_eq!(files.dirs.bases, Some(BASES));
    assert_eq!(files.dirs.warming, Some(WARMING));
}

#[test]
fn restart_keeps_a_whole_base_in_either_object_format() {
    for id in [SHA1, SHA256] {
        let mut files = Files::scan();
        files.list(NAME);
        files.read_file(b"head", &mark(REMOTE, id, b"123", b"\n"));
        files.read_file(b"git/HEAD", &invocation::joined(&[id, b"\n"]));
        let tree = invocation::joined(&[NAME, b"/tree"]);
        let git = invocation::joined(&[NAME, b"/git"]);
        files.directory(BASES, &tree, Ok(Done::Fd(BASE_DIR)));
        files.directory(BASES, &git, Ok(Done::Fd(BASE_DIR)));
        files.directory(STORES, NAME, Ok(Done::Fd(BASE_DIR)));
        files.kept(&[bases::Kept { remote: REMOTE.into(), head: head(), when: WHEN }]);
    }
}

#[test]
fn restart_sets_aside_incomplete_and_mismatched_base_records() {
    let mut files = Files::scan();
    files.list(b"000");
    files.step(aside(BASES, b"000", FIRST), NOTHING);
    files.list(NAME);
    files.open_file(b"head", Err(Error::TooManyLinks));
    files.step(aside(BASES, NAME, SECOND), NOTHING);
    files.list(OTHER_NAME);
    files.read_file(b"head", &mark(OTHER_REMOTE, SHA256, b"123", b"\n"));
    files.read_file(b"git/HEAD", &invocation::joined(&[SHA1, b"\n"]));
    files.step(aside(BASES, OTHER_NAME, THIRD), NOTHING);
    files.kept(&[]);
}

#[test]
fn restart_sets_aside_a_base_without_its_store() {
    let mut files = Files::scan();
    files.list(NAME);
    files.read_file(b"head", &mark(REMOTE, SHA1, b"123", b"\n"));
    files.read_file(b"git/HEAD", &invocation::joined(&[SHA1, b"\n"]));
    files.directory(BASES, &invocation::joined(&[NAME, b"/tree"]), Ok(Done::Fd(BASE_DIR)));
    files.directory(BASES, &invocation::joined(&[NAME, b"/git"]), Ok(Done::Fd(BASE_DIR)));
    files.directory(STORES, NAME, MISSING);
    files.step(aside(BASES, NAME, FIRST), NOTHING);
    files.kept(&[]);
}

#[test]
fn restart_does_not_read_an_oversize_or_nonregular_head() {
    for (kind, size) in [(Kind::File, HEAD_BYTES.checked_add(1).expect("past bound")), (Kind::Directory, 0)] {
        let mut files = Files::scan();
        files.list(NAME);
        files.open_file(b"head", Ok(Done::Fd(FILE)));
        files.stat(kind, size);
        files.step(Op::Close { fd: FILE }, NOTHING);
        files.step(aside(BASES, NAME, FIRST), NOTHING);
        files.kept(&[]);
    }
}

#[test]
fn restart_refuses_base_heads_not_in_record_form() {
    let rows = [
        mark(OTHER_REMOTE, SHA1, b"123", b"\n"),
        mark(b"https://forge.example/repo\0", SHA1, b"123", b"\n"),
        mark(REMOTE, b"A111111111111111111111111111111111111111", b"123", b"\n"),
        mark(REMOTE, SHA1, b"123", b""),
        mark(REMOTE, SHA1, b"123", b"\n\n"),
        mark(REMOTE, SHA1, b"18446744073709551616", b"\n"),
        b"temper-base 2\nhttps://forge.example/repo\n1111111111111111111111111111111111111111\n123\n".as_slice().into(),
    ];
    for input in rows {
        assert!(decode(NAME, &input).is_none(), "refused: {input:?}");
    }
}

#[test]
fn base_mark_accepts_exactly_the_byte_bound_without_trailing_data() {
    // 14 bytes of version, 40 of id, 3 of time, and 3 line breaks.
    const REMOTE_BYTES: usize = HEAD_BYTES.checked_sub(60).expect("record headers fit");
    // The first eight bytes of SHA-256 of REMOTE_BYTES copies of 'x'.
    const LONG_NAME: &[u8] = b"644200144401781165";
    let remote = [b'x'; REMOTE_BYTES];
    let content = mark(&remote, SHA1, b"123", b"\n");
    let mut files = Files::scan();
    files.list(LONG_NAME);
    files.read_file(b"head", &content);
    files.read_file(b"git/HEAD", &invocation::joined(&[SHA1, b"\n"]));
    files.directory(BASES, &invocation::joined(&[LONG_NAME, b"/tree"]), Ok(Done::Fd(BASE_DIR)));
    files.directory(BASES, &invocation::joined(&[LONG_NAME, b"/git"]), Ok(Done::Fd(BASE_DIR)));
    files.directory(STORES, LONG_NAME, Ok(Done::Fd(BASE_DIR)));
    assert_eq!(content.len(), HEAD_BYTES);
    files.kept(&[bases::Kept { remote: remote.as_slice().into(), head: head(), when: WHEN }]);
}

#[test]
fn store_aside_moves_both_base_trees_before_opening_replacement() {
    let mut files = Files::new(Task::store(NEW_STORE, Some(BASE), REMOTE.into()));
    files.steps([
        (aside(STORES, NAME, FIRST), NOTHING),
        (aside(BASES, NAME, SECOND), Err(Error::Exists)),
        (aside(BASES, NAME, THIRD), NOTHING),
        (aside(WARMING, NAME, FOURTH), MISSING),
        (opened(STORES, NEW_NAME, OpenHow::DirectoryNoFollow), Ok(Done::Fd(BASE_DIR))),
        (Op::Close { fd: BASE_DIR }, NOTHING),
    ]);
    files.end(Next::End(git::Done::Succeeded));
    assert!(files.task.moved_to_trash);
}

#[test]
fn store_eviction_settles_without_opening_a_replacement_after_stop() {
    let mut files = Files::new(Task::store(NEW_STORE, Some(BASE), REMOTE.into()));
    files.stop(aside(STORES, NAME, FIRST), NOTHING);
    files.stop(aside(BASES, NAME, SECOND), NOTHING);
    files.stop(aside(WARMING, NAME, THIRD), NOTHING);
    files.end(Next::End(BROKEN));
    assert!(files.task.moved_to_trash);
}

#[test]
fn making_a_base_creates_private_staging_and_home() {
    let next = Next::Run(Command::Format);
    let mut files = Files::new(Task::base_make(BASE, next.clone()));
    files.steps([
        (aside(WARMING, NAME, FIRST), NOTHING),
        (mkdir(WARMING, NAME), NOTHING),
        (opened(WARMING, NAME, OpenHow::DirectoryNoFollow), Ok(Done::Fd(BASE_DIR))),
        (mkdir(BASE_DIR, b"home"), NOTHING),
        (Op::Close { fd: BASE_DIR }, NOTHING),
    ]);
    files.end(next);
    assert!(files.task.moved_to_trash);
}

#[test]
fn copy_preparation_continues_when_no_old_staging_tree_exists() {
    let next = Next::Run(Command::Format);
    let mut files = Files::new(Task::base_copy(BASE, next.clone()));
    files.step(aside(WARMING, NAME, FIRST), MISSING);
    files.end(next);
    assert!(!files.task.moved_to_trash);
}

#[test]
fn stopped_make_drains_the_directory_without_creating_home() {
    let mut files = Files::new(Task::base_make(BASE, Next::Run(Command::Format)));
    files.steps([(aside(WARMING, NAME, FIRST), MISSING), (mkdir(WARMING, NAME), NOTHING)]);
    files.stop(opened(WARMING, NAME, OpenHow::DirectoryNoFollow), Ok(Done::Fd(BASE_DIR)));
    files.stop(Op::Close { fd: BASE_DIR }, NOTHING);
    files.end(Next::End(BROKEN));
}

#[test]
fn base_alternates_names_the_store_relatively() {
    let next = Next::Run(Command::Format);
    let mut files = Files::new(Task::base_alternates(BASE, next.clone()));
    let path = b"warming/14433024953363751130/git/objects/info/alternates";
    let bytes = b"../../../../stores/14433024953363751130/objects\n";
    files.steps([
        (opened(ROOT, path, CREATE), Ok(Done::Fd(FILE))),
        (
            Op::Write { fd: FILE, bytes: bytes.as_slice().into(), from: 0, at: 0 },
            Ok(Done::Count(u32::try_from(bytes.len()).expect("whole file fits"))),
        ),
        (Op::Close { fd: FILE }, NOTHING),
    ]);
    files.end(next);
}

fn placing() -> (Files, Box<[u8]>) {
    const ID: &[u8] = b"1111111111111111111111111111111111111111111111111111111111111111";
    let head = invocation::object(ID).expect("SHA-256 id");
    let files = Files::new(Task::base_place(BASE, REMOTE, head, WHEN));
    let content = mark(REMOTE, ID, b"123", b"\n");
    (files, content)
}

fn open_head(files: &mut Files) {
    files.steps([
        (opened(WARMING, NAME, OpenHow::DirectoryNoFollow), Ok(Done::Fd(BASE_DIR))),
        (Op::Remove { dir: BASE_DIR, name: b"head".as_slice().into(), directory: false }, NOTHING),
        (opened(BASE_DIR, b"head", CREATE), Ok(Done::Fd(FILE))),
    ]);
}

#[test]
fn place_writes_a_whole_head_before_renaming_either_base() {
    const FIRST_WRITE: u32 = 12;
    let (mut files, bytes) = placing();
    open_head(&mut files);
    let rest = u32::try_from(bytes.len()).expect("head fits").checked_sub(FIRST_WRITE).expect("short write");
    files.steps([
        (Op::Write { fd: FILE, bytes: bytes.clone(), from: 0, at: 0 }, Ok(Done::Count(FIRST_WRITE))),
        (Op::Write { fd: FILE, bytes, from: FIRST_WRITE, at: u64::from(FIRST_WRITE) }, Ok(Done::Count(rest))),
        (Op::Close { fd: FILE }, NOTHING),
        (Op::Close { fd: BASE_DIR }, NOTHING),
    ]);
    assert!(files.task.base_moves_started());
    // Once the first move is asked, a stop lets the move settle, including a retry on a taken trash name.
    files.stop(aside(BASES, NAME, FIRST), Err(Error::Exists));
    files.stop(aside(BASES, NAME, SECOND), NOTHING);
    files.stop(
        Op::Rename { from_dir: WARMING, from: NAME.into(), to_dir: BASES, to: NAME.into(), no_replace: true },
        NOTHING,
    );
    files.end(Next::End(git::Done::Succeeded));
    assert!(files.task.moved_to_trash);
}

#[test]
fn stopped_or_failed_head_write_does_not_move_current_base() {
    for (result, stop) in [(Err(Error::NoSpace), false), (Ok(Done::Count(12)), true)] {
        let (mut files, bytes) = placing();
        open_head(&mut files);
        let kind = files.pending();
        assert_eq!(kind, Op::Write { fd: FILE, bytes, from: 0, at: 0 });
        files.settle(kind, result, stop);
        files.steps([(Op::Close { fd: FILE }, NOTHING), (Op::Close { fd: BASE_DIR }, NOTHING)]);
        files.end(Next::End(BROKEN));
        assert!(!files.task.base_moves_started());
        assert!(!files.task.moved_to_trash);
    }
}

#[test]
fn retiring_a_base_sets_aside_both_trees() {
    let mut files = Files::new(Task::base_retire(BASE));
    files.steps([(aside(BASES, NAME, FIRST), NOTHING), (aside(WARMING, NAME, SECOND), MISSING)]);
    files.end(Next::End(git::Done::Succeeded));
    assert!(files.task.moved_to_trash);
}

#[test]
fn discarding_a_base_leaves_the_kept_tree_alone() {
    let mut files = Files::new(Task::base_discard(BASE));
    files.step(aside(WARMING, NAME, FIRST), NOTHING);
    files.end(Next::End(git::Done::Succeeded));
    assert!(files.task.moved_to_trash);
}

#[test]
fn probe_file_contains_one_byte_before_its_process_runs() {
    let mut files = Files::new(Task::probe_write());
    files.steps([
        (opened(ROOT, b"warming/probe", CREATE), Ok(Done::Fd(FILE))),
        (Op::Write { fd: FILE, bytes: Box::new([0]), from: 0, at: 0 }, Ok(Done::Count(1))),
        (Op::Close { fd: FILE }, NOTHING),
    ]);
    files.end(Next::End(git::Done::Succeeded));
}

#[test]
fn probe_cleanup_sets_aside_source_and_clone_independently() {
    let mut files = Files::new(Task::probe_cleanup());
    files.steps([(aside(WARMING, b"probe", FIRST), MISSING), (aside(WARMING, b"probe-clone", SECOND), NOTHING)]);
    files.end(Next::End(git::Done::Succeeded));
    assert!(files.task.moved_to_trash);
}

#[test]
fn base_view_writes_a_relative_alternate_to_its_git_directory() {
    const PARENT: Fd = Fd::new(13);
    const CHILD: Fd = Fd::new(14);
    const GIT: &[u8] = b"warming/14433024953363751130/git/";
    const ALT: &[u8] = b"../../../git/objects\n";
    const TEMP: &[u8] = b"temper-view.tmp";
    let done = Box::new(git::Done::Succeeded);
    let mut files = Files::new(Task::base_view(BASE, done, false, false, Some(Format::Sha1)));
    let directory = |parent, leaf, dir| {
        [
            (mkdir(parent, leaf), Err(Error::Exists)),
            (opened(parent, leaf, OpenHow::DirectoryNoFollow), Ok(Done::Fd(dir))),
        ]
    };
    let missing = |source: &[u8], dir, name: &[u8]| {
        [
            (opened(ROOT, source, OpenHow::ReadNoFollow), MISSING),
            (Op::Remove { dir, name: Box::from(name), directory: false }, MISSING),
        ]
    };
    files.step(
        opened(ROOT, b"warming/14433024953363751130/tree/.git", OpenHow::DirectoryNoFollow),
        Ok(Done::Fd(BASE_DIR)),
    );
    for name in [b"HEAD".as_slice(), b"index", b"MERGE_HEAD", b"MERGE_MSG", b"MERGE_MODE"] {
        files.steps(missing(&invocation::joined(&[GIT, name]), BASE_DIR, name));
    }
    files.steps(directory(BASE_DIR, b"refs", PARENT));
    files.steps(directory(PARENT, b"temper", CHILD));
    for name in [b"fetched".as_slice(), b"landing", b"counts"] {
        files.steps(missing(&invocation::joined(&[GIT, b"refs/temper/", name]), CHILD, name));
    }
    files.steps([(Op::Close { fd: CHILD }, NOTHING), (Op::Close { fd: PARENT }, NOTHING)]);
    files.steps(directory(BASE_DIR, b"objects", PARENT));
    files.steps(directory(PARENT, b"info", CHILD));
    files.steps([
        (Op::Remove { dir: CHILD, name: TEMP.into(), directory: false }, MISSING),
        (opened(CHILD, TEMP, CREATE), Ok(Done::Fd(FILE))),
        (
            Op::Write { fd: FILE, bytes: ALT.into(), from: 0, at: 0 },
            Ok(Done::Count(u32::try_from(ALT.len()).expect("whole file fits"))),
        ),
        (Op::Close { fd: FILE }, NOTHING),
        (
            Op::Rename {
                from_dir: CHILD,
                from: TEMP.into(),
                to_dir: CHILD,
                to: b"alternates".as_slice().into(),
                no_replace: false,
            },
            NOTHING,
        ),
        (Op::Close { fd: CHILD }, NOTHING),
        (Op::Close { fd: PARENT }, NOTHING),
        (Op::Close { fd: BASE_DIR }, NOTHING),
    ]);
    files.end(Next::End(git::Done::Succeeded));
}
