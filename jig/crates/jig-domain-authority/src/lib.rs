//! What a task may do, as an owned value with a preorder, its carved funding,
//! and the rules each action passes (domain/authority.md, sections 3–6, and domain/authority-budgets.md, section 1, and domain/authority-checks.md, section 1, and domain/authority.md, sections 9–10;
//! programming-model.md, 4.5).
//!
//! Pure policy over values supplied by the engine's root: resource coverage,
//! authority order and accounting over snapshots. [`Domain`] holds only the
//! deployment's rules, project policies and their admission limits. It keeps
//! no task, funding numbers, connector or clock. The tasks child keeps the
//! numbers; accounting answers say what they become. Connector kind orders
//! are supplied as validated [`Implies`] data. Checks refuse oversized inputs
//! at admission and append every independent reason to uncapped queues.
//! [`needs`] constructs an owned value; policy events update the bounded table
//! and emit one lifecycle fact.

//!
//! Entry contracts: `check_*` borrow admitted snapshots, return one answer
//! and append findings to uncapped queues; the root supplies connector verdicts
//! and commits allowed numbers with actions exactly once (domain/authority-budgets.md, section 1, and domain/authority-checks.md, section 1, and domain/authority.md, section 9
//! ). `at_most`, coverage and accounting functions are pure value queries,
//! not child event protocols. Callers bound owned inputs before these queries;
//! `needs` copies bounded data and its output is counted by the caller.
//! `step` alone updates the policy table and emits one terminal `PolicyFact`
//! per event into an uncapped queue (domain/authority.md, section 6).
//! `stored_finding_limit` bounds each retained denial value; callers bound question payloads
//! (domain/authority.md, section 11).
//! This child never authenticates people, discovers task standing or funding
//! links, executes effects, or recognizes duplicate settlements.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![expect(clippy::manual_map, reason = "step code matches optional fields without closures")]

extern crate alloc;

mod allowed;
mod boundary;
mod ceilings;
mod check;
mod domain;
mod holders;
mod limits;
mod numbers;
mod offered;
mod order;
mod rules;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_fixtures;
#[cfg(test)]
mod tests_numbers;
#[cfg(test)]
mod tests_party;
#[cfg(test)]
mod tests_policy;
mod value;

/// No project or policy (jig/docs/design/domain/authority.md, 6.1).
pub const NO_PROJECT: u32 = 0;

pub use allowed::as_allowed;
pub use boundary::{
    AccountBinding, AccountCheck, Action, Answer, BatchAsk, Call, CallAsk, Checked, Delegate, Effect, EffectAccess,
    EffectAsk, EffectResource, Finding, Given, Holder, NoteScope, PersonAsk, PersonRequest, RunAnswer, RunAsk, Source,
    Verdict, Write, Writer,
};
pub use ceilings::{Ceiling, CeilingDimension, CeilingHolder, policy_ceiling};
pub use check::{
    ExecutorFinding, JobAsk, check_batch, check_call, check_effect, check_job, check_live_run, check_named_batch,
    check_projection, check_request, check_request_with_standing, check_run, covers, needed_judges, needs,
};
pub use domain::{
    Domain, Event, PolicyFact, PolicyRefusal, policy_refusal, policy_refusal_with_budgets, step, valid_rules,
};
pub use limits::{Limits, name_within, rules_bound, stored_finding_limit};
pub use numbers::{Numbers, carve, charge, left, run_spend, settle};
pub use offered::offered;
pub use order::{
    Implication, Implies, at_most, grant_at_most, grant_covers, pattern_at_most, pattern_covers, resolve_task_grants,
};
pub use order::{Lack, Lacks, fits};
pub use rules::{Guard, Judge, Policy, ProposalKind, Proposals, RequestKind, Requests, Requirement, Role, Rules};
pub use value::{
    Authority, Budget, Delegation, Executor, Grant, Last, Models, Name, Pattern, ResourceScope, Scopes, Tools,
    deadline_after,
};
