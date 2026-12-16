//! The host's boundary (domain/hosts/README.md, sections 4 to 5 and domain/hosts/hub.md and domain/hosts/README.md, section 6). Its root
//! translates core messages and the optional workspace and agent capabilities. A
//! request's `owner` names the hosted run or its call; a terminal echoes it.
//! The root owns application workspace items and interprets opaque tokens.

use crate::{
    AgentFailure, AnsweredCall, DeliveryOutcome, Grant, JobKind, MessageRefusal, Mismatch, Preparation, Reason,
    RunFailure, StartCause, StartMessage, Turn, Workspace,
};
use alloc::boxed::Box;
use jig_domain_link::OutputPart;
use skein_lib::{Duration, Token};

/// What of the hub's start did not decode (jig/docs/design/protocol/service-parts.md, 1.2).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Undecoded {
    Version(Mismatch),
    Charter,
    Transcript,
    CallName,
    /// A resumed delivery's evidence, which must decode and agree with its outcome.
    Evidence,
}

/// parent -> host
#[derive(PartialEq, Eq, Debug)]
pub enum Event {
    /// Read for a hosted attempt. An unhosted attempt is refused with number zero.
    Ask {
        run: Token,
        attempt: Token,
        bytes: Box<[u8]>,
    },
    /// A prepared agent's application report, retained with its eventual answer.
    Guides {
        owner: Token,
        bytes: Box<[u8]>,
    },
    /// The engine link was lost: outstanding reads are refused, not retried.
    LinkLost,
    UsageRead {
        read: u64,
        outcome: jig_domain_link::UsageOutcome,
    },
    ListRead {
        read: u64,
        outcome: jig_domain_link::ListOutcome,
    },
    Agent(FromAgent),
    Job(FromJob),
    SourceAnswered {
        owner: Token,
        answer: crate::sources::Answer,
    },
    SourceLost,
    /// Terminal for a cancelled relay: its local delivery and wait have ended.
    RelayCancelled {
        run: Token,
        attempt: Token,
        call: Box<[u8]>,
    },
    /// The root asks the hub to drain (domain/hosts/hub.md, 7): admit no more
    /// work and ask live runs to stop at their turn's end. Jobs run on.
    Drain,
    /// The root's link-drain bound passed; cancel what remains without shutting down.
    DrainPassed,
    /// From the top level: cancel every run hosted now, for `reason` (lost
    /// contact with the engine past its grace, or shutdown). The runs are
    /// cancelled one at a time, from the ready list. A root shutting down
    /// admits no more runs: assignments after it are refused as busy.
    CancelAll {
        reason: Reason,
    },
    /// The link opened; the root supplies the hello's configuration.
    Opened {
        stop_bound: Duration,
        workstreams: Box<[u64]>,
        bounds: crate::Bounds,
        jobs: Box<[crate::JobBound]>,
        application: Box<[u8]>,
    },
    Down(crate::LinkDown),
    /// A hosted assignment with step-7 workspace work even when no save is due.
    AssignFinishing {
        assignment: crate::Assignment,
    },
    /// Terminal for `Prepare`: the workspace is ready, and `workspace` names it
    /// from now on.
    Prepared {
        owner: Token,
        workspace: Token,
    },
    /// Terminal for `Prepare`: the workspace could not be prepared, and
    /// nothing of it is held.
    Unprepared {
        owner: Token,
        failure: Preparation,
        detail: Box<[u8]>,
    },
    /// Terminal for a delivery, including the root's opaque left-work token.
    Delivered {
        owner: Token,
        delivery: Delivery,
    },
    /// Terminal for a save, including the root's opaque saved-work token.
    Saved {
        owner: Token,
        at: Option<Token>,
    },
}

/// host -> parent
#[derive(PartialEq, Eq, Debug)]
pub enum Request {
    /// The link pause changed; the root times a drain independently of shutdown.
    Paused {
        state: jig_domain_link::PauseState,
    },
    Asked {
        run: Token,
        attempt: Token,
        number: u64,
        answer: crate::AskAnswer,
    },
    ReadUsage {
        read: u64,
        source: crate::SourceName,
    },
    ReadList {
        read: u64,
        endpoint: u32,
        grant: Grant,
    },
    CancelRead {
        read: u64,
    },
    Agent(ToAgent),
    Job(ToJob),
    DeliverJob {
        owner: Token,
        workspace: Token,
        delivery: Box<[u8]>,
    },
    Source {
        owner: Token,
        name: crate::SourceName,
        operation: crate::sources::Operation,
        deadline: skein_lib::Time,
    },
    SourceFault,
    Up(crate::LinkUp),
    Hello {
        hello: crate::Hello,
    },
    /// Deliver the unchecked tree with no result fields, with the time left.
    DeliverUnchecked {
        owner: Token,
        workspace: Token,
        deadline: Duration,
    },
    Deliver {
        owner: Token,
        workspace: Token,
        title: Box<[u8]>,
        body: Box<[u8]>,
        /// Application-owned delivery context, passed unchanged.
        context: Option<Box<[u8]>>,
    },
    /// Cancel the local delivery and wait of a relay. Exactly one terminal
    /// follows: `RelayCancelled`, or `Relayed` if its answer won. Remote
    /// effects are not rolled back.
    CancelRelay {
        run: Token,
        attempt: Token,
        call: Box<[u8]>,
    },
    /// Prepare `workspace` for the hosted run `owner`.
    Prepare {
        owner: Token,
        workspace: Workspace,
    },
    /// Abandon the prepare in flight for `owner`, whose run is cancelled. Its
    /// terminal still comes: `Unprepared`, or `Prepared` if the prepare won
    /// the race, and then the workspace is released.
    Abort {
        owner: Token,
    },
    /// Ask the workspace to save unfinished work.
    Save {
        owner: Token,
        workspace: Token,
    },
    /// Finish the workspace without saving unfinished work. Answered by `Saved`.
    FinishWorkspace {
        owner: Token,
        workspace: Token,
    },
    /// The run is done with `workspace`: it goes back to the cache.
    Release {
        workspace: Token,
    },
}

/// The host's agent capability, translated by its root (domain/hosts/hub.md
/// ). These requests carry no process or channel vocabulary.
#[derive(PartialEq, Eq, Debug)]
pub enum ToAgent {
    /// The engine link cannot renew grants, or can again.
    Renewals {
        agent: Token,
        held: bool,
    },
    /// Pass a named message with its sender label and words.
    Message {
        agent: Token,
        name: Token,
        sender: Box<[u8]>,
        words: Box<[u8]>,
        finish_requested: bool,
    },
    /// Answer a call under the agent's opaque name.
    Answer {
        agent: Token,
        call: Box<[u8]>,
        answer: CallAnswer,
    },
    /// Start an agent with its activation and committed conversation state.
    Start {
        owner: Token,
        start: Box<Start>,
    },
    /// The hub holds this turn independently of the engine link.
    Acknowledge {
        agent: Token,
        turn: u32,
    },
    AcknowledgePart {
        agent: Token,
        number: u32,
    },
    Grant {
        agent: Token,
        grant: Grant,
    },
    /// Ask the run to stop at the end of its current turn, then answer and
    /// report `Gone` as for a cancel (domain/hosts/hub.md, 7).
    Drain {
        agent: Token,
        grace: Option<Duration>,
    },
    /// Cancel the run and end what remains past its grace. The start reports
    /// `Gone` once the agent and everything it started have ended.
    Cancel {
        agent: Token,
    },
}

/// What the agent capability reports back to the host. Its root translates
/// the application agent's own vocabulary into these events.
#[derive(PartialEq, Eq, Debug)]
pub enum FromAgent {
    /// A named host or delivery call with arguments.
    Called {
        owner: Token,
        call: Box<[u8]>,
        ask: Ask,
    },
    /// The agent withdrew its named call.
    Withdrawn {
        owner: Token,
        call: Box<[u8]>,
    },
    /// One completed conversation turn from the agent.
    Turn {
        owner: Token,
        turn: Turn,
    },
    Part {
        owner: Token,
        part: jig_domain_link::Part,
    },
    /// A piece of live content (domain/hosts/hub.md, 5).
    Piece {
        owner: Token,
        piece: crate::Piece,
    },
    /// Typed agent activity, kept best effort for the engine.
    Activity {
        owner: Token,
        activity: crate::AgentActivity,
    },
    /// A background command started or ended, kept best effort for the engine.
    Background {
        owner: Token,
        change: jig_domain_link::BackgroundChange,
    },
    /// The provider rejected the account's credential of `generation`.
    Unauthorized {
        owner: Token,
        account: u32,
        generation: u64,
    },
    /// A program's usage window, naming the source by its grant's number.
    Usage {
        owner: Token,
        account: u32,
        window: jig_domain_link::UsageWindow,
    },
    /// The account reached its provider limit; `reset`, when the provider
    /// gave one, is how long until it lifts.
    Limited {
        owner: Token,
        account: u32,
        reset: Option<Duration>,
    },
    /// The provider refused the account, with its code and reason.
    AccountRefused {
        owner: Token,
        account: u32,
        code: Box<[u8]>,
        reason: Box<[u8]>,
    },
    /// Last word, with cumulative accounting.
    Finished {
        owner: Token,
        turns: u32,
        spent: u64,
        read: Option<Token>,
        finish: Finish,
        stopped: jig_domain_link::RunStop,
    },
    /// Routing decoded the start's charter (domain/hosts/hub.md, 8).
    Decoded {
        owner: Token,
        contract: u16,
    },
    /// The agent started, and `agent` names it from now on.
    Started {
        owner: Token,
        agent: Token,
    },
    /// The agent refused its start, before any run began.
    StartRefused {
        cause: StartCause,
        owner: Token,
        why: Box<[u8]>,
    },
    /// The agent had no room for the run's start, before any run began.
    StartBusy {
        owner: Token,
    },
    /// Terminal for `Start`, in place of `Gone`: the host could not start the agent for now.
    StartTransient {
        owner: Token,
        why: Box<[u8]>,
    },
    /// The start carries a wire version the worker cannot read.
    StartVersion {
        owner: Token,
        mismatch: Mismatch,
    },
    /// The agent could not take an inbound event for the run.
    Refused {
        owner: Token,
        name: Token,
        reason: MessageRefusal,
    },
    /// The run waits for its next inbound event.
    Yielded {
        owner: Token,
    },
    /// The agent capability is stopping the agent for `fault`.
    Faulted {
        owner: Token,
        fault: AgentFailure,
    },
    /// Terminal for `Start`: the agent and everything it started are gone.
    /// `detail` is for operators, such as the tail of its error output.
    Gone {
        owner: Token,
        detail: Box<[u8]>,
    },
}

/// The agent's complete start (domain/hosts/README.md, sections 2 and 7).
#[derive(PartialEq, Eq, Debug)]
pub struct Start {
    pub tell_parts: bool,
    pub parts: Box<[jig_domain_link::KeptPart]>,
    pub live: crate::LiveAsk,
    pub workspace: Option<Token>,
    pub charter: Box<[u8]>,
    pub activation: u64,
    pub identity: [u8; 16],
    pub turns: Box<[Box<[u8]>]>,
    pub answered: Box<[AnsweredCall]>,
    pub messages: Box<[StartMessage]>,
    pub grants: Box<[Grant]>,
}

#[derive(PartialEq, Eq, Hash, Debug)]
pub enum Finish {
    Ended { outcome: Box<[u8]> },
    Parked,
    Failed { failure: RunFailure, model: Option<crate::ModelFailure> },
}

/// A host call of a run.
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum Ask {
    /// Keep the workspace unchecked, with a delivery terminal and the time left.
    Save {
        deadline: Duration,
    },
    /// A host tool call, carrying its charter name, write flag, input and time left.
    Relay {
        tool: Box<[u8]>,
        writes: bool,
        input: Box<[u8]>,
        deadline: Duration,
    },
    Model {
        model: Box<[u8]>,
    },
    Deliver {
        title: Box<[u8]>,
        body: Box<[u8]>,
        /// Application-owned delivery context, passed unchanged.
        context: Option<Box<[u8]>>,
    },
}

/// The answer to a host call.
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum CallAnswer {
    /// The engine's answer to a relayed call, as it is.
    Relayed {
        error: bool,
        text: Box<[u8]>,
    },
    Model(crate::ModelAnswer),
    /// How the delivery went.
    Delivered(Delivery),
    /// The run is cancelled or ending: nothing was done. A delivery in flight as
    /// the run leaves live is waited for, and answered with how it went.
    Unavailable,
    /// The run withdrew the relayed call: nothing more is done for it, and
    /// the engine's answer, if one comes, is dropped.
    Withdrawn,
    /// The run withdrew a relay the link never carried (domain/hosts/hub.md, 6).
    Unsent,
    /// The run has as many calls in flight as it may, or a delivery in flight
    /// already: nothing was done. Calls answered within the loop's current
    /// iteration keep their slots until its reclaim point, so a busy call may
    /// find room in the next.
    Busy,
}

/// A workspace's delivery outcome and the root's token for what the run left.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Delivery {
    pub outcome: DeliveryOutcome,
    pub left: Token,
    /// Whether the workspace changed even if the delivery reported a failure.
    pub changed: bool,
}

impl Event {
    /// Whether this input starts work, rather than settling admitted work (domain/hosts/hub.md).
    #[must_use]
    pub fn new_work(&self) -> bool {
        match self {
            Event::Agent(event) => event.new_work(),
            Event::Opened { .. } | Event::Ask { .. } | Event::AssignFinishing { .. } => true,
            Event::Down(event) => event.new_work(),
            Event::LinkLost
            | Event::UsageRead { .. }
            | Event::ListRead { .. }
            | Event::Job(_)
            | Event::SourceAnswered { .. }
            | Event::SourceLost
            | Event::RelayCancelled { .. }
            | Event::Drain
            | Event::DrainPassed
            | Event::CancelAll { .. }
            | Event::Prepared { .. }
            | Event::Unprepared { .. }
            | Event::Delivered { .. }
            | Event::Guides { .. }
            | Event::Saved { .. } => false,
        }
    }
}
impl FromAgent {
    /// Calls start new work; other reports settle hosted work (domain/hosts/hub.md).
    #[must_use]
    pub const fn new_work(&self) -> bool {
        match self {
            FromAgent::Called { .. } => true,
            FromAgent::Withdrawn { .. }
            | FromAgent::Turn { .. }
            | FromAgent::Part { .. }
            | FromAgent::Piece { .. }
            | FromAgent::Activity { .. }
            | FromAgent::Background { .. }
            | FromAgent::Unauthorized { .. }
            | FromAgent::Usage { .. }
            | FromAgent::Limited { .. }
            | FromAgent::AccountRefused { .. }
            | FromAgent::Finished { .. }
            | FromAgent::Decoded { .. }
            | FromAgent::Started { .. }
            | FromAgent::StartRefused { .. }
            | FromAgent::StartBusy { .. }
            | FromAgent::StartTransient { .. }
            | FromAgent::StartVersion { .. }
            | FromAgent::Refused { .. }
            | FromAgent::Yielded { .. }
            | FromAgent::Faulted { .. }
            | FromAgent::Gone { .. } => false,
        }
    }
}

/// host -> parent, inside `Request::Job(ToJob)`.
#[derive(PartialEq, Eq, Debug)]
pub enum ToJob {
    /// Run the job until it ends or its deadline passes, in `workspace` if it has one.
    Run { owner: Token, kind: JobKind, spec: Box<[u8]>, deadline: Duration, workspace: Option<Token> },
    /// Stop it at once and kill its processes. `Gone` follows.
    Stop { owner: Token },
    /// The capability can tell its next output record.
    OutputTaken { owner: Token },
}

impl ToJob {
    /// What a root without a job capability answers (domain/hosts/hub.md, 9).
    #[must_use]
    pub fn refused(self) -> Option<FromJob> {
        match self {
            Self::Run { owner, .. } => Some(FromJob::StartRefused { owner, why: Box::from(&b"no job capability"[..]) }),
            Self::Stop { owner } => Some(FromJob::Gone { owner, detail: Box::new([]) }),
            Self::OutputTaken { .. } => None,
        }
    }
}

/// parent -> host, inside `Event::Job(FromJob)`.
#[derive(PartialEq, Eq, Debug)]
pub enum FromJob {
    /// Its first process started.
    Started { owner: Token },
    /// The capability refused to start it, before anything ran; nothing of it is live.
    StartRefused { owner: Token, why: Box<[u8]> },
    /// One output record, followed by no other until `OutputTaken`.
    Output { owner: Token, process: u32, at: u64, part: OutputPart },
    /// How it ended. At most once per job; a stopped job may end with nothing said.
    Ended { owner: Token, end: JobEnd },
    /// Terminal for `Run`: every process of the job is gone. `detail` is for operators.
    Gone { owner: Token, detail: Box<[u8]> },
}

#[derive(PartialEq, Eq, Debug)]
pub enum JobEnd {
    /// It ended well, with its result and, for a kind that delivers, what to deliver: the
    /// application's bytes, which the hub hands the workspace as they are.
    Finished { result: Box<[u8]>, delivery: Option<Box<[u8]>> },
    /// It ended and said it failed; `detail` is for operators.
    Failed { detail: Box<[u8]> },
    /// Its deadline passed and it was killed.
    Deadline,
}
