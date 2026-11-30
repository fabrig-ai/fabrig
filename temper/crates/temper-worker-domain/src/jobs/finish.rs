//! A finish job checks an offered tree and can push only that commit, under
//! the assigned lease (temper/docs/design/domain/copies/offers.md, 4).
//! Its checkout stays held until the hook and any git operation have drained.

use alloc::boxed::Box;
use skein_lib::{Decimal, Duration, Env, Queue, Time, Token, bytes};

use crate::checkout::git::{Commit, Done, Fault, Op, Place};
use crate::wire::{self, FinishAnswer};
use crate::{Domain, Limits, Request, host, route, tooling, workspace};

#[derive(Debug)]
pub(super) struct Finish {
    hook: bool,
    commit: Commit,
    repository: Box<[u8]>,
    git: Option<Box<[u8]>>,
    push: Option<Target>,
    active: Option<Active>,
}

#[derive(Debug)]
struct Target {
    branch: Box<[u8]>,
    expected: Commit,
    remote: Box<[u8]>,
    identity: u32,
    account: Option<u64>,
}

#[derive(Debug)]
struct Active {
    hold: Token,
    at: Place,
    deadline: Time,
    phase: Phase,
    stopped: bool,
}

#[derive(Debug)]
enum Phase {
    Hook(Option<tooling::End>),
    Scan(Option<FinishAnswer>),
    Push,
    Encode,
}

pub(super) fn admit(spec: &wire::JobSpec, items: &wire::Workspace) -> Result<Finish, &'static [u8]> {
    let Some(ask) = spec.finish else { return Err(b"finish request") };
    let [repository] = items.repositories.as_ref() else { return Err(b"finish needs exactly one repository") };
    let wire::Start::Commit { commit } = repository.start else { return Err(b"finish needs a commit start") };
    let wire::Access::Writable { push, expected, pin: Some(_), .. } = &repository.access else {
        return Err(b"finish needs a writable repository with a pinned base");
    };
    let command = spec.command.as_ref();
    if spec.fallback.is_some()
        || !(command == tooling::FINISH_HOOK
            || tooling::hook_path(command) == Some((repository.name.as_ref(), tooling::FINISH_HOOK))
            || (command.is_empty() && !ask.hook))
    {
        return Err(b"finish hook path");
    }
    let push = if ask.push {
        let Some(expected) = *expected else { return Err(b"finish push needs an expected head") };
        if repository.admit {
            return Err(b"finish push needs the job's branch lease, not push admission");
        }
        Some(Target {
            branch: push.clone(),
            expected: Commit::new(expected),
            remote: repository.remote.clone(),
            identity: repository.identity,
            account: repository.account,
        })
    } else {
        None
    };
    Ok(Finish {
        hook: ask.hook,
        commit: Commit::new(commit),
        repository: repository.name.clone(),
        git: repository.git.clone(),
        push,
        active: None,
    })
}

fn get(domain: &mut Domain, owner: Token) -> Option<&mut Finish> {
    let hosting = domain.host.hosting(owner)?;
    domain.job_specs.get_mut(&(hosting.run, hosting.attempt))?.finish.as_mut()
}

pub(super) fn run(
    domain: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    workspace: Token,
    deadline: Duration,
    ceiling: u32,
    out: &mut Queue<Request>,
) {
    let (directory, _) = workspace::job_directory(domain, workspace);
    let hold = workspace::job_hold(domain, workspace);
    let finish = get(domain, owner).expect("admitted finish job");
    let at = Place { workspace: directory, repository: finish.repository.clone(), git: finish.git.clone() };
    finish.active =
        Some(Active { hold, at, deadline: env.now.saturating_add(deadline), phase: Phase::Hook(None), stopped: false });
    if deadline == Duration::ZERO {
        end(domain, env, owner, Some(host::JobEnd::Deadline));
    } else if finish.hook {
        let number = Decimal::of(directory.raw());
        let path = bytes::concat(&[b"workspaces/", number.as_bytes(), b"/", &finish.repository]);
        super::step(
            domain,
            env,
            tooling::Event::Run {
                owner,
                kind: tooling::FINISH_KIND,
                spec: tooling::Spec {
                    command: tooling::FINISH_HOOK.into(),
                    request: Box::new([]),
                    refusal: false,
                    result: 0,
                    outdated: false,
                    hooks: tooling::Hooks::new(None, ceiling),
                },
                deadline,
                directory: path,
            },
        );
    } else {
        route::host_step(domain, env, host::Event::Job(host::FromJob::Started { owner }));
        passed(domain, env, owner, out);
    }
}

/// Wait for Gone before inspecting files or spending the lease.
pub(super) fn hook_end(domain: &mut Domain, owner: Token, end: tooling::End) -> Option<tooling::End> {
    let Some(finish) = get(domain, owner) else { return Some(end) };
    let active = finish.active.as_mut().expect("running finish job");
    let Phase::Hook(exit) = &mut active.phase else { unreachable!("only the hook uses the command runner") };
    *exit = Some(end);
    None
}

pub(super) fn hook_gone(domain: &mut Domain, env: &Env<Limits>, owner: Token, out: &mut Queue<Request>) -> bool {
    let Some(finish) = get(domain, owner) else { return false };
    let active = finish.active.as_mut().expect("running finish job");
    let Phase::Hook(exit) = &mut active.phase else { unreachable!("the hook goes once") };
    if active.stopped {
        end(domain, env, owner, None);
        return true;
    }
    let exit = exit.take().expect("a drained check reported its exit");
    if active.deadline <= env.now {
        end(domain, env, owner, Some(host::JobEnd::Deadline));
        return true;
    }
    let refused = match exit {
        tooling::End::Checked { exit: tooling::Exit::Code(0), .. } => None,
        tooling::End::Checked { exit: tooling::Exit::NotRun | tooling::Exit::Absent, tail, cut } => {
            let output =
                if tail.starts_with(b"hook `") { tail } else { tooling::hook_failure(tooling::FINISH_HOOK, &tail) };
            encode(finish, owner, FinishAnswer::Refused { output, cut }, out);
            return true;
        }
        tooling::End::Checked { tail, cut, .. } => Some(FinishAnswer::Refused { output: hook_output(tail), cut }),
        tooling::End::Deadline => {
            end(domain, env, owner, Some(host::JobEnd::Deadline));
            return true;
        }
        tooling::End::Failed { detail } => {
            end(domain, env, owner, Some(host::JobEnd::Failed { detail }));
            return true;
        }
        tooling::End::Finished { .. } | tooling::End::Absent => unreachable!("a finish hook produces a check exit"),
    };
    active.phase = Phase::Scan(refused);
    out.push(Request::Io {
        owner: active.hold,
        op: Op::Tracked { at: active.at.clone(), commit: finish.commit },
        deadline: active.deadline,
    });
    true
}

fn hook_output(tail: Box<[u8]>) -> Box<[u8]> {
    if tail.is_empty() { tooling::hook_failure(tooling::FINISH_HOOK, b"did not pass") } else { tail }
}

fn passed(domain: &mut Domain, env: &Env<Limits>, owner: Token, out: &mut Queue<Request>) {
    let finish = get(domain, owner).expect("running finish job");
    let active = finish.active.as_mut().expect("running finish job");
    match &finish.push {
        Some(target) if active.deadline > env.now => {
            active.phase = Phase::Push;
            out.push(Request::Io {
                owner: active.hold,
                op: Op::PushLeased {
                    at: active.at.clone(),
                    commit: finish.commit,
                    branch: target.branch.clone(),
                    expected: target.expected,
                    remote: target.remote.clone(),
                    identity: target.identity,
                    account: target.account,
                },
                deadline: active.deadline,
            });
        }
        Some(_) => end(domain, env, owner, Some(host::JobEnd::Deadline)),
        None => encode(finish, owner, FinishAnswer::Passed { commit: None }, out),
    }
}

pub(crate) fn git_owner(domain: &Domain, hold: Token) -> Option<Token> {
    let owner = workspace::hold_owner(domain, hold)?;
    let hosting = domain.host.hosting(owner)?;
    let finish = domain.job_specs.get(&(hosting.run, hosting.attempt))?.finish.as_ref()?;
    let active = finish.active.as_ref()?;
    assert_eq!(active.hold, hold, "the finish operation borrows its own checkout hold");
    match active.phase {
        Phase::Scan(_) | Phase::Push => Some(owner),
        Phase::Hook(_) | Phase::Encode => None,
    }
}

pub(crate) fn git_done(domain: &mut Domain, env: &Env<Limits>, owner: Token, done: Done, out: &mut Queue<Request>) {
    let finish = get(domain, owner).expect("pending finish operation");
    let active = finish.active.as_mut().expect("pending finish operation");
    if active.stopped {
        end(domain, env, owner, None);
        return;
    }
    let answer = match done {
        Done::Paths { files, .. } => {
            let Phase::Scan(refused) = &mut active.phase else { unreachable!("the tracked scan returns paths") };
            if files.is_empty() {
                match refused.take() {
                    Some(refusal) => refusal,
                    None => return passed(domain, env, owner, out),
                }
            } else {
                FinishAnswer::Changed { files }
            }
        }
        Done::Rejected | Done::Succeeded => {
            let Phase::Push = active.phase else { unreachable!("only the leased push has push terminals") };
            if done == Done::Rejected {
                FinishAnswer::Stale
            } else {
                FinishAnswer::Passed { commit: Some(finish.commit.raw()) }
            }
        }
        Done::Failed { fault } => return git_failed(domain, env, owner, fault, b""),
        Done::FailedWithOutput { fault, diagnostic } => {
            return git_failed(domain, env, owner, fault, diagnostic.output());
        }
        Done::ParentUnreachable { .. }
        | Done::DocumentFiles { .. }
        | Done::InvalidDocuments(_)
        | Done::Results { .. }
        | Done::Looked { .. }
        | Done::IsAncestor { .. }
        | Done::Message { .. }
        | Done::Brings { .. }
        | Done::Merged
        | Done::Conflicted { .. }
        | Done::Replayed { .. }
        | Done::FinishHook { .. }
        | Done::Fetched { .. }
        | Done::Committed { .. }
        | Done::Unchanged
        | Done::Exists => {
            unreachable!("the finish operations have their own terminals")
        }
    };
    encode(finish, owner, answer, out);
}

fn git_failed(domain: &mut Domain, env: &Env<Limits>, owner: Token, fault: Fault, tail: &[u8]) {
    let failed = if fault == Fault::TimedOut {
        host::JobEnd::Deadline
    } else {
        let separator = if tail.is_empty() { b"".as_slice() } else { b": " };
        host::JobEnd::Failed { detail: bytes::concat(&[b"finish git: ", fault.name(), separator, tail]) }
    };
    end(domain, env, owner, Some(failed));
}

fn encode(finish: &mut Finish, owner: Token, answer: FinishAnswer, out: &mut Queue<Request>) {
    finish.active.as_mut().expect("active finish job").phase = Phase::Encode;
    out.push(Request::EncodeFinish { owner, answer });
}

pub(crate) fn encoded(domain: &mut Domain, env: &Env<Limits>, owner: Token, result: Option<Box<[u8]>>) {
    let Some(finish) = get(domain, owner) else { return };
    let active = finish.active.as_ref().expect("encoding a finish answer");
    let Phase::Encode = active.phase else { return };
    let end_value = if active.stopped {
        None
    } else {
        Some(match result {
            Some(result) => host::JobEnd::Finished { result, delivery: None },
            None => {
                host::JobEnd::Failed { detail: b"could not encode finish answer within its bound".as_slice().into() }
            }
        })
    };
    end(domain, env, owner, end_value);
}

pub(crate) fn stop(domain: &mut Domain, env: &Env<Limits>, owner: Token, out: &mut Queue<Request>) -> bool {
    let Some(finish) = get(domain, owner) else { return false };
    let Some(active) = &mut finish.active else { return true };
    active.stopped = true;
    match active.phase {
        Phase::Hook(_) => super::step(domain, env, tooling::Event::Stop { owner }),
        Phase::Scan(_) | Phase::Push => out.push(Request::CancelIo { owner: active.hold }),
        Phase::Encode => {}
    }
    true
}

fn end(domain: &mut Domain, env: &Env<Limits>, owner: Token, ending: Option<host::JobEnd>) {
    domain.jobs.remove(&owner);
    if let Some(end) = ending {
        route::host_step(domain, env, host::Event::Job(host::FromJob::Ended { owner, end }));
    }
    route::host_step(domain, env, host::Event::Job(host::FromJob::Gone { owner, detail: Box::new([]) }));
}
