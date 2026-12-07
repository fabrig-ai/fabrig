//! One read-only checkout, one process at a time (temper/docs/design/domain/worker/jobs.md, 2, kind 9).
//! The checkout stays held while discovery or a process drains, including at cancellation.

use alloc::boxed::Box;
use skein_lib::{Decimal, Duration, Env, List, Queue, Time, Token, bytes};

use crate::wire::{self, TrialEnd, TrialRequest, TrialResult};
use crate::{Domain, Limits, Request as Out, host, route, tooling, workspace};

pub const HOOK: &[u8] = b".temper/hooks/trial";
pub const LOG_BYTES: u32 = 2048;
const WORDS_BYTES: u32 = 512;

#[derive(PartialEq, Eq, Debug)]
pub enum Request {
    /// Check the hook and read its time before any trial runs.
    Find { directory: Box<[u8]>, deadline: Time, ceiling: u32 },
    /// A fresh process in the repository, with the exact source and ids as arguments.
    Spawn { directory: Box<[u8]>, args: Box<[Box<[u8]>]>, deadline: Time },
    /// Cancel discovery or kill the current process group, then await its terminal.
    Stop,
    /// Encode the typed result before giving it to the hub.
    Encode(TrialResult),
}

#[derive(PartialEq, Eq, Debug)]
pub enum Event {
    Found {
        time: Duration,
    },
    NotFound {
        words: Box<[u8]>,
    },
    /// Discovery was stopped before it could run anything.
    FindStopped,
    /// The process (if any), both pipes, and the accounting have all settled.
    Exited {
        exit: tooling::Exit,
        output: Box<[u8]>,
        cpu: Duration,
    },
    Encoded(Box<[u8]>),
}

#[derive(Debug)]
pub(super) struct Trial {
    repository: Box<[u8]>,
    request: Box<TrialRequest>,
    active: Option<Active>,
}

#[derive(Debug)]
struct Active {
    directory: Box<[u8]>,
    phase: Phase,
    deadline: Time,
    time: Duration,
    passed: u32,
    cpu: Duration,
    stopped: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Phase {
    Find,
    Running,
    Encode,
    Ended,
}

pub(super) fn stage(
    job: &host::JobAssignment,
    spec: &mut wire::JobSpec,
    items: &wire::Workspace,
) -> Result<Option<Trial>, &'static [u8]> {
    if job.kind != tooling::TRIAL_KIND {
        return Ok(None);
    }
    if job.deadline > Duration::from_secs(u64::from(items.hook_timeout_max_seconds)) {
        return Err(b"trial deadline is past the project's hook ceiling");
    }
    Ok(Some(admit(spec, items)?))
}

fn admit(spec: &mut wire::JobSpec, items: &wire::Workspace) -> Result<Trial, &'static [u8]> {
    if !spec.command.is_empty() {
        return Err(b"trial command");
    }
    let request = spec.trial.take().ok_or(b"trial request".as_slice())?;
    let [repository] = items.repositories.as_ref() else { return Err(b"trial needs exactly one repository") };
    match repository.start {
        wire::Start::Commit { .. } => {}
        wire::Start::Merged { .. }
        | wire::Start::Merge { .. }
        | wire::Start::Replay { .. }
        | wire::Start::Base { .. }
        | wire::Start::Branch { .. }
        | wire::Start::Saved { .. } => {
            return Err(b"trial needs a commit start");
        }
    }
    if repository.access != wire::Access::ReadOnly || repository.save.is_some() || repository.admit || repository.copy {
        return Err(b"trial needs a plain read-only repository");
    }
    Ok(Trial { repository: repository.name.clone(), request, active: None })
}

fn get(domain: &mut Domain, owner: Token) -> Option<&mut Trial> {
    let hosting = domain.host.hosting(owner)?;
    domain.job_specs.get_mut(&(hosting.run, hosting.attempt))?.trial.as_mut()
}

pub(super) fn run(domain: &mut Domain, env: &Env<Limits>, owner: Token, workspace: Token, out: &mut Queue<Out>) {
    let (directory, _) = workspace::job_directory(domain, workspace);
    let hosting = domain.host.hosting(owner).expect("an admitted trial is hosted");
    let spec = domain.job_specs.get_mut(&(hosting.run, hosting.attempt)).expect("the staged trial spec");
    let trial = spec.trial.as_mut().expect("an admitted trial job");
    let number = Decimal::of(directory.raw());
    let directory = bytes::concat(&[b"workspaces/", number.as_bytes(), b"/", &trial.repository]);
    let deadline = spec.attempt_deadline;
    trial.active = Some(Active {
        directory: directory.clone(),
        phase: Phase::Find,
        deadline,
        time: Duration::ZERO,
        passed: 0,
        cpu: Duration::ZERO,
        stopped: false,
    });
    if trial.request.trials == 0 {
        encode(trial.active.as_mut().expect("running trial job"), owner, TrialEnd::Done, out);
    } else {
        send(out, owner, Request::Find { directory, deadline, ceiling: spec.ceiling });
    }
    route::host_step(domain, env, host::Event::Job(host::FromJob::Started { owner }));
}

pub(crate) fn event(domain: &mut Domain, env: &Env<Limits>, owner: Token, event: Event, out: &mut Queue<Out>) {
    let Some(trial) = get(domain, owner) else { return };
    let Some(active) = &mut trial.active else { return };
    match event {
        Event::Found { time } if active.phase == Phase::Find => {
            active.time = time;
            if active.stopped {
                end(domain, env, owner, None);
            } else {
                next(active, &trial.request, env.now, owner, out);
            }
        }
        Event::NotFound { words } if active.phase == Phase::Find => {
            if active.stopped {
                end(domain, env, owner, None);
            } else {
                encode(active, owner, TrialEnd::Unrun { words: tail(&words, WORDS_BYTES).into() }, out);
            }
        }
        Event::FindStopped if active.phase == Phase::Find => {
            if active.stopped {
                end(domain, env, owner, None);
            } else {
                encode(active, owner, TrialEnd::Time, out);
            }
        }
        Event::Exited { exit, output, cpu } if active.phase == Phase::Running => {
            if active.stopped {
                end(domain, env, owner, None);
            } else {
                active.cpu = active.cpu.saturating_add(cpu);
                exited(active, &trial.request, env.now, owner, exit, &output, out);
            }
        }
        Event::Encoded(result) if active.phase == Phase::Encode => {
            let result = if active.stopped { None } else { Some(result) };
            end(domain, env, owner, result);
        }
        Event::Found { .. }
        | Event::NotFound { .. }
        | Event::FindStopped
        | Event::Exited { .. }
        | Event::Encoded(_) => {}
    }
}

fn exited(
    active: &mut Active,
    request: &TrialRequest,
    now: Time,
    owner: Token,
    exit: tooling::Exit,
    output: &[u8],
    out: &mut Queue<Out>,
) {
    let trial = active.passed.checked_add(1).expect("a running trial is at most the requested count");
    let end = match exit {
        tooling::Exit::Code(0) => {
            active.passed = trial;
            next(active, request, now, owner, out);
            return;
        }
        tooling::Exit::Code(3) => TrialEnd::Unrun { words: last_line(output).into() },
        tooling::Exit::NotRun | tooling::Exit::Absent => TrialEnd::Unrun { words: tail(output, WORDS_BYTES).into() },
        tooling::Exit::Time | tooling::Exit::Deadline => {
            let seconds = Decimal::of(active.time.as_millis() / 1000);
            let why = tooling::hook_failure(HOOK, &bytes::concat(&[b"ran past its ", seconds.as_bytes(), b" s"]));
            let log = if output.is_empty() {
                why
            } else {
                let keep =
                    LOG_BYTES.saturating_sub(u32::try_from(why.len()).expect("bounded reason")).saturating_sub(1);
                bytes::concat(&[tail(output, keep), b"\n", &why])
            };
            TrialEnd::Failed { trial, log }
        }
        tooling::Exit::Code(_) | tooling::Exit::Signal => {
            TrialEnd::Failed { trial, log: tail(output, LOG_BYTES).into() }
        }
    };
    encode(active, owner, end, out);
}

fn last_line(output: &[u8]) -> &[u8] {
    let output = output.strip_suffix(b"\n").unwrap_or(output);
    let mut start = 0;
    for (at, byte) in output.iter().enumerate() {
        if *byte == b'\n' {
            start = at.checked_add(1).expect("newline is in the slice");
        }
    }
    let line = output.get(start..).expect("last line is in the slice");
    tail(line.strip_suffix(b"\r").unwrap_or(line), WORDS_BYTES)
}

fn tail(bytes: &[u8], most: u32) -> &[u8] {
    bytes.get(bytes.len().saturating_sub(skein_lib::usize_of(most))..).expect("bounded tail")
}

fn next(active: &mut Active, request: &TrialRequest, now: Time, owner: Token, out: &mut Queue<Out>) {
    if active.passed == request.trials {
        encode(active, owner, TrialEnd::Done, out);
        return;
    }
    if active.deadline.saturating_since(now) < active.time {
        encode(active, owner, TrialEnd::Time, out);
        return;
    }
    let count = u32::try_from(request.ids.len()).expect("bounded test ids").checked_add(1).expect("ids and source");
    let mut args = List::with_capacity(count);
    args.push(request.source.clone()).expect("source slot");
    for id in &request.ids {
        args.push(id.clone()).expect("one slot per id");
    }
    active.phase = Phase::Running;
    let deadline = now.saturating_add(active.time);
    send(out, owner, Request::Spawn { directory: active.directory.clone(), args: args.into_boxed(), deadline });
}

fn encode(active: &mut Active, owner: Token, end: TrialEnd, out: &mut Queue<Out>) {
    active.phase = Phase::Encode;
    send(out, owner, Request::Encode(TrialResult { passed: active.passed, cpu_ms: active.cpu.as_millis(), end }));
}

pub(crate) fn stop(domain: &mut Domain, owner: Token, out: &mut Queue<Out>) -> bool {
    let Some(trial) = get(domain, owner) else { return false };
    if let Some(active) = &mut trial.active
        && !core::mem::replace(&mut active.stopped, true)
        && (active.phase == Phase::Find || active.phase == Phase::Running)
    {
        send(out, owner, Request::Stop);
    }
    true
}

fn end(domain: &mut Domain, env: &Env<Limits>, owner: Token, result: Option<Box<[u8]>>) {
    let trial = get(domain, owner).expect("running trial job");
    trial.active.as_mut().expect("running trial job").phase = Phase::Ended;
    if let Some(result) = result {
        let end = host::JobEnd::Finished { result, delivery: None };
        route::host_step(domain, env, host::Event::Job(host::FromJob::Ended { owner, end }));
    }
    super::output::gone(domain, env, owner, Box::new([]));
}

fn send(out: &mut Queue<Out>, owner: Token, op: Request) {
    out.push(Out::Trial { owner, op });
}
