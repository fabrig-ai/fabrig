//! Hosted run lifecycle (domain/hosts/hub.md). An accepted run prepares a
//! workspace, starts its agent, then serves calls and turns until it stops.
//! The host waits for agent exit and each in-flight delivery before saving,
//! releasing, and answering. The same tail follows cancellation or a fault.

mod start_refused;
pub(crate) use start_refused::{start_busy, start_refused, start_version};

use crate::{
    AgentFailure, AnsweredCall, Ask, Assignment, CallAnswer, Delivery, Ending, Failure, Finish, Grant, Hosting, LinkUp,
    MessageRefusal, Phase, Preparation, Reason, Refusal, Refused, Request, RunAssignment, RunFailure, SettledAnswer,
    Work,
};
use alloc::boxed::Box;
use core::mem;

use skein_lib::bytes::copy_of;
use skein_lib::{Env, Id, List, Map, Queue, Set, Slab, Token, length::len_u64};

use crate::assignment::{self, len};
use crate::call::{self, Call};
use crate::domain::Hub;
use crate::facts::{Fact, Facts};
use crate::limits::Limits;
use jig_domain_link::{GrantTable, RunStop};

#[derive(Debug)]
#[expect(clippy::struct_excessive_bools, reason = "independent assignment flags and run lifecycle state")]
pub(crate) struct Hosted {
    pub(crate) asks: crate::asks::Pending,
    pub(crate) job: Option<Box<crate::jobs::Job>>,
    /// The engine's names for the run and for the attempt hosted.
    pub(crate) run: Token,
    pub(crate) attempt: Token,
    /// Handed back by start decoding; kept across link loss and adoption.
    contract: Option<u16>,
    grants: Box<[Grant]>,
    refreshed: bool,
    /// A live run asked to stop at its turn's end (domain/hosts/hub.md, 7).
    drained: bool,
    tell_parts: bool,
    refusals: crate::refusals::Refusals,
    pub(crate) answer: Option<crate::answers::Kept>,
    pub(crate) guides: Option<Box<[u8]>>,
    /// Whether the workspace saves unfinished work before release.
    save: bool,
    finish_workspace: bool,
    pub(crate) live: crate::LiveAsk,
    /// The application's token for the last delivery that changed the workspace.
    left: Option<Token>,
    /// Its relayed calls in flight, while it is live.
    relays: Set<Id<Call>>,
    /// Its delivery in flight, if it has one: a write, so one at a time, and
    /// waited for through the stop.
    delivery: Option<Id<Call>>,
    runtime: Runtime,
    state: State,
    observed: Option<Phase>,
}

#[derive(Debug)]
struct Runtime {
    start: Option<Conversation>,
    turns: u32,
    parts: u32,
    spent: u64,
    read: Option<Token>,
    stopped: RunStop,
}

impl Hosted {
    pub(crate) const fn taken_turns(&self) -> u32 {
        self.runtime.turns
    }
}

type CallName = Box<[u8]>;

fn answer_call(agent: Token, call: CallName, answer: CallAnswer, out: &mut Queue<Request>) {
    out.push(Request::Agent(crate::ToAgent::Answer { agent, call, answer }));
}

fn take_name(call: &mut Call) -> CallName {
    call.name.take().expect("one reply for each named call")
}

#[derive(Debug)]
struct Conversation {
    identity: [u8; 16],
    messages: Box<[crate::StartMessage]>,
    turns: Box<[Box<[u8]>]>,
    answered: Box<[AnsweredCall]>,
    parts: Box<[jig_domain_link::KeptPart]>,
    tell_parts: bool,
}

#[derive(Debug)]
pub(crate) struct NamedEvent {
    pub(crate) name: Token,
    pub(crate) event: Box<[u8]>,
    pub(crate) sender: Option<Box<[u8]>>,
    pub(crate) finish_requested: bool,
}

#[derive(Debug)]
enum State {
    /// Its workspace is being prepared. The charter and conversation wait for
    /// the agent, and inbound events in `held`.
    Preparing { charter: Box<[u8]>, held: Queue<NamedEvent> },
    /// Cancelled for `reason` as it was prepared: it answers once the prepare
    /// has settled.
    Cancelling { reason: Reason },
    /// Its agent is starting, with a workspace when it has items.
    Starting { workspace: Option<Token>, held: Queue<NamedEvent>, fault: Option<AgentFailure> },
    /// Cancelled for `reason` as its agent started: the agent is stopped once
    /// it has started.
    Unwanted { workspace: Option<Token>, reason: Reason },
    /// Its agent `agent` is at work, with a workspace when it has items.
    Active { workspace: Option<Token>, agent: Token },
    /// It yielded, and waits for its next inbound event.
    Waiting { workspace: Option<Token>, agent: Token },
    /// It ends with `ending` once its agent has gone (`gone`) and its delivery in
    /// flight has settled.
    Stopping { workspace: Option<Token>, agent: Token, ending: RunEnding, gone: bool },
    /// Its unfinished work is being saved; it ends with `ending` once it is.
    Saving { workspace: Token, ending: RunEnding },
    /// Agent and workspace ended; an unacknowledged answer retains the slot.
    Closed,
}

/// How a run ends.
#[derive(Debug)]
enum RunEnding {
    /// It ended with `outcome`, as it said.
    Ended { outcome: Box<[u8]> },
    /// It parked, as it said.
    Parked,
    /// It failed: as it said, or its agent broke the rules saying it, or
    /// exited without a word.
    Failed { failure: Failure, detail: Box<[u8]>, model: Option<crate::ModelFailure> },
    /// The host stopped it, for `failure`: a cancel, or a fault of its
    /// agent. What the run says before its agent has gone still wins.
    Stopped { failure: Failure, detail: Box<[u8]> },
}

// Entry points, one per event: look the run up, take its state out, run the
// cell's handler, conclude from the run's new state.

pub(crate) fn assign(
    domain: &mut Hub,
    env: &Env<Limits>,
    next: Assignment,
    finish_workspace: bool,
    out: &mut Queue<Request>,
) {
    let Assignment { assignment, turns, answered, messages, parts, tell_parts } = next;
    if !assignment::messages_fit(&messages, &env.limits) {
        refuse(&assignment, Refusal::Invalid(crate::Invalid::Messages), out);
        return;
    }
    if !conversation_fits(&turns, &answered, &env.limits) {
        let invalid = crate::Invalid::Transcript;
        refuse(&assignment, Refusal::Invalid(invalid), out);
        return;
    }
    let conversation = Conversation { identity: assignment.identity, messages, turns, answered, parts, tell_parts };
    assign_runtime(
        domain,
        env,
        assignment,
        Runtime { start: Some(conversation), turns: 0, parts: 0, spent: 0, read: None, stopped: RunStop::empty() },
        finish_workspace,
        out,
    );
}

fn conversation_fits(turns: &[Box<[u8]>], answered: &[AnsweredCall], limits: &Limits) -> bool {
    let turn_count = len_u64(turns.len());
    let Ok(turn_size) = u64::try_from(size_of::<Box<[u8]>>()) else { return false };
    let Some(mut bytes) = turn_count.checked_mul(turn_size) else {
        return false;
    };
    let answer_count = len_u64(answered.len());
    let Ok(answer_size) = u64::try_from(size_of::<AnsweredCall>()) else { return false };
    let Some(rows) = answer_count.checked_mul(answer_size) else {
        return false;
    };
    let Some(sum) = bytes.checked_add(rows) else { return false };
    bytes = sum;
    for body in turns {
        if len(body) > limits.turn_bytes {
            return false;
        }
        let Some(sum) = bytes.checked_add(len(body)) else { return false };
        bytes = sum;
    }
    for call in answered {
        if len(&call.name) > limits.event_bytes || len(&call.tool) > limits.event_bytes {
            return false;
        }
        let body = match &call.answer {
            SettledAnswer::Host { error: _, body } => len(body),
            SettledAnswer::Delivery { outcome: _, evidence } => {
                if len(evidence) > limits.delivery_evidence_bytes {
                    return false;
                }
                len(evidence)
            }
        };
        let Some(sum) = bytes.checked_add(len(&call.name)) else { return false };
        let Some(sum) = sum.checked_add(len(&call.tool)) else { return false };
        let Some(sum) = sum.checked_add(body) else { return false };
        bytes = sum;
    }
    bytes <= limits.transcript_bytes
}

fn assign_runtime(
    domain: &mut Hub,
    env: &Env<Limits>,
    assignment: RunAssignment,
    runtime: Runtime,
    finish_workspace: bool,
    out: &mut Queue<Request>,
) {
    // The parent deduplicates wire retries before handing an assignment down.
    if fenced(&domain.names, &domain.hosted, assignment.run, assignment.attempt).is_some()
        || domain.answers.contains_key(&(assignment.run, assignment.attempt))
    {
        refused(&assignment, Refusal::Busy, &runtime, out);
        return;
    }
    let Hub { hosted, names, facts, shut, pause, local_places, .. } = domain;
    // An assignment that can never fit is invalid, room or not: busy invites a
    // retry.
    if let Err(invalid) = assignment::check(&assignment, &env.limits) {
        refused(&assignment, Refusal::Invalid(invalid), &runtime, out);
        return;
    }
    // A slot whose run has answered is not free until the engine has the
    // answer.
    let taken = hosted.len();
    if *shut
        || *pause != jig_domain_link::PauseState::Taking
        || taken >= env.limits.slots.min(*local_places)
        || names.contains_key(&assignment.run)
    {
        refused(&assignment, Refusal::Busy, &runtime, out);
        return;
    }
    let RunAssignment { run, attempt, workspace, save, live, charter, grants, identity: _ } = assignment;
    let held = Queue::with_capacity(env.limits.held);
    let entry = Hosted {
        asks: crate::asks::Pending::new(),
        job: None,
        contract: None,
        run,
        attempt,
        grants,
        refreshed: false,
        drained: false,
        tell_parts: match &runtime.start {
            Some(start) => start.tell_parts,
            None => false,
        },
        answer: None,
        guides: None,
        refusals: crate::refusals::Refusals::new(env.limits.inbox),
        save: save && workspace.is_some(),
        finish_workspace,
        live,
        left: None,
        relays: Set::with_capacity(env.limits.run_calls),
        delivery: None,
        runtime,
        state: State::Preparing { charter, held },
        observed: Some(Phase::Preparing),
    };
    let id = hosted.insert(entry).expect("checked for room above");
    let named = names.insert(run, id).expect("a name for every slot");
    assert!(named.is_none(), "checked the run is not hosted above");
    facts.push(Fact::Admitted { run, attempt });
    facts.activity(LinkUp::Activity { run, attempt, activity: crate::AgentActivity::Phase(Phase::Preparing) });
    match workspace {
        Some(workspace) => out.push(Request::Prepare { owner: id.token(), workspace }),
        None => start_prepared(domain, id.token(), None, out),
    }
}

pub(crate) fn inbound_named(
    domain: &mut Hub,
    env: &Env<Limits>,
    run: Token,
    attempt: Token,
    message: NamedEvent,
    out: &mut Queue<Request>,
) {
    let Some(id) = fenced(&domain.names, &domain.hosted, run, attempt) else {
        return;
    };
    if crate::jobs::owns(domain, id.token()) {
        return;
    }
    let sender_len = match &message.sender {
        Some(sender) => len(sender),
        None => 0,
    };
    let fits = match sender_len.checked_add(len(&message.event)) {
        Some(bytes) => bytes <= env.limits.event_bytes,
        None => false,
    };
    if !fits {
        let entry = domain.hosted.get_mut(id).expect("a named run is hosted");
        crate::refusals::keep(&mut entry.refusals, Refused { name: message.name, reason: MessageRefusal::TooLarge });
        conclude(domain, id, out);
        return;
    }
    let entry = domain.hosted.get_mut(id).expect("a named run is hosted");
    let state = mem::replace(&mut entry.state, State::Closed);
    entry.state = match state {
        State::Preparing { charter, mut held } => {
            crate::refusals::hold(&mut held, message, &mut entry.refusals);
            State::Preparing { charter, held }
        }
        State::Starting { workspace, mut held, fault } => {
            crate::refusals::hold(&mut held, message, &mut entry.refusals);
            State::Starting { workspace, held, fault }
        }
        State::Active { workspace, agent } => {
            deliver_message(agent, message, out);
            State::Active { workspace, agent }
        }
        State::Waiting { workspace, agent } => {
            domain.facts.push(Fact::Resumed { run, attempt });
            deliver_message(agent, message, out);
            State::Active { workspace, agent }
        }
        state @ (State::Cancelling { .. } | State::Unwanted { .. } | State::Stopping { .. } | State::Saving { .. }) => {
            crate::refusals::keep(&mut entry.refusals, Refused { name: message.name, reason: MessageRefusal::Ending });
            state
        }
        State::Closed => unreachable!("a closed run has left the names"),
    };
    drain_stopping(domain, env, id, out);
    conclude(domain, id, out);
}

pub(crate) fn cancel(domain: &mut Hub, env: &Env<Limits>, run: Token, attempt: Token, out: &mut Queue<Request>) {
    let Some(id) = fenced(&domain.names, &domain.hosted, run, attempt) else {
        return;
    };
    stop(domain, env, id, Reason::Engine, out);
}

pub(crate) fn is_hosting(domain: &Hub, run: Token, attempt: Token) -> bool {
    fenced(&domain.names, &domain.hosted, run, attempt).is_some() || domain.answers.contains_key(&(run, attempt))
}

pub(crate) fn find_relay(domain: &Hub, run: Token, attempt: Token, call: &[u8]) -> Option<Id<Call>> {
    let id = fenced(&domain.names, &domain.hosted, run, attempt)?;
    let hosted = domain.hosted.get(id).expect("fenced run");
    for call_id in &hosted.relays {
        let entry = domain.calls.get(*call_id).expect("the run owns every relay");
        if entry.name.as_deref() == Some(call) {
            return Some(*call_id);
        }
    }
    None
}

pub(crate) fn relayed(
    domain: &mut Hub,
    run: Token,
    attempt: Token,
    call: &[u8],
    answer: crate::Relayed,
    out: &mut Queue<Request>,
) {
    let answer = match answer {
        crate::Relayed::Answer { error, text } => CallAnswer::Relayed { error, text },
        crate::Relayed::Busy => CallAnswer::Busy,
    };
    relay_answer(domain, run, attempt, call, answer, out);
}

pub(crate) fn relay_answer(
    domain: &mut Hub,
    run: Token,
    attempt: Token,
    call: &[u8],
    answer: CallAnswer,
    out: &mut Queue<Request>,
) {
    let Some(call_id) = find_relay(domain, run, attempt, call) else {
        return;
    };
    let entry = domain.calls.get_mut(call_id).expect("a relay lives until its terminal");
    match entry.state {
        call::State::Relayed { agent, .. } => {
            let name = take_name(entry);
            answer_call(agent, name, answer, out);
        }
        call::State::Settling => {}
        call::State::JobDelivering | call::State::Delivering { .. } | call::State::Closed => {
            unreachable!("only a live relay receives an answer")
        }
    }
    relay_ended(domain, call_id, out);
}

pub(crate) fn relay_cancelled(domain: &mut Hub, run: Token, attempt: Token, call: &[u8], out: &mut Queue<Request>) {
    let Some(call_id) = find_relay(domain, run, attempt, call) else {
        return;
    };
    let entry = domain.calls.get(call_id).expect("a cancelled relay lives until its terminal");
    match entry.state {
        call::State::Settling => {}
        call::State::Relayed { .. }
        | call::State::JobDelivering
        | call::State::Delivering { .. }
        | call::State::Closed => {
            unreachable!("a relay is cancelled only after its cancel request")
        }
    }
    relay_ended(domain, call_id, out);
}

fn relay_ended(domain: &mut Hub, call_id: Id<Call>, out: &mut Queue<Request>) {
    let entry = domain.calls.get_mut(call_id).expect("a relay lives until its terminal");
    let id = entry.hosted;
    entry.state = call::State::Closed;
    entry.name = None;
    domain.calls.retire(call_id);
    let entry = domain.hosted.get_mut(id).expect("a run lives until every relay settles");
    let removed = entry.relays.remove(&call_id);
    assert!(removed, "a relay belongs to its run until it settles");
    conclude(domain, id, out);
}

pub(crate) fn drain(domain: &mut Hub, drain_grace: skein_lib::Duration, out: &mut Queue<Request>) {
    let Hub { names, hosted, ready, .. } = domain;
    for (_, id) in names.iter() {
        let entry = hosted.get_mut(*id).expect("a named run is hosted");
        if entry.job.is_some() {
            continue;
        }
        match &entry.state {
            State::Active { agent, .. } | State::Waiting { agent, .. } => {
                if !entry.drained {
                    entry.drained = true;
                    let grace = if entry.tell_parts { Some(drain_grace) } else { None };
                    out.push(Request::Agent(crate::ToAgent::Drain { agent: *agent, grace }));
                }
            }
            State::Preparing { .. } | State::Starting { .. } => {
                if !ready.contains_key(id) {
                    ready.insert(*id, Reason::Shutdown).expect("room on the ready list for every run");
                }
            }
            State::Cancelling { .. }
            | State::Unwanted { .. }
            | State::Stopping { .. }
            | State::Saving { .. }
            | State::Closed => {}
        }
    }
}

pub(crate) fn cancel_all(domain: &mut Hub, reason: Reason) {
    let Hub { names, ready, .. } = domain;
    for (_, id) in names.iter() {
        if !ready.contains_key(id) {
            let earlier = ready.insert(*id, reason).expect("room on the ready list for every run");
            assert!(earlier.is_none(), "checked the run is not ready above");
        }
    }
}

/// Cancels the first run on the ready list, if there is one.
pub(crate) fn resume(domain: &mut Hub, env: &Env<Limits>, out: &mut Queue<Request>) {
    let Some((id, reason)) = domain.ready.first() else {
        return;
    };
    let (id, reason) = (*id, *reason);
    domain.ready.remove(&id);
    stop(domain, env, id, reason, out);
}

pub(crate) fn prepared(domain: &mut Hub, owner: Token, workspace: Token, out: &mut Queue<Request>) {
    start_prepared(domain, owner, Some(workspace), out);
}

fn start_prepared(domain: &mut Hub, owner: Token, workspace: Option<Token>, out: &mut Queue<Request>) {
    let Hub { hosted, facts, .. } = domain;
    let id = Id::<Hosted>::from_token(owner);
    let entry = hosted.get_mut(id).expect("a run lives until its prepare has settled");
    if workspace.is_some() {
        facts.push(Fact::Prepared { run: entry.run, attempt: entry.attempt });
    }
    let state = mem::replace(&mut entry.state, State::Closed);
    entry.state = match state {
        State::Preparing { charter, held } => {
            let mut grants = List::with_capacity(u32::try_from(entry.grants.len()).expect("validated grants"));
            for grant in &entry.grants {
                if agent_grant(grant.form) {
                    grants.push(*grant).expect("room for every account grant");
                }
            }
            let conversation = entry.runtime.start.take().expect("an agent is started once");
            out.push(Request::Agent(crate::ToAgent::Start {
                owner,
                start: Box::new(crate::Start {
                    live: entry.live,
                    tell_parts: conversation.tell_parts,
                    parts: conversation.parts,
                    workspace,
                    charter,
                    activation: entry.attempt.raw(),
                    identity: conversation.identity,
                    turns: conversation.turns,
                    answered: conversation.answered,
                    messages: conversation.messages,
                    grants: grants.into_boxed(),
                }),
            }));
            entry.refreshed = false;
            State::Starting { workspace, held, fault: None }
        }
        State::Cancelling { reason } => {
            let ending = RunEnding::Stopped { failure: Failure::Cancelled(reason), detail: Box::new([]) };
            release(entry, facts, workspace, ending, None, out)
        }
        State::Starting { .. }
        | State::Unwanted { .. }
        | State::Active { .. }
        | State::Waiting { .. }
        | State::Stopping { .. }
        | State::Saving { .. }
        | State::Closed => unreachable!("a workspace is prepared once, while its run prepares"),
    };
    conclude(domain, id, out);
}

pub(crate) fn unprepared(
    domain: &mut Hub,
    env: &Env<Limits>,
    owner: Token,
    failure: Preparation,
    detail: Box<[u8]>,
    out: &mut Queue<Request>,
) {
    let Hub { hosted, facts, .. } = domain;
    let id = Id::<Hosted>::from_token(owner);
    let entry = hosted.get_mut(id).expect("a run lives until its prepare has settled");
    let state = mem::replace(&mut entry.state, State::Closed);
    entry.state = match state {
        // Nothing of the workspace is held: nothing to release.
        State::Preparing { held, .. } => {
            crate::refusals::ending(held, &mut entry.refusals);
            let detail = tail(detail, &env.limits);
            let ending = RunEnding::Failed { failure: Failure::Unprepared(failure), detail, model: None };
            answer(entry, facts, ending, None, out)
        }
        // Cancelled first: the prepare's failure is not the answer's.
        State::Cancelling { reason } => {
            let ending = RunEnding::Stopped { failure: Failure::Cancelled(reason), detail: Box::new([]) };
            answer(entry, facts, ending, None, out)
        }
        State::Starting { .. }
        | State::Unwanted { .. }
        | State::Active { .. }
        | State::Waiting { .. }
        | State::Stopping { .. }
        | State::Saving { .. }
        | State::Closed => unreachable!("a workspace is prepared once, while its run prepares"),
    };
    drain_stopping(domain, env, id, out);
    conclude(domain, id, out);
}

pub(crate) fn decoded(domain: &mut Hub, owner: Token, contract: u16) {
    let entry = domain.hosted.get_mut(Id::<Hosted>::from_token(owner)).expect("a start is hosted until settled");
    assert!(entry.contract.replace(contract).is_none(), "a start is decoded once");
}

pub(crate) fn started(domain: &mut Hub, env: &Env<Limits>, owner: Token, agent: Token, out: &mut Queue<Request>) {
    let Hub { hosted, facts, .. } = domain;
    let id = Id::<Hosted>::from_token(owner);
    let entry = hosted.get_mut(id).expect("a run lives until its agent has gone");
    facts.push(Fact::Started { run: entry.run, attempt: entry.attempt });
    let state = mem::replace(&mut entry.state, State::Closed);
    entry.state = match state {
        State::Starting { workspace, mut held, fault: None } => {
            if entry.refreshed {
                for grant in &entry.grants {
                    if agent_grant(grant.form) {
                        out.push(Request::Agent(crate::ToAgent::Grant { agent, grant: *grant }));
                    }
                }
                entry.refreshed = false;
            }
            // Bounded: the hold has room for the limit, and no more.
            for _ in 0..env.limits.held {
                let Some(event) = held.pop() else {
                    break;
                };
                deliver_message(agent, event, out);
            }
            State::Active { workspace, agent }
        }
        State::Unwanted { workspace, reason } => {
            out.push(Request::Agent(crate::ToAgent::Cancel { agent }));
            let ending = RunEnding::Stopped { failure: Failure::Cancelled(reason), detail: Box::new([]) };
            State::Stopping { workspace, agent, ending, gone: false }
        }
        State::Starting { fault: Some(_), .. } => unreachable!("Smith refuses admission after a fault"),
        State::Preparing { .. }
        | State::Cancelling { .. }
        | State::Active { .. }
        | State::Waiting { .. }
        | State::Stopping { .. }
        | State::Saving { .. }
        | State::Closed => unreachable!("an agent starts once, after its start"),
    };
    drain_stopping(domain, env, id, out);
    conclude(domain, id, out);
}

pub(crate) fn called(
    domain: &mut Hub,
    env: &Env<Limits>,
    owner: Token,
    call: Box<[u8]>,
    ask: Ask,
    out: &mut Queue<Request>,
) {
    called_named(domain, env, owner, call, ask, out);
}

fn called_named(domain: &mut Hub, env: &Env<Limits>, owner: Token, call: CallName, ask: Ask, out: &mut Queue<Request>) {
    let Hub { hosted, calls, facts, link_up, .. } = domain;
    let id = Id::<Hosted>::from_token(owner);
    let entry = hosted.get_mut(id).expect("a run lives until its agent has gone");
    let state = mem::replace(&mut entry.state, State::Closed);
    entry.state = match state {
        // A run that calls is at work, whatever it said before.
        State::Active { workspace, agent } => {
            serve(entry, calls, id, workspace, Served { agent, call, ask, carried: *link_up }, &env.limits, out);
            State::Active { workspace, agent }
        }
        State::Waiting { workspace, agent } => {
            facts.push(Fact::Resumed { run: entry.run, attempt: entry.attempt });
            serve(entry, calls, id, workspace, Served { agent, call, ask, carried: *link_up }, &env.limits, out);
            State::Active { workspace, agent }
        }
        // Once a run is cancelled or ending, its calls are not served.
        State::Stopping { workspace, agent, ending, gone } => {
            answer_call(agent, call, CallAnswer::Unavailable, out);
            State::Stopping { workspace, agent, ending, gone }
        }
        State::Preparing { .. }
        | State::Cancelling { .. }
        | State::Starting { .. }
        | State::Unwanted { .. }
        | State::Saving { .. }
        | State::Closed => unreachable!("only an agent that has started and not gone calls"),
    };
    drain_stopping(domain, env, id, out);
    conclude(domain, id, out);
}

/// The hello's report makes every held relay one the link may have carried (hub.md, 6).
pub(crate) fn carried(domain: &mut Hub) {
    for (_, entry) in &domain.hosted {
        for id in &entry.relays {
            let call = domain.calls.get_mut(*id).expect("a run owns its relays until their terminals");
            match &mut call.state {
                call::State::Relayed { carried, .. } => *carried = true,
                call::State::Settling => {}
                call::State::JobDelivering | call::State::Delivering { .. } | call::State::Closed => {
                    unreachable!("the run holds only its relays")
                }
            }
        }
    }
}

pub(crate) fn withdrawn(domain: &mut Hub, owner: Token, call: Box<[u8]>, out: &mut Queue<Request>) {
    withdrawn_named(domain, owner, call, out);
}

fn withdrawn_named(domain: &mut Hub, owner: Token, call: CallName, out: &mut Queue<Request>) {
    let Hub { hosted, calls, .. } = domain;
    let id = Id::<Hosted>::from_token(owner);
    let entry = hosted.get_mut(id).expect("a run lives until its agent has gone");
    match &entry.state {
        State::Active { .. } | State::Waiting { .. } => withdraw(entry, calls, call, out),
        // Its relays were answered as it left live, and its delivery goes on.
        State::Stopping { .. } => {}
        State::Preparing { .. }
        | State::Cancelling { .. }
        | State::Starting { .. }
        | State::Unwanted { .. }
        | State::Saving { .. }
        | State::Closed => unreachable!("only an agent that has started and not gone withdraws a call"),
    }
    conclude(domain, id, out);
}

pub(crate) fn refused_message(
    domain: &mut Hub,
    owner: Token,
    name: Token,
    reason: MessageRefusal,
    out: &mut Queue<Request>,
) {
    let id = Id::<Hosted>::from_token(owner);
    let entry = domain.hosted.get_mut(id).expect("a run lives until its agent has gone");
    match &entry.state {
        State::Active { .. } | State::Waiting { .. } | State::Stopping { .. } => {
            crate::refusals::keep(&mut entry.refusals, Refused { name, reason });
        }
        State::Preparing { .. }
        | State::Cancelling { .. }
        | State::Starting { .. }
        | State::Unwanted { .. }
        | State::Saving { .. }
        | State::Closed => unreachable!("only an agent that has started and not gone bounces an event"),
    }
    conclude(domain, id, out);
}

pub(crate) fn yielded(domain: &mut Hub, owner: Token, out: &mut Queue<Request>) {
    let id = Id::<Hosted>::from_token(owner);
    let entry = domain.hosted.get_mut(id).expect("a run lives until its agent has gone");
    let state = mem::replace(&mut entry.state, State::Closed);
    entry.state = match state {
        State::Active { workspace, agent } => {
            domain.facts.push(Fact::Waiting { run: entry.run, attempt: entry.attempt });
            State::Waiting { workspace, agent }
        }
        State::Waiting { workspace, agent } => State::Waiting { workspace, agent },
        state @ State::Stopping { .. } => state,
        State::Preparing { .. }
        | State::Cancelling { .. }
        | State::Starting { .. }
        | State::Unwanted { .. }
        | State::Saving { .. }
        | State::Closed => unreachable!("only an agent that has started and not gone yields"),
    };
    conclude(domain, id, out);
}

fn finish_run(
    domain: &mut Hub,
    env: &Env<Limits>,
    owner: Token,
    finish: Finish,
    stopped: RunStop,
    out: &mut Queue<Request>,
) {
    let Hub { hosted, calls, shut, .. } = domain;
    let id = Id::<Hosted>::from_token(owner);
    let entry = hosted.get_mut(id).expect("a run lives until its agent has gone");
    let state = mem::replace(&mut entry.state, State::Closed);
    entry.state = match state {
        State::Active { workspace, agent } | State::Waiting { workspace, agent } => {
            let cancelled = if *shut || entry.drained {
                Failure::Cancelled(Reason::Shutdown)
            } else {
                Failure::Run(RunFailure::Cancelled)
            };
            let ending = said(finish, cancelled, &env.limits);
            entry.runtime.stopped = stopped;
            leave(entry.run, entry.attempt, &entry.relays, calls, out);
            out.push(Request::Agent(crate::ToAgent::Cancel { agent }));
            State::Stopping { workspace, agent, ending, gone: false }
        }
        State::Stopping { workspace, agent, ending, gone } => {
            let ending = match ending {
                // Stopped by the host, the run says how it finishes as it
                // winds down: its own ending wins.
                RunEnding::Stopped { failure, detail: _ } => {
                    entry.runtime.stopped = stopped;
                    said(finish, failure, &env.limits)
                }
                // It said how it finishes already, or its agent exited.
                ending @ (RunEnding::Ended { .. } | RunEnding::Parked | RunEnding::Failed { .. }) => ending,
            };
            State::Stopping { workspace, agent, ending, gone }
        }
        State::Preparing { .. }
        | State::Cancelling { .. }
        | State::Starting { .. }
        | State::Unwanted { .. }
        | State::Saving { .. }
        | State::Closed => unreachable!("only an agent that has started and not gone finishes"),
    };
    drain_stopping(domain, env, id, out);
    conclude(domain, id, out);
}

pub(crate) fn faulted(
    domain: &mut Hub,
    env: &Env<Limits>,
    owner: Token,
    fault: AgentFailure,
    out: &mut Queue<Request>,
) {
    let Hub { hosted, calls, shut, .. } = domain;
    let id = Id::<Hosted>::from_token(owner);
    let entry = hosted.get_mut(id).expect("a run lives until its agent has gone");
    let state = mem::replace(&mut entry.state, State::Closed);
    entry.state = match state {
        State::Active { workspace, agent } | State::Waiting { workspace, agent } => {
            let failure = if *shut { Failure::Cancelled(Reason::Shutdown) } else { Failure::Agent(fault) };
            let ending = RunEnding::Stopped { failure, detail: Box::new([]) };
            leave(entry.run, entry.attempt, &entry.relays, calls, out);
            out.push(Request::Agent(crate::ToAgent::Cancel { agent }));
            State::Stopping { workspace, agent, ending, gone: false }
        }
        // How the run ends is decided already, or the host stopped it first.
        state @ (State::Stopping { .. } | State::Unwanted { .. }) => state,
        State::Starting { workspace, held, fault: earlier } => {
            let fault = earlier.or(Some(fault));
            State::Starting { workspace, held, fault }
        }
        State::Preparing { .. } | State::Cancelling { .. } | State::Saving { .. } | State::Closed => {
            unreachable!("only an agent that was requested and not gone is faulted")
        }
    };
    drain_stopping(domain, env, id, out);
    conclude(domain, id, out);
}

pub(crate) fn start_transient(
    domain: &mut Hub,
    env: &Env<Limits>,
    owner: Token,
    why: Box<[u8]>,
    out: &mut Queue<Request>,
) {
    let Hub { hosted, facts, .. } = domain;
    let id = Id::<Hosted>::from_token(owner);
    let entry = hosted.get_mut(id).expect("a start lives until its terminal");
    let detail = tail(why, &env.limits);
    let state = mem::replace(&mut entry.state, State::Closed);
    let (workspace, ending) = match state {
        State::Starting { workspace, held, .. } => {
            crate::refusals::ending(held, &mut entry.refusals);
            let failure = Failure::Unprepared(Preparation::Transient);
            (workspace, RunEnding::Failed { failure, detail, model: None })
        }
        State::Unwanted { workspace, reason } => {
            (workspace, RunEnding::Stopped { failure: Failure::Cancelled(reason), detail })
        }
        State::Preparing { .. }
        | State::Cancelling { .. }
        | State::Active { .. }
        | State::Waiting { .. }
        | State::Stopping { .. }
        | State::Saving { .. }
        | State::Closed => unreachable!("only a pending start can fail to start"),
    };
    entry.state = release(entry, facts, workspace, ending, None, out);
    conclude(domain, id, out);
}

pub(crate) fn gone(domain: &mut Hub, env: &Env<Limits>, owner: Token, detail: Box<[u8]>, out: &mut Queue<Request>) {
    let Hub { hosted, calls, facts, shut, .. } = domain;
    let id = Id::<Hosted>::from_token(owner);
    let entry = hosted.get_mut(id).expect("a run lives until its agent has gone");
    let detail = tail(detail, &env.limits);
    let state = mem::replace(&mut entry.state, State::Closed);
    entry.state = match state {
        // Nothing ran: nothing to save.
        State::Starting { workspace, held, fault } => {
            crate::refusals::ending(held, &mut entry.refusals);
            let failure = Failure::Agent(fault.unwrap_or(AgentFailure::Unstarted));
            let ending = RunEnding::Failed { failure, detail, model: None };
            release(entry, facts, workspace, ending, None, out)
        }
        State::Unwanted { workspace, reason } => {
            let ending = RunEnding::Stopped { failure: Failure::Cancelled(reason), detail };
            release(entry, facts, workspace, ending, None, out)
        }
        // It exited without saying how its run finishes.
        State::Active { workspace, agent } | State::Waiting { workspace, agent } => {
            let failure =
                if *shut { Failure::Cancelled(Reason::Shutdown) } else { Failure::Agent(AgentFailure::Exited) };
            let ending = RunEnding::Failed { failure, detail, model: None };
            leave(entry.run, entry.attempt, &entry.relays, calls, out);
            State::Stopping { workspace, agent, ending, gone: true }
        }
        State::Stopping { workspace, agent, ending, gone } => {
            assert!(!gone, "an agent goes once");
            let ending = explained(ending, detail);
            State::Stopping { workspace, agent, ending, gone: true }
        }
        State::Preparing { .. } | State::Cancelling { .. } | State::Saving { .. } | State::Closed => {
            unreachable!("only an agent that was started goes")
        }
    };
    drain_stopping(domain, env, id, out);
    conclude(domain, id, out);
}

pub(crate) fn delivered(domain: &mut Hub, owner: Token, delivery: Delivery, out: &mut Queue<Request>) {
    let Hub { hosted, calls, .. } = domain;
    let call_id = Id::<Call>::from_token(owner);
    let call = calls.get_mut(call_id).expect("a delivery call lives until it settles");
    let id = call.hosted;
    let state = mem::replace(&mut call.state, call::State::Closed);
    let name = call.name.take();
    calls.retire(call_id);
    let entry = hosted.get_mut(id).expect("a run lives until its delivery settles");
    assert!(entry.delivery == Some(call_id), "one delivery is in flight");
    entry.delivery = None;
    if delivery.changed {
        entry.left = Some(delivery.left);
    }
    match state {
        call::State::Delivering { agent } => {
            let name = name.expect("a delivery retains its opaque name");
            answer_call(agent, name, CallAnswer::Delivered(delivery), out);
        }
        call::State::JobDelivering | call::State::Relayed { .. } | call::State::Settling | call::State::Closed => {
            unreachable!("only a delivery ends a delivery call")
        }
    }
    conclude(domain, id, out);
}

pub(crate) fn saved(domain: &mut Hub, owner: Token, at: Option<Token>, out: &mut Queue<Request>) {
    let Hub { hosted, facts, .. } = domain;
    let id = Id::<Hosted>::from_token(owner);
    let entry = hosted.get_mut(id).expect("a run lives until its save settles");
    let state = mem::replace(&mut entry.state, State::Closed);
    entry.state = match state {
        State::Saving { workspace, ending } => release(entry, facts, Some(workspace), ending, at, out),
        State::Preparing { .. }
        | State::Cancelling { .. }
        | State::Starting { .. }
        | State::Unwanted { .. }
        | State::Active { .. }
        | State::Waiting { .. }
        | State::Stopping { .. }
        | State::Closed => unreachable!("a save ends once, while its run saves"),
    };
    conclude(domain, id, out);
}

/// The engine's names for the hosted run `owner`, and where it is, unless it
/// has closed.
pub(crate) fn hosting(domain: &Hub, owner: Token) -> Option<Hosting> {
    let entry = domain.hosted.get(Id::<Hosted>::from_token(owner))?;
    if let Some(job) = &entry.job {
        let phase = job.phase();
        if phase == Phase::Answered && entry.answer.is_none() {
            return None;
        }
        return Some(Hosting { run: entry.run, attempt: entry.attempt, phase });
    }
    match &entry.state {
        State::Closed => {
            entry.answer.is_some().then_some(Hosting { run: entry.run, attempt: entry.attempt, phase: Phase::Answered })
        }
        state @ (State::Preparing { .. }
        | State::Cancelling { .. }
        | State::Starting { .. }
        | State::Unwanted { .. }
        | State::Active { .. }
        | State::Waiting { .. }
        | State::Stopping { .. }
        | State::Saving { .. }) => Some(Hosting { run: entry.run, attempt: entry.attempt, phase: phase(state) }),
    }
}

/// The hosted run the engine names `run`, if it hosts that attempt at it.
fn fenced(names: &Map<Token, Id<Hosted>>, hosted: &Slab<Hosted>, run: Token, attempt: Token) -> Option<Id<Hosted>> {
    let id = *names.get(&run)?;
    let entry = hosted.get(id).expect("a named run is hosted");
    (entry.attempt == attempt).then_some(id)
}

/// Cancels the run `id` for `reason`: the cancel cells.
fn stop(domain: &mut Hub, env: &Env<Limits>, id: Id<Hosted>, reason: Reason, out: &mut Queue<Request>) {
    if crate::jobs::owns(domain, id.token()) {
        crate::jobs::stop(domain, id, reason, out);
        return;
    }
    let Hub { hosted, calls, .. } = domain;
    let entry = hosted.get_mut(id).expect("a run on the names or the ready list is hosted");
    let state = mem::replace(&mut entry.state, State::Closed);
    entry.state = match state {
        // A prepare in flight is abandoned, and its end waited for.
        State::Preparing { held, .. } => {
            crate::refusals::ending(held, &mut entry.refusals);
            out.push(Request::Abort { owner: id.token() });
            State::Cancelling { reason }
        }
        State::Starting { workspace, held, fault: _ } => {
            crate::refusals::ending(held, &mut entry.refusals);
            State::Unwanted { workspace, reason }
        }
        State::Active { workspace, agent } | State::Waiting { workspace, agent } => {
            let ending = RunEnding::Stopped { failure: Failure::Cancelled(reason), detail: Box::new([]) };
            leave(entry.run, entry.attempt, &entry.relays, calls, out);
            out.push(Request::Agent(crate::ToAgent::Cancel { agent }));
            State::Stopping { workspace, agent, ending, gone: false }
        }
        // How the run ends is decided already, or it is stopping.
        state @ (State::Cancelling { .. } | State::Unwanted { .. } | State::Stopping { .. } | State::Saving { .. }) => {
            state
        }
        State::Closed => unreachable!("a closed run has left the names and the ready list"),
    };
    drain_stopping(domain, env, id, out);
    conclude(domain, id, out);
}

fn drain_stopping(domain: &mut Hub, env: &Env<Limits>, id: Id<Hosted>, out: &mut Queue<Request>) {
    let entry = domain.hosted.get(id).expect("hosted run lives through its transition");
    let stopping = match entry.state {
        State::Stopping { .. } => true,
        State::Preparing { .. }
        | State::Cancelling { .. }
        | State::Starting { .. }
        | State::Unwanted { .. }
        | State::Active { .. }
        | State::Waiting { .. }
        | State::Saving { .. }
        | State::Closed => false,
    };
    if stopping {
        domain.turns.admit(entry.run, entry.attempt, true, &env.limits, out);
    }
}

/// What a run's state implies, applied after every transition: a stopping run
/// that has settled saves, or releases its workspace and answers; and a
/// Closed run is retired, leaving the names and the ready list.
fn conclude(domain: &mut Hub, id: Id<Hosted>, out: &mut Queue<Request>) {
    let Hub { hosted, names, ready, facts, answers, refusals_lost, .. } = domain;
    let entry = hosted.get_mut(id).expect("a run lives until it is retired");
    facts.phase(entry.run, entry.attempt, &mut entry.observed, phase(&entry.state));
    *refusals_lost = refusals_lost.saturating_add(entry.refusals.lost);
    entry.refusals.lost = 0;
    let settled = match &entry.state {
        State::Stopping { gone, .. } => *gone && entry.delivery.is_none() && entry.relays.is_empty(),
        State::Preparing { .. }
        | State::Cancelling { .. }
        | State::Starting { .. }
        | State::Unwanted { .. }
        | State::Active { .. }
        | State::Waiting { .. }
        | State::Saving { .. }
        | State::Closed => false,
    };
    if settled {
        let state = mem::replace(&mut entry.state, State::Closed);
        entry.state = match state {
            State::Stopping { workspace, agent: _, ending, gone: _ } => {
                settle(entry, facts, id, workspace, ending, out)
            }
            State::Preparing { .. }
            | State::Cancelling { .. }
            | State::Starting { .. }
            | State::Unwanted { .. }
            | State::Active { .. }
            | State::Waiting { .. }
            | State::Saving { .. }
            | State::Closed => unreachable!("only a stopping run settles"),
        };
    }
    facts.phase(entry.run, entry.attempt, &mut entry.observed, phase(&entry.state));
    let closed = match &entry.state {
        State::Closed => true,
        State::Preparing { .. }
        | State::Cancelling { .. }
        | State::Starting { .. }
        | State::Unwanted { .. }
        | State::Active { .. }
        | State::Waiting { .. }
        | State::Stopping { .. }
        | State::Saving { .. } => false,
    };
    if closed {
        let run = entry.run;
        entry.asks.clear();
        names.remove(&run);
        ready.remove(&id);
        if entry.answer.is_some() {
            answers.insert((run, entry.attempt), id).expect("one answer per occupied slot");
        } else {
            hosted.retire(id);
        }
    }
}

// Cell handlers and what they share.

/// Stopping, settled: nothing of the run is running and nothing it asked of
/// the workspace is in flight. Its work is saved if the assignment asks,
/// unless it ended with a landed change, which leaves nothing to save; it
/// releases its workspace and answers otherwise. A save of an unchanged tree
/// pushes nothing.
fn settle(
    entry: &mut Hosted,
    facts: &mut Facts,
    id: Id<Hosted>,
    workspace: Option<Token>,
    ending: RunEnding,
    out: &mut Queue<Request>,
) -> State {
    let delivered_end = match &ending {
        RunEnding::Ended { .. } => entry.left.is_some(),
        RunEnding::Parked | RunEnding::Failed { .. } | RunEnding::Stopped { .. } => false,
    };
    match workspace {
        Some(workspace) if entry.save && !delivered_end => {
            out.push(Request::Save { owner: id.token(), workspace });
            State::Saving { workspace, ending }
        }
        Some(workspace) if entry.finish_workspace => {
            out.push(Request::FinishWorkspace { owner: id.token(), workspace });
            State::Saving { workspace, ending }
        }
        Some(_) | None => release(entry, facts, workspace, ending, None, out),
    }
}

/// Releases the run's workspace and answers.
fn release(
    entry: &mut Hosted,
    facts: &mut Facts,
    workspace: Option<Token>,
    ending: RunEnding,
    saved: Option<Token>,
    out: &mut Queue<Request>,
) -> State {
    if let Some(workspace) = workspace {
        out.push(Request::Release { workspace });
    }
    answer(entry, facts, ending, saved, out)
}

/// Answers the engine: the run's one answer.
fn answer(
    entry: &mut Hosted,
    facts: &mut Facts,
    ending: RunEnding,
    saved: Option<Token>,
    out: &mut Queue<Request>,
) -> State {
    let (run, attempt) = (entry.run, entry.attempt);
    let work = Work { left: entry.left, saved };
    let answer = match ending {
        RunEnding::Ended { outcome } => {
            facts.push(Fact::Ended { run, attempt });
            Ending::Ended { outcome, work }
        }
        RunEnding::Parked => {
            facts.push(Fact::Parked { run, attempt });
            Ending::Parked { work }
        }
        RunEnding::Stopped { failure, detail } => {
            facts.push(Fact::Failed { run, attempt, failure });
            Ending::Failed { failure, detail, work, model: None }
        }
        RunEnding::Failed { failure, detail, model } => {
            facts.push(Fact::Failed { run, attempt, failure });
            Ending::Failed { failure, detail, work, model }
        }
    };
    let (bound, cut) = mem::replace(&mut entry.runtime.stopped, RunStop::empty()).into_parts();
    let answer = crate::RunAnswer {
        turns: entry.runtime.turns,
        spent: entry.runtime.spent,
        read: entry.runtime.read,
        refused: entry.refusals.take(),
        ending: answer,
        bound,
        cut,
    };
    entry.answer = Some(crate::answers::Kept::Run(answer.clone()));
    if let Some(guides) = crate::answers::guides(entry) {
        out.push(Request::Up(guides));
    }
    out.push(Request::Up(LinkUp::Answer { run, attempt, answer }));
    State::Closed
}

fn deliver_message(agent: Token, message: NamedEvent, out: &mut Queue<Request>) {
    match message.sender {
        Some(sender) => out.push(Request::Agent(crate::ToAgent::Message {
            agent,
            name: message.name,
            sender,
            words: message.event,
            finish_requested: message.finish_requested,
        })),
        None => unreachable!("every held message retains its sender label"),
    }
}

struct Served {
    carried: bool,
    agent: Token,
    call: CallName,
    ask: Ask,
}

/// Serves the host call `call` of the live run `id`, through its workspace
/// or the engine, or answers it as busy.
fn serve(
    entry: &mut Hosted,
    calls: &mut Slab<Call>,
    id: Id<Hosted>,
    workspace: Option<Token>,
    served: Served,
    limits: &Limits,
    out: &mut Queue<Request>,
) {
    let Served { agent, call, ask, carried } = served;
    let name_fits = len(&call) <= limits.event_bytes;
    let input_fits = match &ask {
        Ask::Relay { tool, input, .. } => match len(tool).checked_add(len(input)) {
            Some(bytes) => bytes <= limits.event_bytes,
            None => false,
        },
        Ask::Model { model } => len(model) <= limits.event_bytes,
        Ask::Save { .. } | Ask::Deliver { .. } => true,
    };
    if !name_fits || !input_fits {
        answer_call(agent, call, CallAnswer::Unavailable, out);
        return;
    }
    let delivery = match &ask {
        Ask::Save { .. } | Ask::Deliver { .. } => true,
        Ask::Relay { .. } | Ask::Model { .. } => false,
    };
    if delivery && workspace.is_none() {
        answer_call(agent, call, CallAnswer::Unavailable, out);
        return;
    }
    for pending in &entry.relays {
        let pending = calls.get(*pending).expect("the run owns every relay");
        if pending.name.as_ref() == Some(&call) {
            answer_call(agent, call, CallAnswer::Busy, out);
            return;
        }
    }
    let in_flight = entry.relays.len().saturating_add(u32::from(entry.delivery.is_some()));
    // A delivery changes a workspace: one at a time.
    if in_flight >= limits.run_calls || (delivery && entry.delivery.is_some()) {
        answer_call(agent, call, CallAnswer::Busy, out);
        return;
    }
    let name = Some(call.clone());
    let state = if delivery { call::State::Delivering { agent } } else { call::State::Relayed { agent, carried } };
    // Calls answered in this iteration keep their slots until the reclaim
    // point: a call may find none free even within its run's limit.
    let Ok(call_id) = calls.insert(Call { hosted: id, state, name }) else {
        answer_call(agent, call, CallAnswer::Busy, out);
        return;
    };
    if !delivery {
        let added = entry.relays.insert(call_id).expect("checked the run's calls for room above");
        assert!(added, "a call is new to its run");
    }
    match ask {
        Ask::Save { deadline } => {
            entry.delivery = Some(call_id);
            out.push(Request::DeliverUnchecked {
                deadline,
                owner: call_id.token(),
                workspace: workspace.expect("a save has a workspace"),
            });
        }
        Ask::Deliver { title, body, context } => {
            entry.delivery = Some(call_id);
            out.push(Request::Deliver {
                owner: call_id.token(),
                workspace: workspace.expect("a delivery has a workspace"),
                title,
                body,
                context,
            });
        }
        Ask::Model { model } => {
            out.push(Request::Up(LinkUp::Model { run: entry.run, attempt: entry.attempt, call, model }));
        }
        Ask::Relay { tool, writes, input, deadline } => {
            out.push(Request::Up(LinkUp::Call {
                run: entry.run,
                attempt: entry.attempt,
                contract: entry.contract.expect("routing decodes a start before calls"),
                call,
                tool,
                writes,
                input,
                deadline,
            }));
        }
    }
}

/// The live run withdrew the call its agent names `call`: a relay in flight is
/// answered as withdrawn, or unsent if the link never carried it. A delivery goes on, and is answered once it
/// settles; a call answered already is not found, and nothing happens.
fn withdraw(entry: &mut Hosted, calls: &mut Slab<Call>, call: CallName, out: &mut Queue<Request>) {
    let mut found = None;
    for call_id in &entry.relays {
        let relayed = calls.get(*call_id).expect("a run's calls live until they close");
        let same = relayed.name.as_ref() == Some(&call);
        if same {
            found = Some(*call_id);
        }
    }
    let Some(call_id) = found else {
        return;
    };
    let relayed = calls.get_mut(call_id).expect("found above");
    match relayed.state {
        call::State::Relayed { agent, carried } => {
            let name = relayed.name.as_ref().expect("a pending relay has its name").clone();
            let answer = if carried { CallAnswer::Withdrawn } else { CallAnswer::Unsent };
            answer_call(agent, name, answer, out);
            relayed.state = call::State::Settling;
            out.push(Request::CancelRelay { run: entry.run, attempt: entry.attempt, call });
        }
        call::State::Settling => {}
        call::State::JobDelivering | call::State::Delivering { .. } | call::State::Closed => {
            unreachable!("found among the active relays")
        }
    }
}

/// Leaving live answers each relay's agent at once, then waits for the
/// cancellation of local delivery. Each binding ends with a terminal event.
fn leave(run: Token, attempt: Token, relays: &Set<Id<Call>>, calls: &mut Slab<Call>, out: &mut Queue<Request>) {
    for call_id in relays {
        let entry = calls.get_mut(*call_id).expect("a run's relays live until their terminals");
        match entry.state {
            call::State::Relayed { agent, .. } => {
                let name = entry.name.as_ref().expect("a pending relay has its name").clone();
                answer_call(agent, name.clone(), CallAnswer::Unavailable, out);
                entry.state = call::State::Settling;
                out.push(Request::CancelRelay { run, attempt, call: name });
            }
            call::State::Settling => {}
            call::State::JobDelivering | call::State::Delivering { .. } | call::State::Closed => {
                unreachable!("the run holds only its pending relays")
            }
        }
    }
}

/// How the run ends, as it says it finishes; a cancel it reports is
/// `cancelled`. Saying more than the limits allow breaks the rules.
fn said(finish: Finish, cancelled: Failure, limits: &Limits) -> RunEnding {
    let rules = RunEnding::Failed { failure: Failure::Agent(AgentFailure::Rules), detail: Box::new([]), model: None };
    match finish {
        Finish::Ended { outcome } if len(&outcome) > limits.outcome_bytes => rules,
        Finish::Ended { outcome } => RunEnding::Ended { outcome },
        Finish::Parked => RunEnding::Parked,
        Finish::Failed { failure: RunFailure::Cancelled, model: _ } => {
            RunEnding::Failed { failure: cancelled, detail: Box::new([]), model: None }
        }
        Finish::Failed { failure: RunFailure::Model, model } => {
            RunEnding::Failed { failure: Failure::Run(RunFailure::Model), detail: Box::new([]), model }
        }
        Finish::Failed { failure, model: _ } => {
            RunEnding::Failed { failure: Failure::Run(failure), detail: Box::new([]), model: None }
        }
    }
}

/// A failure's ending gains the detail its agent left as it went.
fn explained(ending: RunEnding, detail: Box<[u8]>) -> RunEnding {
    match ending {
        RunEnding::Failed { failure, detail: _, model } => RunEnding::Failed { failure, detail, model },
        RunEnding::Stopped { failure, detail: _ } => RunEnding::Stopped { failure, detail },
        ending @ (RunEnding::Ended { .. } | RunEnding::Parked) => ending,
    }
}

/// The last bytes of `detail`, as many as the limits keep.
fn tail(detail: Box<[u8]>, limits: &Limits) -> Box<[u8]> {
    let keep = skein_lib::length::usize_of(limits.detail_bytes);
    match detail.len().checked_sub(keep) {
        Some(cut) if cut > 0 => copy_of(detail.get(cut..).expect("cut within the detail")),
        Some(_) | None => detail,
    }
}

fn phase(state: &State) -> Phase {
    match state {
        State::Preparing { .. } => Phase::Preparing,
        State::Starting { .. } => Phase::Starting,
        State::Active { .. } => Phase::Active,
        State::Waiting { .. } => Phase::Waiting,
        State::Cancelling { .. } | State::Unwanted { .. } | State::Stopping { .. } | State::Saving { .. } => {
            Phase::Ending
        }
        State::Closed => Phase::Answered,
    }
}

/// Tell agents whether the engine link can renew their grants (hub.md, 6).
pub(crate) fn renewals(domain: &Hub, held: bool, out: &mut Queue<Request>) {
    for (_, entry) in &domain.hosted {
        match entry.state {
            State::Active { agent, .. } | State::Waiting { agent, .. } | State::Stopping { agent, gone: false, .. } => {
                out.push(Request::Agent(crate::ToAgent::Renewals { agent, held }));
            }
            State::Preparing { .. }
            | State::Starting { .. }
            | State::Cancelling { .. }
            | State::Unwanted { .. }
            | State::Stopping { gone: true, .. }
            | State::Saving { .. }
            | State::Closed => {}
        }
    }
}

/// A refresh is fenced to the attempt and to one of its admitted accounts.
pub(crate) fn grant(domain: &mut Hub, run: Token, attempt: Token, grant: Grant, out: &mut Queue<Request>) {
    let Some(id) = fenced(&domain.names, &domain.hosted, run, attempt) else {
        return;
    };
    let entry = domain.hosted.get_mut(id).expect("a named run is hosted");
    let mut accepted = false;
    for current in &mut entry.grants {
        if current.form.table() == grant.form.table()
            && current.account == grant.account
            && current.generation <= grant.generation
        {
            *current = grant;
            accepted = true;
        }
    }
    if !accepted || !agent_grant(grant.form) {
        return;
    }
    entry.refreshed = true;
    match entry.state {
        State::Active { agent, .. } | State::Waiting { agent, .. } => {
            out.push(Request::Agent(crate::ToAgent::Grant { agent, grant }));
        }
        State::Preparing { .. }
        | State::Starting { .. }
        | State::Cancelling { .. }
        | State::Unwanted { .. }
        | State::Stopping { .. }
        | State::Saving { .. }
        | State::Closed => {}
    }
}

fn next_answer(turns: u32, spent: u64, answer: Ending) -> crate::RunAnswer {
    crate::RunAnswer { turns, spent, read: None, refused: Box::new([]), ending: answer, bound: None, cut: Box::new([]) }
}

fn refuse(assignment: &RunAssignment, refusal: Refusal, out: &mut Queue<Request>) {
    out.push(Request::Up(LinkUp::Answer {
        run: assignment.run,
        attempt: assignment.attempt,
        answer: next_answer(0, 0, Ending::Refused(refusal)),
    }));
}

fn refused(assignment: &RunAssignment, refusal: Refusal, _runtime: &Runtime, out: &mut Queue<Request>) {
    refuse(assignment, refusal, out);
}

/// Parts share the turns' room and telling order (domain/hosts/hub.md, 4).
pub(crate) fn parted(
    domain: &mut Hub,
    env: &Env<Limits>,
    owner: Token,
    part: jig_domain_link::Part,
    out: &mut Queue<Request>,
) {
    let Some(entry) = domain.hosted.get_mut(Id::<Hosted>::from_token(owner)) else { return };
    let agent = match entry.state {
        State::Active { agent, .. } | State::Waiting { agent, .. } | State::Stopping { agent, gone: false, .. } => {
            agent
        }
        State::Preparing { .. }
        | State::Cancelling { .. }
        | State::Starting { .. }
        | State::Unwanted { .. }
        | State::Stopping { gone: true, .. }
        | State::Saving { .. }
        | State::Closed => return,
    };
    if entry.runtime.parts.checked_add(1) != Some(part.number)
        || entry.runtime.turns.checked_add(1) != Some(part.turn)
        || len(&part.body) > env.limits.turn_bytes
    {
        faulted(domain, env, owner, AgentFailure::Rules, out);
        return;
    }
    entry.runtime.parts = part.number;
    let (run, attempt) = (entry.run, entry.attempt);
    let stopping = match entry.state {
        State::Stopping { .. } => true,
        State::Preparing { .. }
        | State::Cancelling { .. }
        | State::Starting { .. }
        | State::Unwanted { .. }
        | State::Active { .. }
        | State::Waiting { .. }
        | State::Saving { .. }
        | State::Closed => false,
    };
    domain.turns.retain(agent, run, attempt, crate::turns::Record::Part(part));
    domain.turns.admit(run, attempt, stopping, &env.limits, out);
}

pub(crate) fn turned(
    domain: &mut Hub,
    env: &Env<Limits>,
    owner: Token,
    mut turn: crate::Turn,
    out: &mut Queue<Request>,
) {
    let id = Id::<Hosted>::from_token(owner);
    let Some(entry) = domain.hosted.get_mut(id) else {
        return;
    };
    let agent = match entry.state {
        State::Active { agent, .. } | State::Waiting { agent, .. } | State::Stopping { agent, gone: false, .. } => {
            agent
        }
        State::Preparing { .. }
        | State::Cancelling { .. }
        | State::Starting { .. }
        | State::Unwanted { .. }
        | State::Stopping { gone: true, .. }
        | State::Saving { .. }
        | State::Closed => return,
    };
    let valid_hub = if entry.runtime.turns.checked_add(1) != Some(turn.turn)
        || len(&turn.body) > env.limits.turn_bytes
        || !turn.refused.is_empty()
    {
        false
    } else {
        entry.runtime.turns = turn.turn;
        entry.runtime.read = turn.read;
        true
    };
    if valid_hub {
        let (run, attempt) = (entry.run, entry.attempt);
        turn.refused = entry.refusals.take();
        domain.turns.retain(agent, run, attempt, crate::turns::Record::Turn(turn));
        let stopping = match entry.state {
            State::Stopping { .. } => true,
            State::Preparing { .. }
            | State::Cancelling { .. }
            | State::Starting { .. }
            | State::Unwanted { .. }
            | State::Active { .. }
            | State::Waiting { .. }
            | State::Saving { .. }
            | State::Closed => false,
        };
        domain.turns.admit(run, attempt, stopping, &env.limits, out);
    } else {
        faulted(domain, env, owner, AgentFailure::Rules, out);
    }
}

/// Release a committed turn and resume the agent reader when room returns.
pub(crate) fn acknowledge_turn(
    domain: &mut Hub,
    env: &Env<Limits>,
    run: Token,
    attempt: Token,
    turn: u32,
    out: &mut Queue<Request>,
) {
    domain.turns.acknowledge(run, attempt, turn);
    domain.turns.admit(run, attempt, false, &env.limits, out);
}

pub(crate) struct Last {
    pub(crate) turns: u32,
    pub(crate) spent: u64,
    pub(crate) finish: Finish,
    pub(crate) read: Option<Token>,
    pub(crate) stopped: RunStop,
}

pub(crate) fn finished(domain: &mut Hub, env: &Env<Limits>, owner: Token, last: Last, out: &mut Queue<Request>) {
    let Last { turns, spent, finish, read, stopped } = last;
    let Some(entry) = domain.hosted.get_mut(Id::<Hosted>::from_token(owner)) else {
        return;
    };
    let valid_hub = turns == entry.runtime.turns;
    if valid_hub {
        entry.runtime.spent = spent;
        entry.runtime.read = read;
    }
    if !valid_hub {
        faulted(domain, env, owner, AgentFailure::Rules, out);
        return;
    }
    finish_run(domain, env, owner, finish, stopped, out);
}

impl Hosted {
    pub(crate) fn grants(&self) -> &[Grant] {
        &self.grants
    }
}

fn agent_grant(form: crate::Form) -> bool {
    match form.table() {
        GrantTable::Accounts | GrantTable::Name => true,
        GrantTable::Application => false,
    }
}

impl Hosted {
    pub(crate) fn job(run: Token, attempt: Token, job: crate::jobs::Job) -> Self {
        Self {
            asks: crate::asks::Pending::new(),
            job: Some(Box::new(job)),
            contract: None,
            run,
            attempt,
            answer: None,
            guides: None,
            grants: Box::new([]),
            refreshed: false,
            drained: false,
            tell_parts: false,
            refusals: crate::refusals::Refusals::new(0),
            save: false,
            finish_workspace: false,
            live: crate::LiveAsk::NONE,
            left: None,
            relays: Set::with_capacity(0),
            delivery: None,
            runtime: Runtime { start: None, turns: 0, parts: 0, spent: 0, read: None, stopped: RunStop::empty() },
            state: State::Closed,
            observed: None,
        }
    }
}
