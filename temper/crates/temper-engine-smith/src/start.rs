//! A typed Smith start from an assignment, decoded history and a prepared workspace.

use alloc::boxed::Box;
use jig_domain_link::{Form, GrantTable, Scheme};
use skein_lib::{List, ReplyTo, Token};
use smith_domain as smith;
use smith_domain_run as run;
use temper_engine_domain as engine;

/// Produce Smith's complete typed start after the root's claim is durable.
/// The caller owns the live reply right, prepared workspace and concrete
/// history; the engine deliberately retains its stored transcript as bytes.
/// Jig owns the charter policy.
#[must_use]
pub fn start(
    (assignment, mut charter): (&engine::Assignment, run::Charter),
    workspace: Option<run::Workspace>,
    transcript: Option<smith::Transcript>,
    reply_to: ReplyTo,
    host_run: Token,
    window: smith::Window,
    limits: &run::Limits,
) -> smith::Event {
    charter.resume = assignment.run.policy.resume && transcript.is_some();
    temper_protocol_brief::fit_brief(&mut charter, workspace.as_ref(), limits);
    let mut messages = List::with_capacity(assignment.messages.len().try_into().expect("bounded start messages"));
    let bound = skein_lib::usize_of(limits.message_bytes.saturating_sub(2)); // Smith adds `: `.
    for word in &assignment.messages {
        let jig_domain_host::StartMessage { name, sender, words, finish_requested } =
            engine::charter::start_message(assignment.task, word, bound);
        messages
            .push(run::Message { name, label: sender, text: words, finish_requested })
            .expect("bounded start messages");
    }
    let mut grants = List::with_capacity(assignment.grants.len().try_into().expect("bounded grants"));
    for grant in &assignment.grants {
        // Application grants are the worker's own, for git.
        match grant.form.table() {
            GrantTable::Accounts | GrantTable::Name => grants
                .push(smith::Grant {
                    renewable: match grant.form {
                        Form::Credential(Scheme::Bearer) => true,
                        Form::Credential(Scheme::Key) | Form::Application | Form::Program(_) => false,
                    },
                    name: smith::GrantName { account: grant.account, generation: grant.generation },
                    valid: grant.valid,
                })
                .expect("bounded grants"),
            GrantTable::Application => {}
        }
    }
    smith::Event::Start(smith::Start {
        tell_parts: false,
        parts: Box::default(),
        reply_to,
        host_run,
        activation: assignment.attempt,
        identity: None,
        window,
        messages: messages.into_boxed(),
        charter,
        workspace,
        transcript,
        // The host will supply recovered answers when it keeps their durable
        // records; this typed system route has none to pass yet.
        answered: Box::new([]),
        grants: grants.into_boxed(),
    })
}

/// The charter before channel text normalization or fitting.
#[must_use]
pub fn charter(assignment: &engine::Assignment, sections: Box<[engine::BriefSection]>) -> run::Charter {
    engine::charter::with_history(assignment, sections, !assignment.transcript.is_empty())
}
