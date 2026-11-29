//! Assemble outputs in the decision that owns them. A copying application
//! replaces its tools and connector results; charter conversion stays shared
//! (domain/root.md, 7; domain/hosts/charters.md).
use crate::domain::Work;
use crate::{Domain, Limits};
use alloc::boxed::Box;
use jig_domain_core as core;
use jig_domain_core::engine::{
    In,
    host::{Assembled, Hosting, Job},
};
use jig_domain_link as link;
use jig_ops_domain_connectors::Connector;
use jig_protocol_charter as charter;
use skein_lib::{Env, Queue, ReplyTo};

pub(crate) fn assemble(claimed: core::Claimed) -> Assembled {
    let core::Claimed { task, attempt, workspace, run } = claimed;
    assert!(workspace.is_empty(), "ops has no workspace planner");
    match run {
        core::ClaimedRun::Agent { assignment, kinds, version, .. } => {
            Assembled::Run { assignment, kinds, version, workstream: task }
        }
        core::ClaimedRun::Job { kind, spec, deadline, result, grants } => Assembled::Job(Box::new(Job {
            task,
            attempt,
            workstream: task,
            kind,
            spec,
            deadline,
            result,
            grants,
            workspace: None,
        })),
    }
}

pub(crate) fn encode_assignment(
    domain: &Domain,
    env: &Env<Limits>,
    assignment: &core::Assignment,
) -> Option<link::Assignment> {
    // The codec still rejects missing endpoint names and invalid fields
    // (for example, non-UTF-8 text or a field over its codec limit).
    let encoded = charter::hosted(
        assignment,
        charter::RootParts {
            tools: domain.tools.clone(),
            endpoints: &domain.charter_endpoints,
            deployment: &domain.deployment,
            limits: &env.limits.charter,
        },
    )?;
    // Some settings apply inside the core, such as a provider list's
    // catalogue update, without an application refusal. Backstop those here.
    if skein_lib::len_u64(encoded.assignment.charter.len()) <= domain.charter_room.bytes() {
        Some(encoded)
    } else {
        None
    }
}
/// One connector read's route back to the engine.
#[derive(Debug)]
pub(crate) struct ReadCall {
    to: ReplyTo,
    tool: Box<[u8]>,
}

pub(crate) fn read_answer(call: ReadCall, error: bool, body: Box<[u8]>, work: &mut Queue<Work>) {
    let answer = core::SettledCall { serial: 0, tool: call.tool, answer: core::SettledAnswer::Host { error, body } };
    work.push(Work::Engine(In::Hosting(Hosting::Answered { to: call.to, answer: Some(answer) })));
}

pub(crate) fn connector_read(
    domain: &mut Domain,
    env: &Env<Limits>,
    to: ReplyTo,
    task: u64,
    tool: Box<[u8]>,
    read: jig_ops_domain_observability::Read,
    work: &mut Queue<Work>,
) {
    let binding = ReadCall { to, tool };
    let number = jig_ops_domain_connectors::number(Connector::Observability);
    let description = crate::translate::read_description(number, &read, &env.limits.observability.vocabulary);
    let mut findings = Queue::uncapped();
    if domain.engine.core().connector_read_admit(task, description, &mut findings)
        == jig_domain_authority::Answer::Allow
    {
        let token = domain.token();
        domain.read_calls.insert(token, binding).expect("uncapped read calls");
        work.push(Work::Observability(jig_ops_domain_observability::Event::Read { token, read }));
    } else {
        read_answer(binding, true, Box::from(&b"refused"[..]), work);
    }
}
