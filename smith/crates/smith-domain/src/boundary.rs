//! The records that cross the boundary with the protocol layer (skein/docs/foundation/programming-model.md, section 4.4;
//! smith/docs/design/domain/run.md, section 2, and smith/docs/design/domain/run-start.md, section 1, and smith/docs/design/domain/run.md, section 5, and smith/docs/design/domain/run-messages.md, section 1, and smith/docs/design/domain/run-delivery.md, section 1 and smith/docs/design/domain/budget.md and smith/docs/design/domain/run.md, sections 9 and 12;
//! smith/docs/design/domain/session.md, sections 3–6). The
//! domain defines them; the protocol crate depends on it.
//!
//! Three peers are behind it, and each record names which by its variant:
//!
//! - The host, the run child domain's face. A [`Event::Start`] is a call,
//!   answered by exactly one [`Request::Answer`], after a
//!   [`Request::Admitted`] that names the run if it was admitted, so that a
//!   [`Event::Cancel`] can name it. A run's host call, [`Request::Deliver`], is
//!   ended by exactly one [`Event::Delivered`]. After submission the
//!   host operation is never abandoned; its deadline bounds the host terminal.
//!   Duplicate or stale callback owners are inert (smith/docs/design/domain/run-delivery.md, section 1, and smith/docs/design/domain/run.md, section 9).
//!   [`Request::Long`] and [`Request::LongDone`] bracket checks,
//!   provider completions and commands, from issuance to their terminal.
//! - LLM providers, for the sessions: a [`Lower::Complete`] is ended by one
//!   of [`Below::Completed`], [`Below::Failed`] or, after a
//!   [`Lower::Cancel`] that won its race, [`Below::Cancelled`]. Its prompt
//!   and its completion are in the conversation vocabulary ([`crate::llm`]):
//!   a prompt's messages hold text, tool calls sent back as the LLM wrote
//!   them, and their results (the tools' outcome, the run's answer to a tool
//!   it serves, the problem of a call that is none, or not run); a
//!   completion holds text and tool calls, each decoded into a call to the
//!   session's own tools, an ask of a tool the run serves, or a problem.
//! - io, in two families of records for now: the file and process operations
//!   of the sessions' tools, as the tools define them (a [`Lower::Io`] is
//!   ended by [`Below::Done`], with `Cancelled` if a [`Lower::CancelIo`]
//!   won its race), and the run's own looks in its workspace and
//!   its checks (a [`Lower::Read`] by [`Below::Read`], a [`Lower::ProbeHooks`]
//!   by [`Below::HooksProbed`], a [`Lower::Check`] by [`Below::Checked`], or
//!   after a [`Lower::Abort`] by [`Below::Aborted`] if the abort won). They
//!   share a shape (a command run as a contained process, in a root, with a
//!   deadline, is a check for the run and a shell call for the tools), and
//!   become one vocabulary once the io layer is designed. Every io request
//!   carries its deadline, and io runs the race (skein/docs/foundation/programming-model.md, section 5.3).
//!
//! A request's `owner` is the token of whoever asked, echoed on its terminal
//! event. Tokens of different families may be equal: the variant routes a
//! terminal to the child domain that asked.

use skein_lib::{Duration, ReplyTo, Time, Token};
use smith_domain_run as run;
use smith_domain_tools as tools;

use crate::llm::{Completion, Failure, Prompt};
use alloc::boxed::Box;

/// Host credit for unacknowledged turns in one activation (smith/docs/design/protocol/channel.md, sections 3 and 7).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Window {
    /// Maximum turns awaiting acknowledgement.
    pub turns: u32,
    /// Maximum owned concrete message and payload bytes of those turns.
    pub bytes: u64,
}

/// One durable host decision made after the last saved turn.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct AnsweredCall {
    /// The call's stable name across activations.
    pub name: run::CallName,
    /// The host-declared tool the earlier call named.
    pub tool: Box<[u8]>,
    /// The host's answer, in the same vocabulary as a live terminal.
    pub answer: Answered,
}

/// A host decision to describe to the resumed run.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Answered {
    /// The host answered a tool with result or error text.
    Host(run::HostAnswer),
    /// The host answered a delivery in smith's delivery vocabulary.
    Delivery(Box<run::Delivery>),
    /// The host decided the call, but its answer exceeded the receiving bound.
    TooLarge,
}

/// A credential name, never its value.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct GrantName {
    pub account: u32,
    /// Credential generation, echoed unchanged so stale refreshes cannot replace newer credentials.
    pub generation: u64,
}

/// Credential metadata supplied by the host; the domain keeps its name, lifetime and renewal policy.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Grant {
    /// Host-supplied numeric credential account and generation; no secret credential bytes.
    pub name: GrantName,
    /// Remaining monotonic validity of the granted credential.
    pub valid: Duration,
    /// False for a key, which its host never renews (smith/docs/design/domain/session.md, section 4).
    pub renewable: bool,
}

/// Host activation input retained until admission (smith/docs/design/domain/run.md, section 12).
#[derive(PartialEq, Eq, Debug)]
pub struct Start {
    /// Single-use right to answer this call; exactly one terminal consumes it.
    pub reply_to: ReplyTo,
    /// Parent-supplied stable logical host-run scope, preserved across relay
    /// recovery and restarted activations; distinct from live run/callback tokens.
    pub host_run: Token,
    /// Host-supplied positive number, unique for each activation of `host_run`.
    pub activation: u64,
    /// Host identity across activations, or absent to draw one at admission.
    pub identity: Option<run::Identity>,
    /// Credit for turns awaiting durable host acknowledgement.
    pub window: Window,
    /// Triggering messages admitted before any later live input.
    pub messages: Box<[run::Message]>,
    pub charter: run::Charter,
    /// Optional immutable host mounts and initial conflicts, moved to run admission.
    pub workspace: Option<run::Workspace>,
    /// Typed turns, kept without assembling provider messages.
    /// False charter.resume ignores it; semantic refusal never starts fresh.
    /// Receiving record/count caps are checked before root retention.
    pub transcript: Option<smith_domain_session::record::Transcript>,
    /// Whether the host keeps turn parts.
    pub tell_parts: bool,
    /// Parts kept since the last whole turn.
    pub parts: Box<[smith_domain_session::record::Resumed]>,
    /// Host answers the saved transcript does not hold.
    pub answered: Box<[AnsweredCall]>,
    /// Host credential-name and remaining-validity notices, bounded by `Limits.accounts`.
    /// These select a usable credential generation; they grant no workspace or tool authority.
    pub grants: Box<[Grant]>,
}

/// Typed host, provider and IO inputs routed to the owned children. Start yields
/// one host answer; each lower terminal echoes the owner of its pending request.
#[derive(PartialEq, Eq, Debug)]
pub enum Event {
    /// The host cannot renew grants, or can again (domain/session.md, 4).
    Renewals { held: bool },
    /// Terminal for one host relay attempt; old callbacks are inert.
    HostReturned {
        /// Live attempt identity, distinct from durable operation scope.
        relay: run::RelayName,
        /// Bounded host text or settled retry classification.
        reply: run::HostReply,
    },
    /// From the host, a call: start a run on `charter`, and answer once it
    /// has ended. `host_run` is the host's name for the run, echoed on
    /// `Admitted`.
    Start(Start),

    /// Parent-labelled live message, FIFO and bounded before retention by
    /// `Limits.run.messages` and `Limits.run.message_bytes`. Accepted messages
    /// emit no separate admission terminal; the read fence reports consumption.
    Message {
        /// Admitted Open messages request a final reply; Finite ignores this bit.
        finish_requested: bool,
        run: Token,

        /// Active-run unique opaque name, including zero.
        name: Token,

        /// Sender label rendered by the run before admission.
        label: Box<[u8]>,

        /// Attested UTF-8 text; label, separator and text share the rendered-byte cap.
        text: Box<[u8]>,
    },

    /// The host durably kept this turn and every preceding turn of the run.
    Acknowledge { run: Token, turn: u32 },

    /// A refreshed credential, pushed by the engine through the host.
    Grant { grant: Grant },
    /// From the host: stop after the current main turn, without cutting its calls.
    Drain { run: Token, grace: Option<Duration> },
    /// The host kept this part and every preceding part.
    PartKept { run: Token, number: u32 },

    /// From the host: end the run as cancelled unless its answer is decided.
    Cancel {
        /// Root-issued admitted run token, supplied in `Request::Admitted` and echoed by cancellation.
        run: Token,
    },
    /// The host channel is gone: cancel the run without waiting for durable output credit.
    Disconnected { run: Token },
    /// Host terminal for `Deliver`, including while shutdown settles.
    /// Constructor-sealed owned evidence is revalidated against admitted writable
    /// mounts; stale callback generations are inert.
    Delivered { owner: Token, delivery: run::Delivery },

    /// The closed provider and machine face.
    Below(Below),
}

/// Owned host notices and calls, provider calls and IO operations emitted by
/// the root. Calls require the typed terminal documented on their variant.
#[derive(PartialEq, Eq, Debug)]
pub enum Request {
    /// A turn part for the host to keep durably.
    Part { host_run: Token, number: u32, turn: u32, part: smith_domain_session::record::Part },
    /// A host message refused at ingress; this is its one terminal.
    MessageRefused { host_run: Token, name: Token, reason: run::MessageRefusal },

    /// Settled main wait and yield with empty inbox; wall time keeps running.
    /// This observation to the parent owes no terminal; Start's reply right
    /// remains pending until the run's final Answer.
    Waiting {
        host_run: Token,

        /// Latest name consumed by a turn.
        read: Option<Token>,
    },

    /// Main turn; caller owns durable payload and host ACK metadata has
    /// its separate existing owner. Emitted before the final Answer.
    Turn {
        host_run: Token,

        /// One-based output number within this activation.
        number: u32,

        /// One-based place in the conversation, including restored turns.
        position: u32,

        /// First historical turn or a later context window; hosts keep this with the body.
        opens_window: bool,

        /// Latest message consumed by this turn.
        read: Option<Token>,

        /// Cumulative token usage, independently enforced from record prices.
        spent: run::Spend,

        /// Full concrete record including replay and terminal results.
        turn: smith_domain_session::record::Turn,
        /// Whole-archive option, already counted within the record's handoff bound.
        display: Option<smith_domain_session::record::TurnDisplay>,
    },

    /// Opaque declared main host tool, forwarded without interpreting its input.
    /// One terminal is owed per attempt; durable decisions replay by name.
    HostCall {
        /// Stable logical run scope supplied by Start.
        host_run: Token,
        /// One live relay attempt.
        relay: run::RelayName,
        /// Immutable accepted-transcript operation name.
        name: run::CallName,
        ask: run::HostAsk,
        /// Per-relay bounded deadline; withdrawal still owes its terminal.
        deadline: Time,
    },
    /// Ask the host to settle its live relay, retaining the original terminal.
    /// Submitted delivery has no such cancellation operation.
    WithdrawHost {
        /// The live relay attempt, echoed by its `HostReturned` terminal.
        relay: run::RelayName,
    },
    /// To the host: the run it names `host_run` was admitted, and is `run`
    /// from now on.
    Admitted {
        host_run: Token,
        /// Root-issued admitted run token, supplied in `Request::Admitted` and echoed by cancellation.
        run: Token,
    },
    /// To the host, the answer to a `Start`: exactly one per start.
    Answer {
        /// Single-use reply right returned to the layer that issued it.
        to: ReplyTo,
        answer: run::Answer,
        detail: Box<[u8]>,
        /// Descriptions of background commands cut short, empty for an undescribed command, at most 16 in start order.
        cut_short: Box<[Box<[u8]>]>,
        /// Last message covered by a told main turn; none before any read.
        read: Option<Token>,
    },
    /// To the host: main's command continues alongside its turns.
    Background { host_run: Token, number: u32, description: Option<Box<[u8]>> },
    /// To the host: a told background command ended before shutdown stopped it.
    BackgroundEnded { host_run: Token, number: u32 },
    /// To the host: bounded work of `host_run` began; one `LongDone` ends it.
    Long { host_run: Token, operation: Operation, until: Time },
    /// To the host: one announced operation has ended.
    LongDone { host_run: Token },
    /// To the host, deliver the exact checked writable-directory state under
    /// the logical run named `host_run`. The host interprets the unchanged
    /// generic fields and returns its bounded host terminal. Final Change
    /// and separately granted main delivery share the same exclusive checks;
    /// the terminal remains owed through shutdown.
    Deliver {
        /// Durable transcript-derived host call name, scoped by the logical host run.
        /// Callback `owner` is separate; retries of this operation reuse this name.
        name: run::CallName,
        /// Bounded host-operation deadline; the host supplies exactly one
        /// terminal even during shutdown. The run never abandons submission.
        deadline: Time,
        host_run: Token,
        owner: Token,
        /// Declared workspace change with validated host-named fields and bounded aggregate ownership, forwarded unchanged.
        change: run::outcome::Change,
    },

    /// To the host: keep the exclusive workspace tree unchecked; ends in `Delivered`.
    Save { name: run::CallName, deadline: Time, host_run: Token, owner: Token },

    /// Provider authentication rejected this exact credential generation; a notice
    /// to the host, with no terminal owed. Repeated rejection of that generation is suppressed.
    Unauthorized { grant: GrantName },
    /// One program allowance observation for its account; no terminal is owed.
    Usage { account: u32, window: crate::UsageWindow },
    /// The provider reports its account allowance spent.
    Limited {
        account: u32,
        /// The reset, absent when the provider did not say.
        reset: Option<Duration>,
    },
    /// The provider refused an account; its diagnostic reason is not conversation content.
    Refused { account: u32, code: Box<[u8]>, reason: Box<[u8]> },

    /// The closed provider and machine face.
    Lower(Lower),
}

/// Work below the run, reported to its host with its own deadline
/// (smith/docs/design/domain/host.md, section 4; smith/docs/design/protocol/channel.md, section 4).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Operation {
    /// The run reports its checks before a delivery; their terminal ends this span.
    Checks,
    /// The root reports an issued provider completion or its wait out of a rate limit until retry.
    Completion,
    /// The root reports an issued session command; its IO terminal ends this span.
    Command,
    /// A completion awaits a renewable grant; its next grant or close ends this span.
    Grant,
}

/// A granted program command reported running in a successful built-in result.
#[derive(PartialEq, Eq, Debug)]
pub struct ProgramBackground {
    /// Program identity, absent when the result did not name it.
    pub task_id: Option<Box<[u8]>>,
    /// The caller's description, if given, cut to 256 bytes.
    pub description: Option<Box<[u8]>>,
    /// First command line, for local feedback only and only when undescribed.
    pub fallback: Box<[u8]>,
    /// Fallback deadline measured from the result's receipt.
    pub until: Time,
    /// A notice arrived while the result was buffered behind its call.
    pub ended: bool,
}

/// Provider and machine terminals returned to the root or its inline owner.
#[derive(PartialEq, Eq, Debug)]
pub enum Below {
    /// Terminal of Classify: the cut answer, or unusable parts (domain/turn-parts.md, 5).
    Classified { owner: Token, completion: Option<Completion> },
    /// One program allowance observation for the owning completion.
    Usage { owner: Token, window: crate::UsageWindow },
    /// The program observed this whole file version for the addressed session (smith/docs/design/domain/tools.md, 10).
    ReadVersion { owner: Token, place: tools::Place, version: tools::Version },
    /// The program reports a built-in call's result after its completion (smith/docs/design/protocol/programs-claude-code.md, 1.5).
    BuiltinResult { owner: Token, id: Box<[u8]>, text: Box<[u8]>, error: bool, background: Option<ProgramBackground> },
    /// A held shell job's process ended, independently of collection.
    JobEnded { owner: Token },
    /// The program reports that a background command ended.
    ProgramBackgroundEnded { owner: Token, task_id: Box<[u8]> },
    /// Terminal for `Complete`: the LLM produced its next message.
    Completed {
        owner: Token,
        /// Provider completion, validated and charged once before its tools run.
        completion: Completion,
    },
    /// Terminal for `Complete`: the call produced no message.
    Failed {
        owner: Token,
        failure: Failure,
        report: crate::llm::Report,

        evidence: crate::llm::Evidence,

        /// Bounded exact shared-client diagnostic, consumed and dropped by policy.
        /// It never controls text-based retry decisions or enters saved history.
        detail: Box<[u8]>,
    },
    /// Terminal for `Complete`, after `Cancel`: the call was abandoned.
    Cancelled { owner: Token },
    /// Terminal for `Io`.
    Done { owner: Token, done: tools::Done },
    /// Terminal for `Read`.
    Read {
        owner: Token,
        /// IO's one terminal for the run's pending text read.
        read: run::Read,
    },
    /// Terminal for `ProbeHooks`: no hooks directory, or its two checks.
    HooksProbed { owner: Token, hooks: Option<run::Hooks> },
    /// Terminal for `Check`: what the checks' process did.
    Checked {
        owner: Token,
        /// Checks' process terminal, including its bounded diagnostic tail.
        ran: run::Ran,
    },
    /// Terminal for `Check`, after `Abort`: the checks were stopped.
    Aborted { owner: Token },
}

/// Provider and machine operations emitted by the root or its inline owner.
#[derive(PartialEq, Eq, Debug)]
pub enum Lower {
    /// Classify a cut answer with the ordinary decoder, without a provider request (domain/turn-parts.md, 5).
    Classify {
        owner: Token,
        content: Box<[crate::session::llm::Block]>,
        tools: tools::Grants,
        served: Box<[crate::llm::Served]>,
        asker: crate::llm::Asker,
        decoded_call_bytes: u64,
    },
    /// Ask an LLM for its next message, ended by one completion or call terminal.
    Complete {
        /// Session's opaque token, shared with its provider terminals and captured content.
        owner: Token,
        /// Session-owned completion identity; emitted even when no content follows.
        name: crate::llm::CompletionName,
        grant: Option<GrantName>,
        /// Complete provider-neutral conversation snapshot from the root, bounded by session ownership limits.
        prompt: Prompt,
        /// Model progress deadlines and the enclosing session's expiry.
        deadlines: crate::session::Deadlines,

        /// Maximum owned translated completion bytes, including block cells,
        /// replay envelopes and decoded calls. The adapter verifies its configured
        /// bound before preparing the provider request; terminals obey it.
        max_completion_bytes: u64,

        /// Maximum translated completion blocks, reserved with result skeletons
        /// before this request. One terminal remains owed after Cancel.
        max_completion_blocks: u32,

        /// Maximum exact shared-client failure diagnostic bytes. The adapter
        /// verifies compatibility before prepare; policy consumes the
        /// terminal and drops detail without retaining text in facts/history.
        max_failure_bytes: u32,

        /// Aggregate decoded application-call ownership permitted in this
        /// completion, included by the adapter in its full translated byte bound.
        decoded_call_bytes: u64,
    },
    /// Abandon the `Complete` in flight for `owner`. Its terminal event still
    /// comes: `Cancelled`, or whichever outcome won the race.
    Cancel { owner: Token },
    /// End the owner's outstanding completion at the backend's next boundary,
    /// delivering what it holds as that completion. A backend that cannot end
    /// it early lets it complete normally. No terminal of its own is owed;
    /// an owner with no outstanding completion is ignored.
    Yield { owner: Token },
    /// The child conversation `owner` has ended and asks nothing more: a backend
    /// that keeps a process for it ends it (protocol/programs-claude-code.md, 1.10). Sent once,
    /// after the terminal of the conversation's last `Complete`; nothing answers it.
    Close { owner: Token },
    /// Ask io for `op` for a session's tools, giving up at `deadline`.
    Io { owner: Token, op: tools::Op, deadline: Time },
    /// Abandon the `Io` in flight for `owner`. Its terminal event still comes:
    /// `Done` with `Cancelled`, or whichever outcome won the race.
    CancelIo { owner: Token },
    /// Read or stop a machine-held command; ends in one `Done`.
    Job { owner: Token, act: tools::JobAct },
    /// Read the first `max` bytes of the regular file at `at`, following
    /// symbolic links within its root, giving up at `deadline`.
    Read {
        owner: Token,
        at: run::Place,
        /// Requested retained UTF-8 file-byte cap; the IO terminal reports whether the whole file fits.
        max: u32,
        deadline: Time,
    },
    /// Find the delivery hooks in the directory at `at`; ends in `HooksProbed`.
    ProbeHooks { owner: Token, at: run::Place, deadline: Time },
    /// Run the executable at `program`, in its repository's root, as a
    /// contained process, given `bound` of held time within `cap`; keep the last `tail`
    /// bytes of what it writes.
    Check {
        owner: Token,
        /// IO-confined check executable, run as a contained process tree.
        program: run::Place,
        results: Option<Box<[u8]>>,
        bound: Duration,
        cap: Time,
        /// Last output bytes retained under the caller's cap.
        tail: u32,
    },
    /// Stop the `Check` in flight for `owner`. Its terminal still comes:
    /// `Aborted`, or `Checked` if the checks ended first.
    Abort { owner: Token },
}
