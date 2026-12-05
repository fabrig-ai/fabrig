//! Issued provider and command notices (smith/docs/design/domain/host.md, section 4; smith/docs/design/protocol/channel.md,
//! section 4). The root's bounded map retains IO owners and logical runs.
//! These entry points announce provider/Spawn issuance and terminals,
//! never a cancellation request or provider/tool syntax.

use crate::{Domain, Operation, Request, domain::IssuedCompletion, run, tools};
use skein_lib::{Queue, Time, Token};

#[derive(Debug)]
pub(crate) struct Command {
    host_run: Token,
    main_yield: bool,
}

pub(crate) fn command(domain: &mut Domain, owner: Token, op: &tools::Op, deadline: Time, out: &mut Queue<Request>) {
    let after = match op {
        tools::Op::Spawn { after, .. } => *after,
        tools::Op::Load { .. }
        | tools::Op::List { .. }
        | tools::Op::Remove { .. }
        | tools::Op::Store { .. }
        | tools::Op::Search { .. } => return,
    };
    let conversation = domain.session.io_opener(owner).expect("issued command retains its session");
    let host_run = run::host_name(&domain.run, conversation).expect("issued command retains its run");
    let main_yield = after.is_some() && crate::route::is_main(domain, conversation);
    let old = domain.commands.insert(owner, Command { host_run, main_yield }).expect("one command per live tools call");
    assert!(old.is_none(), "the previous operation has ended");
    out.push(Request::Long { host_run, operation: Operation::Command, until: deadline });
}

pub(crate) fn command_done(domain: &mut Domain, owner: Token, done: &tools::Done) {
    let issued = domain.commands.remove(&owner);
    if let Some(command) = &issued {
        domain.notices.push(Request::LongDone { host_run: command.host_run });
    }
    match done {
        tools::Done::Held { .. } => {
            if let Some(command) = issued
                && command.main_yield
            {
                crate::background::job_started(domain, owner, command.host_run);
            }
        }
        tools::Done::Job { end, .. } if *end != tools::JobEnd::Running => crate::background::job_ended(domain, owner),
        tools::Done::Loaded { .. }
        | tools::Done::Listed { .. }
        | tools::Done::Removed
        | tools::Done::NotEmpty
        | tools::Done::Stored { .. }
        | tools::Done::Conflict { .. }
        | tools::Done::Exited { .. }
        | tools::Done::CommandCancelled { .. }
        | tools::Done::Job { .. }
        | tools::Done::Found { .. }
        | tools::Done::Missing
        | tools::Done::NotFile
        | tools::Done::Linked
        | tools::Done::NotDirectory
        | tools::Done::TooLarge { .. }
        | tools::Done::Escapes
        | tools::Done::Failed { .. }
        | tools::Done::TimedOut
        | tools::Done::Cancelled => {}
    }
}

pub(crate) fn begin_completion(
    domain: &mut Domain,
    owner: Token,
    issued: IssuedCompletion,
    conversation: Token,
    until: Time,
    out: &mut Queue<Request>,
) {
    let inserted = domain.completions.insert(owner, issued).expect("one completion per session");
    assert!(inserted.is_none(), "the previous completion ended");
    let host_run = run::host_name(&domain.run, conversation).expect("issued completion retains its run");
    out.push(Request::Long { host_run, operation: Operation::Completion, until });
}

/// A provider terminal ends the issued span before session work proceeds.
pub(crate) fn completion_done(domain: &mut Domain, owner: Token) -> IssuedCompletion {
    let issued = domain.completions.remove(&owner).expect("provider terminal belongs to an emitted call");
    let id = *domain.sessions.get(&owner).expect("session lives through its provider terminal");
    let conversation = domain.peers.get(id).expect("peer lives through its provider terminal").conversation;
    let host_run = run::host_name(&domain.run, conversation).expect("run lives through its session's terminal");
    domain.notices.push(Request::LongDone { host_run });
    issued
}

/// A held command's read or stop owns a new bounded long-operation span.
pub(crate) fn job(
    domain: &mut Domain,
    env: &skein_lib::Env<crate::Limits>,
    owner: Token,
    act: tools::JobAct,
    out: &mut Queue<Request>,
) {
    let wait = match act {
        tools::JobAct::Hasten => return,
        tools::JobAct::Read { wait, .. } => wait,
        tools::JobAct::Stop { .. } => env.limits.session.tools.tool_deadline,
    };
    let conversation = domain.session.io_opener(owner).expect("job owner retains its session");
    let host_run = run::host_name(&domain.run, conversation).expect("job retains its run");
    let old =
        domain.commands.insert(owner, Command { host_run, main_yield: false }).expect("one active job act per owner");
    assert!(old.is_none(), "the previous job act ended");
    out.push(Request::Long {
        host_run,
        operation: Operation::Command,
        until: env.now.saturating_add(wait.min(env.limits.session.tools.tool_deadline)),
    });
}
