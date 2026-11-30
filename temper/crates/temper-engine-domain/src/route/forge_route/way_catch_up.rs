//! A catch-up by way (temper/docs/design/domain/forge/updates.md, 1).
use super::{Box, Domain, Env, Limits, List, Work, forge, tasks, work_change};
use jig_domain_contract::procedures;
use jig_domain_core as core;
use skein_forge::api::{Answer, Commit, Error, Read, Repository};
use skein_lib::bytes::concat;
use temper_protocol_ways::{CatchUp, read_change};

#[derive(Hash, Debug)]
pub(crate) struct Target {
    name: forge::Name,
    holder: u64,
    repository: Repository,
    branch: Box<[u8]>,
    base: Box<[u8]>,
}

#[derive(Hash, Debug)]
pub(crate) struct Reading {
    target: Target,
    again: bool,
}

/// Every recorded landing comes through the log, including the members of a train.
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
    if !row.application_delegate
        || row.executor
            != (tasks::Executor::Procedure { connector: domain.config.forge_connector, code: super::CHANGE_CODE })
    {
        return false;
    }
    work_change::change_text(&row.spec.parameters, 16).is_some()
}

fn target(domain: &Domain, env: &Env<Limits>, name: forge::Name) -> Option<Target> {
    if domain.stopping {
        return None;
    }
    for (_, pending) in &domain.catch_up_making {
        if pending.name == name {
            return None;
        }
    }
    let hold = domain.forge.hold(&name)?;
    let task = hold.task;
    let holder = work_change::branch_holder(domain, env, &name)?;
    if let tasks::Phase::Ended(_) = holder.phase {
        return None;
    }
    if holder.closer.is_some() {
        return None;
    }
    let text = work_change::held_recipe(holder)?;
    let change = read_change(text).ok()?;
    if change.catch_up != CatchUp::AfterEachLanding {
        return None;
    }
    let repository = Repository { forge: name.forge, repository: name.repository };
    let parent = match holder.requester {
        tasks::Party::Task(task) => Some(task),
        tasks::Party::Person(_) | tasks::Party::Deployment { .. } => None,
    };
    let base = work_change::destination(domain, env, parent, domain.forge.repository(repository)?, change.into).ok()?;
    let branch = domain.forge.made_branch(&name, &env.limits.forge)?;
    if let Some(tip) = hold.caught_up {
        // A holder snapshot is refreshed on branch and recipe notices, not
        // on every delegate. The forge records the attempted tip on its hold
        // and keeps the accepted change and its procedure context separately.
        for number in domain.forge.changes_for(repository, env.limits.forge.changes) {
            if let Some(context) = domain.forge.procedure_context(number)
                && context.requester == tasks::Party::Task(task)
                && let Some(row) = domain.forge.change(number)
                && row.catch_up == Some(tip)
                && row.base == branch
                && row.close.is_none()
            {
                return None;
            }
        }
    }
    Some(Target { name, holder: task, repository, branch, base })
}

/// Read the base rather than using a train member's landed prefix as its tip.
/// A landing during the read invalidates its answer before a make can use it.
fn read(domain: &mut Domain, target: Target) {
    let mut pending = None;
    for (owner, reading) in &domain.catch_up_reading {
        if reading.target.name == target.name {
            pending = Some(*owner);
            break;
        }
    }
    if let Some(owner) = pending {
        domain.catch_up_reading.get_mut(&owner).expect("pending catch-up read").again = true;
        return;
    }
    let Some(serial) = domain.next_effect_owner.checked_add(1) else { return };
    let Some(owner) = forge::root_read(serial) else { return };
    domain.next_effect_owner = serial;
    domain.work.push(Work::Forge(forge::Event::Client(skein_forge_client::Event::Read {
        owner,
        repository: target.repository,
        read: Read::Branch { branch: target.base.clone() },
    })));
    domain.catch_up_reading.insert(owner, Reading { target, again: false }).expect("one read per held branch");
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
    if let Some(target) = domain.catch_up_making.remove(&number) {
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
    if domain.config.merge_kind.is_none() {
        return Err(b"the engine declares no merge job kind");
    }
    let context = work_change::branch_holder(domain, env, &target.name).ok_or(b"holder unavailable".as_slice())?;
    if !context.authority.delegation.kinds.contains(&tasks::AuthorityExecutor::Job(forge::MERGE_KIND)) {
        return Err(b"its authority does not delegate to the merge job");
    }
    // Both the change and its merge job need a place under the holder.
    if context.tasks_left <= 1 {
        return Err(b"lifetime task capacity");
    }
    if context.authority.delegation.depth <= 1 {
        return Err(b"delegation depth");
    }
    Ok(procedures::DelegationContext {
        project: context.project,
        requester: context.requester,
        deciding: false,
        authority: context.authority.clone(),
        numbers: context.numbers,
        tasks_left: context.tasks_left,
    })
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
    domain.catch_up_making.insert(number, target).expect("one admission per catch-up");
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
    let number = seed.number();
    let connector = domain.config.forge_connector;
    let holder = work_change::branch_holder(domain, env, &target.name).ok_or(b"holder unavailable".as_slice())?;
    let kind = if holder.executor == (tasks::Executor::Procedure { connector: core::RECURRING, code: core::GATHERING })
    {
        b"milestone ".as_slice()
    } else {
        b"goal "
    };
    let hex = super::commit_text(&commit);
    let words = concat(&[
        b"Catch ",
        kind,
        &super::decimal(target.holder),
        b" up from ",
        &target.base,
        b" at ",
        hex.get(..12).expect("commit has at least twelve digits"),
        b".",
    ]);
    let mut change = crate::ChangeCall::words(words, None);
    change.merge = Some(commit);
    let mut parameters = List::with_capacity(env.limits.tasks.parameters);
    let spec = b"change parameters do not fit".as_slice();
    for parameter in super::change_parameters(connector, target.repository, target.branch.clone()) {
        parameters.push(parameter).or(Err(spec))?;
    }
    parameters.push(tasks::Parameter::Number { name: 14, value: 2 }).or(Err(spec))?;
    super::add_change_options(&mut parameters, &change).or(Err(spec))?;
    let mut event = match seed.delegate(
        target.holder,
        context,
        connector,
        super::CHANGE_CODE,
        tasks::Spec {
            job: None,
            asks: false,
            words: change.words,
            parameters: parameters.into_boxed(),
            inputs: Box::new([]),
        },
        tasks::Contract::Change { connector, kind: 1, words: env.limits.tasks.result_bytes, choices: Box::new([]) },
    ) {
        Ok(event) => event,
        Err(why) => return Err(super::landing_route::refusal_words(Some(why))),
    };
    let batch = match &mut event {
        procedures::Up::MakeApplicationDelegate { batch, .. } => batch,
        procedures::Up::Seed { .. }
        | procedures::Up::SeedPerson { .. }
        | procedures::Up::Make { .. }
        | procedures::Up::Step { .. }
        | procedures::Up::Waits { .. }
        | procedures::Up::Wake { .. }
        | procedures::Up::Control { .. }
        | procedures::Up::MakePartyPerson(_)
        | procedures::Up::Repair(_) => unreachable!("the repair seed makes an application's delegate"),
    };
    let child = batch.first_mut().expect("one catch-up");
    let root = holder.root;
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
