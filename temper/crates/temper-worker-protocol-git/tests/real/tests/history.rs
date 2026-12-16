//! The worker's bounded commit range and raw messages from real Git.
use skein_lib::{List, Token, bytes};
use std::{
    ffi::OsStr,
    fs::{self, File},
    os::unix::ffi::OsStrExt,
    path::Path,
    process::{Command, Output, Stdio},
};
use temper_worker_domain_checkout::git::{self, MESSAGE_RANGE_BYTES, MESSAGE_RANGE_COMMITS};
use temper_worker_protocol_git::{
    history::Step,
    invocation::{self, Command as Invocation},
    sequence::{self, Next},
    testing::{fixtures, history_batch},
};

fn run(root: &Path, args: &[&[u8]], input: &[u8]) -> Output {
    let stdin = root.join("stdin");
    fs::write(&stdin, input).unwrap();
    let mut command = Command::new("git");
    command.current_dir(root).env_clear().env("LC_ALL", "C");
    for arg in args {
        command.arg(OsStr::from_bytes(arg));
    }
    command.stdin(Stdio::from(File::open(stdin).unwrap())).output().unwrap()
}

fn ok(output: Output) -> Box<[u8]> {
    assert!(output.status.success(), "git stderr: {:?}", output.stderr);
    output.stdout.into_boxed_slice()
}

fn repository(root: &Path) -> git::Place {
    let at = git::Place { workspace: Token::new(7), repository: b"specimen".as_slice().into(), git: None };
    let dir = invocation::git_dir(&at);
    fs::create_dir_all(root.join(OsStr::from_bytes(&invocation::place(&at)))).unwrap();
    ok(run(root, &[b"init", b"-q", b"--bare", b"--object-format=sha1", &dir], b""));
    at
}

fn local(root: &Path, at: &git::Place, args: &[&[u8]], input: &[u8]) -> Box<[u8]> {
    let dir = invocation::git_dir(at);
    let mut words = List::uncapped();
    for word in [b"--git-dir".as_slice(), dir.as_ref()].iter().chain(args) {
        words.push(*word).unwrap();
    }
    ok(run(root, words.as_slice(), input))
}

fn id(line: &[u8]) -> Box<[u8]> {
    line.strip_suffix(b"\n").unwrap().into()
}

fn raw_commit(root: &Path, at: &git::Place, tree: &[u8], parent: Option<&[u8]>, message: &[u8]) -> Box<[u8]> {
    let parent = if let Some(parent) = parent { bytes::concat(&[b"parent ", parent, b"\n"]) } else { Box::new([]) };
    let raw = bytes::concat(&[
        b"tree ",
        tree,
        b"\n",
        &parent,
        b"author T <t@example.test> 0 +0000\ncommitter T <t@example.test> 0 +0000\n\n",
        message,
    ]);
    id(&local(root, at, &[b"hash-object", b"-t", b"commit", b"-w", b"--stdin"], &raw))
}

fn read(root: &Path, at: &git::Place, pin: &[u8], head: &[u8]) -> Option<Box<[Box<[u8]>]>> {
    let op = git::Op::CommitMessages {
        at: at.clone(),
        pin: invocation::object(pin).unwrap(),
        commit: invocation::object(head).unwrap(),
    };
    let mut next = sequence::first(&op);
    for _ in 0..3_u32 {
        let Next::Run(command) = &next else { break };
        let args = invocation::arguments_for(&op, command);
        let mut words = List::uncapped();
        for arg in &args {
            words.push(arg.as_ref()).unwrap();
        }
        let args = words.as_slice();
        next = if let Invocation::History(Step::Batch { base, ids, count }) = command {
            let out = run(root, args, ids);
            history_batch(*base, *count, &out.stdout, out.status.success(), &out.stderr)
        } else {
            let out = run(root, args, b"");
            sequence::after(
                &op,
                command,
                out.status.code().unwrap().try_into().unwrap(),
                &out.stdout,
                &out.stderr,
                0,
                &fixtures::checkout(),
            )
        };
    }
    let Next::End(git::Done::CommitMessages { messages, .. }) = next else {
        panic!("expected history terminal: {next:?}")
    };
    messages
}

#[test]
fn commit_messages_exclude_the_merge_base_and_enforce_the_total_raw_byte_limit() {
    let scratch = skein_scratch::Scratch::new_in(&skein_scratch::paths::target_tmp(), "worker-history-bytes");
    let root = scratch.path();
    let at = repository(root);
    let tree = id(&local(root, &at, &[b"mktree"], b""));
    let base = raw_commit(root, &at, &tree, None, b"Base\n\nFixes-finding: 9");
    let pin = raw_commit(root, &at, &tree, Some(&base), b"Not on the topic");
    let earlier_message = b"Earlier\rwithout a final LF";
    let earlier = raw_commit(root, &at, &tree, Some(&base), earlier_message);
    let mut large = bytes::zeroed(MESSAGE_RANGE_BYTES.checked_sub(earlier_message.len()).unwrap());
    large.fill(b'x');
    let head = raw_commit(root, &at, &tree, Some(&earlier), &large);
    let messages = read(root, &at, &pin, &head).expect("exactly one MiB is allowed");
    assert_eq!(messages.as_ref(), [large, earlier_message.as_slice().into()]);
    let over = raw_commit(root, &at, &tree, Some(&head), b"+");
    assert_eq!(read(root, &at, &pin, &over), None);
}

#[test]
fn commit_messages_refuse_a_commit_past_the_count_limit() {
    let scratch = skein_scratch::Scratch::new_in(&skein_scratch::paths::target_tmp(), "worker-history-count");
    let root = scratch.path();
    let at = repository(root);
    let tree = id(&local(root, &at, &[b"mktree"], b""));
    let base = raw_commit(root, &at, &tree, None, b"Start");
    let mut import = List::uncapped();
    for &byte in b"reset refs/heads/topic\nfrom ".iter().chain(&base).chain(b"\n\n") {
        import.push(byte).unwrap();
    }
    for _ in 0..=MESSAGE_RANGE_COMMITS {
        for &byte in b"commit refs/heads/topic\ncommitter T <t@example.test> 0 +0000\ndata 2\nx\n\n" {
            import.push(byte).unwrap();
        }
    }
    local(root, &at, &[b"fast-import", b"--quiet"], import.as_slice());
    let at_limit = id(&local(root, &at, &[b"rev-parse", b"topic^"], b""));
    let messages = read(root, &at, &base, &at_limit).expect("exactly 256 commits are allowed");
    assert_eq!(messages.len(), skein_lib::usize_of(MESSAGE_RANGE_COMMITS));
    for message in &messages {
        assert_eq!(message.as_ref(), b"x\n");
    }
    let over = id(&local(root, &at, &[b"rev-parse", b"topic"], b""));
    assert_eq!(read(root, &at, &base, &over), None);
}
