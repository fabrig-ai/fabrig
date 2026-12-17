//! The warm hook's file, time and process (temper/docs/design/protocol/hooks.md, 2.2–2.4).

use super::super::{STDOUT, output};
use super::{CHILD, DEADLINE, FILE, HOOKS, JOB, JOB_TIME, ROOT, STDERR, Step, Time, Worker};
use super::{close, complete, config_file, demand, eof, fixtures, open_file, stat, step, steps};
use jig_domain_link::OutputEnding;
use skein_io::{self as io, kernel};
use skein_lib::{Duration, Token, Wall, stream};
use temper_worker_domain::{self as root, ProcessOutput, tooling::Exit, warm};

const TREE: &[u8] = b"warming/7/tree";
const ABSOLUTE_HOOK: &[u8] = b"/worker/warming/7/tree/.temper/hooks/warm";

fn find(worker: &mut Worker) {
    worker.route(root::Request::Warm {
        owner: JOB,
        op: warm::Request::Find { directory: TREE.into(), deadline: JOB_TIME, ceiling: 3600 },
    });
}

fn directory() -> Step {
    Step {
        op: kernel::Op::Open {
            root: ROOT,
            path: b"warming/7/tree/.temper/hooks".as_slice().into(),
            how: kernel::OpenHow::DirectoryNoFollow,
        },
        result: Ok(kernel::Done::Fd(HOOKS)),
    }
}

fn expected(worker: &mut Worker, event: warm::Event) {
    assert_eq!(worker.events.pop(), Some(root::Event::Warm { owner: JOB, event }));
    assert!(worker.events.is_empty());
}

#[test]
fn a_warm_hook_uses_its_checked_config_and_defaults_to_the_ceiling() {
    for (file, seconds, cut) in [
        (None, 3600, None),
        (Some(b"[trial]\ntimeout_seconds = 3\n[warm]\ntimeout_seconds = 27\n".as_slice()), 27, None),
        (Some(b"[warm]\ntimeout_seconds = 5000\n".as_slice()), 3600, Some(warm::Cut { asked: 5000, ceiling: 3600 })),
    ] {
        let mut stand = fixtures::warm_worker();
        let worker = &mut stand.worker;
        find(worker);
        steps(
            worker,
            [directory(), open_file(b"warm", Ok(kernel::Done::Fd(FILE))), stat(kernel::Kind::File, 0o755), close(FILE)],
        );
        config_file(worker, file, Time::ZERO);
        expected(worker, warm::Event::Found { time: Duration::from_secs(seconds), cut });
        assert!(worker.io().is_empty(), "the root decides if the hook fits the job's deadline");
    }
}

#[test]
fn a_warm_hook_that_fails_discovery_does_not_spawn() {
    for (mode, file, words) in [
        (None, None, b"hook `.temper/hooks/warm`: missing".as_slice()),
        (Some(0o644), None, b"hook `.temper/hooks/warm`: not executable".as_slice()),
        (
            Some(0o755),
            Some(b"[warm]\ntimeout = 27\n".as_slice()),
            b".temper/hooks/config.toml:2: unknown key `timeout`".as_slice(),
        ),
    ] {
        let mut stand = fixtures::warm_worker();
        let worker = &mut stand.worker;
        find(worker);
        step(worker, directory(), Time::ZERO);
        if let Some(mode) = mode {
            steps(
                worker,
                [open_file(b"warm", Ok(kernel::Done::Fd(FILE))), stat(kernel::Kind::File, mode), close(FILE)],
            );
            if file.is_some() {
                config_file(worker, file, Time::ZERO);
            } else {
                step(worker, close(HOOKS), Time::ZERO);
            }
        } else {
            steps(worker, [open_file(b"warm", Err(kernel::Error::NotFound)), close(HOOKS)]);
        }
        expected(worker, warm::Event::NotFound { words: words.into() });
        assert!(worker.io().is_empty());
        assert!(worker.jobs.empty());
    }
}

#[test]
fn a_warm_stop_drains_discovery_without_starting_a_child() {
    let mut stand = fixtures::warm_worker();
    let worker = &mut stand.worker;
    find(worker);
    let open = worker.submitted().pop().expect("directory check submitted");
    assert_eq!(open.kind, directory().op);
    worker.route(root::Request::Warm { owner: JOB, op: warm::Request::Stop });
    let cancel = worker.submitted().pop().expect("cancel the pending open");
    assert_eq!(cancel.kind, kernel::Op::Cancel { target: open.op });
    // The open won the race with cancel. Its descriptor must still close.
    complete(worker, open, Ok(kernel::Done::Fd(HOOKS)), Time::ZERO);
    step(worker, close(HOOKS), Time::ZERO);
    assert!(worker.events.is_empty(), "the cancellation still owns the discovery");
    complete(worker, cancel, Ok(kernel::Done::Nothing), Time::ZERO);
    expected(worker, warm::Event::FindStopped);
    assert!(worker.io().is_empty());
    assert!(worker.jobs.empty());
}

fn launch(worker: &mut Worker) -> (Token, kernel::Spawn) {
    worker.route(root::Request::Warm {
        owner: JOB,
        op: warm::Request::Spawn {
            directory: TREE.into(),
            args: Box::new([warm::HOOK.into(), b"warm".as_slice().into()]),
            deadline: DEADLINE,
        },
    });
    let Some(io::Request::Spawn { owner, spawn }) = worker.io().pop() else { panic!("a warm hook's child") };
    (owner, spawn)
}

#[test]
fn a_warm_hook_has_only_the_agents_environment_with_private_home_and_tmp() {
    let mut part = fixtures::part(&fixtures::worker_alone_document());
    part.worker.jig.limits.as_mut().expect("worker limits").io.output = 2 * 1_048_576;
    let mut environment = skein_lib::List::with_capacity(5);
    for (key, value) in [
        ("PATH", "/tools/bin"),
        ("HOME", "/agents"),
        ("CARGO_HOME", "/cache"),
        ("TMPDIR", "/scratch"),
        ("HOME_CACHE", "/another-cache"),
    ] {
        environment.push((key.as_bytes().into(), value.as_bytes().into())).expect("agent binding");
    }
    part.environment = environment.into_boxed();
    let mut service = crate::startup::worker_alone(
        part,
        &fixtures::files(),
        &fixtures::startup_agent(),
        fixtures::worker_runtime(),
        7,
        fixtures::schemas(),
    )
    .expect("checked startup with the agents' environment");
    service.dump_llm(b"/diagnostics");
    let (_, spawn) = launch(&mut service.worker);
    assert_eq!(spawn.program.as_ref(), ABSOLUTE_HOOK);
    assert_eq!(spawn.dir.as_ref(), TREE);
    assert_eq!(spawn.root, ROOT);
    assert_eq!(spawn.reach, None);
    assert_eq!(spawn.args.as_ref(), [Box::from(b"warm".as_slice())]);
    assert_eq!(
        spawn.env.as_ref(),
        [
            b"PATH=/tools/bin".as_slice(),
            b"CARGO_HOME=/cache",
            b"HOME_CACHE=/another-cache",
            b"HOME=/worker/warming/7/home",
            b"TMPDIR=/worker/warming/7/home"
        ]
        .map(Box::from),
    );
    assert_eq!(
        spawn.pipes.as_ref(),
        [
            kernel::Pipe { child: 1, way: kernel::Way::Out, parent: None },
            kernel::Pipe { child: 2, way: kernel::Way::Out, parent: None }
        ],
    );
}

#[test]
fn a_warm_terminal_waits_for_both_pipes_and_reap_and_keeps_the_exit_and_output() {
    for (reason, exit, signal, observed, ending) in [
        (None, Exit::Code(23), None, kernel::Exit::Code(23), OutputEnding::Exited { code: 23 }),
        (None, Exit::Signal, Some(15), kernel::Exit::Signal(15), OutputEnding::Signalled { signal: 15 }),
        (Some(kernel::Reason::Cancelled), Exit::Signal, Some(9), kernel::Exit::Signal(9), OutputEnding::Cancelled),
        // A leader may exit before the deadline with descendants still holding its pipes.
        (Some(kernel::Reason::Deadline), Exit::Time, None, kernel::Exit::Code(0), OutputEnding::Deadline),
        (Some(kernel::Reason::Deadline), Exit::Time, Some(9), kernel::Exit::Signal(9), OutputEnding::Deadline),
    ] {
        let mut stand = fixtures::warm_worker();
        let worker = &mut stand.worker;
        let (owner, _) = launch(worker);
        if reason == Some(kernel::Reason::Cancelled) {
            worker.route(root::Request::Warm { owner: JOB, op: warm::Request::Stop });
            assert!(worker.io().is_empty(), "the group has not spawned");
        }
        worker.up(Time::ZERO, io::Event::Spawned { owner, child: CHILD, pipes: Box::new([STDOUT, STDERR]) });
        assert_eq!(
            output(worker),
            ProcessOutput::Began { label: b"hook `.temper/hooks/warm`".as_slice().into(), wall: Wall::EPOCH }
        );
        if reason == Some(kernel::Reason::Cancelled) {
            assert_group_kill(worker, kernel::Reason::Cancelled);
        }
        for (pipe, which, bytes) in [
            (STDOUT, jig_domain_link::OutputPipe::Stdout, b"out ".as_slice()),
            (STDERR, jig_domain_link::OutputPipe::Stderr, b"err\n".as_slice()),
        ] {
            assert_eq!(worker.io().pop(), Some(demand(pipe)));
            worker.up(Time::ZERO, io::Event::Stream { owner: pipe, up: stream::Up::Bytes(bytes.into()) });
            assert_eq!(output(worker), ProcessOutput::Read { pipe: which, bytes: bytes.into(), at: Time::ZERO });
        }
        for pipe in [STDOUT, STDERR] {
            assert_eq!(worker.io().pop(), Some(demand(pipe)));
        }
        let leader_exited = reason == Some(kernel::Reason::Deadline) && signal.is_none();
        if leader_exited {
            worker.up(Time::ZERO, io::Event::Exited { owner: CHILD, exit: observed });
        }
        if reason == Some(kernel::Reason::Deadline) {
            worker.jobs_fire(DEADLINE, false);
            assert_group_kill(worker, kernel::Reason::Deadline);
        }
        if !leader_exited {
            worker.up(Time::ZERO, io::Event::Exited { owner: CHILD, exit: observed });
        }
        assert!(worker.events.is_empty(), "the child exit alone does not end the hook");
        eof(worker);
        assert_eq!(output(worker), ProcessOutput::Ended { ending, wall: Wall::EPOCH });
        for owner in [STDOUT, STDERR] {
            worker.up(Time::ZERO, io::Event::Closed { owner });
            assert!(worker.events.is_empty(), "the child still must be reaped");
        }
        worker.up(Time::ZERO, io::Event::Closed { owner: CHILD });
        expected(worker, warm::Event::Exited { exit, signal, output: b"out err\n".as_slice().into() });
        assert!(worker.jobs.empty());
    }
}

fn assert_group_kill(worker: &mut Worker, reason: kernel::Reason) {
    assert_eq!(
        worker.io().pop(),
        Some(io::Request::Signal { child: CHILD, signal: kernel::Signal::Kill, to: kernel::Target::Group, reason })
    );
}

#[test]
fn a_failed_warm_spawn_reports_its_setup_error_after_release() {
    let mut stand = fixtures::warm_worker();
    let worker = &mut stand.worker;
    let (owner, _) = launch(worker);
    worker.up(Time::ZERO, io::Event::Failed { owner, error: io::Error::Refused });
    assert!(worker.events.is_empty(), "the failed spawn still owns its process token");
    worker.up(Time::ZERO, io::Event::Closed { owner });
    expected(
        worker,
        warm::Event::Exited {
            exit: Exit::NotRun,
            signal: None,
            output:
                b"spawn command /worker/warming/7/tree/.temper/hooks/warm in /worker/warming/7/tree failed: Refused"
                    .as_slice()
                    .into(),
        },
    );
    assert!(worker.io().is_empty());
    assert!(worker.jobs.empty());
}
