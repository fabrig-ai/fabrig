//! The translations between the host's vocabulary and its siblings' (4.5):
//! siblings share no types, so the host's workspaces meet the checkout's
//! specs and outcomes here, and its agents smith's parent face, through small
//! total functions, each an exhaustive match, so that a variant added on
//! either side breaks the build in one place. No payload codec: smith's
//! payloads are the protocol layer's (jig's `domain/hosts/hub.md`, 8).

use alloc::boxed::Box;

use crate::wire;
use jig_domain_host as host;
use jig_domain_link::{RunBound, RunStop};
use skein_lib::bytes::copy_of;
use skein_lib::{List, Token};
use smith_host_domain as agent;
use temper_worker_domain_checkout::{self as checkout, git};

/// The title of the commit that saves a run's unfinished work.
pub(crate) const SAVED: &[u8] = checkout::SAVED;

/// The checkout's spec for a run's workspace: keyed by the workstream, the
/// holding task's number in eight big-endian bytes; the same repositories, in
/// the same order, each reached as its identity. A run's repositories may be
/// copied from their bases; a job's spec says so by its kind
/// ([`crate::jobs::checkout_spec`]).
#[expect(clippy::manual_map, reason = "step code translates the optional item without Option::map")]
pub(crate) fn spec(workstream: u64, task: u64, run: u64, workspace: wire::Workspace) -> checkout::Spec {
    let wire::Workspace { rerun, repositories, documents, files, .. } = workspace;
    let count = u32::try_from(repositories.len()).expect("the root checked the repositories against its limits");
    let mut specs = List::with_capacity(count);
    for repository in repositories {
        specs.push(self::repository(repository)).expect("room for every repository");
    }
    let documents = if let Some(item) = documents {
        Some(Box::new(checkout::documents::Item {
            task,
            run,
            name: item.name,
            remote: item.remote,
            git: item.git,
            identity: item.identity,
            account: item.account,
            reference: item.reference,
            destination: item.destination,
            start: if let Some(start) = item.start { Some(git::Commit::new(start)) } else { None },
            writable: item.writable,
        }))
    } else {
        None
    };
    let files = if let Some(item) = files { Some(Box::new(item)) } else { None };
    checkout::Spec {
        rerun,
        key: Box::new(workstream.to_be_bytes()),
        repositories: specs.into_boxed(),
        documents,
        files,
        bases: true,
    }
}

/// The workstream a checkout's key names: the inverse of [`spec`]'s, for the
/// keys the root made.
pub(crate) fn workstream(key: &[u8]) -> u64 {
    u64::from_be_bytes(key.try_into().expect("the root keys every checkout by eight bytes"))
}

fn repository(repository: wire::Repository) -> checkout::Repository {
    let wire::Repository {
        tag: _,
        name,
        qualified: _,
        remote,
        git,
        start,
        access,
        identity,
        account,
        save,
        admit,
        copy,
    } = repository;
    let (push, expected, landing, delivered, pin, offer, prefixes): (_, _, _, _, _, _, Box<[Box<[u8]>]>) = match access
    {
        wire::Access::ReadOnly | wire::Access::CreateOnly { .. } => (None, None, None, None, None, None, Box::new([])),
        wire::Access::Prefixes { branches } => (None, None, None, None, None, None, branches),
        wire::Access::Writable { push, expected, landing, delivered, pin, offer } => {
            let expected = match expected {
                Some(raw) => Some(git::Commit::new(raw)),
                None => None,
            };
            let delivered = match delivered {
                Some(raw) => Some(git::Commit::new(raw)),
                None => None,
            };
            let pin = match pin {
                Some(raw) => Some(git::Commit::new(raw)),
                None => None,
            };
            let offer = match offer {
                Some(wire::Target { branch, expected }) => {
                    let expected = match expected {
                        Some(raw) => Some(git::Commit::new(raw)),
                        None => None,
                    };
                    Some(checkout::OfferTarget { branch, expected })
                }
                None => None,
            };
            (Some(push), expected, landing, delivered, pin, offer, Box::new([]))
        }
    };
    checkout::Repository {
        admit,
        copy,
        offer,
        save,
        name,
        remote,
        git,
        start: self::start(start),
        identity,
        account,
        push,
        prefixes,
        expected,
        delivered,
        pin,
        landing,
    }
}

fn start(start: wire::Start) -> checkout::Start {
    match start {
        wire::Start::Replay { branch, from, onto } => {
            checkout::Start::Replay { branch, from: git::Commit::new(from), onto: git::Commit::new(onto) }
        }
        wire::Start::Base { branch } => checkout::Start::Base { branch },
        wire::Start::Branch { branch } => checkout::Start::Branch { branch },
        wire::Start::Commit { commit } => checkout::Start::Commit { commit: git::Commit::new(commit) },
        wire::Start::Saved { branch } => checkout::Start::Saved { branch },
        wire::Start::Merged { branch, heads } => {
            let mut commits = List::with_capacity(u32::try_from(heads.len()).expect("admitted head count"));
            for head in heads {
                commits.push(git::Commit::new(head)).expect("counted heads");
            }
            checkout::Start::Merged { branch, heads: commits.into_boxed() }
        }
        wire::Start::Merge { branch, base } => checkout::Start::Merge { branch, base: git::Commit::new(base) },
    }
}

/// Why a prepare failed, as the host tells the engine: a retry may work, or
/// what the forge lacks or refused, for which repository.
pub(crate) fn failure(failure: checkout::Failure, tags: &[u64], documents: Option<u64>) -> wire::Preparation {
    match failure {
        checkout::Failure::Conflicted { repository, head } => {
            let place = usize::try_from(repository).expect("a u32 fits usize");
            let tag = tags.get(place).copied().or(documents).expect("every failed item has a tag");
            wire::Preparation::Conflicted { tag, head: head.raw() }
        }
        checkout::Failure::Transient => wire::Preparation::Transient,
        checkout::Failure::Missing { repository, missing } => {
            let place = skein_lib::usize_of(repository);
            let tag = tags.get(place).copied().or(documents).expect("every failed item has a tag");
            wire::Preparation::Missing { tag, missing: self::missing(missing) }
        }
        checkout::Failure::Refused { repository } => {
            let place = skein_lib::usize_of(repository);
            let tag = tags.get(place).copied().or(documents).expect("every failed item has a tag");
            wire::Preparation::Refused { tag }
        }
    }
}

const fn missing(missing: git::Missing) -> wire::Missing {
    match missing {
        git::Missing::Repository => wire::Missing::Repository,
        git::Missing::Branch => wire::Missing::Branch,
        git::Missing::Commit => wire::Missing::Commit,
    }
}

/// Why a prepare was refused at the checkout's entrance, as the host tells the
/// engine: a workstream whose workspace another run holds, or a disk with
/// every workspace held, may have room later. The host admits no workspace
/// the checkout cannot take, as `valid` checks their limits agree.
pub(crate) fn checkout_refusal(refusal: checkout::Refusal) -> wire::Preparation {
    match refusal {
        checkout::Refusal::Busy | checkout::Refusal::Full => wire::Preparation::Transient,
        checkout::Refusal::Invalid => unreachable!("the host admits only workspaces the checkout takes"),
    }
}

pub(crate) const fn preparation(failure: wire::Preparation, resource: Token) -> host::Preparation {
    match failure {
        wire::Preparation::Transient => host::Preparation::Transient,
        wire::Preparation::Missing { .. }
        | wire::Preparation::Refused { .. }
        | wire::Preparation::Conflicted { .. } => host::Preparation::Permanent { resource: Some(resource) },
    }
}

/// The commit message of a save.
pub(crate) fn saved() -> checkout::Message {
    checkout::Message { title: copy_of(SAVED), body: Box::new([]) }
}

/// What became of each of the workspace's `repositories` in a push or a save,
/// as the host hears it. One refused at the checkout's entrance pushed
/// nothing, so failed everywhere; a repository the push did not reach, as it
/// was aborted, failed.
pub(crate) fn landings(outcome: checkout::Outcome, repositories: u32) -> Box<[wire::Landing]> {
    let mut landings = List::with_capacity(repositories);
    match outcome {
        checkout::Outcome::Pushed { landings: pushed, .. } => {
            for landed in pushed {
                landings.push(landing(landed)).expect("one landing for each repository");
            }
        }
        checkout::Outcome::Refused { refusal: _ } => {
            for _ in 0..repositories {
                landings.push(wire::Landing::Failed).expect("one landing for each repository");
            }
        }
    }
    landings.into_boxed()
}

pub(crate) fn saved_documents(result: checkout::documents::Saved) -> wire::Landing {
    match result {
        checkout::documents::Saved::Invalid(invalid) => wire::Landing::Explained {
            failure: wire::PushFailure {
                repository: None,
                reason: wire::PushReason::Refused,
                diagnostic: wire::PushDiagnostic::new(&invalid.words(), 0),
            },
        },
        checkout::documents::Saved::Landing(landed) => landing(*landed),
        checkout::documents::Saved::Untold { .. } => wire::Landing::Failed,
    }
}

pub(crate) fn landing(landing: checkout::Landing) -> wire::Landing {
    match landing {
        checkout::Landing::CaughtUpConflict { files }
        | checkout::Landing::Conflicted { files }
        | checkout::Landing::DesignConflict { files } => wire::Landing::Conflicted { files },
        checkout::Landing::Explained { fault, diagnostic } => wire::Landing::Explained {
            failure: wire::PushFailure {
                repository: None,
                reason: push_reason(fault),
                diagnostic: wire::PushDiagnostic::new(diagnostic.output(), diagnostic.cut()),
            },
        },
        checkout::Landing::CaughtUpSaved { commit, .. }
        | checkout::Landing::Landed { commit }
        | checkout::Landing::Offered { commit, .. }
        | checkout::Landing::Prefixes { commit, .. }
        | checkout::Landing::DesignMerged { commit, .. } => wire::Landing::Landed { commit: commit.raw() },
        checkout::Landing::Unadmitted { words } => wire::Landing::Explained {
            failure: wire::PushFailure {
                repository: None,
                reason: wire::PushReason::Refused,
                diagnostic: wire::PushDiagnostic::new(&words, 0),
            },
        },
        checkout::Landing::Moved => wire::Landing::Moved,
        checkout::Landing::Unchanged | checkout::Landing::OfferStanding { .. } => wire::Landing::Unchanged,
        checkout::Landing::CaughtUp { .. }
        | checkout::Landing::DesignCode { .. }
        | checkout::Landing::DesignMoving
        | checkout::Landing::DesignUnchecked
        | checkout::Landing::Refused => wire::Landing::Refused,
        checkout::Landing::Failed | checkout::Landing::Aborted => wire::Landing::Failed,
    }
}

pub(crate) const fn delivery_outcome(result: &agent::Delivery) -> host::DeliveryOutcome {
    match result {
        agent::Delivery::Delivered(_) => host::DeliveryOutcome::Delivered,
        agent::Delivery::Nothing(_) => host::DeliveryOutcome::Nothing,
        agent::Delivery::Stale => host::DeliveryOutcome::Stale,
        agent::Delivery::Refused(_) => host::DeliveryOutcome::Refused,
        agent::Delivery::Failed(_) => host::DeliveryOutcome::Failed,
    }
}

pub(crate) const fn fault(fault: agent::Fault) -> host::AgentFailure {
    match fault {
        agent::Fault::Exited => host::AgentFailure::Exited,
        agent::Fault::Rules | agent::Fault::TooLarge => host::AgentFailure::Rules,
        agent::Fault::NoProgress => host::AgentFailure::NoProgress,
        agent::Fault::WallTime => host::AgentFailure::WallTime,
    }
}

/// Why smith refused a message, as the hub keeps it: one to one.
pub(crate) const fn refusal(refusal: agent::MessageRefusal) -> host::MessageRefusal {
    match refusal {
        agent::MessageRefusal::TooLarge => host::MessageRefusal::TooLarge,
        agent::MessageRefusal::Full => host::MessageRefusal::Full,
        agent::MessageRefusal::Ending => host::MessageRefusal::Ending,
        agent::MessageRefusal::NameInUse => host::MessageRefusal::NameInUse,
    }
}

/// A long operation smith reports, as jig's activity names it.
pub(crate) const fn operation(operation: agent::Operation) -> jig_domain_link::Operation {
    match operation {
        agent::Operation::Checks => jig_domain_link::Operation::Checks,
        // jig domain/hosts/hub.md, 5; smith domain/session.md, 4: the completion is busy while its grant waits.
        agent::Operation::Completion | agent::Operation::Grant => jig_domain_link::Operation::Completion,
        agent::Operation::Command => jig_domain_link::Operation::Command,
    }
}

/// Why a run failed, as it reports it. A configured bound on the model call
/// is `Exceeded`, which jig holds at once; a limited or refused account stays
/// a failure of its own, for the engine to retry the run once the account has
/// room (`domain/worker/hosted-runs.md`, 1.3; jig's `domain/hosts/hub.md`, 3).
pub(crate) const fn run_failure(failure: &agent::RunFailure) -> host::RunFailure {
    match failure {
        agent::RunFailure::Model(agent::ModelFault::Limited { account, reset }) => {
            host::RunFailure::Limited { account: *account, reset: *reset }
        }
        agent::RunFailure::Model(agent::ModelFault::Refused { account, code: _ }) => {
            host::RunFailure::Refused { account: *account }
        }
        agent::RunFailure::Model(agent::ModelFault::Completion {
            failure: agent::CompletionFailure::Limit { which, bound: value },
            ..
        }) => match exceeded(which) {
            Some(bound) => host::RunFailure::Exceeded(host::Exceeded { bound, value: *value }),
            None => host::RunFailure::Model,
        },
        agent::RunFailure::Model(agent::ModelFault::Untooled { .. }) => host::RunFailure::Untooled,
        agent::RunFailure::Transcript(_) => host::RunFailure::Transcript,
        agent::RunFailure::Model(
            agent::ModelFault::Completion { .. }
            | agent::ModelFault::Provider
            | agent::ModelFault::Unauthorized { .. }
            | agent::ModelFault::Program { .. }
            | agent::ModelFault::Declined
            | agent::ModelFault::Truncated
            | agent::ModelFault::Malformed,
        ) => host::RunFailure::Model,
        agent::RunFailure::Budget { .. } => host::RunFailure::Budget,
        agent::RunFailure::Policy(_) => host::RunFailure::Policy,
        agent::RunFailure::Cancelled => host::RunFailure::Cancelled,
        agent::RunFailure::Stale => host::RunFailure::Stale,
    }
}

/// Structured call classes, without provider prose (domain/worker/hosted-runs.md, 1.3).
pub(crate) const fn model_failure_kind(failure: &agent::CompletionFailure) -> host::ModelFailureKind {
    match failure {
        agent::CompletionFailure::Unavailable => host::ModelFailureKind::Unavailable,
        agent::CompletionFailure::Overloaded => host::ModelFailureKind::Overloaded,
        agent::CompletionFailure::RateLimited { .. } => host::ModelFailureKind::RateLimited,
        agent::CompletionFailure::Exhausted { .. } => host::ModelFailureKind::Exhausted,
        agent::CompletionFailure::TimedOut { .. } => host::ModelFailureKind::TimedOut,
        agent::CompletionFailure::ContextTooLong => host::ModelFailureKind::ContextTooLong,
        agent::CompletionFailure::Invalid => host::ModelFailureKind::Invalid,
        agent::CompletionFailure::Refused => host::ModelFailureKind::Refused,
        agent::CompletionFailure::Unsupported => host::ModelFailureKind::Unsupported,
        agent::CompletionFailure::Unauthorized => host::ModelFailureKind::Unauthorized,
        agent::CompletionFailure::Protocol => host::ModelFailureKind::Protocol,
        agent::CompletionFailure::Cancelled => host::ModelFailureKind::Cancelled,
        agent::CompletionFailure::Limit { .. } | agent::CompletionFailure::ApplicationLimit => {
            host::ModelFailureKind::Limit
        }
    }
}

/// The configured call bounds that jig holds instead of retrying (domain/worker/hosted-runs.md, 1.3).
const fn exceeded(which: &agent::Limit) -> Option<host::Bound> {
    match which {
        agent::Limit::Path(cap) => match cap {
            agent::Cap::Reasoning => Some(host::Bound::Reasoning),
            agent::Cap::Metadata => Some(host::Bound::Metadata),
            agent::Cap::OutputItems => Some(host::Bound::Items),
            agent::Cap::Answer => Some(host::Bound::Answer),
            agent::Cap::Tools => Some(host::Bound::Tools),
            agent::Cap::HistoryItems => Some(host::Bound::HistoryItems),
            agent::Cap::Output => Some(host::Bound::Output),
            agent::Cap::Request
            | agent::Cap::RequestHead
            | agent::Cap::ResponseHead
            | agent::Cap::ResponseFields
            | agent::Cap::Skip
            | agent::Cap::Field
            | agent::Cap::Retained
            | agent::Cap::Tokens
            | agent::Cap::Depth
            | agent::Cap::Strings
            | agent::Cap::Number
            | agent::Cap::ErrorBody
            | agent::Cap::AccessToken => None,
        },
        agent::Limit::History => Some(host::Bound::History),
        agent::Limit::Window => Some(host::Bound::Window),
        agent::Limit::Pool { .. } | agent::Limit::Call | agent::Limit::Message => None,
    }
}

/// Starts that need a typed hub terminal rather than `Gone`
/// (temper/docs/design/domain/worker/agent-processes.md, 1).
pub(crate) fn unstarted(owner: Token, end: agent::End) -> Option<host::FromAgent> {
    match end {
        agent::End::Busy => Some(host::FromAgent::StartBusy { owner }),
        agent::End::NoRoom => Some(host::FromAgent::StartTransient {
            owner,
            why: Box::from(b"the agent could not start: the user's locked-memory limit, ulimit -l, is full; raise memlock in /etc/security/limits.conf".as_slice()),
        }),
        agent::End::Invalid(invalid) => {
            let (cause, why): (host::StartCause, &[u8]) = match invalid {
                agent::Invalid::Messages => (host::StartCause::Other, b"messages"),
                agent::Invalid::Activation => (host::StartCause::Other, b"activation"),
                agent::Invalid::Charter => (host::StartCause::Other, b"charter"),
                agent::Invalid::Transcript => (host::StartCause::Transcript, b"transcript"),
                agent::Invalid::Answered => (host::StartCause::Other, b"answered calls"),
                agent::Invalid::Directories => (host::StartCause::Other, b"directories"),
                agent::Invalid::Grants => (host::StartCause::Other, b"grants"),
                agent::Invalid::Limits => (host::StartCause::Other, b"limits"),
            };
            Some(host::FromAgent::StartRefused { owner, cause, why: Box::from(why) })
        }
        agent::End::Unspawned | agent::End::Exited { .. } | agent::End::Settled => None,
    }
}

pub(crate) const fn push_reason(fault: git::Fault) -> wire::PushReason {
    match fault {
        git::Fault::Missing { missing: git::Missing::Repository } => wire::PushReason::MissingRepository,
        git::Fault::Missing { missing: git::Missing::Branch } => wire::PushReason::MissingBranch,
        git::Fault::Missing { missing: git::Missing::Commit } => wire::PushReason::MissingCommit,
        git::Fault::Refused => wire::PushReason::Refused,
        git::Fault::Workflows => wire::PushReason::Workflows,
        git::Fault::Unreachable => wire::PushReason::Unreachable,
        git::Fault::Broken => wire::PushReason::Broken,
        git::Fault::TimedOut => wire::PushReason::TimedOut,
        git::Fault::Cancelled => wire::PushReason::Cancelled,
    }
}

pub(crate) fn grant(value: jig_domain_link::Grant) -> Option<agent::Grant> {
    let form = match value.form {
        jig_domain_link::Form::Credential(jig_domain_link::Scheme::Bearer) => {
            agent::Form::Credential(agent::Scheme::Bearer)
        }
        jig_domain_link::Form::Credential(jig_domain_link::Scheme::Key) => agent::Form::Credential(agent::Scheme::Key),
        jig_domain_link::Form::Program(name) => {
            agent::Form::Program(agent::SourceName::new(name.as_bytes()).expect("same source name grammar"))
        }
        jig_domain_link::Form::Application => return None,
    };
    Some(agent::Grant { account: value.account, generation: value.generation, valid: value.valid, form })
}

/// Preserve agent start policy separately from its diagnostic bytes.
#[must_use]
pub const fn start_cause(why: &agent::RunInvalid) -> host::StartCause {
    match why {
        agent::RunInvalid::Grants => host::StartCause::Grants,
        agent::RunInvalid::HostPart { .. }
        | agent::RunInvalid::Room { .. }
        | agent::RunInvalid::Messages
        | agent::RunInvalid::CharterVersion
        | agent::RunInvalid::MalformedCharter
        | agent::RunInvalid::Activation
        | agent::RunInvalid::Window
        | agent::RunInvalid::Conventions
        | agent::RunInvalid::TooLarge
        | agent::RunInvalid::Workspace
        | agent::RunInvalid::Outcome
        | agent::RunInvalid::Budget(_)
        | agent::RunInvalid::Price(_)
        | agent::RunInvalid::Llm
        | agent::RunInvalid::ProgramSpeed { .. }
        | agent::RunInvalid::Effort
        | agent::RunInvalid::Conversation
        | agent::RunInvalid::Endpoint
        | agent::RunInvalid::Ripgrep => host::StartCause::Other,
    }
}

/// Keep model evidence in the operator terminal, outside the encoded LLM result.
pub(crate) fn failure_detail(result: &agent::RunResult, detail: &[u8], bound: u32) -> Box<[u8]> {
    let mut text = List::with_capacity(bound);
    match result {
        agent::RunResult::Failed {
            failure: agent::RunFailure::Model(agent::ModelFault::Program { name, exit, detail: program }),
        } => {
            program_detail(&mut text, name, *exit, program, detail);
        }
        agent::RunResult::Failed {
            failure: agent::RunFailure::Model(agent::ModelFault::Untooled { name, detail: program }),
        } => {
            program_detail(&mut text, name, None, program, detail);
        }
        agent::RunResult::Failed { .. }
        | agent::RunResult::Accepted { .. }
        | agent::RunResult::Parked
        | agent::RunResult::Refused { .. } => diagnostic_tail(&mut text, detail),
    }
    text.into_boxed()
}

fn program_detail(text: &mut List<u8>, name: &[u8], exit: Option<u32>, program: &[u8], detail: &[u8]) {
    diagnostic_part(text, b"program ");
    diagnostic_part(text, name);
    if let Some(exit) = exit {
        diagnostic_part(text, b" exit ");
        diagnostic_part(text, skein_lib::Decimal::of(u64::from(exit)).as_bytes());
    }
    diagnostic_part(text, b": ");
    diagnostic_tail(text, program);
    if !detail.is_empty() {
        diagnostic_part(text, b"\n");
        diagnostic_tail(text, detail);
    }
}

fn diagnostic_tail(text: &mut List<u8>, bytes: &[u8]) {
    let from = bytes.len().saturating_sub(skein_lib::usize_of(text.room()));
    diagnostic_part(text, bytes.get(from..).expect("bounded suffix"));
}

fn diagnostic_part(text: &mut List<u8>, bytes: &[u8]) {
    for byte in bytes {
        if text.room() == 0 {
            break;
        }
        let byte = if byte.is_ascii_control() && *byte != b'\n' && *byte != b'\t' { b'?' } else { *byte };
        text.push(byte).expect("diagnostic room");
    }
}

/// The result and the reason it stopped are separate facts (jig's domain/tasks/lifecycle.md, 12.1).
pub(crate) fn stopped(answer: &mut agent::Answer) -> RunStop {
    let bound = match &answer.result {
        agent::RunResult::Parked => match answer.parked_budget {
            Some(parked) => run_bound(parked.exhausted, parked.bound),
            None => None,
        },
        agent::RunResult::Failed { failure } => match failure {
            agent::RunFailure::Budget { exhausted, bound, .. } => run_bound(*exhausted, *bound),
            agent::RunFailure::Transcript(_)
            | agent::RunFailure::Model(_)
            | agent::RunFailure::Policy(_)
            | agent::RunFailure::Cancelled
            | agent::RunFailure::Stale => None,
        },
        agent::RunResult::Refused { .. } => return RunStop::empty(),
        agent::RunResult::Accepted { .. } => None,
    };
    // Smith's channel already applies these bounds. Keep a typed answer even if a caller did not.
    let cut = core::mem::replace(&mut answer.cut_short, Box::new([]));
    let count = cut.len().min(skein_lib::usize_of(RunStop::COMMANDS));
    let mut kept = List::with_capacity(u32::try_from(count).expect("bounded description count"));
    for (index, description) in cut.into_iter().enumerate() {
        if index >= count {
            break;
        }
        if description.len() <= skein_lib::usize_of(RunStop::DESCRIPTION_BYTES)
            && skein_lib::bytes::is_utf8(&description)
        {
            kept.push(description).expect("at most the first bounded descriptions");
        }
    }
    RunStop::new(bound, kept.into_boxed()).expect("bounded UTF-8 descriptions")
}

fn run_bound(exhausted: agent::Exhausted, bound: Option<u64>) -> Option<RunBound> {
    let bound = bound?;
    Some(match exhausted {
        agent::Exhausted::Turns => RunBound::Turns(u32::try_from(bound).ok()?),
        agent::Exhausted::Time => RunBound::Time(skein_lib::Duration::from_nanos(bound.checked_mul(1_000_000)?)),
        agent::Exhausted::Spend => RunBound::Spend(bound),
        agent::Exhausted::Tokens(_) | agent::Exhausted::Overflow(_) => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smith_times_become_durations_and_other_exhaustion_has_no_bound() {
        use agent::{Exhausted, Overflow, ReceivingLimit};
        use skein_lib::Duration;

        const MILLIS: u64 = 3_600_000; // One hour on Smith's channel.
        for (exhausted, bound, expected) in [
            (Exhausted::Time, Some(MILLIS), Some(RunBound::Time(Duration::from_secs(3_600)))),
            (Exhausted::Time, None, None),
            (Exhausted::Tokens(ReceivingLimit::Output), Some(MILLIS), None),
            (Exhausted::Overflow(Overflow::Spend), Some(MILLIS), None),
        ] {
            assert_eq!(run_bound(exhausted, bound), expected);
        }
    }

    #[test]
    fn worker_trims_the_report_then_drops_overlong_descriptions() {
        const COMMANDS: u32 = 16; // Worker answer schema.
        const DESCRIPTION: usize = 256;
        let at_bound = Box::<[u8]>::from([b'a'; DESCRIPTION]);
        let mut cut = List::with_capacity(COMMANDS + 1);
        let mut expected = List::with_capacity(COMMANDS - 1);
        cut.push(at_bound.clone()).unwrap();
        expected.push(at_bound).unwrap();
        for _ in 2..COMMANDS {
            cut.push(Box::new([])).unwrap();
            expected.push(Box::new([])).unwrap();
        }
        cut.push(Box::new([b'b'; DESCRIPTION + 1])).unwrap();
        cut.push(Box::from(b"Past the first sixteen".as_slice())).unwrap();
        let mut answer = agent::Answer {
            read: None,
            turns: 0,
            spent: 0,
            result: agent::RunResult::Parked,
            cut_short: cut.into_boxed(),
            parked_budget: None,
        };
        assert_eq!(stopped(&mut answer).into_parts(), (None, expected.into_boxed()));
    }

    #[test]
    fn an_untooled_program_keeps_its_operator_detail() {
        let result = agent::RunResult::Failed {
            failure: agent::RunFailure::Model(agent::ModelFault::Untooled {
                name: b"claude_code".as_slice().into(),
                detail: b"smith: the program started without smith's tools".as_slice().into(),
            }),
        };
        assert_eq!(
            failure_detail(&result, b"cleanup", 128).as_ref(),
            b"program claude_code: smith: the program started without smith's tools\ncleanup",
        );
    }

    #[test]
    fn a_named_pin_reaches_checkout_without_changing_the_other_heads() {
        for pin in [None, Some([8; 32])] {
            let mut item =
                crate::tests::fixtures::items(&[b"app"]).repositories.into_iter().next().expect("repository");
            item.access = wire::Access::Writable {
                offer: None,
                push: b"change/7".as_slice().into(),
                expected: Some([1; 32]),
                landing: None,
                delivered: Some([7; 32]),
                pin,
            };
            let translated = repository(item);
            let expected_pin = match pin {
                Some(raw) => Some(git::Commit::new(raw)),
                None => None,
            };
            assert_eq!(translated.pin, expected_pin);
            assert_eq!(translated.expected, Some(git::Commit::new([1; 32])));
            assert_eq!(translated.delivered, Some(git::Commit::new([7; 32])));
            assert_eq!(translated.landing, None);
        }
    }

    #[test]
    fn the_tasks_own_delivery_reaches_checkout_only_for_writable_access() {
        for delivered in [None, Some([7; 32])] {
            let mut item =
                crate::tests::fixtures::items(&[b"app"]).repositories.into_iter().next().expect("repository");
            item.access = wire::Access::Writable {
                offer: None,
                push: b"change/7".as_slice().into(),
                expected: Some([1; 32]),
                landing: Some(b"main".as_slice().into()),
                delivered,
                pin: None,
            };
            let translated = repository(item);
            assert_eq!(translated.push.as_deref(), Some(b"change/7".as_slice()));
            assert_eq!(translated.expected, Some(git::Commit::new([1; 32])));
            assert_eq!(translated.landing.as_deref(), Some(b"main".as_slice()));
            let expected_delivery = match delivered {
                Some(head) => Some(git::Commit::new(head)),
                None => None,
            };
            assert_eq!(translated.delivered, expected_delivery);
        }
        for access in
            [wire::Access::ReadOnly, wire::Access::Prefixes { branches: Box::new([b"prefix".as_slice().into()]) }]
        {
            let mut item =
                crate::tests::fixtures::items(&[b"app"]).repositories.into_iter().next().expect("repository");
            item.access = access;
            let translated = repository(item);
            assert_eq!(translated.push, None);
            assert_eq!(translated.delivered, None);
        }
    }
}
