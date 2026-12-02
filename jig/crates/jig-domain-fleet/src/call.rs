//! What the fleet relays between the parent and the runs
//! (jig/docs/design/domain/engine/fleet.md;
//! jig/docs/design/domain/hosts/README.md, section 2): inbound events down, a run's
//! host calls up and their answers back, its facts up. Each goes through
//! only while its attempt is the parent's live claim; what comes for an
//! attempt cancelled, replaced, lost or answered is dropped (attempts are
//! fenced), and an inbound event that reaches no worker goes back to the
//! parent, which keeps it.
//! Worker inputs also require the live claim's current hosting channel;
//! foreign channels and channels lost or replaced cannot originate them.
//!
//! A relayed call is the parent's to answer, exactly once: the fleet keeps it
//! until the parent does, whatever becomes of its attempt meanwhile, and
//! passes the answer down only if the attempt is still the live claim, on a
//! worker in contact. A call beyond the room for calls is answered busy at
//! its original address, after ownership and bounded-name validation.

use alloc::boxed::Box;
use core::mem;

use skein_lib::{Id, Queue, ReplyTo, Token, bytes::copy_of, length::len_u64};

use crate::attempt::{Attempt, State, Where};
use crate::boundary::{Message, Request, Undelivered};
use crate::channel;
use crate::domain::Domain;
use crate::facts::Fact;

/// A relayed call the parent has yet to answer.
#[derive(PartialEq, Eq, Hash, Debug)]
pub(crate) struct PendingCall {
    attempt: Id<Attempt>,
    /// The worker's name for it, kept until the parent's answer.
    name: Box<[u8]>,
    writes: bool,
    begun: Option<(u32, u32)>,
}

impl Domain {
    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub fn inspection_relay(&self, mut from: u32) -> Option<(u32, Token, Token, &[u8])> {
        for _ in 0..self.calls.len() {
            let (next, _, call) = self.calls.live_from(from)?;
            if let Some(attempt) = self.attempts.get(call.attempt) {
                return Some((next, attempt.run, attempt.token, &call.name));
            }
            // The attempt is gone; the parent's late answer has no host route.
            from = next;
        }
        None
    }
}

/// Where the parent's live claim is, as far as relaying goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Live {
    /// On the worker of this channel, in contact.
    On(Token),
    /// Its worker's channel was lost.
    Adrift,
    /// The attempt is not the parent's live claim.
    Not,
}

/// Where the attempt `id` is, if it is the parent's live claim.
fn live(domain: &Domain, id: Id<Attempt>) -> Live {
    let Some(entry) = domain.attempts.get(id) else {
        return Live::Not;
    };
    if entry.job.is_some() {
        return Live::Not;
    }
    placed(domain, entry)
}

fn placed(domain: &Domain, entry: &Attempt) -> Live {
    match &entry.state {
        State::Claimed { at: Where::On(channel), .. } => Live::On(channel::token(&domain.channels, *channel)),
        State::Claimed { at: Where::Adrift { .. }, .. } => Live::Adrift,
        State::Waiting { .. }
        | State::Adopted { .. }
        | State::Cancelled { .. }
        | State::Crossed { .. }
        | State::Handed { .. }
        | State::Acknowledged { .. }
        | State::Stray { .. }
        | State::Kept { .. }
        | State::Fenced { .. }
        | State::Closed => Live::Not,
    }
}

/// Whether the attempt `attempt` of `run` is the parent's live claim, and
/// which it is.
fn named(domain: &Domain, run: Token, attempt: Token) -> Option<Id<Attempt>> {
    let &id = domain.names.get(&(run, attempt))?;
    match live(domain, id) {
        Live::On(_) | Live::Adrift => Some(id),
        Live::Not => None,
    }
}

/// The reply bound of the host in contact holding this live claim
/// (jig/docs/design/domain/engine/fleet.md).
pub(crate) fn reply_bound(domain: &Domain, run: Token, attempt: Token) -> Option<u32> {
    let id = named(domain, run, attempt)?;
    match live(domain, id) {
        Live::On(channel) => domain.channels.get(*domain.tokens.get(&channel)?)?.evidence.reply_bytes,
        Live::Adrift | Live::Not => None,
    }
}

/// Only the worker currently hosting the live claim may originate inputs.
pub(crate) fn owned(domain: &Domain, channel: Token, run: Token, attempt: Token) -> Option<Id<Attempt>> {
    let id = named(domain, run, attempt)?;
    match live(domain, id) {
        Live::On(held) if held == channel => Some(id),
        Live::On(_) | Live::Adrift | Live::Not => None,
    }
}

/// A call refused before it takes a slot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CallRefused {
    Unavailable,
    Busy,
}

/// Where the engine sends the answer to a call the fleet stopped keeping.
#[derive(PartialEq, Eq, Debug)]
pub struct CallRoute {
    pub channel: Token,
    pub run: Token,
    pub attempt: Token,
    pub name: Box<[u8]>,
    pub writes: bool,
    /// Completion and position, if the engine named the call when it began.
    pub begun: Option<(u32, u32)>,
}

/// Fence a call, keeping only what binds its answer.
///
/// # Errors
/// An absent live owner or overlong name is unavailable; a full or closed lane is busy.
pub fn admit_call(
    domain: &mut Domain,
    limits: &crate::Limits,
    channel: Token,
    (run, attempt): (Token, Token),
    name: &[u8],
    writes: bool,
    open: bool,
) -> Result<ReplyTo, CallRefused> {
    let id = call_owner(domain, limits, channel, (run, attempt), name, open)?;
    let id = domain
        .calls
        .insert(PendingCall { attempt: id, name: copy_of(name), writes, begun: None })
        .expect("room for a call was checked");
    Ok(ReplyTo::new(id.token()))
}

/// Apply the same attempt, name and room fence to an immediately answered
/// model read, without taking a named-call slot.
///
/// # Errors
/// As for `admit_call`.
pub fn check_model_call(
    domain: &mut Domain,
    limits: &crate::Limits,
    channel: Token,
    address: (Token, Token),
    name: &[u8],
    open: bool,
) -> Result<(), CallRefused> {
    call_owner(domain, limits, channel, address, name, open)?;
    Ok(())
}

fn call_owner(
    domain: &mut Domain,
    limits: &crate::Limits,
    channel: Token,
    (run, attempt): (Token, Token),
    name: &[u8],
    open: bool,
) -> Result<Id<Attempt>, CallRefused> {
    let Some(id) = owned(domain, channel, run, attempt) else {
        domain.facts.push(Fact::Dropped);
        return Err(CallRefused::Unavailable);
    };
    if len_u64(name.len()) > limits.call_name_bytes {
        domain.facts.push(Fact::Dropped);
        return Err(CallRefused::Unavailable);
    }
    if !open || domain.calls.is_full() {
        return Err(CallRefused::Busy);
    }
    Ok(id)
}

/// The worker's name for a pending call, for a refusal that leaves its reply with the parent.
#[must_use]
pub fn pending_call_name(domain: &Domain, token: Token) -> Option<&[u8]> {
    Some(&domain.calls.get(Id::from_token(token))?.name)
}

/// Bind the key's completion and position to an admitted reply that started running.
pub fn mark_call_begun(domain: &mut Domain, reply: Token, completion: u32, position: u32) {
    let entry = domain.calls.get_mut(Id::from_token(reply)).expect("the begun call was admitted");
    entry.begun = Some((completion, position));
}

/// Retire a pending call once, returning its route only while still live.
///
/// # Panics
/// `to` must be the unconsumed reply from admission.
#[must_use]
pub fn answer_call(domain: &mut Domain, to: ReplyTo) -> Option<CallRoute> {
    let id = Id::<PendingCall>::from_token(to.into_token());
    let entry = domain.calls.get_mut(id).expect("the parent answers a call in flight, which is kept until it does");
    let owner = entry.attempt;
    let writes = entry.writes;
    let begun = entry.begun;
    let name = mem::replace(&mut entry.name, Box::new([]));
    domain.calls.retire(id);
    match live(domain, owner) {
        Live::On(channel) => {
            let entry = domain.attempts.get(owner).expect("a live claim is tracked");
            Some(CallRoute { channel, run: entry.run, attempt: entry.token, name, writes, begun })
        }
        Live::Adrift | Live::Not => {
            domain.facts.push(Fact::Dropped);
            None
        }
    }
}

/// A message is handed to the claimed host of its fenced attempt.
pub(crate) fn inbound(domain: &mut Domain, run: Token, attempt: Token, message: Message, out: &mut Queue<Request>) {
    if let Some(&id) = domain.names.get(&(run, attempt))
        && domain.attempts.get(id).expect("named attempt").job.is_some()
    {
        out.push(Request::Undelivered { run, attempt, message, undelivered: Undelivered::Gone });
        return;
    }
    let undelivered = match domain.names.get(&(run, attempt)) {
        Some(&id) => match &domain.attempts.get(id).expect("a named attempt is tracked").state {
            State::Claimed { at: Where::On(channel), .. } => {
                let channel = channel::token(&domain.channels, *channel);
                out.push(Request::Inbound { channel, run, attempt, message });
                return;
            }
            State::Waiting { .. } => Undelivered::Unplaced,
            State::Adopted { .. } | State::Claimed { at: Where::Adrift { .. }, .. } => Undelivered::Adrift,
            State::Cancelled { .. }
            | State::Crossed { .. }
            | State::Handed { .. }
            | State::Acknowledged { .. }
            | State::Stray { .. }
            | State::Kept { .. }
            | State::Fenced { .. } => Undelivered::Gone,
            State::Closed => unreachable!("a closed attempt is no longer named"),
        },
        None => Undelivered::Gone,
    };
    out.push(Request::Undelivered { run, attempt, message, undelivered });
}

/// Credential notices require the live claim's current hosting channel.
pub(crate) fn credential_notice(
    domain: &mut Domain,
    channel: Token,
    run: Token,
    attempt: Token,
    notice: Request,
    out: &mut Queue<Request>,
) {
    if owned(domain, channel, run, attempt).is_some() {
        out.push(notice);
    } else {
        domain.facts.push(Fact::Dropped);
    }
}

/// An application payload must name a live claim on its own channel.
pub(crate) fn owns_attempt(domain: &Domain, channel: Token, run: Token, attempt: Token) -> bool {
    let Some(&id) = domain.names.get(&(run, attempt)) else { return false };
    let Some(entry) = domain.attempts.get(id) else { return false };
    placed(domain, entry) == Live::On(channel)
}

/// Application asks keep no pending table: the root supplies their full address.
pub(crate) fn asked(
    domain: &mut Domain,
    channel: Token,
    run: Token,
    attempt: Token,
    number: u64,
    answer: jig_domain_link::AskAnswer,
    out: &mut Queue<Request>,
) {
    if owns_attempt(domain, channel, run, attempt) {
        out.push(Request::Asked { channel, run, attempt, number, answer });
    }
}
