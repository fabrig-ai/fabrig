//! Retained accounts of procedure decisions and resource holds
//! (temper/docs/design/domain/forge/change/repairs.md and temper/docs/design/domain/forge/change/drift.md, 1 and temper/docs/design/domain/forge/branches.md).

use super::{
    Domain, EffectDescription, Env, Limits, List, ProcedureStep, append, append_change_replies, authority,
    change_holds, forge, tasks,
};
use alloc::boxed::Box;
use jig_domain_contract::ops::Why;
use jig_domain_contract::{Connector, Up, resources};
use temper_engine_domain_translate::resource_hold_words;

pub(super) fn source(domain: &Domain, entry: Option<u64>, words: Box<[u8]>) -> tasks::HoldSource {
    temper_engine_domain_procedures::delegates::hold_source(domain.config.forge_connector, entry, words)
}

pub(super) fn apply_from(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut crate::Decision,
    task: u64,
    why: tasks::Hold,
    source: &tasks::HoldSource,
    fence: resources::HoldFence,
) -> bool {
    let requests = super::step_engine(
        domain,
        env,
        jig_domain_core::Event::Connector(
            Connector(domain.config.forge_connector),
            Up::Resources(resources::Up::Hold {
                fence: Some(fence),
                task,
                why,
                source: Some(Box::new(source.clone())),
            }),
        ),
    );
    let mut admitted = true;
    for request in &requests {
        if let jig_domain_core::Request::Ask(
            Connector(connector),
            jig_domain_contract::Ask::Resources(resources::Ask::TaskHoldRefused { task: target, .. }),
        ) = request
            && *connector == domain.config.forge_connector
            && *target == task
        {
            admitted = false;
        }
    }
    crate::route::route_engine_requests(domain, env, decision, requests);
    admitted
}

pub(super) fn decision(domain: &Domain, env: &Env<Limits>, task: u64, words: Box<[u8]>) -> ProcedureStep {
    decision_as(domain, env, task, tasks::Hold::Procedure, words)
}

pub(super) fn decision_as(
    domain: &Domain,
    env: &Env<Limits>,
    task: u64,
    why: tasks::Hold,
    words: Box<[u8]>,
) -> ProcedureStep {
    temper_engine_domain_procedures::delegates::hold_decision(
        &domain.forge,
        domain.config.forge_connector,
        env,
        task,
        why,
        words,
    )
}

pub(super) fn effect(domain: &mut Domain, task: u64, source: Option<Box<tasks::HoldSource>>) {
    crate::route::forge_up(
        domain,
        Up::Resources(resources::Up::Hold { fence: None, task, why: tasks::Hold::Effects, source }),
    );
}

/// Keep the operation and admission refusal together on the task's account.
pub(super) fn effect_refusal(
    domain: &Domain,
    task: u64,
    description: &EffectDescription,
    why: jig_domain_core::effects::connector::EffectRefusal,
    findings_: &[authority::Finding],
) -> Box<[u8]> {
    hold_words::effect_refusal(&domain.forge, task, description, why, findings_)
}

pub(super) fn recovery(domain: &Domain, task: u64, words: &mut List<u8>) {
    hold_words::recovery(&domain.forge, task, words);
}

pub(crate) fn refused_step(
    domain: &mut Domain,
    env: &Env<Limits>,
    (task, step, code): (u64, u64, u32),
    findings_: &[authority::Finding],
) {
    let connector = domain.config.forge_connector;
    let mut words = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
    append(&mut words, if code == 3 { b"Landing prepare delegate refused" } else { b"Delegate refused" });
    let hold = domain.forge.procedure_context(task).expect("held procedure").revisions.hold.saturating_add(1);
    forge::hold_words::findings_with_recovery(task, hold, &mut words, findings_, None);
    let decision = decision(domain, env, task, words.into_boxed());
    let decision = append_change_replies(domain, env, task, decision);
    domain.work.push(super::super::procedure_step(connector, task, step, code, decision));
}

pub(crate) fn hold(domain: &mut Domain, task: u64, reason: &[u8]) {
    hold_as(domain, task, tasks::Hold::Procedure, reason);
}

/// Retain the resource and its recorded observation in the goal's drift account.
pub(super) fn drift(domain: &mut Domain, task: u64, resource: &forge::Name) {
    let recorded = match domain.forge.hold(resource) {
        Some(hold) => hold.drift.as_ref(),
        None => None,
    };
    let words = resource_hold_words::drift_words(&domain.forge, resource, recorded);
    hold_as(domain, task, tasks::Hold::Drift, words.as_slice());
}

pub(crate) fn hold_as(domain: &mut Domain, task: u64, why: tasks::Hold, reason: &[u8]) {
    let words = change_holds::reason(&domain.forge, task, reason);
    crate::route::forge_up(
        domain,
        Up::Resources(resources::Up::Hold {
            fence: None,
            task,
            why,
            source: Some(Box::new(source(domain, None, words))),
        }),
    );
}

pub(crate) fn start_refused(domain: &mut Domain, task: u64) {
    let up = change_holds::start_refused(
        &domain.forge,
        domain.config.forge_connector,
        domain.config.close_kind,
        domain.config.write_kind,
        task,
    );
    crate::route::forge_up(domain, Up::Resources(up));
}

pub(in crate::route) fn hold_changed_charter(
    domain: &mut Domain,
    task: u64,
    delegation: Option<super::forge_change::Delegate>,
    refusal: &Why,
) -> bool {
    let Some(up) = change_holds::changed_charter(
        &domain.forge,
        &domain.work_settings,
        &domain.models,
        domain.config.forge_connector,
        task,
        delegation,
        refusal,
    ) else {
        return false;
    };
    crate::route::forge_up(domain, Up::Resources(up));
    true
}

use temper_engine_domain_procedures::hold_words;

#[cfg(test)]
mod tests;
