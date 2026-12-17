//! Held-branch catch-up selection and its per-branch reads and makes.
use crate::change::{self, ChangeRefused};
use alloc::boxed::Box;
use forge::commit_text;
use forge::routing::{branch_what, change_parameters, decimal, hub_name};
use jig_domain_contract::procedures;
use jig_domain_contract::settings::Budgets;
use jig_domain_core as core;
use jig_domain_core_vocabulary::tasks;
use skein_forge::api::{Commit, Read, Repository};
use skein_lib::{Env, List, Map, Queue, Token, bytes::concat};
use temper_engine_domain_boundary::{ChangeCall, routing::Work};
use temper_engine_domain_forge as forge;
use temper_engine_domain_limits::Limits;
use temper_engine_domain_translate::CHANGE_CODE;
use temper_engine_domain_ways::work::change::change_text;
use temper_protocol_temper_dir as dir;
use temper_protocol_ways::{CatchUp, read_change};
#[derive(Hash, Debug)]
pub struct Target {
    pub name: forge::Name,
    pub holder: u64,
    pub repository: Repository,
    pub branch: Box<[u8]>,
    pub base: Box<[u8]>,
}

#[derive(Hash, Debug)]
pub struct Reading {
    pub target: Target,
    pub again: bool,
}

/// Every recorded landing comes through the log, including the members of a train.

#[derive(Hash, Debug)]
pub struct Flights {
    making: Map<u64, Target>,
    reading: Map<Token, Reading>,
}
impl Default for Flights {
    fn default() -> Self {
        Self { making: Map::uncapped(), reading: Map::uncapped() }
    }
}
impl Flights {
    pub fn made(&mut self, number: u64) -> Option<Target> {
        self.making.remove(&number)
    }
    pub fn read(&mut self, owner: &Token) -> Option<Reading> {
        self.reading.remove(owner)
    }
    pub fn making(&mut self, number: u64, target: Target) {
        self.making.insert(number, target).expect("one admission per catch-up");
    }
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.making.is_empty() && self.reading.is_empty()
    }
}

const NO_PARENT: &[u8] = b"the recipe lands into parent, but the parent holds no branch in this repository";
const BAD_CHANGE: ChangeRefused = ChangeRefused::Refusal(tasks::Refusal::Spec);

pub fn destination(
    forge: &forge::Domain,
    env: &Env<Limits>,
    parent: Option<u64>,
    repository: &forge::Repository,
    into: dir::Into,
) -> Result<Box<[u8]>, ChangeRefused> {
    match into {
        dir::Into::Base => Ok(repository.landing.clone()),
        dir::Into::Parent => {
            let Some(parent) = parent else { return Err(ChangeRefused::Words(NO_PARENT.into())) };
            change::held_goal_branch(forge, env, parent, repository)?.ok_or(ChangeRefused::Words(NO_PARENT.into()))
        }
    }
}

/// The holder's branch recipe, not the closer's
/// (temper/docs/design/domain/forge/branches-closer.md, 1).
#[must_use]
pub fn held_recipe(row: &tasks::RunContext) -> Option<&[u8]> {
    row.work_root?;
    let work = row.recipes.as_ref()?;
    let recipe = work.named(row.recipe.as_deref()?)?;
    change_text(&recipe.parameters, temper_engine_domain_ways::RECIPE_CHANGE)
}

pub fn held_destination(
    forge: &forge::Domain,
    env: &Env<Limits>,
    row: &tasks::RunContext,
    repository: &forge::Repository,
    text: &[u8],
) -> Result<Box<[u8]>, ChangeRefused> {
    let Ok(recipe) = read_change(text) else { return Err(BAD_CHANGE) };
    let parent = match row.requester {
        tasks::Party::Task(parent) => Some(parent),
        tasks::Party::Person(_) | tasks::Party::Deployment { .. } => None,
    };
    destination(forge, env, parent, repository, recipe.into)
}

/// Supply a goal hold's non-default base to the forge, including on restore.
/// A recipe may select the repository's landing branch (`None`); an unbound hold may not.
#[must_use]
pub fn goal_base(
    forge: &forge::Domain,
    env: &Env<Limits>,
    row: &tasks::RunContext,
    name: &forge::Name,
) -> Option<forge::GoalBase> {
    let Some(text) = held_recipe(row) else {
        return Some(forge::GoalBase::Refused(b"its holder has no branch recipe".as_slice().into()));
    };
    let repository = forge.repository(Repository { forge: name.forge, repository: name.repository })?;
    let base = match held_destination(forge, env, row, repository, text) {
        Ok(base) if base == repository.landing => return None,
        Ok(base) => base,
        Err(ChangeRefused::Refusal(_)) => {
            return Some(forge::GoalBase::Refused(b"its branch recipe has no valid base".as_slice().into()));
        }
        Err(ChangeRefused::Words(words)) => return Some(forge::GoalBase::Refused(words)),
    };
    let what = branch_what(&base, env.limits.forge.name_bytes).expect("validated parent branch");
    Some(forge::GoalBase::Parent(forge::Name { forge: name.forge, repository: name.repository, what }))
}

/// A held goal branch's context comes from the resource notices, including recipe moves.
pub(crate) fn branch_holder<'a>(
    forge: &'a forge::Domain,
    connector: u16,
    env: &Env<Limits>,
    name: &forge::Name,
) -> Option<&'a tasks::RunContext> {
    let resource = hub_name(connector, name, &env.limits.tasks)?;
    forge.resource_holder_context(&resource)
}

#[must_use]
pub fn is_catch_up(connector: u16, row: &tasks::TaskRecord) -> bool {
    if !row.application_delegate || row.executor() != (tasks::Executor::Procedure { connector, code: CHANGE_CODE }) {
        return false;
    }
    change_text(&row.spec.parameters, 16).is_some()
}

#[must_use]
pub fn target(
    flights: &Flights,
    forge: &forge::Domain,
    connector: u16,
    stopping: bool,
    env: &Env<Limits>,
    name: forge::Name,
) -> Option<Target> {
    if stopping {
        return None;
    }
    for (_, pending) in &flights.making {
        if pending.name == name {
            return None;
        }
    }
    let hold = forge.hold(&name)?;
    let task = hold.task;
    let holder = branch_holder(forge, connector, env, &name)?;
    if let tasks::Phase::Ended(_) = holder.phase {
        return None;
    }
    if holder.closer.is_some() {
        return None;
    }
    let text = held_recipe(holder)?;
    let change = read_change(text).ok()?;
    if change.catch_up != CatchUp::AfterEachLanding {
        return None;
    }
    let repository = Repository { forge: name.forge, repository: name.repository };
    let parent = match holder.requester {
        tasks::Party::Task(task) => Some(task),
        tasks::Party::Person(_) | tasks::Party::Deployment { .. } => None,
    };
    let base = destination(forge, env, parent, forge.repository(repository)?, change.into).ok()?;
    let branch = forge.made_branch(&name, &env.limits.forge)?;
    if let Some(tip) = hold.caught_up {
        // A holder snapshot is refreshed on branch and recipe notices, not
        // on every delegate. The forge records the attempted tip on its hold
        // and keeps the accepted change and its procedure context separately.
        for number in forge.changes_for(repository, env.limits.forge.changes) {
            if let Some(context) = forge.procedure_context(number)
                && context.requester == tasks::Party::Task(task)
                && let Some(row) = forge.change(number)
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
pub fn read(flights: &mut Flights, next_owner: &mut u64, work: &mut Queue<Work>, target: Target) {
    let mut pending = None;
    for (owner, reading) in &flights.reading {
        if reading.target.name == target.name {
            pending = Some(*owner);
            break;
        }
    }
    if let Some(owner) = pending {
        flights.reading.get_mut(&owner).expect("pending catch-up read").again = true;
        return;
    }
    let Some(serial) = next_owner.checked_add(1) else { return };
    let Some(owner) = forge::root_read(serial) else { return };
    *next_owner = serial;
    work.push(Work::Forge(forge::Event::Client(skein_forge_client::Event::Read {
        owner,
        repository: target.repository,
        read: Read::Branch { branch: target.base.clone() },
    })));
    flights.reading.insert(owner, Reading { target, again: false }).expect("one read per held branch");
}

pub fn prepare(
    forge: &forge::Domain,
    connector: u16,
    merge_job: bool,
    env: &Env<Limits>,
    target: &Target,
) -> Result<procedures::DelegationContext, &'static [u8]> {
    if !merge_job {
        return Err(b"the engine declares no merge job kind");
    }
    let holder = branch_holder(forge, connector, env, &target.name).ok_or(b"holder unavailable".as_slice())?;
    let context = holder.handed_down.as_ref().ok_or(b"holder unavailable".as_slice())?;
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
    Ok(context.clone())
}

#[expect(clippy::too_many_arguments, reason = "the draft binds the target, commit, seed and current enforcement")]
pub fn draft(
    forge: &forge::Domain,
    connector: u16,
    env: &Env<Limits>,
    target: &Target,
    commit: Commit,
    context: &procedures::DelegationContext,
    seed: procedures::RepairSeed,
    budgets: Budgets,
) -> Result<(procedures::Up, u64, u64), &'static [u8]> {
    let number = seed.number();
    let holder = branch_holder(forge, connector, env, &target.name).ok_or(b"holder unavailable".as_slice())?;
    let kind = if holder.executor == (tasks::Executor::Procedure { connector: core::RECURRING, code: core::GATHERING })
    {
        b"milestone ".as_slice()
    } else {
        b"goal "
    };
    let hex = commit_text(&commit);
    let words = concat(&[
        b"Catch ",
        kind,
        &decimal(target.holder),
        b" up from ",
        &target.base,
        b" at ",
        hex.get(..12).expect("commit has at least twelve digits"),
        b".",
    ]);
    let mut change = ChangeCall::words(words, None);
    change.merge = Some(commit);
    let mut parameters = List::with_capacity(env.limits.tasks.parameters);
    let spec = b"change parameters do not fit".as_slice();
    for parameter in change_parameters(connector, target.repository, target.branch.clone()) {
        parameters.push(parameter).or(Err(spec))?;
    }
    parameters.push(tasks::Parameter::Number { name: 14, value: 2 }).or(Err(spec))?;
    change::add_change_options(&mut parameters, &change).or(Err(spec))?;
    let repository = forge.repository(target.repository).ok_or(b"catch-up repository is not adopted".as_slice())?;
    let result_kind =
        temper_engine_domain_translate::change_plan::change_result_kind(forge, repository, &target.branch, None);
    let event = match seed.delegate(
        target.holder,
        context,
        connector,
        CHANGE_CODE,
        tasks::Spec {
            job: None,
            asks: false,
            words: change.words,
            parameters: parameters.into_boxed(),
            inputs: Box::new([]),
        },
        tasks::Contract::Change {
            connector,
            kind: result_kind,
            words: env.limits.tasks.result_bytes,
            choices: Box::new([]),
        },
        budgets,
    ) {
        Ok(event) => event,
        Err(why) => return Err(crate::landing::refusal_words(Some(why))),
    };
    Ok((event, number, holder.root))
}

#[cfg(test)]
mod tests {
    use super::*;
    use temper_engine_domain_ways::RECIPE_CHANGE;
    use temper_engine_step_kit::goal_hold;

    const TEXT: &[u8] = b"held branch change text";

    fn holder() -> tasks::RunContext {
        goal_hold::holder(Box::new([tasks::Parameter::Bytes { name: RECIPE_CHANGE, value: TEXT.into() }]))
    }

    #[test]
    fn catch_up_reads_the_holders_bound_branch_recipe() {
        assert_eq!(held_recipe(&holder()), Some(TEXT));
    }

    #[test]
    fn a_missing_work_binding_supplies_no_catch_up_recipe() {
        let mut no_work = holder();
        no_work.work_root = None;
        let mut no_recipe = holder();
        no_recipe.recipe = None;
        for row in [no_work, no_recipe, goal_hold::holder(Box::new([]))] {
            assert_eq!(held_recipe(&row), None);
        }
    }
}
