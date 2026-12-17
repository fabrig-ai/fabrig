//! A catch-up by way (temper/docs/design/domain/forge/updates.md, 1).
use super::{Box, Domain, Env, Limits, Work, forge, tasks};
use jig_domain_contract::procedures;
use skein_forge::api::{Answer, Commit, Error, Repository};
use skein_lib::bytes::concat;

use temper_engine_domain_procedures::catch_up;
pub(crate) use temper_engine_domain_procedures::catch_up::{Reading, Target};
pub(super) fn landed(domain: &mut Domain, env: &Env<Limits>, repository: Repository, branch: &[u8]) {
    for name in domain.forge.made_branches() {
        if name.forge == repository.forge
            && name.repository == repository.repository
            && let Some(target) = target(domain, env, name)
            && target.base.as_ref() == branch
        {
            read(domain, target);
        }
    }
}

pub(super) fn restart(domain: &mut Domain, env: &Env<Limits>) {
    for name in domain.forge.made_branches() {
        made(domain, env, name);
    }
}

pub(super) fn made(domain: &mut Domain, env: &Env<Limits>, name: forge::Name) {
    if let Some(target) = target(domain, env, name) {
        read(domain, target);
    }
}

pub(crate) fn ended(domain: &mut Domain, env: &Env<Limits>, requester: u64, child: &tasks::TaskRecord) {
    if !is_catch_up(domain, child) {
        return;
    }
    for name in domain.forge.made_branches() {
        if let Some(held) = domain.forge.hold(&name)
            && held.task == requester
        {
            made(domain, env, name);
        }
    }
}

// The application's own change, not one an agent or a closer made.
fn is_catch_up(domain: &Domain, row: &tasks::TaskRecord) -> bool {
    catch_up::is_catch_up(domain.config.forge_connector, row)
}

fn target(domain: &Domain, env: &Env<Limits>, name: forge::Name) -> Option<Target> {
    catch_up::target(&domain.catch_up, &domain.forge, domain.config.forge_connector, domain.stopping, env, name)
}

/// Read the base rather than using a train member's landed prefix as its tip.
/// A landing during the read invalidates its answer before a make can use it.
fn read(domain: &mut Domain, target: Target) {
    catch_up::read(&mut domain.catch_up, &mut domain.next_effect_owner, &mut domain.work, target);
}

pub(super) fn answered(domain: &mut Domain, env: &Env<Limits>, reading: Reading, result: Result<Answer, Error>) {
    let Some(target) = target(domain, env, reading.target.name) else { return };
    if reading.again || target.base != reading.target.base || target.holder != reading.target.holder {
        read(domain, target);
        return;
    }
    let Ok(Answer::Commit(commit)) = result else { return };
    if let Some(hold) = domain.forge.hold(&target.name)
        && hold.caught_up == Some(commit)
    {
        return;
    }
    // Remember the attempt even if refused. Neither an ending nor a restart retries this tip.
    domain.work.push(Work::Forge(forge::Event::WayCaughtUp { name: target.name.clone(), task: target.holder, commit }));
    let context = match prepare(domain, env, &target) {
        Ok(context) => context,
        Err(why) => return refused(domain, &target, why),
    };
    super::super::seeds::forge(
        domain,
        env,
        procedures::SeedAsk::Repair { project: context.project },
        super::SeedDraft::CatchUp { target, commit, context },
    );
}

pub(crate) fn make_refused(domain: &mut Domain, env: &Env<Limits>, number: u64, why: &tasks::Problem) {
    if let Some(target) = domain.catch_up.made(number) {
        refused(domain, &target, &why.words());
        // If the base moved while admission waited, the newer tip remains due.
        made(domain, env, target.name);
    }
}

fn prepare(
    domain: &mut Domain,
    env: &Env<Limits>,
    target: &Target,
) -> Result<procedures::DelegationContext, &'static [u8]> {
    catch_up::prepare(&domain.forge, domain.config.forge_connector, domain.config.merge_kind.is_some(), env, target)
}

pub(super) fn seeded(
    domain: &mut Domain,
    env: &Env<Limits>,
    target: Target,
    commit: Commit,
    context: &procedures::DelegationContext,
    seed: Option<Box<procedures::RepairSeed>>,
) -> bool {
    let Some(seed) = seed else {
        refused(domain, &target, b"no repair spend available");
        return false;
    };
    let number = seed.number();
    let event = match make(domain, env, &target, commit, context, *seed) {
        Ok(event) => event,
        Err(why) => {
            refused(domain, &target, why);
            return false;
        }
    };
    domain.catch_up.making(number, target);
    crate::route::forge_procedure(domain, event);
    true
}

fn make(
    domain: &mut Domain,
    env: &Env<Limits>,
    target: &Target,
    commit: Commit,
    context: &procedures::DelegationContext,
    seed: procedures::RepairSeed,
) -> Result<procedures::Up, &'static [u8]> {
    let (mut event, number, root) = catch_up::draft(
        &domain.forge,
        domain.config.forge_connector,
        env,
        target,
        commit,
        context,
        seed,
        domain.deployment().budgets,
    )?;
    let batch = match &mut event {
        procedures::Up::MakeApplicationDelegate { batch, .. } => batch,
        procedures::Up::Seed { .. }
        | procedures::Up::SeedPerson { .. }
        | procedures::Up::Make { .. }
        | procedures::Up::MakeSameDecision { .. }
        | procedures::Up::Step { .. }
        | procedures::Up::Waits { .. }
        | procedures::Up::Wake { .. }
        | procedures::Up::Control { .. }
        | procedures::Up::MakePersonQuestion(_)
        | procedures::Up::MakePersonApproval(_)
        | procedures::Up::MakePartyPerson(_)
        | procedures::Up::Repair(_) => unreachable!("the repair seed makes an application's delegate"),
    };
    let child = batch.first_mut().expect("one catch-up");
    let Ok(holdings) = super::task_holdings(
        domain,
        env,
        context.project,
        root,
        number,
        child.executor,
        &child.spec,
        Some(target.holder),
        false,
        &[],
    ) else {
        return Err(b"change holdings do not fit");
    };
    child.holdings = holdings;
    Ok(event)
}

fn refused(domain: &mut Domain, target: &Target, why: &[u8]) {
    let words = concat(&[b"Catch-up for ", &target.branch, b" was not made: ", why, b"."]);
    super::super::diagnostics::emit(domain, crate::Fact::ForgeTable { words });
}
