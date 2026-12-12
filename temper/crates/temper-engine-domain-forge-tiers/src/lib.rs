//! Pure tier verdict policy (temper/docs/design/domain/after-landing-runs.md, sections 1–3, and temper/docs/design/domain/after-landing.md, section 5).
//!
//! This crate keeps no state and knows no forge call: the connector top owns
//! the records, reads reports and receipts, and saves and dispatches each part.
//! The policy is level-triggered: the same record and observations give the
//! same decision. The top commits a decision before dispatching its part and
//! passes each completion with that committed run.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

mod boundary;
#[cfg(test)]
mod fuzzy;
mod report;
#[cfg(test)]
mod tests;
mod verdict;

pub use boundary::{
    Blame, ChecksRevision, Commit, Failures, Finding, Flake, Format, Group, Judged, Key, Landing, Limits, ManyTests,
    Next, Outcome, Part, Receipt, Record, Run, Selection, Settings, Suspects, TestId, Unreadable, Verdict,
};
pub use report::{
    Enumeration, NamedFailures, NamedTest, TestObservation, enumerate, enumerate_for_proof, failed, many_tests,
    named_report, report, selection,
};
pub use verdict::{due, judged, repaired, start, step};
