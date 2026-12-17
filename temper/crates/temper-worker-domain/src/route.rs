//! Routing (4.5): each of the protocol's events to the child domain it is
//! for, and each child domain's requests to the protocol layer or,
//! translated, to a sibling.
//!
//! Every match is exhaustive, so a variant added to either side's vocabulary
//! breaks the build here.

use alloc::boxed::Box;

use crate::wire;
use jig_domain_host as host;
use skein_lib::{Env, List, Queue, Token};
use smith_host_domain as agent;
use temper_worker_domain_checkout as checkout;

use crate::boundary::{Event, Request};
use crate::domain::Domain;
use crate::limits::Limits;
use crate::workspace::{self, Write};
use crate::{agents, jobs, tooling, translate};

/// What the host reads: this iteration's times, and its own limits.
pub(crate) fn host_env(env: &Env<Limits>) -> Env<host::Limits> {
    env.with(host::Limits { drain_grace: env.limits.drain_grace, ..env.limits.host })
}

/// What the checkout reads.
pub(crate) fn checkout_env(env: &Env<Limits>) -> Env<checkout::Limits> {
    env.with(env.limits.checkout)
}

/// What the agent child domain reads.
pub(crate) fn agent_env(env: &Env<Limits>) -> Env<agent::Limits> {
    env.with(env.limits.agent)
}

/// Hands one of the protocol's events to the child domain it is for.
#[expect(clippy::too_many_lines, reason = "route each service event at the worker entrance")]
pub(crate) fn event(domain: &mut Domain, env: &Env<Limits>, event: Event, out: &mut Queue<Request>) {
    match event {
        Event::RedsAsk { owner, check, bytes } => crate::reds::encoded(domain, env, owner, check, bytes, out),
        Event::RedsAnswer { owner, check, answer } => crate::reds::decoded(domain, env, owner, check, answer, out),
        Event::AdmitAsk { client, cookie, bytes } => crate::push_admission::encoded(domain, env, client, cookie, bytes),
        Event::AdmitAnswer { client, cookie, answer } => {
            crate::push_admission::decoded(domain, env, client, cookie, answer, out);
        }
        Event::UsageRead { read, outcome } => host_step(domain, env, host::Event::UsageRead { read, outcome }),
        Event::ListRead { read, outcome } => host_step(domain, env, host::Event::ListRead { read, outcome }),
        Event::SourceAnswered { owner, answer } => {
            host_step(domain, env, host::Event::SourceAnswered { owner, answer });
        }
        Event::Assign { assignment, items } => assign(domain, env, assignment, items, out),
        Event::AssignJob { job, items, spec } => jobs::assign(domain, env, job, items, spec, out),
        Event::Job { owner, event } => jobs::event(domain, env, owner, event),
        Event::JobOutput { owner, event } => jobs::output::process(domain, env, owner, event),
        Event::Link(host::LinkDown::AssignJob { job }) => {
            jobs::assign(domain, env, job, Err(wire::Undecodable), Err(wire::Undecodable), out);
        }
        Event::Link(host::LinkDown::Assign { assignment }) => {
            let items = wire::Workspace {
                confined: false,
                files: None,
                documents: None,
                hook_timeout_max_seconds: 3600,
                rerun: None,
                repositories: Box::new([]),
            };
            assign(domain, env, assignment, Ok(items), out);
        }
        Event::Link(host::LinkDown::Acknowledge { run, attempt }) => {
            host_step(domain, env, host::Event::Down(host::LinkDown::Acknowledge { run, attempt }));
            if !domain.host.is_hosting(run, attempt) {
                workspace::forget(domain, run, attempt);
                domain.job_specs.remove(&(run, attempt));
                domain.job_evidence.remove(&(run, attempt));
            }
        }
        Event::Link(down) => host_step(domain, env, host::Event::Down(down)),
        Event::Ready => {
            domain.past = false;
            let opened = host::Event::Opened {
                application: Box::new([]),
                jobs: domain.tooling.bounds(),
                stop_bound: env.limits.stop_bound,
                workstreams: workstreams(&domain.checkout),
                bounds: env.limits.bounds.clone(),
            };
            host_step(domain, env, opened);
        }
        Event::Lost => host_step(domain, env, host::Event::LinkLost),
        Event::ResendOutput { run, attempt, output } => {
            if let Some(output) = domain.host.output(run, attempt, output) {
                out.push(Request::Link(host::LinkUp::Output { run, attempt, output }));
            }
        }
        Event::ResendPart { run, attempt, part } => {
            if let Some(part) = domain.host.part(run, attempt, part) {
                out.push(Request::Link(host::LinkUp::Part { run, attempt, part }));
            }
        }
        Event::GracePassed => {
            domain.past = true;
            crate::stopping::contact(domain, env);
            host_step(domain, env, host::Event::CancelAll { reason: host::Reason::Contact });
        }
        Event::Shutdown { drain } => crate::stopping::shutdown(domain, env, drain),
        Event::Resend { run, attempt, turn } => {
            if let Some(turn) = domain.host.turn(run, attempt, turn) {
                out.push(Request::Link(host::LinkUp::Turn { run, attempt, turn }));
            }
        }
        Event::RelayCancelled { run, attempt, call } => {
            host_step(domain, env, host::Event::RelayCancelled { run, attempt, call });
        }
        Event::Process(event) => agent_step(domain, env, agent::Input::Process(*event)),
        Event::Live { agent, piece } => live(domain, env, agent, piece),
        Event::Decoded { agent, start, endpoints } => agents::decoded(domain, env, agent, start, endpoints),
        Event::ModelDecoded { agent, call, reply } => agent_step(
            domain,
            env,
            agent::Input::Parent(agent::parent::Event::Answer { agent, call, reply: agent::Reply::Model(reply) }),
        ),
        Event::Encoded { owner, encoded } => agents::encoded(domain, env, owner, encoded, out),
        Event::Trial { owner, event } => jobs::trial::event(domain, env, owner, event, out),
        Event::Warm { owner, event } => jobs::warm::event(domain, env, owner, event, out),
        Event::LandEncoded { owner, result } => jobs::land::encoded(domain, env, owner, result),
        Event::FinishEncoded { owner, result } => jobs::finish::encoded(domain, env, owner, result),
        Event::EncodedGuides { owner, bytes } => host_step(domain, env, host::Event::Guides { owner, bytes }),
        Event::Activity { owner, activity } => reported(domain, env, owner, activity),
        Event::PreMerge { hold, answer } => checkout_step(domain, env, checkout::Event::PreMerge { hold, answer }),
        Event::Done { owner, done } => {
            if let Some(job) = jobs::finish::git_owner(domain, owner) {
                jobs::finish::git_done(domain, env, job, done, out);
            } else if let Some(job) = jobs::land::git_owner(domain, owner) {
                jobs::land::git_done(domain, env, job, done, out);
            } else {
                checkout_step(domain, env, checkout::Event::Done { owner, done });
            }
        }
    }
}

fn reported(domain: &mut Domain, env: &Env<Limits>, owner: Token, activity: Option<crate::ReportedFact>) {
    domain.facts_out = domain.facts_out.saturating_sub(1);
    let event = match activity {
        Some(crate::ReportedFact::Activity(activity)) => host::FromAgent::Activity { owner, activity },
        Some(crate::ReportedFact::Background(change)) => host::FromAgent::Background { owner, change },
        None => return,
    };
    host_step(domain, env, host::Event::Agent(event));
}

/// A piece of a run's live content: progress for the agent's watchdog, and
/// the hub's to send up or drop. An agent the root does not know gives
/// nothing.
fn live(domain: &mut Domain, env: &Env<Limits>, source: Token, piece: host::Piece) {
    let mut owner = None;
    for (client, bound) in &domain.agents {
        if bound.agent == source {
            owner = Some(*client);
            break;
        }
    }
    let Some(owner) = owner else { return };
    agent_step(domain, env, agent::Input::Process(agent::process::Event::Progress { owner: source }));
    host_step(domain, env, host::Event::Agent(host::FromAgent::Piece { owner, piece }));
}

/// An assignment from the engine. One the hub hosts already, or whose answer
/// it keeps, is a wire retry: dropped. Workspace items the checkout cannot
/// take are refused as an invalid start, in words that name them; the rest
/// goes to the hub, which admits or refuses it.
fn assign(
    domain: &mut Domain,
    env: &Env<Limits>,
    assignment: host::Assignment,
    items: Result<wire::Workspace, wire::ItemsRefusal>,
    out: &mut Queue<Request>,
) {
    let (run, attempt) = (assignment.assignment.run, assignment.assignment.attempt);
    if domain.host.is_hosting(run, attempt) {
        return;
    }
    let items = match items {
        Ok(items) => items,
        Err(wire::ItemsRefusal::Version(mismatch)) => {
            return refuse(run, attempt, host::Refusal::Version(mismatch), out);
        }
        Err(wire::ItemsRefusal::Invalid) => {
            let why = words(b"workspace items", env.limits.host.detail_bytes);
            return refuse(
                run,
                attempt,
                host::Refusal::Invalid(host::Invalid::Start { cause: host::StartCause::Other, why }),
                out,
            );
        }
    };
    if let Some(detail) = &domain.fence_refusal
        && items.confined
    {
        out.push(Request::FenceRefused { run, attempt, why: detail.clone() });
        let why = words(detail, env.limits.host.detail_bytes);
        return refuse(
            run,
            attempt,
            host::Refusal::Invalid(host::Invalid::Start { cause: host::StartCause::Other, why }),
            out,
        );
    }
    let finishing = items.files.is_some();
    let checked = if (!items.repositories.is_empty() || items.documents.is_some() || finishing)
        && assignment.assignment.workspace.is_none()
    {
        Err(&b"workstream"[..])
    } else if crate::assignment::has_publication(&items) {
        Err(b"create-only access requires publish ways".as_slice())
    } else if crate::assignment::has_prefixes(&items) {
        Err(b"prefixes require temper prepare".as_slice())
    } else {
        crate::assignment::check(&items, &env.limits)
    };
    if let Err(why) = checked {
        let why = words(why, env.limits.host.detail_bytes);
        return refuse(
            run,
            attempt,
            host::Refusal::Invalid(host::Invalid::Start { cause: host::StartCause::Other, why }),
            out,
        );
    }
    match workspace::stage(domain, assignment, items) {
        Some(assignment) if finishing => host_step(domain, env, host::Event::AssignFinishing { assignment }),
        Some(assignment) => host_step(domain, env, host::Event::Down(host::LinkDown::Assign { assignment })),
        None => refuse(run, attempt, host::Refusal::Busy, out),
    }
}

/// At most `limit` of the bytes `why`, as an answer's detail is.
fn words(why: &[u8], limit: u32) -> Box<[u8]> {
    let keep = why.len().min(usize::try_from(limit).expect("a u32 fits a usize"));
    Box::from(why.get(..keep).expect("within the words"))
}

/// The root's own refusal: it goes once, and holds nothing.
fn refuse(run: Token, attempt: Token, refusal: host::Refusal, out: &mut Queue<Request>) {
    let answer = host::RunAnswer {
        bound: None,
        cut: Box::new([]),
        read: None,
        refused: Box::new([]),
        turns: 0,
        spent: 0,
        ending: host::Ending::Refused(refusal),
    };
    let work = wire::Work {
        unhanded: Box::new([]),
        unhanded_more: 0,
        documents: None,
        landed: Box::new([]),
        saved: None,
        replayed: Box::new([]),
    };
    out.push(Request::Answer { run, attempt, answer, work, preparation: None });
}

/// The workstreams the checkout holds workspaces for, in its order.
fn workstreams(checkout: &checkout::Domain) -> Box<[u64]> {
    let mut workstreams = List::with_capacity(checkout.workspaces());
    for nth in 0..checkout.workspaces() {
        let Some(key) = checkout.workstream(nth) else {
            break;
        };
        workstreams.push(translate::workstream(key)).expect("room for every workspace");
    }
    workstreams.into_boxed()
}

/// Routes what the child domains emitted, and what that leads to, until all
/// four have emitted all they will in this entry point: what smith emitted
/// first, then the checkout's and tooling's, then the hub's, so that each capability's
/// requests are routed before the hub asks it anything more (W1;
/// `domain/worker/README.md`, 3.1). It follows its own pushes, looking at the
/// capability queues again after each hub request. Within one step,
/// hand-offs drain to their end (skein's `programming-model.md`, 2): an entry
/// point's chain is finite, from a capability to the hub, the hub to a
/// capability, at most once more back and forth.
pub(crate) fn hand_off(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    loop {
        if let Some(request) = domain.agent_out.pop() {
            match request {
                agent::Output::Process(request) => out.push(Request::Process(Box::new(request))),
                agent::Output::Parent(request) => agents::up(domain, env, request, out),
            }
        } else if let Some(request) = domain.checkout_out.pop() {
            from_checkout(domain, env, request, out);
        } else if let Some(request) = domain.tooling_out.pop() {
            jobs::up(domain, env, request, out);
        } else if let Some(request) = domain.host_out.pop() {
            from_host(domain, env, request, out);
        } else {
            return;
        }
    }
}

pub(crate) fn host_step(domain: &mut Domain, env: &Env<Limits>, event: host::Event) {
    host::step(&mut domain.host, &host_env(env), event, &mut domain.host_out);
}

pub(crate) fn checkout_step(domain: &mut Domain, env: &Env<Limits>, event: checkout::Event) {
    checkout::step(&mut domain.checkout, &checkout_env(env), event, &mut domain.checkout_out);
}

pub(crate) fn agent_step(domain: &mut Domain, env: &Env<Limits>, event: agent::Input) {
    agent::step(&mut domain.agent, &agent_env(env), event, &mut domain.agent_out);
}

/// One of the host's requests: to the engine, or to a capability.
#[expect(clippy::too_many_lines, reason = "route each host request without retaining it")]
fn from_host(domain: &mut Domain, env: &Env<Limits>, request: host::Request, out: &mut Queue<Request>) {
    match request {
        host::Request::Paused { state } => {
            crate::stopping::paused(domain, env, state);
            out.push(Request::Paused { state });
        }
        host::Request::Asked { run, attempt, number, answer } => {
            if let Err(answer) = crate::push_admission::asked(domain, env, run, attempt, number, answer, out) {
                crate::reds::asked(domain, env, run, attempt, number, answer, out);
            }
        }
        host::Request::Up(up @ host::LinkUp::Ask { run, attempt, number, .. }) => {
            if !crate::push_admission::numbered(domain, run, attempt, number) {
                crate::reds::numbered(domain, run, attempt, number);
            }
            out.push(Request::Link(up));
        }
        host::Request::ReadUsage { read, source } => out.push(Request::ReadUsage { read, source }),
        host::Request::ReadList { read, endpoint, grant } => out.push(Request::ReadList { read, endpoint, grant }),
        host::Request::CancelRead { read } => out.push(Request::CancelRead { read }),
        host::Request::Source { owner, name, operation, deadline } => {
            out.push(Request::Source { owner, name, operation, deadline });
        }
        host::Request::SourceFault => out.push(Request::SourceFault),
        host::Request::Up(host::LinkUp::Answer { run, attempt, answer }) => {
            if domain.no_room_starts.remove(&(run, attempt)) {
                out.push(Request::AgentNoRoom { run, attempt });
            } else {
                note_unprepared(run, attempt, &answer.ending, out);
            }
            answered(domain, run, attempt, answer, out);
        }
        host::Request::Up(host::LinkUp::JobAnswer { run, attempt, answer }) => {
            match &answer {
                host::JobEnding::Failed { failure: host::JobFailure::Unprepared(failure), detail, .. } => {
                    out.push(Request::Unprepared { run, attempt, failure: *failure, detail: detail.clone() });
                }
                host::JobEnding::Failed {
                    failure:
                        host::JobFailure::Failed
                        | host::JobFailure::Deadline
                        | host::JobFailure::Result
                        | host::JobFailure::Unstarted
                        | host::JobFailure::Undelivered(_)
                        | host::JobFailure::Cancelled(_),
                    ..
                }
                | host::JobEnding::Refused(_)
                | host::JobEnding::Finished { .. } => {}
            }
            jobs::answered(domain, run, attempt, answer, env.limits.host.detail_bytes, out);
        }
        host::Request::Up(up) => out.push(Request::Link(up)),
        host::Request::Hello { hello } => {
            out.push(Request::Hello { hello, bases: domain.checkout.bases() });
            // Bounded: the hub keeps no more turns and answers than its slots.
            for index in 0..domain.host.retained_turns() {
                if let Some(turn) = domain.host.turn_at(index) {
                    out.push(Request::Link(turn));
                }
            }
            for index in 0..domain.host.retained_outputs() {
                if let Some(output) = domain.host.output_at(index) {
                    out.push(Request::Link(output));
                }
            }
            for index in 0..domain.host.kept_answers() {
                if let Some(guides) = domain.host.guides_at(index) {
                    out.push(Request::Link(guides));
                }
                if let Some(up) = domain.host.answer_at(index) {
                    match up {
                        host::LinkUp::Answer { run, attempt, answer } => answered(domain, run, attempt, answer, out),
                        host::LinkUp::JobAnswer { run, attempt, answer } => {
                            jobs::answered(domain, run, attempt, answer, env.limits.host.detail_bytes, out);
                        }
                        up @ (host::LinkUp::Piece { .. }
                        | host::LinkUp::Background { .. }
                        | host::LinkUp::UsageRead { .. }
                        | host::LinkUp::ListRead { .. }
                        // jig/docs/design/domain/hosts/hub.md, 7, Paused over the link.
                        | host::LinkUp::Guides { .. }
                        | host::LinkUp::Paused { .. }
                        | host::LinkUp::Draining
                        | host::LinkUp::Logins { .. }
                        | host::LinkUp::SignedOut { .. }
                        | host::LinkUp::Activity { .. }
                        | host::LinkUp::Unauthorized { .. }
                        | host::LinkUp::Usage { .. }
                        | host::LinkUp::Limited { .. }
                        | host::LinkUp::AccountRefused { .. }
                        | host::LinkUp::Output { .. }
                        | host::LinkUp::Part { .. }
                        | host::LinkUp::Turn { .. }
                        | host::LinkUp::Ask { .. }
                        | host::LinkUp::Call { .. }
                        | host::LinkUp::Model { .. }) => out.push(Request::Link(up)),
                    }
                }
            }
        }
        host::Request::CancelRelay { run, attempt, call } => out.push(Request::CancelRelay { run, attempt, call }),
        host::Request::Prepare { owner, workspace } => {
            if !jobs::warm::prepare(domain, env, owner) {
                workspace::prepare(domain, env, owner, workspace);
            }
        }
        host::Request::Abort { owner } => {
            if !jobs::warm::cancel(domain, env, owner, out) {
                workspace::abort(domain, env, owner);
            }
        }
        host::Request::DeliverUnchecked { owner, workspace, deadline } => {
            workspace::write(
                domain,
                env,
                owner,
                workspace,
                Write::Unchecked { deadline: env.now.saturating_add(deadline) },
            );
        }
        host::Request::Deliver { owner, workspace, title, body, context } => {
            let (way, wake) = crate::smith_delivery::read_context(context);
            workspace::write(domain, env, owner, workspace, Write::Push { title, body, way, wake });
        }
        host::Request::Save { owner, workspace } => workspace::save(domain, env, owner, workspace),
        host::Request::FinishWorkspace { owner, workspace } => workspace::finish(domain, env, owner, workspace),
        host::Request::Release { workspace } => workspace::release(domain, env, workspace),
        host::Request::Job(host::ToJob::Run { owner, kind, spec: _, deadline, workspace }) => {
            jobs::run(domain, env, owner, kind, deadline, workspace, out);
        }
        host::Request::Job(host::ToJob::Stop { owner }) => {
            if !jobs::finish::stop(domain, env, owner, out)
                && !jobs::land::stop(domain, env, owner, out)
                && !jobs::trial::stop(domain, owner, out)
                && !jobs::warm::cancel(domain, env, owner, out)
            {
                jobs::step(domain, env, tooling::Event::Stop { owner });
            }
        }
        host::Request::Job(host::ToJob::OutputTaken { owner }) => {
            jobs::output::taken(domain, env, owner);
        }
        host::Request::DeliverJob { owner, workspace, delivery } => {
            jobs::deliver(domain, env, owner, workspace, &delivery);
        }
        host::Request::Agent(request) => agents::to_agent(domain, env, request, out),
    }
}

/// The first answer logs a failed preparation; replay only sends the answer
/// (temper/docs/design/domain/worker/checkouts-prepare.md, 12.3).
fn note_unprepared(run: Token, attempt: Token, ending: &host::Ending, out: &mut Queue<Request>) {
    match ending {
        host::Ending::Failed { failure: host::Failure::Unprepared(failure), detail, .. } => {
            out.push(Request::Unprepared { run, attempt, failure: *failure, detail: detail.clone() });
        }
        host::Ending::Failed {
            failure: host::Failure::Run(_) | host::Failure::Agent(_) | host::Failure::Cancelled(_),
            ..
        }
        | host::Ending::Refused(_)
        | host::Ending::Ended { .. }
        | host::Ending::Parked { .. } => {}
    }
}

/// A run's answer, from the hub, with temper's parts beside it. A refusal
/// keeps nothing: its items go.
fn answered(domain: &mut Domain, run: Token, attempt: Token, mut answer: host::RunAnswer, out: &mut Queue<Request>) {
    workspace::name_replays(domain, run, attempt, &mut answer.ending);
    let (work, preparation) = workspace::parts(domain, &answer);
    let refused = match answer.ending {
        host::Ending::Refused(_) => true,
        host::Ending::Ended { .. } | host::Ending::Parked { .. } | host::Ending::Failed { .. } => false,
    };
    if refused {
        workspace::forget(domain, run, attempt);
    }
    out.push(Request::Answer { run, attempt, answer, work, preparation });
}

/// Each fetch and check out gets an operator note before its io request
/// (domain/worker/hosted-runs.md, 1.3). Unowned operations still reach io.
fn note_git(domain: &Domain, hold: Token, op: &checkout::git::Op, out: &mut Queue<Request>) {
    use crate::Git;
    use checkout::git::Op;

    let (at, what) = match op {
        Op::Fetch { at, want, into, .. } => (at, Git::Fetch { want: want.clone(), into: *into }),
        Op::Counts { at, .. } => (at, Git::Counts),
        Op::CheckOut { at, commit, .. } => (at, Git::CheckOut { commit: *commit }),
        Op::Pack { .. }
        | Op::Reset { .. }
        | Op::Reds { .. }
        | Op::Keep { .. }
        | Op::Make { .. }
        | Op::Store { .. }
        | Op::Clone { .. }
        | Op::CopyBase { .. }
        | Op::Point { .. }
        | Op::Create { .. }
        | Op::IsAncestor { .. }
        | Op::Message { .. }
        | Op::CommitMessages { .. }
        | Op::Brings { .. }
        | Op::DiffPaths { .. }
        | Op::Contents { .. }
        | Op::Tracked { .. }
        | Op::Merge { .. }
        | Op::ProjectHead { .. }
        | Op::WriteFiles { .. }
        | Op::Replay { .. }
        | Op::FinishHook { .. }
        | Op::Commit { .. }
        | Op::Push { .. }
        | Op::PushLeased { .. }
        | Op::ChatFiles { .. }
        | Op::Documents { .. }
        | Op::Base { .. } => return,
    };
    let Some(owner) = workspace::hold_owner(domain, hold) else { return };
    let Some(hosting) = domain.host.hosting(owner) else { return };
    let job = match domain.job_evidence.get(&(hosting.run, hosting.attempt)) {
        Some(evidence) => Some((evidence.kind, domain.tooling.verb(evidence.kind))),
        None => None,
    };
    out.push(Request::Git { run: hosting.run, attempt: hosting.attempt, job, repository: at.repository.clone(), what });
}

/// One of the checkout's requests: out to io, or to the host.
fn from_checkout(domain: &mut Domain, env: &Env<Limits>, request: checkout::Request, out: &mut Queue<Request>) {
    match request {
        checkout::Request::CheckOfferWay { client, hold, repository, branch, way } => {
            crate::push_admission::check_offer_way(domain, env, client, hold, repository, branch, way, out);
        }
        checkout::Request::AdmitPush { client, hold, repository, branch, expected, commit, admission } => {
            crate::push_admission::start(
                domain, env, client, hold, repository, branch, expected, commit, admission, out,
            );
        }
        checkout::Request::TellDocuments { client, hold, outcome, phase } => {
            crate::push_admission::settled(domain, env, client, hold, (*outcome, phase), out);
        }
        checkout::Request::AskFiles { client, hold, ask } => {
            crate::push_admission::files(domain, env, client, hold, ask, out);
        }
        checkout::Request::FilesHanded { client, report } => workspace::handed(domain, env, client, report),
        checkout::Request::WithdrawAdmission { client } => crate::push_admission::withdraw(domain, client),
        checkout::Request::DependencyLanded { client, head } => {
            workspace::dependency_landed(domain, env, client, head, out);
        }
        checkout::Request::Results { client, check, repository, bytes } => {
            crate::reds::read(domain, client, check, repository, bytes, out);
        }
        checkout::Request::ResultsEnd { client, check } => crate::reds::read_end(domain, env, client, check, out),
        checkout::Request::Held { client, hold } => {
            if !jobs::warm::held(domain, env, client, hold) {
                workspace::held(domain, env, client, hold);
            }
        }
        checkout::Request::Prepared { client, prepared } => workspace::prepared(domain, env, client, prepared),
        checkout::Request::Pushed { client, outcome } => workspace::wrote(domain, env, client, outcome, true),
        checkout::Request::Saved { client, outcome } => workspace::wrote(domain, env, client, outcome, false),
        checkout::Request::Released { client } => workspace::released(domain, env, client),
        checkout::Request::Warmed { client, warmed } => jobs::warm::warmed(domain, env, client, warmed, out),
        checkout::Request::Placed { client, placed } => jobs::warm::placed(domain, env, client, placed, out),
        checkout::Request::Io { owner, op, deadline } => {
            note_git(domain, owner, &op, out);
            out.push(Request::Io { owner, op, deadline });
        }
        checkout::Request::PreMerge { client, hold, op } => jobs::pre_merge(domain, env, client, hold, op, out),
        checkout::Request::PreMergeNote { client, note } => jobs::pre_merge_note(domain, client, note, out),
        checkout::Request::CopyFailed { client, detail } => workspace::copy_failed(domain, client, detail, out),
        checkout::Request::Cancel { owner } => out.push(Request::CancelIo { owner }),
    }
}
