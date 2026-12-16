//! The route's requests and machine effects, observed across discarded runs.
use crate::{Missing, Route, Transport};
use skein_fake_checkout::{
    Checkout,
    git::{self as kit, Remote, Tree},
};
use skein_fake_forge_domain::api;
use skein_fake_forge_http::git::{self, Answer as RemoteAnswer, Call, Limits};
use skein_io::kernel::{self as k, Done, Exit, Fd, Op};
use skein_lib::{Secret, Time, Wall};
use skein_shell::Host;
use temper_worker_protocol_git::{
    Identity,
    invocation::{self, Command, CopyCommand, Source},
    output,
};
mod copies;
mod disk;
mod index;
mod net;
mod replay;
use disk::Disk;
use net::{Net, Response};
const REMOTE: &[u8] = b"http://127.0.0.1:3000/acme/app.git";
const AUTHORIZATION: &[u8] = b"Basic d29ya2VyOnJvdXRlLW9ubHktdG9rZW4=";
// The staged tree is {file: base\n}; its FNV tree id, as written by write-tree.
const BASE_TREE: u64 = 0xfe2b_b7b1_d1b6_d38c;
// Commit counts in the scripted store: base=1, topic=2, newly stored=3.
const BASE: u64 = 1;
const TOPIC: u64 = 2;
const STORED: u64 = 3;
// These scripts' largest JSON is below 1 KiB. Four KiB holds each whole body;
// 16 graph entries and 8 HTTP fields cover their objects and heads.
const BODY_BYTES: u32 = 4096;
fn limits() -> Limits {
    Limits {
        http: skein_http::server::Limits {
            head: 2048,
            headers: 8,
            body: u64::from(BODY_BYTES),
            read: 128,
            response: 2048,
            send: 128,
        },
        documents: skein_forge::limits::Limits {
            json: skein_json::tokenizer::Limits {
                chunk: 128,
                string: BODY_BYTES,
                number: 32,
                depth: 16,
                length: BODY_BYTES,
            },
            writer: skein_json::writer::Limits { depth: 16, length: BODY_BYTES },
            string_bytes: 512,
            body_bytes: BODY_BYTES,
            inner: 16,
            target_bytes: 2048,
        },
    }
}
fn commit(number: u64) -> temper_worker_domain_checkout::git::Commit {
    temper_worker_domain_checkout::git::Commit::new(skein_fake_forge_forgejo::routes::object(number).bytes)
}
#[test]
fn git_ids_and_counts_share_the_forge_codec() {
    for count in [0, BASE, TOPIC, STORED, u64::MAX] {
        let object = skein_fake_forge_forgejo::routes::object(count);
        assert_eq!(crate::id::id(count).as_slice(), skein_forge::forgejo::id::write(&object).as_ref());
        assert_eq!(crate::answer::count(commit(count)), count);
    }
    assert_ne!(&crate::id::id(BASE)[..7], &crate::id::id(TOPIC)[..7]);
}
fn spawn(command: &Command) -> k::Spawn {
    let kind = match command {
        Command::Documents(temper_worker_protocol_git::documents::Step::Push { .. }) => {
            Some(temper_worker_domain_checkout::git::Kind::Push)
        }
        Command::Documents(_) => panic!("no fixture for this documents invocation"),
        Command::Base(_) => panic!("base invocations are not admitted by fake git"),
        Command::CountObjects { .. } | Command::Repack { .. } => Some(temper_worker_domain_checkout::git::Kind::Pack),
        Command::ReadMessage { .. } | Command::History(_) => Some(temper_worker_domain_checkout::git::Kind::Message),
        Command::MergeBases { .. } | Command::BringsList { .. } => {
            Some(temper_worker_domain_checkout::git::Kind::Brings)
        }
        Command::Format | Command::Remote { .. } | Command::UpdateRef { .. } | Command::Clone { .. } => {
            Some(temper_worker_domain_checkout::git::Kind::Clone)
        }
        Command::Store { .. } => Some(temper_worker_domain_checkout::git::Kind::Store),
        Command::SnapshotFetch { .. } | Command::Fetch { .. } => Some(temper_worker_domain_checkout::git::Kind::Fetch),
        Command::FetchCounts { .. } => Some(temper_worker_domain_checkout::git::Kind::Counts),
        Command::Create { .. } => Some(temper_worker_domain_checkout::git::Kind::Create),
        Command::Push { .. } | Command::IsAncestor { .. } => Some(temper_worker_domain_checkout::git::Kind::Push),
        Command::Reds(_)
        | Command::SnapshotHead
        | Command::SnapshotMerge { .. }
        | Command::SnapshotReachable { .. }
        | Command::SnapshotCheck(_)
        | Command::SnapshotReset { .. }
        | Command::Staged(_)
        | Command::Unmerged
        | Command::UpdateIndex { .. }
        | Command::Add
        | Command::DiffPaths { .. }
        | Command::GoalTree { .. }
        | Command::DiffIndex { .. }
        | Command::WriteTree
        | Command::CommitTree { .. } => Some(temper_worker_domain_checkout::git::Kind::Commit),
        Command::CheckOut { .. } => Some(temper_worker_domain_checkout::git::Kind::CheckOut),
        Command::Merge { .. } | Command::MergeHistory { .. } | Command::TreeMerge(_) => {
            Some(temper_worker_domain_checkout::git::Kind::Merge)
        }
        Command::Contents(_) => Some(temper_worker_domain_checkout::git::Kind::Contents),
        Command::Copy(..)
        | Command::Version
        | Command::Clean
        | Command::UpdateCounts { .. }
        | Command::DeleteCounts
        | Command::Project(_)
        | Command::Overlay(_) => None,
        Command::Tracked { .. } => Some(temper_worker_domain_checkout::git::Kind::DiffPaths),
        Command::Origin { .. } => Some(temper_worker_domain_checkout::git::Kind::Look),
    };
    let mut spawn = spawn_with_kind(command, kind);
    if matches!(command, Command::Documents(_)) {
        spawn.args = invocation::arguments_at(command, Some(b".git"), None);
    }
    spawn
}
fn spawn_with_kind(command: &Command, kind: Option<temper_worker_domain_checkout::git::Kind>) -> k::Spawn {
    let identity = Identity {
        token: Secret::new(b"route-only-token".as_slice().into()),
        login: b"worker".as_slice().into(),
        name: b"Worker".as_slice().into(),
        email: b"worker@example.invalid".as_slice().into(),
    };
    k::Spawn {
        reach: None,
        program: b"/git".as_slice().into(),
        args: invocation::arguments(command),
        env: invocation::environment(b"/home", kind, Some(&identity)),
        root: Fd::new(1),
        dir: b"repo".as_slice().into(),
        pipes: Box::new([]),
    }
}
fn files(remote: &[u8]) -> Vec<(Vec<u8>, Vec<u8>)> {
    vec![
        (b"repo/file".to_vec(), b"base\n".to_vec()),
        (b"repo/.git/temper-index/file".to_vec(), b"base\n".to_vec()),
        (b"repo/.git/objects/1".to_vec(), vec![]),
        (b"repo/.git/objects/2".to_vec(), vec![]),
        (b"repo/.git/temper-head".to_vec(), BASE.to_le_bytes().to_vec()),
        (b"repo/.git/temper-remote".to_vec(), remote.to_vec()),
    ]
}
#[test]
fn a_metadata_command_never_scans_the_worktree_or_unneeded_git_directories() {
    let mut files = files(REMOTE);
    files.push((b"repo/untracked/nested/file".to_vec(), b"untracked\n".to_vec()));
    let mut disk = Disk::new(&files);
    let mut net = Net::new(vec![]);
    let remote = b"http://127.0.0.1:4000/acme/app.git";
    let answer = disk.run(
        &spawn(&Command::Remote { remote: remote.as_slice().into(), format: invocation::Format::Sha1 }),
        &mut net,
        b"",
    );
    assert_eq!(answer, crate::Answer { exit: 0, stdout: vec![], stderr: vec![] });
    assert_eq!(disk.read(b"repo/.git/temper-remote").as_deref(), Some(remote.as_slice()));
    assert_eq!(disk.read(b"repo/untracked/nested/file").as_deref(), Some(b"untracked\n".as_slice()));
    assert_eq!(disk.read(b"repo/.git/objects/1").as_deref(), Some(b"".as_slice()));
    for path in &disk.opened {
        assert!(path.starts_with(b"repo/.git"), "metadata command opened {}", String::from_utf8_lossy(path));
        assert!(!path.starts_with(b"repo/.git/objects"), "remote configuration needs no object scan");
    }
}

#[test]
fn staging_reads_the_worktree_without_scanning_its_object_store() {
    let mut files = files(REMOTE);
    files.push((b"repo/new/file".to_vec(), b"new\n".to_vec()));
    let mut disk = Disk::new(&files);
    let mut net = Net::new(vec![]);
    let answer = disk.run(&spawn(&Command::Add), &mut net, b"");
    assert_eq!(answer.exit, 0, "{}", String::from_utf8_lossy(&answer.stderr));
    assert_eq!(disk.read(b"repo/.git/temper-index/new/file").as_deref(), Some(b"new\n".as_slice()));
    assert_eq!(disk.read(b"repo/.git/objects/1").as_deref(), Some(b"".as_slice()));
    assert!(disk.opened.iter().any(|path| path == b"repo/new/file"));
    assert!(!disk.opened.iter().any(|path| path.starts_with(b"repo/.git/objects")), "staging needs no object scan");
}

#[test]
fn updating_a_ref_does_not_open_unrelated_refs() {
    let mut files = files(REMOTE);
    let fetched = b"repo/.git/refs/temper/fetched";
    let landing = b"repo/.git/refs/temper/landing";
    let branch = b"repo/.git/refs/heads/main";
    for path in [fetched.as_slice(), landing, branch] {
        files.push((path.to_vec(), BASE.to_le_bytes().to_vec()));
    }
    let mut disk = Disk::new(&files);
    let answer = disk.run(
        &spawn(&Command::UpdateRef { into: temper_worker_domain_checkout::git::Into::Fetched, commit: commit(TOPIC) }),
        &mut Net::new(vec![]),
        b"",
    );
    assert_eq!(answer.exit, 0);
    assert_eq!(disk.read(fetched).as_deref(), Some(TOPIC.to_le_bytes().as_slice()));
    for path in [landing.as_slice(), branch] {
        assert_eq!(disk.read(path).as_deref(), Some(BASE.to_le_bytes().as_slice()));
        assert!(!disk.opened.iter().any(|opened| opened == path), "opened an unrelated ref: {path:?}");
    }
}

#[test]
fn a_bare_format_query_leaves_the_object_store_unscanned() {
    let files = vec![
        (b"repo/HEAD".to_vec(), b"ref: refs/heads/main\n".to_vec()),
        (b"repo/object-format".to_vec(), b"sha256\n".to_vec()),
        (b"repo/objects/1".to_vec(), vec![]),
    ];
    let mut disk = Disk::new(&files);
    let mut net = Net::new(vec![]);
    let answer = disk.run(&spawn(&Command::Format), &mut net, b"");
    assert_eq!(answer, crate::Answer { exit: 0, stdout: b"sha256\n".to_vec(), stderr: vec![] });
    assert_eq!(disk.read(b"repo/objects/1").as_deref(), Some(b"".as_slice()));
    assert!(!disk.opened.iter().any(|path| path.starts_with(b"repo/objects")), "format needs no object scan");
}

#[test]
fn an_explicit_store_format_is_read_relative_to_the_working_directory() {
    let files = vec![
        (b"repo/stores/9/HEAD".to_vec(), b"ref: refs/heads/main\n".to_vec()),
        (b"repo/stores/9/object-format".to_vec(), b"sha256\n".to_vec()),
    ];
    for directory in [b"stores/9".as_slice(), b"/repo/stores/9"] {
        let mut disk = Disk::new(&files);
        let mut net = Net::new(vec![]);
        let mut request = spawn(&Command::Format);
        request.args = invocation::arguments_at(&Command::Format, Some(directory), None);
        let answer = disk.run(&request, &mut net, b"");
        assert_eq!(answer, crate::Answer { exit: 0, stdout: b"sha256\n".to_vec(), stderr: vec![] });
    }
}

fn worker_files() -> Vec<(Vec<u8>, Vec<u8>)> {
    let mut files: Vec<_> = files(REMOTE)
        .into_iter()
        .map(|(path, bytes)| {
            let name = path.strip_prefix(b"repo/").expect("fixture repository");
            let path = name.strip_prefix(b".git/").map_or_else(
                || [b"repo/worktree/".as_slice(), name].concat(),
                |name| [b"repo/worker-git/".as_slice(), name].concat(),
            );
            (path, bytes)
        })
        .collect();
    files.push((b"repo/worktree/.git".to_vec(), b"gitdir: untrusted\n".to_vec()));
    files
}

#[test]
fn explicit_metadata_never_discovers_the_runs_git_or_scans_objects() {
    let remote = b"http://127.0.0.1:4000/acme/app.git";
    let command = Command::Remote { remote: remote.as_slice().into(), format: invocation::Format::Sha1 };
    // Explicit bare metadata and metadata paired with a work tree use the same selection.
    for work_tree in [None, Some(b"worktree".as_slice())] {
        let mut disk = Disk::new(&worker_files());
        let mut net = Net::new(vec![]);
        let mut spawn = spawn(&command);
        spawn.args = invocation::arguments_at(&command, Some(b"worker-git"), work_tree);
        let answer = disk.run(&spawn, &mut net, b"");
        assert_eq!(answer, crate::Answer { exit: 0, stdout: vec![], stderr: vec![] });
        assert_eq!(disk.read(b"repo/worker-git/temper-remote").as_deref(), Some(remote.as_slice()));
        assert_eq!(disk.read(b"repo/worktree/.git").as_deref(), Some(b"gitdir: untrusted\n".as_slice()));
        assert_eq!(disk.read(b"repo/worker-git/objects/1").as_deref(), Some(b"".as_slice()));
        for path in &disk.opened {
            assert!(path.starts_with(b"repo/worker-git"), "explicit metadata opened {}", String::from_utf8_lossy(path));
            assert!(!path.starts_with(b"repo/worker-git/objects"), "remote configuration needs no object scan");
        }
    }
}

#[test]
fn explicit_staging_skips_the_runs_git_and_the_workers_object_store() {
    let mut files = worker_files();
    files.push((b"repo/worktree/new/file".to_vec(), b"new\n".to_vec()));
    let mut disk = Disk::new(&files);
    let mut net = Net::new(vec![]);
    let mut spawn = spawn(&Command::Add);
    spawn.args = invocation::arguments_at(&Command::Add, Some(b"worker-git"), Some(b"worktree"));
    let answer = disk.run(&spawn, &mut net, b"");
    assert_eq!(answer.exit, 0, "{}", String::from_utf8_lossy(&answer.stderr));
    assert_eq!(disk.read(b"repo/worker-git/temper-index/new/file").as_deref(), Some(b"new\n".as_slice()));
    assert_eq!(disk.read(b"repo/worktree/.git").as_deref(), Some(b"gitdir: untrusted\n".as_slice()));
    assert_eq!(disk.read(b"repo/worker-git/objects/1").as_deref(), Some(b"".as_slice()));
    assert!(disk.opened.iter().any(|path| path == b"repo/worktree/new/file"));
    assert!(
        !disk.opened.iter().any(|path| path.starts_with(b"repo/worktree/.git")),
        "the run's metadata is never read"
    );
    assert!(
        !disk.opened.iter().any(|path| path.starts_with(b"repo/worker-git/objects")),
        "staging needs no object scan"
    );
}

#[test]
fn named_git_paths_are_relative_to_the_working_directory() {
    let files = vec![
        (b"worker/gitdirs/1/app/HEAD".to_vec(), b"ref: refs/heads/main\n".to_vec()),
        (b"worker/gitdirs/1/app/object-format".to_vec(), b"sha256\n".to_vec()),
        (b"worker/workspaces/1/app/README".to_vec(), b"app\n".to_vec()),
    ];
    let mut disk = Disk::new(&files);
    let mut net = Net::new(vec![]);
    let mut call = spawn(&Command::Format);
    call.dir = b"worker".as_slice().into();
    call.args = invocation::arguments_at(&Command::Format, Some(b"gitdirs/1/app"), None);
    assert_eq!(disk.run(&call, &mut net, b""), crate::Answer { exit: 0, stdout: b"sha256\n".to_vec(), stderr: vec![] });

    let mut call = spawn(&Command::Add);
    call.dir = b"worker".as_slice().into();
    call.args = invocation::arguments_at(&Command::Add, Some(b"gitdirs/1/app"), Some(b"workspaces/1/app"));
    assert_eq!(disk.run(&call, &mut net, b""), crate::Answer { exit: 0, stdout: vec![], stderr: vec![] });
    assert_eq!(disk.read(b"worker/gitdirs/1/app/temper-index/README").as_deref(), Some(b"app\n".as_slice()));
}

fn object_call(commit: u64) -> Call {
    Call::Objects { commits: Box::new([commit]) }
}
fn objects(commit: u64) -> Response {
    Response::Answer(RemoteAnswer::Objects {
        objects: Box::new([git::Object {
            commit,
            parent: (commit == TOPIC).then_some(BASE),
            merge_parent: None,
            tree: tree(if commit == BASE { b"base\n" } else { b"topic\n" }),
            message: b"message".as_slice().into(),
        }]),
        graph: if commit == TOPIC {
            Box::new([git::Parents { commit: BASE, parent: None, merge_parent: None }])
        } else {
            Box::new([])
        },
    })
}
fn tree(content: &[u8]) -> Box<[api::File]> {
    Box::new([api::File { path: b"file".as_slice().into(), content: content.into() }])
}
fn branch() -> Call {
    Call::Branch { repository: b"acme/app".as_slice().into(), branch: b"main".as_slice().into() }
}
fn ancestor() -> Call {
    Call::Ancestor { ancestor: BASE, commit: TOPIC }
}
fn commit_tree() -> Command {
    Command::CommitTree { tree: commit(BASE_TREE), parent: commit(BASE), merging: Some(commit(TOPIC)) }
}
fn commit_tree_call() -> Call {
    Call::CommitTree {
        parent: Some(BASE),
        merging: Some(TOPIC),
        tree: tree(b"base\n"),
        message: b"message\n".as_slice().into(),
    }
}
fn cloned() -> Response {
    Response::Answer(RemoteAnswer::Cloned {
        default: b"main".as_slice().into(),
        branches: Box::new([api::Head { branch: b"main".as_slice().into(), commit: BASE }]),
    })
}
fn clone_command() -> Command {
    Command::Store { remote: REMOTE.into(), directory: b"copy".as_slice().into() }
}
fn clone_call() -> Call {
    Call::Clone { repository: b"acme/app".as_slice().into() }
}
fn push_command() -> Command {
    Command::Push {
        remote: REMOTE.into(),
        commit: commit(TOPIC),
        branch: b"main".as_slice().into(),
        expected: Some(commit(BASE)),
    }
}
fn push_call() -> Call {
    Call::PushWithLease {
        repository: b"acme/app".as_slice().into(),
        branch: b"main".as_slice().into(),
        commit: TOPIC,
        expected: BASE,
    }
}
fn create_command() -> Command {
    Command::Create { remote: REMOTE.into(), branch: b"main".as_slice().into(), commit: commit(TOPIC) }
}
fn create_call() -> Call {
    Call::PushNew { repository: b"acme/app".as_slice().into(), branch: b"main".as_slice().into(), commit: TOPIC }
}
fn run(command: &Command, script: Vec<(Call, Response)>) -> (crate::Answer, Disk, Net) {
    let mut disk = Disk::new(&files(REMOTE));
    let mut net = Net::new(script);
    let answer = disk.run(&spawn(command), &mut net, b"message\n");
    (answer, disk, net)
}
#[test]
#[expect(clippy::too_many_lines, reason = "one replay table holds each command and its resulting files")]
fn missed_calls_replay_the_scanned_checkout_and_make_each_write_once() {
    let rows = [
        (
            "clone",
            clone_command(),
            vec![(clone_call(), cloned()), (object_call(BASE), objects(BASE))],
            b"repo/copy/remote".as_slice(),
            REMOTE,
        ),
        (
            "fetch",
            Command::Fetch {
                workspace: skein_lib::Token::new(1),
                into: temper_worker_domain_checkout::git::Into::Fetched,
                remote: REMOTE.into(),
                source: Source::Branch(b"topic".as_slice().into()),
            },
            vec![(
                Call::Fetch {
                    repository: b"acme/app".as_slice().into(),
                    want: api::Want::Branch(b"topic".as_slice().into()),
                },
                Response::Answer(RemoteAnswer::Commit(TOPIC)),
            )],
            b"repo/refs/temper/1/fetched",
            b"\x02\0\0\0\0\0\0\0",
        ),
        (
            "fetch landing",
            Command::Fetch {
                workspace: skein_lib::Token::new(1),
                into: temper_worker_domain_checkout::git::Into::Landing,
                remote: REMOTE.into(),
                source: Source::Branch(b"topic".as_slice().into()),
            },
            vec![(
                Call::Fetch {
                    repository: b"acme/app".as_slice().into(),
                    want: api::Want::Branch(b"topic".as_slice().into()),
                },
                Response::Answer(RemoteAnswer::Commit(TOPIC)),
            )],
            b"repo/refs/temper/1/landing",
            b"\x02\0\0\0\0\0\0\0",
        ),
        (
            "create",
            create_command(),
            vec![(create_call(), Response::Answer(RemoteAnswer::PushNew { existing: None }))],
            b"repo/file",
            b"base\n",
        ),
        (
            "push",
            push_command(),
            vec![
                (push_call(), Response::Answer(RemoteAnswer::Pushed(api::Pushed::Pushed))),
                (ancestor(), Response::Answer(RemoteAnswer::Ancestor(true))),
            ],
            b"repo/file",
            b"base\n",
        ),
        (
            "commit-tree",
            commit_tree(),
            vec![(commit_tree_call(), Response::Answer(RemoteAnswer::Stored(Some(STORED))))],
            b"repo/.git/objects/3",
            b"",
        ),
        (
            "ancestor",
            Command::IsAncestor { expected: commit(BASE), commit: commit(TOPIC) },
            vec![(ancestor(), Response::Answer(RemoteAnswer::Ancestor(true)))],
            b"repo/file",
            b"base\n",
        ),
        (
            "read",
            Command::CheckOut { commit: commit(TOPIC) },
            vec![(object_call(TOPIC), objects(TOPIC))],
            b"repo/file",
            b"topic\n",
        ),
        (
            "diff-index",
            Command::DiffIndex { parent: commit(BASE) },
            vec![(object_call(BASE), objects(BASE))],
            b"repo/file",
            b"base\n",
        ),
        (
            "merge",
            Command::Merge { theirs: commit(TOPIC) },
            vec![
                (Call::Ancestor { ancestor: TOPIC, commit: BASE }, Response::Answer(RemoteAnswer::Ancestor(false))),
                (object_call(BASE), objects(BASE)),
                (object_call(TOPIC), objects(TOPIC)),
            ],
            b"repo/file",
            b"topic\n",
        ),
    ];
    for (name, command, script, file, expected) in rows {
        let expected_calls: Vec<_> = script.iter().map(|(call, _)| call.clone()).collect();
        let (answer, mut disk, net) = run(&command, script);
        assert_eq!(answer.exit, 0, "{name}: {:?}", answer.stderr);
        assert!(answer.stderr.is_empty(), "{name}");
        assert_eq!(net.seen, expected_calls, "{name}: writes once");
        assert_eq!(net.connected, [([127, 0, 0, 1], 3000).into()], "{name}: one connection");
        assert_eq!(disk.read(file).as_deref(), Some(expected), "{name}: final checkout");
        assert_eq!(disk.read(b"repo/.git/objects/18446744073709551615"), None, "{name}: no placeholder retained");
        assert!(
            !disk.written.iter().any(|p| p.ends_with(b"/18446744073709551615")),
            "{name}: no placeholder write, including discarded runs"
        );
        assert!(!answer.stdout.windows(16).any(|b| b == b"ffffffffffffffff"), "{name}: no placeholder printed");
    }
}
#[test]
fn the_listener_comes_from_the_named_remote_or_clones_metadata() {
    let rows = [
        (
            clone_command(),
            b"http://127.0.0.1:4000/acme/app.git".as_slice(),
            vec![(clone_call(), cloned()), (object_call(BASE), objects(BASE))],
            3000,
        ),
        (
            Command::IsAncestor { expected: commit(BASE), commit: commit(TOPIC) },
            b"http://127.0.0.1:4000/acme/app.git",
            vec![(ancestor(), Response::Answer(RemoteAnswer::Ancestor(true)))],
            4000,
        ),
    ];
    for (command, remote, script, port) in rows {
        let mut disk = Disk::new(&files(remote));
        let mut net = Net::new(script);
        net.piece = 1;
        let answer = disk.run(&spawn(&command), &mut net, b"");
        assert_eq!(answer.exit, 0);
        assert_eq!(net.connected, [([127, 0, 0, 1], port).into()]);
    }
}
#[test]
fn repository_refusals_keep_whether_the_route_named_the_identity() {
    let rows = [
        (
            Response::Raw(401, vec![]),
            128,
            Vec::new(),
            b"fatal: unable to access 'http://127.0.0.1:3000/acme/app.git': The requested URL returned error: 401\n"
                .as_slice(),
        ),
        (
            Response::Error(403, api::Error::Protected),
            1,
            rejection(b"refs/heads/main", "[remote rejected] (pre-receive hook declined)"),
            b"error: failed to push some refs to 'http://127.0.0.1:3000/acme/app.git'\n",
        ),
    ];
    for (response, exit, stdout, stderr) in rows {
        let (answer, _, _) = run(&create_command(), vec![(create_call(), response)]);
        assert_eq!(answer.exit, exit);
        assert_eq!(answer.stdout, stdout);
        assert_eq!(answer.stderr, stderr);
    }
}
fn rejection(reference: &[u8], summary: &str) -> Vec<u8> {
    let source = invocation::hex(commit(TOPIC));
    [b"To ".as_slice(), REMOTE, b"\n!\t", &source, b":", reference, b"\t", summary.as_bytes(), b"\nDone\n"].concat()
}
fn documents_push(reference: &[u8]) -> temper_worker_domain_checkout::git::Op {
    use temper_worker_domain_checkout::{documents, git as worker};

    worker::Op::Documents {
        at: documents::Place {
            workspace: skein_lib::Token::new(1),
            store: skein_lib::Token::new(1),
            name: b"documents".as_slice().into(),
            git: None,
        },
        operation: Box::new(documents::Operation::Push {
            reference: reference.into(),
            remote: REMOTE.into(),
            commit: commit(TOPIC),
            expected: None,
            identity: 1,
            account: None,
        }),
    }
}
#[test]
fn workflow_refusals_keep_the_path_through_porcelain_and_push_classification() {
    use temper_worker_domain_checkout::git as worker;
    use temper_worker_protocol_git::{
        sequence::{self, Next},
        testing::fixtures,
    };

    const PATH: &[u8] = b".github/workflows/ci.yml";
    const REASON: &str = "refusing to allow a GitHub App to create or update workflow `.github/workflows/ci.yml` without `workflows` permission";
    const DOCUMENTS: &[u8] = b"refs/temper/documents";
    let at = worker::Place { workspace: skein_lib::Token::new(1), repository: b"repo".as_slice().into(), git: None };
    let push = worker::Op::Push {
        at: at.clone(),
        remote: REMOTE.into(),
        branch: b"main".as_slice().into(),
        commit: commit(TOPIC),
        expected: None,
        rewind: false,
        lazy_blobs: false,
        identity: 1,
        account: None,
    };
    let leased = worker::Op::PushLeased {
        at: at.clone(),
        remote: REMOTE.into(),
        branch: b"main".as_slice().into(),
        commit: commit(TOPIC),
        expected: commit(BASE),
        identity: 1,
        account: None,
    };
    let create = worker::Op::Create {
        at,
        remote: REMOTE.into(),
        branch: b"main".as_slice().into(),
        commit: commit(TOPIC),
        identity: 1,
        account: None,
    };
    let rows = [
        (
            push,
            Some((branch(), Response::Answer(RemoteAnswer::Commit(BASE)))),
            Call::Push {
                repository: b"acme/app".as_slice().into(),
                branch: b"main".as_slice().into(),
                commit: TOPIC,
                expected: None,
            },
            b"refs/heads/main".as_slice(),
        ),
        (leased, None, push_call(), b"refs/heads/main"),
        (create, None, create_call(), b"refs/heads/main"),
        (
            documents_push(DOCUMENTS),
            None,
            Call::PushRef {
                repository: b"acme/app".as_slice().into(),
                reference: DOCUMENTS.into(),
                commit: TOPIC,
                expected: None,
            },
            DOCUMENTS,
        ),
    ];
    let stderr = b"error: failed to push some refs to 'http://127.0.0.1:3000/acme/app.git'\n";
    let summary = format!("[remote rejected] ({REASON})");
    let diagnostic = [REASON.as_bytes(), b"\n", stderr].concat();
    let mut files = files(REMOTE);
    // The documents command checks for the bare store's HEAD before pushing.
    files.push((b"repo/.git/HEAD".to_vec(), b"ref: refs/heads/main\n".to_vec()));
    for (op, read_head, call, reference) in rows {
        let Next::Run(command) = sequence::first(&op) else { panic!("start a push: {op:?}") };
        let error = api::Error::Workflows { path: PATH.into() };
        let status = git::status(&error, call.name());
        let mut net = Net::new(read_head.into_iter().chain([(call, Response::Error(status, error))]).collect());
        let answer = Disk::new(&files).run(&spawn(&command), &mut net, b"");
        assert_eq!(answer.exit, 1, "{command:?}");
        assert_eq!(answer.stdout, rejection(reference, &summary), "{command:?}");
        assert_eq!(answer.stderr, stderr, "{command:?}");
        assert_eq!(
            sequence::after(&op, &command, answer.exit, &answer.stdout, &answer.stderr, 0, &fixtures::checkout()),
            Next::End(worker::Done::FailedWithOutput {
                fault: worker::Fault::Workflows,
                diagnostic: worker::PushDiagnostic::new(&diagnostic, 0),
            }),
            "{command:?}"
        );
    }
}
#[test]
fn failures_without_a_fault_result_end_with_the_requested_git_diagnostic() {
    let local = Command::IsAncestor { expected: commit(BASE), commit: commit(TOPIC) };
    let message = b"message\n".as_slice();
    let oversized = vec![b'x'; usize::try_from(BODY_BYTES).expect("body bytes") + 1];
    let unreachable = (128, temper_worker_domain_checkout::git::Fault::Unreachable);
    let broken = (125, temper_worker_domain_checkout::git::Fault::Broken);
    let rows=[
        ("status",local.clone(),vec![(ancestor(),Response::Raw(503,vec![]))],false,message,unreachable,b"fatal: unable to access 'http://127.0.0.1:3000/acme/app.git': The requested URL returned error: 503\n".as_slice()),
        ("refused",local.clone(),vec![],true,message,unreachable,b"fatal: unable to access 'http://127.0.0.1:3000/acme/app.git': Failed to connect to 127.0.0.1 port 3000: Couldn't connect to server\n"),
        ("reset",local.clone(),vec![(ancestor(),Response::Reset)],false,message,unreachable,b"fatal: unable to access 'http://127.0.0.1:3000/acme/app.git': Failed to connect to 127.0.0.1 port 3000: Couldn't connect to server\n"),
        ("early close",local,vec![(ancestor(),Response::Close)],false,message,unreachable,b"fatal: unable to access 'http://127.0.0.1:3000/acme/app.git': Failed to connect to 127.0.0.1 port 3000: Couldn't connect to server\n"),
        ("store status",commit_tree(),vec![(commit_tree_call(),Response::Error(507,api::Error::Full))],false,message,unreachable,b"fatal: unable to access 'http://127.0.0.1:3000/acme/app.git': The requested URL returned error: 507\n"),
        ("oversized message",commit_tree(),vec![],false,oversized.as_slice(),broken,b"temper fake git: broken: request\n"),
    ];
    for (name, command, script, refused, input, (exit, fault), stderr) in rows {
        let mut disk = Disk::new(&files(REMOTE));
        let expected_calls: Vec<_> = script.iter().map(|(call, _)| call.clone()).collect();
        let mut net = Net::new(script);
        net.refused = refused;
        let answer = disk.run(&spawn(&command), &mut net, input);
        assert_eq!(answer.exit, exit, "{name}");
        assert_eq!(answer.stderr, stderr, "{name}");
        assert_eq!(net.seen, expected_calls, "{name}: only scripted requests sent");
        assert_eq!(
            output::classify(&answer.stderr, temper_worker_domain_checkout::git::Kind::Fetch),
            fault,
            "{name}: classifier"
        );
    }
}
#[test]
fn missing_or_malformed_routes_have_their_own_fatal_exit() {
    let rows = [
        Response::Raw(404, vec![]),
        Response::Raw(405, vec![]),
        Response::Raw(200, b"{}".to_vec()),
        Response::Raw(200, b"{broken".to_vec()),
    ];
    for response in rows {
        let (answer, _, _) = run(&clone_command(), vec![(clone_call(), response)]);
        assert_eq!(answer.exit, 128);
        assert_eq!(answer.stderr, b"fatal: 127.0.0.1:3000 serves no fake git route\n");
    }
}
#[test]
fn repository_failures_are_logged_and_classified_without_retrying_a_write() {
    let rows = [
        (
            Response::Error(404, api::Error::Missing(api::What::Repository)),
            false,
            temper_worker_domain_checkout::git::Fault::Missing {
                missing: temper_worker_domain_checkout::git::Missing::Repository,
            },
        ),
        (Response::Reset, false, temper_worker_domain_checkout::git::Fault::Unreachable),
        (Response::Close, false, temper_worker_domain_checkout::git::Fault::Unreachable),
        (Response::Raw(502, vec![]), true, temper_worker_domain_checkout::git::Fault::Unreachable),
    ];
    for (response, refused, expected) in rows {
        let mut disk = Disk::new(&files(REMOTE));
        let mut net = Net::new(if refused { vec![] } else { vec![(clone_call(), response)] });
        net.refused = refused;
        let answer = disk.run(&spawn(&clone_command()), &mut net, b"");
        assert_eq!(answer.exit, 128);
        assert_eq!(output::classify(&answer.stderr, temper_worker_domain_checkout::git::Kind::Store), expected);
    }
}
#[test]
fn hosts_without_an_ip_and_port_fail_before_opening_a_socket() {
    for (remote, stderr) in [
        (
            b"https://forge.invalid/acme/app.git".as_slice(),
            b"fatal: unable to access 'https://forge.invalid/acme/app.git': Could not resolve host: forge.invalid\n"
                .as_slice(),
        ),
        (
            b"http://localhost/acme/app.git".as_slice(),
            b"fatal: unable to access 'http://localhost/acme/app.git': Could not resolve host: localhost\n".as_slice(),
        ),
    ] {
        let mut disk = Disk::new(&files(REMOTE));
        let mut net = Net::new(vec![]);
        let answer = disk.run(
            &spawn(&Command::Store { remote: remote.into(), directory: b"copy".as_slice().into() }),
            &mut net,
            b"",
        );
        assert_eq!(answer.exit, 128);
        assert_eq!(answer.stderr, stderr);
        assert_eq!(net.connected.len(), 0);
    }
}
#[test]
fn the_runs_bound_lets_the_last_run_finish_and_ends_the_next() {
    // Every empty objects answer costs one discarded run. With MAX_RUNS - 2
    // of them, the answer that fills the object makes the last run MAX_RUNS;
    // with MAX_RUNS, the run past the bound is never made.
    let missing = object_call(TOPIC);
    let empty = Response::Answer(RemoteAnswer::Objects { objects: Box::new([]), graph: Box::new([]) });
    let runs = usize::try_from(crate::MAX_RUNS).expect("runs");
    let rows = [
        (runs - 2, Some(objects(TOPIC)), 0, b"".as_slice(), runs - 1, b"topic\n".as_slice()),
        (runs, None, 125, b"temper fake git: broken: runs\n".as_slice(), runs, b"base\n".as_slice()),
    ];
    for (empties, last, exit, stderr, seen, file) in rows {
        let mut script = vec![(missing.clone(), empty.clone()); empties];
        script.extend(last.map(|last| (missing.clone(), last)));
        let (answer, mut disk, net) = run(&Command::CheckOut { commit: commit(TOPIC) }, script);
        assert_eq!(answer.exit, exit, "{empties} empty answers");
        assert_eq!(answer.stderr, stderr, "{empties} empty answers");
        assert_eq!(net.seen.len(), seen, "{empties} empty answers");
        assert_eq!(disk.read(b"repo/file").as_deref(), Some(file), "{empties} empty answers");
    }
}

fn answer_miss(route: &mut Route, net: &mut Net, connection: &mut crate::connection::Connection, missing: Call) {
    let exchange = crate::exchange::Exchange::new(missing, REMOTE.to_vec()).expect("listener");
    let (request, body) = exchange.request(None, &limits()).expect("request");
    connection.call(exchange.address, request, body);
    let reply = net.exchange(connection);
    let (call, answer, authenticated) = exchange.finish(reply, &limits()).expect("remote answer");
    route.receive(call, answer, authenticated);
}
#[test]
fn commits_and_merges_discard_their_placeholders_before_keeping_output_or_files() {
    let rows = [("commit", None, None), ("merge", Some(TOPIC), Some(u64::MAX))];
    for (name, merging, placeholder) in rows {
        let call = match merging {
            Some(merge_parent) => Call::Merge {
                parent: BASE,
                merge_parent,
                tree: tree(b"changed\n"),
                message: b"message\n".as_slice().into(),
            },
            None => Call::Commit { parent: BASE, tree: tree(b"changed\n"), message: b"message\n".as_slice().into() },
        };
        let mut net = Net::new(vec![(call.clone(), Response::Answer(RemoteAnswer::Stored(Some(STORED))))]);
        let mut route = Route::new(limits());
        let mut connection = route.connection().expect("route connection");
        let mut kept = None;
        let mut first = true;
        for _ in 0..4 {
            route.replay();
            let mut checkout = Checkout::new();
            for (path, bytes) in files(REMOTE) {
                checkout.write(&path, &bytes);
            }
            checkout.write(b"repo/file", b"changed\n");
            let result = match merging {
                Some(second) => Some(
                    kit::commit_merging(&mut route, &mut checkout, b"repo", BASE, second, b"message\n")
                        .expect("locally present parents"),
                ),
                None => {
                    kit::commit(&mut route, &mut checkout, b"repo", BASE, b"message\n").expect("locally present parent")
                }
            };
            if let Missing::Call(missing) = route.missed() {
                assert_eq!(result, placeholder, "{name}: kit accepts placeholder");
                assert!(first, "{name}: one write miss");
                first = false;
                answer_miss(&mut route, &mut net, &mut connection, missing);
            } else {
                kept = Some((result.map(crate::id::id), checkout));
                break;
            }
        }
        net.close(&mut connection);
        let (printed, checkout) = kept.expect("a complete run");
        assert_eq!(printed, Some(*b"1d0b14e4db018fed000000000000000300000000"), "{name}: output");
        assert!(checkout.exists(b"repo/.git/objects/3"), "{name}: final commit");
        assert!(!checkout.exists(b"repo/.git/objects/18446744073709551615"), "{name}: discarded placeholder");
        assert_eq!(net.seen, [call], "{name}: write once");
    }
}
#[test]
fn object_reads_cache_whole_objects_and_the_ancestry_graph() {
    enum Read {
        Parent,
        MergeParent,
        Tree,
        Message,
    }
    for read in [Read::Parent, Read::MergeParent, Read::Tree, Read::Message] {
        let mut route = Route::new(limits());
        route.replay();
        match read {
            Read::Parent => {
                route.parent(TOPIC);
            }
            Read::MergeParent => {
                route.merge_parent(TOPIC);
            }
            Read::Tree => {
                route.tree(TOPIC);
            }
            Read::Message => {
                route.message(TOPIC);
            }
        }
        let Missing::Call(missing) = route.missed() else { panic!("first read misses") };
        assert_eq!(missing, object_call(TOPIC));
        let mut net = Net::new(vec![(missing.clone(), objects(TOPIC))]);
        let mut connection = route.connection().expect("connection");
        answer_miss(&mut route, &mut net, &mut connection, missing);
        net.close(&mut connection);
        route.replay();
        assert_eq!(route.parent(TOPIC), Some(BASE));
        assert_eq!(route.merge_parent(TOPIC), None);
        assert_eq!(route.parent(BASE), None);
        assert_eq!(route.tree(TOPIC), Tree::from([(b"file".to_vec(), b"topic\n".to_vec())]));
        assert_eq!(route.message(TOPIC), b"message");
        assert_eq!(route.missed(), Missing::None);
    }
}
#[test]
fn an_out_of_order_replay_names_the_requested_and_logged_calls() {
    let mut route = Route::new(limits());
    route.receive(branch(), Ok(RemoteAnswer::Commit(BASE)), true);
    route.replay();
    assert_eq!(route.finding(), None);
    assert!(!route.is_ancestor(BASE, TOPIC), "an out-of-order call gets a placeholder");
    let asked = Call::Ancestor { ancestor: BASE, commit: TOPIC };
    let message = format!("replay asked {asked:?}; logged {:?}", branch());
    assert_eq!(route.finding(), Some(message.as_str()));
    assert_eq!(route.missed(), Missing::Call(asked));
    assert_eq!(route.branch(REMOTE, b"main"), None, "the failed replay cannot consume a logged answer");
    assert_eq!(route.finding(), Some(message.as_str()), "the first finding is retained");
}

#[test]
fn a_lost_push_answer_does_not_send_the_write_again() {
    let call = push_call();
    let (answer, _, net) = run(&push_command(), vec![(call.clone(), Response::Reset)]);
    assert_eq!(answer.exit, 128);
    assert_eq!(net.seen, [call]);
    assert_eq!(
        output::classify(&answer.stderr, temper_worker_domain_checkout::git::Kind::Push),
        temper_worker_domain_checkout::git::Fault::Unreachable
    );
}

#[test]
fn cat_file_returns_the_stored_commit_message() {
    let call = object_call(TOPIC);
    let command = Command::ReadMessage { commit: commit(TOPIC) };
    let (answer, disk, net) = run(&command, vec![(call.clone(), objects(TOPIC))]);
    assert_eq!(answer.exit, 0);
    assert_eq!(answer.stdout, b"tree fake\n\nmessage");
    assert_eq!(answer.stderr, []);
    assert_eq!(net.seen, [call]);
    assert_eq!(disk.written, [] as [Vec<u8>; 0]);
}

#[test]
fn cat_file_refuses_a_commit_not_in_the_checkout() {
    let command = Command::ReadMessage { commit: commit(STORED) };
    let (answer, _, net) = run(&command, vec![]);
    assert_eq!(answer.exit, 128);
    assert_eq!(answer.stdout, []);
    assert_eq!(net.seen, [] as [Call; 0]);
}

#[test]
fn brings_commands_read_the_shared_graph_and_list_only_commits_outside_the_base() {
    for (command, script, expected) in [
        (
            Command::MergeBases { head: commit(TOPIC), upstream: commit(BASE) },
            vec![(object_call(TOPIC), objects(TOPIC))],
            [crate::id::id(BASE).as_slice(), b"\n"].concat(),
        ),
        (
            Command::BringsList { bases: Box::new([commit(TOPIC)]), base: commit(BASE) },
            vec![(object_call(BASE), objects(BASE)), (object_call(TOPIC), objects(TOPIC))],
            [crate::id::id(TOPIC).as_slice(), b"\n"].concat(),
        ),
        (
            Command::BringsList { bases: Box::new([commit(TOPIC)]), base: commit(TOPIC) },
            vec![(object_call(TOPIC), objects(TOPIC))],
            Vec::new(),
        ),
    ] {
        let (answer, _, _net) = run(&command, script);
        assert_eq!(answer.exit, 0, "{command:?}: {answer:?}");
        assert_eq!(answer.stdout, expected, "{command:?}");
        assert_eq!(answer.stderr, Vec::<u8>::new());
    }
}

type Vector = &'static [&'static [u8]];
fn partial_vectors() -> [(Vector, Vector); 6] {
    const ID: &[u8] = b"0000000000000000000000000000000000000001";
    [
        (
            &[
                b"clone",
                b"--bare",
                b"--filter=blob:none",
                b"--single-branch",
                b"--no-tags",
                b"--quiet",
                b"--",
                REMOTE,
                b"1",
            ],
            &[b"clone", b"--bare", b"--single-branch", b"--no-tags", b"--quiet", b"--", REMOTE, b"1"],
        ),
        (
            &[
                b"fetch",
                b"--porcelain",
                b"--verbose",
                b"--filter=blob:none",
                b"--no-tags",
                b"--no-write-fetch-head",
                b"--no-recurse-submodules",
                b"--",
                REMOTE,
                b"+HEAD:refs/temper/7/fetched",
            ],
            &[
                b"fetch",
                b"--porcelain",
                b"--verbose",
                b"--no-tags",
                b"--no-write-fetch-head",
                b"--no-recurse-submodules",
                b"--",
                REMOTE,
                b"+HEAD:refs/temper/7/fetched",
            ],
        ),
        (
            &[
                b"fetch",
                b"--porcelain",
                b"--verbose",
                b"--no-filter",
                b"--no-tags",
                b"--no-write-fetch-head",
                b"--no-recurse-submodules",
                b"--",
                REMOTE,
                b"+refs/temper/counts:refs/temper/7/counts",
            ],
            &[
                b"fetch",
                b"--porcelain",
                b"--verbose",
                b"--filter=blob:none",
                b"--no-tags",
                b"--no-write-fetch-head",
                b"--no-recurse-submodules",
                b"--",
                REMOTE,
                b"+refs/temper/counts:refs/temper/7/counts",
            ],
        ),
        (
            &[b"-c", b"remote.origin.promisor=true", b"checkout", b"--force", b"--detach", ID],
            &[b"checkout", b"--force", b"--detach", ID],
        ),
        (
            &[b"-c", b"remote.origin.promisor=true", b"merge", b"--no-commit", b"--no-ff", b"--", ID],
            &[b"merge", b"--no-commit", b"--no-ff", b"--", ID],
        ),
        (
            &[
                b"-c",
                b"remote.origin.promisor=true",
                b"log",
                b"--no-merges",
                b"-M",
                b"--diff-filter=R",
                b"--format=%H",
                b"HEAD...0000000000000000000000000000000000000002",
                b"--",
            ],
            &[
                b"log",
                b"--no-merges",
                b"-M",
                b"--diff-filter=R",
                b"--format=%H",
                b"HEAD...0000000000000000000000000000000000000002",
                b"--",
            ],
        ),
    ]
}

fn vector_spawn(tail: &[&[u8]]) -> k::Spawn {
    let mut request = spawn(&Command::Store { remote: REMOTE.into(), directory: b"1".as_slice().into() });
    request.args = invocation::SETTINGS
        .iter()
        .flat_map(|setting| [Box::from(b"-c".as_slice()), Box::from(*setting)])
        .chain(tail.iter().map(|arg| Box::from(*arg)))
        .collect();
    request
}

#[test]
fn blobless_and_promisor_vectors_are_admitted_and_old_vectors_are_usage() {
    for (new, old) in partial_vectors() {
        assert!(crate::check::check(&vector_spawn(new)).is_ok(), "new vector: {new:?}");
        assert_eq!(crate::check::check(&vector_spawn(old)).expect_err("old vector"), crate::check::Refusal::Usage);
    }
}

#[test]
fn copy_clean_keeps_tracked_and_ignored_worktree_files() {
    let files: Vec<_> = [
        (b"repo/.gitignore".as_slice(), b"*.out\ntarget/\n".as_slice()),
        (b"repo/a.txt", b"tracked worktree text\n"),
        (b"repo/new.txt", b"untracked\n"),
        (b"repo/scratch/x", b"nested untracked\n"),
        (b"repo/build.out", b"ignored file\n"),
        (b"repo/target/debug/x", b"ignored directory contents\n"),
        (b"gitdirs/app/temper-index/.gitignore", b"*.out\ntarget/\n"),
        (b"gitdirs/app/temper-index/a.txt", b"tracked index text\n"),
    ]
    .into_iter()
    .map(|(path, bytes)| (path.to_vec(), bytes.to_vec()))
    .collect();
    let command = Command::Copy(CopyCommand::Clean);
    let mut request = spawn(&command);
    request.dir = Box::new([]);
    request.args = invocation::arguments_at(&command, Some(b"gitdirs/app"), Some(b"repo"));
    let mut disk = Disk::new(&files);
    let answer = disk.run(&request, &mut Net::new(vec![]), b"");
    assert_eq!(answer, crate::Answer { exit: 0, stdout: vec![], stderr: vec![] });
    for (path, expected) in [
        (b"repo/.gitignore".as_slice(), Some(b"*.out\ntarget/\n".as_slice())),
        (b"repo/a.txt", Some(b"tracked worktree text\n")),
        (b"repo/new.txt", None),
        (b"repo/build.out", Some(b"ignored file\n")),
        (b"repo/target/debug/x", Some(b"ignored directory contents\n")),
        (b"gitdirs/app/temper-index/a.txt", Some(b"tracked index text\n")),
    ] {
        assert_eq!(disk.read(path).as_deref(), expected, "{}", String::from_utf8_lossy(path));
    }
    assert!(!disk.directory_exists(b"repo/scratch"));
}

#[test]
fn create_by_push_uses_one_cas_and_reports_both_existing_branch_statuses() {
    for (existing, exit, status) in [
        (None, 0, output::Status::NewBranch),
        (Some(TOPIC), 0, output::Status::UpToDate),
        (Some(BASE), 1, output::Status::StaleInfo),
    ] {
        let call = create_call();
        let (answer, _, net) =
            run(&create_command(), vec![(call.clone(), Response::Answer(RemoteAnswer::PushNew { existing }))]);
        assert_eq!(answer.exit, exit);
        assert_eq!(output::status(&answer.stdout, b"main"), Some(status));
        assert_eq!(net.seen, [call], "the compare-and-swap returns its existing head, with no preflight read");
    }
}

#[test]
fn history_comparison_has_no_fake_blob_work() {
    let mut disk = Disk::new(&files(REMOTE));
    let mut net = Net::new(vec![]);
    let answer = disk.run(&spawn(&Command::MergeHistory { theirs: commit(TOPIC) }), &mut net, b"");
    assert_eq!(answer, crate::Answer { exit: 0, stdout: vec![], stderr: vec![] });
    assert_eq!(disk.opened, Vec::<Vec<u8>>::new());
    assert_eq!(net.seen, Vec::<Call>::new());
}

#[test]
fn lazy_fetch_commands_require_the_credential_header() {
    for (new, _) in partial_vectors().into_iter().skip(2) {
        let mut request = vector_spawn(new);
        request.env = invocation::environment(b"/home", None, None);
        assert_eq!(
            crate::check::check(&request).expect_err("missing credential"),
            crate::check::Refusal::Broken("credential configuration")
        );
    }
}
