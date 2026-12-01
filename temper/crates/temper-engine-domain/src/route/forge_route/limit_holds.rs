//! Durable waits for named limits (temper/docs/design/protocol/configuration/limit-settings.md, 6).
use super::{Domain, Env, Limits, forge, holds, tasks};
use crate::{Decision, Key, Record, Write};
use alloc::boxed::Box;
use jig_domain_contract::{Connector, Up, procedures};

use temper_engine_domain_procedures::limit_holds;
impl Domain {
    /// Kept waits, oldest first, for the deployment's Needs-you read.
    #[must_use]
    pub fn forge_limit_holds(&self) -> Box<[forge::LimitHold]> {
        self.forge_limit_holds.rows()
    }
    #[must_use]
    pub fn inspection_limit_hold(&self, task: u64) -> Option<&forge::LimitHold> {
        self.forge_limit_holds.inspect(&self.forge, task)
    }
    /// Release waits oldest first; the retained revision fences each release.
    pub fn end_forge_limit_holds(&mut self, member: &[u8], configured: u64) {
        self.changed();
        self.settled = None;
        self.forge_limit_holds.end(&self.forge, &mut self.work, member, configured);
    }
}

pub(super) fn hold(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    cause: forge::RefusalCause,
    set: forge::LimitSet,
    words: Box<[u8]>,
) {
    limit_holds::hold(&domain.forge, &mut domain.work, env, task, cause, set, words);
}

pub(crate) fn apply_hold(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    mut row: forge::LimitHold,
    words: Box<[u8]>,
) {
    let fence = domain.forge_limit_holds.fence(row.task);
    let source = holds::source(domain, None, words.clone());
    if !holds::apply_from(domain, env, decision, row.task, tasks::Hold::ResourceUnavailable, &source, fence) {
        return;
    }
    let Some((_, revision, held)) = domain.forge.task_hold(row.task) else { return };
    if held.why != tasks::Hold::ResourceUnavailable || held.entry.is_some() || held.words != words {
        return;
    }
    row.revision = *revision;
    if domain.forge_limit_holds.revision(row.task) == Some(row.revision) {
        return;
    }
    row = domain.forge_limit_holds.keep(&domain.forge, row);
    super::super::save(
        decision,
        &env.limits,
        Write::Save(Record::Forge { row: Box::new(forge::Stored::LimitHold(row)) }),
    );
}

pub(crate) fn restore(domain: &mut Domain, row: forge::LimitHold) {
    limit_holds::restore(&mut domain.forge_limit_holds, row);
}

fn current(domain: &Domain, row: &forge::LimitHold) -> bool {
    limit_holds::current(&domain.forge, row)
}

fn forget(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, task: u64) {
    if domain.forge_limit_holds.forget(task) {
        super::super::save(decision, &env.limits, Write::Erase(Key::Forge(forge::Key::LimitHold(task))));
    }
}

pub(crate) fn reconcile(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision) {
    if domain.forge_limit_holds.is_empty() || domain.start_phase().is_some() || !domain.forge.fresh_reads_in() {
        return;
    }
    for row in domain.forge_limit_holds() {
        if !current(domain, &row) {
            forget(domain, env, decision, row.task);
        }
    }
}

pub(crate) fn restart(domain: &mut Domain) {
    limit_holds::restart(&mut domain.forge_limit_holds, &mut domain.work);
}

pub(crate) fn release(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, task: u64, revision: u64) {
    if domain.forge_limit_holds.revision(task) != Some(revision) {
        return;
    }
    let Some((project, _, _)) = domain.forge.task_hold(task) else {
        forget(domain, env, decision, task);
        return;
    };
    let up = procedures::Up::Control {
        reply: super::super::internal(u64::MAX),
        by: tasks::Party::Deployment { project: *project },
        control: procedures::Control::Release(procedures::Release {
            task,
            again: None,
            message: None,
            revision: Some(revision),
        }),
    };
    let input = jig_domain_core::Event::Connector(Connector(domain.config.forge_connector), Up::Procedures(up));
    let requests = super::step_engine(domain, env, input);
    let mut stale = false;
    for request in &requests {
        if let jig_domain_core::Request::Now(jig_domain_core::engine::Peer::Application(
            jig_domain_core::engine::application::Out::RequestRefused { problem, .. },
        )) = request
            && let tasks::Refusal::HoldRevision { .. } = problem.why
        {
            stale = true;
        }
    }
    super::super::route_engine_requests(domain, env, decision, requests);
    if stale {
        forget(domain, env, decision, task);
    } else {
        domain.forge_limit_holds.retry(task);
    }
}

pub(super) fn room_freed(domain: &mut Domain, limits: &forge::Limits) {
    if domain.start_phase().is_some() || !domain.forge.fresh_reads_in() {
        return;
    }
    let freed = domain.forge_limit_holds.observe(&domain.forge);
    for (member, set) in &freed {
        if let Some(configured) = limit_holds::figure(limits, set) {
            domain.end_forge_limit_holds(member, configured);
        }
    }
}

pub(super) use limit_holds::set;
