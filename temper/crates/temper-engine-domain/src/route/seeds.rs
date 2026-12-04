//! Inline seed exchanges on the procedures port (jig/docs/design/domain/engine/peers.md, 5.1).
use super::{Decision, Domain, Env, Limits, Queue, findings, forge, forge_route, tasks, trials};
use alloc::boxed::Box;
use jig_domain_contract::{Ask, Connector, Up, procedures};

/// Do not drain sibling work between asking and continuing. The draft belongs to
/// this call until its reply, so numbering and the continuation's outputs keep
/// their place even when the forge has more requests to take in this decision.
pub(super) fn forge(
    domain: &mut Domain,
    env: &Env<Limits>,
    ask: procedures::SeedAsk,
    draft: forge_route::SeedDraft,
) -> bool {
    let (seed, delegation) = seed_reply(domain, env, ask);
    forge_route::seeded(domain, env, draft, seed, delegation.as_deref())
}

pub(super) fn finding(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    project: u32,
    draft: findings::RepairDraft,
) -> Result<u64, forge::FindingRefusal> {
    let seed = forge_reply(domain, env, procedures::SeedAsk::RepairOrProcedure { project });
    findings::repair_seeded(domain, env, decision, draft, seed)
}

pub(super) fn trial(
    domain: &mut Domain,
    env: &Env<Limits>,
    account: u32,
    person: u64,
    llm: Option<tasks::LlmChoice>,
    out: &mut Queue<temper_engine_domain_trials::Request>,
) {
    let request = domain.fresh_seed_request();
    let answer = reply(domain, env, procedures::Up::SeedPerson { request, person });
    let procedures::Ask::PersonSeeded { request: answered, seed } = answer else {
        unreachable!("the person seed request answers on the procedures port")
    };
    assert!(answered == request, "the reply names this person seed request");
    trials::seeded(domain, env, account, person, llm, seed, out);
}

pub(crate) fn forge_reply(
    domain: &mut Domain,
    env: &Env<Limits>,
    ask: procedures::SeedAsk,
) -> Option<Box<procedures::RepairSeed>> {
    seed_reply(domain, env, ask).0
}

fn seed_reply(
    domain: &mut Domain,
    env: &Env<Limits>,
    ask: procedures::SeedAsk,
) -> (Option<Box<procedures::RepairSeed>>, Option<Box<procedures::DelegationContext>>) {
    let request = domain.fresh_seed_request();
    let answer = reply(domain, env, procedures::Up::Seed { request, ask });
    let procedures::Ask::Seeded { request: answered, seed, delegation } = answer else {
        unreachable!("the seed request answers on the procedures port")
    };
    assert!(answered == request, "the reply names this seed request");
    (seed, delegation)
}

fn reply(domain: &mut Domain, env: &Env<Limits>, up: procedures::Up) -> procedures::Ask {
    let connector = Connector(domain.config.forge_connector);
    let input = jig_domain_core::Event::Connector(connector, Up::Procedures(up));
    let mut out = crate::engine::step(&mut domain.engine, env, input);
    let Some(jig_domain_core::Request::Ask(answered, Ask::Procedures(answer))) = out.pop() else {
        unreachable!("the engine answers the seed request in its step")
    };
    assert!(answered == connector && out.is_empty(), "the seed notification is the only output to its requester");
    answer
}
