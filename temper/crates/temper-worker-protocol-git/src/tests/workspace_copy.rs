//! Scripted copy and checkout steps (temper/docs/design/protocol/git-bases.md, 2.9–2.10).
use super::{
    fixtures::{self, Started},
    view,
};
use crate::{Event, Request, invocation};
use skein_io::{
    self as io,
    kernel::{Done, Error, Exit, Fd, Op, OpenHow, Reason, Signal, Target},
};
use skein_lib::{List, Token};
use temper_worker_domain_checkout::{bases::Copies, git};

const ROOT: Fd = Fd::new(3);
const TREE_PARENT: Fd = Fd::new(20);
const GIT_PARENT: Fd = Fd::new(21);
const TREE_FD: Fd = Fd::new(22);
const ALTERNATES_FD: Fd = Fd::new(23);
const CP: &[u8] = b"/bin/cp";
const GIT: &[u8] = b"/bin/git";
const STORE: Token = Token::new(9);
const TREE: &[u8] = b"workspaces/7/app";
const DIRECTORY: &[u8] = b"gitdirs/7/app";
const WORK_TREE: &[u8] = b"--work-tree=workspaces/7/app";
const GIT_DIR: &[u8] = b"--git-dir=gitdirs/7/app";
const FORMAT: &[u8] = b"--object-format=sha256";
const BASE_HEAD: &[u8] = b"cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd";
const START: &[u8] = b"abababababababababababababababababababab";
const ALWAYS: &[u8] = b"--reflink=always";
const NEVER: &[u8] = b"--reflink=never";
const CLEAN: &[&[u8]] = &[GIT_DIR, WORK_TREE, b"clean", b"-ffdq"];
const REFRESH: &[&[u8]] = &[GIT_DIR, WORK_TREE, b"update-index", b"-q", b"--refresh"];

fn started_with_cp() -> Started {
    let settings = crate::Settings { cp: Some(CP.into()), ..fixtures::operation_settings() };
    let mut s = Started::version_checked_with(settings);
    for _ in 0_u8..40 {
        if !s.below.out.io.is_empty() {
            let (child, pipes) = s.below.spawned_program(&mut s.component, s.now, CP);
            settle(&mut s, child, &pipes, b"", b"", Exit::Code(1));
            s.finish_layout();
            assert_eq!(s.below.out.events.pop(), Some(Event::Started));
            s.empty_sweep();
            return s;
        }
        s.start_file();
    }
    panic!("copy probe is reached");
}

fn request_copy(s: &mut Started, by: Copies) {
    let op = git::Op::CopyBase {
        at: fixtures::at(),
        remote: fixtures::REMOTE.into(),
        store: STORE,
        head: fixtures::COMMIT_256,
        by,
    };
    assert!(!op.is_remote());
    s.down(Request::Io { owner: fixtures::OWNER, op, deadline: fixtures::DEADLINE, identity: None });
}

fn spawn(s: &mut Started, program: &[u8], trailing: &[&[u8]], sends_header: bool) -> (Token, Box<[Token]>) {
    let Some(io::Request::Spawn { spawn, .. }) = s.below.out.io.iter().next() else {
        panic!("expected spawn: {trailing:?}")
    };
    assert_eq!(spawn.root, ROOT);
    assert!(spawn.dir.is_empty(), "runs at the worker's root");
    assert_eq!(spawn.pipes.len(), 2);
    if sends_header {
        let mut header = false;
        for entry in &spawn.env {
            header |= entry.starts_with(b"GIT_CONFIG_VALUE_0=Authorization: Basic ");
        }
        assert!(header, "checkout may fetch blobs and must receive the identity's header");
    } else {
        assert_eq!(spawn.env, invocation::environment(fixtures::HOME, None, None));
    }
    let mut args = spawn.args.iter();
    if program == GIT {
        for setting in invocation::SETTINGS {
            assert_eq!(args.next().expect("setting flag").as_ref(), b"-c");
            assert_eq!(args.next().expect("setting value").as_ref(), setting);
        }
    }
    for word in trailing {
        assert_eq!(args.next().expect("argument").as_ref(), *word, "argv: {:?}", spawn.args);
    }
    assert!(args.as_slice().is_empty(), "extra arguments: {:?}", args.as_slice());
    s.below.spawned_program(&mut s.component, s.now, program)
}

fn settle(s: &mut Started, child: Token, pipes: &[Token], stdout: &[u8], stderr: &[u8], exit: Exit) {
    s.stdout(pipes[0], stdout);
    s.stdout(pipes[1], stderr);
    s.end(pipes[0]);
    s.end(pipes[1]);
    let owner = s.below.io_owner.expect("spawned");
    s.component.up(s.now, io::Event::Exited { owner, exit }, &mut s.below.out);
    s.closed(child, pipes);
}

fn run_git(s: &mut Started, trailing: &[&[u8]], stdout: &[u8], sends_header: bool) {
    let (child, pipes) = spawn(s, GIT, trailing, sends_header);
    settle(s, child, &pipes, stdout, b"", Exit::Code(0));
}

fn file(s: &mut Started, expected: Op, result: Result<Done, Error>) {
    assert!(s.below.out.io.is_empty(), "no child before {expected:?} settles");
    assert_eq!(s.file_operation(), expected);
    s.complete(result);
}

fn aside(s: &mut Started, root: Fd, path: &[u8], fd: Fd, from: &[u8], result: Result<Done, Error>) {
    assert_eq!(s.done(), None, "set-aside must settle before the terminal");
    file(s, Op::Open { root, path: path.into(), how: OpenHow::DirectoryNoFollow }, Ok(Done::Fd(fd)));
    let Op::Rename { from_dir, from: name, to_dir, no_replace: true, .. } = s.file_operation() else {
        panic!("expected a non-replacing trash move for {from:?}");
    };
    assert_eq!((from_dir, name.as_ref(), to_dir), (fd, from, fixtures::TRASH));
    s.complete(result);
    assert_eq!(s.done(), None, "set-aside must close its parent first");
    file(s, Op::Close { fd }, Ok(Done::Nothing));
}

fn aside_repository(s: &mut Started, tree: Result<Done, Error>, git: Result<Done, Error>) {
    aside(s, fixtures::WORKSPACES, b"7", TREE_PARENT, b"app", tree);
    aside(s, fixtures::GITDIRS, b"7", GIT_PARENT, b"app", git);
}

fn tree_copy(s: &mut Started, flag: &[u8]) -> (Token, Box<[Token]>) {
    spawn(s, CP, &[b"-a", flag, b"--", b"bases/9/tree", TREE], false)
}

fn objects_copy(s: &mut Started, flag: &[u8]) -> (Token, Box<[Token]>) {
    spawn(s, CP, &[b"-a", flag, b"--", b"bases/9/git/index", b"bases/9/git/objects", DIRECTORY], false)
}

fn worker_git_dir(s: &mut Started, view_move: Result<Done, Error>) {
    let moved = view_move.is_ok();
    aside(s, ROOT, TREE, TREE_FD, b".git", view_move);
    if moved {
        s.empty_sweep();
    }
    run_git(s, &[b"--git-dir=stores/9", b"rev-parse", b"--show-object-format"], b"sha256\n", false);
    run_git(s, &[b"init", b"--quiet", b"--bare", FORMAT, b"--", DIRECTORY], b"", false);
}

fn alternates(s: &mut Started, exists: bool) {
    const PATH: &[u8] = b"gitdirs/7/app/objects/info/alternates";
    const BYTES: &[u8] = b"../../../../stores/9/objects\n";
    file(
        s,
        Op::Open { root: ROOT, path: PATH.into(), how: OpenHow::WriteNoFollow },
        if exists { Ok(Done::Fd(ALTERNATES_FD)) } else { Err(Error::NotFound) },
    );
    if !exists {
        file(
            s,
            Op::Open { root: ROOT, path: PATH.into(), how: OpenHow::CreateNoFollow { mode: Some(0o600) } },
            Ok(Done::Fd(ALTERNATES_FD)),
        );
    }
    let len = u32::try_from(BYTES.len()).expect("small alternates file");
    file(s, Op::Write { fd: ALTERNATES_FD, bytes: BYTES.into(), from: 0, at: 0 }, Ok(Done::Count(len)));
    if exists {
        file(s, Op::Truncate { fd: ALTERNATES_FD, length: u64::from(len) }, Ok(Done::Nothing));
    }
    file(s, Op::Close { fd: ALTERNATES_FD }, Ok(Done::Nothing));
}

fn wrote(ops: &List<Op>, expected: &[u8]) -> bool {
    for op in ops {
        if let Op::Write { bytes, .. } = op
            && bytes.as_ref() == expected
        {
            return true;
        }
    }
    false
}

fn terminal(s: &mut Started, done: git::Done) {
    assert_eq!(s.done(), Some((fixtures::OWNER, done)));
    assert_eq!(s.done(), None);
    assert!(s.below.out.kernel.is_empty() && s.below.out.io.is_empty());
    s.shutdown();
    assert!(s.component.is_empty());
}

fn failed(fault: git::Fault, word: &'static [u8], tail: &[u8]) -> git::Done {
    git::Done::FailedWithOutput { fault, diagnostic: git::PushDiagnostic::new(tail, 0).named(word) }
}

#[test]
fn copy_base_rebuilds_the_view_with_the_selected_copy_mode() {
    for (by, flag, copied_alternates) in [(Copies::Clone, ALWAYS, true), (Copies::Bytes, NEVER, false)] {
        let mut s = started_with_cp();
        request_copy(&mut s, by);
        aside_repository(&mut s, Ok(Done::Nothing), Err(Error::NotFound));
        s.empty_sweep();
        let (child, pipes) = tree_copy(&mut s, flag);
        settle(&mut s, child, &pipes, b"", b"", Exit::Code(0));
        worker_git_dir(&mut s, Ok(Done::Nothing));
        let (child, pipes) = objects_copy(&mut s, flag);
        settle(&mut s, child, &pipes, b"", b"", Exit::Code(0));
        alternates(&mut s, copied_alternates);
        run_git(&mut s, &[GIT_DIR, WORK_TREE, b"remote", b"add", b"origin", b"--", fixtures::REMOTE], b"", false);
        run_git(&mut s, &[GIT_DIR, WORK_TREE, b"update-ref", b"--no-deref", b"HEAD", BASE_HEAD], b"", false);
        run_git(&mut s, &[b"init", b"--quiet", FORMAT, b"--", TREE], b"", false);
        assert_eq!(s.done(), None, "the fresh view is not installed yet");
        let head = invocation::joined(&[BASE_HEAD, b"\n"]);
        let index = b"copied index";
        let ops = view::copy(&mut s, &[(b"HEAD", &head), (b"index", index)], false);
        assert_eq!(
            ops.get(0),
            Some(&Op::Open {
                root: ROOT,
                path: b"workspaces/7/app/.git".as_slice().into(),
                how: OpenHow::DirectoryNoFollow
            }),
        );
        for (source, bytes) in [(b"gitdirs/7/app/HEAD".as_slice(), head.as_ref()), (b"gitdirs/7/app/index", index)] {
            assert!(ops.as_slice().contains(&Op::Open { root: ROOT, path: source.into(), how: OpenHow::ReadNoFollow }));
            for chunk in bytes.chunks(usize::try_from(fixtures::limits().read_bytes).expect("read size")) {
                assert!(wrote(&ops, chunk), "missing write from {source:?}");
            }
        }
        assert!(wrote(&ops, b"../../../../../gitdirs/7/app/objects\n"));
        terminal(&mut s, git::Done::Succeeded);
    }
}

#[test]
fn copy_base_preserves_cp_failure_even_if_a_cleanup_rename_fails() {
    let tail = b"cp: cannot copy objects: Operation not supported\n";
    for exit in [Exit::Code(1), Exit::Signal(9)] {
        let mut s = started_with_cp();
        request_copy(&mut s, Copies::Clone);
        aside_repository(&mut s, Err(Error::NotFound), Err(Error::NotFound));
        let (child, pipes) = tree_copy(&mut s, ALWAYS);
        settle(&mut s, child, &pipes, b"", b"", Exit::Code(0));
        worker_git_dir(&mut s, Err(Error::NotFound));
        let (child, pipes) = objects_copy(&mut s, ALWAYS);
        settle(&mut s, child, &pipes, b"", tail, exit);
        assert!(s.below.out.io.is_empty(), "no retry by bytes");
        aside_repository(&mut s, Err(Error::Permission), Ok(Done::Nothing));
        s.empty_sweep();
        terminal(&mut s, failed(git::Fault::Broken, b"cp", tail));
    }
}

#[test]
fn copy_base_cleans_both_paths_after_a_file_failure() {
    let mut s = started_with_cp();
    request_copy(&mut s, Copies::Bytes);
    aside_repository(&mut s, Err(Error::NotFound), Err(Error::NotFound));
    let (child, pipes) = tree_copy(&mut s, NEVER);
    settle(&mut s, child, &pipes, b"", b"", Exit::Code(0));
    aside(&mut s, ROOT, TREE, TREE_FD, b".git", Err(Error::Permission));
    assert!(s.below.out.io.is_empty(), "do not initialize git if the copied view could not be moved");
    aside_repository(&mut s, Ok(Done::Nothing), Err(Error::NotFound));
    s.empty_sweep();
    terminal(&mut s, git::Done::Failed { fault: git::Fault::Broken });
}

fn stop_running_copy(deadline: bool, fault: git::Fault, reason: Reason) {
    let mut s = started_with_cp();
    request_copy(&mut s, Copies::Clone);
    aside_repository(&mut s, Err(Error::NotFound), Err(Error::NotFound));
    let (child, pipes) = tree_copy(&mut s, ALWAYS);
    if deadline {
        s.fire(fixtures::DEADLINE);
    } else {
        s.down(Request::CancelIo { owner: fixtures::OWNER });
    }
    assert_eq!(&*s.signals(), &[(child, Signal::Kill, Target::Group, reason)]);
    assert!(s.below.out.kernel.is_empty(), "the child can still write until it closes");
    assert_eq!(s.done(), None);
    // A late success does not let the copy proceed.
    settle(&mut s, child, &pipes, b"", b"", Exit::Code(0));
    aside_repository(&mut s, Ok(Done::Nothing), Err(Error::NotFound));
    s.empty_sweep();
    terminal(&mut s, failed(fault, b"cp", b""));
}

#[test]
fn copy_base_cancels_cp_before_cleaning_partial_paths() {
    stop_running_copy(false, git::Fault::Cancelled, Reason::Cancelled);
}

#[test]
fn copy_base_times_out_cp_before_cleaning_partial_paths() {
    stop_running_copy(true, git::Fault::TimedOut, Reason::Deadline);
}

#[test]
fn copy_base_at_its_deadline_cleans_without_spawning() {
    let mut s = started_with_cp();
    s.now = fixtures::DEADLINE;
    request_copy(&mut s, Copies::Clone);
    assert!(s.below.out.io.is_empty());
    aside_repository(&mut s, Ok(Done::Nothing), Ok(Done::Nothing));
    s.empty_sweep();
    terminal(&mut s, git::Done::Failed { fault: git::Fault::TimedOut });
}

#[test]
fn copy_base_without_cp_cleans_without_spawning() {
    let mut s = Started::new();
    request_copy(&mut s, Copies::Bytes);
    assert!(s.below.out.io.is_empty());
    aside_repository(&mut s, Ok(Done::Nothing), Ok(Done::Nothing));
    s.empty_sweep();
    terminal(&mut s, failed(git::Fault::Broken, b"cp", b"no cp on this machine"));
}

fn checkout(s: &mut Started, copied_index: bool) {
    s.down(Request::Io {
        owner: fixtures::OWNER,
        op: git::Op::CheckOut {
            at: fixtures::at(),
            commit: fixtures::COMMIT,
            clean: true,
            keep_ignored: true,
            copied_index,
            identity: 1,
            account: None,
        },
        deadline: fixtures::DEADLINE,
        identity: Some(fixtures::identity()),
    });
}

fn checkout_args(copied_index: bool) -> List<&'static [u8]> {
    let mut args = List::with_capacity(12);
    if copied_index {
        for word in [b"-c".as_slice(), b"core.checkStat=minimal", b"-c", b"core.trustctime=false"] {
            args.push(word).expect("room for stat settings");
        }
    }
    for word in [
        b"-c".as_slice(),
        b"remote.origin.promisor=true",
        GIT_DIR,
        WORK_TREE,
        b"checkout",
        b"--force",
        b"--detach",
        START,
    ] {
        args.push(word).expect("room for checkout args");
    }
    args
}

#[test]
fn only_the_first_copied_checkout_reduces_stat_then_refreshes_before_the_view() {
    let mut s = Started::new();
    for copied_index in [true, false] {
        checkout(&mut s, copied_index);
        run_git(&mut s, checkout_args(copied_index).as_slice(), b"", true);
        run_git(&mut s, CLEAN, b"", false);
        if copied_index {
            assert!(s.below.out.kernel.is_empty(), "the view must wait for the full refresh");
            run_git(&mut s, REFRESH, b"", false);
        }
        assert!(s.below.out.io.is_empty());
        assert_eq!(s.done(), None);
        view::empty(&mut s);
        assert_eq!(s.done(), Some((fixtures::OWNER, git::Done::Succeeded)));
        s.component.reclaim();
    }
    assert_eq!(s.done(), None);
    s.shutdown();
    assert!(s.component.is_empty());
}

#[test]
fn copied_checkout_reports_the_failed_invocation_without_writing_a_view() {
    let args = checkout_args(true);
    let steps = [(args.as_slice(), true), (CLEAN, false), (REFRESH, false)];
    let denied = b"fatal: Authentication failed for 'remote'\n";
    for (at, code, fault, word, tail) in [
        (0, 128, git::Fault::Refused, b"checkout".as_slice(), denied.as_slice()),
        (1, 1, git::Fault::Broken, b"clean", b"cannot remove file\n"),
        (2, 1, git::Fault::Broken, b"update-index", b""),
        (2, 128, git::Fault::Broken, b"update-index", b"fatal: unable to read index\n"),
    ] {
        let mut s = Started::new();
        checkout(&mut s, true);
        for &(args, sends_header) in &steps[..at] {
            run_git(&mut s, args, b"", sends_header);
        }
        let (args, sends_header) = steps[at];
        let (child, pipes) = spawn(&mut s, GIT, args, sends_header);
        let stdout = if (at, code) == (2, 1) { b"tracked.txt: needs update\n".as_slice() } else { b"" };
        settle(&mut s, child, &pipes, stdout, tail, Exit::Code(code));
        terminal(&mut s, failed(fault, word, tail));
    }
}
