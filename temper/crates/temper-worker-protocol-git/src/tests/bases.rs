//! Scripted invocations for temper/docs/design/protocol/git-bases.md, sections 1–4.
use super::fixtures;
use crate::{
    Settings, contents,
    invocation::{self, BaseCommand, Command, Format},
    operation::Operation,
    sequence::{self, Next},
    store_lock::Access,
};
use skein_io::{self as io, kernel};
use skein_lib::{Queue, Token, stream};
use temper_worker_domain_checkout::{bases, git};

const BASE: Token = Token::new(9);
const HEAD: git::Commit = fixtures::COMMIT;
const HEX: &[u8] = b"abababababababababababababababababababab";
const ZERO: &[u8] = b"0000000000000000000000000000000000000000";
const STORE: &[u8] = b"--git-dir=stores/9";
const GIT: &[u8] = b"--git-dir=warming/9/git";
const TREE: &[u8] = b"--work-tree=warming/9/tree";
const PROGRAM: &[u8] = b"/bin/item-git";
const CP: &[u8] = b"/bin/cp";
const AUTH: &[u8] = b"GIT_CONFIG_VALUE_0=Authorization: Basic dGVtcGVyLWJvdDp0b2stMQ==";

fn at(operation: bases::Operation) -> git::Op {
    git::Op::Base { at: bases::Place { base: BASE, git: Some(PROGRAM.into()) }, operation: Box::new(operation) }
}

fn look() -> git::Op {
    at(bases::Operation::Look { remote: fixtures::REMOTE.into(), head: HEAD, identity: 1, account: None })
}

fn next(op: &git::Op, command: &Command, code: u8, stdout: &[u8]) -> Next {
    sequence::after(op, command, code, stdout, b"", 0, &fixtures::checkout())
}

fn run(next: Next) -> Command {
    let Next::Run(command) = next else { panic!("expected a command, got {next:?}") };
    command
}

fn args(op: &git::Op, command: &Command, trailing: &[&[u8]]) {
    let actual = invocation::arguments_for(op, command);
    let mut args = actual.iter();
    for setting in invocation::SETTINGS {
        assert_eq!(args.next().expect("setting flag").as_ref(), b"-c");
        assert_eq!(args.next().expect("setting value").as_ref(), setting);
    }
    assert_args(args.as_slice(), trailing);
}

fn assert_args(actual: &[Box<[u8]>], expected: &[&[u8]]) {
    assert_eq!(actual.len(), expected.len(), "{actual:?}");
    for (arg, word) in actual.iter().zip(expected) {
        assert_eq!(arg.as_ref(), *word);
    }
}

#[test]
fn base_look_fetches_one_head_then_reads_one_hook_entry_with_a_shared_lock() {
    let op = look();
    let fetch = run(sequence::first(&op));
    let spec = invocation::joined(&[b"+", HEX, b":refs/temper/bases/9"]);
    args(
        &op,
        &fetch,
        &[
            STORE,
            b"fetch",
            b"--porcelain",
            b"--verbose",
            b"--filter=blob:none",
            b"--no-tags",
            b"--no-write-fetch-head",
            b"--no-recurse-submodules",
            b"--",
            fixtures::REMOTE,
            &spec,
        ],
    );
    let ok = invocation::joined(&[b"* ", ZERO, b" ", HEX, b" refs/temper/bases/9\n"]);
    let hook = run(next(&op, &fetch, 0, &ok));
    args(&op, &hook, &[STORE, b"ls-tree", b"-z", HEX, b"--", b".temper/hooks/warm"]);
    let lock = Some(Access { store: BASE, shared: true });
    assert_eq!(Access::for_command(&op, &fetch), lock);
    assert_eq!(Access::for_command(&op, &hook), lock);
    for (mode, kind) in [(b"100755".as_slice(), b"blob".as_slice()), (b"120000", b"blob"), (b"040000", b"tree")] {
        let entry = invocation::joined(&[mode, b" ", kind, b" ", HEX, b"\t.temper/hooks/warm\0"]);
        assert_eq!(next(&op, &hook, 0, &entry), Next::End(git::Done::Base(bases::Done::Looked { hook: true })));
    }
    assert_eq!(next(&op, &hook, 0, b""), Next::End(git::Done::Base(bases::Done::Looked { hook: false })));
}

#[test]
fn base_look_refuses_a_mismatched_ref_or_head_and_malformed_hook_output() {
    let op = look();
    let fetch = run(sequence::first(&op));
    let broken = sequence::failed(git::Fault::Broken, b"", 0);
    for (head, reference) in [(HEX, b"refs/temper/bases/10".as_slice()), (ZERO, b"refs/temper/bases/9")] {
        let porcelain = invocation::joined(&[b"* ", ZERO, b" ", head, b" ", reference, b"\n"]);
        assert_eq!(next(&op, &fetch, 0, &porcelain), broken);
    }
    let hook = Command::Base(BaseCommand::Hook { head: HEAD });
    let other = invocation::joined(&[b"100755 blob ", HEX, b"\t.temper/hooks/other\0"]);
    let duplicate = invocation::joined(&[b"100755 blob ", HEX, b"\t.temper/hooks/warm\0", &other]);
    for stdout in [other.as_ref(), &duplicate, b"100755 blob no-id\t.temper/hooks/warm\0", b".temper/hooks/warm\0"] {
        assert_eq!(next(&op, &hook, 0, stdout), broken, "{stdout:?}");
    }
    let missing = b"fatal: remote error: upload-pack: not our ref abc\n";
    assert_eq!(
        sequence::after(&op, &fetch, 128, b"", missing, 0, &fixtures::checkout()),
        sequence::failed(git::Fault::Missing { missing: git::Missing::Commit }, missing, 0)
    );
    assert_eq!(
        sequence::after(&op, &hook, 128, b"", missing, 0, &fixtures::checkout()),
        sequence::failed(git::Fault::Broken, missing, 0)
    );
}

#[test]
fn base_make_uses_the_stores_format_and_builds_the_view() {
    let op = at(bases::Operation::Make { remote: fixtures::REMOTE.into() });
    assert_eq!(sequence::first(&op), Next::BaseMake);
    args(&op, &Command::Format, &[STORE, b"rev-parse", b"--show-object-format"]);
    for (stdout, format, setting) in [
        (b"sha1\n".as_slice(), Format::Sha1, b"--object-format=sha1".as_slice()),
        (b"sha256\n", Format::Sha256, b"--object-format=sha256"),
    ] {
        let init = run(next(&op, &Command::Format, 0, stdout));
        args(&op, &init, &[b"init", b"--quiet", b"--bare", setting, b"--", b"warming/9/git"]);
        assert_eq!(next(&op, &init, 0, b""), Next::BaseAlternates { format });
        let remote = Command::Remote { remote: fixtures::REMOTE.into(), format };
        args(&op, &remote, &[GIT, b"remote", b"add", b"origin", b"--", fixtures::REMOTE]);
        assert_eq!(
            next(&op, &remote, 0, b""),
            Next::RemakeView { done: Box::new(git::Done::Succeeded), format: Some(format) }
        );
    }
    assert_eq!(next(&op, &Command::Format, 0, b"other\n"), sequence::failed(git::Fault::Broken, b"", 0));
    assert_eq!(sequence::view_tree(&op).as_ref(), b"warming/9/tree");
}

#[test]
fn base_checkout_reduces_the_stat_check_once_and_preserves_ignored_files() {
    let op = at(bases::Operation::CheckOut { head: HEAD, identity: 1, account: None });
    let point = run(sequence::first(&op));
    args(&op, &point, &[GIT, TREE, b"update-ref", b"refs/temper/fetched", HEX]);
    let checkout = run(next(&op, &point, 0, b""));
    args(
        &op,
        &checkout,
        &[
            b"-c",
            b"core.checkStat=minimal",
            b"-c",
            b"core.trustctime=false",
            b"-c",
            b"remote.origin.promisor=true",
            GIT,
            TREE,
            b"checkout",
            b"--force",
            b"--detach",
            HEX,
        ],
    );
    let clean = run(next(&op, &checkout, 0, b""));
    args(&op, &clean, &[GIT, TREE, b"clean", b"-ffdq"]);
    assert_eq!(next(&op, &clean, 0, b""), Next::End(git::Done::Succeeded));
    let forbidden = b"fatal: Authentication failed for 'remote'\n";
    for (command, fault) in
        [(&point, git::Fault::Broken), (&checkout, git::Fault::Refused), (&clean, git::Fault::Broken)]
    {
        assert_eq!(
            sequence::after(&op, command, 128, b"", forbidden, 0, &fixtures::checkout()),
            sequence::failed(fault, forbidden, 0)
        );
    }
    assert_eq!(
        sequence::ending(&op, git::Done::Succeeded),
        Next::View { done: Box::new(git::Done::Succeeded), retry: false }
    );
}

#[test]
fn base_checks_use_full_stat_and_keep_the_bounded_changed_paths() {
    let op = at(bases::Operation::Check { head: HEAD });
    let refresh = run(sequence::first(&op));
    args(&op, &refresh, &[GIT, TREE, b"update-index", b"-q", b"--refresh"]);
    let diff = run(next(&op, &refresh, 1, b"tracked.txt: needs update\n"));
    args(&op, &diff, &[GIT, TREE, b"diff-index", b"-z", b"--name-only", b"--no-renames", HEX, b"--"]);
    let limits = fixtures::checkout();
    let clean = git::Done::Base(bases::Done::Checked { files: Box::new([]), cut: false });
    assert_eq!(next(&op, &diff, 0, b""), Next::End(clean));
    let listing = b"one\0two\0three\0four\0five\0";
    let checked = git::Done::Base(bases::Done::Checked {
        files: Box::new([
            b"one".as_slice().into(),
            b"two".as_slice().into(),
            b"three".as_slice().into(),
            b"four".as_slice().into(),
        ]),
        cut: true,
    });
    assert_eq!(next(&op, &diff, 0, listing), Next::End(checked.clone()));
    assert_eq!(sequence::ending(&op, checked.clone()), Next::View { done: Box::new(checked), retry: false });
    let too_long = invocation::joined(&[&[b'a'; 65], b"\0"]);
    for stdout in [b"\0".as_slice(), b"unfinished", too_long.as_ref()] {
        assert_eq!(next(&op, &diff, 0, stdout), sequence::failed(git::Fault::Broken, b"", 0));
    }
    assert_eq!(
        crate::base::checked(b"kept\0part", true, &limits),
        Some(git::Done::Base(bases::Done::Checked { files: Box::new([b"kept".as_slice().into()]), cut: true }))
    );
}

#[test]
fn base_pack_carries_exclusive_store_access_until_it_counts_its_own_git_dir() {
    let op = at(bases::Operation::Pack { store: true });
    let store_count = run(sequence::first(&op));
    args(&op, &store_count, &[STORE, b"count-objects", b"-v"]);
    let store_pack = run(next(&op, &store_count, 0, b"packs: 51\n"));
    let store = Some(Access { store: BASE, shared: false });
    assert_eq!(Access::for_command(&op, &store_count), store);
    assert_eq!(Access::for_command(&op, &store_pack), store);
    let base_count = run(next(&op, &store_pack, 0, b""));
    args(&op, &base_count, &[GIT, b"count-objects", b"-v"]);
    assert_eq!(Access::for_command(&op, &base_count), None);
    assert_eq!(next(&op, &base_count, 0, b"packs: 50\n"), Next::End(git::Done::Succeeded));
    let repack = run(next(&op, &base_count, 0, b"packs: 51\n"));
    args(
        &op,
        &repack,
        &[
            b"-c",
            b"remote.origin.promisor=true",
            GIT,
            b"repack",
            b"-A",
            b"-d",
            b"-l",
            b"-q",
            b"--no-write-bitmap-index",
        ],
    );
    assert_eq!(next(&op, &repack, 0, b""), Next::End(git::Done::Succeeded));
    assert_eq!(sequence::first(&at(bases::Operation::Pack { store: false })), Next::Run(base_count));
}

fn spawn(operation: &mut Operation, command: Command, settings: &Settings) -> (kernel::Spawn, crate::Outputs) {
    let mut out = fixtures::Below::new().out;
    operation.spawn(fixtures::OWNER, command, settings, &fixtures::limits(), &mut out);
    let Some(io::Request::Spawn { spawn, .. }) = out.io.pop() else { panic!("expected spawn") };
    (spawn, out)
}

fn process(op: Option<git::Op>, command: &Command) -> Operation {
    Operation::new(
        fixtures::OWNER,
        fixtures::OWNER,
        fixtures::DEADLINE,
        op,
        Some(fixtures::identity()),
        command.clone(),
    )
}

#[test]
fn base_git_gives_only_forge_invocations_the_header_and_prefetches_the_heads_tree() {
    let look = look();
    let checkout = at(bases::Operation::CheckOut { head: HEAD, identity: 1, account: None });
    let contents_op = at(bases::Operation::Contents { head: HEAD, identity: 1, account: None });
    let list = run(sequence::first(&contents_op));
    let tree = invocation::joined(&[HEX, b"^{tree}"]);
    args(
        &contents_op,
        &list,
        &[GIT, TREE, b"rev-list", b"--objects", b"--no-object-names", b"--missing=print", &tree, b"--"],
    );
    let mut listing = contents::Listing::new(None);
    listing.feed(b"?");
    listing.feed(HEX);
    listing.feed(b"\n");
    let fetch = run(listing.finish(&contents::Roots::Base(HEAD), b"", 0));
    args(
        &contents_op,
        &fetch,
        &[
            b"-c",
            b"remote.origin.promisor=true",
            GIT,
            TREE,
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
    );
    for (op, command, sends_header, takes_input) in [
        (&look, run(sequence::first(&look)), true, false),
        (&look, Command::Base(BaseCommand::Hook { head: HEAD }), false, false),
        (&checkout, run(sequence::first(&checkout)), false, false),
        (&checkout, Command::Base(BaseCommand::CheckOut { head: HEAD }), true, false),
        (&checkout, Command::Copy(crate::copies::Command::Clean), false, false),
        (&contents_op, list, false, false),
        (&contents_op, fetch.clone(), true, true),
    ] {
        let mut operation = process(Some(op.clone()), &command);
        let (spawn, _) = spawn(&mut operation, command.clone(), &fixtures::settings());
        assert!(spawn.dir.is_empty());
        assert_eq!(spawn.program.as_ref(), PROGRAM);
        assert_eq!(spawn.env.contains(&Box::from(AUTH)), sends_header, "{command:?}");
        assert_eq!(spawn.pipes.len(), if takes_input { 3 } else { 2 });
        for arg in &spawn.args {
            assert!(skein_lib::bytes::find(arg, b"tok-1").is_none());
        }
    }
    let Command::Contents(contents::Step::Fetch { input, .. }) = &fetch else { panic!("a missing blob is fetched") };
    assert_eq!(input.as_ref(), invocation::joined(&[HEX, b"\n"]).as_ref());
    assert_eq!(next(&contents_op, &fetch, 0, b""), Next::End(git::Done::Succeeded));
}

#[test]
fn base_copies_use_cp_and_the_selected_reflink_flag_without_git_or_credentials() {
    for (by, flag) in
        [(bases::Copies::Clone, b"--reflink=always".as_slice()), (bases::Copies::Bytes, b"--reflink=never")]
    {
        let op = at(bases::Operation::Copy { by });
        assert_eq!(sequence::first(&op), Next::BaseCopy { by });
        assert_eq!(invocation::item_program(&op), None);
        let command = Command::Base(BaseCommand::Copy { base: BASE, by });
        let mut operation = process(Some(op.clone()), &command);
        let mut settings = fixtures::settings();
        assert_eq!(operation.program(&settings, &command), None);
        assert_eq!(invocation::no_program(&op, &command).as_ref(), b"no cp on this machine");
        settings.cp = Some(CP.into());
        let (spawn, _) = spawn(&mut operation, command, &settings);
        assert_eq!(spawn.program.as_ref(), CP);
        assert!(spawn.dir.is_empty());
        assert_args(&spawn.args, &[b"-a", flag, b"--", b"bases/9", b"warming/9"]);
        assert_eq!(spawn.env, invocation::environment(fixtures::HOME, None, None));
    }
}

fn report_probe(exit: kernel::Exit, tail: &[u8], deadline_fired: bool) -> Next {
    let mut settings = fixtures::settings();
    settings.cp = Some(CP.into());
    let command = Command::Base(BaseCommand::Probe);
    let mut operation = process(None, &command);
    let (spawn, out) = spawn(&mut operation, command, &settings);
    assert_eq!(spawn.program.as_ref(), CP);
    assert_args(&spawn.args, &[b"--reflink=always", b"--", b"warming/probe", b"warming/probe-clone"]);
    assert_eq!(spawn.env, invocation::environment(fixtures::HOME, None, None));
    settle_child(&mut operation, &settings, out, exit, tail, deadline_fired)
}

fn settle_child(
    operation: &mut Operation,
    settings: &Settings,
    mut out: crate::Outputs,
    exit: kernel::Exit,
    tail: &[u8],
    deadline_fired: bool,
) -> Next {
    let limits = fixtures::checkout();
    let child = Token::new(1);
    let stdout = Token::new(2);
    let stderr = Token::new(3);
    let spawned = io::Event::Spawned { owner: fixtures::OWNER, child, pipes: Box::new([stdout, stderr]) };
    assert_eq!(operation.up(spawned, settings, &limits, &mut out), None);
    if !tail.is_empty() {
        let output = io::Event::Stream { owner: stderr, up: stream::Up::Bytes(tail.into()) };
        assert_eq!(operation.up(output, settings, &limits, &mut out), None);
    }
    for owner in [stdout, stderr] {
        let end = io::Event::Stream { owner, up: stream::Up::End };
        assert_eq!(operation.up(end, settings, &limits, &mut out), None);
    }
    if deadline_fired {
        out.io = Queue::uncapped();
        operation.cancel(git::Fault::TimedOut, &limits, &mut out);
        let Some(io::Request::Signal { child: killed, signal, to, reason }) = out.io.pop() else {
            panic!("the deadline signals the child");
        };
        assert_eq!(
            (killed, signal, to, reason),
            (child, kernel::Signal::Kill, kernel::Target::Group, kernel::Reason::Deadline)
        );
    }
    assert_eq!(operation.up(io::Event::Exited { owner: fixtures::OWNER, exit }, settings, &limits, &mut out), None);
    operation.up(io::Event::Closed { owner: child }, settings, &limits, &mut out).expect("settled child")
}

#[test]
fn base_copy_does_not_retry_by_bytes_and_keeps_cps_stderr() {
    let settings = Settings { cp: Some(CP.into()), ..fixtures::settings() };
    let by = bases::Copies::Clone;
    let command = Command::Base(BaseCommand::Copy { base: BASE, by });
    let tail = b"cp: Operation not supported\n";
    for (exit, stderr, expected) in [
        (kernel::Exit::Code(0), b"".as_slice(), Next::End(git::Done::Succeeded)),
        (kernel::Exit::Code(1), tail.as_slice(), sequence::failed(git::Fault::Broken, tail, 0)),
        (kernel::Exit::Signal(9), tail.as_slice(), sequence::failed(git::Fault::Broken, tail, 0)),
    ] {
        let mut operation = process(Some(at(bases::Operation::Copy { by })), &command);
        let (_, out) = spawn(&mut operation, command.clone(), &settings);
        assert_eq!(settle_child(&mut operation, &settings, out, exit, stderr, false), expected);
        assert_eq!(operation.word, Some(b"cp".as_slice()));
    }
}

#[test]
fn probe_chooses_clone_on_exit_zero_and_reports_the_last_stderr_line_on_failure() {
    assert_eq!(
        report_probe(kernel::Exit::Code(0), b"", false),
        Next::Probed { copies: bases::Copies::Clone, why: None }
    );
    let expected =
        Next::Probed { copies: bases::Copies::Bytes, why: Some(b"cp: Operation not supported".as_slice().into()) };
    let tail = b"other diagnostic\ncp: Operation not supported\n";
    assert_eq!(report_probe(kernel::Exit::Code(1), tail, false), expected);
    assert_eq!(report_probe(kernel::Exit::Signal(9), tail, false), expected);
}

#[test]
fn probe_deadline_kills_the_group_and_beats_a_late_success() {
    assert_eq!(
        report_probe(kernel::Exit::Code(0), b"", true),
        Next::Probed { copies: bases::Copies::Bytes, why: Some(b"copy probe timed out".as_slice().into()) }
    );
}

#[test]
fn probe_spawn_failure_settles_without_a_child_or_git_operation() {
    let mut settings = fixtures::settings();
    settings.cp = Some(CP.into());
    let command = Command::Base(BaseCommand::Probe);
    let mut operation = process(None, &command);
    let (_, mut out) = spawn(&mut operation, command, &settings);
    let limits = fixtures::checkout();
    let failed = io::Event::Failed { owner: fixtures::OWNER, error: io::Error::Other };
    assert_eq!(operation.up(failed, &settings, &limits, &mut out), None);
    let closed = io::Event::Closed { owner: fixtures::OWNER };
    assert_eq!(
        operation.up(closed, &settings, &limits, &mut out),
        Some(Next::Probed { copies: bases::Copies::Bytes, why: Some(b"could not start cp".as_slice().into()) })
    );
}
