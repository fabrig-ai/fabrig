//! Routing (skein/docs/foundation/programming-model.md, section 4.5; smith/docs/design/domain/run.md, section 2, and smith/docs/design/domain/run-start.md, section 1, and smith/docs/design/domain/run.md, sections 9 and 12;
//! smith/docs/design/domain/session.md, sections 3–6): each of the protocol's events to the child domain it is for,
//! each child domain's requests to the protocol layer or, translated, to the
//! other, and the hand-offs the ready list deferred.
//!
//! Every match is exhaustive, so a variant added to either side's vocabulary
//! breaks the build here.
//! The functions retain no independent state: they mutate the root's uncapped handoff
//! queues and child domains. They never know provider wire syntax, credential
//! secrets or the host's delivery policy. [`event`], [`deliver`] and
//! [`hand_off`] perform the boundary handoffs.

use alloc::boxed::Box;
use core::mem;

use skein_lib::{Duration, Env, Id, List, Queue, ReplyTo, Token};
use smith_domain_run::{self as run, Spend};
use smith_domain_session as session;

use crate::boundary::{AnsweredCall, Below, Event, Lower, Operation, Request};
use crate::domain::{Credential, Domain, Due, Flight, Handoff, StartContext, TurnHandoff};
use crate::limits::{self, Limits};
use crate::peer::Peer;
use crate::translate;

/// What the run reads: this iteration's times, and its own limits.
pub(crate) const fn run_env(env: &Env<Limits>) -> Env<run::Limits> {
    Env { now: env.now, wall: env.wall, limits: env.limits.run }
}

/// What the session child domain reads.
pub(crate) const fn session_env(env: &Env<Limits>) -> Env<session::Limits> {
    Env { now: env.now, wall: env.wall, limits: env.limits.session }
}

/// Hands one of the protocol's events to the child domain it is for.
#[expect(clippy::too_many_lines, reason = "one exhaustive ingress routing boundary")]
pub(crate) fn event(domain: &mut Domain, env: &Env<Limits>, event: Event) {
    let event = match event {
        Event::Start(crate::Start {
            reply_to,
            host_run,
            activation,
            identity,
            window,
            messages,
            charter,
            workspace,
            grants,
            transcript,
            tell_parts,
            parts,
            answered,
        }) => {
            if let Err(invalid) = models_declared(domain, &charter) {
                domain.notices.push(Request::Answer {
                    read: None,
                    to: reply_to,
                    answer: run::Answer::Refused(run::Refusal::Invalid(invalid)),
                    detail: Box::default(),
                    cut_short: Box::default(),
                });
                return;
            }
            if !takes_grants(domain, &charter, &grants, env.limits.accounts) {
                domain.notices.push(Request::Answer {
                    read: None,
                    to: reply_to,
                    answer: run::Answer::Refused(run::Refusal::Invalid(run::Invalid::Grants)),
                    detail: Box::default(),
                    cut_short: Box::default(),
                });
                return;
            }
            let model_accounts = model_accounts(&charter, &grants, env.limits.accounts);
            for grant in grants {
                granted(domain, env, grant);
            }
            return start(
                domain,
                env,
                reply_to,
                host_run,
                activation,
                identity,
                window,
                messages,
                charter,
                workspace,
                transcript,
                answered,
                tell_parts,
                parts,
                model_accounts,
            );
        }
        Event::Acknowledge { run, turn } => return acknowledge(domain, env, run, turn),
        Event::Grant { grant } => return granted(domain, env, grant),
        Event::Renewals { held } => {
            domain.renewals_held = held;
            return;
        }
        Event::Message { finish_requested, run, name, label, text } => {
            run::Event::Message { finish_requested, run, name, label, text }
        }
        Event::Cancel { run } => run::Event::Cancel { run },
        Event::Disconnected { run } => {
            disconnect_output(domain, run);
            run::Event::Cancel { run }
        }
        Event::Drain { run, grace } => run::Event::Drain { run, grace },
        Event::PartKept { run, number } => {
            run_step(domain, env, run::Event::PartKept { run, number });
            kept_output(domain, env, run, number, true);
            return resume_pending(domain, env, run);
        }
        Event::HostReturned { relay, reply } => {
            let reply = match reply {
                run::HostReply::Model(run::ModelReply::Llm(llm)) => model_reply(domain, relay, llm),
                reply @ (run::HostReply::Answered(_)
                | run::HostReply::Model(_)
                | run::HostReply::Busy
                | run::HostReply::Withdrawn
                | run::HostReply::Unsent
                | run::HostReply::TooLarge
                | run::HostReply::Unanswered(_)) => reply,
            };
            run::Event::HostReturned { relay, reply }
        }
        Event::Delivered { owner, delivery } => run::Event::Delivered { owner, delivery },
        Event::Below(Below::Read { owner, read }) => run::Event::Read { owner, read },
        Event::Below(Below::HooksProbed { owner, hooks }) => run::Event::HooksProbed { owner, hooks },
        Event::Below(Below::Checked { owner, ran }) => run::Event::Checked { owner, ran },
        Event::Below(Below::Aborted { owner }) => run::Event::Aborted { owner },
        Event::Below(Below::ReadVersion { owner, place, version }) => {
            if domain.sessions.contains_key(&owner) {
                session_step(domain, env, session::Event::ReadVersion { session: owner, place, version });
            }
            return;
        }
        Event::Below(Below::BuiltinResult { owner, id, text, error, background }) => {
            if domain.sessions.contains_key(&owner) {
                if let Some(background) = background {
                    crate::background::program_started(domain, owner, background);
                }
                session_step(domain, env, session::Event::BuiltinResult { session: owner, id, text, error });
            }
            return;
        }
        Event::Below(Below::ProgramBackgroundEnded { owner, task_id }) => {
            return crate::background::program_ended(domain, owner, &task_id);
        }
        Event::Below(Below::JobEnded { owner }) => return crate::background::job_ended(domain, owner),
        Event::Below(Below::Classified { owner, completion }) => {
            return classified(domain, env, owner, completion);
        }
        Event::Below(Below::Completed { owner, completion }) => {
            return completed(domain, env, owner, completion);
        }
        Event::Below(Below::Usage { owner, window }) => return usage(domain, owner, window),
        Event::Below(Below::Failed { owner, failure, evidence, detail, report }) => {
            return failed(domain, env, owner, failure, evidence, detail, report);
        }
        Event::Below(Below::Cancelled { owner }) => {
            crate::operation::completion_done(domain, owner);
            let id = *domain.sessions.get(&owner).expect("a session lives until its call has ended");
            let conversation = domain.peers.get(id).expect("a peer lives as its session").conversation;
            assert!(
                run::settle_reservation(&mut domain.run, conversation, owner, 0),
                "cancelled call held its reservation"
            );
            run::completion_settled(&mut domain.run, conversation, env.now);
            return session_step(domain, env, session::Event::Cancelled { owner });
        }
        Event::Below(Below::Done { owner, done }) => {
            crate::operation::command_done(domain, owner, &done);
            if room_for_content(domain, env, crate::facts::done_bytes(&done)) {
                domain.content.push(crate::Content::Tool { owner, done: done.clone() });
            }
            return session_step(domain, env, session::Event::Done { owner, done });
        }
    };
    run_step(domain, env, event);
}

fn usage(domain: &mut Domain, owner: Token, window: crate::UsageWindow) {
    if let Some(id) = domain.sessions.get(&owner)
        && let Some(peer) = domain.peers.get(*id)
        && let Some(account) = peer.account
    {
        domain.notices.push(Request::Usage { account, window });
    }
}

/// Settle a failed completion's lease and zero charge before applying failure policy.
fn failed(
    domain: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    failure: crate::llm::Failure,
    evidence: crate::llm::Evidence,
    detail: Box<[u8]>,
    report: crate::llm::Report,
) {
    let issued = crate::operation::completion_done(domain, owner);
    let grant = issued.grant;
    let retry_ok = issued.renewable
        || match grant {
            Some(name) => match domain.grants.get(&name.account) {
                Some(held) => held.name.generation > name.generation && held.expires > env.now,
                None => false,
            },
            None => false,
        };
    let id = *domain.sessions.get(&owner).expect("a session lives until its call has ended");
    let peer = domain.peers.get_mut(id).expect("a peer lives as its session");
    let conversation = peer.conversation;
    peer.report = report;
    assert!(run::settle_reservation(&mut domain.run, conversation, owner, 0), "failed call held its reservation");
    run::completion_settled(&mut domain.run, conversation, env.now);
    match failure {
        crate::llm::Failure::Unauthorized | crate::llm::Failure::SignedOut => {
            if let Some(grant) = grant
                && let Some(held) = domain.grants.get_mut(&grant.account)
                && !was_rejected(held, grant.generation)
            {
                held.rejected = Some(grant.generation);
                domain.notices.push(Request::Unauthorized { grant });
            }
        }
        crate::llm::Failure::Exhausted { retry_after } => {
            let peer = domain.peers.get_mut(id).expect("failed completion retains its peer");
            peer.retry_at = None;
            if let Some(reset) = retry_after {
                peer.retry_at = Some(env.now.saturating_add(reset));
            }
            if let Some(grant) = grant {
                domain.notices.push(Request::Limited { account: grant.account, reset: retry_after });
            }
        }
        crate::llm::Failure::Refused => {
            let code = domain.peers.get(id).expect("failed completion retains its peer").report.code.clone();
            if let Some(grant) = grant {
                domain.notices.push(Request::Refused { account: grant.account, code, reason: detail.clone() });
            }
        }
        crate::llm::Failure::Overloaded
        | crate::llm::Failure::RateLimited { .. }
        | crate::llm::Failure::Unavailable
        | crate::llm::Failure::TimedOut { .. }
        | crate::llm::Failure::ContextTooLong
        | crate::llm::Failure::Invalid
        | crate::llm::Failure::Program { .. }
        | crate::llm::Failure::Untooled
        | crate::llm::Failure::SessionGone
        | crate::llm::Failure::Unsupported
        | crate::llm::Failure::Limit { .. }
        | crate::llm::Failure::ApplicationLimit
        | crate::llm::Failure::Protocol
        | crate::llm::Failure::Cancelled => {}
    }
    session_step(domain, env, session::Event::Failed { owner, failure, evidence, detail, retry_ok });
}

/// Resume the one unsent main completion when its host has kept enough turns.
/// Settle the provider lease and its budget reservation before the session
/// may record usage or run decoded calls.
fn completed(domain: &mut Domain, env: &Env<Limits>, owner: Token, completion: crate::llm::Completion) {
    let issued = crate::operation::completion_done(domain, owner);
    capture(domain, env, owner, issued.name, &completion);
    let id = *domain.sessions.get(&owner).expect("a session lives until its call has ended");
    let conversation = domain.peers.get(id).expect("a peer lives as its session").conversation;
    let preview = session::preview_completion(&domain.session, owner, completion.usage, &completion.served);
    let overflow = match &preview {
        Err(end) => Some(end.clone()),
        Ok(price) => priced_overflow(run::completion_overflow(
            &domain.run,
            conversation,
            *price,
            translate::spend(1, completion.usage),
        )),
    };
    let charge = preview.unwrap_or_default();
    let within_reservation = run::settle_reservation(&mut domain.run, conversation, owner, charge);
    run::completion_settled(&mut domain.run, conversation, env.now);
    if !within_reservation {
        return session_step(domain, env, session::Event::Overflowed { owner, end: session::End::PriceOverflow });
    }
    if let Some(end) = overflow {
        return session_step(domain, env, session::Event::Overflowed { owner, end });
    }
    let peer = domain.peers.get_mut(id).expect("a peer lives as its session");
    let before = peer.tickets();
    let completion = peer.completion(completion, env.limits.decoded_call_bytes.min(env.limits.session.history_bytes));
    domain.tickets = domain.tickets.saturating_add(peer.tickets()).saturating_sub(before);
    session_step(domain, env, session::Event::Completed { owner, completion });
}

fn record_bytes(env: &Env<Limits>) -> u64 {
    limits::max_turn_bytes(&env.limits).expect("admitted record bound")
}

// Root and host reserve the same largest record before handoff. Include the
// entire optional envelope and its entries while both forms coexist.
fn display_fits(turn: &session::record::Turn, display: &session::record::TurnDisplay, env: &Env<Limits>) -> bool {
    let Some(ordinary) = turn.owned_bytes() else { return false };
    display.owned_bytes() <= record_bytes(env).saturating_sub(ordinary)
}

pub(crate) fn output_context(domain: &Domain, host_run: Token) -> Option<Id<StartContext>> {
    for (id, context) in &domain.starts {
        if context.host_run == host_run && !context.flow.done() {
            return Some(id);
        }
    }
    None
}

fn tell_output(
    domain: &mut Domain,
    host_run: Token,
    record: crate::flow::Record,
    request: Request,
    out: &mut Queue<Request>,
) {
    let id = output_context(domain, host_run).expect("a told record retains its start");
    domain.starts.get_mut(id).expect("live start").flow.push(record, request, out);
}

fn kept_output(domain: &mut Domain, _env: &Env<Limits>, run: Token, number: u32, part: bool) {
    let mut found = None;
    for (id, context) in &domain.starts {
        if context.run == Some(run) && !context.flow.done() {
            found = Some(id);
            break;
        }
    }
    if let Some(id) = found {
        let context = domain.starts.get_mut(id).expect("live start");
        context.flow.keep(part, number, &mut domain.notices);
        if context.flow.done() {
            domain.starts.retire(id);
        }
    }
}

fn disconnect_output(domain: &mut Domain, run: Token) {
    let mut found = None;
    for (id, context) in &domain.starts {
        if context.run == Some(run) && !context.flow.done() {
            found = Some(id);
            break;
        }
    }
    if let Some(id) = found {
        let context = domain.starts.get_mut(id).expect("live start");
        context.flow.disconnect(&mut domain.notices);
        if context.flow.done() {
            domain.starts.retire(id);
        }
    }
}

fn acknowledge(domain: &mut Domain, env: &Env<Limits>, run: Token, turn: u32) {
    run_step(domain, env, run::Event::Acknowledge { run, turn });
    kept_output(domain, env, run, turn, false);
    resume_pending(domain, env, run);
}

fn resume_pending(domain: &mut Domain, env: &Env<Limits>, run: Token) {
    let mut owners = List::with_capacity(domain.pending.len());
    for (owner, _) in &domain.pending {
        let id = *domain.sessions.get(owner).expect("held session");
        let conversation = domain.peers.get(id).expect("held peer").conversation;
        if run::owner(&domain.run, conversation) == Some(run) {
            owners.push(*owner).expect("bounded held sessions");
        }
    }
    for owner in &owners {
        let pending = domain.pending.remove(owner).expect("held completion");
        let mut emitted = Queue::uncapped();
        complete(domain, env, pending, &mut emitted);
        // Completion settlement is finite; transferring notices makes no more work.
        for _ in 0..emitted.len() {
            let request = emitted.pop().expect("the emitted completion notices are queued");
            domain.notices.push(request);
        }
    }
}

fn priced_overflow(failure: Option<run::RunFailure>) -> Option<session::End> {
    match failure {
        Some(run::RunFailure::Budget { exhausted: run::Exhausted::Overflow(run::Overflow::Spend), .. }) => {
            Some(session::End::PriceOverflow)
        }
        Some(run::RunFailure::Budget { exhausted: run::Exhausted::Overflow(run::Overflow::Usage), .. }) => {
            Some(session::End::UsageOverflow)
        }
        Some(_) | None => None,
    }
}

fn model_accounts(charter: &run::Charter, grants: &[crate::Grant], capacity: u32) -> Box<[u32]> {
    if charter.more.is_none() {
        return Box::new([]);
    }
    let mut accounts = List::with_capacity(capacity);
    for grant in grants {
        if !accounts.as_slice().contains(&grant.name.account) {
            accounts.push(grant.name.account).expect("start has room for its grants");
        }
    }
    for llm in core::iter::once(&charter.llm).chain(charter.models.iter()) {
        if let Some(account) = llm.account
            && !accounts.as_slice().contains(&account)
        {
            accounts.push(account).expect("all listed accounts already installed or granted at start");
        }
    }
    accounts.into_boxed()
}

fn model_reply(domain: &Domain, relay: run::RelayName, llm: run::charter::Llm) -> run::HostReply {
    use run::{HostReply, Invalid, ModelReply};
    let offered = match run::model_relay_run(&domain.run, relay) {
        Some(host_run) => output_context(domain, host_run),
        None => None,
    };
    let Some(context) = offered else { return HostReply::Model(ModelReply::Invalid(Invalid::Grants)) };
    if let Err(invalid) = domain.config.check_model(&llm) {
        return HostReply::Model(ModelReply::Invalid(invalid));
    }
    if let Some(account) = llm.account
        && !domain.starts.get(context).expect("admitted run retains its start").model_accounts.contains(&account)
    {
        return HostReply::Model(ModelReply::Invalid(Invalid::Grants));
    }
    HostReply::Model(ModelReply::Llm(llm))
}

fn models_declared(domain: &Domain, charter: &run::Charter) -> Result<(), run::Invalid> {
    domain.config.check_model(&charter.llm)?;
    for model in &charter.models {
        domain.config.check_model(model)?;
    }
    Ok(())
}

/// Delivers a hand-off from the run that waited on the ready list.
pub(crate) fn deliver(domain: &mut Domain, env: &Env<Limits>, handoff: Handoff) {
    let event = match handoff {
        Handoff::Close { peer } => {
            let peer = domain.peers.get(peer).expect("a close is forgotten when its peer goes");
            let session = peer.session.expect("the run closes a conversation once it has started");
            if run::cutting(&domain.run, peer.conversation) {
                session::Event::Cut { session }
            } else {
                session::Event::Close { session }
            }
        }
        Handoff::Answer { owner } => {
            let flight = domain.flights.remove(&owner).expect("a call is in flight until it is answered");
            match flight.answer {
                Due::Answered { feedback, spent } => session::Event::Answered {
                    owner,
                    text: feedback.text,
                    error: feedback.error,
                    spent,
                    after: session::After::Complete,
                },
                Due::Yielding { feedback, spent } => session::Event::Answered {
                    owner,
                    text: feedback.text,
                    error: feedback.error,
                    spent,
                    after: session::After::Yield,
                },
                Due::Withheld => session::Event::AnswerWithheld { owner },
                Due::Cancelled { spent } => session::Event::AnswerCancelled { owner, spent },
                Due::Waiting { .. } => unreachable!("a call is on the ready list once the run has returned it"),
            }
        }
    };
    session_step(domain, env, event);
}

#[expect(
    clippy::too_many_arguments,
    reason = "Start keeps the host-issued activation with its concrete admission fields"
)]
#[expect(clippy::too_many_lines, reason = "admission validates the prepared start before handing it to the run")]
fn start(
    domain: &mut Domain,
    env: &Env<Limits>,
    reply_to: ReplyTo,
    host_run: Token,
    activation: u64,
    identity: Option<run::Identity>,
    window: crate::Window,
    messages: Box<[run::Message]>,
    charter: run::Charter,
    workspace: Option<run::Workspace>,
    transcript: Option<session::record::Transcript>,
    answered: Box<[AnsweredCall]>,
    tell_parts: bool,
    parts: Box<[session::record::Resumed]>,
    model_accounts: Box<[u32]>,
) {
    let largest_turn = limits::max_turn_bytes(&env.limits).expect("representable turn cap");
    if window.turns == 0 || window.bytes < largest_turn {
        domain.notices.push(Request::Answer {
            read: None,
            to: reply_to,
            answer: run::Answer::Refused(run::Refusal::Invalid(run::Invalid::Window)),
            detail: Box::default(),
            cut_short: Box::default(),
        });
        return;
    }
    if domain.starts.is_full() {
        domain.notices.push(Request::Answer {
            read: None,
            to: reply_to,
            answer: run::Answer::Refused(run::Refusal::Busy),
            detail: Box::default(),
            cut_short: Box::default(),
        });
        return;
    }
    let compatible = match crate::feedback_bound(&env.limits.run) {
        Some(bytes) => bytes <= env.limits.session.delegated_result_bytes && env.limits.session.spend > 0,
        None => false,
    };
    if !compatible
        || env.limits.run.directories > env.limits.session.tools.repos
        || env.limits.run.directory_name_bytes > env.limits.session.tools.path_bytes
        || env.limits.run.host_path_bytes > env.limits.session.tools.host_path_bytes
    {
        domain.notices.push(Request::Answer {
            read: None,
            to: reply_to,
            answer: run::Answer::Refused(run::Refusal::Invalid(run::Invalid::Conversation)),
            detail: Box::default(),
            cut_short: Box::default(),
        });
        return;
    }
    let mut transcript = transcript;
    let (parts, answered) = if charter.resume {
        crate::resuming::select(transcript.as_ref(), parts, answered, &env.limits)
    } else {
        (None, answered)
    };
    if parts.is_none()
        && let Some(history) = &transcript
        && history.version == session::record::VERSION
        && history.turns.is_empty()
    {
        transcript = None;
    }
    let (transcript, answered, refused) = if charter.resume {
        match crate::waking::render(answered, &env.limits) {
            Some(text) if history_fits(transcript.as_ref(), &text, &env.limits) => (transcript, text, None),
            Some(_) | None => (None, Box::default(), Some(run::TranscriptRefusal::TooLarge)),
        }
    } else {
        (None, Box::default(), None)
    };
    let resumed = transcript.is_some();
    // A resume without a host identity keeps the run tree under the recorded
    // main key (smith/docs/design/domain/run-start.md, section 1.2). The run only mints when both are absent.
    let identity = match identity {
        Some(identity) => Some(identity),
        None => match transcript.as_ref() {
            Some(history) => match history.turns.first() {
                Some(turn) => match &turn.kind {
                    session::record::Kind::First(opener) | session::record::Kind::Window(opener) => {
                        Some(run::Identity::new(opener.affinity.key))
                    }
                    session::record::Kind::Ordinary => None,
                },
                None => match &parts {
                    Some(parts) => parts.identity(),
                    None => None,
                },
            },
            None => None,
        },
    };
    let context = StartContext {
        model_accounts,
        host_run,
        run: None,
        flow: crate::flow::Flow::new(window, tell_parts),
        background: crate::background::Background::new(),
        reply_to: Some(reply_to),
        transcript,
        answered,
        parts,
        refused,
    };
    let id = domain.starts.insert(context).expect("reserved original parent right before work");
    run_step(
        domain,
        env,
        run::Event::Start {
            reply_to: ReplyTo::new(id.token()),
            host_run,
            activation,
            identity,
            messages,
            window: run::Window { turns: window.turns, bytes: window.bytes, largest_turn },
            charter,
            workspace,
            transcript: Some(id.token()),
            resumed,
            tell_parts,
        },
    );
}

fn history_fits(transcript: Option<&session::record::Transcript>, answered: &[u8], limits: &Limits) -> bool {
    let cap = u64::from(limits.session.history_messages);
    let mut messages = 0_u64;
    let mut history_bytes = 0_u64;
    if let Some(transcript) = transcript {
        if skein_lib::len_u64(transcript.turns.len()) > cap {
            return false;
        }
        for turn in &transcript.turns {
            messages = match messages.checked_add(skein_lib::len_u64(turn.messages.len())) {
                Some(count) if count <= cap => count,
                Some(_) | None => return false,
            };
        }
        history_bytes = match transcript.owned_bytes() {
            Some(bytes) => bytes,
            None => return false,
        };
    }
    if messages > cap || skein_lib::len_u64(answered.len()) > u64::from(limits.run.answered_bytes) {
        return false;
    }
    let total = history_bytes.checked_add(skein_lib::len_u64(answered.len()));
    match total {
        Some(bytes) => match limits::record_payload(limits) {
            Some(cap) => bytes <= cap && bytes <= limits.session.history_bytes,
            None => false,
        },
        None => false,
    }
}

/// Routes what the child domains emitted, and what that leads to, until both
/// have emitted all they will in this entry point.
pub(crate) fn hand_off(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    // Moving the entrance's notices to the owner makes no child work.
    for _ in 0..domain.notices.len() {
        let notice = domain.notices.pop().expect("the entrance's notices are queued");
        out.push(notice);
    }
    run_handoffs(domain, env, out);
    // The finite synchronous chain is the entrance's session batch, sessions
    // opened/continued by it, one narrowed unsent completion, then its terminal.
    // Return/Close defer across reclaim; none of these batches can start another
    // delegated batch (skein/docs/foundation/programming-model.md, 2, 4.5).
    session_handoff_batch(domain, env, out);
    session_handoff_batch(domain, env, out);
    session_handoff_batch(domain, env, out);
    session_handoff_batch(domain, env, out);
    assert!(child_handoffs_drained(domain), "the synchronous causal batches finish before root return");
}

/// Drains the current session batch, including each request's causal run translation.
fn session_handoff_batch(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    for _ in 0..domain.session_out.len() {
        assert!(run_handoffs_drained(domain), "run translation precedes another session request");
        let request = domain.session_out.pop().expect("the session batch is queued");
        from_session(domain, env, request, out);
        run_handoffs(domain, env, out);
    }
}

/// An Open refusal can append run terminals; those emit no further synchronous run work.
fn run_handoffs(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    run_handoff_batch(domain, env, out);
    run_handoff_batch(domain, env, out);
    assert!(run_handoffs_drained(domain), "Open refusals and run terminals finish this translation");
}

fn run_handoff_batch(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    for _ in 0..domain.run_out.len() {
        let request = domain.run_out.pop().expect("the run batch is queued");
        from_run(domain, env, request, out);
    }
}

/// The causal run translation is complete before another session request.
fn run_handoffs_drained(domain: &Domain) -> bool {
    domain.run_out.is_empty()
}

/// Both children have finished their synchronous handoffs before root return.
fn child_handoffs_drained(domain: &Domain) -> bool {
    run_handoffs_drained(domain) && domain.session_out.is_empty()
}

fn run_step(domain: &mut Domain, env: &Env<Limits>, event: run::Event) {
    run::step(&mut domain.run, &run_env(env), event, &mut domain.run_out);
    crate::domain::child_facts_gathered_before_handoff(domain);
}

fn session_step(domain: &mut Domain, env: &Env<Limits>, event: session::Event) {
    session::step(&mut domain.session, &session_env(env), event, &mut domain.session_out);
    crate::domain::child_facts_gathered_before_handoff(domain);
}

/// Release the settled peer and move its last diagnostic with the run terminal.
fn ended_session(
    domain: &mut Domain,
    opener: Token,
    end: session::End,
    turns: u32,
    reported: session::llm::Usage,
    detail: Box<[u8]>,
    out: &mut Queue<Request>,
) -> run::Event {
    let run = run::owner(&domain.run, opener).expect("run outlives its conversation");
    let id = peer(domain, opener);
    let peer = domain.peers.get(id).expect("session retains peer");
    let model = peer.model;
    let account = peer.account;
    let retry_at = peer.retry_at;
    let report = peer.report.clone();
    if peer.is_main() {
        domain.pending.remove(&run);
    } else if peer.program
        && let Some(owner) = peer.session
    {
        out.push(Request::Lower(Lower::Close { owner }));
    }
    free(domain, id);
    run::Event::Ended {
        conversation: opener,
        end: translate::end(end, model, account, retry_at, report),
        spend: translate::spend(turns, reported),
        detail,
    }
}

/// One of the sessions' requests: out to the protocol layer, or to the run.
#[expect(clippy::too_many_lines, reason = "routes session requests and settles unsent grant waits before cancellation")]
fn from_session(domain: &mut Domain, env: &Env<Limits>, request: session::Request, out: &mut Queue<Request>) {
    let event = match request {
        session::Request::Priced { opener, spent, own_spent } => {
            run::Event::Priced { conversation: opener, own_spent, subtree_spent: spent }
        }
        session::Request::Part { opener, mut part } => {
            if let Some((host_run, number, turn, call, spent)) = run::part(&mut domain.run, opener) {
                part.call = call;
                part.body.spent = spent;
                let request = Request::Part { host_run, number, turn, part };
                tell_output(
                    domain,
                    host_run,
                    crate::flow::Record::Part { number, bytes: record_bytes(env) },
                    request,
                    out,
                );
            }
            return;
        }
        session::Request::Turn { opener, mut turn, display } => {
            let id = peer(domain, opener);
            if !domain.peers.get(id).expect("main binding lives through Turn").is_main() {
                if turn.kind.opens_window()
                    && turn.sequence != 1
                    && let Some((host_run, number, main_turn, call, spent)) = run::part(&mut domain.run, opener)
                {
                    let thread = match &turn.kind {
                        session::record::Kind::First(opening) | session::record::Kind::Window(opening) => {
                            opening.affinity.thread
                        }
                        session::record::Kind::Ordinary => 0,
                    };
                    turn.spent = spent;
                    let part =
                        session::record::Part { thread, call, kind: session::record::PartKind::Window, body: turn };
                    let request = Request::Part { host_run, number, turn: main_turn, part };
                    tell_output(
                        domain,
                        host_run,
                        crate::flow::Record::Part { number, bytes: record_bytes(env) },
                        request,
                        out,
                    );
                }
                return;
            }
            if let Some(host_run) = run::host_name(&domain.run, opener)
                && let Some(context) = output_context(domain, host_run)
            {
                domain.starts.get_mut(context).expect("start retained").parts = None;
            }
            let sequence = turn.sequence;
            let opens_window = turn.kind.opens_window();
            let display = match display {
                Some(display) if display_fits(&turn, &display, env) => Some(display),
                Some(_) | None => None,
            };
            let record = domain
                .turns
                .insert(TurnHandoff { turn: Some(turn), display })
                .expect("room for every queued session turn");
            run::Event::Turn { conversation: opener, record: record.token(), sequence, opens_window }
        }
        session::Request::RateLimitWait { opener, until } => {
            let host_run = run::host_name(&domain.run, opener).expect("waiting session retains its run");
            return out.push(Request::Long { host_run, operation: Operation::Completion, until });
        }
        session::Request::RateLimitWaitDone { opener } => {
            let host_run = run::host_name(&domain.run, opener).expect("waiting session retains its run");
            return out.push(Request::LongDone { host_run });
        }
        session::Request::RateLimitOutlastsSession { opener, retry_after } => {
            let id = peer(domain, opener);
            let peer = domain.peers.get_mut(id).expect("session retains peer through its terminal");
            let account = peer.account.expect("the failed call issued with this account's grant");
            peer.retry_at = Some(env.now.saturating_add(retry_after));
            return out.push(Request::Limited { account, reset: Some(retry_after) });
        }
        session::Request::Complete {
            owner,
            name,
            prompt,
            deadlines,
            max_completion_bytes,
            max_completion_blocks,
            max_failure_bytes,
        } => {
            let pending = PendingCompletion {
                owner,
                name,
                prompt,
                deadlines,
                max_completion_bytes,
                max_completion_blocks,
                max_failure_bytes,
            };
            return complete(domain, env, pending, out);
        }
        session::Request::Yield { owner } => return out.push(Request::Lower(Lower::Yield { owner })),
        session::Request::Cancel { owner } => {
            let id = *domain.sessions.get(&owner).expect("a call owner retains its session");
            let conversation = domain.peers.get(id).expect("session retains peer").conversation;
            let _run = run::owner(&domain.run, conversation).expect("run outlives its session");
            if domain.grant_waits.remove(&owner).is_some() {
                let host_run = run::host_name(&domain.run, conversation).expect("session retains run");
                out.push(Request::LongDone { host_run });
                return session_step(domain, env, session::Event::Cancelled { owner });
            }
            if domain.pending.remove(&owner).is_some() {
                return session_step(domain, env, session::Event::Cancelled { owner });
            }
            return out.push(Request::Lower(Lower::Cancel { owner }));
        }
        session::Request::Io { owner, op, deadline } => {
            crate::operation::command(domain, owner, &op, deadline, out);
            return out.push(Request::Lower(Lower::Io { owner, op, deadline }));
        }
        session::Request::Job { owner, act } => {
            crate::operation::job(domain, env, owner, act, out);
            return out.push(Request::Lower(Lower::Job { owner, act }));
        }
        session::Request::CancelIo { owner } => return out.push(Request::Lower(Lower::CancelIo { owner })),
        session::Request::JobsCancelled { opener } => run::Event::JobsCancelled { conversation: opener },
        session::Request::Opened { opener, session } => {
            let id = peer(domain, opener);
            domain.peers.get_mut(id).expect("found above").session = Some(session);
            let fresh = domain.sessions.insert(session, id).expect("a peer for every session");
            assert!(fresh.is_none(), "a session opens once");
            run::Event::Started { conversation: opener, peer: session }
        }
        session::Request::Yielded { opener, stop, text } => {
            let id = peer(domain, opener);
            let peer = domain.peers.get_mut(id).expect("found above");
            let text = peer.yielded_text(text);
            let forgotten = peer.forget_asks(&env.limits.session);
            domain.tickets = domain.tickets.saturating_sub(forgotten);
            let held = if stop == session::Yield::Done && !text.is_empty() {
                held_work(domain, id, env.now, out)
            } else {
                None
            };
            run::Event::Yielded { conversation: opener, stop: translate::stop(stop), text, held }
        }
        session::Request::Used { opener, usage } => {
            run::Event::Used { conversation: opener, spend: translate::spend(1, usage) }
        }
        session::Request::Ended { opener, end, turns, usage: _, reported, detail } => {
            ended_session(domain, opener, end, turns, reported, detail, out)
        }
        session::Request::Delegate { owner, opener, call, deadline, origin } => {
            delegated(domain, env, owner, opener, call, deadline, origin, out)
        }
        session::Request::Withdraw { owner } => {
            let flight = domain.flights.get_mut(&owner).expect("a call is withdrawn while it is in flight");
            flight.withdrawn = true;
            match &flight.answer {
                Due::Waiting { .. } => {}
                // The answer won the race: the run has returned it.
                Due::Answered { .. } | Due::Yielding { .. } | Due::Withheld | Due::Cancelled { .. } => return,
            }
            let conversation = domain.peers.get(flight.peer).expect("a peer outlives its calls").conversation;
            run::Event::Withdraw { conversation, call: owner }
        }
    };
    run_step(domain, env, event);
}

/// Transfer one live ask into a pending terminal right, retaining its complete
/// historical origin. The session's expiry bounds the call; only its
/// terminal releases this flight.
#[expect(clippy::too_many_arguments, reason = "the sibling hands down the call's original address and deadline")]
fn delegated(
    domain: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    opener: Token,
    call: Token,
    deadline: skein_lib::Time,
    origin: session::record::Origin,
    out: &mut Queue<Request>,
) -> run::Event {
    let id = peer(domain, opener);
    let activation = domain.peers.get(id).expect("found above").activation;
    let ask = domain.peers.get_mut(id).expect("found above").take(call);
    domain.tickets = domain.tickets.saturating_sub(1);
    let held = if ask == run::Ask::Wait { held_work(domain, id, env.now, out) } else { None };
    let omit_on_cut = match &ask {
        run::Ask::Save | run::Ask::Wait | run::Ask::Host { .. } | run::Ask::SubAgent { .. } => true,
        run::Ask::Deliver { .. } | run::Ask::Finish { .. } => false,
    };
    let finish = match run::conversation_charter(&domain.run, opener) {
        Some(charter) if charter.conversation => finish_reply(&ask, env.limits.run.outcome_bytes),
        Some(_) | None => None,
    };
    let flight = Flight { peer: id, withdrawn: false, omit_on_cut, answer: Due::Waiting { finish } };
    let fresh = domain.flights.insert(owner, flight).expect("room for a batch of each session");
    assert!(fresh.is_none(), "a session names its calls in flight apart");
    run::Event::Delegated {
        conversation: opener,
        call: owner,
        ask,
        deadline,
        held,
        name: run::CallName { activation, completion: run::call_turn(&domain.run, opener), position: origin.position },
    }
}

fn held_work(
    domain: &mut Domain,
    id: Id<Peer>,
    now: skein_lib::Time,
    out: &mut Queue<Request>,
) -> Option<run::HeldWork> {
    let peer = domain.peers.get(id).expect("live peer");
    if !peer.is_main() {
        return None;
    }
    if let Some((first, count)) = domain.session.uncollected_jobs(peer.session?) {
        return Some(run::HeldWork::Jobs(run::HeldJobs { first, count }));
    }
    if !peer.program {
        return None;
    }
    let host_run = run::host_name(&domain.run, peer.conversation)?;
    let id = output_context(domain, host_run)?;
    crate::background::expire(domain, id, now, out);
    domain.starts.get(id).expect("retained activation").background.held()
}

/// Price a conversational reply in the finish call's reserved feedback slot. Only an
/// accepted finish publishes the text, in the same settled turn as the tool call.
fn finish_reply(ask: &run::Ask, bound: u64) -> Option<crate::Feedback> {
    use run::outcome::Declared;
    let words = match ask {
        run::Ask::Finish { outcome } => match outcome {
            Declared::Report(report) => report.text.as_ref(),
            Declared::Failure(failure) => failure.reason.as_ref(),
            Declared::Verdict(verdict) => verdict.text.as_ref(),
            Declared::Change(_) => return None,
        },
        run::Ask::Save
        | run::Ask::Wait
        | run::Ask::Host { .. }
        | run::Ask::SubAgent { .. }
        | run::Ask::Deliver { .. } => return None,
    };
    if words.is_empty() || skein_lib::len_u64(words.len()) > bound || !skein_lib::bytes::is_utf8(words) {
        return None;
    }
    let accepted = b"accepted\n";
    let mut text = skein_lib::Writer::new(accepted.len().checked_add(words.len())?);
    text.put(accepted).expect("measured feedback");
    text.put(words).expect("measured feedback");
    Some(crate::Feedback { text: text.finish(), error: false })
}

fn call_feedback(answer: &mut Due, result: run::Returned, cap: u64) -> crate::Feedback {
    match answer {
        Due::Waiting { finish } => {
            if let Some(finish) = finish.take()
                && result == run::Returned::Accepted
            {
                return finish;
            }
        }
        Due::Answered { .. } | Due::Yielding { .. } | Due::Withheld | Due::Cancelled { .. } => {
            unreachable!("one result per delegated call")
        }
    }
    crate::feedback(result, cap).expect("compatible canonical receiving cap was checked before any effect")
}

// A disconnect cuts the session before a provider terminal can start a tool
// batch. The normal hand-off waits a pass so an in-order completion can settle.
fn close_session(domain: &mut Domain, session: Token) -> Option<session::Event> {
    if let Some(host_run) = crate::background::host_run(domain, session)
        && let Some(start) = output_context(domain, host_run)
    {
        crate::background::close(domain, start);
    }
    let id = *domain.sessions.get(&session)?;
    let conversation = domain.peers.get(id).expect("session retains peer").conversation;
    if let Some(run) = run::owner(&domain.run, conversation) {
        for (_, context) in &domain.starts {
            if context.run == Some(run) && context.flow.disconnected() {
                return Some(session::Event::Cut { session });
            }
        }
    }
    domain.ready.defer(Handoff::Close { peer: id });
    None
}

/// One of the run's requests: out to the protocol layer, or to the sessions.
#[expect(clippy::too_many_lines, reason = "one exhaustive run-to-root vocabulary translation")]
fn from_run(domain: &mut Domain, env: &Env<Limits>, request: run::Request, out: &mut Queue<Request>) {
    let event = match request {
        run::Request::CompletionReady { conversation } => {
            let id = peer(domain, conversation);
            let owner = domain.peers.get(id).expect("retained peer").session.expect("started session");
            if let Some(pending) = domain.pending.remove(&owner) {
                complete(domain, env, pending, out);
            }
            return;
        }
        run::Request::HostCall { host_run, relay, name, ask, deadline } => {
            return out.push(Request::HostCall { host_run, relay, name, ask, deadline });
        }
        run::Request::WithdrawHost { relay } => return out.push(Request::WithdrawHost { relay }),
        run::Request::MessageRefused { host_run, name, reason } => {
            return out.push(Request::MessageRefused { host_run, name, reason });
        }
        run::Request::Admitted { host_run, run } => {
            let id = output_context(domain, host_run).expect("admission retains its start");
            domain.starts.get_mut(id).expect("retained start").run = Some(run);
            return out.push(Request::Admitted { host_run, run });
        }
        run::Request::Answer { to, answer, read, detail } => {
            let id = Id::<StartContext>::from_token(to.into_token());
            let cut_short = crate::background::cut_short(domain, id);
            let context = domain.starts.get_mut(id).expect("root issued the start reply binding");
            let to = context.reply_to.take().expect("one terminal consumes the parent right");
            context.transcript = None;
            context.answered = Box::default();
            context.parts = None;
            let request = Request::Answer { to, answer, read, detail, cut_short };
            context.flow.push(crate::flow::Record::Answer, request, out);
            if context.flow.done() {
                domain.starts.retire(id);
            }
            return;
        }
        run::Request::Waiting { host_run, read } => return out.push(Request::Waiting { host_run, read }),
        run::Request::Turn { host_run, record, number, position, opens_window, read, spent } => {
            let id = Id::<TurnHandoff>::from_token(record);
            let handoff = domain.turns.get_mut(id).expect("root issued the concrete turn binding");
            let turn = handoff.turn.take().expect("one output takes the concrete body");
            assert_eq!(turn.sequence, position, "run and record name the same conversation turn");
            let display = handoff.display.take();
            domain.turns.retire(id);
            let request = Request::Turn { host_run, number, position, opens_window, read, spent, turn, display };
            tell_output(domain, host_run, crate::flow::Record::Turn { number, bytes: record_bytes(env) }, request, out);
            return;
        }
        run::Request::Checking { host_run, deadline } => {
            return out.push(Request::Long { host_run, operation: Operation::Checks, until: deadline });
        }
        run::Request::ChecksEnded { host_run } => return out.push(Request::LongDone { host_run }),
        run::Request::Save { host_run, owner, name, deadline } => {
            return out.push(Request::Save { host_run, owner, name, deadline });
        }
        run::Request::Deliver { host_run, owner, change, name, deadline } => {
            return out.push(Request::Deliver { host_run, owner, change, name, deadline });
        }
        run::Request::Read { owner, at, max, deadline } => {
            return out.push(Request::Lower(Lower::Read { owner, at, max, deadline }));
        }
        run::Request::ProbeHooks { owner, at, deadline } => {
            return out.push(Request::Lower(Lower::ProbeHooks { owner, at, deadline }));
        }
        run::Request::Check { owner, program, results, bound, cap, tail } => {
            return out.push(Request::Lower(Lower::Check { owner, program, results, bound, cap, tail }));
        }
        run::Request::Abort { owner } => return out.push(Request::Lower(Lower::Abort { owner })),
        run::Request::Open { conversation, opening } => {
            return open(domain, env, conversation, opening, out);
        }
        run::Request::Say { peer, text } => session::Event::Continue { session: peer, content: text },
        run::Request::Yield { peer } => session::Event::Yield { session: peer },
        run::Request::CancelJobs { peer } => session::Event::CancelJobs { session: peer },
        run::Request::Close { peer } => {
            let Some(event) = close_session(domain, peer) else { return };
            event
        }
        run::Request::Return { call, result, spent } => {
            let flight = domain.flights.get_mut(&call).expect("the run returns a call in flight");
            let conversation = domain.peers.get(flight.peer).expect("flight retains peer").conversation;
            if (flight.omit_on_cut && run::cutting(&domain.run, conversation))
                || (flight.withdrawn && result == run::Returned::Cancelled)
            {
                flight.answer = Due::Cancelled { spent };
            } else if result == run::Returned::Withheld {
                flight.answer = Due::Withheld;
            } else {
                let yields = match &result {
                    run::Returned::Crossed { .. } | run::Returned::Waited { .. } => true,
                    run::Returned::Withheld
                    | run::Returned::HostAnswered(_)
                    | run::Returned::HostUnknown
                    | run::Returned::HostTooLarge { .. }
                    | run::Returned::HostReportedTooLarge
                    | run::Returned::HostRejected(_)
                    | run::Returned::Delivered(_)
                    | run::Returned::Nothing(_)
                    | run::Returned::DeliveryRefused(_)
                    | run::Returned::Accepted
                    | run::Returned::Rejected { .. }
                    | run::Returned::ChecksFailed { .. }
                    | run::Returned::ChecksNotJudged { .. }
                    | run::Returned::Stale
                    | run::Returned::DeliveryFailed { .. }
                    | run::Returned::Cancelled
                    | run::Returned::TimedOut
                    | run::Returned::Busy
                    | run::Returned::Answered { .. }
                    | run::Returned::Unanswered { .. }
                    | run::Returned::Refused { .. } => false,
                };
                let feedback = call_feedback(&mut flight.answer, result, env.limits.session.delegated_result_bytes);
                flight.answer =
                    if yields { Due::Yielding { feedback, spent } } else { Due::Answered { feedback, spent } };
            }
            return domain.ready.defer(Handoff::Answer { owner: call });
        }
    };
    session_step(domain, env, event);
}

/// Unsent session request moved into one concrete root admission cell. Its
/// source prompt already owns the receiving reservation; no extra copy is made
/// until the pure run gate accepts.
#[derive(Debug)]
pub(crate) struct PendingCompletion {
    owner: Token,
    name: crate::llm::CompletionName,
    prompt: session::llm::Prompt,
    deadlines: smith_domain_session::Deadlines,
    max_completion_bytes: u64,
    max_completion_blocks: u32,
    max_failure_bytes: u32,
}

fn denied_budget(exhausted: run::Exhausted) -> session::BudgetDenial {
    match exhausted {
        run::Exhausted::Turns => session::BudgetDenial::Turns,
        run::Exhausted::Spend => session::BudgetDenial::Spend,
        run::Exhausted::Time => session::BudgetDenial::Time,
        run::Exhausted::Tokens(_) | run::Exhausted::Overflow(_) => {
            unreachable!("receiving and overflow failures close the run")
        }
    }
}

fn completion_input(peer: &Peer, prompt: &session::llm::Prompt) -> Option<u64> {
    prompt.input_bytes()?.checked_add(peer.declaration_bytes()?)
}

fn pending_permit(
    domain: &mut Domain,
    conversation: Token,
    env: &Env<Limits>,
    pending: &PendingCompletion,
) -> run::CompletionPermit {
    if domain.config.program(run::charter::Endpoint(pending.prompt.endpoint.0)).is_some() {
        return run::completion_permit(&mut domain.run, conversation, env.now, run::Most::Unreserved);
    }
    match run::completion_permit(&mut domain.run, conversation, env.now, run::Most::Bounded(0)) {
        run::CompletionPermit::Allowed => {}
        permit @ (run::CompletionPermit::Final { .. }
        | run::CompletionPermit::Held
        | run::CompletionPermit::Denied(_)
        | run::CompletionPermit::Closing) => return permit,
    }
    let id = *domain.sessions.get(&pending.owner).expect("pending session");
    let peer = domain.peers.get(id).expect("session retains peer");
    let most = match completion_input(peer, &pending.prompt) {
        Some(bytes) => {
            session::preview_reservation(&domain.session, pending.owner, bytes, 0, pending.prompt.max_tokens)
        }
        None => None,
    };
    match most {
        Some(most) => run::completion_permit(&mut domain.run, conversation, env.now, run::Most::Bounded(most)),
        None => run::CompletionPermit::Denied(run::Exhausted::Spend),
    }
}

#[expect(clippy::too_many_lines, reason = "the completion seam keeps offering, admission and publication in order")]
fn complete(domain: &mut Domain, env: &Env<Limits>, pending: PendingCompletion, out: &mut Queue<Request>) {
    let owner = pending.owner;
    let id = *domain.sessions.get(&owner).expect("a session asks for completions once it has opened");
    let conversation = domain.peers.get(id).expect("a peer lives as its session").conversation;
    if let Some(text) = run::offer_messages(&mut domain.run, conversation, &env.limits.run) {
        drop(pending);
        session::append_messages(&mut domain.session, &session_env(env), owner, text, &mut domain.session_out);
        crate::domain::child_facts_gathered_before_handoff(domain);
        return;
    }
    // Admission precedes grant lookup, prompt cloning, lease retention
    // and every Client effect. This completion is still unsent.
    match pending_permit(domain, conversation, env, &pending) {
        run::CompletionPermit::Allowed | run::CompletionPermit::Final { note: None } => {}
        run::CompletionPermit::Final { note: Some(note) } => {
            drop(pending);
            let choice = domain.peers.get(id).expect("session retains peer").final_choice();
            let names = domain.peers.get(id).expect("session retains peer").retained_choice(choice.clone());
            return session_step(domain, env, session::Event::Narrowed { owner, note, choice, names });
        }
        run::CompletionPermit::Held => {
            let old = domain.pending.insert(owner, pending).expect("one held completion per conversation");
            assert!(old.is_none(), "only one unsent completion per conversation");
            return;
        }
        run::CompletionPermit::Denied(exhausted) => {
            let reason = denied_budget(exhausted);
            return session_step(domain, env, session::Event::BudgetDenied { owner, reason });
        }
        run::CompletionPermit::Closing => {
            run::close_drained(&mut domain.run, conversation, env.now, &mut domain.run_out);
            crate::domain::child_facts_gathered_before_handoff(domain);
            return session_step(domain, env, session::Event::UnsentClosed { owner });
        }
    }
    // A grant wait precedes reservation: no spend remains held while its renewal waits.
    let account = domain.peers.get(id).expect("session retains peer").account;
    if let Some(account) = account {
        let waiting = match domain.grants.get(&account) {
            Some(grant) => grant.expires <= env.now && grant.renewable,
            None => true,
        };
        if waiting && domain.renewals_held {
            let host_run = run::host_name(&domain.run, conversation).expect("session retains run");
            let until = pending.deadlines.whole;
            let old = domain.grant_waits.insert(owner, pending).expect("one wait per session");
            assert!(old.is_none(), "the previous grant wait ended");
            out.push(Request::Long { host_run, operation: Operation::Grant, until });
            return;
        }
    }
    let PendingCompletion {
        owner,
        name,
        prompt,
        deadlines,
        max_completion_bytes,
        max_completion_blocks,
        max_failure_bytes,
    } = pending;
    let peer = domain.peers.get_mut(id).expect("a peer lives as its session");
    // What the last completion asked and the session did not dispatch,
    // it never will.
    let forgotten = peer.forget_asks(&env.limits.session);
    domain.tickets = domain.tickets.saturating_sub(forgotten);
    let account = peer.account;
    let program = domain.config.program(run::charter::Endpoint(prompt.endpoint.0)).is_some();
    let input_bytes = if program { None } else { completion_input(peer, &prompt) };
    let prompt = peer.prompt(prompt);
    let reservation = if program {
        Some(run::Most::Unreserved)
    } else {
        match input_bytes {
            Some(bytes) => match session::reserve_completion(&mut domain.session, owner, bytes, 0, prompt.max_tokens) {
                Some(most) => Some(run::Most::Bounded(most)),
                None => None,
            },
            None => None,
        }
    };
    let Some(most) = reservation else {
        return session_step(domain, env, session::Event::BudgetDenied { owner, reason: session::BudgetDenial::Spend });
    };
    match run::reserve(&mut domain.run, conversation, owner, most) {
        Ok(()) => {}
        Err(exhausted) => {
            let reason = match exhausted {
                run::Exhausted::Turns => session::BudgetDenial::Turns,
                run::Exhausted::Time => session::BudgetDenial::Time,
                run::Exhausted::Spend | run::Exhausted::Tokens(_) | run::Exhausted::Overflow(_) => {
                    session::BudgetDenial::Spend
                }
            };
            return session_step(domain, env, session::Event::BudgetDenied { owner, reason });
        }
    }
    let mut renewable = true;
    let grant = match account {
        Some(account) => match domain.grants.get(&account) {
            Some(held) if held.expires > env.now => {
                renewable = held.renewable;
                Some(held.name)
            }
            Some(_) | None => return unsent_unauthorized(domain, env, conversation, owner),
        },
        None => None,
    };
    crate::operation::begin_completion(
        domain,
        owner,
        crate::domain::IssuedCompletion { renewable, grant, name },
        conversation,
        deadlines.whole,
        out,
    );
    out.push(Request::Lower(Lower::Complete {
        owner,
        name,
        grant,
        prompt,
        deadlines,
        max_completion_bytes,
        max_completion_blocks,
        max_failure_bytes,
        decoded_call_bytes: env.limits.decoded_call_bytes,
    }));
}

/// Settle the reservation of a named account whose grant has lapsed.
fn unsent_unauthorized(domain: &mut Domain, env: &Env<Limits>, conversation: Token, owner: Token) {
    assert!(run::settle_reservation(&mut domain.run, conversation, owner, 0), "unsent call held its reservation");
    session_step(
        domain,
        env,
        session::Event::Failed {
            owner,
            retry_ok: true,
            failure: crate::llm::Failure::Unauthorized,
            evidence: crate::llm::Evidence::Unsent,
            detail: Box::default(),
        },
    );
}

/// Resolve the selected LLM through the charter's main-first numbering.
fn model_index(domain: &Domain, conversation: Token, opening: &run::Opening) -> u32 {
    let charter = run::conversation_charter(&domain.run, conversation).expect("run owns the conversation it opens");
    let children = u32::try_from(charter.models.len()).expect("admitted model count fits u32");
    if opening.given {
        return children.checked_add(opening.ordinal).expect("bounded model count and child ordinal");
    }
    for index in 0..=children {
        match charter.model(index) {
            Some(candidate) if candidate == &opening.llm => return index,
            Some(_) | None => {}
        }
    }
    unreachable!("a conversation opens on one of its charter's LLMs")
}

/// Host rate/share translation and concrete restore admission precede effects.
/// Session alone prices, while token ceilings remain receiving limits.
#[expect(
    clippy::too_many_lines,
    reason = "one prepared opening crosses the run/session boundary with optional cut history"
)]
fn open(domain: &mut Domain, env: &Env<Limits>, conversation: Token, opening: run::Opening, out: &mut Queue<Request>) {
    let endpoint = opening.llm.endpoint;
    let model = model_index(domain, conversation, &opening);
    let program = domain.config.program(endpoint);
    let uses_program = program.is_some();
    let progress = domain.config.progress(&opening.llm);
    let allowance = domain.config.protocol_allowance(&opening.llm);
    let activation = opening.activation;
    let account = opening.llm.account;
    let dialect = opening.llm.dialect;
    let prices = opening.llm.prices;
    let speed = translate::speed(opening.llm.speed.as_ref());
    let budget = opening.budget.spend;
    let (mut transcript, answered) = match opening.transcript {
        Some(binding) => {
            let context = domain.starts.get_mut(Id::from_token(binding)).expect("root issued the restore binding");
            match context.refused.take() {
                Some(reason) => {
                    return run_step(
                        domain,
                        env,
                        run::Event::Ended {
                            conversation,
                            end: run::End::TranscriptRefused { reason },
                            spend: Spend::ZERO,
                            detail: Box::default(),
                        },
                    );
                }
                None => (context.transcript.take(), mem::replace(&mut context.answered, Box::new([]))),
            }
        }
        None => (None, Box::default()),
    };
    let mut cut = None;
    let mut fallback_answers = None;
    let mut window_answers = None;
    if let Some((host_run, position)) = run::resume_position(&domain.run, conversation)
        && let Some(context) = output_context(domain, host_run)
        && let Some(parts) = &domain.starts.get(context).expect("start retained").parts
    {
        match parts.build(position, transcript.clone(), &env.limits) {
            Some((history, answer)) => {
                transcript = Some(history);
                cut = Some(answer);
                if position.is_none() {
                    fallback_answers = Some(parts.fallback_answers.clone());
                }
            }
            None => {
                if let Some(position) = position
                    && let Some((history, answers)) = parts.window(position)
                {
                    transcript = Some(history);
                    window_answers = Some(answers);
                }
            }
        }
    }
    let window_llm = resumed_model(
        &domain.config,
        run::conversation_charter(&domain.run, conversation).expect("run owns its conversation"),
        &opening.llm,
        dialect,
        transcript.as_ref(),
    );
    let Some((mut spec, offered)) = translate::spec(opening, env.limits.session.budget, progress, program) else {
        // Refused at the conversations' entrance, in the run's terms.
        let ended =
            run::Event::Ended { conversation, end: run::End::Invalid, spend: Spend::ZERO, detail: Box::default() };
        return run_step(domain, env, ended);
    };
    let Some(protocol_allowance) = spec.protocol_allowance.checked_add(allowance) else {
        return run_step(
            domain,
            env,
            run::Event::Ended { conversation, end: run::End::Invalid, spend: Spend::ZERO, detail: Box::default() },
        );
    };
    spec.protocol_allowance = protocol_allowance;
    let fallback_prompt = match fallback_answers {
        Some(answers) => {
            let mut prompt = List::with_capacity(
                u32::try_from(answers.len().saturating_add(spec.prompt.len())).expect("bounded waking text"),
            );
            for byte in answers.iter().chain(spec.prompt.iter()) {
                prompt.push(*byte).expect("measured waking text");
            }
            Some(prompt.into_boxed())
        }
        None => None,
    };
    if !answered.is_empty() {
        let Some(length) = answered.len().checked_add(spec.prompt.len()) else {
            return run_step(
                domain,
                env,
                run::Event::Ended {
                    conversation,
                    end: run::End::TranscriptRefused { reason: run::TranscriptRefusal::TooLarge },
                    spend: Spend::ZERO,
                    detail: Box::default(),
                },
            );
        };
        let mut prompt = List::with_capacity(u32::try_from(length).expect("admitted waking prompt length"));
        for byte in answered.iter().chain(spec.prompt.iter()) {
            prompt.push(*byte).expect("measured prompt length");
        }
        spec.prompt = prompt.into_boxed();
    }
    if let Some(cut) = &cut
        && spec.affinity.thread != 0
    {
        spec.budget.turns = spec.budget.turns.saturating_sub(cut.answers);
    }
    if let Some(answers) = window_answers {
        spec.budget.turns = spec.budget.turns.saturating_sub(answers);
        if let Some(history) = &transcript
            && let Some(first) = history.turns.first()
        {
            match &first.kind {
                session::record::Kind::First(opener) | session::record::Kind::Window(opener) => {
                    if let Some(system) = &opener.system {
                        spec.system.clone_from(system);
                    }
                }
                session::record::Kind::Ordinary => {}
            }
        }
    }
    prepare_cut(&mut cut, &spec, env);
    let mut peer = Peer::new(conversation, activation, account, model, offered, &env.limits.session);
    peer.program = uses_program;
    peer.fallback_prompt = fallback_prompt;
    let id = domain.peers.insert(peer).expect("a peer for every conversation the run has");
    let fresh = domain.conversations.insert(conversation, id).expect("a peer for every conversation");
    assert!(fresh.is_none(), "the run names its conversations apart");
    let opening = Box::new(session::record::Opening {
        spec,
        window_llm,
        dialect,
        prices: translate::prices(prices),
        speed,
        budget,
        transcript,
        answered: Box::default(),
        cut,
        withheld: Some(Box::from(crate::peer::WAIT_NAME)),
    });
    if let Some(cut) = &opening.cut {
        let peer = domain.peers.get_mut(id).expect("inserted peer");
        let request = Lower::Classify {
            owner: conversation,
            content: cut.content.clone(),
            tools: opening.spec.authority.grants,
            served: peer.served(),
            asker: if peer.is_main() { crate::llm::Asker::Main } else { crate::llm::Asker::Child },
            decoded_call_bytes: env.limits.decoded_call_bytes,
        };
        peer.opening = Some(opening);
        out.push(Request::Lower(request));
    } else {
        session_step(domain, env, session::Event::Open { opener: conversation, opening });
    }
}

fn prepare_cut(cut: &mut Option<session::record::Cut>, spec: &session::Spec, env: &Env<Limits>) {
    if let Some(cut) = cut {
        // A withheld wait receives the waking prompt rather than entering live waiting.
        let mut results = List::with_capacity(env.limits.session.completion_blocks);
        for result in &cut.results {
            results.push(result.clone()).expect("bounded cut results");
        }
        for block in &cut.content {
            let Some(call) = block.tool_call() else { continue };
            if call.name.as_ref() == crate::peer::WAIT_NAME && !cut_result(&cut.results, &call.id) {
                results
                    .push(session::llm::Block::ToolResult {
                        id: call.id.clone(),
                        result: session::llm::Returned::Text { text: spec.prompt.clone(), error: false, replay: None },
                    })
                    .expect("one result per cut call");
                cut.waking_in_result = true;
            }
        }
        cut.results = results.into_boxed();
    }
}

fn cut_result(results: &[session::llm::Block], wanted: &[u8]) -> bool {
    for result in results {
        match result {
            session::llm::Block::ToolResult { id, .. } if id.as_ref() == wanted => return true,
            session::llm::Block::ToolResult { .. }
            | session::llm::Block::ToolCall(_)
            | session::llm::Block::Text { .. }
            | session::llm::Block::Refusal { .. }
            | session::llm::Block::Opaque { .. } => {}
        }
    }
    false
}

fn classified(domain: &mut Domain, env: &Env<Limits>, owner: Token, completion: Option<crate::llm::Completion>) {
    let Some(id) = domain.conversations.get(&owner).copied() else { return };
    let peer = domain.peers.get_mut(id).expect("classifying peer");
    let Some(mut opening) = peer.opening.take() else { return };
    match completion {
        Some(completion) => {
            peer.fallback_prompt = None;
            let cut = opening.cut.as_mut().expect("classifying a cut answer");
            let before = peer.tickets();
            let completion = peer.resumed(
                completion,
                &cut.results,
                env.limits.decoded_call_bytes.min(env.limits.session.history_bytes),
            );
            domain.tickets = domain.tickets.saturating_add(peer.tickets()).saturating_sub(before);
            cut.content = completion.content;
        }
        None => {
            if let Some(prompt) = peer.fallback_prompt.take() {
                opening.spec.prompt = prompt;
            }
            let cut = opening.cut.take().expect("classifying cut");
            if let Some(mut history) = opening.transcript.take() {
                let mut turns = List::with_capacity(cut.previous);
                for turn in history.turns.into_iter().take(usize::try_from(cut.previous).expect("bounded prefix")) {
                    turns.push(turn).expect("bounded prefix");
                }
                history.turns = turns.into_boxed();
                if cut.previous > 0 {
                    opening.transcript = Some(history);
                }
            }
        }
    }
    if opening.cut.is_some() {
        run::resume_answer(&mut domain.run, owner, env.now);
        if let Some((host_run, None)) = run::resume_position(&domain.run, owner)
            && let Some(context) = output_context(domain, host_run)
            && let Some(parts) = &domain.starts.get(context).expect("retained start").parts
        {
            for (position, delivery) in &parts.deliveries {
                run::recover_delivery(&mut domain.run, owner, *position, delivery.clone());
            }
        }
    }
    session_step(domain, env, session::Event::Open { opener: owner, opening });
}

/// Select charter quantities for a saved window, falling back to main for an unnamed model.
fn resumed_model(
    config: &crate::Config,
    charter: &run::Charter,
    main: &run::charter::Llm,
    dialect: u32,
    transcript: Option<&session::record::Transcript>,
) -> Option<session::record::Llm> {
    let last = match transcript {
        Some(history) => {
            let first = history.turns.first()?;
            if history.endpoint != Some(session::llm::Endpoint(main.endpoint.0)) || history.dialect != dialect {
                return None;
            }
            match &first.kind {
                session::record::Kind::First(opener) | session::record::Kind::Window(opener) => {
                    if opener.account != main.account
                        || match &opener.backend {
                            session::record::Backend::Direct => config.program(main.endpoint).is_some(),
                            session::record::Backend::Program { name } => match config.program(main.endpoint) {
                                Some(program) => program.name != *name,
                                None => true,
                            },
                        }
                    {
                        return None;
                    }
                }
                session::record::Kind::Ordinary => return None,
            }
            history.turns.last()
        }
        None => None,
    };
    match last {
        Some(turn) if turn.model != main.model => {
            let mut quantities = &charter.llm;
            let mut speed = None;
            for candidate in core::iter::once(&charter.llm).chain(charter.models.iter()) {
                if candidate.endpoint == main.endpoint && candidate.model == turn.model {
                    quantities = candidate;
                    speed = translate::speed(candidate.speed.as_ref());
                    break;
                }
            }
            Some(session::record::Llm {
                model: turn.model.clone(),
                effort: turn.effort.clone(),
                window: quantities.window,
                output: quantities.output,
                prices: translate::prices(quantities.prices),
                speed,
            })
        }
        Some(_) | None => None,
    }
}

/// The peer whose session's opener is `conversation`.
pub(crate) fn is_main(domain: &Domain, conversation: Token) -> bool {
    domain.peers.get(peer(domain, conversation)).expect("live peer").is_main()
}

fn peer(domain: &Domain, conversation: Token) -> Id<Peer> {
    *domain.conversations.get(&conversation).expect("a session's opener is a conversation the run opened")
}

/// Frees a peer whose session has ended, and its tickets: its calls have all
/// been answered.
fn free(domain: &mut Domain, id: Id<Peer>) {
    let peer = domain.peers.get(id).expect("a peer lives as its session");
    domain.tickets = domain.tickets.checked_sub(peer.tickets()).expect("the peers' tickets are counted");
    let conversation = peer.conversation;
    if let Some(session) = peer.session {
        domain.sessions.remove(&session);
    }
    domain.conversations.remove(&conversation);
    domain.ready.forget(Handoff::Close { peer: id });
    domain.peers.retire(id);
}

fn granted(domain: &mut Domain, env: &Env<Limits>, grant: crate::Grant) {
    if let Some(old) = domain.grants.get(&grant.name.account)
        && old.name.generation >= grant.name.generation
    {
        wake_grant_waits(domain, env, grant.name.account);
        return;
    }
    let valid = grant.valid.as_nanos().saturating_sub(env.limits.skew.as_nanos());
    let rejected = match domain.grants.get(&grant.name.account) {
        Some(old) => old.rejected,
        None => None,
    };
    let entry = Credential {
        name: grant.name,
        expires: env.now.saturating_add(Duration::from_nanos(valid)),
        rejected,
        renewable: grant.renewable,
    };
    if domain.grants.contains_key(&grant.name.account) || domain.grants.len() < env.limits.accounts {
        let inserted = domain.grants.insert(grant.name.account, entry);
        assert!(inserted.is_ok(), "known account or checked room");
    }
    wake_grant_waits(domain, env, grant.name.account);
}

/// A resent stale grant settles an unheld wait; only a newer valid grant can issue it.
fn wake_grant_waits(domain: &mut Domain, env: &Env<Limits>, account: u32) {
    let valid = match domain.grants.get(&account) {
        Some(grant) => grant.expires > env.now,
        None => false,
    };
    if !valid && domain.renewals_held {
        return;
    }
    let mut ready = List::with_capacity(env.limits.run.conversations);
    for (owner, _) in &domain.grant_waits {
        let id = *domain.sessions.get(owner).expect("grant wait retains session");
        if domain.peers.get(id).expect("session retains peer").account == Some(account) {
            ready.push(*owner).expect("room for every waiting session");
        }
    }
    let mut out = Queue::uncapped();
    for owner in &ready {
        let pending = domain.grant_waits.remove(owner).expect("selected grant wait");
        let id = *domain.sessions.get(owner).expect("grant wait retains session");
        let conversation = domain.peers.get(id).expect("session retains peer").conversation;
        let host_run = run::host_name(&domain.run, conversation).expect("session retains run");
        out.push(Request::LongDone { host_run });
        complete(domain, env, pending, &mut out);
    }
    for _ in 0..out.len() {
        domain.notices.push(out.pop().expect("queued grant wait outcome"));
    }
}

fn takes_grants(domain: &Domain, charter: &run::Charter, grants: &[crate::Grant], most: u32) -> bool {
    for llm in core::iter::once(&charter.llm).chain(charter.models.iter()) {
        if let Some(account) = llm.account {
            let mut present = domain.grants.contains_key(&account);
            for grant in grants {
                if grant.name.account == account {
                    present = true;
                }
            }
            if !present {
                return false;
            }
        }
    }
    if u32::try_from(grants.len()).unwrap_or(u32::MAX) > most {
        return false;
    }
    let mut adding = 0_u32;
    for (index, grant) in grants.iter().enumerate() {
        let mut seen = domain.grants.contains_key(&grant.name.account);
        for old in grants.get(..index).unwrap_or_default() {
            if old.name.account == grant.name.account {
                seen = true;
            }
        }
        if !seen {
            adding = adding.saturating_add(1);
        }
    }
    domain.grants.len().saturating_add(adding) <= most
}

fn was_rejected(credential: &Credential, generation: u64) -> bool {
    match credential.rejected {
        Some(reported) => reported >= generation,
        None => false,
    }
}

fn room_for_content(domain: &mut Domain, env: &Env<Limits>, bytes: u64) -> bool {
    if domain.content.room() == 0 || bytes > env.limits.session.history_bytes {
        domain.content_lost = domain.content_lost.saturating_add(1);
        false
    } else {
        true
    }
}

fn capture(
    domain: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    name: crate::llm::CompletionName,
    completion: &crate::llm::Completion,
) {
    for said in &completion.content {
        match said {
            crate::llm::Said::Text { text, .. } | crate::llm::Said::Refusal { text, .. } => {
                if room_for_content(domain, env, crate::facts::bytes(text)) {
                    domain.content.push(crate::Content::Text { owner, completion: name, text: text.clone() });
                }
            }
            crate::llm::Said::ToolCall { id, name: tool, input, .. } => {
                let bytes = crate::facts::bytes(id)
                    .saturating_add(crate::facts::bytes(tool))
                    .saturating_add(crate::facts::bytes(input));
                if room_for_content(domain, env, bytes) {
                    domain.content.push(crate::Content::Call {
                        owner,
                        completion: name,
                        id: id.clone(),
                        name: tool.clone(),
                        input: input.clone(),
                    });
                }
            }
            crate::llm::Said::Opaque { .. } => {}
        }
    }
    if room_for_content(domain, env, 0) {
        domain.content.push(crate::Content::Usage { owner, completion: name, usage: completion.usage });
    }
}
