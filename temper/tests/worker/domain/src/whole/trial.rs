//! A fake hook beside the real worker, checkout and host (temper/docs/design/domain/worker/jobs.md, 2, kind 9).

use jig_domain_link::{JobBound, OutputEnding};
use skein_lib::{Duration, Time, Token, Wall};
use temper_worker_checkout_world::translate;
use temper_worker_domain::{Event, ProcessOutput, host, tooling, trial, wire};

use super::jobs::World;

const RUN: Token = Token::new(81);
const ATTEMPT: Token = Token::new(13);
const REMOTE: &[u8] = b"org/jobs";
const SOURCE: &[u8] = b"main checks";
const IDS: &[&[u8]] = &[b"tests::foo", b"./verbatim ID", b"-bar"];
const MISSING: &[u8] = b"hook `.temper/hooks/trial`: missing";
const REFUSED: &[u8] = b"hook `.temper/hooks/trial`: not executable";
const MINUTE: Duration = Duration::from_secs(60);
const ENCODED: &[u8] = b"encoded trial result";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Case {
    Done,
    Failed,
    Unrun,
    Missing,
    Refused,
    TimedOut,
    Time,
}

/// The trial declaration in jobs.md, 1 and 2, using the worker's one-day hook ceiling.
pub(super) fn declaration() -> (tooling::Kind, temper_worker_domain::Limits) {
    let bound =
        JobBound { kind: tooling::TRIAL_KIND, spec: 65_536, result: 4_096, deadline: Duration::from_secs(86_400) };
    let mut limits = crate::limits();
    limits.tooling.file_bytes = bound.spec;
    (tooling::Kind { bound, verb: b"trial".as_slice().into(), delivers: false }, limits)
}

/// The fake reports the hook check, one terminal per process, and the encoding.
/// The test holds the trial state, hosting and checkout to their contracts.
pub fn run(seed: u64, case: Case) -> Result<(), String> {
    let (kind, limits) = declaration();
    let bound = kind.bound;
    let mut world = World::new(seed, kind, limits);
    let pinned = if case == Case::Missing {
        world.forge.branch(REMOTE, b"main").expect("base branch")
    } else {
        world.forge.advance(REMOTE, b"main", trial::HOOK, b"pinned hook\n")
    };
    world.forge.advance(REMOTE, b"main", trial::HOOK, b"later hook\n");
    world.event(Event::Ready)?;
    assert_eq!(world.report.kinds.as_ref(), [bound]);
    let ceiling = if case == Case::Time { 90 } else { 3600 };
    assign(&mut world, pinned, ceiling)?;
    let (owner, request) = world.trials.pop_front().expect("job finds its hook");
    let workspace = world.workspace.expect("trial checkout prepared");
    let path = format!("workspaces/{}/work", workspace.raw()).into_bytes();
    assert_eq!(
        request,
        trial::Request::Find { directory: path.clone().into(), ceiling, deadline: at(u64::from(ceiling)) }
    );
    let hook = [translate::dir(workspace).as_slice(), b"/work/", trial::HOOK].concat();
    assert_eq!(world.disk.content(&hook), if case == Case::Missing { None } else { Some(b"pinned hook\n".as_slice()) });
    assert!(!world.disk.exists(&[translate::dir(workspace).as_slice(), b"/home"].concat()));

    let answer = match case {
        Case::Missing | Case::Refused => {
            let words = if case == Case::Missing { MISSING } else { REFUSED };
            worker(&mut world, owner, trial::Event::NotFound { words: words.into() })?;
            wire::TrialResult { passed: 0, cpu_ms: 0, end: wire::TrialEnd::Unrun { words: words.into() } }
        }
        Case::Done | Case::Failed | Case::Unrun | Case::TimedOut | Case::Time => {
            run_trials(&mut world, owner, &path, case)?
        }
    };
    assert_eq!(world.trials.pop_front(), Some((owner, trial::Request::Encode(answer))));
    assert!(world.trials.is_empty(), "the job stops without an extra spawn");
    assert!(world.report.answer.is_none(), "the wire answer must be encoded first");
    worker(&mut world, owner, trial::Event::Encoded(ENCODED.into()))?;
    assert_eq!(
        world.report.answer,
        Some(host::JobEnding::Finished { result: ENCODED.into(), work: host::Work { left: None, saved: None } })
    );
    assert_eq!(world.report.pushes, 0);
    assert!(world.operations.is_empty(), "a built-in trial uses no tooling request or result files");
    assert_eq!(world.domain.workspaces(), 0);
    world.event(Event::Link(host::LinkDown::Acknowledge { run: RUN, attempt: ATTEMPT }))?;
    assert_eq!(world.domain.kept_answers(), 0);
    world.event(Event::Shutdown { drain: true })?;
    assert_eq!(world.stops, 1);
    Ok(())
}

fn at(seconds: u64) -> Time {
    Time::ZERO.saturating_add(Duration::from_secs(seconds))
}

fn assign(world: &mut World, pinned: u64, ceiling: u32) -> Result<(), String> {
    world.event(Event::AssignJob {
        job: host::JobAssignment {
            run: RUN,
            attempt: ATTEMPT,
            kind: tooling::TRIAL_KIND,
            spec: b"encoded spec".as_slice().into(),
            deadline: Duration::from_secs(u64::from(ceiling)),
            grants: Box::new([]),
            workspace: Some(host::Workspace { workstream: 81, items: Token::new(0) }),
        },
        items: Ok(wire::Workspace {
            confined: false,
            files: None,
            documents: None,
            rerun: None,
            hook_timeout_max_seconds: ceiling,
            repositories: Box::new([wire::Repository {
                copy: false,
                qualified: None,
                admit: false,
                tag: 0,
                name: b"work".as_slice().into(),
                remote: REMOTE.into(),
                save: None,
                git: None,
                start: wire::Start::Commit { commit: translate::commit(pinned).raw() },
                access: wire::Access::ReadOnly,
                identity: 7,
                account: None,
            }]),
        }),
        spec: Ok(wire::JobSpec {
            finish: None,
            write: None,
            command: Box::new([]),
            request: Box::new([]),
            refusal: false,
            result: 4_096,
            outdated: false,
            land: None,
            warm: None,
            trial: Some(Box::new(wire::TrialRequest {
                project: 7,
                number: 8,
                claim: 9,
                source: SOURCE.into(),
                ids: IDS.iter().map(|id| (*id).into()).collect(),
                trials: 5,
            })),
        }),
    })
}

fn worker(world: &mut World, owner: Token, event: trial::Event) -> Result<(), String> {
    world.event(Event::Trial { owner, event })
}

fn run_trials(world: &mut World, owner: Token, path: &[u8], case: Case) -> Result<wire::TrialResult, String> {
    let (count, time) = match case {
        Case::Done => (5_u32, Duration::from_secs(600)),
        Case::Failed => (3, MINUTE),
        Case::TimedOut => (1, Duration::from_secs(2)),
        Case::Time | Case::Unrun => (1, MINUTE),
        Case::Missing | Case::Refused => unreachable!("no process"),
    };
    worker(world, owner, trial::Event::Found { time })?;
    for number in 1..=count {
        let spawn = at(if case == Case::Time { 0 } else { u64::from(number - 1) });
        let (asked, request) = world.trials.pop_front().expect("one fresh run per trial");
        let args = requested(request, path, spawn.saturating_add(time));
        assert_eq!(args.iter().map(AsRef::as_ref).collect::<Vec<&[u8]>>(), [SOURCE, IDS[0], IDS[1], IDS[2]]);
        assert_eq!(asked, owner);
        assert!(world.trials.is_empty(), "trials cannot overlap");
        let exit = match case {
            Case::Failed if number == count => tooling::Exit::Code(1),
            Case::Unrun => tooling::Exit::Code(3),
            Case::TimedOut => tooling::Exit::Time,
            _ => tooling::Exit::Code(0),
        };
        let output = match exit {
            tooling::Exit::Code(1) => [b"ignored".as_slice(), &vec![b'x'; 2047], b"!"].concat(),
            tooling::Exit::Code(3) => [b"different line\n".as_slice(), &vec![b'y'; 516], b"!\r\n"].concat(),
            tooling::Exit::Time => vec![b't'; 3000],
            _ => Vec::new(),
        };
        let ending = match exit {
            tooling::Exit::Code(code) => OutputEnding::Exited { code },
            tooling::Exit::Time => OutputEnding::Deadline,
            _ => unreachable!("the fake has a definite exit"),
        };
        world.event(Event::JobOutput {
            owner,
            event: ProcessOutput::Began { label: b"trial hook".as_slice().into(), wall: Wall::EPOCH },
        })?;
        let finish = match case {
            Case::Time => at(31), // With 59 s left, a 60-second trial no longer fits.
            Case::TimedOut => at(2),
            _ => at(u64::from(number)),
        };
        world.clock(finish)?;
        world.event(Event::JobOutput { owner, event: ProcessOutput::Ended { ending, wall: Wall::EPOCH } })?;
        let cpu = Duration::from_nanos(u64::from(number) * 1_100_000);
        worker(world, owner, trial::Event::Exited { exit, output: output.into(), cpu })?;
    }
    let got = match case {
        Case::Done => wire::TrialResult { passed: 5, cpu_ms: 16, end: wire::TrialEnd::Done },
        Case::Failed => wire::TrialResult {
            passed: 2,
            cpu_ms: 6,
            end: wire::TrialEnd::Failed { trial: 3, log: [&vec![b'x'; 2047], b"!".as_slice()].concat().into() },
        },
        Case::Unrun => wire::TrialResult {
            passed: 0,
            cpu_ms: 1,
            end: wire::TrialEnd::Unrun { words: [&vec![b'y'; 511], b"!".as_slice()].concat().into() },
        },
        Case::TimedOut => {
            let suffix = b"\nhook `.temper/hooks/trial`: ran past its 2 s";
            let log = [&vec![b't'; 2048 - suffix.len()], suffix.as_slice()].concat();
            wire::TrialResult { passed: 0, cpu_ms: 1, end: wire::TrialEnd::Failed { trial: 1, log: log.into() } }
        }
        Case::Time => wire::TrialResult { passed: 1, cpu_ms: 1, end: wire::TrialEnd::Time },
        Case::Missing | Case::Refused => unreachable!("no process"),
    };
    Ok(got)
}

fn requested(request: trial::Request, path: &[u8], at: Time) -> Vec<Box<[u8]>> {
    let trial::Request::Spawn { directory, args, deadline } = request else {
        panic!("expected a fresh trial: {request:?}")
    };
    assert_eq!(directory.as_ref(), path);
    assert_eq!(deadline, at);
    args.into_vec()
}
