use super::fixtures;
use crate::{
    invocation::Command,
    projection::Step,
    sequence::{self, Next},
};
use alloc::boxed::Box;
use temper_worker_domain_checkout::git;
#[test]
fn each_operation_s_next_invocation_is_git_md_s() {
    standard_rows();
    counts_rows();
    message_rows();
    let create = git::Op::Create {
        at: fixtures::at(),
        remote: Box::from(fixtures::REMOTE),
        branch: Box::from(&b"main"[..]),
        commit: fixtures::COMMIT,
        identity: 1,
        account: None,
    };
    let ran = Command::Create {
        remote: Box::from(fixtures::REMOTE),
        branch: Box::from(&b"main"[..]),
        commit: fixtures::COMMIT,
    };
    for (stdout, expected) in [
        (
            b"*\tabababababababababababababababababababab:refs/heads/main\t[new branch]\n".as_slice(),
            git::Done::Succeeded,
        ),
        (b"=\tabababababababababababababababababababab:refs/heads/main\t[up to date]\n", git::Done::Exists),
        (b"!\tabababababababababababababababababababab:refs/heads/main\t[rejected] (stale info)\n", git::Done::Exists),
        (
            b"!\tabababababababababababababababababababab:refs/heads/main\t[remote rejected] (hook declined)\n",
            git::Done::FailedWithOutput {
                fault: git::Fault::Refused,
                diagnostic: git::PushDiagnostic::new(b"hook declined\n", 0),
            },
        ),
    ] {
        assert_eq!(sequence::after(&create, &ran, 1, stdout, b"", 0, &fixtures::checkout()), Next::End(expected));
    }
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the fixture formats the porcelain and its expected diagnostic")]
fn remote_rejections_classify_the_requested_ref_and_keep_the_reason_first() {
    const WORKFLOWS: &str = "refusing to allow a GitHub App to create or update workflow `.github/workflows/ci.yml` without `workflows` permission";
    const STDERR: &str = "error: failed to push some refs to 'https://forge.example.test/acme/app.git'\n";
    let remote: Box<[u8]> = Box::from(fixtures::REMOTE);
    let branch: Box<[u8]> = Box::from(b"main".as_slice());
    let push = fixtures::push_op(None);
    let leased = git::Op::PushLeased {
        at: fixtures::at(),
        remote: remote.clone(),
        branch: branch.clone(),
        commit: fixtures::COMMIT,
        expected: fixtures::EXPECTED,
        identity: 1,
        account: None,
    };
    let create =
        git::Op::Create { at: fixtures::at(), remote, branch, commit: fixtures::COMMIT, identity: 1, account: None };
    for (reason, tail, fault) in [
        ("pre-receive hook declined", STDERR, git::Fault::Refused),
        (WORKFLOWS, STDERR, git::Fault::Workflows),
        ("push declined due to repository rule violations", STDERR, git::Fault::Broken),
        ("failed to update ref", STDERR, git::Fault::Broken),
        ("failed to update ref", "fatal: early EOF\n", git::Fault::Unreachable),
    ] {
        let stdout = format!(
            "To https://forge.example.test/acme/app.git\n!\tabababababababababababababababababababab:refs/heads/another\t[remote rejected] ({WORKFLOWS})\n!\tabababababababababababababababababababab:refs/heads/main\t[remote rejected] ({reason})\nDone\n",
        );
        let expected = Next::End(git::Done::FailedWithOutput {
            fault,
            diagnostic: git::PushDiagnostic::new(format!("{reason}\n{tail}").as_bytes(), 0),
        });
        for op in [&push, &leased, &create] {
            let Next::Run(ran) = sequence::first(op) else { panic!("start a push: {op:?}") };
            assert_eq!(
                sequence::after(op, &ran, 1, stdout.as_bytes(), tail.as_bytes(), 0, &fixtures::checkout()),
                expected
            );
        }
    }
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the fixture formats the porcelain and its expected diagnostic")]
fn remote_rejection_diagnostics_cut_stderr_first_and_keep_the_start_of_a_long_reason() {
    const HEAD: &str = "refusing to allow a GitHub App to create or update workflow";
    const TAIL: &str = "stderr parts\n";
    const EARLIER_CUT: u64 = 9;
    let op = fixtures::push_op(None);
    let Next::Run(ran) = sequence::first(&op) else { panic!("start the push") };
    let cap = git::PushDiagnostic::CAPACITY;
    for (reason, wanted, dropped) in [
        (format!("{HEAD}{}", "x".repeat(cap)), format!("{HEAD}{}", "x".repeat(cap - HEAD.len())), TAIL.len()),
        ("x".repeat(cap - 4), format!("{}\n{}", "x".repeat(cap - 4), "ts\n"), TAIL.len() - 3),
    ] {
        let stdout =
            format!("!\tabababababababababababababababababababab:refs/heads/main\t[remote rejected] ({reason})\n");
        let got = sequence::after(&op, &ran, 1, stdout.as_bytes(), TAIL.as_bytes(), EARLIER_CUT, &fixtures::checkout());
        let Next::End(git::Done::FailedWithOutput { diagnostic, .. }) = got else { panic!("rejection: {got:?}") };
        assert_eq!(diagnostic.output(), wanted.as_bytes());
        assert_eq!(diagnostic.cut(), EARLIER_CUT + u64::try_from(dropped).unwrap());
    }
}

#[test]
fn a_point_succeeds_or_breaks_in_one_invocation() {
    let op = git::Op::Point { at: fixtures::at(), into: git::Into::Landing, commit: fixtures::COMMIT };
    let command = Command::UpdateRef { into: git::Into::Landing, commit: fixtures::COMMIT };
    assert_eq!(sequence::first(&op), Next::Run(command.clone()));
    assert!(!op.is_remote());
    for code in [0, 1, 128] {
        let expected = if code == 0 {
            git::Done::Succeeded
        } else {
            git::Done::FailedWithOutput { fault: git::Fault::Broken, diagnostic: git::PushDiagnostic::empty() }
        };
        assert_eq!(sequence::after(&op, &command, code, b"", b"", 0, &fixtures::checkout()), Next::End(expected));
    }
    assert_eq!(
        crate::invocation::environment(fixtures::HOME, Some(git::Kind::Point), Some(&fixtures::identity())),
        crate::invocation::environment(fixtures::HOME, None, None),
        "a point never carries an identity or an authorization header",
    );
}

#[test]
fn a_head_replaces_one_root_entry_and_commits_only_when_not_represented() {
    use crate::invocation;
    const PLAN: &[u8] = b"040000 tree 0123456789012345678901234567890123456789\t.goal\0";
    const BASE_TREE: &[u8] = b"040000 tree abcdefabcdefabcdefabcdefabcdefabcdefabcd\t.goal\0";
    const BASE_FILE: &[u8] = b"100755 blob 1234567890123456789012345678901234567890\t.goal\0";
    const OTHER: &[u8] = b"120000 blob 1234567890123456789012345678901234567890\t.goal-link\t\n\0";
    const TREE: &[u8] = b"abcdabcdabcdabcdabcdabcdabcdabcdabcdabcd\n";
    const DIFFERENT_TREE: &[u8] = b"abcdabcdabcdabcdabcdabcdabcdabcdabcdabce\n";
    let tree = invocation::object(TREE.strip_suffix(b"\n").expect("tree record")).expect("tree id");
    let base = fixtures::EXPECTED;
    let source = fixtures::COMMIT;
    let limits = fixtures::checkout();
    for (base_entry, tip, tip_tree, contains, expected) in [
        (
            b"".as_slice(),
            source,
            DIFFERENT_TREE,
            None,
            Next::Run(Command::CommitTree { tree, parent: source, merging: None }),
        ),
        (
            BASE_TREE,
            fixtures::PARENT,
            DIFFERENT_TREE,
            None,
            Next::Run(Command::CommitTree { tree, parent: fixtures::PARENT, merging: Some(source) }),
        ),
        (
            BASE_FILE,
            fixtures::PARENT,
            TREE,
            Some(1),
            Next::Run(Command::CommitTree { tree, parent: fixtures::PARENT, merging: Some(source) }),
        ),
        (b"".as_slice(), fixtures::PARENT, TREE, Some(0), Next::End(git::Done::Unchanged)),
        (b"".as_slice(), source, TREE, None, Next::Run(Command::CommitTree { tree, parent: source, merging: None })),
    ] {
        let op = git::Op::ProjectHead {
            at: fixtures::at(),
            tip,
            source,
            base,
            title: b"project".as_slice().into(),
            identity: 1,
            account: None,
        };
        let list_base = Command::Project(Step::Base { commit: base });
        let list_source = Command::Project(Step::Source { commit: source, goal: base_entry.into() });
        let entries = skein_lib::bytes::concat(&[OTHER, base_entry]);
        let make = Command::Project(Step::Make { entries });
        let tip_root = Command::Project(Step::Tip { commit: tip, tree });
        assert_eq!(sequence::first(&op), Next::Run(list_base.clone()));
        assert_eq!(sequence::after(&op, &list_base, 0, base_entry, b"", 0, &limits), Next::Run(list_source.clone()));
        assert_eq!(
            sequence::after(&op, &list_source, 0, &skein_lib::bytes::concat(&[PLAN, OTHER]), b"", 0, &limits),
            Next::Run(make.clone())
        );
        assert_eq!(sequence::after(&op, &make, 0, TREE, b"", 0, &limits), Next::Run(tip_root.clone()));
        let next = sequence::after(&op, &tip_root, 0, tip_tree, b"", 0, &limits);
        let terminal = if let Some(code) = contains {
            let ancestry = Command::Project(Step::Contains { tip, source, tree });
            assert_eq!(next, Next::Run(ancestry.clone()), "equal trees do not establish ancestry");
            sequence::after(&op, &ancestry, code, b"", b"", 0, &limits)
        } else {
            next
        };
        assert_eq!(terminal, expected);
        assert!(op.is_remote());
        let env = invocation::environment(fixtures::HOME, Some(op.kind()), Some(&fixtures::identity()));
        for identity in [
            b"GIT_AUTHOR_NAME=Temper Bot".as_slice(),
            b"GIT_COMMITTER_NAME=Temper Bot",
            b"GIT_AUTHOR_EMAIL=bot@example.test",
            b"GIT_COMMITTER_EMAIL=bot@example.test",
        ] {
            assert!(env.contains(&Box::from(identity)));
        }
    }
}

fn standard_rows() {
    let commit = fixtures::commit_op(None);
    let merging = fixtures::commit_op(Some(fixtures::COMMIT));
    let push = fixtures::push_op(Some(fixtures::EXPECTED));
    let merge =
        git::Op::Merge { at: fixtures::at(), theirs: fixtures::COMMIT, trees: None, identity: 1, account: None };
    let fetch = git::Op::Fetch {
        store: skein_lib::Token::new(9),
        into: git::Into::Fetched,
        at: fixtures::at(),
        remote: Box::from(fixtures::REMOTE),
        want: git::Want::Default,
        identity: 1,
        account: None,
    };
    let landing = git::Op::Fetch {
        store: skein_lib::Token::new(9),
        at: fixtures::at(),
        remote: Box::from(fixtures::REMOTE),
        want: git::Want::Default,
        into: git::Into::Landing,
        identity: 1,
        account: None,
    };
    let path_bytes = fixtures::checkout().path_bytes;
    let mut too_long = skein_lib::List::with_capacity(path_bytes.checked_add(2).expect("overlong path and NUL"));
    for _ in 0..=path_bytes {
        too_long.push(b'x').expect("overlong path fits the fixture");
    }
    too_long.push(0).expect("room for the NUL");
    let rows = [
        (&commit,Command::DiffIndex { parent:fixtures::PARENT },0,b"".as_slice(),Next::End(git::Done::Unchanged)),
        (&commit,Command::DiffIndex { parent:fixtures::PARENT },1,b"",Next::Run(Command::WriteTree)),
        (&push,Command::IsAncestor { expected:fixtures::EXPECTED,commit:fixtures::COMMIT },1,b"",Next::End(git::Done::Rejected)),
        (&merge,Command::Merge { theirs:fixtures::COMMIT },0,b"",Next::End(git::Done::Merged)),
        (&merge,Command::Merge { theirs:fixtures::COMMIT },1,b"",Next::Run(Command::MergeHistory { theirs:fixtures::COMMIT })),
        (&merge,Command::MergeHistory { theirs:fixtures::COMMIT },0,b"",Next::Run(Command::Unmerged)),
        (&merge,Command::Unmerged,0,b"conflict\0",Next::End(git::Done::Conflicted { files:Box::from([Box::from(&b"conflict"[..])]), cut: false, count: 1, merge_hook_conflicted: false })),
        (&merge,Command::Unmerged,0,b"one\0two\0three\0four\0five\0",Next::End(git::Done::Conflicted { files:Box::from([Box::from(b"one".as_slice()),Box::from(b"two".as_slice()),Box::from(b"three".as_slice()),Box::from(b"four".as_slice())]), cut: true, count: 5, merge_hook_conflicted: false })),
        (&merging,Command::Unmerged,0,b"one\0two\0three\0four\0five\0",Next::Scan { files: Box::from([Box::from(b"one".as_slice()),Box::from(b"two".as_slice()),Box::from(b"three".as_slice()),Box::from(b"four".as_slice())]), cut: true }),
        (&merge,Command::Unmerged,0,too_long.as_slice(),Next::End(git::Done::FailedWithOutput { fault:git::Fault::Broken,diagnostic:git::PushDiagnostic::empty() })),
        (&merge,Command::Unmerged,0,b"",Next::End(git::Done::FailedWithOutput { fault:git::Fault::Broken,diagnostic:git::PushDiagnostic::empty() })),
        (&fetch,Command::Fetch { workspace: fixtures::WORKSPACE, into: git::Into::Fetched,  remote:Box::from(fixtures::REMOTE),source:crate::invocation::Source::Default },0,b"* 0000000000000000000000000000000000000000 abababababababababababababababababababab refs/temper/7/fetched\n",Next::Run(Command::UpdateRef { into: git::Into::Fetched, commit:fixtures::COMMIT })),
        (&landing,Command::Fetch { workspace: fixtures::WORKSPACE, into: git::Into::Landing,  remote:Box::from(fixtures::REMOTE),source:crate::invocation::Source::Default },0,b"* 0000000000000000000000000000000000000000 abababababababababababababababababababab refs/temper/7/landing\n",Next::Run(Command::UpdateRef { into: git::Into::Landing, commit:fixtures::COMMIT })),
        (&landing,Command::Fetch { workspace: fixtures::WORKSPACE, into: git::Into::Landing,  remote:Box::from(fixtures::REMOTE),source:crate::invocation::Source::Default },0,b"* 0000000000000000000000000000000000000000 abababababababababababababababababababab refs/temper/7/fetched\n",Next::End(git::Done::FailedWithOutput { fault:git::Fault::Broken,diagnostic:git::PushDiagnostic::empty() })),
    ];
    for (op, ran, code, stdout, next) in rows {
        assert_eq!(sequence::after(op, &ran, code, stdout, b"", 0, &fixtures::checkout()), next, "{ran:?}: {code}");
    }
}

#[test]
fn standalone_ancestry_exits_are_booleans_and_faults_keep_their_diagnostic() {
    let op = git::Op::IsAncestor { at: fixtures::at(), ancestor: fixtures::PARENT, commit: fixtures::COMMIT };
    let command = Command::IsAncestor { expected: fixtures::PARENT, commit: fixtures::COMMIT };
    assert_eq!(sequence::first(&op), Next::Run(command.clone()));
    for (code, done) in [
        (0, git::Done::IsAncestor { contains: true }),
        (1, git::Done::IsAncestor { contains: false }),
        (
            128,
            git::Done::FailedWithOutput {
                fault: git::Fault::Broken,
                diagnostic: git::PushDiagnostic::new(b"bad object", 3),
            },
        ),
    ] {
        assert_eq!(sequence::after(&op, &command, code, b"", b"bad object", 3, &fixtures::checkout()), Next::End(done));
    }
}

#[test]
fn a_look_requires_the_exact_remote_and_handles_absent_repositories() {
    let op = git::Op::Look { at: fixtures::at(), remote: Box::from(fixtures::REMOTE), store: skein_lib::Token::new(9) };
    let command = Command::Origin { directory: Box::from(&b"gitdirs/7/app"[..]) };
    assert_eq!(sequence::first(&op), Next::Run(command.clone()));
    let matching = crate::invocation::joined(&[fixtures::REMOTE, b"\n"]);
    let extra = crate::invocation::joined(&[&matching, b"\n"]);
    for (code, stdout, holds) in [
        (0, matching.as_ref(), true),
        (0, fixtures::REMOTE, false),
        (0, b"https://other.example.test/app\n", false),
        (0, b"\n", false),
        (0, b"", false),
        (0, extra.as_ref(), false),
        (1, matching.as_ref(), false),
    ] {
        assert_eq!(
            sequence::after(&op, &command, code, stdout, b"", 0, &fixtures::checkout()),
            Next::End(git::Done::Looked { holds }),
            "{code}: {stdout:?}"
        );
    }
    assert_eq!(
        sequence::after(&op, &command, 128, b"", b"", 0, &fixtures::checkout()),
        Next::Look { directory: Box::from(b"workspaces/7/app".as_slice()) }
    );
    assert_eq!(
        sequence::after(&op, &command, 2, b"", b"bad config", 3, &fixtures::checkout()),
        Next::End(git::Done::FailedWithOutput {
            fault: git::Fault::Broken,
            diagnostic: git::PushDiagnostic::new(b"bad config", 3)
        })
    );
}

#[test]
fn an_always_commit_writes_a_tree_without_comparing_the_parent() {
    for always in [false, true] {
        let mut op = fixtures::commit_op(None);
        let git::Op::Commit { always: flag, .. } = &mut op else { unreachable!("commit fixture") };
        *flag = always;
        let expected = if always { Command::WriteTree } else { Command::DiffIndex { parent: fixtures::PARENT } };
        assert_eq!(sequence::after(&op, &Command::Add, 0, b"", b"", 0, &fixtures::checkout()), Next::Run(expected));
    }
}

#[test]
fn changed_paths_keep_the_first_code_path_without_a_conflict_count_limit() {
    let op =
        git::Op::DiffPaths { at: fixtures::at(), before: fixtures::PARENT, after: fixtures::COMMIT, markdown: false };
    let command = Command::DiffPaths { before: fixtures::PARENT, after: fixtures::COMMIT };
    assert_eq!(sequence::first(&op), Next::Run(command.clone()));
    let valid: &[(&[u8], &[&[u8]])] = &[
        (b"", &[]),
        (b"A\0docs/a.md\0D\0src/lib.rs\0", &[b"src/lib.rs"]),
        (b"M\0one\0A\0two\0D\0three\0A\0four\0M\0five\0", &[b"one"]),
    ];
    for (stdout, paths) in valid {
        let mut files = skein_lib::List::with_capacity(u32::try_from(paths.len()).expect("tiny list"));
        for path in *paths {
            files.push(Box::from(*path)).expect("room for expected paths");
        }
        let files = files.into_boxed();
        assert_eq!(
            sequence::after(&op, &command, 0, stdout, b"", 0, &fixtures::checkout()),
            Next::End(git::Done::paths(files))
        );
    }
    for stdout in [b"A\0docs/a.md".as_slice(), b"A\0\0", b"A\0", b"R100\0old.md\0new.md\0"] {
        assert_eq!(
            sequence::after(&op, &command, 0, stdout, b"", 0, &fixtures::checkout()),
            Next::End(git::Done::FailedWithOutput {
                fault: git::Fault::Broken,
                diagnostic: git::PushDiagnostic::empty(),
            }),
            "an incomplete or empty path cannot hide a code path"
        );
    }
}

#[test]
fn only_additions_and_modifications_beneath_dot_goal_list_the_committed_plan() {
    let op =
        git::Op::DiffPaths { at: fixtures::at(), before: fixtures::PARENT, after: fixtures::COMMIT, markdown: false };
    let command = Command::DiffPaths { before: fixtures::PARENT, after: fixtures::COMMIT };
    let list = Next::Run(Command::GoalTree { commit: fixtures::COMMIT });
    let skip = Next::End(git::Done::paths(Box::new([])));
    for (stdout, expected) in [
        (b"A\0.goal/plan.md\0".as_slice(), &list),
        (b"M\0.goal/plan.md\0", &list),
        (b"T\0.goal/plan.md\0", &list),
        (b"D\0.goal/plan.md\0A\0docs/plan.md\0", &skip),
        (b"A\0.goalish/plan.md\0M\0docs/.goal/plan.md\0", &skip),
    ] {
        assert_eq!(&sequence::after(&op, &command, 0, stdout, b"", 0, &fixtures::checkout()), expected);
    }
}

#[test]
fn goal_tree_decodes_modes_sizes_and_nul_paths() {
    use temper_worker_domain_checkout::goal_plan::Why;
    let op =
        git::Op::DiffPaths { at: fixtures::at(), before: fixtures::PARENT, after: fixtures::COMMIT, markdown: false };
    let command = Command::GoalTree { commit: fixtures::COMMIT };
    let root = b"040000 tree aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa       -\t.goal\0";
    let regular = b"100755 blob bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb   65536\t.goal/file\twith\nspace.md\0";
    for (record, path, why) in [
        (
            b"120000 blob cccccccccccccccccccccccccccccccccccccccc       7\t.goal/link.md\0".as_slice(),
            b".goal/link.md".as_slice(),
            Why::Link,
        ),
        (
            b"160000 commit cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc       -\t.goal/sub.md\0",
            b".goal/sub.md",
            Why::Submodule,
        ),
        (
            b"040000 tree cccccccccccccccccccccccccccccccccccccccc       -\t.goal/notes\0",
            b".goal/notes",
            Why::Directory,
        ),
        (
            b"100644 blob cccccccccccccccccccccccccccccccccccccccc   65537\t.goal/too-big.md\0",
            b".goal/too-big.md",
            Why::FileBytes,
        ),
    ] {
        let stdout = crate::invocation::joined(&[root, regular, record]);
        assert_eq!(
            sequence::after(&op, &command, 0, &stdout, b"", 0, &fixtures::checkout()),
            Next::End(git::Done::Paths { files: Box::new([path.into()]), goal_plan: Some(why) })
        );
    }
    let stdout = crate::invocation::joined(&[root, regular]);
    assert_eq!(
        sequence::after(&op, &command, 0, &stdout, b"", 0, &fixtures::checkout()),
        Next::End(git::Done::paths(Box::new([])))
    );
}

#[test]
fn goal_tree_fails_closed_on_bad_sizes_or_incomplete_records() {
    let op =
        git::Op::DiffPaths { at: fixtures::at(), before: fixtures::PARENT, after: fixtures::COMMIT, markdown: false };
    let command = Command::GoalTree { commit: fixtures::COMMIT };
    for stdout in [
        b"100644 blob aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa     BAD\t.goal/file.md\0".as_slice(),
        b"100644 blob aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa       0\t.goal/file.md",
        b"\0",
    ] {
        let tail = b"git's bounded diagnostic\n";
        assert_eq!(
            sequence::after(&op, &command, 0, stdout, tail, 0, &fixtures::checkout()),
            Next::End(git::Done::FailedWithOutput {
                fault: git::Fault::Broken,
                diagnostic: git::PushDiagnostic::new(tail, 0)
            })
        );
    }
}

#[test]
fn brings_lists_merge_bases_then_commits_missing_from_the_base_and_refuses_other_answers() {
    let op = git::Op::Brings {
        at: fixtures::at(),
        head: fixtures::COMMIT,
        base: fixtures::PARENT,
        upstream: fixtures::EXPECTED,
    };
    let command = Command::MergeBases { head: fixtures::COMMIT, upstream: fixtures::EXPECTED };
    assert_eq!(sequence::first(&op), Next::Run(command.clone()));
    let ids = crate::invocation::joined(&[
        &crate::invocation::hex(fixtures::COMMIT),
        b"\n",
        &crate::invocation::hex(fixtures::EXPECTED),
        b"\n",
    ]);
    let list = Command::BringsList { bases: Box::new([fixtures::COMMIT, fixtures::EXPECTED]), base: fixtures::PARENT };
    assert_eq!(sequence::after(&op, &command, 0, &ids, b"", 0, &fixtures::checkout()), Next::Run(list.clone()));
    for (command, code, stdout, expected) in [
        (&command, 1, b"".as_slice(), Some(false)),
        (&command, 0, b"", None),
        (&command, 1, ids.as_ref(), None),
        (&command, 128, b"", None),
        (&command, 0, b"not an id\n", None),
        (&list, 0, b"", Some(false)),
        (&list, 0, b"abababababababababababababababababababab\n", Some(true)),
        (&list, 1, b"", None),
        (&list, 0, b"invalid\n", None),
        (&list, 0, ids.as_ref(), None),
    ] {
        let expected = match expected {
            None => sequence::failed(git::Fault::Broken, b"diagnostic", 0),
            Some(brings) => Next::End(git::Done::Brings { brings }),
        };
        assert_eq!(
            sequence::after(&op, command, code, stdout, b"diagnostic", 0, &fixtures::checkout()),
            expected,
            "{command:?}: {code}"
        );
    }
}

fn message_rows() {
    const FATAL: &[u8] = b"fatal: invalid object\n";
    let op = git::Op::Message { at: fixtures::at(), commit: fixtures::COMMIT };
    let command = Command::ReadMessage { commit: fixtures::COMMIT };
    assert_eq!(sequence::first(&op), Next::Run(command.clone()));
    assert!(!op.is_remote(), "a message uses the local deadline");
    let checkout = fixtures::checkout();
    for (stdout, message) in [
        (
            b"tree T\nparent P\nauthor A\ncommitter C\n\nFix the page\n\nLook-request: 12\n".as_slice(),
            b"Fix the page\n\nLook-request: 12\n".as_slice(),
        ),
        (b"tree T\nauthor A\ncommitter C\n\n", b""),
        (b"tree T\n\n\xff\0\r\nno final newline", b"\xff\0\r\nno final newline"),
    ] {
        assert_eq!(
            sequence::after(&op, &command, 0, stdout, b"", 0, &checkout),
            Next::End(git::Done::Message { message: Some(Box::from(message)) })
        );
    }
    let broken = Next::End(git::Done::FailedWithOutput {
        fault: git::Fault::Broken,
        diagnostic: git::PushDiagnostic::new(FATAL, 0),
    });
    for (code, stdout) in [(128, b"tree T\n\nmessage\n".as_slice()), (0, b"tree T\ncommitter C\n")] {
        assert_eq!(sequence::after(&op, &command, code, stdout, FATAL, 0, &checkout), broken);
    }
}

fn counts_rows() {
    let op = fixtures::counts_op();
    assert!(op.is_remote(), "counts uses the forge deadline");
    let fetch = Command::FetchCounts { remote: fixtures::REMOTE.into(), workspace: fixtures::WORKSPACE };
    let update = Command::UpdateCounts { commit: fixtures::COMMIT };
    let delete = Command::DeleteCounts;
    assert_eq!(sequence::first(&op), Next::Run(fetch.clone()));
    let limits = fixtures::checkout();
    let absent = b"fatal: couldn't find remote ref refs/temper/counts\n".as_slice();
    for (ran, code, stdout, tail, cut, next) in [
        (&fetch, 0, b"* 0000000000000000000000000000000000000000 abababababababababababababababababababab refs/temper/7/counts\n".as_slice(), b"".as_slice(), 0, Next::Run(update.clone())),
        (&fetch, 0, b"* 0000000000000000000000000000000000000000 abababababababababababababababababababab refs/temper/8/counts\n", b"", 0, sequence::failed(git::Fault::Broken, b"", 0)),
        (&update, 0, b"", b"", 0, Next::End(git::Done::Fetched { commit: fixtures::COMMIT })),
        (&fetch, 128, b"", absent, 0, Next::Run(delete.clone())),
        (&fetch, 128, b"", absent, 2, sequence::failed(git::Fault::Missing { missing: git::Missing::Branch }, absent, 2)),
        (&delete, 0, b"", b"", 0, Next::End(git::Done::Succeeded)),
    ] {
        assert_eq!(sequence::after(&op, ran, code, stdout, tail, cut, &limits), next, "{ran:?}: {code}");
    }
    let refused = b"fatal: unable to access 'url': The requested URL returned error: 403\n".as_slice();
    let unreachable = b"fatal: unable to access 'url': Could not resolve host\n".as_slice();
    let other_ref = b"fatal: couldn't find remote ref refs/temper/counts-other\n".as_slice();
    let later_fault = b"fatal: couldn't find remote ref refs/temper/counts\nfatal: early EOF\n".as_slice();
    for (ran, tail, fault) in [
        (&fetch, refused, git::Fault::Refused),
        (&fetch, unreachable, git::Fault::Unreachable),
        (&fetch, other_ref, git::Fault::Missing { missing: git::Missing::Branch }),
        (&fetch, later_fault, git::Fault::Unreachable),
        (&update, refused, git::Fault::Broken),
        (&delete, absent, git::Fault::Broken),
    ] {
        assert_eq!(
            sequence::after(&op, ran, 128, b"", tail, 0, &limits),
            sequence::failed(fault, tail, 0),
            "{ran:?}: {tail:?}"
        );
    }
}
