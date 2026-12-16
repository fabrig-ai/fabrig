//! The service's job operations (temper/docs/design/protocol/tooling.md, 2).
#[path = "worker_jobs/hooks.rs"]
mod hooks;

use super::Worker;
use crate::tests::fixtures;
use io::kernel::{self, Done, Op};
use jig_domain_host as hub;
use jig_domain_link::{JobKind, OutputEnding, OutputPipe};
use jig_protocol_worker_link as link;
use root::ProcessOutput;
use root::tooling::{Event, Exit, Request};
use skein_io::{self as io, kernel::Fd};
use skein_lib::{Time, Token, Writer, stream};
use temper_worker_domain as root;

use crate::testing::{JOB, event, launch_args};
const CHILD: Token = Token::new(82);
const STDOUT: Token = Token::new(83);
const STDERR: Token = Token::new(84);
const DEADLINE: Time = Time::ZERO.saturating_add(skein_lib::Duration::from_secs(2));

fn launch(worker: &mut Worker) -> (Token, kernel::Spawn) {
    launch_args(
        worker,
        Box::new([
            b"workspaces/7/home/tool".as_slice().into(),
            b"prepare".as_slice().into(),
            b"workspaces/7/request.json".as_slice().into(),
        ]),
        DEADLINE,
    )
}
fn demand(pipe: Token) -> io::Request {
    io::Request::Stream {
        stream: pipe,
        down: stream::Down::Demand { read: stream::Read::Arrived { max: 4096 }, room: 0 },
    }
}
fn spawned(worker: &mut Worker, owner: Token) {
    let _begin = spawned_output(worker, owner);
}
fn spawned_output(worker: &mut Worker, owner: Token) -> ProcessOutput {
    assert!(worker.accepts(&io::Event::Spawned { owner, child: CHILD, pipes: Box::new([STDOUT, STDERR]) }));
    worker.up(Time::ZERO, io::Event::Spawned { owner, child: CHILD, pipes: Box::new([STDOUT, STDERR]) });
    let begin = output(worker);
    assert_eq!(event(worker), Event::Spawned { owner: JOB });
    for pipe in [STDOUT, STDERR] {
        assert_eq!(worker.io().pop(), Some(demand(pipe)));
    }
    assert!(worker.io().is_empty());
    begin
}
fn output(worker: &mut Worker) -> ProcessOutput {
    let root::Event::JobOutput { owner: JOB, event } = worker.events.pop().expect("job output") else {
        panic!("expected a job output event");
    };
    event
}

fn eof(worker: &mut Worker) {
    for owner in [STDOUT, STDERR] {
        worker.up(Time::ZERO, io::Event::Stream { owner, up: stream::Up::End });
        assert_eq!(worker.io().pop(), Some(io::Request::Close { entity: owner }));
    }
    assert_eq!(worker.io().pop(), Some(io::Request::Close { entity: CHILD }));
}
fn released(worker: &mut Worker, owner: Token) {
    assert!(worker.accepts(&io::Event::Closed { owner }));
    worker.up(Time::ZERO, io::Event::Closed { owner });
    assert_eq!(event(worker), Event::Gone { owner: JOB });
    assert!(worker.events.is_empty());
    assert!(!worker.accepts(&io::Event::Closed { owner }));
    assert!(worker.jobs.empty());
}

/// temper/docs/design/protocol/tooling.md, 2: the explicit environment, arguments and group signal.
#[test]
fn a_jobs_command_gets_exactly_four_environment_variables_and_its_own_group() {
    let mut stand = fixtures::started_worker();
    let worker = &mut stand.worker;
    let (owner, spawn) = launch(worker);
    assert_eq!(spawn.program.as_ref(), b"/worker/workspaces/7/home/tool");
    assert_eq!(
        spawn.args.as_ref(),
        [Box::from(b"prepare".as_slice()), Box::from(b"/worker/workspaces/7/request.json".as_slice())]
    );
    assert_eq!(spawn.root, Fd::new(9));
    assert_eq!(spawn.dir.as_ref(), b"workspaces/7");
    assert_eq!(
        spawn.env.as_ref(),
        [
            Box::from(b"PATH=/usr/bin:/bin".as_slice()),
            Box::from(b"HOME=/worker/workspaces/7".as_slice()),
            Box::from(b"LANG=C.UTF-8".as_slice()),
            Box::from(b"TEMPER_JOB=/worker/workspaces/7".as_slice()),
        ]
    );
    assert_eq!(
        spawn.pipes.as_ref(),
        [
            kernel::Pipe { child: 1, way: kernel::Way::Out, parent: None },
            kernel::Pipe { child: 2, way: kernel::Way::Out, parent: None }
        ]
    );
    // Skein starts every plain Spawn in its own group; the service addresses that group.
    spawned(worker, owner);
    worker.job_request(JOB, Request::Kill { owner: JOB });
    assert_eq!(
        worker.io().pop(),
        Some(io::Request::Signal {
            child: CHILD,
            signal: kernel::Signal::Kill,
            to: kernel::Target::Group,
            reason: kernel::Reason::Cancelled
        })
    );
    worker.up(Time::ZERO, io::Event::Exited { owner, exit: kernel::Exit::Signal(9) });
    eof(worker);
    assert_eq!(output(worker), ProcessOutput::Ended { ending: OutputEnding::Cancelled, wall: skein_lib::Wall::EPOCH });
    assert_eq!(event(worker), Event::Exited { owner: JOB, exit: Exit::Signal, tail: Box::new([]) });
    released(worker, owner);
}

/// temper/docs/design/protocol/tooling.md, 2: the deadline kills the group, even after its leader exits.
#[test]
fn a_job_past_its_deadline_has_its_group_killed_and_exits_deadline() {
    for leader_exited in [false, true] {
        let mut stand = fixtures::started_worker();
        let worker = &mut stand.worker;
        let (owner, _) = launch(worker);
        spawned(worker, owner);
        if leader_exited {
            worker.up(Time::ZERO, io::Event::Exited { owner, exit: kernel::Exit::Code(0) });
        }
        worker.jobs_fire(DEADLINE, false);
        assert_eq!(
            worker.io().pop(),
            Some(io::Request::Signal {
                child: CHILD,
                signal: kernel::Signal::Kill,
                to: kernel::Target::Group,
                reason: kernel::Reason::Deadline
            })
        );
        worker.jobs_fire(DEADLINE, false);
        assert!(worker.io().is_empty(), "the alarm fires once");
        assert_eq!(crate::testing::jobs_deadline(worker), None, "killing the group disarms the job deadline");
        if !leader_exited {
            worker.up(DEADLINE, io::Event::Exited { owner, exit: kernel::Exit::Signal(9) });
        }
        eof(worker);
        assert_eq!(event(worker), Event::Exited { owner: JOB, exit: Exit::Deadline, tail: Box::new([]) });
        released(worker, owner);
    }
}

/// temper/docs/design/protocol/tooling.md, 2: kill waits for the process and pipes' release before Gone.
#[test]
fn a_kill_ends_the_group_and_gone_follows_the_release() {
    let mut stand = fixtures::started_worker();
    let worker = &mut stand.worker;
    let (owner, _) = launch(worker);
    spawned(worker, owner);
    worker.job_request(JOB, Request::Kill { owner: JOB });
    assert_eq!(
        worker.io().pop(),
        Some(io::Request::Signal {
            child: CHILD,
            signal: kernel::Signal::Kill,
            to: kernel::Target::Group,
            reason: kernel::Reason::Cancelled
        })
    );
    assert!(worker.events.is_empty(), "a kill request alone proves no process gone");
    worker.up(Time::ZERO, io::Event::Exited { owner, exit: kernel::Exit::Signal(9) });
    assert!(worker.events.is_empty(), "the tail can still arrive");
    eof(worker);
    assert_eq!(event(worker), Event::Exited { owner: JOB, exit: Exit::Signal, tail: Box::new([]) });
    for pipe in [STDERR, STDOUT] {
        worker.up(Time::ZERO, io::Event::Closed { owner: pipe });
        assert!(worker.events.is_empty(), "pipes alone prove no child release");
    }
    released(worker, owner);
}

#[derive(Debug, PartialEq, Eq)]
enum FileOp {
    Open(kernel::OpenHow),
    Read,
    Size,
    Write(u32, u64),
    Truncate(u64),
    Close,
}
#[expect(clippy::wildcard_enum_match_arm, reason = "unexpected file operations fail the test")]
fn complete(worker: &mut Worker, result: Result<Done, kernel::Error>) -> FileOp {
    let submit = worker.submitted().pop().expect("one job file operation");
    assert!(worker.submitted().is_empty());
    let kind = match &submit.kind {
        Op::Open { how, .. } => FileOp::Open(*how),
        Op::Write { from, at, .. } => FileOp::Write(*from, *at),
        Op::Read { .. } => FileOp::Read,
        Op::Stat { .. } => FileOp::Size,
        Op::Truncate { length, .. } => FileOp::Truncate(*length),
        Op::Close { .. } => FileOp::Close,
        other => panic!("unexpected file operation: {other:?}"),
    };
    worker.complete(Time::ZERO, kernel::Complete { op: submit.op, kind: submit.kind, result }).unwrap();
    kind
}
fn read_bytes(worker: &mut Worker, bytes: &[u8]) {
    let mut submit = worker.submitted().pop().expect("read operation");
    let Op::Read { buf, .. } = &mut submit.kind else { panic!("read operation") };
    for (destination, source) in buf.get_mut(..bytes.len()).unwrap().iter_mut().zip(bytes) {
        *destination = *source;
    }
    worker
        .complete(
            Time::ZERO,
            kernel::Complete {
                op: submit.op,
                kind: submit.kind,
                result: Ok(Done::Count(u32::try_from(bytes.len()).unwrap())),
            },
        )
        .unwrap();
}
fn read(worker: &mut Worker, most: u32) {
    worker.job_request(JOB, Request::Read { owner: JOB, path: b"workspaces/7/result.json".as_slice().into(), most });
    assert_eq!(complete(worker, Ok(Done::Fd(Fd::new(101)))), FileOp::Open(kernel::OpenHow::ReadNoFollow));
}
fn close_file(worker: &mut Worker) {
    assert!(worker.events.is_empty(), "the descriptor closes before its terminal");
    assert_eq!(complete(worker, Ok(Done::Nothing)), FileOp::Close);
}

/// temper/docs/design/protocol/tooling.md, 2 and 6: a result at its bound succeeds; one byte past it is None.
#[test]
fn a_result_file_past_its_bound_reads_as_none() {
    for (size, expected) in [(4, Some(Box::from(b"abcd".as_slice()))), (5, None)] {
        let mut stand = fixtures::started_worker();
        let worker = &mut stand.worker;
        read(worker, 4);
        read_bytes(worker, b"ab");
        read_bytes(worker, b"cd");
        assert_eq!(
            complete(
                worker,
                Ok(Done::Stat(kernel::Stat { kind: kernel::Kind::File, size, mode: 0o600, owner: 0, links: 1 }))
            ),
            FileOp::Size
        );
        close_file(worker);
        assert_eq!(event(worker), Event::Read { owner: JOB, bytes: expected });
        assert!(worker.jobs.empty());
    }
}

/// temper/docs/design/protocol/tooling.md, 4.1 and 6: a bounded result carries exactly the bytes read before EOF.
#[test]
fn a_result_file_shorter_than_its_bound_reads_exact_bytes() {
    // Merge kind's small-profile result bound (temper/docs/design/domain/worker/jobs.md).
    const RESULT_BOUND: u32 = 512;
    const CHUNK_BYTES: usize = br#"{"settled":"#.len();
    for bytes in [
        br#"{"settled":["CHANGES.txt"]}"#.as_slice(),
        br#"{"settled":["CHANGES.txt"],"left":["src/main.rs"]}"#.as_slice(),
        b"".as_slice(),
    ] {
        let mut stand = fixtures::started_worker();
        let worker = &mut stand.worker;
        read(worker, RESULT_BOUND);
        for chunk in bytes.chunks(CHUNK_BYTES) {
            read_bytes(worker, chunk);
            assert!(worker.events.is_empty(), "a short read alone is not EOF");
        }
        assert_eq!(complete(worker, Ok(Done::Count(0))), FileOp::Read);
        close_file(worker);
        assert_eq!(event(worker), Event::Read { owner: JOB, bytes: Some(bytes.into()) });
        assert!(worker.events.is_empty(), "one terminal event per read");
        assert!(worker.submitted().is_empty(), "the file has no remaining operation");
        assert!(worker.jobs.empty());
    }
}

/// temper/docs/design/protocol/tooling.md, 2: a spec or workspace decode failure crosses as Undecodable.
#[test]
fn a_job_spec_that_does_not_decode_reaches_the_root_undecodable() {
    use temper_protocol_worker_wire::v1::{self, Record};
    let valid = v1::JobSpec {
        command: b"app/.temper/hooks/close".as_slice().into(),
        request: b"{}".as_slice().into(),
        refusal: true,
        result: 512,
        outdated: true,
    };
    let encoded = valid.encode(&v1::CEILINGS).unwrap();
    let mut trailing = Writer::new(encoded.len().checked_add(1).unwrap());
    trailing.put(&encoded).unwrap();
    trailing.put(&[0]).unwrap();
    let trailing = trailing.finish();
    for (spec, good, items_good) in
        [(encoded.as_ref(), true, true), (b"".as_slice(), false, true), (trailing.as_ref(), false, false)]
    {
        let mut stand = fixtures::started_worker();
        let worker = &mut stand.worker;
        let link::Request::Down { down: hub::LinkDown::Assign { assignment }, mut parts } =
            fixtures::repository_assignment()
        else {
            panic!("workspace assignment")
        };
        if !items_good {
            parts[0].bytes = Box::new([]);
        }
        let job = hub::JobAssignment {
            run: JOB,
            attempt: Token::new(2),
            kind: JobKind(4),
            spec: spec.into(),
            deadline: skein_lib::Duration::from_secs(2),
            workspace: assignment.assignment.workspace,
            grants: Box::new([]),
        };
        worker.link(Time::ZERO, link::Request::Down { down: hub::LinkDown::AssignJob { job }, parts });
        let root::Event::AssignJob { job, items, spec } = worker.engine.pop().expect("root assignment entrance") else {
            panic!("root assignment")
        };
        assert_eq!(job.run, JOB);
        assert_eq!(items.is_ok(), items_good);
        assert_eq!(
            spec,
            if good {
                Ok(root::wire::JobSpec {
                    finish: None,
                    write: None,
                    land: None,
                    trial: None,
                    warm: None,
                    command: b"app/.temper/hooks/close".as_slice().into(),
                    request: b"{}".as_slice().into(),
                    refusal: true,
                    result: 512,
                    outdated: true,
                })
            } else {
                Err(root::wire::Undecodable)
            }
        );
    }
}

/// temper/docs/design/protocol/tooling.md, 2 and 6: stderr keeps only its last `tail_bytes`, including an unterminated end.
#[test]
fn a_jobs_error_tail_wraps_and_outlives_its_pipe() {
    let mut stand = fixtures::started_worker();
    let worker = &mut stand.worker;
    worker.env.limits.tooling.tail_bytes = 4;
    let (owner, _) = launch(worker);
    spawned(worker, owner);
    for bytes in [b"01234".as_slice(), b"567".as_slice()] {
        worker.up(Time::ZERO, io::Event::Stream { owner: STDERR, up: stream::Up::Bytes(bytes.into()) });
        assert_eq!(worker.io().pop(), Some(demand(STDERR)));
    }
    worker.up(Time::ZERO, io::Event::Exited { owner, exit: kernel::Exit::Code(3) });
    eof(worker);
    assert_eq!(event(worker), Event::Exited { owner: JOB, exit: Exit::Code(3), tail: b"4567".as_slice().into() });
    released(worker, owner);
}

/// temper/docs/design/protocol/tooling.md, 2: a deadline or Kill racing the spawn still kills its eventual group.
#[test]
fn a_stop_before_spawn_waits_for_the_spawn_and_release() {
    for deadline in [false, true] {
        let mut stand = fixtures::started_worker();
        let worker = &mut stand.worker;
        let (owner, _) = launch(worker);
        if deadline {
            worker.jobs_fire(DEADLINE, false);
        } else {
            worker.job_request(JOB, Request::Kill { owner: JOB });
        }
        assert!(worker.io().is_empty());
        worker.up(DEADLINE, io::Event::Spawned { owner, child: CHILD, pipes: Box::new([STDOUT, STDERR]) });
        assert_eq!(event(worker), Event::Spawned { owner: JOB });
        assert_eq!(
            worker.io().pop(),
            Some(io::Request::Signal {
                child: CHILD,
                signal: kernel::Signal::Kill,
                to: kernel::Target::Group,
                reason: if deadline { kernel::Reason::Deadline } else { kernel::Reason::Cancelled }
            })
        );
        for pipe in [STDOUT, STDERR] {
            assert_eq!(worker.io().pop(), Some(demand(pipe)));
        }
        worker.up(DEADLINE, io::Event::Exited { owner, exit: kernel::Exit::Signal(9) });
        eof(worker);
        assert_eq!(
            event(worker),
            Event::Exited {
                owner: JOB,
                exit: if deadline { Exit::Deadline } else { Exit::Signal },
                tail: Box::new([])
            }
        );
        released(worker, owner);
    }
}

#[test]
fn a_command_without_a_verb_is_labelled_by_its_program() {
    let mut stand = fixtures::started_worker();
    let worker = &mut stand.worker;
    let (owner, _) = launch_args(worker, Box::new([b"workspaces/7/home/tool".as_slice().into()]), DEADLINE);
    assert_eq!(
        spawned_output(worker, owner),
        ProcessOutput::Began {
            label: b"command `workspaces/7/home/tool`".as_slice().into(),
            wall: skein_lib::Wall::EPOCH,
        }
    );
}

#[test]
fn output_keeps_the_signal_the_worker_did_not_send() {
    let mut stand = fixtures::started_worker();
    let worker = &mut stand.worker;
    let (owner, _) = launch(worker);
    spawned(worker, owner);
    worker.up(Time::ZERO, io::Event::Exited { owner, exit: kernel::Exit::Signal(15) });
    assert!(worker.events.is_empty(), "the pipes have not drained");
    eof(worker);
    assert_eq!(
        output(worker),
        ProcessOutput::Ended { ending: OutputEnding::Signalled { signal: 15 }, wall: skein_lib::Wall::EPOCH }
    );
}

#[test]
fn a_failed_wait_drains_the_pipes_without_an_exit_status() {
    const ERR: &[u8] = b"stderr: ";
    const OUT: &[u8] = b"stdout";
    let mut stand = fixtures::started_worker();
    let worker = &mut stand.worker;
    let (owner, _) = launch(worker);
    assert_eq!(
        spawned_output(worker, owner),
        ProcessOutput::Began { label: b"command `prepare`".as_slice().into(), wall: skein_lib::Wall::EPOCH }
    );
    worker.up(Time::ZERO, io::Event::Stream { owner: STDERR, up: stream::Up::Bytes(ERR.into()) });
    assert_eq!(worker.io().pop(), Some(demand(STDERR)));
    assert_eq!(output(worker), ProcessOutput::Read { pipe: OutputPipe::Stderr, bytes: ERR.into(), at: Time::ZERO });
    worker.up(Time::ZERO, io::Event::Failed { owner, error: io::Error::Other });
    assert!(worker.events.is_empty(), "a wait failure cannot cut the output pipes short");
    worker.up(Time::ZERO, io::Event::Stream { owner: STDOUT, up: stream::Up::Bytes(OUT.into()) });
    assert_eq!(worker.io().pop(), Some(demand(STDOUT)));
    assert_eq!(output(worker), ProcessOutput::Read { pipe: OutputPipe::Stdout, bytes: OUT.into(), at: Time::ZERO });
    eof(worker);
    assert_eq!(output(worker), ProcessOutput::EndUnobserved);
    assert_eq!(
        event(worker),
        Event::Exited {
            owner: JOB,
            exit: Exit::Signal,
            tail: b"stderr: spawn command /worker/workspaces/7/home/tool in /worker/workspaces/7 failed: Other"
                .as_slice()
                .into(),
        }
    );
    released(worker, owner);
}

/// temper/docs/design/protocol/tooling.md, 2: a spawn failure has one Exited and one Gone, after io closes it.
#[test]
fn a_failed_spawn_ends_once_and_releases_its_owner() {
    let mut stand = fixtures::started_worker();
    let worker = &mut stand.worker;
    let (owner, _) = launch(worker);
    worker.up(Time::ZERO, io::Event::Failed { owner, error: io::Error::Other });
    assert!(worker.events.is_empty());
    worker.up(Time::ZERO, io::Event::Closed { owner });
    assert_eq!(
        event(worker),
        Event::Exited {
            owner: JOB,
            exit: Exit::Signal,
            tail: b"spawn command /worker/workspaces/7/home/tool in /worker/workspaces/7 failed: Other"
                .as_slice()
                .into()
        }
    );
    assert_eq!(event(worker), Event::Gone { owner: JOB });
    assert!(worker.jobs.empty());
}

/// temper/docs/design/protocol/tooling.md, 6: the service profile bounds every job, with no configured kinds yet.
#[test]
fn the_jobs_profile_uses_the_workers_slots_and_tooling_bounds() {
    let worker = fixtures::worker();
    let limits = &worker.env.limits.tooling;
    assert_eq!((limits.file_bytes, limits.tail_bytes, limits.path_bytes, limits.jobs), (1_048_576, 65_536, 4096, 1));
    assert_eq!(limits.path.as_ref(), b"/usr/local/bin:/usr/bin:/bin");
    assert_eq!(worker.payload.job_spec_request, limits.file_bytes);
    assert_eq!(worker.payload.job_spec_command, limits.path_bytes);
}

/// temper/docs/design/protocol/tooling.md, 2 and 6: writes are bounded, handle short writes, and replace an existing file's length.
#[test]
fn a_request_write_is_bounded_and_truncates_an_existing_file() {
    let mut stand = fixtures::started_worker();
    let worker = &mut stand.worker;
    worker.env.limits.tooling.file_bytes = 4;
    worker.job_request(
        JOB,
        Request::Write {
            owner: JOB,
            path: b"workspaces/7/request.json".as_slice().into(),
            bytes: b"large".as_slice().into(),
        },
    );
    assert_eq!(event(worker), Event::Written { owner: JOB, written: false });
    assert!(worker.submitted().is_empty());
    worker.job_request(
        JOB,
        Request::Write {
            owner: JOB,
            path: b"workspaces/7/request.json".as_slice().into(),
            bytes: b"abcd".as_slice().into(),
        },
    );
    complete(worker, Err(kernel::Error::Exists));
    assert_eq!(complete(worker, Ok(Done::Fd(Fd::new(101)))), FileOp::Open(kernel::OpenHow::WriteNoFollow));
    assert_eq!(complete(worker, Ok(Done::Nothing)), FileOp::Truncate(0));
    assert_eq!(complete(worker, Ok(Done::Count(2))), FileOp::Write(0, 0));
    assert_eq!(complete(worker, Ok(Done::Count(2))), FileOp::Write(2, 2));
    close_file(worker);
    assert_eq!(event(worker), Event::Written { owner: JOB, written: true });
    assert!(worker.jobs.empty());
}

/// temper/docs/design/protocol/tooling.md, 2 and 6: missing results and read failures are None and release their descriptors.
#[test]
fn a_missing_or_unreadable_result_is_none() {
    let mut stand = fixtures::started_worker();
    let worker = &mut stand.worker;
    worker.job_request(JOB, Request::Read { owner: JOB, path: b"workspaces/7/result.json".as_slice().into(), most: 4 });
    complete(worker, Err(kernel::Error::NotFound));
    assert_eq!(event(worker), Event::Read { owner: JOB, bytes: None });
    read(worker, 4);
    complete(worker, Err(kernel::Error::Permission));
    close_file(worker);
    assert_eq!(event(worker), Event::Read { owner: JOB, bytes: None });
    assert!(worker.jobs.empty());
}

/// temper/docs/design/protocol/tooling.md, 2: the real child gets only the job environment and leads its own group.
/// temper/docs/design/protocol/tooling.md, 2: abort closes a running or late-spawned job's child and pipes before Gone.
#[test]
fn an_aborted_spawn_waits_for_its_child_and_pipes_to_close() {
    for before_spawn in [false, true] {
        let mut stand = fixtures::started_worker();
        let worker = &mut stand.worker;
        let (owner, _) = launch(worker);
        if before_spawn {
            worker.jobs_fire(Time::ZERO, true);
        }
        worker.up(Time::ZERO, io::Event::Spawned { owner, child: CHILD, pipes: Box::new([STDOUT, STDERR]) });
        assert_eq!(event(worker), Event::Spawned { owner: JOB });
        if !before_spawn {
            for pipe in [STDOUT, STDERR] {
                assert_eq!(worker.io().pop(), Some(demand(pipe)));
            }
            worker.jobs_fire(Time::ZERO, true);
        }
        assert_eq!(
            worker.io().pop(),
            Some(io::Request::Signal {
                child: CHILD,
                signal: kernel::Signal::Kill,
                to: kernel::Target::Group,
                reason: kernel::Reason::Closed
            })
        );
        for entity in [CHILD, STDOUT, STDERR] {
            assert_eq!(worker.io().pop(), Some(io::Request::Abort { entity }));
        }
        assert!(worker.events.is_empty());
        worker.up(Time::ZERO, io::Event::Exited { owner, exit: kernel::Exit::Signal(9) });
        worker.up(Time::ZERO, io::Event::Closed { owner });
        assert_eq!(event(worker), Event::Exited { owner: JOB, exit: Exit::Signal, tail: Box::new([]) });
        assert_eq!(event(worker), Event::Gone { owner: JOB });
        assert!(worker.jobs.empty());
    }
}

/// temper/docs/design/protocol/tooling.md, 2 and 6: a zero-byte bound admits only an empty file without reading it.
#[test]
fn a_zero_byte_result_bound_reads_no_bytes() {
    for (size, expected) in [(0, Some(Box::from(b"".as_slice()))), (1, None)] {
        let mut stand = fixtures::started_worker();
        let worker = &mut stand.worker;
        read(worker, 0);
        assert_eq!(
            complete(
                worker,
                Ok(Done::Stat(kernel::Stat { kind: kernel::Kind::File, size, mode: 0o600, owner: 0, links: 1 }))
            ),
            FileOp::Size
        );
        close_file(worker);
        assert_eq!(event(worker), Event::Read { owner: JOB, bytes: expected });
    }
}

#[test]
fn write_spec_decodes_the_request_at_the_whole_envelope_bound() {
    use root::{tooling::WRITE_KIND, wire::Undecodable};
    use temper_protocol_worker_wire::{
        encode_write_request,
        v1::{self, Record},
    };
    const BOUND: usize = 131_072;
    const MESSAGE: &[u8] = b"write ways";
    const WAYS: &[u8] = b".temper/ways.toml";
    const CHARTER: &[u8] = b".temper/charters/implementer.md";
    let mut request = v1::WriteRequest {
        message: MESSAGE.into(),
        files: skein_lib::List::from_boxed(Box::new([
            v1::WriteFile { path: WAYS.into(), text: skein_lib::bytes::zeroed(65_536) },
            v1::WriteFile { path: CHARTER.into(), text: Box::new([]) },
        ])),
    };
    let mut spec = v1::JobSpec {
        command: Box::new([]),
        request: encode_write_request(&request),
        result: 512,
        refusal: false,
        outdated: false,
    };
    let room = BOUND - spec.encode(&v1::CEILINGS).unwrap().len();
    for (past, text) in [(0, room), (1, room + 1)] {
        request.files.get_mut(1).unwrap().text = skein_lib::bytes::zeroed(text);
        spec.request = encode_write_request(&request);
        let bytes = spec.encode(&v1::CEILINGS).unwrap();
        assert_eq!(bytes.len(), BOUND + past);
        let decoded = crate::worker_route::job_spec(WRITE_KIND, &bytes, &v1::CEILINGS);
        if past == 0 {
            let decoded = decoded.unwrap();
            assert!(decoded.request.is_empty(), "the typed request replaces its bytes");
            let write = decoded.write.expect("write request decodes for kind 7");
            assert_eq!(write.message.as_ref(), MESSAGE);
            let [ways, charter] = write.files.as_ref() else { panic!("two files") };
            assert_eq!((ways.path.as_ref(), ways.text.len()), (WAYS, 65_536));
            assert_eq!((charter.path.as_ref(), charter.text.len()), (CHARTER, text));
        } else {
            assert_eq!(decoded.unwrap_err(), Undecodable);
        }
    }
}

#[test]
fn finish_spec_decodes_and_its_result_keeps_whole_paths_within_the_bound() {
    use crate::worker_route::{finish_answer, job_spec};
    use root::{tooling::FINISH_KIND, wire::FinishAnswer};
    use temper_protocol_worker_wire::v1::{self, Record};
    let mut spec = v1::JobSpec {
        command: b"app/.temper/hooks/finish".as_slice().into(),
        request: v1::FinishRequest { hook: true, push: true }.encode(&v1::CEILINGS).unwrap(),
        refusal: false,
        result: 512,
        outdated: false,
    };
    let bytes = spec.encode(&v1::CEILINGS).unwrap();
    assert_eq!(
        job_spec(FINISH_KIND, &bytes, &v1::CEILINGS).unwrap().finish,
        Some(root::wire::FinishRequest { hook: true, push: true })
    );
    spec.request = b"\x01\x01\x00".as_slice().into();
    let bytes = spec.encode(&v1::CEILINGS).unwrap();
    assert_eq!(job_spec(FINISH_KIND, &bytes, &v1::CEILINGS).unwrap_err(), root::wire::Undecodable);

    let first = Box::from([b'a'; 4096].as_slice());
    let second = Box::from([b'b'; 4083].as_slice());
    let files = Box::new([first, second, b"more".as_slice().into()]);
    let bytes = finish_answer(FinishAnswer::Changed { files }, &v1::CEILINGS).expect("answer with bounded paths");
    assert_eq!(bytes.len(), 8192, "the exact limit fits, the third path does not");
    let v1::FinishAnswer::Changed(files) =
        v1::FinishAnswer::decode(&v1::CEILINGS, &mut skein_lib::Reader::new(&bytes)).unwrap()
    else {
        panic!("typed changed answer")
    };
    assert_eq!(files.files.len(), 2);
    assert_eq!(files.files.get(0).unwrap().as_ref(), &[b'a'; 4096]);
    assert_eq!(files.files.get(1).unwrap().as_ref(), &[b'b'; 4083]);
}

#[test]
fn land_translates_the_typed_request_and_keeps_whole_conflict_paths() {
    use crate::worker_route::{job_spec, land_answer};
    use root::{checkout::git::Commit, tooling::LAND_KIND, wire};
    use temper_protocol_worker_wire::{
        LAND_RESULT_BYTES,
        v1::{self, Record},
    };
    let limits = &v1::CEILINGS;
    let request = v1::LandRequest {
        branch: b"main".as_slice().into(),
        tip: [2; 32],
        land: v1::Land::Member(v1::LandMember {
            change: 42,
            head: [3; 32],
            message: b"Merge".as_slice().into(),
            squash: b"Squash".as_slice().into(),
            combine: v1::LandCombine::Squash,
            head_trailers: true,
            upstream: Some([4; 32]),
        }),
    };
    let spec = v1::JobSpec {
        command: Box::new([]),
        request: request.encode(limits).expect("land request"),
        refusal: false,
        result: LAND_RESULT_BYTES,
        outdated: false,
    };
    let decoded = job_spec(LAND_KIND, &spec.encode(limits).expect("job spec"), limits).expect("land assignment");
    let ask = *decoded.land.expect("typed land request");
    assert!(decoded.request.is_empty());
    assert_eq!((ask.branch, ask.tip), (request.branch, Commit::new(request.tip)));
    let wire::Land::Member { member, upstream } = ask.land else { panic!("member request") };
    assert_eq!((member.number, member.head), (42, Commit::new([3; 32])));
    assert_eq!((member.message.as_ref(), member.squash_message.as_ref()), (b"Merge".as_slice(), b"Squash".as_slice()));
    assert!(member.squash && member.head_trailers);
    assert_eq!(upstream, Some(Commit::new([4; 32])));
    let commit = v1::LandRequest {
        branch: b"main".as_slice().into(),
        tip: [2; 32],
        land: v1::Land::Commit(v1::Commit { commit: [8; 32] }),
    };
    let spec = v1::JobSpec { request: commit.encode(limits).expect("commit request"), ..spec };
    let bytes = spec.encode(limits).expect("job spec");
    let decoded = job_spec(LAND_KIND, &bytes, limits).expect("commit assignment");
    assert_eq!(decoded.land.expect("typed land request").land, wire::Land::Commit { commit: Commit::new([8; 32]) });
    let with_command = v1::JobSpec { command: b".temper/hooks/merge".as_slice().into(), ..spec };
    assert_eq!(
        job_spec(LAND_KIND, &with_command.encode(limits).expect("envelope"), limits).unwrap_err(),
        wire::Undecodable
    );

    let files =
        Box::new([Box::from([b'a'; 4096].as_slice()), Box::from([b'b'; 4083].as_slice()), b"more".as_slice().into()]);
    let bytes = land_answer(wire::LandAnswer::Conflict { files }, limits).expect("bounded land conflict");
    assert_eq!(u32::try_from(bytes.len()).expect("bounded result"), LAND_RESULT_BYTES);
    let v1::LandAnswer::Conflict(paths) =
        v1::LandAnswer::decode(limits, &mut skein_lib::Reader::new(&bytes)).expect("land answer")
    else {
        panic!("typed conflict answer");
    };
    assert_eq!(paths.files.len(), 2);
    assert_eq!(paths.files.get(0).expect("first path").as_ref(), &[b'a'; 4096]);
    assert_eq!(paths.files.get(1).expect("second path").as_ref(), &[b'b'; 4083]);
}

#[test]
fn a_warm_spec_decodes_one_bounded_envelope_and_one_typed_request() {
    use root::{tooling::WARM_KIND, wire};
    use temper_protocol_worker_wire::{
        WARM_RESULT_BYTES, WARM_SPEC_BYTES,
        v1::{self, Record},
        warm_spec,
    };
    let limits = &v1::CEILINGS;
    let kind = JobKind(WARM_KIND);
    let ask =
        v1::WarmRequest { repository: b"app".as_slice().into(), branch: b"main".as_slice().into(), head: [23; 32] };
    let bytes = warm_spec(&ask, limits).expect("warm spec");
    let decode = |bytes| crate::worker_route::job_spec(kind, bytes, limits);
    let spec = decode(&bytes).expect("warm assignment");
    assert!(spec.command.is_empty() && spec.request.is_empty());
    assert_eq!(spec.result, WARM_RESULT_BYTES);
    assert_eq!(
        *spec.warm.expect("typed warm request"),
        wire::WarmRequest { repository: ask.repository.clone(), branch: ask.branch.clone(), head: ask.head }
    );

    let trailing = skein_lib::bytes::concat(&[&bytes, b"!"]);
    assert_eq!(decode(&trailing), Err(wire::Undecodable));
    let mut envelope = v1::JobSpec::decode(limits, &mut skein_lib::Reader::new(&bytes)).expect("wire envelope");
    envelope.request = skein_lib::bytes::concat(&[&envelope.request, b"!"]);
    let trailing_request = envelope.encode(limits).expect("envelope with a request suffix");
    assert_eq!(decode(&trailing_request), Err(wire::Undecodable));

    envelope.request = ask.encode(limits).expect("valid request");
    let bound = usize::try_from(WARM_SPEC_BYTES).expect("spec bound");
    let framing = envelope.encode(limits).expect("empty command").len();
    // The domain validates the empty command; the protocol rejects an oversized envelope independently.
    let padding = [b'x'; 4096];
    envelope.command = padding.get(..bound - framing).expect("padding up to the bound").into();
    let at = envelope.encode(limits).expect("exact bound");
    assert_eq!(at.len(), bound);
    assert_eq!(decode(&at).expect("envelope at the wire bound").command, envelope.command);
    envelope.command = padding.get(..bound - framing + 1).expect("padding one byte past the bound").into();
    let past = envelope.encode(limits).expect("one byte past kind bound");
    assert_eq!(past.len(), bound + 1);
    assert_eq!(decode(&past), Err(wire::Undecodable));
}

#[test]
fn a_warm_result_is_returned_to_the_root_under_its_owner() {
    use root::{warm, wire::WarmEnd};
    use temper_protocol_worker_wire::{
        WARM_RESULT_BYTES,
        v1::{self, Record},
    };
    let mut stand = fixtures::warm_worker();
    let worker = &mut stand.worker;
    for (end, expected) in [
        (WarmEnd::Warmed { head: [23; 32] }, v1::WarmEnd::Warmed(v1::WarmedHead { head: [23; 32] })),
        (WarmEnd::NoHook, v1::WarmEnd::NoHook),
    ] {
        worker.route(root::Request::Warm { owner: JOB, op: warm::Request::Encode(end) });
        let Some(root::Event::Warm { owner, event: warm::Event::Encoded(bytes) }) = worker.events.pop() else {
            panic!("a warm result")
        };
        assert_eq!(owner, JOB);
        assert!(bytes.len() <= usize::try_from(WARM_RESULT_BYTES).expect("result bound"));
        let mut reader = skein_lib::Reader::new(&bytes);
        assert_eq!(v1::WarmResult::decode(&v1::CEILINGS, &mut reader).expect("warm result").end, expected);
        assert!(reader.is_empty());
        assert!(worker.events.is_empty());
    }
}

#[test]
fn a_warm_note_reaches_the_workers_operator_queue() {
    use root::{checkout::git::Commit, warm};
    let mut stand = fixtures::warm_worker();
    let worker = &mut stand.worker;
    while worker.notes().pop().is_some() {}
    let make_note = || {
        Box::new(warm::Note {
            base: Token::new(7),
            remote: b"forge/team/app.git".as_slice().into(),
            from: Some(Commit::new([2; 32])),
            to: Commit::new([3; 32]),
            before: Box::new([]),
            hook: Some(skein_lib::Duration::from_secs(3)),
            after: Box::new([]),
            cut: None,
            outcome: warm::Outcome::Warmed,
        })
    };
    worker.route(root::Request::WarmNote(make_note()));
    assert_eq!(worker.notes().pop(), Some(crate::worker_alone::Note::Warm(make_note())));
    assert!(worker.notes().is_empty());
}
