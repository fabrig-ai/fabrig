//! Copy invocations on the program's file and argv boundaries.
use super::{Disk, Net, Response, TOPIC, api, commit, git, object_call, spawn, worker_files};
use crate::Answer;
use temper_worker_domain_checkout::git::Commit;
use temper_worker_protocol_git::invocation::{self, Command, CopyCommand};

const DELIVER_ID: &[u8] = b"1a2485251c33a70432394c93fb89330ef214bfc9"; // blob of #!/bin/sh\n
const HOOK: &[u8] = b"#!/bin/sh\n";
const FINISH_MODE: &[u8] = b"repo/worker-git/temper-tree-links/2/.temper/hooks/finish";

fn request(command: &Command) -> skein_io::kernel::Spawn {
    let mut call = spawn(command);
    call.args = invocation::arguments_at(command, Some(b"worker-git"), Some(b"worktree"));
    assert_eq!(crate::check(&call).expect("admitted copy argv").command, *command);
    call
}

fn read(disk: &mut Disk, command: CopyCommand, files: &[(&[u8], &[u8])]) -> Vec<u8> {
    let mut net = Net::new(vec![(
        object_call(TOPIC),
        Response::Answer(git::Answer::Objects {
            objects: Box::new([git::Object {
                commit: TOPIC,
                parent: None,
                merge_parent: None,
                tree: files
                    .iter()
                    .map(|&(path, content)| api::File { path: path.into(), content: content.into() })
                    .collect(),
                message: Box::default(),
            }]),
            graph: Box::default(),
        }),
    )]);
    let answer = disk.run(&request(&Command::Copy(command)), &mut net, b"");
    assert_eq!(answer.exit, 0, "{answer:?}");
    assert_eq!(answer.stderr, b"");
    assert_eq!(net.seen, [object_call(TOPIC)]);
    assert_eq!(disk.written.len(), 0, "committed hook reads are read-only");
    answer.stdout
}

fn object(record: &[u8], mode: &[u8], name: &[u8]) -> Commit {
    let oid = record.strip_prefix(mode).and_then(|tail| tail.strip_prefix(b" ")).expect("mode and type");
    let oid = oid.strip_suffix(name).and_then(|head| head.strip_suffix(b"\t")).expect("tab and literal path");
    assert_eq!(oid.len(), 40);
    invocation::object(oid).expect("hex object id")
}

fn directory(disk: &mut Disk, files: &[(&[u8], &[u8])]) -> Commit {
    let stdout = read(disk, CopyCommand::HookDirectory { commit: commit(TOPIC) }, files);
    object(stdout.strip_suffix(b"\0").expect("NUL terminator"), b"040000 tree", b".temper/hooks")
}

#[test]
fn only_copy_clean_keeps_ignored_build_outputs() {
    let mut files = worker_files();
    for (path, contents) in [
        (b"repo/worktree/.gitignore".as_slice(), b"out/\n".as_slice()),
        (b"repo/worker-git/temper-index/.gitignore", b"out/\n"),
        (b"repo/worktree/out/object", b"ignored"),
        (b"repo/worktree/loose", b"untracked"),
    ] {
        files.push((path.to_vec(), contents.to_vec()));
    }
    for (command, ignored) in [(Command::Clean, None), (Command::Copy(CopyCommand::Clean), Some(b"ignored".as_slice()))]
    {
        let mut disk = Disk::new(&files);
        let answer = disk.run(&request(&command), &mut Net::new(vec![]), b"");
        assert_eq!(answer, Answer { exit: 0, stdout: vec![], stderr: vec![] });
        assert_eq!(disk.read(b"repo/worktree/file").as_deref(), Some(b"base\n".as_slice()));
        assert_eq!(disk.read(b"repo/worktree/.gitignore").as_deref(), Some(b"out/\n".as_slice()));
        assert_eq!(disk.read(b"repo/worktree/out/object").as_deref(), ignored);
        assert_eq!(disk.read(b"repo/worktree/loose"), None);
    }
}

#[test]
fn copy_hook_directory_lists_only_the_committed_path() {
    let mut files = worker_files();
    files.push((b"repo/worktree/.temper/hooks/finish".to_vec(), b"working file".to_vec()));
    let mut disk = Disk::new(&files);
    let missing = [(b".temper/hooks0/finish".as_slice(), HOOK)];
    assert_eq!(read(&mut disk, CopyCommand::HookDirectory { commit: commit(TOPIC) }, &missing), b"");
    assert!(disk.opened.iter().all(|path| path.starts_with(b"repo/worker-git")));

    let mut disk = Disk::new(&files);
    directory(&mut disk, &[(b".temper/hooks/deliver", HOOK)]);
    assert!(disk.opened.iter().all(|path| path.starts_with(b"repo/worker-git")));
}

#[test]
fn copy_hook_entries_list_only_present_hooks_in_git_order() {
    let mut files = worker_files();
    files.push((FINISH_MODE.to_vec(), vec![]));
    let mut disk = Disk::new(&files);
    let neither = [(b".temper/hooks/other".as_slice(), HOOK)];
    let tree = directory(&mut disk, &neither);
    assert_eq!(read(&mut disk, CopyCommand::HookEntries { tree }, &neither), b"");

    let mut disk = Disk::new(&files);
    let both =
        [(b".temper/hooks/finish".as_slice(), b"deliver".as_slice()), (b".temper/hooks/deliver", HOOK), neither[0]];
    let tree = directory(&mut disk, &both);
    let stdout = read(&mut disk, CopyCommand::HookEntries { tree }, &both);
    let mut entries = stdout.split(|&byte| byte == 0);
    assert_eq!(
        object(entries.next().expect("deliver entry"), b"100644 blob", b"deliver"),
        invocation::object(DELIVER_ID).expect("fixture blob")
    );
    object(entries.next().expect("finish entry"), b"120000 blob", b"finish");
    assert_eq!(entries.collect::<Vec<_>>(), [b"".as_slice()]);
}

#[test]
fn copy_hook_link_prints_the_target_verbatim() {
    let mut files = worker_files();
    files.push((FINISH_MODE.to_vec(), vec![]));
    let mut disk = Disk::new(&files);
    let linked = [(b".temper/hooks/finish".as_slice(), b"deliver".as_slice())];
    let tree = directory(&mut disk, &linked);
    let entries = read(&mut disk, CopyCommand::HookEntries { tree }, &linked);
    let blob = object(entries.strip_suffix(b"\0").expect("NUL terminator"), b"120000 blob", b"finish");
    assert_eq!(read(&mut disk, CopyCommand::HookLink { blob, hook: Box::default() }, &linked), b"deliver");
}

#[test]
fn copy_hook_reads_refuse_objects_not_held_locally() {
    let mut files = worker_files();
    files.push((FINISH_MODE.to_vec(), vec![]));
    let linked = [(b".temper/hooks/finish".as_slice(), b"deliver".as_slice())];
    let mut disk = Disk::new(&files);
    let tree = directory(&mut disk, &linked);
    let entries = read(&mut disk, CopyCommand::HookEntries { tree }, &linked);
    let blob = object(entries.strip_suffix(b"\0").expect("NUL terminator"), b"120000 blob", b"finish");

    files.retain(|(path, _)| path != b"repo/worker-git/objects/2");
    let mut disk = Disk::new(&files);
    for command in [
        CopyCommand::HookDirectory { commit: commit(TOPIC) },
        CopyCommand::HookEntries { tree },
        CopyCommand::HookLink { blob, hook: Box::default() },
    ] {
        let answer = disk.run(&request(&Command::Copy(command)), &mut Net::new(vec![]), b"");
        assert_eq!(answer.exit, 128, "{answer:?}");
        assert!(answer.stderr.starts_with(b"fatal: "));
        assert_eq!(answer.stdout, b"");
    }
}
