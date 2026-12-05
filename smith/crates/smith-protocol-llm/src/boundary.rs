//! The LLM component's domain and io boundaries.
//! A service supplies the admitted charter's contract with each Complete;
//! the domain retains policy and sees only typed terminals.
//! Contract: protocol/llm.md, sections 2, 3, 6 and 7.

use alloc::boxed::Box;

use skein_lib::Token;
use smith_domain::{llm, run};

/// Live measures selected independently by the event sink and host channel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Deltas {
    pub text: bool,
    pub input: bool,
}

/// A request routed from the root domain by its owning service.
#[derive(Debug)]
#[expect(
    clippy::large_enum_variant,
    reason = "the service moves one complete domain request directly into the component"
)]
pub enum FromDomain {
    /// Start one completion under the admitted charter's result rules.
    Complete {
        owner: Token,
        grant: Option<smith_domain::GrantName>,
        prompt: llm::Prompt,
        deadlines: smith_domain::session::Deadlines,
        bounds: crate::Receiving,
        outcome: run::outcome::OutcomeSpec,
        deliver: Option<run::outcome::ChangeSpec>,
        /// Content selected by the event owner; absent when nothing asks for it.
        observation: Option<crate::Observation>,
        /// Hand over the selected text and tool-input measures.
        deltas: Deltas,
    },
    /// Cancel one outstanding completion.
    Cancel { owner: Token },
    /// End the owner's outstanding completion at the backend's next boundary,
    /// delivering what it holds as that completion. A backend that cannot end
    /// it early lets it complete normally. No terminal of its own is owed;
    /// an owner with no outstanding completion is ignored.
    Yield { owner: Token },
    /// The owner's child conversation ended (smith_domain::Lower::Close). A backend
    /// that keeps a process for it ends it; no terminal is owed.
    #[expect(clippy::doc_markdown, reason = "the Close doc lines are contract C1 verbatim")]
    Close { owner: Token },
}

/// One typed answer or text fact returned to the root domain.
#[derive(Debug)]
pub enum ToDomain {
    /// One program allowance observation, independent of completion and failure.
    Usage { owner: Token, window: smith_domain::UsageWindow },
    /// The program reports a built-in call's result after its completion (protocol/programs-claude-code.md, 1.5).
    BuiltinResult {
        owner: Token,
        id: Box<[u8]>,
        text: Box<[u8]>,
        error: bool,
        background: Option<smith_domain::ProgramBackground>,
    },
    /// The program reports that a background command ended.
    ProgramBackgroundEnded { owner: Token, task_id: Box<[u8]> },
    /// The completion and its decoded calls.
    Completed { owner: Token, completion: llm::Completion },
    /// One failure with the skein client's evidence.
    Failed { owner: Token, failure: llm::Failure, evidence: llm::Evidence, detail: Box<[u8]>, report: llm::Report },
    /// The accepted call was cancelled.
    Cancelled { owner: Token },
    /// Text arrived in flight; only its byte count crosses the boundary.
    Text { owner: Token, bytes: u32 },
    /// The program observed this whole file version for the addressed session (domain/tools.md, 10).
    ReadVersion { owner: Token, place: smith_domain::tools::Place, version: smith_domain::tools::Version },
}

/// Io work addressed with the connection component's token.
pub type Below = skein_io::Request;

/// Io's answer routed with the connection component's token.
pub type BelowEvent = skein_io::Event;
