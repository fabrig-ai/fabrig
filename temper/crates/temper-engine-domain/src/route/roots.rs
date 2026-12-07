//! Client and run batches outside a way (temper/docs/design/domain/ways/roots.md, 2–3).
use super::{Decision, Delegate, Domain, Env, Limits, work};
use alloc::boxed::Box;
use jig_domain_contract::{
    ops::{Act, Actor},
    requests::ApplicationScope,
};
use jig_domain_core_vocabulary::{people, tasks};
use skein_lib::{Decimal, bytes};
use temper_engine_domain_procedures::{work_roots, work_tools};
use temper_engine_domain_ways::work::{offers, tool_refusal_words};

pub(super) fn party(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    act: &Act,
) -> Option<people::Refusal> {
    let Actor::Party { sign_in, .. } = act.by else { return None };
    let project = match act.scope {
        ApplicationScope::Project(project) => project,
        ApplicationScope::Deployment => people::DEPLOYMENT,
        ApplicationScope::Own => return None,
    };
    let at = work_roots::party(&domain.forge, domain.config.forge_connector, project, act)?;
    // Leave authentication and inaccessible projects to jig; do not disclose their catalogue.
    let frame = super::page_reads::frame(domain, env, decision, sign_in).ok()?;
    let visible = if project == people::DEPLOYMENT {
        frame.deployment_role.is_some()
    } else {
        super::kinds::member(domain, env, decision, &frame, project)
    };
    if !visible {
        return None;
    }
    Some(people::Refusal::Recipe { words: refusal(domain, project, at, b"", b"a root of work") })
}

pub(super) fn run(domain: &Domain, caller: &tasks::RunContext, batch: &[Delegate], tool: &[u8]) -> Option<Box<[u8]>> {
    let at = work_roots::run(&domain.forge, domain.config.forge_connector, caller, batch)?;
    let prefix = bytes::concat(&[tool, b": "]);
    let words = refusal(domain, caller.project, at, &prefix, b"work");
    Some(if work_tools::role(caller) { role_refusal(caller, &words) } else { words })
}

fn refusal(domain: &Domain, project: u32, at: usize, prefix: &[u8], what: &[u8]) -> Box<[u8]> {
    let position = Decimal::of(u64::try_from(at).expect("bounded batch").saturating_add(1));
    let digits = Decimal::of(u64::from(project));
    let name = work::offers::project_name(domain, project, &digits);
    let ways = match work::catalog(domain, project) {
        Ok(catalog) => bytes::concat(&[name, b" offers ", &offers::start_names(&catalog)]),
        Err(why) => bytes::concat(&[name, b": ", &tool_refusal_words(why)]),
    };
    bytes::concat(&[prefix, b"task ", position.as_bytes(), b" would be ", what, b", which starts in a way; ", &ways])
}

fn role_refusal(caller: &tasks::RunContext, words: &[u8]) -> Box<[u8]> {
    let granted = match work_tools::role_grant(caller) {
        Ok(Some(grant)) => bytes::concat(&[b"granted ways: ", &offers::list_names(&grant.ways)]),
        Ok(None) => b"no grant; use the project's default way".as_slice().into(),
        Err(faults) => bytes::concat(&[b"the grant does not read: ", &work_tools::grant_fault(&faults)]),
    };
    bytes::concat(&[words, b"; a standing role starts work with start; ", &granted])
}
