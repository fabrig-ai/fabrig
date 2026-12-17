//! The records that cross the boundary with the protocol layer (4.4). The
//! domain defines them; the protocol crate depends on it.
//!
//! Five peers are behind it, and each record names which by its variant:
//!
//! - The engine, over jig's worker link (jig's `domain/hosts/hub.md`, 1;
//!   jig's `protocol/channel/worker-link.md`, section 1), which dials, redials, keeps the
//!   grace and the relays across channels, and tells the domain what it
//!   notices: a channel [`Event::Ready`], [`Event::Lost`], the grace passed
//!   ([`Event::GracePassed`]), a turn to send again ([`Event::Resend`]), a
//!   relay cancelled ([`Event::RelayCancelled`]). What the engine sends is
//!   jig's link vocabulary, the hub's ([`Event::Link`]), but an assignment,
//!   which comes with temper's workspace items beside it ([`Event::Assign`]);
//!   what goes up is the hub's ([`Request::Hello`], [`Request::Link`]), but
//!   a run's or job's answer, which goes with temper's parts beside it
//!   ([`Request::Answer`], [`Request::JobAnswer`]). The hub keeps every turn and answer until the
//!   engine acknowledges it, and the root sends them again right after every
//!   hello. A refusal goes once, and holds no slot.
//! - The protocol layer's routing, which decodes and encodes smith's
//!   payloads by hand-out (jig's `domain/hosts/hub.md`, 8), keeping no state:
//!   a [`Request::Decode`] is answered by one [`Event::Decoded`] and a
//!   [`Request::Encode`] by one [`Event::Encoded`], each in the order it went
//!   out; a [`Request::Fact`] by one [`Event::Activity`], best effort, as
//!   facts are (`domain/worker/README.md`, section 6).
//! - io's agent processes and their channels, as smith's host domain defines
//!   them (`smith_host_domain::process`), carried whole: each of its requests
//!   is ended by the terminal its documentation names. A piece of a run's
//!   live content on a channel comes on its own, as [`Event::Live`], best
//!   effort (`domain/worker/README.md`, section 6).
//! - io's git and file operations, as the checkout defines them
//!   (`temper_worker_domain_checkout::git`): a [`Request::Io`] is ended by one
//!   [`Event::Done`], with `Cancelled` if a [`Request::CancelIo`] won its
//!   race.
//! - The job capability's file and process operations
//!   (temper/docs/design/domain/worker/jobs.md): [`Request::Job`] carries
//!   only operations, and [`Event::Job`] carries their terminals. Paths are
//!   relative to the worker root, as the checkout's `workspaces/<token>`
//!   paths are; the protocol layer resolves them beneath that root.
//!
//! The shell tells the domain to shut down ([`Event::Shutdown`]); the domain
//! says [`Request::Stop`] once, when it has no agent, hand-out or workspace
//! left, and either no run and the engine has every turn and answer, or, the
//! engine out of reach past the grace, no run left to answer, so that it
//! gives up the turns and answers it keeps, counted (`domain/worker/README.md`,
//! section 2). The facts still out to be decoded do not hold it: they are
//! counted dropped.
//!
//! A request's `owner` is the token of whoever asked, echoed on its terminal
//! event. Tokens of different families may be equal: the variant routes a
//! terminal to the child domain that asked.

use alloc::boxed::Box;
use jig_domain_link::SourceName;

use crate::wire;
use jig_domain_host as host;
use skein_lib::{Time, Token};
use smith_host_domain as agent;
use temper_worker_domain_checkout::git;
use temper_worker_domain_tooling as tooling;

/// A Smith notice admitted by the host domain, before protocol translation.
#[derive(PartialEq, Eq, Debug)]
pub enum AgentFact {
    Count(Box<[u8]>),
    Background { number: u32, description: Option<Box<[u8]>> },
    BackgroundEnded { number: u32 },
}

/// The notice in the hub's terms.
#[derive(PartialEq, Eq, Debug)]
pub enum ReportedFact {
    Activity(host::AgentActivity),
    Background(jig_domain_link::BackgroundChange),
}

/// protocol -> domain
#[derive(PartialEq, Eq, Debug)]
#[cfg_attr(
    target_arch = "wasm32",
    expect(clippy::large_enum_variant, reason = "checkout terminals move their fixed-capacity diagnostics inline")
)]
pub enum Event {
    /// An answer from the trial hook reader, process runner or result encoder.
    Trial {
        owner: Token,
        event: crate::trial::Event,
    },
    /// An answer from the warm hook reader, process runner or result encoder.
    Warm {
        owner: Token,
        event: crate::warm::Event,
    },
    /// Terminal for `EncodeLand`.
    LandEncoded {
        owner: Token,
        result: Option<Box<[u8]>>,
    },
    /// Terminal for `EncodeFinish`.
    FinishEncoded {
        owner: Token,
        result: Option<Box<[u8]>>,
    },
    /// Application guide report encoded by the service for the hub.
    EncodedGuides {
        owner: Token,
        bytes: Box<[u8]>,
    },
    /// Encoded application ask, fenced by its cookie.
    RedsAsk {
        owner: Token,
        check: u64,
        bytes: Box<[u8]>,
    },
    /// A whole answer decoded below the root.
    RedsAnswer {
        owner: Token,
        check: u64,
        answer: Option<wire::Answer>,
    },
    AdmitAsk {
        client: Token,
        cookie: u64,
        bytes: Box<[u8]>,
    },
    AdmitAnswer {
        client: Token,
        cookie: u64,
        answer: Option<wire::Answer>,
    },
    /// Terminal of one source command, correlated by its request owner.
    SourceAnswered {
        owner: Token,
        answer: host::sources::Answer,
    },
    /// One endpoint list read settled below the worker root.
    UsageRead {
        read: u64,
        outcome: jig_domain_link::UsageOutcome,
    },
    ListRead {
        read: u64,
        outcome: jig_domain_link::ListOutcome,
    },
    /// From the engine: an assignment, jig's record, with temper's workspace
    /// items with their per-repository saved-work branches (jig's `protocol/channel/owners.md`,
    /// 1.2). The record's workspace, if it has one, names the workstream the
    /// checkout is keyed by; the root names the items to the hub itself.
    Assign {
        assignment: host::Assignment,
        items: Result<wire::Workspace, wire::ItemsRefusal>,
    },
    /// A job with the service's decoded workspace items and command spec
    /// (temper/docs/design/domain/worker/jobs.md).
    AssignJob {
        job: host::JobAssignment,
        items: Result<wire::Workspace, wire::Undecodable>,
        spec: Result<wire::JobSpec, wire::Undecodable>,
    },
    /// A terminal of the job capability's file or process operations.
    Job {
        owner: Token,
        event: tooling::Event,
    },
    /// A process that belongs to a job, including one in workspace preparation.
    JobOutput {
        owner: Token,
        event: ProcessOutput,
    },
    /// A preparatory hook has drained all its IO.
    PreMerge {
        hold: Token,
        answer: crate::checkout::PreMergeAnswer,
    },
    /// From the engine: any other record of jig's link. An assignment here
    /// has no workspace items.
    Link(host::LinkDown),
    /// A channel to the engine opened: the hub says its hello.
    Ready,
    /// The channel to the engine closed. Runs go on.
    Lost,
    /// The channel stayed down past the grace: every run is cancelled.
    GracePassed,
    /// The engine answered a turn busy, and its backoff passed: send it again.
    Resend {
        run: Token,
        attempt: Token,
        turn: u32,
    },
    /// The engine answered output busy, and its backoff passed.
    ResendOutput {
        run: Token,
        attempt: Token,
        output: u32,
    },
    /// The engine answered a part busy, and its backoff passed.
    ResendPart {
        run: Token,
        attempt: Token,
        part: u32,
    },
    /// Terminal for `CancelRelay`.
    RelayCancelled {
        run: Token,
        attempt: Token,
        call: Box<[u8]>,
    },
    /// A terminal of one of smith's process requests.
    Process(Box<agent::process::Event>),
    /// A piece of a run's live content from its agent's channel, named by
    /// the agent's token: progress for its watchdog, and the hub's to send
    /// up (jig's `domain/hosts/hub.md`, 5).
    Live {
        agent: Token,
        piece: host::Piece,
    },
    /// Terminal for `Decode`: smith's start, typed, or what did not decode.
    Decoded {
        agent: Token,
        start: Result<Box<agent::Start>, host::Undecoded>,
        /// Configured endpoint names in charter model-index order, resolved by the decoder.
        endpoints: Box<[Box<[u8]>]>,
    },
    /// Terminal for `DecodeModel`, returned to the calling agent.
    ModelDecoded {
        agent: Token,
        call: Token,
        reply: agent::ModelReply,
    },
    /// Terminal for `Encode`.
    Encoded {
        owner: Token,
        encoded: Encoded,
    },
    /// Terminal for `Fact`: the fact as jig's activity, if it decoded.
    Activity {
        owner: Token,
        activity: Option<ReportedFact>,
    },
    /// Terminal for `Io`.
    Done {
        owner: Token,
        done: git::Done,
    },
    /// From the shell: admit no more, optionally drain current turns, then stop.
    Shutdown {
        drain: bool,
    },
}

/// The checkout operations with operator lines (domain/worker/hosted-runs.md, 1.3).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Git {
    Fetch { want: git::Want, into: git::Into },
    Counts,
    CheckOut { commit: git::Commit },
}

/// domain -> protocol
#[derive(PartialEq, Eq, Debug)]
pub enum Request {
    /// Encode the joined guide metadata for one prepared run.
    EncodeGuides {
        owner: Token,
        guides: Box<[wire::Guide]>,
    },
    /// A link pause changed; the service writes its operator line.
    Paused {
        state: jig_domain_link::PauseState,
    },
    /// Each fetch, counts fetch and check out as the checkout asks it (domain/worker/hosted-runs.md, 1.3).
    Git {
        run: Token,
        attempt: Token,
        job: Option<(jig_domain_link::JobKind, Box<[u8]>)>,
        repository: Box<[u8]>,
        what: Git,
    },
    /// An assignment was refused at the entrance because the fence was unavailable.
    FenceRefused {
        run: Token,
        attempt: Token,
        why: Box<[u8]>,
    },
    /// An agent left its signal to this worker to decide (domain/worker/README.md, 2).
    AgentSignalled {
        run: Token,
        attempt: Token,
        signal: smith_host_domain::parent::Signal,
        from: Option<u32>,
    },
    /// The agent could not start within the user's locked-memory limit.
    AgentNoRoom {
        run: Token,
        attempt: Token,
    },
    /// The first agent fault of an attempt, before its answer (domain/worker/hosted-runs.md, 1.3).
    AgentStopped {
        run: Token,
        attempt: Token,
        failure: host::AgentFailure,
    },
    /// One failed preparation's operator note, on the first answer only (domain/worker/checkouts-prepare.md, 12.3).
    Unprepared {
        run: Token,
        attempt: Token,
        failure: host::Preparation,
        detail: Box<[u8]>,
    },
    /// A repository's copy from its base failed and the repository was cloned instead: the
    /// operator's note (domain/worker/checkouts-prepare.md, 1.1).
    CopyFailed {
        run: Token,
        attempt: Token,
        detail: Box<[u8]>,
    },
    /// A results file was absent or malformed; content-free diagnostic.
    ResultsIgnored {
        owner: Token,
        tag: u64,
        reason: Box<[u8]>,
    },
    /// Encode temper's application ask before asking the hub.
    RedsAsk {
        owner: Token,
        check: u64,
        ask: wire::Ask,
    },
    /// Decode the hub's answer before its asker uses it.
    RedsAnswer {
        owner: Token,
        check: u64,
        bytes: Box<[u8]>,
    },
    AdmitAsk {
        client: Token,
        cookie: u64,
        ask: wire::Ask,
    },
    AdmitAnswer {
        client: Token,
        cookie: u64,
        bytes: Box<[u8]>,
    },
    /// Read an endpoint without taking a run slot or workspace (jig's domain/hosts/README.md, 5.1).
    ReadUsage {
        read: u64,
        source: SourceName,
    },
    ReadList {
        read: u64,
        endpoint: u32,
        grant: jig_domain_link::Grant,
    },
    /// Cancel a list read and settle its child before the source queue is reused.
    CancelRead {
        read: u64,
    },
    /// Run one bounded program sign-in/sign-out command below the root (jig's domain/hosts/README.md, 5.1).
    Source {
        owner: Token,
        name: SourceName,
        operation: host::sources::Operation,
        deadline: Time,
    },
    /// The source-command component violated its contract; stop this worker.
    SourceFault,
    /// What the worker says first on every channel to the engine.
    Hello {
        hello: jig_domain_link::Hello,
        bases: Box<[crate::checkout::bases::Kept]>,
    },
    /// Anything else up the link, but an answer.
    Link(host::LinkUp),
    /// A run's one answer, jig's record, with temper's parts beside it: what
    /// the run left on the forge and saved, which the answer's work names,
    /// and, for a workspace that could not be prepared, which repository and
    /// why. A refusal's parts are empty.
    Answer {
        run: Token,
        attempt: Token,
        answer: host::RunAnswer,
        work: wire::Work,
        preparation: Option<wire::Preparation>,
    },
    /// An operation for the trial job’s hook or result.
    Trial {
        owner: Token,
        op: crate::trial::Request,
    },
    /// An operation for the warm job's hook or result.
    Warm {
        owner: Token,
        op: crate::warm::Request,
    },
    /// The base update ended; report its steps and outcome on the worker's log.
    WarmNote(Box<crate::warm::Note>),
    /// Encode the typed finish answer before giving jig its retained result.
    EncodeLand {
        owner: Token,
        answer: wire::LandAnswer,
    },
    EncodeFinish {
        owner: Token,
        answer: wire::FinishAnswer,
    },
    /// A job's answer with the workspace parts its work and permanent
    /// preparation failure name. Retained parts accompany every replay;
    /// a refusal has no parts and holds nothing.
    JobAnswer {
        run: Token,
        attempt: Token,
        answer: host::JobEnding,
        work: wire::Work,
        preparation: Option<wire::Preparation>,
        publication: Option<wire::Publication>,
    },
    /// Cancel the local delivery and wait of a relay. Its call still ends
    /// exactly once with `Relayed` or `RelayCancelled`; remote effects remain.
    CancelRelay {
        run: Token,
        attempt: Token,
        call: Box<[u8]>,
    },
    /// Nothing is left: the shell stops.
    Stop,
    /// The stop bound passed: abort every owned IO entity and exit.
    Abandon,
    /// One of smith's process requests.
    Process(Box<agent::process::Request>),
    /// Decode the hub's start into smith's, for the hosted run `run`.
    Decode {
        agent: Token,
        run: Token,
        start: Box<host::Start>,
    },
    /// Decode the model given to a call, or refuse it by its asked name.
    DecodeModel {
        agent: Token,
        call: Token,
        model: Box<[u8]>,
        bytes: Box<[u8]>,
    },
    /// Encode one of smith's payloads for the hub.
    Encode {
        owner: Token,
        value: Encodable,
    },
    /// Translate one of smith's channel facts into jig's activity.
    Fact {
        owner: Token,
        fact: AgentFact,
    },
    /// Ask io for the git or file operation `op`, giving up at `deadline`.
    Io {
        owner: Token,
        op: git::Op,
        deadline: Time,
    },
    /// Abandon the `Io` in flight for `owner`. Its terminal event still comes:
    /// `Done` with `Cancelled`, or whichever outcome won the race.
    CancelIo {
        owner: Token,
    },
    /// Find, run or stop a merge job's preparatory hook.
    PreMerge {
        job: PreMergeJob,
        op: crate::checkout::PreMerge,
    },
    /// The job's preparatory hook outcome and bounded stderr, for the worker log.
    PreMergeNote {
        run: Token,
        attempt: Token,
        prepare: bool,
        text: Box<[u8]>,
        stderr: Box<[u8]>,
    },
    /// A job capability operation: `Write`, `Spawn`, `Kill` or `Read` only.
    Job {
        owner: Token,
        op: tooling::Request,
    },
}

/// A job's process stream, independent of the job's result and diagnostic tail.
#[derive(PartialEq, Eq, Debug)]
pub enum ProcessOutput {
    Began { label: Box<[u8]>, wall: skein_lib::Wall },
    Read { pipe: jig_domain_link::OutputPipe, bytes: Box<[u8]>, at: Time },
    Ended { ending: jig_domain_link::OutputEnding, wall: skein_lib::Wall },
    EndUnobserved,
}

/// The job names and bounds for a hook in workspace preparation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PreMergeJob {
    pub hold: Token,
    pub owner: Token,
    pub run: Token,
    pub attempt: Token,
    pub ceiling: u32,
    pub prepare: bool,
    pub deadline: skein_lib::Duration,
    pub most: u32,
}

/// One of smith's payloads, handed out to be encoded.
#[derive(PartialEq, Eq, Debug)]
pub enum Encodable {
    Part(agent::channel::ToldPart),
    Turn(agent::Turn),
    CallName(agent::CallName),
    Result(agent::RunResult),
}

/// One of smith's payloads, encoded, or what could not be.
#[derive(PartialEq, Eq, Debug)]
pub enum Encoded {
    Part(jig_domain_link::Part),
    Turn(host::Turn),
    CallName(Box<[u8]>),
    Result(Box<[u8]>),
    Undecodable,
}
