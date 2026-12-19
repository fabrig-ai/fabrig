//! Plan a start from a role's grant or the calling task's recorded edges.
use crate::change::{self as proc_change, ChangeRefused};
use crate::recipe_terms::{self, Binding, Setup};
use crate::work_members::{self, Inputs, Making};
use crate::work_tools;
use alloc::boxed::Box;
use jig_domain_contract::procedures::Delegate;
use jig_domain_contract::settings::Budgets;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{Decimal, Env, List, bytes};
use temper_engine_domain_boundary::{ChangeCall, ChangeLlm, StartCall};
use temper_engine_domain_forge as forge;
use temper_engine_domain_limits::Limits;
use temper_engine_domain_translate::CHANGE_CODE;
use temper_engine_domain_ways::work::change::change_text;
use temper_engine_domain_ways::work::offers::{StartExecutor, recipe_executor};
use temper_engine_domain_ways::work::{Delegates, Requester};
use temper_protocol_temper_dir as dir;

const BAD_SPEC: ChangeRefused = ChangeRefused::Refusal(tasks::Refusal::Spec);
const BAD_BATCH: ChangeRefused = ChangeRefused::Refusal(tasks::Refusal::Batch);

pub fn change_member(
    inputs: Inputs<'_>,
    env: &Env<Limits>,
    run: &tasks::RunContext,
    context: &tasks::DelegationContext,
    change: &ChangeCall,
    spend: u64,
    ignored: &mut List<Box<[u8]>>,
) -> Result<Delegate, ChangeRefused> {
    let task = run.task;
    let repository = match proc_change::change_repository(inputs.forge, context.project, change.repository.as_deref()) {
        Ok(repository) => repository,
        Err(why) => return Err(ChangeRefused::Refusal(why)),
    };
    proc_change::refuse_named_branch(&repository, change)?;
    let mut call = work_tools::creation(repository.project, change.words.clone());
    call.repository = Some(forge::DraftRepository { owner: repository.owner.clone(), name: repository.name.clone() });
    call.values.budget = Some(tasks::TemplateBudget::Amount(spend));
    let values = Making { call: &call, requester: Requester::Task(task), offer: None, caller: Some(context) };
    let mut member =
        match work_members::make(inputs, env.wall, run, change.recipe.as_deref(), values, Delegates::Change) {
            Ok(member) => member.delegate,
            Err(why) => return Err(work_tools::refused(why)),
        };
    let text = change_text(&member.spec.parameters, forge::WAY_CHANGE).ok_or(BAD_SPEC)?;
    let mut recipe = dir::read_change(text).or(Err(BAD_SPEC))?;
    let work = run.recipes.as_ref().expect("a member has a work binding");
    let revision = run.work_charters.unwrap_or(work.revision);
    let binding = Binding { project: context.project, way: &work.name, revision };
    let llm = recipe_terms::tool_values(
        inputs.forge,
        inputs.settings,
        inputs.models,
        binding,
        context,
        change,
        &mut recipe,
        ignored,
    )?;
    let text = if change.producer.is_some() {
        Some(dir::write_change(&recipe))
    } else {
        None // Keep the recipe parameter byte for byte.
    };
    let base = crate::catch_up::destination(inputs.forge, env, Some(task), &repository, recipe.into)?;
    let direct =
        if let Some(name) = &member.recipe { work.named(name).ok_or(BAD_SPEC)?.kinds.contains(&2) } else { true };
    let setup = Setup { task, context, change, repository: &repository, base, text, llm, direct };
    recipe_terms::prepare(inputs.forge, inputs.connector, env, &mut member, setup)?;
    Ok(member)
}

/// A standing role's starts, with marks in call order for the delegates it creates.
#[derive(Debug)]
pub struct RoleStarts {
    pub changes: Box<[ChangeCall]>,
    pub wake_marks: Box<[bool]>,
}

/// Restrict the role's spellings before choosing its way.
pub fn role_starts(
    task: &tasks::RunContext,
    context: &tasks::DelegationContext,
    batch: Box<[StartCall]>,
) -> Result<RoleStarts, ChangeRefused> {
    let grant = work_tools::grant(task)?;
    control(context.authority.tools, batch.as_ref())?;
    let count = u32::try_from(batch.len()).or(Err(BAD_BATCH))?;
    let mut changes = List::with_capacity(count);
    let mut wake_marks = List::with_capacity(count);
    for start in batch {
        let call = start.call;
        work_tools::check_grant(grant.as_ref(), &call.work, call.recipe.is_some(), Some(&call))?;
        if let Some(into) = call.work.into {
            let into = Decimal::of(into);
            let number = into.as_bytes();
            return Err(ChangeRefused::Words(bytes::concat(&[
                b"into: adding to task ",
                number,
                b"'s work is its person's; ask your person to add it with `temper ctl work start --into ",
                number,
                b"`",
            ])));
        }
        for (named, field) in [(start.advisor.is_some(), b"advisor".as_slice()), (start.agree.is_some(), b"agree")] {
            if named {
                return Err(work_tools::ask_person(&[
                    field,
                    b": a standing role is in no work; omit ",
                    field,
                    b" and use way",
                ]));
            }
        }
        changes.push(call).expect("one call per start");
        wake_marks.push(start.wake_mark).expect("one mark per start");
    }
    Ok(RoleStarts { changes: changes.into_boxed(), wake_marks: wake_marks.into_boxed() })
}

fn control(tools: tasks::Tools, batch: &[StartCall]) -> Result<(), ChangeRefused> {
    if tools.0 & jig_domain_contract::settings::ToolFamilies::JIG.control.0 != 0 {
        return Ok(());
    }
    for start in batch {
        let call = &start.call;
        if call.name.is_some() || change_only(start).is_some() {
            return Err(ChangeRefused::Words(b"start's plan members require the control family".as_slice().into()));
        }
    }
    Ok(())
}

fn change_only(start: &StartCall) -> Option<&'static [u8]> {
    let call = &start.call;
    for (named, field) in [
        (call.after_present || !call.after.is_empty(), b"after".as_slice()),
        (call.merge.is_some(), b"merge"),
        (call.repairs.is_some(), b"repairs"),
        (call.producer.is_some(), b"producer"),
        (call.llm_present || call.llm != ChangeLlm::default(), b"llm"),
    ] {
        if named {
            return Some(field);
        }
    }
    None
}

pub fn spend(
    settings: &temper_engine_domain_settings::work::WorkSettings,
    context: &tasks::DelegationContext,
    count: u32,
    budgets: Budgets,
) -> Result<u64, ChangeRefused> {
    let spend = proc_change::change_batch_spend(context, count, budgets)?;
    if budgets == Budgets::On && spend <= settings.minimum_spend() {
        return Err(ChangeRefused::Refusal(tasks::Refusal::Funding));
    }
    Ok(spend)
}

#[derive(Debug)]
pub enum Edge<'a> {
    Advisor,
    Recipe { recipes: &'a tasks::Recipes, recipe: &'a tasks::Recipe, executor: StartExecutor },
}

pub fn edges<'a>(
    connector: u16,
    task: &'a tasks::RunContext,
    tools: tasks::Tools,
    batch: &[StartCall],
) -> Result<Box<[Edge<'a>]>, ChangeRefused> {
    let Some(recipes) = work_tools::work_recipes(task) else {
        return Err(ChangeRefused::Words(
            b"start: this task is no standing role and has no work with a way".as_slice().into(),
        ));
    };
    control(tools, batch)?;
    let mut picked = List::with_capacity(u32::try_from(batch.len()).or(Err(BAD_BATCH))?);
    for start in batch {
        let call = &start.call;
        work_tools::outside(&call.work)?;
        let edge = if start.advisor == Some(true) {
            if call.recipe.is_some() {
                return Err(ChangeRefused::Words(b"an advisor is a leaf: omit recipe".as_slice().into()));
            }
            if start.agree == Some(true) {
                return Err(ChangeRefused::Words(
                    b"an advisor agrees nothing: set agree or advisor, not both".as_slice().into(),
                ));
            }
            if task.tracked.is_none() {
                return Err(ChangeRefused::Words(
                    b"advisor: only a tracked task may ask for an advisor".as_slice().into(),
                ));
            }
            if let Some(field) = other_than_words(start) {
                return Err(ChangeRefused::Words(bytes::concat(&[field, b": an advisor is a leaf; omit ", field])));
            }
            Edge::Advisor
        } else {
            let recipe = match work_members::edge(connector, task, recipes, call.recipe.as_deref(), Delegates::Any) {
                Ok(edge) => edge,
                Err(why) => return Err(work_tools::refused(why)),
            };
            let executor = recipe_executor(recipe, connector, CHANGE_CODE);
            check_executor(start, recipe, executor)?;
            if let Some(words) = proc_change::change_refusal(task) {
                return Err(ChangeRefused::Words(words));
            }
            Edge::Recipe { recipes, recipe, executor }
        };
        picked.push(edge).expect("one edge per start");
    }
    Ok(picked.into_boxed())
}

fn other_than_words(start: &StartCall) -> Option<&'static [u8]> {
    if start.call.repository.is_some() { Some(b"repository") } else { change_only(start) }
}

fn check_executor(start: &StartCall, recipe: &tasks::Recipe, executor: StartExecutor) -> Result<(), ChangeRefused> {
    let fault = if start.agree.is_some() && executor != StartExecutor::Agent {
        Some((b"agree".as_slice(), b"an agent".as_slice()))
    } else if executor != StartExecutor::Change
        && let Some(field) = other_than_words(start)
    {
        Some((field, b"a change".as_slice()))
    } else {
        None
    };
    if let Some((field, only)) = fault {
        return Err(ChangeRefused::Words(bytes::concat(&[
            field,
            b": recipe `",
            &recipe.name,
            b"` is ",
            executor.subject(),
            b"; only ",
            only,
            b" takes ",
            field,
        ])));
    }
    Ok(())
}

pub fn recipe_member(
    inputs: Inputs<'_>,
    wall: skein_lib::Wall,
    caller: &tasks::RunContext,
    context: &tasks::DelegationContext,
    start: &StartCall,
    (recipes, recipe): (&tasks::Recipes, &tasks::Recipe),
    spend: u64,
) -> Result<Delegate, ChangeRefused> {
    let mut call = work_tools::creation(context.project, start.call.words.clone());
    let agree = start.agree == Some(true);
    if agree {
        call.words = bytes::concat(&[&call.words, b"\n\n", temper_client_protocol_wire::GOAL_AGREED]);
    }
    call.values.budget = Some(tasks::TemplateBudget::Amount(spend));
    let values = Making { call: &call, requester: Requester::Task(caller.task), offer: None, caller: Some(context) };
    let mut member = match work_members::fill(inputs, wall, values, Some(caller), recipes, recipe) {
        Ok(member) => member.delegate,
        Err(why) => return Err(work_tools::refused(why)),
    };
    member = work_tools::task_member(member, spend);
    member.spec.asks = agree;
    Ok(member)
}

/// One caller's task room is divided across the batch. A change needs room for a producer.
pub fn rooms(tasks_left: u32, changes: &[bool], cap: u32) -> Result<Box<[u32]>, ChangeRefused> {
    let count = u32::try_from(changes.len()).or(Err(BAD_BATCH))?;
    if count == 0 {
        return Err(BAD_BATCH);
    }
    let mut room = List::with_capacity(count);
    if tasks_left == 0 {
        for _ in changes {
            room.push(0).expect("one share per start");
        }
        return Ok(room.into_boxed());
    }
    let tree = ChangeRefused::Refusal(tasks::Refusal::Tree);
    let mut left = tasks_left.checked_sub(count).ok_or(tree)?;
    for &change in changes {
        let need = u32::from(change);
        left = left.checked_sub(need).ok_or(ChangeRefused::Refusal(tasks::Refusal::Tree))?;
        room.push(need).expect("one share per start");
    }
    // Divide the surplus, redistributing any a change's policy cannot use.
    let mut room = room.into_boxed();
    let mut active = count;
    for _ in 0..=count {
        if left == 0 || active == 0 {
            break;
        }
        let share = left.checked_div(active).expect("nonempty share").max(1);
        active = 0;
        for (room, &change) in room.iter_mut().zip(changes) {
            let cap = if change { cap } else { u32::MAX };
            let give = cap.saturating_sub(*room).min(share).min(left);
            *room = room.saturating_add(give);
            left = left.saturating_sub(give);
            if *room < cap {
                active = active.saturating_add(1);
            }
        }
    }
    Ok(room)
}

pub fn check_fields(
    change: &ChangeCall,
    way: &dir::Way,
    executor: StartExecutor,
    start: bool,
) -> Result<(), ChangeRefused> {
    for (given, key, value) in [
        (change.producer.is_some(), b"producer".as_slice(), b"a producer".as_slice()),
        (change.llm_present || change.llm != ChangeLlm::default(), b"llm", b"LLM roles"),
        (change.landing.is_some(), b"landing", b"a landing branch"),
        (change.branch.is_some(), b"branch", b"a source branch"),
        (change.merge.is_some(), b"merge", b"a merge"),
        (change.repairs.is_some(), b"repairs", b"a repair commit"),
        (start && (change.after_present || !change.after.is_empty()), b"after", b"after"),
    ] {
        if given {
            return Err(work_tools::ask_person(&[
                key,
                b": way `",
                &way.name,
                b"` starts with ",
                executor.subject(),
                b"; only a change takes ",
                value,
            ]));
        }
    }
    Ok(())
}

pub fn named_repository(name: &[u8]) -> Result<forge::DraftRepository, ChangeRefused> {
    let at = bytes::find(name, b"/").ok_or(ChangeRefused::Refusal(tasks::Refusal::Unknown))?;
    let (owner, tail) = name.split_at_checked(at).expect("found separator");
    let repository = tail.strip_prefix(b"/").expect("separator at split");
    Ok(forge::DraftRepository { owner: owner.into(), name: repository.into() })
}

#[cfg(test)]
#[expect(clippy::disallowed_methods, reason = "tests compare shares with vectors")]
mod tests {
    use super::{ChangeRefused, rooms, tasks};

    #[test]
    fn a_pushed_diff_gives_the_work_the_room_above_the_changes_cap() {
        const CAP: u32 = 3;
        // The caller's room, the batch's members (a change or not) and the shares each gets, or None where the
        // tree has no room for them.
        for (left, changes, expected) in [
            // Ten leaves the change its cap of three and the work the five that remain.
            (10, [true, false].as_slice(), Some([3, 5].as_slice())),
            // The change needs a producer's room beside the work's own.
            (3, [true, false].as_slice(), Some([1, 0].as_slice())),
            (4, [true, false].as_slice(), Some([2, 0].as_slice())),
            // Without room for both roots the start is refused; with none counted nothing is shared.
            (1, [true, false].as_slice(), None),
            (2, [true, false].as_slice(), None),
            (0, [true, false].as_slice(), Some([0, 0].as_slice())),
        ] {
            let shared = match rooms(left, changes, CAP) {
                Ok(rooms) => Some(rooms.to_vec()),
                Err(ChangeRefused::Refusal(tasks::Refusal::Tree)) => None,
                Err(other) => panic!("the tree refusal or the shares: {other:?}"),
            };
            assert_eq!(shared, expected.map(<[u32]>::to_vec), "{left} tasks for {changes:?}");
        }
    }
}
