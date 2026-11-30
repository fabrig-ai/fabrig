//! The documents argv story shared by the box and typed transports (temper/docs/design/testing/fakes.md, 3).
use skein_lib::Token;
use temper_fake_git::{Answer, id::id};
use temper_worker_domain_checkout::{
    documents::{File, Operation, Place},
    git::{self, Commit, Done, Kind},
};
use temper_worker_protocol_git::{
    documents::Step,
    invocation::{self, Command},
    sequence::{self, Next},
};

pub const REFERENCE: &[u8] = b"refs/temper/temper/1/d1";
pub const FILE: &[u8] = b"copy-plan.md";
pub const FIRST: &[u8] = b"# Copy note\n";
pub const SECOND: &[u8] = b"# Copy revised\0\r\n";
pub const TITLE: &[u8] = b"Documents of task 1, saved by run 1 as it delivered";
const BLOB: &[u8] = b"88816c2ea0f53b17a47afbd7e1d6cd8684d7a8dc";
pub const STORE: Token = Token::new(2);
const COLD_STORE: Token = Token::new(3);
pub const WORKSPACE: Token = Token::new(9);

pub fn op(store: Token, operation: Operation) -> git::Op {
    git::Op::Documents {
        at: Place { workspace: WORKSPACE, store, name: b"documents".as_slice().into(), git: None },
        operation: Box::new(operation),
    }
}

pub fn kind(step: &Step) -> Option<Kind> {
    match step {
        Step::Commit { .. } => Some(Kind::Commit),
        Step::Fetch { .. } => Some(Kind::Fetch),
        Step::Push { .. } => Some(Kind::Push),
        Step::Hash { .. } | Step::Tree { .. } | Step::Ancestor { .. } | Step::List { .. } | Step::Blobs { .. } => None,
    }
}

pub fn story(remote: &[u8], first: u64, mut run: impl FnMut(&git::Op, &Command, Option<Kind>, &[u8]) -> Answer) {
    clone(remote, STORE, &mut run);
    let root = save(&mut run, None, FIRST);
    assert_eq!(invocation::hex(root).as_ref(), id(first));
    push(remote, &mut run, root, None, true);
    prepare(remote, &mut run, STORE, root, root, Some(FIRST));

    let child = save(&mut run, Some(root), SECOND);
    assert_eq!(invocation::hex(child).as_ref(), id(first + 1), "the store write happened once");
    push(remote, &mut run, child, None, false);
    push(remote, &mut run, child, Some(root), true);
    push(remote, &mut run, root, Some(root), false);

    // This bare clone holds only main: fetching the full ref must bring both document commits.
    clone(remote, COLD_STORE, &mut run);
    prepare(remote, &mut run, COLD_STORE, root, child, Some(FIRST));
    let main = invocation::object(&id(1)).expect("fixture's main");
    prepare(remote, &mut run, COLD_STORE, main, child, None);
}

fn clone(remote: &[u8], store: Token, run: &mut impl FnMut(&git::Op, &Command, Option<Kind>, &[u8]) -> Answer) {
    let op = git::Op::Store { store, aside: None, remote: remote.into(), identity: 1, account: None, git: None };
    let answer = run(
        &op,
        &Command::Store { directory: format!("stores/{}", store.raw()).into_bytes().into(), remote: remote.into() },
        Some(Kind::Store),
        b"",
    );
    assert_eq!(answer, Answer { exit: 0, stdout: Vec::new(), stderr: Vec::new() });
}

fn save(
    run: &mut impl FnMut(&git::Op, &Command, Option<Kind>, &[u8]) -> Answer,
    parent: Option<Commit>,
    bytes: &[u8],
) -> Commit {
    let op = op(
        STORE,
        Operation::Commit {
            parent,
            files: Box::new([File { name: FILE.into(), bytes: bytes.into() }]),
            title: TITLE.into(),
            identity: 1,
        },
    );
    let Next::Run(hash @ Command::Documents(Step::Hash { .. })) = sequence::first(&op) else { panic!("hash the file") };
    let out = perform(run, &op, &hash, bytes);
    let blob = out.stdout.strip_suffix(b"\n").expect("one blob id line");
    assert_eq!(blob.len(), 40);
    if parent.is_none() {
        assert_eq!(blob, BLOB, "SHA-1 of the first blob");
    }
    let Next::Run(tree @ Command::Documents(Step::Tree { .. })) = next(&op, &hash, &out) else {
        panic!("make the tree")
    };
    let Command::Documents(Step::Tree { input }) = &tree else { unreachable!() };
    assert_eq!(&**input, [b"100644 blob ", blob, b"\t", FILE, b"\0"].concat());
    let out = perform(run, &op, &tree, input);
    let Next::Run(commit @ Command::Documents(Step::Commit { parent: given, .. })) = next(&op, &tree, &out) else {
        panic!("commit the tree")
    };
    assert_eq!(given, parent);
    let out = perform(run, &op, &commit, &[TITLE, b"\n"].concat());
    let Next::End(Done::Committed { commit }) = next(&op, &commit, &out) else { panic!("stored commit id") };
    commit
}

fn push(
    remote: &[u8],
    run: &mut impl FnMut(&git::Op, &Command, Option<Kind>, &[u8]) -> Answer,
    commit: Commit,
    expected: Option<Commit>,
    succeeds: bool,
) {
    let op = op(
        STORE,
        Operation::Push {
            reference: REFERENCE.into(),
            remote: remote.into(),
            commit,
            expected,
            identity: 1,
            account: None,
        },
    );
    let Next::Run(command) = sequence::first(&op) else { panic!("push command") };
    let Some(step) = documents(&command) else { panic!("documents push") };
    let out = run(&op, &command, kind(step), b"");
    let (flag, summary) = match (succeeds, expected) {
        (true, None) => ('*', "[new reference]".to_owned()),
        (true, Some(old)) => {
            (' ', format!("{}..{}", text(&invocation::hex(old)[..7]), text(&invocation::hex(commit)[..7])))
        }
        (false, _) => ('!', "[rejected] (stale info)".to_owned()),
    };
    assert_eq!(out.exit, u8::from(!succeeds), "{}", text(&out.stderr));
    assert_eq!(
        out.stdout,
        format!(
            "To {}\n{flag}\t{}:{}\t{summary}\nDone\n",
            text(remote),
            text(&invocation::hex(commit)),
            text(REFERENCE)
        )
        .as_bytes()
    );
    assert_eq!(
        out.stderr,
        if succeeds {
            Vec::new()
        } else {
            format!("error: failed to push some refs to '{}'\n", text(remote)).into_bytes()
        }
    );
    assert_eq!(next(&op, &command, &out), Next::End(if succeeds { Done::Succeeded } else { Done::Rejected }));
}

fn prepare(
    remote: &[u8],
    run: &mut impl FnMut(&git::Op, &Command, Option<Kind>, &[u8]) -> Answer,
    store: Token,
    start: Commit,
    tip: Commit,
    bytes: Option<&[u8]>,
) {
    let op = op(
        store,
        Operation::Prepare { start, remote: remote.into(), reference: REFERENCE.into(), identity: 1, account: None },
    );
    let Next::Run(fetch) = sequence::first(&op) else { panic!("fetch command") };
    let out = perform(run, &op, &fetch, b"");
    assert_eq!(temper_worker_protocol_git::output::fetched(&out.stdout, b"refs/temper/9/documents"), Some(tip));
    let mut step = next(&op, &fetch, &out);
    if start != tip {
        let Next::Run(ancestor @ Command::Documents(Step::Ancestor { .. })) = step else {
            panic!("check the older commit")
        };
        let out = run(&op, &ancestor, None, b"");
        assert_eq!(out.exit, u8::from(bytes.is_none()), "{}", text(&out.stderr));
        assert!(out.stdout.is_empty() && out.stderr.is_empty());
        step = next(&op, &ancestor, &out);
    }
    let Some(bytes) = bytes else {
        assert!(matches!(
            step,
            Next::End(Done::FailedWithOutput { fault: git::Fault::Missing { missing: git::Missing::Commit }, .. })
        ));
        return;
    };
    let Next::Run(list @ Command::Documents(Step::List { .. })) = step else { panic!("list the saved tree") };
    let out = perform(run, &op, &list, b"");
    assert_eq!(out.stdout, [b"100644 blob ", BLOB, b"      12\t", FILE, b"\0"].concat());
    let Next::Run(blobs @ Command::Documents(Step::Blobs { .. })) = next(&op, &list, &out) else {
        panic!("read the listed blob")
    };
    let out = perform(run, &op, &blobs, &[BLOB, b"\n"].concat());
    assert_eq!(out.stdout, [BLOB, b" blob 12\n", bytes, b"\n"].concat());
    assert_eq!(
        next(&op, &blobs, &out),
        Next::WriteDocuments { files: Box::new([File { name: FILE.into(), bytes: bytes.into() }]) }
    );
}

fn documents(command: &Command) -> Option<&Step> {
    if let Command::Documents(step) = command { Some(step) } else { None }
}

fn perform(
    run: &mut impl FnMut(&git::Op, &Command, Option<Kind>, &[u8]) -> Answer,
    op: &git::Op,
    command: &Command,
    input: &[u8],
) -> Answer {
    let out = run(op, command, kind(documents(command).expect("a documents command")), input);
    assert_eq!(out.exit, 0, "{command:?}: {}", text(&out.stderr));
    assert_eq!(out.stderr, [] as [u8; 0]);
    out
}

fn next(op: &git::Op, command: &Command, out: &Answer) -> Next {
    sequence::after(
        op,
        command,
        out.exit,
        &out.stdout,
        &out.stderr,
        0,
        &temper_worker_protocol_git_world::fixtures::checkout(),
    )
}

pub fn check_commits(domain: &skein_fake_forge_domain::Domain, first: u64) {
    for (index, content) in [(first, FIRST), (first + 1, SECOND)] {
        let object = domain.object(index).expect("stored documents commit");
        assert_eq!(object.parent, (index != first).then_some(first));
        assert_eq!(object.merge_parent, None);
        assert_eq!(&*object.message, [TITLE, b"\n"].concat());
        assert_eq!(object.tree.len(), 1);
        assert_eq!(object.tree.get(FILE).map(AsRef::as_ref), Some(content));
    }
    assert!(domain.object(first + 2).is_none(), "no replay repeated a write");
}

fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).expect("fixture output")
}
