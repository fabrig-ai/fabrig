//! Run admission, main and child lifetimes, shared spend and terminal rights
//! (smith/docs/design/domain/run-start.md, section 1, and smith/docs/design/domain/run-messages.md, section 1, and smith/docs/design/domain/run.md, section 7, and smith/docs/design/domain/run-delivery.md, section 1 and smith/docs/design/domain/budget.md and smith/docs/design/domain/run.md, section 9). State retains the charter, prepared
//! guides/checks, run identity, never-reused child ordinals, conversation bindings,
//! call ownership, the wind-down's budget or host cause, and one pending ending.
//! Entrances below act only through bounded queues, slabs and injected time.
//! The run knows no host policy, forge, receipt encoding, authentication or
//! provider syntax. Generic final forms are judged before effects; delivery is
//! one exclusive checked snapshot. Before submission checks may abort; after
//! submission the bounded host terminal remains owed. Final Change
//! landing wins shutdown; a mid-run delivery settles before the pending
//! ending answers. Sessions alone price own usage; the run reserves each
//! completion's maximum across all conversations before the root sends it and
//! returns unused credit on its terminal. Global accounting sums monotonic own
//! deltas, while inclusive subtree totals transfer only as child bills. A charge that cannot fit ends the
//! session before it is added (smith/docs/design/domain/budget.md and smith/docs/design/domain/run.md, section 9).
//!
//! The run and its conversations move through these retained phases. Each row
//! names the event that changes the phase; all issued operations still owe their
//! typed terminal while the run winds down (smith/docs/design/domain/run.md, section 5.2, and smith/docs/design/domain/run-messages.md, section 1, and smith/docs/design/domain/run-delivery.md, section 1.2, and smith/docs/design/domain/run.md, section 9
//! ).
//!
//! ```text
//! run phase    event                              next phase   outward action
//! (none)       admitted Start                     Preparing   Admitted, read/probe
//! Preparing    prepared with work                Working     Open main
//! Preparing    prepared without work             Awaiting    Waiting without fence
//! Awaiting     first message                      Working     Open main
//! Awaiting     cancel, idle or wall deadline      Closed      Answer without session
//! Preparing    cancel or deadline                Stopping    settle read/probe
//! Stopping     read/probe terminal                Winding     close main
//! Working      main wait, empty inbox            Waiting     Waiting
//! Working      main wait, zero wait              Winding     Waiting, Withheld, close main
//! Working      Open text end, empty inbox         Listening   Waiting without a call
//! Listening    labelled message                  Working     Say user message
//! Listening    idle or ordinary wall deadline     Winding     close main, park
//! Waiting      labelled message                  Working     Waited; yield then Say
//! Waiting      idle alarm                         Winding     Withheld, close main
//! Working      finish or other ending             Winding     close main
//! Working      ordinary turns/time spent           Working     close children one per resume
//! Working      last child terminal                 Working     final permit, note once, mode tool choice
//! Working      final allowance spent               Winding     fail budget after current turn
//! Waiting      ordinary time spent                 Winding     Withheld, close main, park
//! Awaiting     ordinary time spent                 Closed      park without session
//! Winding      main and pending calls settled     Closed      Answer
//! ```
//!
//! ```text
//! conversation  event                         next       outward action
//! Pending       run prepared                  Opening    Open
//! Opening       Started                       Running    -
//! Opening       close before Started          Unwanted   await Started or Ended
//! Unwanted      Started                       Closing    Close
//! Running       close                         Closing    Close
//! Opening, Unwanted, Running, Closing
//!               Ended, after its calls return Closed     release bill; maybe Answer
//! ```
//!
//! The two calls with independent lower terminals keep their own phases
//! (smith/docs/design/domain/run.md, section 5.2, and smith/docs/design/domain/run-delivery.md, section 1.2):
//!
//! ```text
//! operation  phase       event                          next        outward action
//! relay      Sending     timeout or withdrawal          Withdrawing WithdrawHost
//! relay      Sending     Busy or Unanswered terminal    Backoff/Closed retry if permitted
//! relay      Withdrawing HostReturned                   Backoff/Closed retry if permitted
//! relay      Backoff     retry alarm                    Sending     HostCall
//! relay      any live    Answered or final terminal     Closed      Return
//! delivery   Checking    check passed, more remain      Checking    Check
//! delivery   Checking    all checks passed             Delivering  Deliver
//! delivery   Checking    required check failed         Closed      Return feedback
//! delivery   Checking    withdrawal                    Aborting    Abort
//! delivery   Aborting    check/abort terminal           Closed      Return stopped
//! delivery   Delivering  Delivered terminal             Closed      Return result
//! ```
//!
//! A submitted delivery remains in Delivering through caller expiry, withdrawal
//! and shutdown; its typed terminal is still owed. The run answers only after
//! the operations it started have settled.

use alloc::boxed::Box;

mod child;
mod gate;
mod jobs;
pub(crate) mod relay;

pub use relay::model_relay_run;
mod yielding;
pub(crate) use yielding::yielded;

use child::{Wanted, sub_agent};
use core::mem;
pub use gate::Most;
use gate::{account_state, begin_wind_down, final_remaining};
pub use gate::{completion_overflow, completion_permit, completion_waits_for_host, reserve, settle_reservation};
pub(crate) use gate::{priced, used};
pub(crate) use jobs::cancelled as jobs_cancelled;
pub(crate) use relay::{host_alarm, host_returned};
use relay::{host_call, host_stop};

use skein_lib::{Deadlines, Duration, Env, Id, Queue, ReplyTo, Slab, Time, Token};

use crate::Workspace;
use crate::agent;
use crate::boundary::{
    Answer, Ask, AskRefusal, End, Fault, HeldWork, Hooks, Invalid, Policy, Ran, Read, Refusal, Request, Returned,
    RunFailure, Stop, Window,
};
use crate::budget::{Exhausted, Spend};
use crate::call::{Call, Calls, Withdrawal, Work};
use crate::charter::{self, Charter, Families, Mode, count};
use crate::delivery::{CallName, Delivery};
use crate::domain::Domain;
use crate::facts::{Asked, FactKind, Facts};
use crate::inbox::{self, Entrance, Inbox};
use crate::land::{self, Settled};
use crate::limits::Limits;
use crate::outcome::{self, Change, Declared};
use crate::prepare::{self, Found, Step};
use crate::wind_down::Cause;
use crate::workspace;
use crate::{opening, prompt};

#[derive(Debug)]
#[expect(clippy::struct_excessive_bools, reason = "independent start policy, transcript and host-stop state")]
pub struct Run {
    /// The budget phase stays known through an accepted terminal.
    wind_down: Option<crate::wind_down::WindDown>,
    /// Exact retained children; closures are emitted one per resume.
    children: skein_lib::Set<Id<Conversation>>,
    identity: crate::Identity,
    /// Next never-reused child ordinal; main is zero.
    next_ordinal: u32,
    /// Injected activation admission time, the basis of budget wall usage.
    started_at: Time,
    pub(crate) lease: crate::lease::Lease,
    pub(crate) charter: Charter,
    pub(crate) host_reach: bool,
    pub(crate) workspace: Option<Workspace>,
    /// What it found in its workspace as it prepared.
    pub(crate) found: Found,
    /// Each directory's guide bound after the charter's host bytes are measured.
    guide_bytes: u32,
    /// The host's name for it.
    pub(crate) host_name: Token,
    /// Host-supplied number that distinguishes this activation's call names.
    pub(crate) activation: u64,
    /// Per-activation acknowledgement credit, reserved at the largest turn size.
    window: Window,
    /// Highest durably acknowledged activation turn.
    acknowledged: u32,
    /// What its conversations have spent.
    spent: Spend,
    /// Maximum charges of completions sent but not yet settled, across all conversations.
    reserved: u64,
    /// Sent completions whose usage has not yet settled.
    reserved_turns: u32,
    /// Nudges given.
    nudges: u32,
    /// Outcomes `finish` refused: rejected, or not landed.
    rejected: u32,
    /// Its conversations, main included, opened and not ended.
    conversations: u32,
    /// Child slots claimed by pending model relays.
    model_calls: u32,
    /// When its budget's time runs out.
    pub(crate) deadline: Time,
    state: State,
    /// Main has sent a completion whose whole turn is not told yet.
    main_turn_pending: bool,
    recovered: skein_lib::Map<u32, Box<Delivery>>,
    /// The host forbids a next main completion, without cutting this turn.
    draining: bool,
    grace: Option<Grace>,
    tell_parts: bool,
    silent: bool,
    parts: u32,
    kept_parts: u32,
    /// Opaque restored history binding consumed when main opens.
    transcript: Option<Token>,
    resumed: bool,
    /// Admitted messages and the outstanding offered/read fence.
    inbox: Inbox,
    /// Activation-local number of main turns told to the host.
    turns: u32,
    /// Last historical session turn sequence, including a restored prefix.
    sequence: Option<u32>,
}

impl Run {
    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub const fn inspection_host_name(&self) -> Token {
        self.host_name
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub const fn inspection_closed(&self) -> bool {
        match self.state {
            State::Closed => true,
            State::Awaiting { .. }
            | State::Preparing { .. }
            | State::Working { .. }
            | State::Stopping { .. }
            | State::Waiting { .. }
            | State::Listening { .. }
            | State::Winding { .. } => false,
        }
    }
}

/// The host's grace starts only after every sent completion has answered.
#[derive(Clone, Copy, Debug)]
enum Grace {
    Waiting(Duration),
    Running(Time),
    Cut,
}

#[derive(Debug)]
enum State {
    /// Looking in its workspace: the look `step` is in flight. Its main
    /// conversation has its slot, and is not opened yet.
    Preparing { reply_to: ReplyTo, main: Id<Conversation>, step: Step },
    /// Prepared without work; main remains unopened while wall and idle time run.
    Awaiting { reply_to: ReplyTo, main: Id<Conversation>, until: Time },
    /// It fails with `failure` once the look in flight has ended.
    Stopping { reply_to: ReplyTo, main: Id<Conversation>, failure: RunFailure },
    /// Its main conversation is at work.
    Working { reply_to: ReplyTo, main: Id<Conversation> },
    /// Main wait remains unanswered; wall and idle timers remain distinct.
    Waiting { reply_to: ReplyTo, main: Id<Conversation>, call: Token, until: Time },
    /// Open main replied with text; idle listening retains no tool call.
    Listening { reply_to: ReplyTo, main: Id<Conversation>, until: Time },
    /// It ends with `ending` once its main conversation has ended.
    Winding { reply_to: ReplyTo, ending: Ending },
    /// Terminal: holds nothing.
    Closed,
}

/// How a winding run ends.
#[derive(Debug)]
enum Ending {
    Parked,
    Accepted(Declared),
    Over(Exhausted),
    Failed(RunFailure),
}

/// A conversation a run opened: main, or a sub-agent.
#[derive(Debug)]
pub(crate) struct Conversation {
    pub(crate) run: Id<Run>,
    kind: crate::facts::Kind,
    opened_at: Time,
    /// The sub-agent call it serves, if it is a sub-agent.
    asker: Option<Id<Call>>,
    position: u32,
    /// Its families of tools.
    families: Families,
    /// What it has spent, by its `Used` so far.
    spent: Spend,
    subtree_spent: u64,
    /// The one provider completion this conversation has reserved with the run.
    reservation: Option<(Token, Most)>,
    /// A budget close keeps its cause through the session terminal.
    budget_close: Option<Exhausted>,
    /// Its calls to the run in flight.
    calls: u32,
    phase: Phase,
}

#[derive(Debug)]
enum Phase {
    /// Not opened yet: its run is preparing or awaiting its first message.
    Pending,
    /// Opened, and not started yet.
    Opening,
    /// Opened, not started yet, and unwanted: closed once it starts.
    Unwanted,
    /// Started, and addressed as `peer`.
    Running { peer: Token },
    /// Closed by its run, and not ended yet.
    Closing,
    /// Terminal: holds nothing.
    Closed,
}

/// The timers of runs and their calls, named by what they are for.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum Alarm {
    /// The budget's time of the run `run` runs out.
    Deadline { run: Id<Run> },
    /// Idle expiry of a waiting main.
    Park { run: Id<Run> },
    /// The deadline of the call `call` passes.
    Call { call: Id<Call> },
    /// Per-relay timeout or retry backoff, independent of caller expiry.
    Host { call: Id<Call> },
    /// The host's grace after every answer in flight.
    Grace { run: Id<Run> },
}

// Entry points, one per event or alarm: look the conversation or run up, take
// its state out, run the cell's handler, follow the run's new state.

/// Owned Start fields moved directly from the boundary event into admission.
/// This transient bundle retains no additional copy or separate allocation.
#[derive(Debug)]
pub(crate) struct Start {
    /// Affine right to the run's one final answer.
    pub(crate) reply_to: ReplyTo,

    /// Host-selected logical run identity.
    pub(crate) host_run: Token,
    /// Host-supplied positive activation number.
    pub(crate) activation: u64,
    pub(crate) identity: Option<crate::Identity>,
    pub(crate) window: Window,
    pub(crate) messages: Box<[crate::Message]>,

    /// Immutable requested contract and budget.
    pub(crate) charter: Charter,

    /// Optional host-owned mount metadata.
    pub(crate) workspace: Option<Workspace>,

    /// Optional opaque history handle.
    pub(crate) transcript: Option<Token>,
    /// Concrete history selected by the parent, independent of the opaque binding.
    pub(crate) resumed: bool,
    pub(crate) tell_parts: bool,
}

/// A refused entrance has no conversation diagnostic or read fence.
fn refuse_start(reply_to: ReplyTo, refusal: Refusal, out: &mut Queue<Request>) {
    out.push(Request::Answer { to: reply_to, answer: Answer::Refused(refusal), read: None, detail: Box::default() });
}

#[expect(clippy::too_many_lines, reason = "admission binds the run and its main before publishing either")]
pub(crate) fn start(domain: &mut Domain, env: &Env<Limits>, start: Start, out: &mut Queue<Request>) {
    let Start {
        reply_to,
        host_run,
        activation,
        identity,
        window,
        messages,
        mut charter,
        workspace,
        transcript,
        resumed,
        tell_parts,
    } = start;
    let Domain { rg_available, host_reach, rng, runs, conversations, calls: _, alarms, facts, ready: budget_ready } =
        domain;
    // A charter that can never fit is invalid, room or not: busy invites a
    // retry.
    if activation == 0 {
        refuse_start(reply_to, Refusal::Invalid(Invalid::Activation), out);
        return;
    }
    if window.turns == 0 || window.largest_turn == 0 || window.bytes < window.largest_turn {
        refuse_start(reply_to, Refusal::Invalid(Invalid::Window), out);
        return;
    }
    let guide_bytes = match charter::check(&charter, workspace.as_ref(), &env.limits) {
        Ok(guide_bytes) => guide_bytes,
        Err(invalid) => {
            refuse_start(reply_to, Refusal::Invalid(invalid), out);
            return;
        }
    };
    if !inbox::messages_valid(&messages, &env.limits) {
        refuse_start(reply_to, Refusal::Invalid(Invalid::Messages), out);
        return;
    }
    let families = workspace::families(workspace.as_ref(), Families::of(&charter.grants));
    if families.tools.inspect && !*rg_available {
        refuse_start(reply_to, Refusal::Invalid(Invalid::Ripgrep), out);
        return;
    }
    if runs.is_full() || conversations.is_full() {
        refuse_start(reply_to, Refusal::Busy, out);
        return;
    }
    let identity = match identity {
        Some(identity) => identity,
        None => crate::Identity::draw(rng),
    };
    charter.budget = charter.budget.with_ceiling_defaults(&env.limits.budget);
    let deadline = env.now.saturating_add(charter.budget.time);
    let found = Found::with_capacity(count(workspace::directories(workspace.as_ref()).len()));
    // A run is stored before its main conversation, which names it, and starts
    // once main has a name too: main's slot is the run's from its admission.
    let run = Run {
        wind_down: None,
        children: skein_lib::Set::with_capacity(env.limits.run_conversations.saturating_sub(1)),
        identity,
        next_ordinal: 1,
        started_at: env.now,
        lease: crate::lease::Lease::Free,
        charter,
        host_reach: *host_reach,
        workspace,
        found,
        guide_bytes,
        host_name: host_run,
        activation,
        window,
        acknowledged: 0,
        spent: Spend::ZERO,
        reserved: 0,
        reserved_turns: 0,
        nudges: 0,
        rejected: 0,
        conversations: 1,
        model_calls: 0,
        deadline,
        state: State::Closed,
        main_turn_pending: false,
        recovered: skein_lib::Map::with_capacity(env.limits.calls),
        draining: false,
        grace: None,
        tell_parts,
        silent: false,
        parts: 0,
        kept_parts: 0,
        transcript,
        resumed,
        inbox: Inbox::new(&env.limits),
        turns: 0,
        sequence: None,
    };
    let id = runs.insert(run).expect("checked for room above");
    facts.about(id.token());
    let conversation = Conversation {
        run: id,
        kind: crate::facts::Kind::Main,
        opened_at: env.now,
        asker: None,
        position: 0,
        families,
        spent: Spend::ZERO,
        subtree_spent: 0,
        reservation: None,
        budget_close: None,
        calls: 0,
        phase: Phase::Pending,
    };
    let main = conversations.insert(conversation).expect("checked for room above");
    out.push(Request::Admitted { host_run, run: id.token() });
    let run = runs.get_mut(id).expect("inserted above");
    let finish_requested = run.inbox.carry(facts, id.token(), messages);
    if run.draining {
        return;
    }
    if finish_requested {
        match run.charter.mode {
            Mode::Open => {
                if begin_wind_down(run, budget_ready, id, Cause::Host) {
                    facts.push(FactKind::Budget { run: id.token(), standing: standing(run, env.now), call: None });
                }
            }
            Mode::Finite => {}
        }
    }
    run.state = match prepare::next(run.workspace.as_ref(), None) {
        Some(step) => look(run, id, reply_to, main, step, env, out),
        None => ready(run, conversations, reply_to, main, env, facts, out),
    };
    follow(runs, alarms, facts, budget_ready, id);
}

/// Admit a named, labelled host message or emit its typed refusal.
/// Input precedes idle alarms; once the answer is decided every message ends refused.
pub(crate) fn message(
    domain: &mut Domain,
    env: &Env<Limits>,
    token: Token,
    message: crate::Message,
    out: &mut Queue<Request>,
) {
    let crate::Message { name, label, text, finish_requested } = message;
    let id = Id::<Run>::from_token(token);
    let Some(run) = domain.runs.get(id) else {
        return;
    };
    let entrance = match run.state {
        State::Stopping { .. } | State::Winding { .. } | State::Closed => Entrance::Ending,
        State::Working { .. } if run.wind_down.is_some() || run.charter.budget.exhausted(run.spent).is_some() => {
            Entrance::Ending
        }
        State::Awaiting { .. }
        | State::Preparing { .. }
        | State::Working { .. }
        | State::Listening { .. }
        | State::Waiting { .. } => Entrance::Open,
    };
    let host_run = run.host_name;
    let bytes = inbox::rendered_bytes(&label, &text).unwrap_or(u64::MAX);
    let run = domain.runs.get_mut(id).expect("checked live run above");
    domain.facts.about(token);
    match run.inbox.admit(name, label, text, entrance, &env.limits) {
        Ok(bytes) => domain.facts.push(FactKind::MessageReceived { run: token, name, bytes }),
        Err(reason) => {
            domain.facts.push(FactKind::MessageRefused { run: token, name, bytes, reason });
            out.push(Request::MessageRefused { host_run, name, reason });
            return;
        }
    }
    if finish_requested {
        match run.charter.mode {
            Mode::Open => {
                if begin_wind_down(run, &mut domain.ready, id, Cause::Host) {
                    domain.facts.push(FactKind::Budget { run: token, standing: standing(run, env.now), call: None });
                }
            }
            Mode::Finite => {}
        }
    }
    let state = mem::replace(&mut run.state, State::Closed);
    run.state = match state {
        State::Awaiting { reply_to, main, until: _ } => open(run, &mut domain.conversations, reply_to, main, env, out),
        State::Waiting { reply_to, main, call, until: _ } => {
            out.push(Request::Return { spent: 0, call, result: Returned::Waited { text: prompt::waited() } });
            State::Working { reply_to, main }
        }
        State::Listening { reply_to, main, until: _ } => {
            let peer = match domain.conversations.get(main).expect("listening main lives").phase {
                Phase::Running { peer } => peer,
                Phase::Pending | Phase::Opening | Phase::Unwanted | Phase::Closing | Phase::Closed => {
                    unreachable!("listening retains a yielded main")
                }
            };
            continue_messages(run, reply_to, main, peer, &env.limits, out)
        }
        state @ (State::Preparing { .. } | State::Working { .. }) => state,
        State::Stopping { .. } | State::Winding { .. } | State::Closed => {
            unreachable!("checked active run")
        }
    };
    follow(&mut domain.runs, &mut domain.alarms, &mut domain.facts, &mut domain.ready, id);
}

/// Offer one queued prefix to an unsent working main request, retaining its told fence.
pub fn offer_messages(domain: &mut Domain, conversation: Token, limits: &Limits) -> Option<Box<[u8]>> {
    let conversation = domain.conversations.get(Id::from_token(conversation))?;
    if conversation.asker.is_some() {
        return None;
    }
    let run = domain.runs.get_mut(conversation.run).expect("conversation retains its run");
    match run.state {
        State::Working { .. } => {}
        State::Awaiting { .. }
        | State::Preparing { .. }
        | State::Stopping { .. }
        | State::Listening { .. }
        | State::Waiting { .. }
        | State::Winding { .. }
        | State::Closed => return None,
    }
    if run.draining || run.inbox.has_offered() {
        return None;
    }
    run.inbox.offer(limits)
}

fn continue_messages(
    run: &mut Run,
    reply_to: ReplyTo,
    main: Id<Conversation>,
    peer: Token,
    limits: &Limits,
    out: &mut Queue<Request>,
) -> State {
    let text = run.inbox.offer(limits).expect("an admitted message fits an offer");
    say(reply_to, main, peer, text, out)
}

/// Root calls this only for main; child bodies are discarded at its routing seam.
/// Turns may still arrive during shutdown, before the terminal.
pub(crate) fn turn(
    domain: &mut Domain,
    conversation: Token,
    record: Token,
    sequence: u32,
    opens_window: bool,
    out: &mut Queue<Request>,
) {
    let conversation = domain.conversations.get(Id::from_token(conversation)).expect("turn precedes session end");
    assert!(conversation.asker.is_none(), "only main enters the host transcript");
    let run = domain.runs.get_mut(conversation.run).expect("run outlives its turns");
    match run.sequence {
        Some(previous) => assert!(previous.checked_add(1) == Some(sequence), "exact historical turn prefix"),
        None => assert!(sequence > 0, "historical sequence is one-based"),
    }
    run.main_turn_pending = false;
    run.sequence = Some(sequence);
    run.turns = run.turns.checked_add(1).expect("activation count is bounded by historical sequence");
    domain.facts.about(conversation.run.token());
    run.inbox.told(conversation.run.token(), run.turns, &mut domain.facts);
    out.push(Request::Turn {
        host_run: run.host_name,
        record,
        number: run.turns,
        position: sequence,
        opens_window,
        read: run.inbox.fence(),
        spent: run.spent,
    });
    let run_id = conversation.run.token();
    if run.draining {
        run.grace = None;
        domain.alarms.cancel(Alarm::Grace { run: conversation.run });
        match run.charter.mode {
            Mode::Finite => cancel(domain, run_id, out),
            // Open main may park at its ensuing yield; an unsent completion
            // instead reaches close_drained at this same turn boundary.
            Mode::Open => {}
        }
    }
}

/// Close main's unsent next completion after its drained turn was told.
/// A child or a run that did not drain retains its own closing path.
pub fn close_drained(domain: &mut Domain, conversation: Token, now: Time, out: &mut Queue<Request>) {
    let Some(conversation) = domain.conversations.get(Id::from_token(conversation)) else { return };
    if conversation.asker.is_some() {
        return;
    }
    let id = conversation.run;
    let run = domain.runs.get(id).expect("conversation retains its run");
    if run.draining && !run.main_turn_pending && run.grace.is_none() {
        domain.facts.begin(now);
        cancel(domain, id.token(), out);
    }
}

/// Release every outstanding turn through the host's durable prefix.
pub(crate) fn acknowledge(domain: &mut Domain, run: Token, turn: u32) {
    let Some(run) = domain.runs.get_mut(Id::from_token(run)) else {
        return;
    };
    if turn > run.acknowledged && turn <= run.turns {
        run.acknowledged = turn;
    }
}

pub(crate) fn park(domain: &mut Domain, id: Id<Run>, out: &mut Queue<Request>) {
    let run = domain.runs.get_mut(id).expect("idle alarm is cancelled before retirement");
    domain.facts.about(id.token());
    let state = mem::replace(&mut run.state, State::Closed);
    run.state = match state {
        State::Awaiting { reply_to, main, until: _ } => unopened(
            run,
            &mut domain.conversations,
            reply_to,
            main,
            Answer::Parked { budget: None, spent: run.spent, turns: run.turns },
            out,
        ),
        State::Listening { reply_to, main, until: _ } => {
            assert!(!run.inbox.has_queued(), "an admitted wake cancels idle expiry");
            wind_down(&mut domain.conversations, reply_to, main, Ending::Parked, out)
        }
        State::Waiting { reply_to, main, call, until: _ } => {
            out.push(Request::Return { spent: 0, call, result: Returned::Withheld });
            assert!(!run.inbox.has_queued(), "an admitted wake cancels idle expiry");
            wind_down(&mut domain.conversations, reply_to, main, Ending::Parked, out)
        }
        State::Preparing { .. }
        | State::Stopping { .. }
        | State::Working { .. }
        | State::Winding { .. }
        | State::Closed => {
            unreachable!("idle alarm belongs only to a retained wait or unopened awaiting main")
        }
    };
    follow(&mut domain.runs, &mut domain.alarms, &mut domain.facts, &mut domain.ready, id);
}

pub(crate) fn read(domain: &mut Domain, env: &Env<Limits>, owner: Token, read: Read, out: &mut Queue<Request>) {
    let Domain { rg_available: _, host_reach: _, rng: _, runs, conversations, calls: _, alarms, facts, ready } = domain;
    let id = Id::<Run>::from_token(owner);
    facts.about(owner);
    let run = runs.get_mut(id).expect("a run lives until its look in flight has ended");
    let state = mem::replace(&mut run.state, State::Closed);
    run.state = match state {
        State::Preparing { reply_to, main, step } => {
            prepare::guide(&mut run.found, step, read, run.guide_bytes);
            prepared(run, conversations, id, reply_to, main, step, env, facts, out)
        }
        State::Stopping { reply_to, main, failure } => stop(run, conversations, reply_to, main, failure, out),
        State::Awaiting { .. }
        | State::Working { .. }
        | State::Listening { .. }
        | State::Waiting { .. }
        | State::Winding { .. }
        | State::Closed => {
            unreachable!("a run reads only while it prepares")
        }
    };
    follow(runs, alarms, facts, ready, id);
}

pub(crate) fn hooks_probed(
    domain: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    hooks: Option<Hooks>,
    out: &mut Queue<Request>,
) {
    let Domain { rg_available: _, host_reach: _, rng: _, runs, conversations, calls: _, alarms, facts, ready } = domain;
    let id = Id::<Run>::from_token(owner);
    facts.about(owner);
    let run = runs.get_mut(id).expect("a run lives until its look in flight has ended");
    let state = mem::replace(&mut run.state, State::Closed);
    run.state = match state {
        State::Preparing { reply_to, main, step } => {
            prepare::hooks(&mut run.found, step, hooks);
            prepared(run, conversations, id, reply_to, main, step, env, facts, out)
        }
        State::Stopping { reply_to, main, failure } => stop(run, conversations, reply_to, main, failure, out),
        State::Awaiting { .. }
        | State::Working { .. }
        | State::Listening { .. }
        | State::Waiting { .. }
        | State::Winding { .. }
        | State::Closed => {
            unreachable!("a run probes only while it prepares")
        }
    };
    follow(runs, alarms, facts, ready, id);
}

/// Resume a known answer without reserving or charging a completion.
pub fn resume_answer(domain: &mut Domain, conversation: Token, now: Time) {
    let conversation = domain.conversations.get(Id::from_token(conversation)).expect("admitted conversation");
    let id = conversation.run;
    if conversation.asker.is_none() {
        domain.runs.get_mut(id).expect("conversation run").main_turn_pending = true;
        arm_grace(domain, id, now);
    }
}

/// A host-decided finish still passes the ordinary outcome judgement.
pub fn recover_delivery(domain: &mut Domain, conversation: Token, position: u32, delivery: Box<Delivery>) {
    let conversation = domain.conversations.get(Id::from_token(conversation)).expect("admitted main");
    let run = domain.runs.get_mut(conversation.run).expect("conversation run");
    run.recovered.insert(position, delivery).expect("one delivery per cut call");
}

/// Host call names count turns within their own activation.
#[must_use]
pub fn call_turn(domain: &Domain, conversation: Token) -> u32 {
    let conversation = domain.conversations.get(Id::from_token(conversation)).expect("admitted conversation");
    domain.runs.get(conversation.run).expect("conversation run").turns.checked_add(1).expect("bounded activation turns")
}

/// The call position identifies a resumed child independently of its new ordinal.
#[must_use]
#[expect(clippy::manual_map, reason = "step code uses exhaustive matches, not closures")]
pub fn resume_position(domain: &Domain, conversation: Token) -> Option<(Token, Option<u32>)> {
    let conversation = domain.conversations.get(Id::from_token(conversation))?;
    let run = domain.runs.get(conversation.run)?;
    let position = match conversation.asker {
        Some(_) => Some(conversation.position),
        None => None,
    };
    Some((run.host_name, position))
}

/// Number a conversation's next part within this activation.
pub fn part(domain: &mut Domain, conversation: Token) -> Option<(Token, u32, u32, u32, u64)> {
    let conversation = domain.conversations.get(Id::from_token(conversation))?;
    let run = domain.runs.get_mut(conversation.run)?;
    if !run.tell_parts || run.silent {
        return None;
    }
    run.parts = run.parts.checked_add(1).expect("bounded activation parts");
    Some((
        run.host_name,
        run.parts,
        run.turns.checked_add(1).expect("next turn"),
        conversation.position,
        run.spent.units,
    ))
}

pub(crate) fn part_kept(domain: &mut Domain, token: Token, number: u32) {
    if let Some(run) = domain.runs.get_mut(Id::from_token(token))
        && number > run.kept_parts
        && number <= run.parts
    {
        run.kept_parts = number;
    }
}

/// Whether a close leaves its current turn open.
#[must_use]
pub fn cutting(domain: &Domain, conversation: Token) -> bool {
    let Some(conversation) = domain.conversations.get(Id::from_token(conversation)) else { return false };
    let run = domain.runs.get(conversation.run).expect("conversation retains run");
    match run.grace {
        Some(Grace::Cut) => true,
        Some(Grace::Waiting(_) | Grace::Running(_)) | None => false,
    }
}

pub(crate) fn cancel_now(domain: &mut Domain, token: Token, out: &mut Queue<Request>) {
    if let Some(run) = domain.runs.get_mut(Id::from_token(token))
        && run.grace.is_some()
    {
        run.silent = true;
        run.grace = Some(Grace::Cut);
    }
    domain.alarms.cancel(Alarm::Grace { run: Id::from_token(token) });
    cancel(domain, token, out);
}

pub(super) fn arm_grace(domain: &mut Domain, id: Id<Run>, now: Time) {
    let run = domain.runs.get_mut(id).expect("live draining run");
    if run.reserved_turns == 0 {
        match run.grace {
            Some(Grace::Waiting(grace)) => {
                let until = now.saturating_add(grace);
                run.grace = Some(Grace::Running(until));
                domain.alarms.arm(Alarm::Grace { run: id }, until).expect("one grace per run");
            }
            Some(Grace::Running(_) | Grace::Cut) | None => {}
        }
    }
}

pub(crate) fn cut(domain: &mut Domain, id: Id<Run>, out: &mut Queue<Request>) {
    let Some(run) = domain.runs.get_mut(id) else { return };
    run.grace = Some(Grace::Cut);
    cancel(domain, id.token(), out);
}

/// Keep a sent main turn whole; all idle phases take the ordinary cancel path.
pub(crate) fn drain(domain: &mut Domain, token: Token, grace: Option<Duration>, now: Time, out: &mut Queue<Request>) {
    let Some(run) = domain.runs.get_mut(Id::from_token(token)) else { return };
    if run.draining {
        return;
    }
    if let Some(grace) = grace
        && run.tell_parts
        && run.main_turn_pending
    {
        run.draining = true;
        run.grace = Some(Grace::Waiting(grace));
        arm_grace(domain, Id::from_token(token), now);
        return;
    }
    match run.state {
        State::Working { .. } if run.main_turn_pending => run.draining = true,
        State::Preparing { .. }
        | State::Awaiting { .. }
        | State::Stopping { .. }
        | State::Working { .. }
        | State::Listening { .. }
        | State::Waiting { .. }
        | State::Winding { .. }
        | State::Closed => cancel(domain, token, out),
    }
}

pub(crate) fn cancel(domain: &mut Domain, run: Token, out: &mut Queue<Request>) {
    let Domain { rg_available: _, host_reach: _, rng: _, runs, conversations, calls: _, alarms, facts, ready } = domain;
    let id = Id::<Run>::from_token(run);
    // A cancel travels down, so it may name a run that has answered and gone.
    let Some(run) = runs.get_mut(id) else {
        return;
    };
    facts.about(id.token());
    let cancelled = Ending::Failed(RunFailure::Cancelled);
    let state = mem::replace(&mut run.state, State::Closed);
    run.state = match state {
        State::Awaiting { reply_to, main, until: _ } => {
            stop(run, conversations, reply_to, main, RunFailure::Cancelled, out)
        }
        State::Preparing { reply_to, main, step: _ } => {
            State::Stopping { reply_to, main, failure: RunFailure::Cancelled }
        }
        State::Waiting { reply_to, main, call, until: _ } => {
            out.push(Request::Return { spent: 0, call, result: Returned::Cancelled });
            wind_down(conversations, reply_to, main, cancelled, out)
        }
        State::Working { reply_to, main } | State::Listening { reply_to, main, until: _ } => {
            wind_down(conversations, reply_to, main, cancelled, out)
        }
        // How the run ends is decided already.
        State::Stopping { reply_to, main, failure } => State::Stopping { reply_to, main, failure },
        State::Winding { reply_to, ending } => State::Winding { reply_to, ending },
        // It answered in this iteration, and is retired already.
        State::Closed => return,
    };
    follow(runs, alarms, facts, ready, id);
}

pub(crate) fn started(domain: &mut Domain, conversation: Token, peer: Token, out: &mut Queue<Request>) {
    let id = Id::<Conversation>::from_token(conversation);
    let conversation = domain.conversations.get_mut(id).expect("a conversation lives until it has ended");
    domain.facts.about(conversation.run.token());
    let phase = mem::replace(&mut conversation.phase, Phase::Closed);
    conversation.phase = match phase {
        Phase::Opening => Phase::Running { peer },
        Phase::Unwanted => closing(peer, out),
        Phase::Pending | Phase::Running { .. } | Phase::Closing | Phase::Closed => {
            unreachable!("a conversation starts once it is opened, before anything else")
        }
    };
}

fn hard_stop(
    state: State,
    conversations: &mut Slab<Conversation>,
    failure: RunFailure,
    out: &mut Queue<Request>,
) -> State {
    match state {
        State::Working { reply_to, main } | State::Listening { reply_to, main, until: _ } => {
            wind_down(conversations, reply_to, main, failed_ending(failure), out)
        }
        State::Waiting { reply_to, main, call, .. } => {
            out.push(Request::Return { spent: 0, call, result: Returned::Cancelled });
            wind_down(conversations, reply_to, main, failed_ending(failure), out)
        }
        State::Winding { reply_to, ending } => {
            let ending = hard_ending(ending, failure);
            State::Winding { reply_to, ending }
        }
        State::Awaiting { .. } | State::Preparing { .. } | State::Stopping { .. } | State::Closed => {
            unreachable!("usage is reported only by live admitted conversations")
        }
    }
}

fn hard_ending(ending: Ending, failure: RunFailure) -> Ending {
    match failure {
        RunFailure::Budget { exhausted: Exhausted::Overflow(_), .. } => failed_ending(failure),
        RunFailure::Transcript(_)
        | RunFailure::Model(_)
        | RunFailure::Budget { .. }
        | RunFailure::Policy(_)
        | RunFailure::Cancelled
        | RunFailure::Stale => match ending {
            ending @ Ending::Accepted(Declared::Change(_)) => ending,
            Ending::Accepted(_) | Ending::Parked | Ending::Over(_) | Ending::Failed(_) => failed_ending(failure),
        },
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "the cell receives concrete origin independently of live callback identity"
)]
pub(crate) fn delegated(
    domain: &mut Domain,
    env: &Env<Limits>,
    conversation: Token,
    call: Token,
    name: CallName,
    ask: Ask,
    deadline: Time,
    held: Option<HeldWork>,
    out: &mut Queue<Request>,
) {
    let Domain { rg_available: _, host_reach: _, rng: _, runs, conversations, calls: _, alarms: _, facts, ready: _ } =
        domain;
    let id = Id::<Conversation>::from_token(conversation);
    let conversation = conversations.get(id).expect("a conversation lives until it has ended");
    let closing = match &conversation.phase {
        Phase::Running { .. } => false,
        Phase::Closing => true,
        Phase::Pending | Phase::Opening | Phase::Unwanted | Phase::Closed => {
            unreachable!("a conversation calls only between starting and ending")
        }
    };
    let run_id = conversation.run;
    facts.about(run_id.token());
    let asked = match &ask {
        Ask::Save => Asked::Save,
        Ask::Wait => Asked::Wait,
        Ask::Host { .. } => Asked::Host,
        Ask::Deliver { .. } => Asked::Deliver,
        Ask::Finish { .. } => Asked::Finish,
        Ask::SubAgent { .. } => Asked::SubAgent,
    };
    facts.push(FactKind::Called { run: run_id.token(), conversation: id.token(), call, ask: asked });
    // The call crossed its conversation's close: it would be withdrawn at once.
    if closing {
        out.push(Request::Return { spent: 0, call, result: Returned::Cancelled });
        return;
    }
    let run = runs.get_mut(run_id).expect("a run lives until its conversations have ended");
    let state = mem::replace(&mut run.state, State::Closed);
    let made = Asking { name, call, deadline };
    let next = match state {
        State::Winding { reply_to, ending } => {
            out.push(Request::Return { spent: 0, call, result: Returned::Cancelled });
            State::Winding { reply_to, ending }
        }
        State::Working { reply_to, main } => {
            let serving = Serving { reply_to, main, conversation: id, made, held };
            serve(domain, env, run_id, serving, ask, out)
        }

        State::Waiting { reply_to, main, call, until } => {
            assert!(id != main, "a withheld wait blocks main's next call");
            let serving = Serving { reply_to, main, conversation: id, made, held };
            match serve(domain, env, run_id, serving, ask, out) {
                State::Working { reply_to, main } => State::Waiting { reply_to, main, call, until },
                State::Preparing { .. }
                | State::Awaiting { .. }
                | State::Stopping { .. }
                | State::Listening { .. }
                | State::Waiting { .. }
                | State::Winding { .. }
                | State::Closed => {
                    unreachable!("a child's ordinary call cannot finish or park main")
                }
            }
        }
        State::Listening { .. }
        | State::Awaiting { .. }
        | State::Preparing { .. }
        | State::Stopping { .. }
        | State::Closed => {
            unreachable!("a run's conversation calls only while the run works or winds down")
        }
    };
    domain.runs.get_mut(run_id).expect("the served call retains its run").state = next;
    follow(&mut domain.runs, &mut domain.alarms, &mut domain.facts, &mut domain.ready, run_id);
}

/// Current completion-local call context; scalar crossing keeps these calls
/// stable while preventing the next completion.
struct Serving {
    reply_to: ReplyTo,
    main: Id<Conversation>,
    conversation: Id<Conversation>,
    made: Asking,
    held: Option<HeldWork>,
}

fn serve(
    domain: &mut Domain,
    env: &Env<Limits>,
    run_id: Id<Run>,
    serving: Serving,
    ask: Ask,
    out: &mut Queue<Request>,
) -> State {
    let Domain { rg_available: _, host_reach: _, rng: _, runs, conversations, calls, alarms, facts: _, ready: _ } =
        domain;
    let run = runs.get_mut(run_id).expect("the served call retains its run");
    let Serving { reply_to, main, conversation, made, held } = serving;
    match ask {
        Ask::Wait => {
            return wait(run, conversations, Serving { reply_to, main, conversation, made, held }, env.now, out);
        }
        Ask::Host { tool, effect, input } => {
            host_call(run, run_id, conversations, calls, alarms, conversation, made, tool, effect, input, env, out);
        }
        Ask::Save => {
            assert!(main == conversation, "only main is offered saving");
            if run.wind_down.is_some() {
                out.push(Request::Return { spent: 0, call: made.call, result: Returned::Cancelled });
            } else if !run.charter.grants.save {
                out.push(Request::Return {
                    spent: 0,
                    call: made.call,
                    result: Returned::Refused { refusal: AskRefusal::NotGranted },
                });
            } else {
                assert!(conversations.get(main).expect("main lives").calls == 0, "saving is an exclusive write");
                begin_landing(
                    run,
                    run_id,
                    conversations,
                    calls,
                    alarms,
                    main,
                    made,
                    Change { fields: Box::new([]) },
                    land::Purpose::Save,
                    env.now,
                    out,
                );
            }
        }
        Ask::Deliver { change } => {
            assert!(main == conversation, "only main is offered delivery");
            deliver(run, run_id, conversations, calls, alarms, main, made, change, env, out);
        }
        Ask::Finish { outcome } => {
            assert!(main == conversation, "only main is offered finish");
            return finish(run, run_id, conversations, calls, alarms, reply_to, main, made, outcome, env, out);
        }
        Ask::SubAgent { brief, families, llm, share } => {
            let wanted = Wanted { brief, families, llm, share };
            sub_agent(run, run_id, conversations, calls, alarms, conversation, made, wanted, env, out);
        }
    }
    State::Working { reply_to, main }
}

fn wait(
    run: &mut Run,
    conversations: &mut Slab<Conversation>,
    serving: Serving,
    now: Time,
    out: &mut Queue<Request>,
) -> State {
    let Serving { reply_to, main, conversation, made, held } = serving;
    let exhausted = run.charter.budget.exhausted(run.spent);
    let result = if main != conversation || !run.charter.grants.wait {
        Returned::Refused { refusal: AskRefusal::NotGranted }
    } else if run.spent.units >= run.charter.budget.spend
        || now >= run.deadline
        || (exhausted.is_some() && run.wind_down.is_none())
    {
        Returned::Refused { refusal: AskRefusal::Over }
    } else if !run.draining
        && run.wind_down.is_none()
        && !run.inbox.has_queued()
        && let Some(held) = held
    {
        Returned::Refused { refusal: AskRefusal::JobsHeld { instruction: prompt::settle_work(&held) } }
    } else if run.wind_down.is_some() || (run.charter.waiting == Duration::ZERO && !run.inbox.has_queued()) {
        out.push(Request::Waiting { host_run: run.host_name, read: run.inbox.fence() });
        out.push(Request::Return { spent: 0, call: made.call, result: Returned::Withheld });
        return wind_down(conversations, reply_to, main, Ending::Parked, out);
    } else if run.draining {
        Returned::Cancelled
    } else if run.inbox.has_queued() {
        Returned::Waited { text: prompt::waited() }
    } else {
        out.push(Request::Waiting { host_run: run.host_name, read: run.inbox.fence() });
        return State::Waiting { reply_to, main, call: made.call, until: now.saturating_add(run.charter.waiting) };
    };
    out.push(Request::Return { spent: 0, call: made.call, result });
    State::Working { reply_to, main }
}

pub(crate) fn withdraw(domain: &mut Domain, conversation: Token, call: Token, out: &mut Queue<Request>) {
    let conversation = Id::<Conversation>::from_token(conversation);
    if let Some(peer) = domain.conversations.get(conversation) {
        let id = peer.run;
        let run = domain.runs.get_mut(id).expect("conversation retains run");
        let waiting = match run.state {
            State::Waiting { call: held, .. } => held == call,
            State::Preparing { .. }
            | State::Awaiting { .. }
            | State::Stopping { .. }
            | State::Working { .. }
            | State::Listening { .. }
            | State::Winding { .. }
            | State::Closed => false,
        };
        if waiting {
            park(domain, id, out);
            return;
        }
    }
    // A withdraw of a call that has returned is stale.
    let Some(id) = domain.calls.find(conversation, call) else {
        return;
    };
    // The call is settling now: its deadline is irrelevant.
    domain.alarms.cancel(Alarm::Call { call: id });
    stop_call(domain, id, Withdrawal::Withdrawn, out);
}

/// The deadline of the call `id` passed before it returned: stop what it is
/// doing.
pub(crate) fn expired(domain: &mut Domain, id: Id<Call>, out: &mut Queue<Request>) {
    stop_call(domain, id, Withdrawal::Expired, out);
}

pub(crate) fn checked(domain: &mut Domain, env: &Env<Limits>, owner: Token, ran: Ran, out: &mut Queue<Request>) {
    let id = Id::<Call>::from_token(owner);
    let call = domain.calls.get_mut(id).expect("a call lives until it returns");
    let run = domain.runs.get(call.run).expect("a run lives until its calls have returned");
    domain.facts.about(call.run.token());
    domain.facts.push(FactKind::CheckFinished { run: call.run.token(), exit: ran.exit });
    out.push(Request::ChecksEnded { host_run: run.host_name });
    let settled = match &mut call.work {
        Work::Landing(landing) => {
            land::checked(landing, id, call.owner, run, working_main(&run.state).is_some(), ran, env, out)
        }
        Work::Child(_) | Work::Host(_) => unreachable!("io and the host answer only a landing's requests"),
    };
    settle(domain, id, settled, out);
}

pub(crate) fn aborted(domain: &mut Domain, owner: Token, out: &mut Queue<Request>) {
    let id = Id::<Call>::from_token(owner);
    let call = domain.calls.get_mut(id).expect("a call lives until it returns");
    let run = domain.runs.get(call.run).expect("a run outlives its checks");
    domain.facts.about(call.run.token());
    out.push(Request::ChecksEnded { host_run: run.host_name });
    let exit = match &mut call.work {
        Work::Landing(landing) => land::aborted(landing, call.owner, out),
        Work::Child(_) | Work::Host(_) => unreachable!("io and the host answer only a landing's requests"),
    };
    domain.facts.push(FactKind::CheckFinished { run: call.run.token(), exit });
    settle(domain, id, Settled::Cancelled, out);
}

pub(crate) fn delivered(domain: &mut Domain, owner: Token, delivery: Delivery, out: &mut Queue<Request>) {
    let id = Id::<Call>::from_token(owner);
    let Some(call) = domain.calls.get(id) else {
        return;
    };
    if domain.calls.find(call.conversation, call.owner) != Some(id) {
        return;
    }
    let call = domain.calls.get_mut(id).expect("the named call is live");
    let run = domain.runs.get(call.run).expect("run waits for the terminal");
    domain.facts.about(call.run.token());
    domain.facts.push(FactKind::Delivered { run: call.run.token(), status: delivery.status() });
    let settled = match &mut call.work {
        Work::Landing(landing) => land::delivered(landing, call.owner, delivery, run, out),
        Work::Child(_) | Work::Host(_) => unreachable!("host answers a delivery call"),
    };
    settle(domain, id, settled, out);
}

fn child_ready(run: &Run, out: &mut Queue<Request>) {
    if let Some(main) = working_main(&run.state) {
        out.push(Request::CompletionReady { conversation: main.token() });
    }
}

fn terminal_failure(end: &End) -> Option<RunFailure> {
    match end {
        End::PriceOverflow => {
            Some(RunFailure::Budget { exhausted: Exhausted::Overflow(crate::Overflow::Spend), used: None, bound: None })
        }
        End::UsageOverflow => {
            Some(RunFailure::Budget { exhausted: Exhausted::Overflow(crate::Overflow::Usage), used: None, bound: None })
        }
        End::Receiving(_)
        | End::TranscriptRefused { .. }
        | End::Closed
        | End::Busy
        | End::Invalid
        | End::Fault(_)
        | End::Budget(_) => None,
    }
}

pub(crate) fn ended(
    domain: &mut Domain,
    conversation: Token,
    end: End,
    spend: Spend,
    detail: Box<[u8]>,
    out: &mut Queue<Request>,
) {
    let Domain { rg_available: _, host_reach: _, rng: _, runs, conversations, calls: _, alarms: _, facts, ready } =
        domain;
    let id = Id::<Conversation>::from_token(conversation);
    let Some(conversation) = conversations.get_mut(id) else {
        return;
    };
    match conversation.phase {
        Phase::Closed => return,
        Phase::Pending | Phase::Opening | Phase::Unwanted | Phase::Running { .. } | Phase::Closing => {}
    }
    assert!(conversation.calls == 0, "a conversation ends once its calls have returned");
    assert!(conversation.reservation.is_none(), "a conversation settles its provider before ending");
    let phase = mem::replace(&mut conversation.phase, Phase::Closed);
    match phase {
        Phase::Opening | Phase::Unwanted | Phase::Running { .. } | Phase::Closing => {}
        Phase::Pending | Phase::Closed => unreachable!("a conversation ends once, once opened"),
    }
    // Its turns were counted as they were used; whatever its end counts beyond
    // them is counted now.
    let unaccounted = spend.unreported(conversation.spent);
    let writing = conversation.families.tools.modify || conversation.families.tools.shell;
    let (run_id, asker) = (conversation.run, conversation.asker);
    let bill = conversation.subtree_spent;
    let budget_close = conversation.budget_close;
    let used = crate::facts::Used {
        turns: spend.turns.max(conversation.spent.turns),
        time: facts.now().saturating_since(conversation.opened_at),
        spend: conversation.spent.units,
    };
    facts.about(run_id.token());
    facts.push(FactKind::Ended { run: run_id.token(), conversation: id.token(), end: end.kind() });
    conversations.retire(id);
    let run = runs.get_mut(run_id).expect("a run lives until its conversations have ended");
    run.spent = run.spent.accumulate(unaccounted).expect("terminal usage was checked before it was reported");
    let changed = account_state(run, ready, run_id, facts.now());
    let snapshot = standing(run, facts.now());
    let failure = terminal_failure(&end);
    if let (Some(failure), Some(_)) = (failure.clone(), asker) {
        let state = mem::replace(&mut run.state, State::Closed);
        run.state = hard_stop(state, conversations, failure, out);
    }
    run.conversations = run.conversations.checked_sub(1).expect("a run counts its conversations");
    let budget_changed = unaccounted.turns > 0 || changed;
    match asker {
        Some(asker) => child_ended(
            domain,
            run_id,
            id,
            asker,
            end,
            budget_close,
            writing,
            used,
            snapshot,
            bill,
            budget_changed,
            out,
        ),
        None => main_ended(domain, run_id, id, end, failure, detail, snapshot, budget_changed, out),
    }
}

#[expect(clippy::too_many_arguments, reason = "a cell handler takes the fields it touches")]
fn child_ended(
    domain: &mut Domain,
    run_id: Id<Run>,
    id: Id<Conversation>,
    asker: Id<Call>,
    end: End,
    budget_close: Option<Exhausted>,
    writing: bool,
    used: crate::facts::Used,
    snapshot: crate::facts::Standing,
    bill: u64,
    budget_changed: bool,
    out: &mut Queue<Request>,
) {
    let Domain { rg_available: _, host_reach: _, rng: _, runs, conversations, calls, alarms, facts, ready } = domain;
    let run = runs.get_mut(run_id).expect("a run lives until its conversations have ended");
    assert!(run.children.remove(&id), "a child is retained until its terminal");
    let finishing = match &mut run.wind_down {
        Some(phase) => phase.child_ended(),
        None => false,
    };
    if writing {
        run.lease.child_returned(asker);
    }
    let left = crate::budget::left(&snapshot);
    let call = calls.get_mut(asker).expect("a sub-agent's call lives until it has ended");
    let result = match &mut call.work {
        Work::Child(child) => {
            let end = match budget_close {
                Some(exhausted) if end == End::Closed => End::Budget(exhausted),
                Some(_) | None => end,
            };
            agent::ended(child, end, used, left)
        }
        Work::Landing(_) | Work::Host(_) => unreachable!("a sub-agent serves a sub-agent's call"),
    };
    let told = tells_budget(&result);
    if told || budget_changed {
        let call = if told { Some(call.owner) } else { None };
        facts.push(FactKind::Budget { run: run_id.token(), standing: snapshot, call });
    }
    crate::facts::child_returned(facts, run_id.token(), call.owner, &result, used);
    out.push(Request::Return { spent: bill, call: call.owner, result });
    retire_call(calls, alarms, conversations, asker);
    if finishing {
        ready.keep(run_id);
        child_ready(run, out);
    }
    follow(runs, alarms, facts, ready, run_id);
}

#[expect(clippy::too_many_arguments, reason = "a cell handler takes the fields it touches")]
fn main_ended(
    domain: &mut Domain,
    run_id: Id<Run>,
    id: Id<Conversation>,
    end: End,
    failure: Option<RunFailure>,
    detail: Box<[u8]>,
    snapshot: crate::facts::Standing,
    budget_changed: bool,
    out: &mut Queue<Request>,
) {
    let Domain { rg_available: _, host_reach: _, rng: _, runs, conversations: _, calls: _, alarms, facts, ready } =
        domain;
    let run = runs.get_mut(run_id).expect("a run lives until its conversations have ended");
    if budget_changed {
        facts.push(FactKind::Budget { run: run_id.token(), standing: snapshot, call: None });
    }
    let state = mem::replace(&mut run.state, State::Closed);
    run.state = match state {
        State::Working { reply_to, main }
        | State::Listening { reply_to, main, until: _ }
        | State::Waiting { reply_to, main, call: _, until: _ } => {
            assert!(main == id, "a conversation with no asker is main");
            let completed = budget_answer(ending(end, run.spent, run.turns), run, facts.now());
            answer(reply_to, completed, run.inbox.fence(), detail, out)
        }
        State::Winding { reply_to, ending } => {
            let ending = match failure {
                Some(failure) => failed_ending(failure),
                None => ending,
            };
            let completed = finished(ending, run, facts.now());
            answer(reply_to, completed, run.inbox.fence(), detail, out)
        }
        State::Awaiting { .. } | State::Preparing { .. } | State::Stopping { .. } | State::Closed => {
            unreachable!("a run's conversation ends only once the run has opened it")
        }
    };
    follow(runs, alarms, facts, ready, run_id);
}

pub(crate) fn deadline(domain: &mut Domain, id: Id<Run>, out: &mut Queue<Request>) {
    let Domain { rg_available: _, host_reach: _, rng: _, runs, conversations, calls: _, alarms, facts, ready } = domain;
    let run = runs.get_mut(id).expect("an alarm is cancelled before its run closes");
    facts.about(id.token());
    let failure = RunFailure::Budget {
        exhausted: run.charter.budget.exhausted(run.spent).unwrap_or(Exhausted::Time),
        used: None,
        bound: None,
    };
    let state = mem::replace(&mut run.state, State::Closed);
    run.state = match state {
        State::Awaiting { reply_to, main, until: _ } => unopened(
            run,
            conversations,
            reply_to,
            main,
            Answer::Parked { budget: None, spent: run.spent, turns: run.turns },
            out,
        ),
        State::Listening { reply_to, main, until: _ } => {
            assert!(!run.inbox.has_queued(), "an admitted wake cancels idle expiry");
            wind_down(conversations, reply_to, main, Ending::Parked, out)
        }
        State::Waiting { reply_to, main, call, until: _ } => {
            out.push(Request::Return { spent: 0, call, result: Returned::Withheld });
            wind_down(conversations, reply_to, main, Ending::Parked, out)
        }
        State::Preparing { reply_to, main, step: _ } => State::Stopping { reply_to, main, failure },
        State::Working { reply_to, main } => match run.wind_down {
            None if facts.now() < run.deadline => {
                begin_wind_down(run, ready, id, Cause::Budget(Exhausted::Time));
                facts.push(FactKind::Budget { run: id.token(), standing: standing(run, facts.now()), call: None });
                State::Working { reply_to, main }
            }
            None | Some(_) => wind_down(conversations, reply_to, main, failed_ending(failure), out),
        },
        // It was past its budget first.
        State::Stopping { .. } | State::Winding { .. } | State::Closed => {
            unreachable!("the deadline alarm runs only while a run prepares or works")
        }
    };
    follow(runs, alarms, facts, ready, id);
}

/// Child parentage copied from its owned call for the opening fact.
pub(crate) fn opened(conversations: &Slab<Conversation>, conversation: Token) -> crate::facts::Kind {
    conversations.get(Id::from_token(conversation)).expect("a conversation is told of as it opens").kind
}

fn tells_budget(result: &Returned) -> bool {
    match result {
        Returned::Answered { .. } | Returned::Unanswered { .. } => true,
        Returned::Waited { .. }
        | Returned::Withheld
        | Returned::Crossed { .. }
        | Returned::HostAnswered(_)
        | Returned::HostTooLarge { .. }
        | Returned::HostReportedTooLarge
        | Returned::HostUnknown
        | Returned::HostRejected(_)
        | Returned::Delivered(_)
        | Returned::Nothing(_)
        | Returned::DeliveryRefused(_)
        | Returned::Accepted
        | Returned::Rejected { .. }
        | Returned::ChecksFailed { .. }
        | Returned::ChecksNotJudged { .. }
        | Returned::Stale
        | Returned::DeliveryFailed { .. }
        | Returned::Cancelled
        | Returned::TimedOut
        | Returned::Busy
        | Returned::Refused { .. } => false,
    }
}

fn standing(run: &Run, now: Time) -> crate::facts::Standing {
    let nanos = now.saturating_since(run.started_at).as_nanos();
    let millis = (nanos / 1_000_000)
        .checked_add(u64::from(!nanos.is_multiple_of(1_000_000)))
        .expect("a rounded millisecond count fits the nanosecond clock");
    crate::facts::Standing {
        stage: match run.wind_down {
            Some(_) => crate::Stage::WindDown,
            None => crate::Stage::Ordinary,
        },
        turns: run.spent.turns,
        turns_limit: run.charter.budget.turns,
        spend: run.spent.units,
        spend_limit: run.charter.budget.spend,
        time: Duration::from_millis(millis),
        time_limit: run.charter.budget.time,
        reserve: run.charter.reserve,
        reserve_spend: crate::budget::reserve_spend(run.charter.reserve, &run.charter.llm)
            .expect("admission checked reserve spend"),
    }
}

pub(crate) fn check_retry_deadline(run: &Run) -> Option<Time> {
    if run.wind_down.is_some() { None } else { Some(ordinary_deadline(run)) }
}

fn ordinary_deadline(run: &Run) -> Time {
    Time::from_nanos(run.deadline.as_nanos().saturating_sub(run.charter.reserve.time.as_nanos()))
}

/// What a run's state implies, applied after every transition: whether its
/// deadline alarm runs, and whether it is retired.
fn follow(
    runs: &mut Slab<Run>,
    alarms: &mut Deadlines<Alarm>,
    facts: &mut Facts,
    ready: &mut crate::wind_down::Ready,
    id: Id<Run>,
) {
    let run = runs.get_mut(id).expect("a run lives until it is retired");
    let (deadline, closed) = match &run.state {
        State::Awaiting { .. } | State::Working { .. } | State::Listening { .. } | State::Waiting { .. } => {
            let at = match run.wind_down {
                Some(_) => run.deadline,
                None => ordinary_deadline(run),
            };
            (Some(at), false)
        }
        State::Preparing { .. } => (Some(run.deadline), false),
        State::Stopping { .. } | State::Winding { .. } => (None, false),
        State::Closed => (None, true),
    };
    if closed {
        run.lease.assert_free();
        run.inbox.unread(id.token(), facts);
    }
    let alarm = Alarm::Deadline { run: id };
    if let Some(at) = deadline {
        alarms.arm(alarm, at).expect("the alarm table has room for an alarm per run and per call");
    } else {
        alarms.cancel(alarm);
    }
    match run.grace {
        Some(Grace::Running(until)) => {
            alarms.arm(Alarm::Grace { run: id }, until).expect("one grace per run");
        }
        Some(Grace::Waiting(_) | Grace::Cut) | None => {
            alarms.cancel(Alarm::Grace { run: id });
        }
    }
    let park = Alarm::Park { run: id };
    match run.state {
        State::Awaiting { until, .. } | State::Listening { until, .. } | State::Waiting { until, .. } => {
            alarms.arm(park, until).expect("one independent idle alarm per run");
        }
        State::Preparing { .. }
        | State::Stopping { .. }
        | State::Working { .. }
        | State::Winding { .. }
        | State::Closed => {
            alarms.cancel(park);
        }
    }
    if closed {
        alarms.cancel(Alarm::Grace { run: id });
        ready.remove(id);
        runs.retire(id);
    }
}

/// Whether a working run may still finish, including its final completion
/// with main's turn in flight.
fn working_main(state: &State) -> Option<Id<Conversation>> {
    match state {
        State::Working { main, .. } => Some(*main),
        State::Awaiting { .. }
        | State::Preparing { .. }
        | State::Stopping { .. }
        | State::Listening { .. }
        | State::Waiting { .. }
        | State::Winding { .. }
        | State::Closed => None,
    }
}

/// The landing of the call `id` has settled, as `settled` says: the run goes
/// on, or finishes.
fn settle(domain: &mut Domain, id: Id<Call>, settled: Settled, out: &mut Queue<Request>) {
    let Domain { rg_available: _, host_reach: _, rng: _, runs, conversations, calls, alarms, facts, ready } = domain;
    if settled == Settled::Going {
        return;
    }
    let run_id = retire_call(calls, alarms, conversations, id);
    let run = runs.get_mut(run_id).expect("a run lives until its calls have returned");
    run.lease.workspace_returned(id.token());
    let state = mem::replace(&mut run.state, State::Closed);
    run.state = match settled {
        Settled::MidDelivered => match state {
            State::Working { reply_to, main } => working_again(run, conversations, reply_to, main, facts.now(), out),

            State::Winding { reply_to, ending } => State::Winding { reply_to, ending },
            State::Awaiting { .. }
            | State::Preparing { .. }
            | State::Stopping { .. }
            | State::Listening { .. }
            | State::Waiting { .. }
            | State::Closed => {
                unreachable!("delivery starts after main")
            }
        },
        Settled::Finished(change) => match state {
            State::Working { reply_to, main } => {
                wind_down(conversations, reply_to, main, Ending::Accepted(Declared::Change(change)), out)
            }
            // The host landed the checked state, whatever the run was winding down
            // for: main is closing already.
            State::Winding { reply_to, ending: _ } => {
                State::Winding { reply_to, ending: Ending::Accepted(Declared::Change(change)) }
            }
            State::Awaiting { .. }
            | State::Preparing { .. }
            | State::Stopping { .. }
            | State::Listening { .. }
            | State::Waiting { .. }
            | State::Closed => {
                unreachable!("a run lands a change only once it has opened main, and before it answers")
            }
        },
        Settled::Refused => {
            run.rejected = run.rejected.saturating_add(1);
            match state {
                State::Working { reply_to, main } => {
                    working_again(run, conversations, reply_to, main, facts.now(), out)
                }
                state @ State::Winding { .. } => state,
                State::Awaiting { .. }
                | State::Preparing { .. }
                | State::Stopping { .. }
                | State::Listening { .. }
                | State::Waiting { .. }
                | State::Closed => {
                    unreachable!("a run lands a change only once it has opened main, and before it answers")
                }
            }
        }
        Settled::Stale => match state {
            State::Working { reply_to, main } => {
                wind_down(conversations, reply_to, main, Ending::Failed(RunFailure::Stale), out)
            }
            state @ State::Winding { .. } => state,
            State::Awaiting { .. }
            | State::Preparing { .. }
            | State::Stopping { .. }
            | State::Listening { .. }
            | State::Waiting { .. }
            | State::Closed => {
                unreachable!("a run lands a change only once it has opened main, and before it answers")
            }
        },
        Settled::Going | Settled::Cancelled => state,
    };
    follow(runs, alarms, facts, ready, run_id);
}

// Cell handlers: each takes the source state's data by value and returns the
// target state.

/// Asks for the look `step`, preparing.
fn look(
    run: &Run,
    id: Id<Run>,
    reply_to: ReplyTo,
    main: Id<Conversation>,
    step: Step,
    env: &Env<Limits>,
    out: &mut Queue<Request>,
) -> State {
    out.push(prepare::request(
        &run.charter,
        run.workspace.as_ref(),
        step,
        id.token(),
        env.now,
        &env.limits,
        run.guide_bytes,
    ));
    State::Preparing { reply_to, main, step }
}

/// Preparing, the look `step` ended: the next one, or open main.
#[expect(clippy::too_many_arguments, reason = "a cell handler takes the fields it touches")]
fn prepared(
    run: &mut Run,
    conversations: &mut Slab<Conversation>,
    id: Id<Run>,
    reply_to: ReplyTo,
    main: Id<Conversation>,
    step: Step,
    env: &Env<Limits>,
    facts: &mut Facts,
    out: &mut Queue<Request>,
) -> State {
    match prepare::next(run.workspace.as_ref(), Some(step)) {
        Some(next) => look(run, id, reply_to, main, next, env, out),
        None => ready(run, conversations, reply_to, main, env, facts, out),
    }
}

/// Preparation chooses one concrete cell: awaiting without a session, or main opening.
fn ready(
    run: &mut Run,
    conversations: &mut Slab<Conversation>,
    reply_to: ReplyTo,
    main: Id<Conversation>,
    env: &Env<Limits>,
    facts: &mut Facts,
    out: &mut Queue<Request>,
) -> State {
    let id = conversations.get(main).expect("pending main retains its run").run;
    facts.push(FactKind::Prepared {
        run: id.token(),
        guides: prepare::report(&run.found, &run.charter),
        checks: run.found.checks.len(),
    });
    if prompt::has_brief(&run.charter) || run.inbox.has_queued() || !run.charter.grants.wait {
        return open(run, conversations, reply_to, main, env, out);
    }
    out.push(Request::Waiting { host_run: run.host_name, read: None });
    if run.charter.waiting == Duration::ZERO || run.wind_down.is_some() {
        return unopened(
            run,
            conversations,
            reply_to,
            main,
            Answer::Parked { budget: None, spent: run.spent, turns: run.turns },
            out,
        );
    }
    State::Awaiting { reply_to, main, until: env.now.saturating_add(run.charter.waiting) }
}

/// Prepared: open main with what the run found, and the whole budget.
fn open(
    run: &mut Run,
    conversations: &mut Slab<Conversation>,
    reply_to: ReplyTo,
    main: Id<Conversation>,
    env: &Env<Limits>,
    out: &mut Queue<Request>,
) -> State {
    let conversation = conversations.get_mut(main).expect("main lives while its run prepares");
    let phase = mem::replace(&mut conversation.phase, Phase::Closed);
    conversation.phase = match phase {
        Phase::Pending => Phase::Opening,
        Phase::Opening | Phase::Unwanted | Phase::Running { .. } | Phase::Closing | Phase::Closed => {
            unreachable!("main is opened once, when its run has prepared")
        }
    };
    let mut opening = opening::main(
        &run.charter,
        run.resumed,
        run.activation,
        run.identity,
        run.workspace.as_ref(),
        &run.found,
        run.spent,
        run.deadline.saturating_since(env.now),
        &env.limits,
        run.host_reach,
    );
    let offered = run.inbox.offer(&env.limits);
    opening.tell_parts = run.tell_parts;
    opening.prompt = prompt::opening(&run.charter, run.resumed, offered);
    opening.transcript = run.transcript.take();
    out.push(Request::Open { conversation: main.token(), opening });
    State::Working { reply_to, main }
}

/// Stopping, the look in flight ended: main was never opened, and the run
/// answers.
fn stop(
    run: &Run,
    conversations: &mut Slab<Conversation>,
    reply_to: ReplyTo,
    main: Id<Conversation>,
    failure: RunFailure,
    out: &mut Queue<Request>,
) -> State {
    unopened(run, conversations, reply_to, main, Answer::Failed { failure, spent: run.spent, turns: run.turns }, out)
}

/// Retire unopened main and answer without inventing any session terminal.
fn unopened(
    run: &Run,
    conversations: &mut Slab<Conversation>,
    reply_to: ReplyTo,
    main: Id<Conversation>,
    terminal: Answer,
    out: &mut Queue<Request>,
) -> State {
    let conversation = conversations.get_mut(main).expect("main lives while its run prepares");
    let phase = mem::replace(&mut conversation.phase, Phase::Closed);
    match phase {
        Phase::Pending => {}
        Phase::Opening | Phase::Unwanted | Phase::Running { .. } | Phase::Closing | Phase::Closed => {
            unreachable!("main is not opened while its run prepares")
        }
    }
    conversations.retire(main);
    answer(reply_to, terminal, run.inbox.fence(), Box::default(), out)
}

/// Working in the ordinary or finishing phase: main called `finish` as
/// `made`. A refused outcome is returned at once; an accepted verdict ends the
/// run; a change lands, by the call's deadline, and the run goes on meanwhile.
#[expect(clippy::too_many_arguments, reason = "a cell handler takes the fields it touches")]
fn finish(
    run: &mut Run,
    run_id: Id<Run>,
    conversations: &mut Slab<Conversation>,
    calls: &mut Calls,
    alarms: &mut Deadlines<Alarm>,
    reply_to: ReplyTo,
    main: Id<Conversation>,
    made: Asking,
    declared: Declared,
    env: &Env<Limits>,
    out: &mut Queue<Request>,
) -> State {
    let call = made.call;
    let conversation = conversations.get(main).expect("main lives while its run works");
    assert!(conversation.calls == 0, "a finish is a write, which a conversation runs alone");
    if run.charter.grants.wait && run.inbox.has_queued() {
        out.push(Request::Return { spent: 0, call, result: Returned::Crossed { text: prompt::crossed() } });
        return State::Working { reply_to, main };
    }
    let max = env.limits.outcome_bytes;
    let judged = match outcome::owned_bytes(&declared) {
        Some(cost) if cost <= max => outcome::judge(&run.charter.outcome, &declared),
        Some(_) | None => Err(outcome::too_large(max)),
    };
    if let Err(problems) = judged {
        out.push(Request::Return { spent: 0, call, result: Returned::Rejected { problems } });
        run.rejected = run.rejected.saturating_add(1);
        return working_again(run, conversations, reply_to, main, env.now, out);
    }
    match declared {
        completed @ (Declared::Verdict(_) | Declared::Report(_) | Declared::Failure(_)) => {
            out.push(Request::Return { spent: 0, call, result: Returned::Accepted });
            wind_down(conversations, reply_to, main, Ending::Accepted(completed), out)
        }
        Declared::Change(change) => {
            begin_landing(
                run,
                run_id,
                conversations,
                calls,
                alarms,
                main,
                made,
                change,
                land::Purpose::Finish,
                env.now,
                out,
            );
            State::Working { reply_to, main }
        }
    }
}

#[expect(clippy::too_many_arguments, reason = "exclusive main delivery handler takes its owned bindings")]
fn deliver(
    run: &mut Run,
    run_id: Id<Run>,
    conversations: &mut Slab<Conversation>,
    calls: &mut Calls,
    alarms: &mut Deadlines<Alarm>,
    main: Id<Conversation>,
    made: Asking,
    change: Change,
    env: &Env<Limits>,
    out: &mut Queue<Request>,
) {
    let call = made.call;
    assert!(conversations.get(main).expect("main lives").calls == 0, "delivery is an exclusive write");
    let Some(spec) = &run.charter.grants.deliver else {
        out.push(Request::Return { spent: 0, call, result: Returned::Refused { refusal: AskRefusal::NotGranted } });
        return;
    };
    let judged = match change.owned_bytes() {
        Some(bytes) if bytes <= env.limits.outcome_bytes => outcome::judge_change(spec, &change),
        Some(_) | None => Err(outcome::too_large(env.limits.outcome_bytes)),
    };
    if let Err(problems) = judged {
        run.rejected = run.rejected.saturating_add(1);
        out.push(Request::Return { spent: 0, call, result: Returned::Rejected { problems } });
        return;
    }
    begin_landing(run, run_id, conversations, calls, alarms, main, made, change, land::Purpose::Deliver, env.now, out);
}

#[expect(clippy::too_many_arguments, reason = "landing admission receives its owning tables and immutable call")]
fn begin_landing(
    run: &mut Run,
    run_id: Id<Run>,
    conversations: &mut Slab<Conversation>,
    calls: &mut Calls,
    alarms: &mut Deadlines<Alarm>,
    main: Id<Conversation>,
    made: Asking,
    change: Change,
    purpose: land::Purpose,
    now: Time,
    out: &mut Queue<Request>,
) {
    let Asking { name, call, deadline } = made;
    if name.activation != run.activation || name.completion == 0 {
        out.push(Request::Return { spent: 0, call, result: Returned::Refused { refusal: AskRefusal::Name } });
        return;
    }
    if deadline <= now {
        out.push(Request::Return { spent: 0, call, result: Returned::TimedOut });
        return;
    }
    if calls.is_full() {
        out.push(Request::Return { spent: 0, call, result: Returned::Busy });
        return;
    }
    let work = Work::Landing(land::landing(change, name, deadline, purpose, run.recovered.remove(&name.position)));
    let id = begin_call(calls, alarms, Call { run: run_id, conversation: main, owner: call, work }, deadline);
    run.lease.workspace(id.token());
    match &mut calls.get_mut(id).expect("inserted above").work {
        Work::Landing(landing) => land::cancel_jobs(landing, jobs::peer(conversations, main), out),
        Work::Child(_) | Work::Host(_) => unreachable!("inserted as landing"),
    }
    let main = conversations.get_mut(main).expect("main lives");
    main.calls = main.calls.checked_add(1).expect("bounded exclusive call");
}

/// A call a conversation made: its token for it, and its deadline.
struct Asking {
    name: CallName,
    call: Token,
    deadline: Time,
}

/// Stores `call`, there being room, and arms its deadline.
fn begin_call(calls: &mut Calls, alarms: &mut Deadlines<Alarm>, call: Call, deadline: Time) -> Id<Call> {
    let id = calls.insert(call);
    alarms.arm(Alarm::Call { call: id }, deadline).expect("the alarm table has room for an alarm per call");
    id
}

/// Stops what the call `id` is doing, for `why`; it returns once that has
/// settled.
fn stop_call(domain: &mut Domain, id: Id<Call>, why: Withdrawal, out: &mut Queue<Request>) {
    let host = match &domain.calls.get(id).expect("live call").work {
        Work::Host(_) => true,
        Work::Child(_) | Work::Landing(_) => false,
    };
    if host {
        host_stop(domain, id, why, out);
        return;
    }
    let call = domain.calls.get_mut(id).expect("a call lives until it returns, and its alarm with it");
    domain.facts.about(call.run.token());
    match &mut call.work {
        Work::Host(_) => unreachable!("host stop dispatched above"),
        Work::Landing(landing) => land::withdraw(landing, id, why, out),
        Work::Child(child) => {
            if let Some(child) = agent::withdraw(child, why) {
                close(&mut domain.conversations, child, out);
            }
        }
    }
}

/// Retires the call `id`, which has returned: its alarm is cancelled, and its
/// conversation has a call fewer in flight. The run it is of.
fn retire_call(
    calls: &mut Calls,
    alarms: &mut Deadlines<Alarm>,
    conversations: &mut Slab<Conversation>,
    id: Id<Call>,
) -> Id<Run> {
    let call = calls.get(id).expect("a call lives until it returns");
    let (run, conversation) = (call.run, call.conversation);
    calls.retire(id);
    alarms.cancel(Alarm::Call { call: id });
    alarms.cancel(Alarm::Host { call: id });
    let conversation = conversations.get_mut(conversation).expect("a conversation outlives its calls");
    conversation.calls = conversation.calls.checked_sub(1).expect("a conversation counts its calls");
    run
}

fn working_again(
    run: &Run,
    conversations: &mut Slab<Conversation>,
    reply_to: ReplyTo,
    main: Id<Conversation>,
    now: Time,
    out: &mut Queue<Request>,
) -> State {
    match final_remaining(run, now) {
        Ok(()) => State::Working { reply_to, main },
        Err(exhausted) => wind_down(conversations, reply_to, main, Ending::Over(exhausted), out),
    }
}

/// Working, an ending decided: close main, and wait for it to end.
fn wind_down(
    conversations: &mut Slab<Conversation>,
    reply_to: ReplyTo,
    main: Id<Conversation>,
    ending: Ending,
    out: &mut Queue<Request>,
) -> State {
    close(conversations, main, out);
    State::Winding { reply_to, ending }
}

/// Closes the conversation `id` once, retaining an already closing phase: at once, or
/// once it starts. A closing conversation withdraws its own calls.
fn close(conversations: &mut Slab<Conversation>, id: Id<Conversation>, out: &mut Queue<Request>) {
    let conversation = conversations.get_mut(id).expect("a conversation lives until it has ended");
    let phase = mem::replace(&mut conversation.phase, Phase::Closed);
    conversation.phase = match phase {
        Phase::Running { peer } => closing(peer, out),
        // It closes once it starts. A budget close and withdrawal may cross.
        Phase::Opening | Phase::Unwanted => Phase::Unwanted,
        Phase::Closing => Phase::Closing,
        Phase::Pending | Phase::Closed => {
            unreachable!("only an opened live conversation is closed")
        }
    };
}

/// Working, main yielded and may be nudged: tell it to carry on.
fn say(reply_to: ReplyTo, main: Id<Conversation>, peer: Token, text: Box<[u8]>, out: &mut Queue<Request>) -> State {
    out.push(Request::Say { peer, text });
    State::Working { reply_to, main }
}

fn closing(peer: Token, out: &mut Queue<Request>) -> Phase {
    out.push(Request::Close { peer });
    Phase::Closing
}

/// Answers the host: the run is done.
fn answer(
    reply_to: ReplyTo,
    answer: Answer,
    read: Option<Token>,
    detail: Box<[u8]>,
    out: &mut Queue<Request>,
) -> State {
    out.push(Request::Answer { to: reply_to, answer, read, detail });
    State::Closed
}

// Helpers.

fn budget_answer(answer: Answer, run: &Run, now: Time) -> Answer {
    match answer {
        Answer::Failed { failure: RunFailure::Budget { exhausted, .. }, spent, turns } => {
            Answer::Failed { failure: budget_failure(exhausted, run, now), spent, turns }
        }
        other @ (Answer::Failed { .. } | Answer::Accepted { .. } | Answer::Parked { .. } | Answer::Refused(_)) => other,
    }
}

fn budget_failure(exhausted: Exhausted, run: &Run, now: Time) -> RunFailure {
    let crate::ParkedBudget { exhausted, used, bound } = budget_measure(exhausted, run, now);
    RunFailure::Budget { exhausted, used, bound }
}

fn budget_measure(exhausted: Exhausted, run: &Run, now: Time) -> crate::ParkedBudget {
    let fields = match exhausted {
        Exhausted::Turns => Some((u64::from(run.spent.turns), u64::from(run.charter.budget.turns))),
        Exhausted::Spend => Some((run.spent.units, run.charter.budget.spend)),
        Exhausted::Time => {
            Some((now.saturating_since(run.started_at).as_millis(), run.charter.budget.time.as_millis()))
        }
        Exhausted::Tokens(_) | Exhausted::Overflow(_) => None,
    };
    let (used, bound) = match fields {
        Some((used, bound)) => (Some(used), Some(bound)),
        None => (None, None),
    };
    crate::ParkedBudget { exhausted, used, bound }
}

fn failed_ending(failure: RunFailure) -> Ending {
    match failure {
        RunFailure::Budget { exhausted, .. } => Ending::Over(exhausted),
        failure @ (RunFailure::Transcript(_)
        | RunFailure::Model(_)
        | RunFailure::Policy(_)
        | RunFailure::Cancelled
        | RunFailure::Stale) => Ending::Failed(failure),
    }
}

/// The answer of a run whose main conversation ended on its own, the run
/// having spent `spent`.
fn ending(end: End, spent: Spend, turns: u32) -> Answer {
    match end {
        End::PriceOverflow => Answer::Failed {
            failure: RunFailure::Budget {
                exhausted: Exhausted::Overflow(crate::Overflow::Spend),
                used: None,
                bound: None,
            },
            spent,
            turns,
        },
        End::UsageOverflow => Answer::Failed {
            failure: RunFailure::Budget {
                exhausted: Exhausted::Overflow(crate::Overflow::Usage),
                used: None,
                bound: None,
            },
            spent,
            turns,
        },
        End::Receiving(limit) => Answer::Failed {
            failure: RunFailure::Budget { exhausted: Exhausted::Tokens(limit), used: None, bound: None },
            spent,
            turns,
        },
        End::TranscriptRefused { reason } => Answer::Failed { failure: RunFailure::Transcript(reason), spent, turns },
        End::Busy => Answer::Refused(Refusal::Busy),
        End::Invalid => Answer::Refused(Refusal::Invalid(Invalid::Conversation)),
        End::Fault(fault) => Answer::Failed { failure: RunFailure::Model(fault), spent, turns },
        End::Budget(exhausted) => {
            Answer::Failed { failure: RunFailure::Budget { exhausted, used: None, bound: None }, spent, turns }
        }
        End::Closed => unreachable!("a conversation ends closed only once its run has closed it, winding down"),
    }
}

fn parked_budget(run: &Run, now: Time) -> Option<crate::ParkedBudget> {
    let exhausted = run.wind_down.as_ref()?.cause().exhausted()?;
    Some(budget_measure(exhausted, run, now))
}

/// The answer of a run that wound down to `ending`, having spent `spent`.
fn finished(ending: Ending, run: &Run, now: Time) -> Answer {
    let spent = run.spent;
    let turns = run.turns;
    match ending {
        Ending::Parked => Answer::Parked { budget: parked_budget(run, now), spent, turns },
        Ending::Accepted(outcome) => Answer::Accepted { outcome, spent, turns },
        Ending::Over(exhausted) => Answer::Failed { failure: budget_failure(exhausted, run, now), spent, turns },
        Ending::Failed(failure) => Answer::Failed { failure, spent, turns },
    }
}

/// Counts a nudge for a run whose LLM stopped without finishing for `stop`,
/// or says how the run fails instead: when its nudges are used up, or no turn
/// is left in its budget for the LLM to carry on with.
fn nudge(run: &mut Run, stop: Stop, limits: &Limits) -> Result<(), RunFailure> {
    if run.nudges >= limits.nudges {
        return Err(unfinished(stop, run.nudges, run.rejected));
    }
    // Room to start a turn, as a conversation's ceilings have it: some
    // turns, input and output left.
    let spent = run.spent;
    let budget = &run.charter.budget;
    if spent.turns >= budget.turns {
        return Err(RunFailure::Budget { exhausted: Exhausted::Turns, used: None, bound: None });
    }
    if spent.units >= budget.spend {
        return Err(RunFailure::Budget { exhausted: Exhausted::Spend, used: None, bound: None });
    }
    run.nudges = run.nudges.saturating_add(1);
    Ok(())
}

/// How a run fails when its LLM stops without finishing, through `nudges`
/// nudges and `rejected` refused outcomes: as unfinished, or with the fault
/// its last stop shows.
fn unfinished(stop: Stop, nudges: u32, rejected: u32) -> RunFailure {
    match stop {
        Stop::Budget => unreachable!("main has no session-owned final turn"),
        Stop::EndTurn => RunFailure::Policy(Policy::Unfinished { nudges, rejected }),
        Stop::MaxTokens => RunFailure::Model(Fault::Truncated),
        Stop::Refusal => RunFailure::Model(Fault::Declined),
        Stop::NoCalls => RunFailure::Model(Fault::Malformed),
    }
}

/// Drain one wind-down effect: a child close or main's one yield request.
pub(crate) fn resume(domain: &mut Domain, out: &mut Queue<Request>) {
    let Some(id) = domain.ready.pop() else {
        return;
    };
    let run = domain.runs.get(id).expect("ready run is retained until its answer");
    let exhausted = match &run.wind_down {
        Some(crate::wind_down::WindDown::Settling { cause, .. }) => cause.exhausted(),
        Some(crate::wind_down::WindDown::Finishing { noted: false, .. }) => {
            yield_main(run, &domain.conversations, out);
            return;
        }
        Some(crate::wind_down::WindDown::Finishing { noted: true, .. }) | None => return,
    };
    match run.state {
        State::Working { .. } => {}
        State::Preparing { .. }
        | State::Awaiting { .. }
        | State::Stopping { .. }
        | State::Listening { .. }
        | State::Waiting { .. }
        | State::Winding { .. }
        | State::Closed => return,
    }
    domain.facts.about(id.token());
    for child in &run.children {
        let conversation = domain.conversations.get_mut(*child).expect("retained child");
        match conversation.phase {
            Phase::Opening | Phase::Running { .. } => {
                conversation.budget_close = exhausted;
                close(&mut domain.conversations, *child, out);
                domain.ready.keep(id);
                return;
            }
            Phase::Unwanted | Phase::Closing | Phase::Closed => {}
            Phase::Pending => unreachable!("a child is opened at admission"),
        }
    }
}

/// History presence is kept after its handle moves to the main opening.
pub(crate) fn resumed(runs: &Slab<Run>, run: Token) -> bool {
    runs.get(Id::from_token(run)).expect("an admitted run lives through its facts").resumed
}

/// One deferred request when the wind-down reaches main, after child settlement.
fn yield_main(run: &Run, conversations: &Slab<Conversation>, out: &mut Queue<Request>) {
    match run.charter.reply_mode() {
        Mode::Finite => return,
        Mode::Open => {}
    }
    let Some(main) = working_main(&run.state) else { return };
    let main = conversations.get(main).expect("working main is retained");
    if main.reservation.is_none() {
        return;
    }
    match main.phase {
        Phase::Running { peer } => out.push(Request::Yield { peer }),
        Phase::Pending | Phase::Opening | Phase::Unwanted | Phase::Closing | Phase::Closed => {}
    }
}
