use super::fixtures::{self, SWEEP_CURSOR};
use crate::{Event, Request, Unusable};
use alloc::boxed::Box;
use skein_io::kernel::{self, Error, Fd, Op, OpenHow};
use skein_lib::{Decimal, Duration, Time};
use temper_worker_domain_checkout::git;

// Trash mkdir and open, making and home aside, then five mkdirs.
const BEFORE_OPEN_WORKSPACES: u8 = 9;
// The layout has already reserved the trash names for making, home and warming.
const WORKSPACE_TRASH: &[u8] = b"1003";
const GITDIR_TRASH: &[u8] = b"1004";

fn directory(dir: Fd, name: &[u8]) -> Op {
    Op::MakeDirectory { dir, name: Box::from(name), mode: 0o700 }
}
fn open(path: &[u8], how: OpenHow) -> Op {
    Op::Open { root: Fd::new(3), path: Box::from(path), how }
}
fn rename(from_dir: Fd, from: &[u8], to: &[u8]) -> Op {
    Op::Rename { from_dir, from: Box::from(from), to_dir: fixtures::TRASH, to: Box::from(to), no_replace: true }
}
fn base_directories(existing: bool) -> [(Op, Option<Error>); 5] {
    let root = Fd::new(3);
    [
        (rename(root, b"warming", b"1002"), if existing { None } else { Some(Error::NotFound) }),
        (directory(root, b"warming"), None),
        (open(b"warming", OpenHow::DirectoryNoFollow), None),
        (directory(root, b"bases"), if existing { Some(Error::Exists) } else { None }),
        (open(b"bases", OpenHow::DirectoryNoFollow), None),
    ]
}
fn remove(dir: Fd, name: &[u8], directory: bool) -> Op {
    Op::Remove { dir, name: Box::from(name), directory }
}
fn unmerged(component: &mut fixtures::Started, files: &[u8]) {
    component.down(Request::Io {
        owner: fixtures::OWNER,
        op: fixtures::commit_op(Some(fixtures::COMMIT)),
        deadline: fixtures::DEADLINE,
        identity: Some(fixtures::identity()),
    });
    let (child, pipes) = component.spawned();
    component.stdout(pipes[0], files);
    component.end(pipes[0]);
    component.end(pipes[1]);
    component.exited(child, 0);
    component.closed(child, &pipes);
}
#[test]
fn the_start_opens_existing_directories_for_the_selective_sweep() {
    for existing in [true, false] {
        let mut component = open_layout(existing);
        component.finish_layout();
        assert_eq!(component.below.out.events.pop(), Some(Event::Started));
    }
}

fn open_layout(existing: bool) -> fixtures::Started {
    let mut component = fixtures::Started::version_checked();
    let exists = if existing { Some(Error::Exists) } else { None };
    let missing = if existing { None } else { Some(Error::NotFound) };
    for (operation, error) in [
        (directory(Fd::new(3), b"trash"), exists),
        (open(b"trash", OpenHow::DirectoryNoFollow), None),
        (rename(Fd::new(3), b"making", b"1000"), missing),
        (rename(Fd::new(3), b"home", b"1001"), missing),
        (directory(Fd::new(3), b"workspaces"), exists),
        (directory(Fd::new(3), b"gitdirs"), exists),
        (directory(Fd::new(3), b"stores"), exists),
        (directory(Fd::new(3), b"making"), None),
        (directory(Fd::new(3), b"home"), None),
        (open(b"workspaces", OpenHow::DirectoryNoFollow), None),
        (open(b"gitdirs", OpenHow::DirectoryNoFollow), None),
        (open(b"stores", OpenHow::DirectoryNoFollow), None),
        (open(b"making", OpenHow::DirectoryNoFollow), None),
    ]
    .into_iter()
    .chain(base_directories(existing))
    {
        assert_eq!(component.file_operation(), operation);
        assert_eq!(component.below.out.events.pop(), None);
        if let Some(error) = error {
            component.complete_err(error);
        } else {
            component.complete_ok();
        }
    }
    component
}

#[test]
fn a_start_skips_a_trash_name_left_by_an_earlier_start() {
    let mut component = fixtures::Started::version_checked();
    component.file_operation();
    component.complete_err(Error::Exists);
    component.file_operation();
    component.complete_ok();
    assert_eq!(component.file_operation(), rename(Fd::new(3), b"making", b"1000"));
    component.complete_err(Error::Exists);
    assert_eq!(component.file_operation(), rename(Fd::new(3), b"making", b"1001"));
    component.complete_ok();
    assert_eq!(component.file_operation(), rename(Fd::new(3), b"home", b"1002"));
}

#[test]
fn make_renames_the_old_workspace_aside_and_makes_it_empty() {
    let mut component = fixtures::Started::laid_out();
    component.down(fixtures::make(fixtures::OWNER, fixtures::WORKSPACE));
    assert_eq!(component.file_operation(), rename(fixtures::WORKSPACES, b"7", b"1000"));
    component.complete_ok();
    assert_eq!(component.file_operation(), rename(fixtures::GITDIRS, b"7", b"1001"));
    component.complete_ok();
    assert_eq!(component.file_operation(), directory(fixtures::WORKSPACES, b"7"));
    component.complete_ok();
    assert_eq!(component.file_operation(), directory(fixtures::GITDIRS, b"7"));
    component.complete_ok();
    assert_eq!(component.done(), Some((fixtures::OWNER, git::Done::Succeeded)));
}

#[test]
fn make_accepts_only_a_missing_source_after_a_failed_rename() {
    let rows = [(Error::NotFound, true), (Error::NotEmpty, false), (Error::Permission, false)];
    for (error, creates) in rows {
        let mut component = fixtures::Started::laid_out();
        component.down(fixtures::make(fixtures::OWNER, fixtures::WORKSPACE));
        assert_eq!(component.file_operation(), rename(fixtures::WORKSPACES, b"7", b"1000"));
        component.complete_err(error);
        if creates {
            assert_eq!(component.file_operation(), rename(fixtures::GITDIRS, b"7", b"1001"));
            component.complete_err(Error::NotFound);
            assert_eq!(component.file_operation(), directory(fixtures::WORKSPACES, b"7"));
            component.complete_ok();
            assert_eq!(component.file_operation(), directory(fixtures::GITDIRS, b"7"));
            component.complete_ok();
            assert_eq!(component.done(), Some((fixtures::OWNER, git::Done::Succeeded)), "{error:?}");
        } else {
            assert_eq!(
                component.done(),
                Some((fixtures::OWNER, git::Done::Failed { fault: git::Fault::Broken })),
                "{error:?}"
            );
            assert_eq!(component.file_operation(), open(b"trash", OpenHow::DirectoryNoFollow));
        }
    }
}

#[test]
fn a_merging_commit_with_markers_left_ends_conflicted_staging_nothing() {
    let mut component = fixtures::Started::laid_out();
    unmerged(&mut component, b"first\0second\0");
    for path in [b"workspaces/7/app/first".as_slice(), b"workspaces/7/app/second"] {
        assert_eq!(component.file_operation(), open(path, OpenHow::ReadNoFollow));
        component.complete_ok();
        for bytes in [b"one\n<<<<".as_slice(), b"<<< ours\n", b""] {
            let Op::Read { .. } = component.file_operation() else { panic!("expected Read") };
            component.read(bytes);
        }
        let Op::Close { .. } = component.file_operation() else { panic!("expected Close") };
        component.complete_ok();
    }
    super::view::empty(&mut component);
    assert_eq!(
        component.done(),
        Some((
            fixtures::OWNER,
            git::Done::conflicted(Box::new([Box::from(&b"first"[..]), Box::from(&b"second"[..])]), false)
        ))
    );
    assert!(component.below.out.io.is_empty(), "nothing staged");
}

#[test]
fn a_conflicted_path_gone_a_directory_or_a_link_holds_no_marker() {
    for error in [Error::NotFound, Error::IsADirectory, Error::TooManyLinks, Error::NotAFile] {
        let mut component = fixtures::Started::laid_out();
        unmerged(&mut component, b"first\0");
        assert_eq!(component.file_operation(), open(b"workspaces/7/app/first", OpenHow::ReadNoFollow));
        if error == Error::IsADirectory {
            component.complete_ok();
            let Op::Read { at: 0, .. } = component.file_operation() else { panic!("expected first Read") };
            component.complete_err(error);
            let Op::Close { .. } = component.file_operation() else { panic!("expected Close") };
            component.complete_ok();
        } else {
            component.complete_err(error);
        }
        let request = component.below.out.io.pop().expect("add spawn");
        let skein_io::Request::Spawn { spawn, .. } = request else { panic!("expected Add") };
        assert!(spawn.args.contains(&Box::from(b"add".as_slice())), "{error:?}");
        assert_eq!(component.done(), None);
    }
}

const PARENT_CURSOR: Fd = Fd::new(31);
const MINUTE: Duration = Duration::from_secs(60);

fn sweep_file(component: &mut fixtures::Started, name: &[u8], result: Result<kernel::Done, Error>) {
    component.sweep_page(SWEEP_CURSOR, &[(name, kernel::Kind::File)]);
    assert_eq!(component.file_operation(), remove(fixtures::TRASH, name, false));
    component.complete(result);
}
fn open_parent(component: &mut fixtures::Started, name: &[u8], path: &[u8]) {
    component.sweep_page(SWEEP_CURSOR, &[(name, kernel::Kind::Directory)]);
    assert_eq!(component.file_operation(), remove(fixtures::TRASH, name, false));
    component.complete_err(Error::IsADirectory);
    assert_eq!(component.file_operation(), open(path, OpenHow::DirectoryNoFollow));
    component.complete(Ok(kernel::Done::Fd(PARENT_CURSOR)));
}
fn close_parent(component: &mut fixtures::Started, name: &[u8]) {
    component.sweep_page(PARENT_CURSOR, &[]);
    assert_eq!(component.file_operation(), Op::Close { fd: PARENT_CURSOR });
    component.complete_ok();
    assert_eq!(component.file_operation(), remove(fixtures::TRASH, name, true));
}
fn report(component: &mut fixtures::Started, path: &[u8], error: Error) {
    assert_eq!(component.below.out.events.pop(), Some(Event::Unswept { path: path.into(), error }));
}
fn fail_make(component: &mut fixtures::Started) {
    component.down(fixtures::make(fixtures::OWNER, fixtures::WORKSPACE));
    let Op::Rename { .. } = component.file_operation() else { panic!("expected Make rename") };
    component.complete_err(Error::Permission);
    assert_eq!(component.done(), Some((fixtures::OWNER, git::Done::Failed { fault: git::Fault::Broken })));
    component.component.reclaim();
}

#[test]
fn the_sweep_removes_files_and_moves_subdirectories_up_into_trash() {
    let mut component = fixtures::Started::sweep_pending();
    component.open_sweep();
    open_parent(&mut component, b"old", b"trash/old");
    component.sweep_page(PARENT_CURSOR, &[(b"nested", kernel::Kind::Directory)]);
    assert_eq!(component.file_operation(), remove(PARENT_CURSOR, b"nested", false));
    component.complete_err(Error::IsADirectory);
    assert_eq!(component.file_operation(), rename(PARENT_CURSOR, b"nested", b"1000"));
    component.complete_err(Error::Exists);
    assert_eq!(component.file_operation(), rename(PARENT_CURSOR, b"nested", b"1001"));
    component.complete_ok();
    close_parent(&mut component, b"old");
    component.complete_ok();
    sweep_file(&mut component, b"file", Ok(kernel::Done::Nothing));
    component.end_sweep();
    component.empty_sweep();
    assert!(component.below.out.kernel.is_empty());
}

#[test]
fn the_sweep_sets_aside_an_entry_and_continues_on_the_same_cursor() {
    let mut component = fixtures::Started::sweep_pending();
    component.open_sweep();
    sweep_file(&mut component, b"1", Err(Error::Permission));
    sweep_file(&mut component, b"2", Ok(kernel::Done::Nothing));
    sweep_file(&mut component, b"3", Ok(kernel::Done::Nothing));
    component.end_sweep();
    report(&mut component, b"trash/1", Error::Permission);
    assert_eq!(component.below.out.events.pop(), None);
    component.open_sweep();
}

#[test]
fn the_sweep_reports_the_stuck_child_not_its_nonempty_parent() {
    let mut component = fixtures::Started::sweep_pending();
    component.open_sweep();
    open_parent(&mut component, b"4", b"trash/4");
    component.sweep_page(PARENT_CURSOR, &[(b"target", kernel::Kind::Directory), (b"a", kernel::Kind::File)]);
    assert_eq!(component.file_operation(), remove(PARENT_CURSOR, b"target", false));
    component.complete_err(Error::IsADirectory);
    assert_eq!(component.file_operation(), rename(PARENT_CURSOR, b"target", b"1000"));
    component.complete_err(Error::Permission);
    assert_eq!(component.file_operation(), remove(PARENT_CURSOR, b"a", false));
    component.complete_ok();
    close_parent(&mut component, b"4");
    component.complete_err(Error::NotEmpty);
    sweep_file(&mut component, b"5", Err(Error::NotFound));
    component.end_sweep();
    report(&mut component, b"trash/4/target", Error::Permission);
    assert_eq!(component.below.out.events.pop(), None);
}

#[test]
fn a_set_aside_path_is_reported_again_only_on_change_or_return() {
    let mut component = fixtures::Started::sweep_pending();
    component.open_sweep();
    for (error, reported) in [(Error::Permission, true), (Error::Permission, false), (Error::ReadOnly, true)] {
        sweep_file(&mut component, b"1", Err(error));
        component.end_sweep();
        if reported {
            report(&mut component, b"trash/1", error);
        }
        assert_eq!(component.below.out.events.pop(), None);
        component.fire(component.now.saturating_add(MINUTE));
        component.open_sweep();
    }
    sweep_file(&mut component, b"1", Ok(kernel::Done::Nothing));
    component.end_sweep();
    component.open_sweep();
    sweep_file(&mut component, b"1", Err(Error::ReadOnly));
    component.end_sweep();
    report(&mut component, b"trash/1", Error::ReadOnly);
    assert_eq!(component.below.out.events.pop(), None);
}

#[test]
fn a_full_report_table_makes_room_only_at_the_end_of_a_pass() {
    let mut component = fixtures::Started::sweep_pending();
    component.open_sweep();
    for number in 1..=64 {
        let name = Decimal::of(number);
        sweep_file(&mut component, name.as_bytes(), Err(Error::Permission));
        let path = crate::invocation::joined(&[b"trash/", name.as_bytes()]);
        report(&mut component, &path, Error::Permission);
    }
    sweep_file(&mut component, b"65", Err(Error::Permission));
    component.end_sweep();
    assert_eq!(component.below.out.events.pop(), None);
    component.fire(component.now.saturating_add(MINUTE));
    component.open_sweep();
    sweep_file(&mut component, b"1", Ok(kernel::Done::Nothing));
    for number in 2..=64 {
        sweep_file(&mut component, Decimal::of(number).as_bytes(), Err(Error::Permission));
    }
    sweep_file(&mut component, b"65", Err(Error::Permission));
    assert_eq!(component.below.out.events.pop(), None);
    component.end_sweep();
    component.open_sweep();
    sweep_file(&mut component, b"65", Err(Error::Permission));
    component.end_sweep();
    report(&mut component, b"trash/65", Error::Permission);
    assert_eq!(component.below.out.events.pop(), None);
}

#[test]
fn a_stalled_sweep_retries_a_minute_after_ending_then_repeats_on_progress() {
    let mut component = fixtures::Started::sweep_pending();
    component.open_sweep();
    sweep_file(&mut component, b"1", Err(Error::Permission));
    assert_eq!(component.component.next_deadline(), None);
    let end = Time::from_nanos(17);
    component.now = end;
    component.end_sweep();
    let due = end.saturating_add(MINUTE);
    let before = Time::from_nanos(due.as_nanos().checked_sub(1).expect("nonzero deadline"));
    assert_eq!(component.component.next_deadline(), Some(due));
    assert!(!component.component.is_due(before));
    component.fire(before);
    assert!(component.below.out.kernel.is_empty());
    assert!(component.component.is_due(due));
    component.fire(due);
    assert_eq!(component.component.next_deadline(), None);
    component.open_sweep();
    sweep_file(&mut component, b"1", Ok(kernel::Done::Nothing));
    component.end_sweep();
    component.empty_sweep();
    assert_eq!(component.component.next_deadline(), None);
    assert!(component.below.out.kernel.is_empty());
}

#[test]
fn a_make_ending_during_an_empty_pass_requests_another_pass() {
    let mut component = fixtures::Started::laid_out();
    fail_make(&mut component);
    component.open_sweep();
    let list = component.below.out.kernel.pop().expect("pass listing in flight");
    fail_make(&mut component);
    assert!(component.below.out.kernel.is_empty(), "one pass at a time");
    component.below.out.kernel.push(list);
    component.end_sweep();
    component.empty_sweep();
    assert!(component.below.out.kernel.is_empty());
    assert_eq!(component.component.next_deadline(), None);
}

#[test]
fn failure_to_open_trash_is_reported_and_retried() {
    let mut component = fixtures::Started::sweep_pending();
    assert_eq!(component.file_operation(), open(b"trash", OpenHow::DirectoryNoFollow));
    component.complete_err(Error::Permission);
    report(&mut component, b"trash", Error::Permission);
    assert_eq!(component.below.out.events.pop(), None);
    assert!(component.below.out.kernel.is_empty());
    assert_eq!(component.component.next_deadline(), Some(component.now.saturating_add(MINUTE)));
}

#[test]
fn an_unremovable_trash_entry_holds_back_no_other() {
    let mut component = fixtures::Started::sweep_pending();
    component.open_sweep();
    sweep_file(&mut component, b"first", Err(Error::Permission));
    sweep_file(&mut component, b"later", Ok(kernel::Done::Nothing));
    component.end_sweep();
    report(&mut component, b"trash/first", Error::Permission);
    assert_eq!(component.component.sweep_state(), (true, 1, true, Some(1000)));
    component.open_sweep();
    sweep_file(&mut component, b"first", Err(Error::Permission));
    component.end_sweep();
    assert_eq!(component.component.sweep_state(), (true, 2, true, Some(1000)));
    assert_eq!(component.component.next_deadline(), Some(component.now.saturating_add(MINUTE)));
    assert!(component.below.out.kernel.is_empty());
}

#[test]
fn each_refused_trash_removal_is_counted_across_passes() {
    let mut component = fixtures::Started::sweep_pending();
    component.open_sweep();
    sweep_file(&mut component, b"first", Err(Error::Permission));
    sweep_file(&mut component, b"second", Err(Error::Permission));
    sweep_file(&mut component, b"third", Ok(kernel::Done::Nothing));
    component.end_sweep();
    assert_eq!(component.component.sweep_state(), (true, 2, true, Some(1000)));
    component.open_sweep();
    sweep_file(&mut component, b"first", Err(Error::Permission));
    sweep_file(&mut component, b"second", Err(Error::Permission));
    component.end_sweep();
    assert_eq!(component.component.sweep_state(), (true, 4, true, Some(1000)));
}

#[test]
#[ignore = "worker disk: the sweep starts a pass only at a Make, a start or its retry, so what a Store or a run's git directory made again sets aside waits for the next (temper/docs/design/protocol/git-sweep.md, 4)"]
fn what_a_store_sets_aside_is_swept_without_a_make() {
    let mut component = fixtures::Started::laid_out();
    assert_eq!(component.component.sweep_state(), (false, 0, false, Some(1000)));
    component.down(Request::Io {
        owner: fixtures::OWNER,
        op: git::Op::Store {
            store: skein_lib::Token::new(9),
            aside: Some(skein_lib::Token::new(8)),
            remote: Box::from(fixtures::REMOTE),
            identity: 1,
            account: None,
            git: None,
        },
        deadline: fixtures::DEADLINE,
        identity: Some(fixtures::identity()),
    });
    assert_eq!(component.file_operation(), rename(fixtures::STORES, b"8", b"1000"));
    component.complete_ok();
    assert_eq!(
        component.file_operation(),
        Op::Open { root: fixtures::STORES, path: Box::from(b"9".as_slice()), how: OpenHow::DirectoryNoFollow }
    );
    component.complete_ok();
    assert_eq!(component.file_operation(), Op::Close { fd: fixtures::WORKSPACES });
    component.complete_ok();
    assert_eq!(component.done(), Some((fixtures::OWNER, git::Done::Succeeded)));
    assert!(!component.below.out.kernel.is_empty(), "Store's aside must start a sweep without Make or start");
    component.open_sweep();
    open_parent(&mut component, b"1000", b"trash/1000");
    close_parent(&mut component, b"1000");
    component.complete_ok();
    component.end_sweep();
    component.empty_sweep();
    assert_eq!(component.component.sweep_state(), (false, 0, false, Some(1001)));
}

#[test]
fn no_sweep_pass_starts_after_shutdown() {
    let mut component = fixtures::Started::sweep_pending();
    component.open_sweep();
    open_parent(&mut component, b"4", b"trash/4");
    let Op::List { fd: PARENT_CURSOR, .. } = component.file_operation() else { panic!("expected child list") };
    component.down(Request::Shutdown);
    component.complete_err(Error::Permission);
    for fd in [PARENT_CURSOR, SWEEP_CURSOR] {
        assert_eq!(component.file_operation(), Op::Close { fd });
        component.complete_ok();
    }
    component.close_directories();
    assert_eq!(component.below.out.events.pop(), None);
    assert!(component.component.is_empty());
    assert_eq!(component.component.next_deadline(), None);
}

#[test]
fn an_armed_sweep_does_not_keep_the_component_alive_after_shutdown() {
    let mut component = fixtures::Started::sweep_pending();
    component.open_sweep();
    sweep_file(&mut component, b"1", Err(Error::Permission));
    component.end_sweep();
    let due = component.component.next_deadline().expect("armed retry");
    component.shutdown();
    assert_eq!(component.component.next_deadline(), None);
    assert!(component.component.is_empty());
    component.fire(due);
    assert!(component.below.out.kernel.is_empty());
}

#[test]
fn a_scan_cancel_closes_the_open_file_before_its_terminal() {
    let mut component = fixtures::Started::laid_out();
    unmerged(&mut component, b"first\0");
    component.file_operation();
    component.down(Request::CancelIo { owner: fixtures::OWNER });
    assert_eq!(component.done(), None);
    component.complete_ok();
    assert_eq!(component.file_operation(), Op::Close { fd: fixtures::WORKSPACES });
    assert_eq!(component.done(), None);
    component.complete_ok();
    assert_eq!(
        component.done(),
        Some((
            fixtures::OWNER,
            git::Done::FailedWithOutput {
                fault: git::Fault::Cancelled,
                diagnostic: git::PushDiagnostic::empty().named(b"scan")
            }
        ))
    );
    assert!(component.below.out.io.is_empty());
}

#[test]
fn a_layout_failure_closes_descriptors_and_makes_the_start_unusable() {
    let mut component = fixtures::Started::version_checked();
    for _ in 0_u8..2 {
        component.file_operation();
        component.complete_ok();
    }
    component.file_operation();
    component.complete_err(Error::Permission);
    assert_eq!(
        component.below.out.events.pop(),
        Some(Event::Unusable { why: Unusable::Layout { error: Error::Permission } })
    );
    assert_eq!(component.file_operation(), Op::Close { fd: fixtures::TRASH });
    component.complete_ok();
    assert!(component.component.is_empty());
}

// temper/docs/design/domain/worker/checkouts.md, 26.
#[test]
fn a_start_sweeps_only_unmarked_workspaces_and_gitdirs() {
    for (state, state_byte) in [(git::KeptState::Kept, 0_u8), (git::KeptState::Held, 1_u8)] {
        let mut component = open_layout(true);
        let mark = read_startup_mark(&mut component, state, state_byte);
        recover_locks(&mut component);
        for (path, dir, trash) in [
            (b"workspaces".as_slice(), fixtures::WORKSPACES, WORKSPACE_TRASH),
            (b"gitdirs".as_slice(), fixtures::GITDIRS, GITDIR_TRASH),
        ] {
            open_directory(&mut component, path, dir);
            list_at(&mut component, dir, &[(b"7", kernel::Kind::Directory)]);
            list_at(&mut component, dir, &[(b"8", kernel::Kind::Directory)]);
            assert_eq!(component.file_operation(), rename(dir, b"8", trash));
            component.complete_ok();
            list_at(&mut component, dir, &[]);
            close_at(&mut component, dir);
        }
        component.finish_layout();
        assert_eq!(component.below.out.events.pop(), Some(Event::Started));
        assert_eq!(component.component.take_kept().as_ref(), &[mark]);
    }
}

fn read_startup_mark(component: &mut fixtures::Started, state: git::KeptState, state_byte: u8) -> git::Kept {
    let key = b"workstream";
    let repo = fixtures::at().repository;
    let when = 123_u64;
    let mark = skein_lib::bytes::concat(&[
        b"temper-kept 2\n",
        &when.to_be_bytes(),
        &[state_byte],
        &u32::try_from(key.len()).expect("test key fits").to_be_bytes(),
        key,
        &1_u32.to_be_bytes(),
        &u32::try_from(repo.len()).expect("test name fits").to_be_bytes(),
        &repo,
        &u32::try_from(fixtures::REMOTE.len()).expect("test remote fits").to_be_bytes(),
        fixtures::REMOTE,
        &fixtures::COMMIT.raw(),
        &[0, 0],
    ]);
    let mark_fd = Fd::new(32);
    assert_eq!(component.file_operation(), directory(Fd::new(3), b"kept"));
    component.complete_err(Error::Exists);
    open_directory(component, b"kept", fixtures::KEPT);
    list_at(component, fixtures::KEPT, &[(b"7", kernel::Kind::File)]);
    assert_eq!(
        component.file_operation(),
        Op::Open { root: fixtures::KEPT, path: b"7".as_slice().into(), how: OpenHow::ReadNoFollow }
    );
    component.complete(Ok(kernel::Done::Fd(mark_fd)));
    for (offset, bytes) in [(0, mark.as_ref()), (u64::try_from(mark.len()).expect("mark length fits"), b"")] {
        let Op::Read { fd, at, .. } = component.file_operation() else { panic!("read mark") };
        assert_eq!((fd, at), (mark_fd, offset));
        component.read(bytes);
    }
    close_at(component, mark_fd);
    assert_eq!(
        component.file_operation(),
        Op::Open { root: fixtures::WORKSPACES, path: b"7".as_slice().into(), how: OpenHow::DirectoryNoFollow }
    );
    component.complete(Ok(kernel::Done::Fd(mark_fd)));
    close_at(component, mark_fd);
    list_at(component, fixtures::KEPT, &[]);
    git::Kept {
        workspace: fixtures::WORKSPACE,
        key: key.as_slice().into(),
        state,
        when,
        repositories: Box::new([git::KeptRepository {
            name: repo,
            remote: fixtures::REMOTE.into(),
            commit: fixtures::COMMIT,
            merging: None,
            unchecked: false,
        }]),
    }
}

fn recover_locks(component: &mut fixtures::Started) {
    let cursor = Fd::new(32);
    for path in [b"workspaces/7/app/.git".as_slice(), b"gitdirs/7/app"] {
        open_directory(component, path, cursor);
        for name in [b"index.lock".as_slice(), b"HEAD.lock"] {
            assert_eq!(component.file_operation(), remove(cursor, name, false));
            component.complete_ok();
        }
        close_at(component, cursor);
    }
    open_directory(component, b"stores", cursor);
    list_at(component, cursor, &[(b"9", kernel::Kind::Directory)]);
    list_at(component, cursor, &[]);
    close_at(component, cursor);
    for path in [b"workspaces/7/app/.git/refs".as_slice(), b"gitdirs/7/app/refs", b"stores/9/refs/temper"] {
        open_directory(component, path, cursor);
        list_at(component, cursor, &[(b"branch", kernel::Kind::File)]);
        list_at(component, cursor, &[(b"branch.lock", kernel::Kind::File)]);
        assert_eq!(component.file_operation(), remove(cursor, b"branch.lock", false));
        component.complete_ok();
        list_at(component, cursor, &[]);
        close_at(component, cursor);
    }
}

fn open_directory(component: &mut fixtures::Started, path: &[u8], fd: Fd) {
    assert_eq!(component.file_operation(), open(path, OpenHow::DirectoryNoFollow));
    component.complete(Ok(kernel::Done::Fd(fd)));
}

fn list_at(component: &mut fixtures::Started, fd: Fd, entries: &[(&[u8], kernel::Kind)]) {
    let Op::List { fd: listed, .. } = component.file_operation() else { panic!("list startup directory") };
    assert_eq!(listed, fd);
    component.listing(entries);
}

fn close_at(component: &mut fixtures::Started, fd: Fd) {
    assert_eq!(component.file_operation(), Op::Close { fd });
    component.complete_ok();
}

#[test]
fn startup_refuses_workspaces_reached_through_a_link() {
    let mut component = fixtures::Started::version_checked();
    for _ in 0..BEFORE_OPEN_WORKSPACES {
        component.file_operation();
        component.complete_ok();
    }
    assert_eq!(component.file_operation(), open(b"workspaces", OpenHow::DirectoryNoFollow));
    component.complete_err(Error::TooManyLinks);
    assert_eq!(
        component.below.out.events.pop(),
        Some(Event::Unusable { why: Unusable::Layout { error: Error::TooManyLinks } })
    );
}

#[test]
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "the layout observer rejects any operation other than named directory operations"
)]
fn the_layout_never_names_the_pinned_agent_or_its_files() {
    let mut component = fixtures::Started::version_checked();
    let mut started = false;
    for _ in 0_u8..40 {
        let operation = component.start_file();
        let names: &[&[u8]] = match &operation {
            Op::MakeDirectory { name, .. } | Op::Remove { name, .. } => &[name],
            Op::Open { path, .. } => &[path],
            Op::Rename { from, to, .. } => &[from, to],
            Op::List { .. } | Op::Close { .. } | Op::Write { fd: fixtures::PROBE, .. } => &[],
            _ => panic!("unexpected layout operation: {operation:?}"),
        };
        for name in names {
            assert!(*name != b"agent" && !name.starts_with(b"agent/"), "pinned agent touched: {operation:?}");
        }
        if component.below.out.events.pop() == Some(Event::Started) {
            started = true;
            break;
        }
    }
    assert!(started, "the layout must finish without touching the pinned files");
}
