//! Delivery's checkout metadata and exact commit parents (protocol/git-operations.md, 1.7).
use super::{
    fixtures::{self, Started},
    paging,
};
use crate::{
    Request,
    invocation::{self, Command, MergeParents, SnapshotCheck as Check},
};
use skein_io::Request as Io;
use temper_worker_domain_checkout::git;

fn delivery() -> Started {
    delivery_with_fresh_commit(false, fixtures::PARENT)
}

fn delivery_with_fresh_commit(fresh: bool, saved: git::Commit) -> Started {
    start(Started::new(), fresh, saved, None, None)
}

fn start(
    mut started: Started,
    fresh: bool,
    saved: git::Commit,
    remembered: Option<git::Commit>,
    pushed: Option<git::Commit>,
) -> Started {
    let mut op = fixtures::commit_op(remembered);
    let git::Op::Commit { snapshot, always, parent, .. } = &mut op else { unreachable!() };
    *always = fresh;
    *parent = saved;
    *snapshot = Some(git::Snapshot { remote: Box::from(fixtures::REMOTE), account: Some(7), pushed });
    started.down(Request::Io {
        owner: fixtures::OWNER,
        op,
        deadline: fixtures::DEADLINE,
        identity: Some(fixtures::identity()),
    });
    started
}

fn answer(started: &mut Started, command: Command, code: u8, stdout: &[u8]) {
    let request = started.below.out.io.pop().expect("next invocation");
    let Io::Spawn { spawn, .. } = &request else { panic!("spawn: {request:?}") };
    assert_eq!(spawn.args, invocation::arguments_at(&command, Some(b"gitdirs/7/app"), Some(b"workspaces/7/app")));
    let mut credential = false;
    let mut index = None;
    for word in &spawn.env {
        if word.starts_with(b"GIT_CONFIG_VALUE_0=Authorization: ") {
            credential = true;
        }
        if word.starts_with(b"GIT_INDEX_FILE=") {
            assert!(index.replace(word.as_ref()).is_none());
        }
    }
    if let Command::SnapshotFetch { .. } = command {
        assert!(credential);
    } else {
        assert!(!credential, "only the remote fetch carries credentials");
    }
    if let Command::SnapshotCheck(
        Check::Stage { .. } | Check::Tree { .. } | Check::Bases { .. } | Check::Read { .. } | Check::Drops { .. },
    ) = command
    {
        assert_eq!(index, Some(b"GIT_INDEX_FILE=/srv/worker/gitdirs/7/app/temper-scan".as_slice()));
    } else {
        assert_eq!(index, None, "the scratch index is private to validation");
    }
    started.below.out.io.push(request);
    let (child, pipes) = started.spawned();
    let output = usize::from(pipes.len() == 3);
    started.stdout(pipes[output], stdout);
    started.end(pipes[output]);
    started.end(pipes[output.checked_add(1).expect("stderr pipe")]);
    started.exited(child, code);
    started.closed(child, &pipes);
}

fn line(commit: git::Commit) -> Box<[u8]> {
    invocation::joined(&[&invocation::hex(commit), b"\n"])
}

fn committed_parents(second: Option<git::Commit>) -> Option<MergeParents> {
    match second {
        Some(second) => Some(MergeParents { first: fixtures::PARENT, second }),
        None => None,
    }
}

fn read_head(started: &mut Started, head: git::Commit, second: Option<git::Commit>) {
    let bytes = match second {
        Some(second) => {
            invocation::joined(&[&invocation::hex(head), b" ", &invocation::hex(fixtures::PARENT), b" ", &line(second)])
        }
        None => invocation::joined(&[&invocation::hex(head), b" ", &line(fixtures::PARENT)]),
    };
    answer(started, Command::SnapshotHead, 0, &bytes);
}

fn remote(
    started: &mut Started,
    head: git::Commit,
    merging: Option<git::Commit>,
    parents: MergeParents,
    reachable: bool,
) {
    answer(started, Command::SnapshotFetch { remote: fixtures::REMOTE.into(), head, merging, parents }, 0, b"");
    let parent_line = line(parents.second);
    answer(
        started,
        Command::SnapshotReachable { head, merging, parents },
        0,
        if reachable { &parent_line } else { b"" },
    );
}

fn check(started: &mut Started, command: Check, code: u8, stdout: &[u8]) {
    answer(started, Command::SnapshotCheck(command), code, stdout);
}

fn stage(started: &mut Started, parents: MergeParents, tree: git::Commit) {
    paging::copy(started);
    check(started, Check::Stage { parents }, 0, b"");
    check(started, Check::Tree { parents }, 0, &line(tree));
}

fn list(started: &mut Started, parents: MergeParents, tree: git::Commit, base: git::Commit, code: u8, paths: &[u8]) {
    stage(started, parents, tree);
    before_listing(started, parents, tree, base);
    check(started, Check::Drops { parents, tree, base }, code, paths);
}

fn before_listing(started: &mut Started, parents: MergeParents, tree: git::Commit, base: git::Commit) {
    check(started, Check::Bases { parents, tree }, 0, &line(base));
    check(started, Check::Read { parents, tree, base }, 0, b"");
}

#[test]
fn a_staged_merge_delivered_keeps_its_second_parent() {
    let mut started = delivery();
    let head = fixtures::COMMIT;
    let second = fixtures::PARENT;
    read_head(&mut started, head, None);
    answer(&mut started, Command::SnapshotMerge { head, committed: None }, 0, &line(second));
    let parents = MergeParents { first: head, second };
    remote(&mut started, head, Some(second), parents, true);
    // Staging the resolution removed the unmerged index entries; MERGE_HEAD remains.
    answer(&mut started, Command::Unmerged, 0, b"");
    list(&mut started, parents, head, fixtures::PARENT, 0, b"");
    paging::removed(&mut started);
    answer(&mut started, Command::CommitTree { tree: head, parent: head, merging: Some(second) }, 0, &line(second));
    answer(&mut started, Command::SnapshotReset { commit: second }, 0, b"");
    let ops = super::view::copy(&mut started, &[(b"HEAD", &line(second))], false);
    assert!(ops.as_slice().contains(&skein_io::kernel::Op::Remove {
        dir: skein_io::kernel::Fd::new(10),
        name: b"MERGE_HEAD".as_slice().into(),
        directory: false
    }));
    assert_eq!(started.done(), Some((fixtures::OWNER, git::Done::Committed { commit: second })));
    assert!(started.below.out.io.is_empty());
}

#[test]
fn a_local_commit_is_delivered_without_replacement() {
    for second in [None, Some(fixtures::PARENT)] {
        let mut started = delivery();
        let head = fixtures::COMMIT;
        read_head(&mut started, head, second);
        let committed = committed_parents(second);
        answer(&mut started, Command::SnapshotMerge { head, committed }, 1, b"");
        if let Some(parents) = committed {
            remote(&mut started, head, None, parents, true);
            list(&mut started, parents, head, fixtures::PARENT, 0, b"");
            paging::removed(&mut started);
            answer(&mut started, Command::SnapshotCheck(Check::Changed { head, tree: head }), 0, b"");
        } else {
            answer(&mut started, Command::Add, 0, b"");
            answer(&mut started, Command::DiffIndex { parent: head }, 0, b"");
        }
        super::view::empty(&mut started);
        assert_eq!(started.done(), Some((fixtures::OWNER, git::Done::Committed { commit: head })));
        assert!(started.below.out.io.is_empty(), "no replacement commit or reset");
    }
}

fn pushed_merge(head: git::Commit) -> Started {
    let mut started = start(Started::new(), false, head, None, Some(head));
    let second = fixtures::PARENT;
    read_head(&mut started, head, Some(second));
    answer(&mut started, Command::SnapshotMerge { head, committed: committed_parents(Some(second)) }, 1, b"");
    answer(&mut started, Command::Add, 0, b"");
    started
}

#[test]
fn edits_on_a_pushed_merge_commit_on_head_without_rechecking() {
    let (head, tree) = (fixtures::COMMIT, fixtures::PARENT);
    let mut started = pushed_merge(head);
    answer(&mut started, Command::DiffIndex { parent: head }, 1, b"");
    answer(&mut started, Command::WriteTree, 0, &line(tree));
    answer(&mut started, Command::CommitTree { tree, parent: head, merging: None }, 0, &line(tree));
    answer(&mut started, Command::SnapshotReset { commit: tree }, 0, b"");
    super::view::empty(&mut started);
    assert_eq!(started.done(), Some((fixtures::OWNER, git::Done::Committed { commit: tree })));
}

#[test]
fn an_unchanged_pushed_merge_keeps_head_without_rechecking() {
    let head = fixtures::COMMIT;
    let mut started = pushed_merge(head);
    answer(&mut started, Command::DiffIndex { parent: head }, 0, b"");
    super::view::empty(&mut started);
    assert_eq!(started.done(), Some((fixtures::OWNER, git::Done::Committed { commit: head })));
}

#[test]
fn a_second_parent_only_in_the_checkout_refuses_delivery_before_staging() {
    for committed in [false, true] {
        let mut started = delivery();
        let head = fixtures::COMMIT;
        let second = fixtures::PARENT;
        let parent = committed.then_some(second);
        read_head(&mut started, head, parent);
        let parent_line = line(second);
        answer(
            &mut started,
            Command::SnapshotMerge { head, committed: committed_parents(parent) },
            u8::from(committed),
            if committed { b"" } else { &parent_line },
        );
        let first = if committed { fixtures::PARENT } else { head };
        remote(&mut started, head, (!committed).then_some(second), MergeParents { first, second }, false);
        super::view::empty(&mut started);
        assert_eq!(
            started.done(),
            Some((
                fixtures::OWNER,
                git::Done::ParentUnreachable { head, merging: (!committed).then_some(second), parent: second }
            ))
        );
        assert!(started.below.out.io.is_empty());
    }
}

#[test]
fn a_checked_delivery_after_an_unchecked_save_makes_a_fresh_equal_tree_commit() {
    let mut started = delivery_with_fresh_commit(true, fixtures::COMMIT);
    let saved = fixtures::COMMIT;
    let checked = fixtures::PARENT;
    read_head(&mut started, saved, None);
    answer(&mut started, Command::SnapshotMerge { head: saved, committed: None }, 1, b"");
    answer(&mut started, Command::Add, 0, b"");
    answer(&mut started, Command::WriteTree, 0, &line(saved));
    answer(&mut started, Command::CommitTree { tree: saved, parent: saved, merging: None }, 0, &line(checked));
    answer(&mut started, Command::SnapshotReset { commit: checked }, 0, b"");
    super::view::empty(&mut started);
    assert_eq!(started.done(), Some((fixtures::OWNER, git::Done::Committed { commit: checked })));
    assert_ne!(saved, checked);
    assert!(started.below.out.io.is_empty());
}

#[test]
fn a_producers_local_commit_after_an_unchecked_save_is_kept() {
    let mut started = delivery_with_fresh_commit(true, fixtures::PARENT);
    let head = fixtures::COMMIT;
    read_head(&mut started, head, None);
    answer(&mut started, Command::SnapshotMerge { head, committed: None }, 1, b"");
    answer(&mut started, Command::Add, 0, b"");
    answer(&mut started, Command::DiffIndex { parent: head }, 0, b"");
    super::view::empty(&mut started);
    assert_eq!(started.done(), Some((fixtures::OWNER, git::Done::Committed { commit: head })));
    assert!(started.below.out.io.is_empty(), "the producer's commit already replaces the unchecked head");
}

#[test]
fn a_local_catch_up_reset_moves_head_with_no_checkout_or_clean() {
    let mut started = Started::new();
    let op = git::Op::Reset { at: fixtures::at(), commit: fixtures::COMMIT };
    assert!(!op.is_remote());
    started.down(Request::Io { owner: fixtures::OWNER, op, deadline: fixtures::DEADLINE, identity: None });
    answer(&mut started, Command::SnapshotReset { commit: fixtures::COMMIT }, 0, b"");
    super::view::empty(&mut started);
    assert_eq!(started.done(), Some((fixtures::OWNER, git::Done::Committed { commit: fixtures::COMMIT })));
    assert!(started.below.out.io.is_empty());
}

#[test]
fn a_snapshot_refuses_paths_left_at_the_merge_base() {
    const PATH: &[u8] = b"jig/testing/jig-channel-kit/src/restarts.rs";
    const WORDS: &[u8] = b"delivery drops what merging 1111111111111111111111111111111111111111 brings: jig/testing/jig-channel-kit/src/restarts.rs is as their merge base 2222222222222222222222222222222222222222 has it";
    const RETRY: &[u8] = b"; take 1111111111111111111111111111111111111111's side of each and deliver again";
    let second = invocation::object(b"1111111111111111111111111111111111111111").expect("second parent");
    let base = invocation::object(b"2222222222222222222222222222222222222222").expect("merge base");
    let head = fixtures::COMMIT;
    let tree = fixtures::PARENT;
    for (committed, remembered, pushed, more, conflicts, stdout) in [
        (false, false, Some(head), b"".as_slice(), 4, 512),
        (false, true, Some(head), b"second\0", 4, 512),
        (true, false, None, b"second\0", 1, 512),
        (true, false, Some(base), &[b'x'; 150], 4, 160),
    ] {
        let mut started = Started::new();
        started.component.checkout.conflicts = conflicts;
        started.component.checkout.path_bytes = 128;
        started.component.limits.stdout_bytes = stdout;
        let mut started = start(started, false, head, remembered.then_some(second), pushed);
        let commits = committed.then_some(MergeParents { first: fixtures::PARENT, second });
        let merging = (!committed).then_some(second);
        let in_progress = !committed && !remembered;
        read_head(&mut started, head, committed.then_some(second));
        let id = line(second);
        answer(
            &mut started,
            Command::SnapshotMerge { head, committed: commits },
            u8::from(!in_progress),
            if in_progress { &id } else { b"" },
        );
        let parents = commits.unwrap_or(MergeParents { first: head, second });
        remote(&mut started, head, merging, parents, true);
        if merging.is_some() {
            answer(&mut started, Command::Unmerged, 0, b"shared.txt\0");
            paging::scan(&mut started, &[b"shared.txt"], None);
        }
        let paths = invocation::joined(&[PATH, b"\0", more, if more.last() == Some(&b'x') { b"\0" } else { b"" }]);
        list(&mut started, parents, tree, base, 0, &paths);
        paging::removed(&mut started);
        let Some((owner, git::Done::FailedWithOutput { fault, diagnostic })) = started.done() else {
            panic!("merge refusal")
        };
        assert_eq!(owner, fixtures::OWNER);
        assert_eq!(fault, git::Fault::Refused);
        assert_eq!(diagnostic.command(), Some(b"diff-index".as_slice()));
        let extra = if more.is_empty() { b"".as_slice() } else { b", as are others" };
        assert_eq!(diagnostic.output(), &*invocation::joined(&[WORDS, extra, RETRY]));
        assert!(started.below.out.io.is_empty(), "no real staging, commit or reset");
    }
}

#[test]
fn only_one_merge_base_is_used_for_the_listing() {
    let head = fixtures::COMMIT;
    let second = fixtures::PARENT;
    let parents = MergeParents { first: head, second };
    let tree = second;
    for (code, stdout) in [(1, Box::from(b"".as_slice())), (0, invocation::joined(&[&line(head), &line(second)]))] {
        let mut started = delivery();
        read_head(&mut started, head, None);
        answer(&mut started, Command::SnapshotMerge { head, committed: None }, 0, &line(second));
        remote(&mut started, head, Some(second), parents, true);
        answer(&mut started, Command::Unmerged, 0, b"");
        stage(&mut started, parents, tree);
        check(&mut started, Check::Bases { parents, tree }, code, &stdout);
        paging::removed(&mut started);
        answer(&mut started, Command::CommitTree { tree, parent: head, merging: Some(second) }, 0, &line(tree));
        answer(&mut started, Command::SnapshotReset { commit: tree }, 0, b"");
        super::view::empty(&mut started);
        assert_eq!(started.done(), Some((fixtures::OWNER, git::Done::Committed { commit: tree })));
    }
}

#[test]
fn edits_after_a_kept_committed_merge_commit_on_head_alone() {
    let (head, other) = (fixtures::COMMIT, fixtures::PARENT);
    let mut started = start(Started::new(), false, other, None, Some(other));
    let parents = MergeParents { first: other, second: head };
    read_head(&mut started, head, Some(head));
    answer(&mut started, Command::SnapshotMerge { head, committed: Some(parents) }, 1, b"");
    remote(&mut started, head, None, parents, true);
    list(&mut started, parents, other, other, 0, b"");
    paging::removed(&mut started);
    check(&mut started, Check::Changed { head, tree: other }, 1, b"");
    answer(&mut started, Command::CommitTree { tree: other, parent: head, merging: None }, 0, &line(other));
    answer(&mut started, Command::SnapshotReset { commit: other }, 0, b"");
    super::view::empty(&mut started);
    assert_eq!(started.done(), Some((fixtures::OWNER, git::Done::Committed { commit: other })));
}

#[test]
fn a_listing_fault_or_cancellation_removes_the_scratch_index_and_its_lock() {
    let (head, second) = (fixtures::COMMIT, fixtures::PARENT);
    let parents = MergeParents { first: head, second };
    for cancel in [false, true] {
        let mut started = delivery();
        read_head(&mut started, head, None);
        answer(&mut started, Command::SnapshotMerge { head, committed: None }, 0, &line(second));
        remote(&mut started, head, Some(second), parents, true);
        answer(&mut started, Command::Unmerged, 0, b"");
        stage(&mut started, parents, head);
        before_listing(&mut started, parents, head, second);
        if cancel {
            let (child, pipes) = started.spawned();
            started.down(Request::CancelIo { owner: fixtures::OWNER });
            started.exited(child, 0);
            started.closed(child, &pipes);
        } else {
            check(&mut started, Check::Drops { parents, tree: head, base: second }, 128, b"");
        }
        paging::removed(&mut started);
        let Some((_, git::Done::FailedWithOutput { fault, .. })) = started.done() else { panic!("listing stops") };
        assert_eq!(fault, if cancel { git::Fault::Cancelled } else { git::Fault::Broken });
        assert!(started.below.out.io.is_empty());
    }
}
