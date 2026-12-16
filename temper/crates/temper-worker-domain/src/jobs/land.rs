//! Kind 10 combines a member or pushes a proved prefix under the given lease
//! (temper/docs/design/domain/worker/jobs.md, kind 10).
use alloc::boxed::Box;
use skein_lib::{Env, Queue, Time, Token, bytes, len_u64};

use crate::checkout::{
    self, CandidateMember, combine,
    git::{Commit, Done, Fault, Into, Missing, Op, Place, Want},
};
use crate::wire::{self, Land, LandAnswer, LandRequest};
use crate::{Domain, Limits, Request, host, push_admission, route, workspace};

#[derive(Debug)]
pub(super) struct Job {
    request: Box<LandRequest>,
    repository: Box<[u8]>,
    git: Option<Box<[u8]>>,
    remote: Box<[u8]>,
    identity: u32,
    account: Option<u64>,
    active: Option<Active>,
    receipt: Option<Delivery>,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Delivery {
    Pushed(Commit),
    Unchanged,
    Refused,
}

#[derive(Debug)]
struct Active {
    workspace: Token,
    hold: Token,
    store: Token,
    at: Place,
    deadline: Time,
    phase: Phase,
    message: Option<Box<[u8]>>,
    stopped: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Phase {
    ReadTip,
    Checkout,
    FetchHead,
    FetchUpstream,
    Merge,
    Combine(combine::Step),
    Ancestor,
    ReadLease { commit: Commit },
    Admit { commit: Commit },
    Push { commit: Commit },
    ReadRejected,
    Encode,
}

pub(super) fn admit(spec: &mut wire::JobSpec, items: &wire::Workspace, limits: &Limits) -> Result<Job, &'static [u8]> {
    let ask = spec.land.take().ok_or(b"land request".as_slice())?;
    if !spec.command.is_empty() {
        return Err(b"land command");
    }
    let [repository] = items.repositories.as_ref() else { return Err(b"land needs exactly one repository") };
    let wire::Access::Writable {
        push,
        expected: Some(expected),
        landing: None,
        delivered: None,
        pin: None,
        offer: None,
    } = &repository.access
    else {
        return Err(b"land needs its writable branch and expected tip");
    };
    let wire::Start::Commit { commit } = repository.start else { return Err(b"land needs a commit start") };
    if ask.branch != *push
        || ask.tip.raw() != *expected
        || ask.tip.raw() != commit
        || !repository.admit
        || repository.copy
        || repository.save.is_some()
    {
        return Err(b"land items do not match the admitted lease");
    }
    if let Land::Member { member, .. } = &ask.land {
        let most = u64::from(limits.checkout.message_bytes);
        if limits.checkout.conflicts == 0
            || limits.checkout.path_bytes == 0
            || member.message.is_empty()
            || len_u64(member.message.len()) > most
            || member.squash_message.is_empty()
            || len_u64(member.squash_message.len()) > most
        {
            return Err(b"land member");
        }
    }
    Ok(Job {
        request: ask,
        repository: repository.name.clone(),
        git: repository.git.clone(),
        remote: repository.remote.clone(),
        identity: repository.identity,
        account: repository.account,
        active: None,
        receipt: None,
    })
}

fn get(domain: &mut Domain, owner: Token) -> Option<&mut Job> {
    let hosted = domain.host.hosting(owner)?;
    domain.job_specs.get_mut(&(hosted.run, hosted.attempt))?.land.as_deref_mut()
}

/// A delivery already driven by kind 10 is reported through the host's job delivery terminal.
pub(super) fn delivery(job: &mut Job) -> Delivery {
    job.receipt.take().expect("only a settled land delivery is reported to the hub")
}

pub(super) fn run(
    domain: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    workspace: Token,
    deadline: Time,
    out: &mut Queue<Request>,
) {
    let (directory, _) = workspace::job_directory(domain, workspace);
    let hold = workspace::job_hold(domain, workspace);
    let store = domain.checkout.prepared_store(hold, 0).expect("the prepared land repository borrows a store");
    let job = get(domain, owner).expect("admitted land job");
    let at = Place { workspace: directory, repository: job.repository.clone(), git: job.git.clone() };
    job.active =
        Some(Active { workspace, hold, store, at, deadline, phase: Phase::ReadTip, message: None, stopped: false });
    route::host_step(domain, env, host::Event::Job(host::FromJob::Started { owner }));
    read(domain, env, owner, Phase::ReadTip, out);
}

fn fetch(job: &Job, want: Want) -> Op {
    let active = job.active.as_ref().expect("running land job");
    Op::Fetch {
        at: active.at.clone(),
        store: active.store,
        remote: job.remote.clone(),
        want,
        into: Into::Fetched,
        identity: job.identity,
        account: job.account,
    }
}

fn read(domain: &mut Domain, env: &Env<Limits>, owner: Token, phase: Phase, out: &mut Queue<Request>) {
    let job = get(domain, owner).expect("running land job");
    let op = fetch(job, Want::Branch { branch: job.request.branch.clone() });
    io(domain, env, owner, phase, op, out);
}

fn io(domain: &mut Domain, env: &Env<Limits>, owner: Token, phase: Phase, op: Op, out: &mut Queue<Request>) {
    let active = get(domain, owner).expect("running land job").active.as_mut().expect("active land job");
    if active.deadline <= env.now {
        return end(domain, env, owner, Some(host::JobEnd::Deadline));
    }
    active.phase = phase;
    let (hold, deadline) = (active.hold, active.deadline);
    domain.checkout.job_git(hold, &op);
    out.push(Request::Io { owner: hold, op, deadline });
}

pub(crate) fn git_owner(domain: &Domain, hold: Token) -> Option<Token> {
    let owner = workspace::hold_owner(domain, hold)?;
    let hosted = domain.host.hosting(owner)?;
    let active = domain.job_specs.get(&(hosted.run, hosted.attempt))?.land.as_ref()?.active.as_ref()?;
    assert_eq!(active.hold, hold, "the land job borrows its own hold");
    match active.phase {
        Phase::ReadTip
        | Phase::Checkout
        | Phase::FetchHead
        | Phase::FetchUpstream
        | Phase::Merge
        | Phase::Combine(_)
        | Phase::Ancestor
        | Phase::ReadLease { .. }
        | Phase::Push { .. }
        | Phase::ReadRejected => Some(owner),
        Phase::Admit { .. } | Phase::Encode => None,
    }
}

fn member(job: &Job) -> (&CandidateMember, Option<Commit>) {
    let Land::Member { member, upstream } = &job.request.land else { unreachable!("only a member is combined") };
    (member, *upstream)
}

pub(crate) fn git_done(domain: &mut Domain, env: &Env<Limits>, owner: Token, done: Done, out: &mut Queue<Request>) {
    let job = get(domain, owner).expect("pending land operation");
    let active = job.active.as_mut().expect("pending land operation");
    if active.stopped {
        return end(domain, env, owner, None);
    }
    let phase = active.phase;
    match done {
        Done::Fetched { commit } => fetched(domain, env, owner, phase, commit, out),
        Done::Succeeded if phase == Phase::Checkout => {
            let commit = match &job.request.land {
                Land::Member { member, .. } => member.head,
                Land::Commit { commit } => *commit,
            };
            let op = fetch(job, Want::Commit { commit });
            io(domain, env, owner, Phase::FetchHead, op, out);
        }
        Done::Succeeded => {
            let Phase::Push { commit } = phase else { unreachable!("only checkout and push report success") };
            encode(job, owner, LandAnswer::Landed { commit: commit.raw() }, out);
        }
        Done::Rejected if let Phase::Push { .. } = phase => read(domain, env, owner, Phase::ReadRejected, out),
        Done::IsAncestor { contains } => {
            let Land::Commit { commit } = job.request.land else { unreachable!("the proved prefix is checked") };
            if contains {
                read(domain, env, owner, Phase::ReadLease { commit }, out);
            } else {
                failed(domain, env, owner, b"land commit does not contain its expected tip");
            }
        }
        Done::Merged => {
            assert_eq!(phase, Phase::Merge, "the member's merge reported");
            let (member, upstream) = member(job);
            let step = combine::after_merge(member, upstream);
            combine_next(domain, env, owner, step, out);
        }
        Done::Conflicted { files, .. } if phase == Phase::Merge && !files.is_empty() => {
            encode(job, owner, LandAnswer::Conflict { files }, out);
        }
        Done::Brings { brings } => {
            assert_eq!(phase, Phase::Combine(combine::Step::Brings), "the upstream check reported");
            let step = combine::after_brings(member(job).0, brings);
            combine_next(domain, env, owner, step, out);
        }
        Done::Message { message } => {
            assert_eq!(phase, Phase::Combine(combine::Step::Message), "the head message reported");
            if let Some(message) = message {
                let message = combine::message(member(job).0, &message);
                job.active.as_mut().expect("active land job").message = Some(message);
            }
            combine_next(domain, env, owner, combine::Step::Commit { squash: true }, out);
        }
        Done::Committed { commit } => read(domain, env, owner, Phase::ReadLease { commit }, out),
        Done::Failed { fault: Fault::Missing { missing: Missing::Branch } }
        | Done::FailedWithOutput { fault: Fault::Missing { missing: Missing::Branch }, .. }
            if reads_destination(phase) =>
        {
            encode(job, owner, LandAnswer::Stale { tip: None }, out);
        }
        Done::Failed { fault } => git_failed(domain, env, owner, fault, b""),
        Done::FailedWithOutput { fault, diagnostic } => git_failed(domain, env, owner, fault, diagnostic.output()),
        Done::Conflicted { .. } => {
            failed(domain, env, owner, b"land could not name the merge conflicts or commit the merge");
        }
        Done::Rejected
        | Done::ParentUnreachable { .. }
        | Done::DocumentFiles { .. }
        | Done::ChatFiles(_)
        | Done::Base(_)
        | Done::InvalidDocuments(_)
        | Done::Results { .. }
        | Done::Paths { .. }
        | Done::Looked { .. }
        | Done::CommitMessages { .. }
        | Done::Replayed { .. }
        | Done::FinishHook { .. }
        | Done::Unchanged
        | Done::Exists => {
            unreachable!("land receives terminals for its operations")
        }
    }
}

const fn reads_destination(phase: Phase) -> bool {
    match phase {
        Phase::ReadTip | Phase::ReadLease { .. } | Phase::ReadRejected => true,
        Phase::Checkout
        | Phase::FetchHead
        | Phase::FetchUpstream
        | Phase::Merge
        | Phase::Combine(_)
        | Phase::Ancestor
        | Phase::Admit { .. }
        | Phase::Push { .. }
        | Phase::Encode => false,
    }
}

fn fetched(
    domain: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    phase: Phase,
    found: Commit,
    out: &mut Queue<Request>,
) {
    let job = get(domain, owner).expect("running land job");
    let tip = job.request.tip;
    if reads_destination(phase) && found != tip {
        return encode(job, owner, LandAnswer::Stale { tip: Some(found.raw()) }, out);
    }
    let at = job.active.as_ref().expect("active land job").at.clone();
    let (phase, op) = match phase {
        Phase::ReadTip => (
            Phase::Checkout,
            Op::CheckOut {
                at,
                commit: tip,
                clean: true,
                keep_ignored: false,
                copied_index: false,
                identity: job.identity,
                account: job.account,
            },
        ),
        Phase::FetchHead => match &job.request.land {
            Land::Commit { commit } => (Phase::Ancestor, Op::IsAncestor { at, ancestor: tip, commit: *commit }),
            Land::Member { upstream: Some(upstream), .. } => {
                (Phase::FetchUpstream, fetch(job, Want::Commit { commit: *upstream }))
            }
            Land::Member { upstream: None, member } => (Phase::Merge, merge(job, at, member.head)),
        },
        Phase::FetchUpstream => (Phase::Merge, merge(job, at, member(job).0.head)),
        Phase::ReadLease { commit } => return ask(domain, env, owner, commit, out),
        Phase::ReadRejected => {
            return failed(domain, env, owner, b"land push rejected with the branch still at its expected tip");
        }
        Phase::Checkout
        | Phase::Merge
        | Phase::Combine(_)
        | Phase::Ancestor
        | Phase::Admit { .. }
        | Phase::Push { .. }
        | Phase::Encode => unreachable!("a fetch's terminal"),
    };
    io(domain, env, owner, phase, op, out);
}

fn merge(job: &Job, at: Place, head: Commit) -> Op {
    Op::Merge { at, theirs: head, trees: None, identity: job.identity, account: job.account }
}

fn combine_next(domain: &mut Domain, env: &Env<Limits>, owner: Token, step: combine::Step, out: &mut Queue<Request>) {
    let job = get(domain, owner).expect("running land job");
    let active = job.active.as_ref().expect("active land job");
    let (member, upstream) = member(job);
    let tip = job.request.tip;
    let op = combine::op(
        step,
        (active.at.clone(), job.identity),
        member,
        (tip, tip, upstream),
        active.message.as_deref(),
        false,
    );
    io(domain, env, owner, Phase::Combine(step), op, out);
}

fn ask(domain: &mut Domain, env: &Env<Limits>, owner: Token, commit: Commit, out: &mut Queue<Request>) {
    let job = get(domain, owner).expect("running land job");
    let active = job.active.as_mut().expect("active land job");
    if active.deadline <= env.now {
        return end(domain, env, owner, Some(host::JobEnd::Deadline));
    }
    active.phase = Phase::Admit { commit };
    let (client, hold, deadline) = (active.workspace, active.hold, active.deadline);
    let (branch, tip) = (job.request.branch.clone(), job.request.tip);
    push_admission::land(domain, env, (client, hold), (branch, tip, commit), deadline, out);
}

pub(crate) fn admitted(
    domain: &mut Domain,
    env: &Env<Limits>,
    hold: Token,
    answer: &Result<checkout::Admitted, Box<[u8]>>,
    out: &mut Queue<Request>,
) -> bool {
    let Some(owner) = workspace::hold_owner(domain, hold) else { return false };
    let Some(job) = get(domain, owner) else { return false };
    let Some(active) = &job.active else { return false };
    let Phase::Admit { commit } = active.phase else { return false };
    if active.deadline <= env.now {
        end(domain, env, owner, Some(host::JobEnd::Deadline));
    } else if let Ok(checkout::Admitted::Push) = answer {
        let op = Op::PushLeased {
            at: active.at.clone(),
            commit,
            branch: job.request.branch.clone(),
            expected: job.request.tip,
            remote: job.remote.clone(),
            identity: job.identity,
            account: job.account,
        };
        io(domain, env, owner, Phase::Push { commit }, op, out);
    } else {
        let why = if let Err(why) = answer { why.as_ref() } else { b"the engine answered a different ask" };
        let detail = bytes::concat(&[b"temper did not admit the push to ", &job.request.branch, b": ", why]);
        let hosted = domain.host.hosting(owner).expect("active land job");
        domain.job_evidence.get_mut(&(hosted.run, hosted.attempt)).expect("land job evidence").why = Some(detail);
        report_delivery(domain, env, owner, Box::new([]), Delivery::Refused);
    }
    true
}

fn failed(domain: &mut Domain, env: &Env<Limits>, owner: Token, why: &[u8]) {
    end(domain, env, owner, Some(host::JobEnd::Failed { detail: why.into() }));
}

fn git_failed(domain: &mut Domain, env: &Env<Limits>, owner: Token, fault: Fault, tail: &[u8]) {
    if fault == Fault::TimedOut {
        end(domain, env, owner, Some(host::JobEnd::Deadline));
    } else {
        let separator = if tail.is_empty() { b"".as_slice() } else { b": " };
        failed(domain, env, owner, &bytes::concat(&[b"land git: ", fault.name(), separator, tail]));
    }
}

fn encode(job: &mut Job, owner: Token, answer: LandAnswer, out: &mut Queue<Request>) {
    if let LandAnswer::Landed { commit } = &answer {
        job.receipt = Some(if *commit == job.request.tip.raw() {
            Delivery::Unchanged
        } else {
            Delivery::Pushed(Commit::new(*commit))
        });
    }
    job.active.as_mut().expect("active land job").phase = Phase::Encode;
    out.push(Request::EncodeLand { owner, answer });
}

pub(crate) fn encoded(domain: &mut Domain, env: &Env<Limits>, owner: Token, result: Option<Box<[u8]>>) {
    let Some(job) = get(domain, owner) else { return };
    let Some(active) = &job.active else { return };
    if active.phase != Phase::Encode {
        return;
    }
    if active.stopped {
        return end(domain, env, owner, None);
    }
    match (result, job.receipt) {
        (Some(result), Some(receipt)) => report_delivery(domain, env, owner, result, receipt),
        (Some(result), None) => end(domain, env, owner, Some(host::JobEnd::Finished { result, delivery: None })),
        (None, _) => failed(domain, env, owner, b"could not encode land answer within its bound"),
    }
}

fn report_delivery(domain: &mut Domain, env: &Env<Limits>, owner: Token, result: Box<[u8]>, receipt: Delivery) {
    let job = get(domain, owner).expect("ending land job");
    job.receipt = Some(receipt);
    let delivery = Some(job.repository.clone());
    end(domain, env, owner, Some(host::JobEnd::Finished { result, delivery }));
}

pub(crate) fn stop(domain: &mut Domain, env: &Env<Limits>, owner: Token, out: &mut Queue<Request>) -> bool {
    let Some(job) = get(domain, owner) else { return false };
    let Some(active) = &mut job.active else { return true };
    active.stopped = true;
    match active.phase {
        Phase::Admit { .. } => {
            let client = active.workspace;
            push_admission::withdraw(domain, client);
            end(domain, env, owner, None);
        }
        // A submitted push drains before the workspace can be released.
        Phase::Push { .. } | Phase::Encode => {}
        Phase::ReadTip
        | Phase::Checkout
        | Phase::FetchHead
        | Phase::FetchUpstream
        | Phase::Merge
        | Phase::Combine(_)
        | Phase::Ancestor
        | Phase::ReadLease { .. }
        | Phase::ReadRejected => out.push(Request::CancelIo { owner: active.hold }),
    }
    true
}

fn end(domain: &mut Domain, env: &Env<Limits>, owner: Token, ending: Option<host::JobEnd>) {
    get(domain, owner).expect("ending land job").active = None;
    if let Some(end) = ending {
        route::host_step(domain, env, host::Event::Job(host::FromJob::Ended { owner, end }));
    }
    super::output::gone(domain, env, owner, Box::new([]));
}
