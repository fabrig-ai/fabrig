//! Landed QA's ledger and commands (temper/docs/design/testing/qa/ledger.md).
mod brief;
pub mod build;
mod case;
mod catalogue;
mod cli;
mod config;
mod document;
pub mod events;
pub mod faces;
mod findings;
mod gap_document;
mod gaps;
pub mod hold;
mod home;
pub mod installation;
mod kind;
mod ledger;
mod manifest;
mod pass_brief;
mod pass_document;
mod pass_end;
mod pass_files;
mod passes;
pub mod place;
mod private;
mod recording;
mod report;
mod requests;
pub mod runner;
#[doc(hidden)]
#[expect(clippy::must_use_candidate, reason = "shared test fixtures retain their helpers' signatures")]
pub mod testing;
mod text;
mod tune;
pub mod watch;

pub use brief::stat_text;
pub use case::{CaseInput, Step};
pub use catalogue::{SETUPS, TURN_LANDING_SETTINGS, setup};
pub use cli::{AREA, Admission, CommandFaces, HOME, SESSION, TABLE, admit, answer, main};
pub use config::{Agent, Bounds, Configuration, Git, RequestConfiguration};
pub use findings::{Check, Finding, FindingAnswer, FindingInput, FindingState, Note};
pub use gaps::{Gap, GapClosed, GapState};
pub use home::Home;
pub use kind::Kind;
pub use ledger::{
    Answer, Ask, Build, BuildState, Case, CaseAnswer, Exit, Landing, Ledger, Line, Pages, PlaceWait, Session,
};
pub use passes::{
    Before, CaseBefore, CaseState, Outcome, OutcomeResult, Pass, PassStart, PassState, Request, SessionKind,
};

/// A command or ledger refusal. Its display is the words of ledger.md, 5,
/// or the named configuration, document or IO failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal(pub String);

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Refusal {}

pub(crate) fn refused(words: impl Into<String>) -> Refusal {
    Refusal(words.into())
}
