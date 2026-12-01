//! The pre-merge operations and filling a projected head's tree, from spawn through terminal
//! (temper/docs/design/protocol/git-operations.md, 1.6 and 1.15; temper/docs/design/domain/worker/jobs.md, 2).
use super::fixtures::{self, Started};
use crate::{
    Request, contents, invocation,
    sequence::{self, Next},
};
use skein_io::{
    self as io,
    kernel::{Done, Fd, Op, OpenHow},
};
use skein_lib::{Writer, stream, usize_of};
use temper_worker_domain_checkout::git;

const HEAD: &[u8] = b"1111111111111111111111111111111111111111";
const THEIRS: &[u8] = b"2222222222222222222222222222222222222222";
const BASE: &[u8] = b"3333333333333333333333333333333333333333";
const HEAD_TREE: &[u8] = b"4444444444444444444444444444444444444444";
const THEIR_TREE: &[u8] = b"5555555555555555555555555555555555555555";
const BASE_TREE: &[u8] = b"6666666666666666666666666666666666666666";
const TEMP_BASE: &[u8] = b"7777777777777777777777777777777777777777";
const TEMP_HEAD: &[u8] = b"8888888888888888888888888888888888888888";
const TEMP_THEIRS: &[u8] = b"9999999999999999999999999999999999999999";
const PROJECTED: &[u8] = b"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const GOAL_BLOB: &[u8] = b"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn id(bytes: &[u8]) -> git::Commit {
    invocation::object(bytes).expect("fixture id")
}

fn line(bytes: &[u8]) -> Box<[u8]> {
    invocation::joined(&[bytes, b"\n"])
}

fn start(op: git::Op) -> Started {
    assert!(op.is_remote());
    let mut started = Started::new();
    started.down(Request::Io {
        owner: fixtures::OWNER,
        op,
        deadline: fixtures::DEADLINE,
        identity: Some(fixtures::identity()),
    });
    started
}

fn merge() -> Started {
    start(git::Op::Merge {
        at: fixtures::at(),
        theirs: id(THEIRS),
        identity: 1,
        account: None,
        trees: Some(git::Trees { head: id(HEAD_TREE), theirs: id(THEIR_TREE), base: id(BASE_TREE) }),
    })
}

fn contents() -> Started {
    start(git::Op::Contents { at: fixtures::at(), theirs: id(THEIRS), identity: 1, account: None })
}

fn command(s: &Started, args: &[&[u8]], remote: bool) {
    let request = (&s.below.out.io).into_iter().next().expect("invocation");
    let io::Request::Spawn { spawn, .. } = request else { panic!("not a spawn: {request:?}") };
    let mut words = spawn.args.iter();
    for setting in invocation::SETTINGS {
        assert_eq!(words.next().expect("argument").as_ref(), b"-c");
        assert_eq!(words.next().expect("argument").as_ref(), setting);
    }
    if remote {
        assert_eq!(words.next().expect("argument").as_ref(), b"-c");
        assert_eq!(words.next().expect("argument").as_ref(), b"remote.origin.promisor=true");
    }
    for arg in [b"--git-dir=gitdirs/7/app".as_slice(), b"--work-tree=workspaces/7/app"] {
        assert_eq!(words.next().expect("argument").as_ref(), arg);
    }
    for arg in args {
        assert_eq!(words.next().expect("argument").as_ref(), *arg);
    }
    assert!(words.next().is_none());
    assert_eq!(has_env(spawn, b"GIT_CONFIG_KEY_0=http.extraHeader"), remote);
    assert_eq!(has_env(spawn, b"GIT_CONFIG_VALUE_0=Authorization: Basic dGVtcGVyLWJvdDp0b2stMQ=="), remote);
    let subcommand = *args.first().expect("subcommand");
    let import = [b"cat-file".as_slice(), b"pack-objects"].contains(&subcommand);
    assert_eq!(has_env(spawn, b"GIT_OBJECT_DIRECTORY=workspaces/7/app/.git/objects"), import);
    assert_eq!(has_env(spawn, b"GIT_ALTERNATE_OBJECT_DIRECTORIES=\"gitdirs/7/app/objects\""), import);
    assert_eq!(has_env(spawn, b"GIT_AUTHOR_NAME=Temper Bot"), subcommand == b"commit-tree");
}

fn has_env(spawn: &io::kernel::Spawn, value: &[u8]) -> bool {
    spawn.env.contains(&Box::from(value))
}

fn invoke(s: &mut Started, input: &[u8], stdout: &[u8], stderr: &[u8], code: u8) {
    let (child, pipes) = s.spawned();
    let [output, errors] = if input.is_empty() {
        *<&[skein_lib::Token; 2]>::try_from(pipes.as_ref()).expect("output pipes")
    } else {
        let [stdin, output, errors] =
            *<&[skein_lib::Token; 3]>::try_from(pipes.as_ref()).expect("stdin and output pipes");
        let room = usize::try_from(fixtures::settings().largest_room).expect("test room");
        for piece in input.chunks(room) {
            while s.below.out.io.pop().is_some() {}
            s.component.up(s.now, io::Event::Stream { owner: stdin, up: stream::Up::Room }, &mut s.below.out);
            assert_eq!(
                s.below.out.io.pop(),
                Some(io::Request::Stream { stream: stdin, down: stream::Down::Send(piece.into()) })
            );
        }
        [output, errors]
    };
    s.stdout(output, stdout);
    s.stdout(errors, stderr);
    s.end(output);
    s.end(errors);
    s.exited(child, code);
    s.closed(child, &pipes);
}

fn tree_types(s: &mut Started, stdout: &[u8]) -> Box<[u8]> {
    command(s, &[b"rev-parse", b"--verify", b"HEAD"], false);
    invoke(s, b"", &line(HEAD), b"", 0);
    command(s, &[b"cat-file", b"--batch-check=%(objecttype)"], false);
    let tree_input = invocation::joined(&[&line(BASE_TREE), &line(HEAD_TREE), &line(THEIR_TREE)]);
    invoke(s, &tree_input, stdout, b"", 0);
    tree_input
}

#[test]
fn supplied_trees_restore_real_parents_before_reporting_the_merge() {
    for conflict in [false, true] {
        let mut s = merge();
        let tree_input = tree_types(&mut s, b"tree\ntree\ntree\n");
        command(
            &s,
            &[
                b"pack-objects",
                b"--quiet",
                b"--revs",
                b"--local",
                b"--no-reuse-object",
                b"--",
                b"gitdirs/7/app/objects/pack/pack",
            ],
            false,
        );
        invoke(&mut s, &tree_input, &line(TEMP_BASE), b"", 0);
        command(
            &s,
            &[b"rev-list", b"--objects", b"--quiet", b"--missing=error", BASE_TREE, HEAD_TREE, THEIR_TREE, b"--"],
            false,
        );
        invoke(&mut s, b"", b"", b"", 0);
        for (tree, parent, title, written) in [
            (BASE_TREE, None, b"temper merge base tree".as_slice(), TEMP_BASE),
            (HEAD_TREE, Some(TEMP_BASE), b"temper merge head tree", TEMP_HEAD),
            (THEIR_TREE, Some(TEMP_BASE), b"temper merge theirs tree", TEMP_THEIRS),
        ] {
            if let Some(parent) = parent {
                command(&s, &[b"commit-tree", tree, b"-p", parent, b"-m", title], false);
            } else {
                command(&s, &[b"commit-tree", tree, b"-m", title], false);
            }
            invoke(&mut s, b"", &line(written), b"", 0);
        }
        command(&s, &[b"checkout", b"--force", b"--detach", TEMP_HEAD], true);
        invoke(&mut s, b"", b"", b"", 0);
        command(&s, &[b"merge", b"--no-commit", b"--no-ff", b"--", TEMP_THEIRS], true);
        invoke(&mut s, b"", b"", b"", u8::from(conflict));
        command(&s, &[b"update-ref", b"--stdin"], false);
        let restore =
            invocation::joined(&[b"option no-deref\nupdate HEAD ", HEAD, b"\nupdate ORIG_HEAD ", HEAD, b"\n"]);
        invoke(&mut s, &restore, b"", b"", 0);
        let fd = Fd::new(32);
        let Op::Open { path, how: OpenHow::WriteNoFollow, .. } = s.file_operation() else { panic!("open merge head") };
        assert_eq!(path.as_ref(), b"gitdirs/7/app/MERGE_HEAD");
        s.complete(Ok(Done::Fd(fd)));
        assert_eq!(s.file_operation(), Op::Write { fd, bytes: line(THEIRS), from: 0, at: 0 });
        s.complete_ok();
        assert_eq!(s.file_operation(), Op::Truncate { fd, length: 41 });
        s.complete(Ok(Done::Nothing));
        assert_eq!(s.file_operation(), Op::Close { fd });
        s.complete_ok();
        let done = if conflict {
            let range = invocation::joined(&[b"HEAD...", THEIRS]);
            command(&s, &[b"log", b"--no-merges", b"-M", b"--diff-filter=R", b"--format=%H", &range, b"--"], true);
            invoke(&mut s, b"", b"", b"", 0);
            command(&s, &[b"diff-files", b"--name-only", b"-z", b"--diff-filter=U"], false);
            invoke(&mut s, b"", b"b.md\0", b"", 0);
            git::Done::Conflicted { files: Box::new([b"b.md".as_slice().into()]), cut: false }
        } else {
            git::Done::Merged
        };
        super::view::empty(&mut s);
        assert_eq!(s.done(), Some((fixtures::OWNER, done)));
        s.shutdown();
    }
}

#[test]
fn missing_or_non_tree_objects_refuse_a_supplied_tree_merge() {
    for bad in [b"blob\ntree\ntree\n".as_slice(), b"4444444444444444444444444444444444444444 missing\ntree\ntree\n"] {
        let mut s = merge();
        drop(tree_types(&mut s, bad));
        failed(&mut s, git::Fault::Broken, b"cat-file", b"");
    }
}

fn failed(s: &mut Started, fault: git::Fault, command: &[u8], stderr: &[u8]) {
    let (owner, git::Done::FailedWithOutput { fault: actual, diagnostic }) = s.done().expect("failed terminal") else {
        panic!("failure with output");
    };
    assert_eq!(owner, fixtures::OWNER);
    assert_eq!(actual, fault);
    assert_eq!(diagnostic.command(), Some(command));
    assert_eq!(diagnostic.output(), stderr);
    assert!(s.below.out.io.is_empty() && s.below.out.kernel.is_empty());
    s.shutdown();
}

#[test]
fn contents_walks_all_merge_bases_and_only_fetches_missing_ids() {
    let mut s = contents();
    command(&s, &[b"merge-base", b"--all", b"HEAD", THEIRS], false);
    invoke(&mut s, b"", &invocation::joined(&[&line(BASE), &line(HEAD)]), b"", 0);
    command(
        &s,
        &[
            b"rev-list",
            b"--objects",
            b"--no-object-names",
            b"--missing=print",
            &invocation::joined(&[THEIRS, b"^{tree}"]),
            &invocation::joined(&[BASE, b"^{tree}"]),
            &invocation::joined(&[HEAD, b"^{tree}"]),
            b"--",
        ],
        false,
    );
    let object = line(HEAD_TREE);
    let mut present = Writer::new(object.len().checked_mul(20).expect("fixture listing"));
    for _ in 0_u8..20 {
        present.put(&object).expect("measured fixture listing");
    }
    let present = present.finish();
    let listing = invocation::joined(&[&present, b"?", &line(THEIR_TREE), b"?", &line(BASE_TREE)]);
    assert!(listing.len() > usize::try_from(fixtures::limits().stdout_bytes).expect("test cap"));
    invoke(&mut s, b"", &listing, b"", 0);
    fetch_contents(&s);
    let stderr = b"fatal: Authentication failed for 'remote'\n";
    invoke(&mut s, &invocation::joined(&[&line(THEIR_TREE), &line(BASE_TREE)]), b"", stderr, 128);
    failed(&mut s, git::Fault::Refused, b"fetch", stderr);
}

fn fetch_contents(s: &Started) {
    command(
        s,
        &[
            b"-c",
            b"fetch.negotiationAlgorithm=noop",
            b"fetch",
            b"origin",
            b"--filter=blob:none",
            b"--stdin",
            b"--no-tags",
            b"--no-write-fetch-head",
            b"--no-recurse-submodules",
        ],
        true,
    );
}

#[test]
fn a_projected_head_fetches_missing_blobs_before_reporting_its_commit() {
    let mut s = start(git::Op::ProjectHead {
        at: fixtures::at(),
        tip: id(HEAD),
        source: id(HEAD),
        base: id(BASE),
        title: b"Prepare landing".as_slice().into(),
        identity: 1,
        account: None,
    });
    let entry = invocation::joined(&[b"100644 blob ", GOAL_BLOB, b"\t.goal\0"]);
    invoke(&mut s, b"", &entry, b"", 0);
    invoke(&mut s, b"", b"", b"", 0);
    invoke(&mut s, &entry, &line(TEMP_HEAD), b"", 0);
    invoke(&mut s, b"", &line(HEAD_TREE), b"", 0);
    invoke(&mut s, b"Prepare landing\n", &line(PROJECTED), b"", 0);
    command(
        &s,
        &[
            b"rev-list",
            b"--objects",
            b"--no-object-names",
            b"--missing=print",
            &invocation::joined(&[PROJECTED, b"^{tree}"]),
            b"--",
        ],
        false,
    );
    invoke(&mut s, b"", &invocation::joined(&[b"?", &line(GOAL_BLOB)]), b"", 0);
    fetch_contents(&s);
    invoke(&mut s, &line(GOAL_BLOB), b"", b"", 0);
    assert_eq!(s.done(), Some((fixtures::OWNER, git::Done::Committed { commit: id(PROJECTED) })));
    s.shutdown();
}

#[test]
fn contents_without_a_base_or_missing_blobs_needs_no_fetch_or_view() {
    let mut s = contents();
    command(&s, &[b"merge-base", b"--all", b"HEAD", THEIRS], false);
    invoke(&mut s, b"", b"", b"", 1);
    command(
        &s,
        &[
            b"rev-list",
            b"--objects",
            b"--no-object-names",
            b"--missing=print",
            &invocation::joined(&[THEIRS, b"^{tree}"]),
            b"--",
        ],
        false,
    );
    invoke(&mut s, b"", &line(THEIR_TREE), b"", 0);
    assert_eq!(s.done(), Some((fixtures::OWNER, git::Done::Succeeded)));
    assert!(s.below.out.io.is_empty() && s.below.out.kernel.is_empty());
    s.shutdown();
}

#[test]
fn contents_fetches_one_page_of_missing_ids_at_a_time() {
    use contents::Step;
    use invocation::Command;
    let roots = contents::Roots::Merge(Box::new([id(THEIRS)]));
    let mut listing = contents::Listing::new(None);
    let mut expected = Writer::new(usize_of(contents::BATCH).checked_mul(41).expect("fixture page"));
    for n in 0..contents::BATCH {
        let mut raw = [0; 32];
        for (target, byte) in raw.iter_mut().zip(n.to_be_bytes()) {
            *target = byte;
        }
        let oid = line(&invocation::hex(git::Commit::new(raw)));
        listing.feed(b"?");
        listing.feed(&oid);
        expected.put(&oid).expect("measured fixture page");
    }
    let expected = expected.finish();
    // At the bound it needs no further pass. One more missing id needs another.
    let Next::Run(Command::Contents(Step::Fetch { input, again, .. })) = listing.finish(&roots, b"", 0) else {
        panic!("the full page fetches");
    };
    assert!(again.is_none(), "exactly one page needs no further listing");
    assert!(input == expected, "all the ids in the page reach fetch");
    listing.feed(&invocation::joined(&[b"?", &line(THEIR_TREE)]));
    let first = id(b"0000000000000000000000000000000000000000");
    let Next::Run(Command::Contents(fetch)) = listing.finish(&roots, b"", 0) else {
        panic!("fetch the first page");
    };
    assert!(
        fetch == Step::Fetch { input: expected, roots: roots.clone(), again: Some(first) },
        "one extra id calls for a second listing"
    );
    assert_eq!(
        contents::after(&fetch, 0, b"", b"", 0),
        Next::Run(Command::Contents(Step::Missing { roots: roots.clone(), previous: Some(first) }))
    );
    let mut listing = contents::Listing::new(Some(first));
    listing.feed(&invocation::joined(&[b"?", &line(THEIR_TREE)]));
    let fetch = Step::Fetch { input: line(THEIR_TREE), roots: roots.clone(), again: None };
    assert_eq!(listing.finish(&roots, b"", 0), Next::Run(Command::Contents(fetch.clone())));
    assert_eq!(contents::after(&fetch, 0, b"", b"", 0), Next::End(git::Done::Succeeded));
    listing.feed(b"?incomplete");
    assert_eq!(listing.finish(&roots, b"", 0), sequence::failed(git::Fault::Broken, b"", 0));
}
