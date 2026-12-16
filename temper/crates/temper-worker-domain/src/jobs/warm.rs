//! A warm job drives one checkout base update (temper/docs/design/domain/worker/jobs.md, 2, kind 11).
//! The hub's preparation phase covers the update, not a cache workspace. Its job phase
//! reports the result when the update ends, with the hook's output in the same attempt.

use alloc::boxed::Box;
use skein_lib::{Decimal, Duration, Env, List, Queue, Time, Token, bytes};

use crate::checkout::{self, Refusal, WarmHook, WarmSpec, bases, git::Commit};
use crate::{Domain, Limits, Request as Out, host, route, tooling, wire, workspace};

pub const HOOK: &[u8] = b".temper/hooks/warm";
pub const UPDATE_SECONDS: u64 = 3600;
const PLACE_MARGIN: Duration = Duration::from_secs(600);

#[derive(PartialEq, Eq, Debug)]
pub enum Request {
    Find {
        directory: Box<[u8]>,
        deadline: Time,
        ceiling: u32,
    },
    Spawn {
        directory: Box<[u8]>,
        args: Box<[Box<[u8]>]>,
        deadline: Time,
    },
    /// Cancel discovery or kill the process group, then await the terminal.
    Stop,
    Encode(wire::WarmEnd),
}

#[derive(PartialEq, Eq, Debug)]
pub enum Event {
    Found {
        time: Duration,
        cut: Option<Cut>,
    },
    NotFound {
        words: Box<[u8]>,
    },
    FindStopped,
    /// The process and its pipes are gone.
    Exited {
        exit: tooling::Exit,
        signal: Option<u32>,
        output: Box<[u8]>,
    },
    Encoded(Box<[u8]>),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cut {
    pub asked: u32,
    pub ceiling: u32,
}

/// The update's one operator line, in step order (temper/docs/design/domain/worker/bases.md, 6).
#[derive(PartialEq, Eq, Debug)]
pub struct Note {
    pub base: Token,
    pub remote: Box<[u8]>,
    pub from: Option<Commit>,
    pub to: Commit,
    pub before: Box<[bases::Took]>,
    pub hook: Option<Duration>,
    pub after: Box<[bases::Took]>,
    pub cut: Option<Cut>,
    pub outcome: Outcome,
}

#[derive(PartialEq, Eq, Debug)]
pub enum Outcome {
    Warmed,
    NoHook,
    Failed { detail: Box<[u8]> },
}

#[derive(Debug)]
pub(super) struct Job {
    spec: Option<WarmSpec>,
    active: Option<Active>,
}

#[derive(Debug)]
struct Active {
    owner: Token,
    client: Token,
    phase: Phase,
    deadline: Time,
    ceiling: u32,
    stopped: Option<Stop>,
    note: Option<Note>,
}

#[derive(Debug)]
enum Phase {
    Updating { hold: Option<Token> },
    Finding { hold: Token, directory: Box<[u8]> },
    Hook { hold: Token, started: Time, time: Duration },
    Placing { hold: Token, failed: Option<Box<[u8]>> },
    Encoding,
    Reporting(host::JobEnd),
    Ended,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stop {
    Cancelled,
    Deadline,
}

impl Stop {
    const fn words(self) -> &'static [u8] {
        match self {
            Self::Cancelled => b"cancelled",
            Self::Deadline => b"job deadline passed",
        }
    }
}

pub(super) fn stage(spec: &mut wire::JobSpec, items: &wire::Workspace) -> Result<Box<Job>, &'static [u8]> {
    if !spec.command.is_empty() {
        return Err(b"warm command must be empty");
    }
    let ask = spec.warm.take().ok_or(b"warm request".as_slice())?;
    let [repository] = items.repositories.as_ref() else { return Err(b"warm needs exactly one repository") };
    if repository.name != ask.repository {
        return Err(b"warm repository name differs from the request");
    }
    if repository.access != wire::Access::ReadOnly {
        return Err(b"warm needs a read-only repository");
    }
    if repository.start != (wire::Start::Commit { commit: ask.head }) {
        return Err(b"warm needs the requested head as a commit start");
    }
    if repository.save.is_some() {
        return Err(b"warm does not take saved work");
    }
    if repository.admit {
        return Err(b"warm does not take admission");
    }
    if repository.copy {
        return Err(b"warm does not take a copy");
    }
    let spec = WarmSpec {
        remote: repository.remote.clone(),
        git: repository.git.clone(),
        identity: repository.identity,
        account: repository.account,
        head: Commit::new(ask.head),
    };
    Ok(Box::new(Job { spec: Some(spec), active: None }))
}

fn staged(domain: &mut Domain, owner: Token) -> Option<&mut super::Spec> {
    let hosting = domain.host.hosting(owner)?;
    let spec = domain.job_specs.get_mut(&(hosting.run, hosting.attempt))?;
    spec.warm.as_ref()?;
    Some(spec)
}

fn active(domain: &mut Domain, owner: Token) -> Option<&mut Active> {
    staged(domain, owner)?.warm.as_mut()?.active.as_mut()
}

pub(crate) fn prepare(domain: &mut Domain, env: &Env<Limits>, owner: Token) -> bool {
    let Some(entry) = staged(domain, owner) else { return false };
    let deadline = entry.attempt_deadline;
    let ceiling = entry.ceiling;
    let job = entry.warm.as_mut().expect("a staged warm job");
    let spec = job.spec.take().expect("the warm update starts once");
    let mut from = None;
    for base in &domain.checkout.bases() {
        if base.remote == spec.remote {
            from = Some(base.head);
            break;
        }
    }
    let base = store_token(&spec.remote);
    let client = workspace::reserve_warm(domain, owner);
    let job = staged(domain, owner).expect("a hosted warm job").warm.as_mut().expect("a staged warm job");
    job.active = Some(Active {
        owner,
        client,
        phase: Phase::Updating { hold: None },
        deadline,
        ceiling,
        stopped: None,
        note: Some(Note {
            base,
            remote: spec.remote.clone(),
            from,
            to: spec.head,
            before: Box::new([]),
            hook: None,
            after: Box::new([]),
            cut: None,
            outcome: Outcome::Warmed,
        }),
    });
    route::checkout_step(domain, env, checkout::Event::Warm { client, spec });
    true
}

// A refusal does not carry the base token (temper/docs/design/protocol/git-operations.md, 1.11).
fn store_token(remote: &[u8]) -> Token {
    let digest = skein_lib::sha256::digest(remote);
    let first = digest.first_chunk::<8>().expect("SHA-256 has eight bytes");
    Token::new(u64::from_be_bytes(*first))
}

pub(crate) fn held(domain: &mut Domain, env: &Env<Limits>, client: Token, hold: Token) -> bool {
    let Some(owner) = workspace::warm_owner(domain, client) else { return false };
    let active = active(domain, owner).expect("the update's job is live");
    assert_eq!(active.client, client, "the update names its client");
    let Phase::Updating { hold: None } = active.phase else { unreachable!("the update is held at admission") };
    active.phase = Phase::Updating { hold: Some(hold) };
    if active.stopped.is_some() {
        route::checkout_step(domain, env, checkout::Event::Abort { hold });
    }
    true
}

pub(crate) fn warmed(
    domain: &mut Domain,
    env: &Env<Limits>,
    client: Token,
    warmed: bases::Warmed,
    out: &mut Queue<Out>,
) {
    let owner = workspace::warm_owner(domain, client).expect("an update answers its warm job");
    let active = active(domain, owner).expect("the update's job is live");
    let Phase::Updating { hold } = active.phase else { unreachable!("one initial answer per update") };
    let note = active.note.as_mut().expect("the update has yet to end");
    let end = match warmed {
        bases::Warmed::Ready { base, from, took } => {
            let hold = hold.expect("a ready update is held");
            let number = Decimal::of(base.raw());
            let directory = bytes::concat(&[b"warming/", number.as_bytes(), b"/tree"]);
            note.base = base;
            note.from = from;
            note.before = took;
            if let Some(stop) = active.stopped {
                place(domain, env, owner, hold, Some(tooling::hook_failure(HOOK, stop.words())));
            } else {
                active.phase = Phase::Finding { hold, directory: directory.clone() };
                send(out, owner, Request::Find { directory, deadline: active.deadline, ceiling: active.ceiling });
            }
            return;
        }
        bases::Warmed::NoHook { from, took } => {
            note.from = from;
            note.before = took;
            End::Success(wire::WarmEnd::NoHook)
        }
        bases::Warmed::Refused { refusal } => {
            let (failure, why) = match refusal {
                Refusal::Busy => (host::Preparation::Transient, b"busy".as_slice()),
                Refusal::Full => (host::Preparation::Transient, b"full".as_slice()),
                Refusal::Invalid => (host::Preparation::Permanent { resource: None }, b"invalid".as_slice()),
            };
            End::Unprepared { failure, detail: bytes::concat(&[b"warm update: admission refused: ", why]) }
        }
        bases::Warmed::Failed { failure, step, detail, took } => {
            note.before = took;
            preparation(failure, step, &detail, env.limits.host.detail_bytes)
        }
        bases::Warmed::Aborted { took } => {
            note.before = took;
            End::Aborted
        }
    };
    updated(domain, env, owner, end, out);
}

pub(crate) fn event(domain: &mut Domain, env: &Env<Limits>, owner: Token, event: Event, out: &mut Queue<Out>) {
    let Some(active) = active(domain, owner) else { return };
    match event {
        Event::Found { time, cut } => {
            let Phase::Finding { hold, directory } = &active.phase else { return };
            let hold = *hold;
            active.note.as_mut().expect("the update is in flight").cut = cut;
            let failed = if let Some(stop) = active.stopped {
                Some(stop.words())
            } else if active.deadline.saturating_since(env.now) < time.saturating_add(PLACE_MARGIN) {
                Some(b"job deadline leaves less than the hook's time and 600 s to place the base".as_slice())
            } else {
                None
            };
            if let Some(why) = failed {
                place(domain, env, owner, hold, Some(tooling::hook_failure(HOOK, why)));
            } else {
                send(
                    out,
                    owner,
                    Request::Spawn {
                        directory: directory.clone(),
                        args: Box::new([HOOK.into(), b"warm".as_slice().into()]),
                        deadline: env.now.saturating_add(time),
                    },
                );
                active.phase = Phase::Hook { hold, started: env.now, time };
            }
        }
        Event::NotFound { words } => {
            let Phase::Finding { hold, .. } = active.phase else { return };
            place(domain, env, owner, hold, Some(words));
        }
        Event::FindStopped => {
            let Phase::Finding { hold, .. } = active.phase else { return };
            let why = active.stopped.unwrap_or(Stop::Deadline).words();
            place(domain, env, owner, hold, Some(tooling::hook_failure(HOOK, why)));
        }
        Event::Exited { exit, signal, output } => {
            let Phase::Hook { hold, started, time } = active.phase else { return };
            active.note.as_mut().expect("the update is in flight").hook = Some(env.now.saturating_since(started));
            let failed = match active.stopped {
                Some(stop) => Some(tooling::hook_failure(HOOK, stop.words())),
                None => exit_words(exit, signal, &output, time, env.limits.host.detail_bytes),
            };
            place(domain, env, owner, hold, failed);
        }
        Event::Encoded(result) => {
            let Phase::Encoding = active.phase else { return };
            if let Some(stop) = active.stopped {
                settle_stop(domain, env, owner, stop);
            } else {
                report(domain, env, owner, host::JobEnd::Finished { result, delivery: None });
            }
        }
    }
}

fn exit_words(exit: tooling::Exit, signal: Option<u32>, output: &[u8], time: Duration, most: u32) -> Option<Box<[u8]>> {
    let why = match exit {
        tooling::Exit::Code(0) => return None,
        tooling::Exit::Code(code) => bytes::concat(&[b"exited ", Decimal::of(u64::from(code)).as_bytes()]),
        tooling::Exit::Signal => match signal {
            Some(number) => bytes::concat(&[b"signal ", Decimal::of(u64::from(number)).as_bytes()]),
            None => Box::from(b"process went without an exit".as_slice()),
        },
        tooling::Exit::Time => {
            bytes::concat(&[b"ran past its ", Decimal::of(time.as_millis() / 1000).as_bytes(), b" s"])
        }
        tooling::Exit::Deadline => Box::from(Stop::Deadline.words()),
        tooling::Exit::NotRun | tooling::Exit::Absent => Box::from(b"could not start".as_slice()),
    };
    let line = tooling::hook_failure(HOOK, &why);
    Some(tooling::tail_after_line(&line, output, most))
}

fn place(domain: &mut Domain, env: &Env<Limits>, owner: Token, hold: Token, failed: Option<Box<[u8]>>) {
    let hook = if failed.is_none() { WarmHook::Passed } else { WarmHook::Failed };
    active(domain, owner).expect("the update's job is live").phase = Phase::Placing { hold, failed };
    route::checkout_step(domain, env, checkout::Event::Place { hold, hook });
}

pub(crate) fn placed(
    domain: &mut Domain,
    env: &Env<Limits>,
    client: Token,
    placed: bases::Placed,
    out: &mut Queue<Out>,
) {
    let owner = workspace::warm_owner(domain, client).expect("an update answers its warm job");
    let active = active(domain, owner).expect("the update's job is live");
    let Phase::Placing { hold: _, failed } = core::mem::replace(&mut active.phase, Phase::Ended) else {
        unreachable!("one terminal per place")
    };
    let (took, end) = match placed {
        bases::Placed::Warmed { head, took } => (took, End::Success(wire::WarmEnd::Warmed { head: head.raw() })),
        bases::Placed::Discarded { took } => (took, End::Hook(failed.expect("a discarded hook failed"))),
        bases::Placed::Differs { files, cut, took } => (took, End::Hook(differs(&files, cut))),
        bases::Placed::Failed { failure, step, detail, took } => {
            (took, preparation(failure, step, &detail, env.limits.host.detail_bytes))
        }
        bases::Placed::Aborted { took } => (took, End::Aborted),
    };
    active.note.as_mut().expect("the update has yet to end").after = took;
    updated(domain, env, owner, end, out);
}

fn differs(files: &[Box<[u8]>], cut: bool) -> Box<[u8]> {
    let mut parts = List::uncapped();
    parts.push(b"left tracked files changed: ".as_slice()).expect("uncapped");
    for (index, file) in files.iter().enumerate() {
        if index != 0 {
            parts.push(b", ").expect("uncapped");
        }
        parts.push(file.as_ref()).expect("uncapped");
    }
    if cut {
        parts.push(if files.is_empty() { b"more files" } else { b", and more" }).expect("uncapped");
    }
    tooling::hook_failure(HOOK, &bytes::concat(&parts.into_boxed()))
}

#[derive(Debug)]
enum End {
    Success(wire::WarmEnd),
    Hook(Box<[u8]>),
    Unprepared { failure: host::Preparation, detail: Box<[u8]> },
    Aborted,
}

fn preparation(failure: checkout::Failure, step: bases::Step, detail: &[u8], most: u32) -> End {
    let failure = match failure {
        checkout::Failure::Transient => host::Preparation::Transient,
        checkout::Failure::Missing { .. }
        | checkout::Failure::Refused { .. }
        | checkout::Failure::Conflicted { .. } => host::Preparation::Permanent { resource: None },
    };
    let prefix = bytes::concat(&[b"warm update: ", step_name(step), b": "]);
    let room = skein_lib::usize_of(most).saturating_sub(prefix.len());
    let tail = detail.get(detail.len().saturating_sub(room)..).expect("bounded git tail");
    End::Unprepared { failure, detail: bytes::concat(&[&prefix, tail]) }
}

#[must_use]
pub const fn step_name(step: bases::Step) -> &'static [u8] {
    match step {
        bases::Step::Store => b"store",
        bases::Step::Look => b"look",
        bases::Step::Copy => b"copy",
        bases::Step::Make => b"make",
        bases::Step::CheckOut => b"check out",
        bases::Step::Contents => b"contents",
        bases::Step::Check => b"check",
        bases::Step::Pack => b"pack",
        bases::Step::Place => b"place",
        bases::Step::Discard => b"discard",
        bases::Step::Retire => b"retire",
    }
}

fn updated(domain: &mut Domain, env: &Env<Limits>, owner: Token, end: End, out: &mut Queue<Out>) {
    let active = active(domain, owner).expect("the update's job is live");
    let mut note = active.note.take().expect("the update ends once");
    note.outcome = match &end {
        End::Success(wire::WarmEnd::Warmed { .. }) => Outcome::Warmed,
        End::Success(wire::WarmEnd::NoHook) => Outcome::NoHook,
        End::Hook(detail) | End::Unprepared { detail, .. } => Outcome::Failed { detail: detail.clone() },
        End::Aborted => Outcome::Failed {
            detail: Box::from(match active.stopped {
                Some(stop) => stop.words(),
                None => b"aborted".as_slice(),
            }),
        },
    };
    out.push(Out::WarmNote(Box::new(note)));
    if let Some(stop) = active.stopped {
        settle_stop(domain, env, owner, stop);
    } else {
        match end {
            End::Success(result) => {
                active.phase = Phase::Encoding;
                send(out, owner, Request::Encode(result));
            }
            End::Hook(detail) => {
                let detail = preserve_detail(&detail, env.limits.host.detail_bytes);
                report(domain, env, owner, host::JobEnd::Failed { detail });
            }
            End::Unprepared { failure, detail } => unprepared(domain, env, owner, failure, detail),
            End::Aborted => unprepared(
                domain,
                env,
                owner,
                host::Preparation::Transient,
                Box::from(b"warm update aborted".as_slice()),
            ),
        }
    }
}

/// Preserve the step or hook before the host bounds the answer's detail to its tail.
fn preserve_detail(detail: &[u8], most: u32) -> Box<[u8]> {
    Box::from(detail.get(..detail.len().min(skein_lib::usize_of(most))).expect("bounded detail"))
}

fn unprepared(domain: &mut Domain, env: &Env<Limits>, owner: Token, failure: host::Preparation, detail: Box<[u8]>) {
    let active = active(domain, owner).expect("the update's job is live");
    active.phase = Phase::Ended;
    let client = active.client;
    workspace::retire_warm(domain, client);
    let detail = preserve_detail(&detail, env.limits.host.detail_bytes);
    super::output::prepared(domain, env, owner, host::Event::Unprepared { owner, failure, detail });
}

fn report(domain: &mut Domain, env: &Env<Limits>, owner: Token, end: host::JobEnd) {
    let active = active(domain, owner).expect("the update's job is live");
    active.phase = Phase::Reporting(end);
    let workspace = active.client;
    route::host_step(domain, env, host::Event::Prepared { owner, workspace });
}

pub(super) fn run(domain: &mut Domain, env: &Env<Limits>, owner: Token, workspace: Token) {
    let active = active(domain, owner).expect("a warm job is hosted");
    assert_eq!(workspace, active.client, "the preparation just settled");
    let Phase::Reporting(end) = core::mem::replace(&mut active.phase, Phase::Ended) else {
        unreachable!("a warm update settles before reporting the result")
    };
    route::host_step(domain, env, host::Event::Job(host::FromJob::Ended { owner, end }));
    super::output::gone(domain, env, owner, Box::new([]));
}

pub(crate) fn cancel(domain: &mut Domain, env: &Env<Limits>, owner: Token, out: &mut Queue<Out>) -> bool {
    stop(domain, env, owner, Stop::Cancelled, out)
}

fn settle_stop(domain: &mut Domain, env: &Env<Limits>, owner: Token, stop: Stop) {
    match stop {
        Stop::Cancelled => unprepared(domain, env, owner, host::Preparation::Transient, Box::from(stop.words())),
        Stop::Deadline => report(domain, env, owner, host::JobEnd::Deadline),
    }
}

fn stop(domain: &mut Domain, env: &Env<Limits>, owner: Token, stop: Stop, out: &mut Queue<Out>) -> bool {
    let Some(active) = active(domain, owner) else { return false };
    if active.stopped.is_none() || stop == Stop::Cancelled {
        let requested = active.stopped.replace(stop).is_some();
        if requested {
            return true;
        }
        match active.phase {
            Phase::Updating { hold: Some(hold) } | Phase::Placing { hold, failed: None } => {
                route::checkout_step(domain, env, checkout::Event::Abort { hold });
            }
            Phase::Finding { .. } | Phase::Hook { .. } => send(out, owner, Request::Stop),
            Phase::Updating { hold: None }
            | Phase::Placing { failed: Some(_), .. }
            | Phase::Encoding
            | Phase::Reporting(_)
            | Phase::Ended => {}
        }
    }
    true
}

impl Job {
    fn alarm(&self) -> Option<(Time, Token)> {
        let active = self.active.as_ref()?;
        if active.stopped.is_some() {
            return None;
        }
        match active.phase {
            Phase::Updating { .. } | Phase::Finding { .. } | Phase::Hook { .. } | Phase::Placing { .. } => {
                Some((active.deadline, active.owner))
            }
            Phase::Encoding | Phase::Reporting(_) | Phase::Ended => None,
        }
    }
}

pub(crate) fn next(domain: &Domain) -> Option<Time> {
    let mut next = None;
    for (_, spec) in &domain.job_specs {
        if let Some(job) = &spec.warm
            && let Some((at, _)) = job.alarm()
        {
            next = skein_lib::earliest(next, Some(at));
        }
    }
    next
}

pub(crate) fn due(domain: &Domain, now: Time) -> bool {
    if let Some(at) = next(domain) { at <= now } else { false }
}

pub(crate) fn fire(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Out>) {
    let mut owners = List::with_capacity(domain.job_specs.len());
    for (_, spec) in &domain.job_specs {
        if let Some(job) = &spec.warm
            && let Some((at, owner)) = job.alarm()
            && at <= env.now
        {
            owners.push(owner).expect("one alarm per warm job");
        }
    }
    for owner in &owners {
        stop(domain, env, *owner, Stop::Deadline, out);
    }
}

fn send(out: &mut Queue<Out>, owner: Token, op: Request) {
    out.push(Out::Warm { owner, op });
}
