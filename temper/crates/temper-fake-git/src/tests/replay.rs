use super::{Call, Command, Disk, Net, REMOTE, RemoteAnswer, Response, api, commit, git, invocation, object_call};
use crate::{Answer, check, id::id};
use invocation::CopyCommand;
use temper_worker_domain_checkout::git::Kind;

const FROM: u64 = 1;
const FIRST: u64 = 2;
const SECOND: u64 = 3;
const MERGE: u64 = 4;
const EMPTY: u64 = 5;
const ONTO: u64 = 6;
const REPLAYED_FIRST: u64 = 7;
const REPLAYED_SECOND: u64 = 8;
const REPLAYED_EMPTY: u64 = 9;
const STATE: &[u8] = b"repo/.git/temper-replay-head";
const HEAD: &[u8] = b"repo/.git/temper-head";
fn abort() -> Command {
    Command::Copy(CopyCommand::Abort { files: Box::new([]), cut: false })
}

fn replay() -> Command {
    Command::Copy(CopyCommand::Replay { from: commit(FROM), onto: commit(ONTO) })
}

fn spawn(command: &Command) -> skein_io::kernel::Spawn {
    super::spawn_with_kind(command, Some(Kind::Replay))
}

#[test]
fn replay_vectors_parse_exactly() {
    let onto = id(ONTO);
    let from = id(FROM);
    let rows: &[(Command, &[&[u8]])] = &[
        (Command::Copy(CopyCommand::Quit), &[b"rebase", b"--quit"]),
        (
            replay(),
            &[
                b"-c",
                b"remote.origin.promisor=true",
                b"rebase",
                b"--quiet",
                b"--no-rebase-merges",
                b"--no-autostash",
                b"--no-update-refs",
                b"--no-autosquash",
                b"--no-fork-point",
                b"--no-gpg-sign",
                b"--reapply-cherry-picks",
                b"--empty=keep",
                b"--force-rebase",
                b"--onto",
                &onto,
                &from,
            ],
        ),
        (Command::Copy(CopyCommand::Head), &[b"rev-parse", b"--verify", b"HEAD"]),
        (Command::Unmerged, &[b"diff-files", b"--name-only", b"-z", b"--diff-filter=U"]),
        (abort(), &[b"-c", b"remote.origin.promisor=true", b"rebase", b"--abort"]),
    ];
    for (command, words) in rows {
        let mut spawn = spawn(command);
        spawn.args = invocation::SETTINGS
            .iter()
            .flat_map(|setting| [b"-c".as_slice(), setting])
            .chain(words.iter().copied())
            .map(Box::from)
            .collect();
        assert_eq!(&check(&spawn).expect("1.16 vector is admitted").command, command);
    }
}

fn disk(head: u64, files: &[(&[u8], &[u8])], state: Option<u64>) -> Disk {
    let mut disk =
        vec![(HEAD.to_vec(), head.to_le_bytes().to_vec()), (b"repo/.git/temper-remote".to_vec(), REMOTE.to_vec())];
    disk.extend((FROM..=ONTO).map(|commit| (format!("repo/.git/objects/{commit}").into_bytes(), Vec::new())));
    for &(path, content) in files {
        for prefix in [b"repo/".as_slice(), b"repo/.git/temper-index/"] {
            disk.push(([prefix, path].concat(), content.to_vec()));
        }
    }
    if let Some(original) = state {
        disk.push((STATE.to_vec(), original.to_le_bytes().to_vec()));
    }
    Disk::new(&disk)
}

fn local(disk: &mut Disk, command: &Command) -> Answer {
    disk.run(&spawn(command), &mut Net::new(vec![]), b"")
}

fn assert_head(disk: &mut Disk, head: u64) {
    let answer = local(disk, &Command::Copy(CopyCommand::Head));
    assert_eq!(answer.exit, 0);
    assert_eq!(answer.stdout, [id(head).as_slice(), b"\n"].concat());
}

#[test]
fn quit_clears_only_the_replay_state() {
    let mut disk = disk(FIRST, &[(b"file", b"partly replayed\n")], Some(SECOND));
    let quit = Command::Copy(CopyCommand::Quit);
    assert_eq!(local(&mut disk, &quit).exit, 0);
    assert_eq!(disk.read(STATE), None);
    assert_head(&mut disk, FIRST);
    assert_eq!(disk.read(b"repo/file").as_deref(), Some(b"partly replayed\n".as_slice()));
    let answer = local(&mut disk, &quit);
    assert_eq!(answer.exit, 128);
    assert_eq!(answer.stderr, b"fatal: No rebase in progress?\n");
}

fn tree(files: &[(&[u8], &[u8])]) -> Box<[api::File]> {
    files.iter().map(|&(path, content)| api::File { path: path.into(), content: content.into() }).collect()
}

fn read(
    commit: u64,
    parent: Option<u64>,
    files: &[(&[u8], &[u8])],
    message: &[u8],
    graph: &[git::Parents],
) -> (Call, Response) {
    let object = git::Object { commit, parent, merge_parent: None, tree: tree(files), message: message.into() };
    (object_call(commit), Response::Answer(RemoteAnswer::Objects { objects: Box::new([object]), graph: graph.into() }))
}

fn store(parent: u64, files: &[(&[u8], &[u8])], message: &[u8], commit: u64) -> (Call, Response) {
    let call = Call::CommitTree { parent: Some(parent), merging: None, tree: tree(files), message: message.into() };
    (call, Response::Answer(RemoteAnswer::Stored(Some(commit))))
}

#[test]
fn replay_orders_picks_drops_merges_and_keeps_empty_commits() {
    let from = [(b"file".as_slice(), b"base\n".as_slice()), (b"obsolete", b"old\n")];
    let first = [(b"file".as_slice(), b"copy\n".as_slice()), (b"obsolete", b"old\n")];
    let second = [(b"file".as_slice(), b"copy\n".as_slice()), (b"later", b"added\n")];
    let merged = [second[0], second[1], (b"merge-only", b"drop\n")];
    let onto = [from[0], (b"landed", b"keep\n"), from[1]];
    let replayed_first = [first[0], onto[1], first[1]];
    let replayed_second = [second[0], onto[1], second[1]];
    let graph = [
        git::Parents { commit: MERGE, parent: Some(SECOND), merge_parent: Some(FIRST) },
        git::Parents { commit: SECOND, parent: Some(FIRST), merge_parent: None },
        git::Parents { commit: FIRST, parent: Some(FROM), merge_parent: None },
        git::Parents { commit: FROM, parent: None, merge_parent: None },
    ];
    let merge = git::Object {
        commit: MERGE,
        parent: Some(SECOND),
        merge_parent: Some(FIRST),
        tree: tree(&merged),
        message: b"merge only".as_slice().into(),
    };
    let script = vec![
        read(EMPTY, Some(MERGE), &merged, b"empty save", &graph),
        read(ONTO, Some(FROM), &onto, b"landed", &[]),
        read(FROM, None, &from, b"offered", &[]),
        read(FIRST, Some(FROM), &first, b"first save", &[]),
        store(ONTO, &replayed_first, b"first save", REPLAYED_FIRST),
        read(SECOND, Some(FIRST), &second, b"second save", &[]),
        store(REPLAYED_FIRST, &replayed_second, b"second save", REPLAYED_SECOND),
        (
            object_call(MERGE),
            Response::Answer(RemoteAnswer::Objects { objects: Box::new([merge]), graph: Box::new([]) }),
        ),
        store(REPLAYED_SECOND, &replayed_second, b"empty save", REPLAYED_EMPTY),
    ];
    let mut disk = disk(EMPTY, &merged, None);
    let answer = disk.run(&spawn(&replay()), &mut Net::new(script), b"");
    assert_eq!(answer, Answer { exit: 0, stdout: vec![], stderr: vec![] });
    assert_head(&mut disk, REPLAYED_EMPTY);
    for (path, content) in replayed_second {
        assert_eq!(disk.read(&[b"repo/", path].concat()).as_deref(), Some(content));
        assert_eq!(disk.read(&[b"repo/.git/temper-index/", path].concat()).as_deref(), Some(content));
    }
    assert_eq!(disk.read(b"repo/merge-only"), None);
    assert_eq!(disk.read(b"repo/obsolete"), None);
    assert_eq!(disk.read(STATE), None);
    assert_eq!(disk.written.first().map(Vec::as_slice), Some(STATE), "state is created before applying changes");
}

#[test]
fn conflicting_replay_lists_paths_and_abort_restores_the_copy() {
    let from = [(b"file".as_slice(), b"base\n".as_slice())];
    let first = [from[0], (b"later", b"added\n")];
    let second = [(b"file".as_slice(), b"copy\n".as_slice()), first[1]];
    let onto = [(b"file".as_slice(), b"landed\n".as_slice())];
    let after_first = [onto[0], first[1]];
    let graph = [
        git::Parents { commit: FIRST, parent: Some(FROM), merge_parent: None },
        git::Parents { commit: FROM, parent: None, merge_parent: None },
    ];
    let script = vec![
        read(SECOND, Some(FIRST), &second, b"conflicts", &graph),
        read(ONTO, Some(FROM), &onto, b"landed", &[]),
        read(FROM, None, &from, b"offered", &[]),
        read(FIRST, Some(FROM), &first, b"clean", &[]),
        store(ONTO, &after_first, b"clean", REPLAYED_FIRST),
    ];
    let mut disk = disk(SECOND, &second, None);
    let answer = disk.run(&spawn(&replay()), &mut Net::new(script), b"");
    assert_eq!(answer.exit, 1);
    assert_head(&mut disk, REPLAYED_FIRST);
    assert_eq!(disk.read(STATE).as_deref(), Some(SECOND.to_le_bytes().as_slice()));
    assert_eq!(disk.read(b"repo/.git/MERGE_HEAD"), None);
    assert_eq!(
        disk.read(b"repo/file").as_deref(),
        Some(b"<<<<<<< ours\nlanded\n=======\ncopy\n>>>>>>> theirs\n".as_slice())
    );
    assert_eq!(local(&mut disk, &Command::Unmerged).stdout, b"file\0");

    let answer =
        disk.run(&spawn(&abort()), &mut Net::new(vec![read(SECOND, Some(FIRST), &second, b"conflicts", &graph)]), b"");
    assert_eq!(answer.exit, 0);
    assert_head(&mut disk, SECOND);
    assert_eq!(disk.read(b"repo/file").as_deref(), Some(b"copy\n".as_slice()));
    assert_eq!(disk.read(b"repo/later").as_deref(), Some(b"added\n".as_slice()));
    assert_eq!(disk.read(b"repo/.git/temper-index/file").as_deref(), Some(b"copy\n".as_slice()));
    assert_eq!(local(&mut disk, &Command::Unmerged).stdout, []);
    assert_eq!(disk.read(STATE), None);
}

#[test]
fn leased_push_reports_forced_update_or_stale_info() {
    let command = super::push_command();
    let old = id(super::BASE);
    let new = id(super::TOPIC);
    let old = std::str::from_utf8(&old[..7]).expect("hex");
    let short = std::str::from_utf8(&new[..7]).expect("hex");
    let remote = std::str::from_utf8(REMOTE).expect("URL");
    let new = std::str::from_utf8(&new).expect("hex");
    for (result, flag, summary, exit) in [
        (api::Pushed::Pushed, '+', format!("{old}...{short} (forced update)"), 0),
        (api::Pushed::Rejected, '!', "[rejected] (stale info)".into(), 1),
    ] {
        let mut script = vec![(super::push_call(), Response::Answer(RemoteAnswer::Pushed(result)))];
        if result == api::Pushed::Pushed {
            script.push((super::ancestor(), Response::Answer(RemoteAnswer::Ancestor(false))));
        }
        let (answer, _, _) = super::run(&command, script);
        assert_eq!(answer.exit, exit);
        assert_eq!(answer.stdout, format!("To {remote}\n{flag}\t{new}:refs/heads/main\t{summary}\nDone\n").as_bytes());
    }
}
