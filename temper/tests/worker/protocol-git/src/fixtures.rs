//! Named scenarios and deterministic fault choices shared by both test files.
use crate::{
    io::{Fault, Invocation, Node, Script},
    referee::Expected,
    world::{Scenario, Stop},
};
use skein_io::kernel;
use skein_lib::{Duration, Secret, Time, Token};
use std::collections::BTreeMap;
use temper_worker_domain_checkout::{self as checkout, git};
use temper_worker_protocol_git::{Identity, Limits, Settings};

pub const OWNER: Token = Token::new(91);
pub const DEADLINE: Time = Time::from_nanos(1000);
pub const SEED: u64 = 71;
pub const ONE: git::Commit =
    git::Commit::new([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
pub const TWO: git::Commit =
    git::Commit::new([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
const FIVE: git::Commit =
    git::Commit::new([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
pub const SIX: git::Commit =
    git::Commit::new([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
pub const SEVEN: git::Commit =
    git::Commit::new([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
#[must_use]
pub fn checkout() -> checkout::Limits {
    checkout::Limits {
        workspaces: 2,
        preparations: 2,
        repositories: 2,
        name_bytes: 64,
        message_bytes: 256,
        conflicts: 4,
        path_bytes: 64,
        remote_timeout: Duration::from_secs(30),
        reds_read_ms: 5_000,
        rerun_processes: 4,
        local_timeout: Duration::from_secs(5),
        facts: 8,
    }
}
#[must_use]
pub fn limits() -> Limits {
    Limits { operations: 2, stdout_bytes: 512, stderr_bytes: 512, read_bytes: 8, sweep_entries: 2, sweep_bytes: 255 }
}
#[must_use]
pub fn settings() -> Settings {
    Settings {
        git: Some(Box::from(&b"/bin/git"[..])),
        cp: None,
        home: Box::from(&b"/worker/home"[..]),
        root: kernel::Fd::new(3),
        prefix: (6_u64 << 60) + (1_u64 << 48),
        serial: 1000,
        largest_read: 64,
        largest_room: 8,
    }
}
#[must_use]
pub fn identity() -> Identity {
    Identity {
        token: Secret::new(Box::from(&b"secret-git!"[..])),
        login: Box::from(&b"temper"[..]),
        name: Box::from(&b"Temper Bot"[..]),
        email: Box::from(&b"bot@example.test"[..]),
    }
}
fn at() -> git::Place {
    git::Place { git: None, workspace: Token::new(7), repository: Box::from(&b"specimen"[..]) }
}
fn remote() -> Box<[u8]> {
    Box::from(&b"https://forge.example.test/fixture/specimen.git"[..])
}
#[must_use]
pub fn copy_script(script: &Script) -> Script {
    Script {
        invocations: script.invocations.clone(),
        exit_first: script.exit_first,
        read_stdin_to_end: script.read_stdin_to_end,
        file_failure: script.file_failure,
        view_failure: script.view_failure,
    }
}
fn scenario(op: git::Op, cases: &[&str], expected: Expected) -> Scenario {
    let mut files = BTreeMap::new();
    let at = match &op {
        git::Op::Clone { at, .. }
        | git::Op::Fetch { at, .. }
        | git::Op::Counts { at, .. }
        | git::Op::Point { at, .. }
        | git::Op::CheckOut { at, .. }
        | git::Op::Contents { at, .. }
        | git::Op::Merge { at, .. }
        | git::Op::Commit { at, .. }
        | git::Op::Reset { at, .. } => Some(at),
        _ => None,
    };
    if let Some(at) = at {
        files.insert(temper_worker_protocol_git::invocation::place(at).into_vec(), Node::Directory);
        files.insert([temper_worker_protocol_git::invocation::place(at).as_ref(), b"/.git"].concat(), Node::Directory);
    }
    let identity = !matches!(op, git::Op::Clone { .. });
    Scenario {
        op,
        script: Script {
            invocations: cases.iter().map(|case| Invocation::captured(case)).collect(),
            ..Script::default()
        },
        expected,
        stop: Stop::None,
        identity,
        files,
    }
}
#[must_use]
#[expect(clippy::too_many_lines, reason = "the operation cases include stores and both borrowing repository formats")]
pub fn operations() -> Vec<(&'static str, Scenario)> {
    vec![
        (
            "make",
            scenario(
                git::Op::Make { workspace: Token::new(7), stores: Box::new([]) },
                &[],
                Expected::done(git::Done::Succeeded),
            ),
        ),
        (
            "clone",
            scenario(
                git::Op::Clone { at: at(), remote: remote(), store: Token::new(9) },
                &["object-format", "init", "remote-add", "init"],
                Expected::done(git::Done::Succeeded),
            ),
        ),
        (
            "clone-sha256",
            scenario(
                git::Op::Clone { at: at(), remote: remote(), store: Token::new(9) },
                &["object-format-sha256", "init-sha256", "remote-add", "init-sha256"],
                Expected::done(git::Done::Succeeded),
            ),
        ),
        ("fetch", fetch()),
        ("counts-present", counts(true)),
        ("counts-absent", counts(false)),
        ("point", point()),
        (
            "store",
            scenario(
                git::Op::Store {
                    store: Token::new(9),
                    aside: None,
                    remote: remote(),
                    identity: 1,
                    account: None,
                    git: None,
                },
                &["clone"],
                Expected::done(git::Done::Succeeded),
            ),
        ),
        (
            "create",
            scenario(
                git::Op::Create {
                    at: at(),
                    remote: remote(),
                    branch: Box::from(&b"created"[..]),
                    commit: ONE,
                    identity: 1,
                    account: None,
                },
                &["create-new-branch"],
                Expected::done(git::Done::Succeeded),
            ),
        ),
        (
            "checkout",
            scenario(
                git::Op::CheckOut {
                    keep_ignored: false,
                    copied_index: false,
                    at: at(),
                    commit: ONE,
                    clean: true,
                    identity: 1,
                    account: None,
                },
                &["checkout-1", "checkout-2"],
                Expected::done(git::Done::Succeeded),
            ),
        ),
        (
            "saved checkout",
            scenario(
                git::Op::CheckOut {
                    keep_ignored: false,
                    copied_index: false,
                    at: at(),
                    commit: ONE,
                    clean: false,
                    identity: 1,
                    account: None,
                },
                &["checkout-1"],
                Expected::done(git::Done::Succeeded),
            ),
        ),
        (
            "merge",
            scenario(
                git::Op::Merge { at: at(), theirs: TWO, trees: None, identity: 1, account: None },
                &["merge-clean"],
                Expected::done(git::Done::Merged),
            ),
        ),
        ("merge conflict", merge_conflict()),
        ("commit", commit(false)),
        ("merging commit", commit(true)),
        ("push", push(false)),
        ("leased push", push(true)),
        ("look", {
            let transcript = crate::transcripts::read("origin-matches");
            let remote = transcript.stdout.strip_suffix(b"\n").expect("origin URL").into();
            let mut query = scenario(
                git::Op::Look { at: git::Place { workspace: Token::new(1), ..at() }, remote, store: Token::new(9) },
                &["origin-matches"],
                Expected::done(git::Done::Looked { holds: true }),
            );
            query.identity = false;
            query
        }),
        ("read-message", {
            let mut query = scenario(
                git::Op::Message { at: at(), commit: SEVEN },
                &["read-message"],
                Expected::done(git::Done::Message { message: Some(b"Fixture\n\nOne parent.\n".as_slice().into()) }),
            );
            query.identity = false;
            query
        }),
        ("standalone-ancestry", {
            let mut query = scenario(
                git::Op::IsAncestor { at: at(), ancestor: TWO, commit: SIX },
                &["push-ancestor-yes"],
                Expected::done(git::Done::IsAncestor { contains: true }),
            );
            query.identity = false;
            query
        }),
    ]
}
fn merge_conflict() -> Scenario {
    let mut scenario = scenario(
        git::Op::Merge { at: at(), theirs: TWO, trees: None, identity: 1, account: None },
        &["merge-conflict", "merge-conflict-2"],
        Expected::done(git::Done::conflicted(Box::new([Box::from(&b"conflict.txt"[..])]), false)),
    );
    scenario.script.invocations.insert(1, Invocation::scripted(b"log", 0, b"", b""));
    scenario
}
#[must_use]
pub fn view() -> Scenario {
    let mut scenario = point();
    for (name, bytes) in [
        (b"HEAD".as_slice(), b"head\n".as_slice()),
        (b"index", b"unmerged\0index"),
        (b"MERGE_HEAD", b"second\n"),
        (b"MERGE_MSG", b"message\n"),
        (b"MERGE_MODE", b""),
        (b"refs/temper/fetched", b"fetched\n"),
        (b"refs/temper/landing", b"landing\n"),
        (b"refs/temper/counts", b"counts\n"),
    ] {
        scenario.files.insert([b"gitdirs/7/specimen/".as_slice(), name].concat(), Node::File(bytes.into()));
    }
    scenario
}
#[must_use]
pub fn counts(present: bool) -> Scenario {
    let op = git::Op::Counts {
        at: git::Place { workspace: Token::new(1), ..at() },
        store: Token::new(9),
        remote: remote(),
        identity: 1,
        account: None,
    };
    if present {
        let mut scenario =
            scenario(op, &["counts-present", "counts-update"], Expected::done(git::Done::Fetched { commit: FIVE }));
        scenario.files.insert(
            b"gitdirs/1/specimen/refs/temper/counts".to_vec(),
            Node::File(Box::from(b"0000000000000000000000000000000000000005\n".as_slice())),
        );
        scenario
    } else {
        scenario(op, &["counts-absent", "counts-delete"], Expected::done(git::Done::Succeeded))
    }
}
#[must_use]
pub fn point() -> Scenario {
    let mut point = scenario(
        git::Op::Point { at: at(), into: git::Into::Landing, commit: TWO },
        &["update-ref"],
        Expected::done(git::Done::Succeeded),
    );
    point.identity = false;
    point
}
#[must_use]
pub fn fetch() -> Scenario {
    scenario(
        git::Op::Fetch {
            store: Token::new(9),
            into: git::Into::Fetched,
            at: git::Place { workspace: Token::new(1), ..at() },
            remote: remote(),
            want: git::Want::Default,
            identity: 1,
            account: None,
        },
        &["fetch-default", "update-ref"],
        Expected::done(git::Done::Fetched { commit: TWO }),
    )
}
#[must_use]
pub fn commit(merging: bool) -> Scenario {
    scenario(
        git::Op::Commit {
            always: false,
            snapshot: None,
            staged: false,
            at: at(),
            parent: ONE,
            merging: merging.then_some(TWO),
            title: Box::from(&b"Title"[..]),
            body: Box::from(&b"Body"[..]),
            identity: 1,
        },
        if merging {
            &["commit-unmerged", "commit-add", "commit-write-tree", "commit-tree-two-parents"]
        } else {
            &["commit-add", "commit-changed", "commit-write-tree", "commit-tree-one-parent"]
        },
        Expected::done(git::Done::Committed { commit: if merging { SEVEN } else { SIX } }),
    )
}
/// A saved merge at HEAD whose unchanged tree still needs validation.
pub const CHECK_INDEX: &[u8] = b"gitdirs/7/specimen/temper-scan";
pub const WORKER_INDEX: &[u8] = b"gitdirs/7/specimen/index";
pub const INDEX_BYTES: &[u8] = b"worker index entries";

#[must_use]
pub fn kept_snapshot() -> Scenario {
    let mut scenario = commit(false);
    let git::Op::Commit { snapshot, .. } = &mut scenario.op else { unreachable!("commit fixture") };
    *snapshot = Some(git::Snapshot { remote: remote(), account: None, pushed: None });
    let head = crate::transcripts::read("commit-snapshot-head");
    let (head, _) = head.stdout.split_at(40);
    let head = temper_worker_protocol_git::invocation::object(head).expect("masked merge commit");
    scenario.script.invocations = [
        "commit-snapshot-head",
        "commit-snapshot-no-merge",
        "commit-snapshot-fetch",
        "commit-snapshot-reachable",
        "commit-snapshot-add",
        "commit-snapshot-tree",
        "commit-snapshot-base",
        "commit-snapshot-read",
        "commit-snapshot-drops",
        "commit-snapshot-unchanged",
    ]
    .iter()
    .map(|name| Invocation::captured(name))
    .collect();
    scenario.files.insert(b"gitdirs/7/specimen".to_vec(), Node::Directory);
    scenario.files.insert(WORKER_INDEX.to_vec(), Node::File(INDEX_BYTES.into()));
    scenario.expected = Expected::done(git::Done::Committed { commit: head }).after_remove(CHECK_INDEX);
    scenario
}

#[must_use]
pub fn push(lease: bool) -> Scenario {
    scenario(
        git::Op::Push {
            rewind: false,
            lazy_blobs: false,
            at: at(),
            remote: remote(),
            commit: TWO,
            branch: Box::from(&b"main"[..]),
            expected: lease.then_some(ONE),
            identity: 1,
            account: None,
        },
        if lease { &["push-ancestor-yes", "push-fast-forward"] } else { &["push-fast-forward"] },
        Expected::done(git::Done::Succeeded),
    )
}
#[derive(Clone, Copy, Debug)]
pub enum Race {
    ExitFirst,
    CancelFirst,
}
#[must_use]
pub fn cancel_race(race: Race) -> Scenario {
    let mut scenario = fetch();
    match race {
        Race::ExitFirst => {
            scenario.stop = Stop::ExitFirst;
            scenario.expected = Expected::fault(git::Fault::Cancelled);
        }
        Race::CancelFirst => {
            scenario.stop = Stop::Cancel(1);
            scenario.expected = Expected::fault(git::Fault::Cancelled);
        }
    }
    scenario
}
#[must_use]
pub fn sweep() -> Scenario {
    let mut scenario = operations().remove(0).1;
    for path in ["trash/old", "trash/old/a", "trash/old/a/b", "trash/wide"] {
        scenario.files.insert(path.as_bytes().to_vec(), Node::Directory);
    }
    for path in ["trash/old/file", "trash/old/a/b/file", "trash/wide/a", "trash/wide/b", "trash/wide/c", "trash/wide/d"]
    {
        scenario.files.insert(path.as_bytes().to_vec(), Node::File(Box::from(&b"payload"[..])));
    }
    scenario.files.insert(b"trash/wide/link".to_vec(), Node::Link(b"missing".as_slice().into()));
    scenario
}
/// Make sets these files aside before the world's fault stream marks one stuck.
#[must_use]
pub fn trash_make() -> Scenario {
    let mut scenario = operations().remove(0).1;
    scenario.files.insert(b"workspaces/7".to_vec(), Node::Directory);
    for name in [b"alpha".as_slice(), b"omega"] {
        scenario.files.insert([b"workspaces/7/", name].concat(), Node::File(Box::from(&b"payload"[..])));
    }
    scenario
}

#[must_use]
pub fn drawn(seed: u64) -> Scenario {
    let mut choices = operations();
    let index = usize::try_from(seed % skein_lib::len_u64(choices.len() + 1)).expect("index");
    let mut scenario = if index == choices.len() { kept_snapshot() } else { choices.remove(index).1 };
    scenario.script.exit_first = seed & 1 != 0;
    let count = u32::try_from(scenario.script.invocations.len()).expect("sequence");
    match seed % 6 {
        0 if count > 0 => {
            scenario.stop = Stop::Deadline(1 + u32::try_from(seed % u64::from(count)).expect("index"));
            scenario.expected = Expected::fault(git::Fault::TimedOut);
        }
        1 if count > 0 => {
            scenario.stop = Stop::Cancel(1 + u32::try_from(seed % u64::from(count)).expect("index"));
            scenario.expected = Expected::fault(git::Fault::Cancelled);
        }
        2 if count > 0 => {
            scenario.script.invocations.front_mut().expect("first").fault = Fault::Spawn;
            scenario.expected = Expected::fault(git::Fault::Broken);
        }
        3 if count > 0 => {
            scenario.script.invocations.front_mut().expect("first").fault = Fault::Signal;
            scenario.expected = Expected::fault(git::Fault::Broken);
        }
        4 => {
            scenario.identity = false;
            if scenario.op.is_remote() || scenario.op.kind() == git::Kind::Commit {
                scenario.expected = Expected::fault(git::Fault::Broken);
            }
        }
        _ => {}
    }
    scenario
}

/// Fill every operation slot and both output caps under the counting allocator.
/// The peak includes the driver's allocations.
#[must_use]
pub fn memory_peak() -> u64 {
    use crate::io::{Below, Input};
    use skein_world::domain::heap::Meter;
    use temper_worker_protocol_git::{Component, Event, Request};
    let meter = Meter::new();
    meter.start();
    let mut below = Below::new(Script { invocations: [Invocation::captured("version")].into(), ..Script::default() });
    let mut component = Component::new(&limits(), &checkout(), settings()).expect("valid");
    let mut seed = SEED;
    component.start(Time::ZERO, &mut below.out);
    for _ in 0..10_000 {
        below.drain();
        if let Some(event) = below.out.events.pop() {
            assert_eq!(event, Event::Started);
        }
        let Some(input) = below.next(&mut seed) else {
            break;
        };
        match input {
            Input::Io(event) => component.up(Time::ZERO, event, &mut below.out),
            Input::Kernel(complete) => component.complete(Time::ZERO, complete, &mut below.out),
        }
        component.reclaim();
    }
    let mut script = Script::default();
    for _ in 0..limits().operations {
        let mut invocation = Invocation::captured("fetch-default");
        invocation.stdout = vec![b'x'; 512].into_boxed_slice();
        invocation.stderr = vec![b'y'; 512].into_boxed_slice();
        script.invocations.push_back(invocation);
    }
    below.reset(script);
    for offset in 0..limits().operations {
        component.down(
            Time::ZERO,
            Request::Io {
                owner: Token::new(91 + u64::from(offset)),
                op: fetch().op,
                deadline: DEADLINE,
                identity: Some(identity()),
            },
            &mut below.out,
        );
        below.drain();
    }
    for _ in 0..10_000 {
        if below.out.events.pop().is_some() {
            component.reclaim();
        }
        below.drain();
        let Some(input) = below.next(&mut seed) else {
            break;
        };
        match input {
            Input::Io(event) => component.up(Time::ZERO, event, &mut below.out),
            Input::Kernel(complete) => component.complete(Time::ZERO, complete, &mut below.out),
        }
    }
    meter.end().peak()
}
