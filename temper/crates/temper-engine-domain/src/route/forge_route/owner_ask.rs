//! Routes person tasks for a change's head to jig and links their saved revisions in the forge.
use super::{Domain, Env, Limits, forge};
use alloc::boxed::Box;
use jig_domain_contract::Connector;
use jig_domain_core::Event;
use skein_forge::api::Commit;
use skein_lib::{Queue, Wall};
use temper_engine_domain_procedures::approval_tasks::{self as approval, Kind, Recovery};

pub(in crate::route) fn recover(domain: &mut Domain, env: &Env<Limits>, change: u64, out: &mut Queue<forge::Request>) {
    for action in approval::recovery(&domain.forge, domain.config.forge_connector, change, env.wall).into_boxed() {
        match action {
            Recovery::Link { kind, ask } => link(domain, env, approval::linked(change, kind, ask), out),
            Recovery::Cancel { task, reason } => cancel(domain, env, change, task, &reason),
        }
    }
}

#[expect(clippy::too_many_arguments, reason = "the owner approval request and its routing queues")]
pub(super) fn step(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut super::Decision,
    task: u64,
    head: Commit,
    what: &[u8],
    until: Wall,
    out: &mut Queue<forge::Request>,
) {
    if !approval::is_change(&domain.forge, domain.config.forge_connector, task) {
        return;
    }
    recover(domain, env, task, out);
    let Some(project) = approval::owner_project(&domain.forge, task, head) else { return };
    let connector = Connector(domain.config.forge_connector);
    let roster = super::project_roster(&mut domain.engine, env, connector, project);
    if !approval::has_owner(roster.as_ref()) {
        let event = approval::unavailable(task, project, domain.work_settings.project_name(project), what);
        super::super::forge_event(domain, env, decision, event);
        return;
    }
    let row = domain.forge.change(task).expect("the roster exchange changed no work");
    if row.owner_ask.is_none() {
        let Some(words) = approval::owner_words(row, head, what) else { return };
        if !make(domain, env, decision, task, Kind::Owner, words, out) {
            return;
        }
    }
    super::change_decision(domain, env, task, super::forge_change::Decision::Wait { until: Some(until) });
}

pub(super) fn rule(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut super::Decision,
    task: u64,
    asked: (Commit, forge::ApprovalKey, u32),
    out: &mut Queue<forge::Request>,
) {
    if !approval::is_change(&domain.forge, domain.config.forge_connector, task) {
        return;
    }
    recover(domain, env, task, out);
    let Some(row) = domain.forge.change(task) else { return };
    let Some(words) = approval::rule_words(row, asked) else { return };
    make(domain, env, decision, task, Kind::Rule(asked.1), words, out);
}

/// The seed, making and link are all continuations of this root decision. The
/// procedure's ordinary wait goes on only after jig has assigned the revision.
fn make(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut super::Decision,
    change: u64,
    kind: Kind,
    words: Box<[u8]>,
    out: &mut Queue<forge::Request>,
) -> bool {
    let connector = Connector(domain.config.forge_connector);
    let Some(up) = approval::request(&domain.forge, connector.0, env, change, kind, words) else { return false };
    let outputs = super::step_engine(domain, env, Event::Connector(connector, up));
    let (made, routed) = approval::made(connector, outputs);
    super::super::route_engine_requests(domain, env, decision, routed);
    let Ok(child) = made.expect("the procedures port answers an approval make") else { return false };
    let Some(event) = approval::made_link(&domain.forge, connector.0, change, child, env.wall) else { return false };
    link(domain, env, event, out);
    true
}

fn link(domain: &mut Domain, env: &Env<Limits>, event: forge::Event, out: &mut Queue<forge::Request>) {
    // Keep reports in generation order: the linked ask replaces the wait that named only the owner role.
    forge::step(&mut domain.forge, &super::super::environment_forge(env), event, out);
}

pub(super) fn cancel(domain: &mut Domain, env: &Env<Limits>, change: u64, task: u64, reason: &[u8]) {
    if let Some(up) = approval::cancel(&domain.forge, env, change, task, reason) {
        super::super::forge_procedure(domain, up);
    }
}
