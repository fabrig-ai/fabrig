//! Stateless vocabulary translations; no payload codecs (domain/hosts/hub.md, 8).
use jig_domain_host as host;
use jig_domain_link::{Form, Grant, Operation, Scheme};
use smith_host_domain as smith;

#[must_use]
pub fn grant(value: Grant) -> Option<smith::Grant> {
    let form = match value.form {
        Form::Credential(Scheme::Bearer) => smith::Form::Credential(smith::Scheme::Bearer),
        Form::Credential(Scheme::Key) => smith::Form::Credential(smith::Scheme::Key),
        Form::Program(name) => smith::Form::Program(smith::SourceName::new(name.as_bytes())?),
        Form::Application => return None,
    };
    Some(smith::Grant { account: value.account, generation: value.generation, valid: value.valid, form })
}

#[must_use]
pub const fn fault(value: smith::Fault) -> host::AgentFailure {
    match value {
        smith::Fault::Exited => host::AgentFailure::Exited,
        smith::Fault::Rules | smith::Fault::TooLarge => host::AgentFailure::Rules,
        smith::Fault::NoProgress => host::AgentFailure::NoProgress,
        smith::Fault::WallTime => host::AgentFailure::WallTime,
    }
}

#[must_use]
pub const fn refusal(value: smith::MessageRefusal) -> host::MessageRefusal {
    match value {
        smith::MessageRefusal::TooLarge => host::MessageRefusal::TooLarge,
        smith::MessageRefusal::Full => host::MessageRefusal::Full,
        smith::MessageRefusal::Ending => host::MessageRefusal::Ending,
        smith::MessageRefusal::NameInUse => host::MessageRefusal::NameInUse,
    }
}

#[must_use]
pub const fn operation(value: smith::Operation) -> Operation {
    match value {
        smith::Operation::Checks => Operation::Checks,
        // domain/hosts/hub.md, 5; smith domain/session.md, 4: a grant wait keeps the completion busy.
        smith::Operation::Completion | smith::Operation::Grant => Operation::Completion,
        smith::Operation::Command => Operation::Command,
    }
}

#[must_use]
pub const fn failure(value: &smith::RunFailure) -> host::RunFailure {
    match value {
        smith::RunFailure::Model(smith::ModelFault::Limited { account, reset }) => {
            host::RunFailure::Limited { account: *account, reset: *reset }
        }
        smith::RunFailure::Model(smith::ModelFault::Refused { account, code: _ }) => {
            host::RunFailure::Refused { account: *account }
        }
        smith::RunFailure::Model(smith::ModelFault::Untooled { .. }) => host::RunFailure::Untooled,
        smith::RunFailure::Transcript(_) => host::RunFailure::Transcript,
        smith::RunFailure::Model(
            smith::ModelFault::Completion { .. }
            | smith::ModelFault::Unauthorized { .. }
            | smith::ModelFault::Program { .. }
            | smith::ModelFault::Provider
            | smith::ModelFault::Declined
            | smith::ModelFault::Truncated
            | smith::ModelFault::Malformed,
        ) => host::RunFailure::Model,
        smith::RunFailure::Budget { exhausted: _, used: _, bound: _ } => host::RunFailure::Budget,
        smith::RunFailure::Policy(_) => host::RunFailure::Policy,
        smith::RunFailure::Cancelled => host::RunFailure::Cancelled,
        smith::RunFailure::Stale => host::RunFailure::Stale,
    }
}

/// A refusal before process admission is not an agent crash.
#[must_use]
pub const fn unstarted(end: smith::End) -> Option<&'static [u8]> {
    match end {
        smith::End::Busy => Some(b"busy"),
        smith::End::Invalid(invalid) => Some(match invalid {
            smith::Invalid::Messages => b"messages",
            smith::Invalid::Activation => b"activation",
            smith::Invalid::Charter => b"charter",
            smith::Invalid::Transcript => b"transcript",
            smith::Invalid::Answered => b"answered calls",
            smith::Invalid::Directories => b"directories",
            smith::Invalid::Grants => b"grants",
            smith::Invalid::Limits => b"limits",
        }),
        smith::End::Unspawned | smith::End::NoRoom | smith::End::Exited { .. } | smith::End::Settled => None,
    }
}

/// Preserve agent start policy separately from its diagnostic bytes.
#[must_use]
pub const fn start_cause(why: &smith::RunInvalid) -> host::StartCause {
    match why {
        smith::RunInvalid::Grants => host::StartCause::Grants,
        smith::RunInvalid::HostPart { .. }
        | smith::RunInvalid::Room { .. }
        | smith::RunInvalid::Messages
        | smith::RunInvalid::CharterVersion
        | smith::RunInvalid::MalformedCharter
        | smith::RunInvalid::Activation
        | smith::RunInvalid::Window
        | smith::RunInvalid::Conventions
        | smith::RunInvalid::TooLarge
        | smith::RunInvalid::Workspace
        | smith::RunInvalid::Outcome
        | smith::RunInvalid::Budget(_)
        | smith::RunInvalid::Price(_)
        | smith::RunInvalid::Llm
        | smith::RunInvalid::ProgramSpeed { .. }
        | smith::RunInvalid::Effort
        | smith::RunInvalid::Conversation
        | smith::RunInvalid::Endpoint
        | smith::RunInvalid::Ripgrep => host::StartCause::Other,
    }
}
