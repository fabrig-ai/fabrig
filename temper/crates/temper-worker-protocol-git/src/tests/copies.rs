//! Copy operations against a local Git fixture, without a forge or worker process.
use super::fixtures;
use crate::{
    invocation,
    sequence::{self, Next},
};
use skein_scratch::Scratch;
use std::{
    ffi::OsStr,
    fs,
    os::unix::{ffi::OsStrExt, fs::symlink},
    process::{Command, Output},
};
use temper_worker_domain_checkout::{FinishHook, git};

struct Tree(Scratch);

impl Tree {
    fn new(name: &str) -> Self {
        let tree = Self(Scratch::new(name));
        tree.git(&["init", "--quiet", "--initial-branch=copy"]);
        tree
    }

    fn command(&self) -> Command {
        let mut call = Command::new("git");
        call.current_dir(self.0.path()).env_clear();
        for pair in [
            ("GIT_AUTHOR_NAME", "Copy Holder"),
            ("GIT_AUTHOR_EMAIL", "holder@example.invalid"),
            ("GIT_COMMITTER_NAME", "Worker"),
            ("GIT_COMMITTER_EMAIL", "worker@example.invalid"),
            ("GIT_AUTHOR_DATE", "2001-02-03T00:00:00Z"),
            ("GIT_COMMITTER_DATE", "2001-02-03T00:00:00Z"),
            ("GIT_CONFIG_NOSYSTEM", "1"),
            ("GIT_CONFIG_GLOBAL", "/dev/null"),
            ("LC_ALL", "C"),
        ] {
            call.env(pair.0, pair.1);
        }
        call
    }

    fn git(&self, words: &[&str]) -> Output {
        let output = self.command().args(words).output().expect("git fixture ran");
        assert!(output.status.success(), "git {words:?}: {:?}", output.stderr);
        output
    }

    fn write(&self, name: &str, bytes: &[u8]) {
        let path = self.0.path().join(name);
        fs::create_dir_all(path.parent().expect("fixture file's parent")).expect("fixture directory");
        fs::write(path, bytes).expect("fixture file");
    }

    fn commit(&self, message: &str) -> git::Commit {
        self.git(&["add", "--all"]);
        self.git(&["commit", "--quiet", "-m", message]);
        self.head()
    }

    fn head(&self) -> git::Commit {
        invocation::object(self.git(&["rev-parse", "HEAD"]).stdout.trim_ascii()).expect("fixture head")
    }

    #[expect(clippy::disallowed_methods, reason = "the fixture passes a hexadecimal hash to git")]
    fn switch(&self, commit: git::Commit) {
        let hex = invocation::hex(commit);
        self.git(&["checkout", "--quiet", "--detach", core::str::from_utf8(&hex).expect("hex")]);
    }

    fn perform(&self, op: &git::Op) -> git::Done {
        self.perform_with_limits(op, &fixtures::checkout())
    }

    fn perform_with_limits(&self, op: &git::Op, limits: &temper_worker_domain_checkout::Limits) -> git::Done {
        let mut next = sequence::first(op);
        for _ in 0_u32..6 {
            if let Next::End(done) = next {
                return done;
            }
            let Next::Run(command) = next else {
                panic!("copy operations in this fixture are git invocations: {next:?}")
            };
            let args = invocation::arguments(&command);
            let mut child = self.command();
            for arg in args {
                child.arg(OsStr::from_bytes(&arg));
            }
            let result = child.output().expect("git operation ran");
            let code = u8::try_from(result.status.code().expect("git exited")).expect("exit byte");
            next = sequence::after(op, &command, code, &result.stdout, &result.stderr, 0, limits);
        }
        panic!("copy Git sequence did not end: {next:?}")
    }

    fn replay(&self, from: git::Commit, onto: git::Commit) -> git::Done {
        self.perform(&git::Op::Replay { at: fixtures::at(), from, onto, identity: 1, account: None })
    }
}

#[test]
fn a_warm_checkout_resets_tracked_and_keeps_only_ignored_leftovers() {
    let tree = Tree::new("warm-copy");
    tree.write(".gitignore", b"target/\n");
    tree.write("tracked.txt", b"start\n");
    let commit = tree.commit("Initial tree");
    for (keep_ignored, target_remains) in [(true, true), (false, false)] {
        tree.write("target/x", b"build output\n");
        tree.write("notes.txt", b"ordinary untracked file\n");
        tree.write("tracked.txt", b"edited\n");
        let done = tree.perform(&git::Op::CheckOut {
            at: fixtures::at(),
            commit,
            clean: true,
            keep_ignored,
            copied_index: false,
            identity: 1,
            account: None,
        });
        assert_eq!(done, git::Done::Succeeded);
        assert_eq!(fs::read(tree.0.path().join("tracked.txt")).expect("tracked file"), b"start\n");
        assert!(!tree.0.path().join("notes.txt").exists());
        assert_eq!(tree.0.path().join("target/x").exists(), target_remains);
    }
}

#[test]
fn finish_relation_follows_the_checked_trees_link_not_its_bytes() {
    let cases = [
        (None, None, FinishHook::None),
        (Some(b"deliver".as_slice()), None, FinishHook::None),
        (Some(b"deliver".as_slice()), Some((false, "deliver")), FinishHook::Other),
        (Some(b"deliver".as_slice()), Some((true, "deliver")), FinishHook::Same),
        (Some(b"deliver".as_slice()), Some((true, "./deliver")), FinishHook::Other),
        (Some(b"deliver".as_slice()), Some((true, "close")), FinishHook::Other),
        (None, Some((true, "deliver")), FinishHook::Other),
    ];
    for (deliver, finish, relation) in cases {
        let tree = Tree::new("finish-relation");
        tree.write("source", b"the checked tree\n");
        if let Some(bytes) = deliver {
            tree.write(".temper/hooks/deliver", bytes);
        }
        if let Some((link, target)) = finish {
            if link {
                fs::create_dir_all(tree.0.path().join(".temper/hooks")).expect("hook directory");
                symlink(target, tree.0.path().join(".temper/hooks/finish")).expect("finish link");
            } else {
                tree.write(".temper/hooks/finish", target.as_bytes());
            }
        }
        let commit = tree.commit("Checked tree");
        let hook = if deliver.is_some() {
            let hash = tree.git(&["rev-parse", "HEAD:.temper/hooks/deliver"]);
            Some(Box::from(hash.stdout.strip_suffix(b"\n").expect("git terminated the hash")))
        } else {
            None
        };
        // A newer live worktree must not change the evidence about this commit.
        tree.write(".temper/hooks/deliver", b"a different deliver hook\n");
        tree.write(".temper/hooks/merge", b"untracked hook\n");
        let op = git::Op::FinishHook { at: fixtures::at(), commit };
        assert_eq!(tree.perform(&op), git::Done::FinishHook { present: finish.is_some(), finish: relation, hook });
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the fixture passes a hexadecimal range to git")]
fn replay_keeps_the_commits_after_the_offer_on_the_squash() {
    let tree = Tree::new("replay-squash");
    tree.write("source", b"base");
    let root = tree.commit("Root");
    tree.write("offer", b"first part");
    tree.commit("First part of offer");
    tree.write("offer", b"offer");
    let from = tree.commit("Last part of offer");
    tree.write("new", b"first");
    tree.commit("First later save");
    tree.write("new", b"second");
    tree.commit("Second later save");
    let old = tree.head();
    tree.git(&["checkout", "--quiet", "-b", "merged"]);
    tree.write("side", b"side");
    tree.commit("Side save");
    tree.git(&["checkout", "--quiet", "copy"]);
    tree.git(&["merge", "--quiet", "--no-ff", "--no-edit", "merged"]);
    let old_merge = tree.head();
    tree.switch(root);
    tree.write("offer", b"offer");
    let onto = tree.commit("Squashed offer");
    tree.switch(old_merge);

    let git::Done::Replayed { commit } = tree.replay(from, onto) else { panic!("replay succeeds") };
    assert_eq!(commit, tree.head());
    let onto = invocation::hex(onto);
    let onto = core::str::from_utf8(&onto).expect("hex");
    let range = skein_lib::bytes::concat(&[onto.as_bytes(), b"..HEAD"]);
    let log = tree.git(&["log", "--reverse", "--format=%s", core::str::from_utf8(&range).expect("range")]);
    assert_eq!(log.stdout, b"First later save\nSecond later save\nSide save\n");
    assert_eq!(tree.git(&["rev-parse", "HEAD~3"]).stdout.trim_ascii(), onto.as_bytes());
    assert_ne!(commit, old);
    assert_eq!(fs::read(tree.0.path().join("new")).expect("later content"), b"second");
}

#[test]
fn replay_with_no_later_commit_takes_the_exact_onto_commit() {
    let tree = Tree::new("replay-empty");
    tree.write("source", b"base");
    let from = tree.commit("Offer");
    tree.write("source", b"onto");
    let onto = tree.commit("Landed tip");
    tree.switch(from);
    assert_eq!(tree.replay(from, onto), git::Done::Replayed { commit: onto });
    assert_eq!(tree.head(), onto);
}

#[test]
fn a_replay_conflict_names_the_path_and_leaves_the_old_tree() {
    let tree = Tree::new("replay-conflict");
    tree.write("source", b"base\n");
    let from = tree.commit("Offer");
    tree.write("source", b"onto\n");
    let onto = tree.commit("Landed tip");
    tree.switch(from);
    tree.write("source", b"copy\n");
    let old = tree.commit("Later save");
    let op = git::Op::Replay { at: fixtures::at(), from, onto, identity: 1, account: None };
    let names: Box<[Box<[u8]>]> = Box::new([b"source".as_slice().into()]);
    for (path_bytes, files, cut) in [(fixtures::checkout().path_bytes, names, false), (5, Box::new([]), true)] {
        let limits = temper_worker_domain_checkout::Limits { path_bytes, ..fixtures::checkout() };
        assert_eq!(tree.perform_with_limits(&op, &limits), git::Done::conflicted(files, cut));
        assert_eq!(tree.head(), old);
        assert_eq!(fs::read(tree.0.path().join("source")).expect("old copy"), b"copy\n");
    }
}

#[test]
fn a_rewind_needs_a_lease_and_only_it_accepts_a_forced_status() {
    const FORCED: &[u8] =
        b"+\tabababababababababababababababababababab:refs/heads/topic\t3456789...abcdef0 (forced update)\nDone\n";
    let expected = git::Commit::new([3; 32]);
    let git::Op::Push { at, remote, commit, branch, identity, account, .. } = fixtures::push_op(Some(expected)) else {
        panic!("push fixture")
    };
    for (rewind, expected, succeeds) in
        [(false, Some(expected), false), (true, Some(expected), true), (true, None, false)]
    {
        let op = git::Op::Push {
            at: at.clone(),
            remote: remote.clone(),
            commit,
            branch: b"topic".as_slice().into(),
            expected,
            rewind,
            lazy_blobs: false,
            identity,
            account,
        };
        let first = sequence::first(&op);
        let command =
            invocation::Command::Push { remote: remote.clone(), commit, branch: b"topic".as_slice().into(), expected };
        let terminal = if let Next::Run(ran) = first {
            if rewind {
                assert_eq!(ran, command, "a rewind bypasses ancestry and preserves the lease");
            } else {
                assert_eq!(
                    ran,
                    invocation::Command::IsAncestor { expected: expected.expect("ordinary lease"), commit }
                );
            }
            sequence::after(&op, &command, 0, FORCED, b"", 0, &fixtures::checkout())
        } else {
            assert_eq!(first, Next::End(git::Done::Rejected));
            first
        };
        assert_eq!(terminal == Next::End(git::Done::Succeeded), succeeds, "branch {branch:?}");
    }
}
