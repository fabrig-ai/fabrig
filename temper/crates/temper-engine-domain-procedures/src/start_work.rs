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
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "tests build fixtures and compare texts with iterators, strings and vectors"
)]
mod tests {
    use super::{Edge, check_fields, edges, role_starts, rooms};
    use crate::change::ChangeRefused;
    use alloc::string::String;
    use jig_domain_contract::recipes::Edge as RecipeEdge;
    use jig_domain_core::ToolFamilies;
    use jig_domain_core_vocabulary::tasks;
    use temper_engine_domain_boundary::{ChangeCall, RoleWork, StartCall};
    use temper_engine_domain_translate::CHANGE_CODE;
    use temper_engine_domain_ways::work::offers::StartExecutor;
    use temper_engine_step_kit::goal_hold;

    const FORGE: u16 = 1;
    const ASK: &str = "; the standing role asks its person to decide or start the work";

    fn start(recipe: Option<&str>) -> StartCall {
        let call = ChangeCall {
            recipe: recipe.map(|name| Box::from(name.as_bytes())),
            ..ChangeCall::words(b"Read the examples".as_slice().into(), None)
        };
        StartCall { wake_mark: false, call, advisor: None, agree: None }
    }

    fn naming(work: RoleWork) -> StartCall {
        StartCall { call: ChangeCall { work, ..start(None).call }, ..start(None) }
    }

    fn way(name: &str) -> RoleWork {
        RoleWork { way: Some(name.as_bytes().into()), ..RoleWork::default() }
    }

    fn refused(refused: ChangeRefused) -> String {
        match refused {
            ChangeRefused::Words(words) => String::from_utf8_lossy(&words).into_owned(),
            ChangeRefused::Refusal(why) => alloc::format!("{why:?}"),
        }
    }

    /// A standing role: its words are its grant, and its caller may start the control family.
    fn role(words: &str) -> tasks::RunContext {
        let mut row = goal_hold::holder(Box::new([]));
        row.ended_by = tasks::EndedBy::Standing;
        row.recipe = None;
        row.recipes = None;
        row.spec.words = words.as_bytes().into();
        row.authority.tools = tasks::Tools(ToolFamilies::JIG.control.0);
        row
    }

    #[test]
    fn a_roles_start_names_its_grant_before_anything_else_it_asked() {
        let grant = "Watch\n\nWays: goal, change\nMay set: ci, priority, deadline, producer\n";
        let into = RoleWork { into: Some(812), ..RoleWork::default() };
        let mut producer = start(None);
        producer.call.producer = Some(2);
        let control = tasks::Tools(ToolFamilies::JIG.control.0);
        for (what, words, tools, batch, expected) in [
            ("a granted way", grant, control, vec![naming(way("goal")), start(None)], Ok(2)),
            ("a producer the grant gives", grant, control, vec![producer.clone()], Ok(1)),
            (
                "a producer without the control family",
                grant,
                tasks::Tools(0),
                vec![producer],
                Err("start's plan members require the control family".to_owned()),
            ),
            (
                "a way and no grant",
                "Watch without a grant",
                control,
                vec![naming(way("goal"))],
                Err(alloc::format!("way: this standing role has no grant{ASK}")),
            ),
            (
                "values and no grant",
                "Watch without a grant",
                control,
                vec![
                    naming(RoleWork { priority: Some(17), ..RoleWork::default() }),
                    naming(RoleWork { ci: Some(true), ..RoleWork::default() }),
                    naming(RoleWork { deadline: Some(skein_lib::Duration::from_secs(300)), ..RoleWork::default() }),
                ],
                Err(alloc::format!("priority: the grant does not give this value{ASK}")),
            ),
            (
                "a value the grant lacks",
                "Watch\n\nWays: goal\nMay set: priority\n",
                control,
                vec![naming(RoleWork { ci: Some(false), ..way("goal") })],
                Err(alloc::format!("ci: the grant does not give this value{ASK}")),
            ),
            (
                "work added to another's is its person's",
                grant,
                control,
                vec![naming(into)],
                Err("into: adding to task 812's work is its person's; ask your person to add it with `temper ctl work start --into 812`".to_owned()),
            ),
            (
                "a recipe: a role is in no work",
                grant,
                control,
                vec![start(Some("fix"))],
                Err(alloc::format!("recipe: a standing role is in no work; omit recipe and use way{ASK}")),
            ),
            (
                "an advisor: a role is in no work",
                grant,
                control,
                vec![StartCall { advisor: Some(true), ..start(None) }],
                Err(alloc::format!("advisor: a standing role is in no work; omit advisor and use way{ASK}")),
            ),
            (
                "an agreement: a role is in no work",
                grant,
                control,
                vec![StartCall { agree: Some(true), ..start(None) }],
                Err(alloc::format!("agree: a standing role is in no work; omit agree and use way{ASK}")),
            ),
            (
                "a grant that does not read: where",
                "Watch\n\nMay set: ci\n",
                control,
                vec![start(None)],
                Err(alloc::format!("line 3: `May set:` needs a `Ways:` line{ASK}")),
            ),
        ] {
            let row = role(words);
            let mut context = crate::delegates::delegation(&row);
            context.authority.tools = tools;
            let got = role_starts(&row, &context, batch.into_boxed_slice()).map(|starts| starts.changes.len());
            assert_eq!(got.map_err(refused), expected, "{what}");
        }
    }

    /// A task of the work `nest`: `outer` can start its named delegates, not the separate recipe `build`.
    fn member(recipe: Option<&str>, delegates: &[&str]) -> tasks::RunContext {
        let mut row = goal_hold::holder(Box::new([]));
        let held = row.recipes.as_ref().expect("recipes").recipes[0].clone();
        let template = held.template.clone();
        let edit = |name: &str, executor: tasks::RecipeExecutor, edges: &[&str]| {
            let mut recipe = held.clone();
            recipe.name = name.as_bytes().into();
            recipe.template = tasks::RecipeTemplate { executor, ..template.clone() };
            recipe.delegates =
                edges.iter().map(|name| RecipeEdge { recipe: name.as_bytes().into(), at_most: None }).collect();
            recipe
        };
        let agent = || tasks::RecipeExecutor::Agent(tasks::RecipeCharter::Deployment(5));
        let work = row.recipes.as_mut().expect("recipes");
        let recipes = [
            edit("outer", agent(), delegates),
            edit("fix", tasks::RecipeExecutor::Procedure { connector: FORGE, code: CHANGE_CODE }, &[]),
            edit("survey", agent(), &[]),
            edit("ask", tasks::RecipeExecutor::Person(tasks::PersonAddress::Person(1)), &[]),
            edit("build", agent(), &[]),
        ];
        work.name = b"nest".as_slice().into();
        work.recipes = Box::new(recipes);
        row.recipe = recipe.map(|name| Box::from(name.as_bytes()));
        row
    }

    #[test]
    fn a_works_start_resolves_every_held_edge_before_it_admits_the_batch() {
        let ambiguity = "in way `nest`, name one of the recipes this task can start: fix, survey";
        let mut wrong = start(Some("survey"));
        wrong.call.producer = Some(1);
        let control = tasks::Tools(ToolFamilies::JIG.control.0);
        let outer = member(Some("outer"), &["fix", "survey"]);
        let mut untracked = member(Some("outer"), &["fix", "survey"]);
        untracked.tracked = None;
        let only_fix = member(Some("outer"), &["fix"]);
        let mut chat = only_fix.clone();
        chat.recipes.as_mut().expect("recipes").name = b"chat".as_slice().into();
        let mut plain = member(None, &[]);
        plain.recipes = None;
        plain.work_root = None;
        let advisor = |call: StartCall| StartCall { advisor: Some(true), ..call };
        let mut with_repository = advisor(start(None));
        with_repository.call.repository = Some(b"org/repo".as_slice().into());
        for (what, task, tools, batch, expected) in [
            ("no recipe where two are edges", &outer, control, vec![start(None)], Err(ambiguity.to_owned())),
            ("a name that is no recipe", &outer, control, vec![start(Some("missing"))], Err(ambiguity.to_owned())),
            (
                "a recorded recipe outside the only held edge",
                &only_fix,
                control,
                vec![start(Some("build"))],
                Err("in way `nest`, name one of the recipes this task can start: fix".to_owned()),
            ),
            (
                "a producer on an agent",
                &outer,
                control,
                vec![start(Some("fix")), wrong],
                Err("producer: recipe `survey` is an agent; only a change takes producer".to_owned()),
            ),
            (
                "an agreement on a change",
                &outer,
                control,
                vec![StartCall { agree: Some(true), ..start(Some("fix")) }],
                Err("agree: recipe `fix` is a change; only an agent takes agree".to_owned()),
            ),
            (
                "a way, which only a person names",
                &outer,
                control,
                vec![naming(way("change"))],
                Err("way: a standing role starts a way with this member; a person starts one with temper ctl"
                    .to_owned()),
            ),
            (
                "an advisor that names a recipe",
                &outer,
                control,
                vec![advisor(start(Some("survey")))],
                Err("an advisor is a leaf: omit recipe".to_owned()),
            ),
            (
                "an advisor that agrees",
                &outer,
                control,
                vec![StartCall { agree: Some(true), ..advisor(start(None)) }],
                Err("an advisor agrees nothing: set agree or advisor, not both".to_owned()),
            ),
            (
                "an advisor of an untracked task",
                &untracked,
                control,
                vec![advisor(start(None))],
                Err("advisor: only a tracked task may ask for an advisor".to_owned()),
            ),
            (
                "an advisor with more than words",
                &outer,
                control,
                vec![with_repository],
                Err("repository: an advisor is a leaf; omit repository".to_owned()),
            ),
            (
                "a chat's copy recipe is no work",
                &chat,
                control,
                vec![start(None)],
                Err("start: this task is no standing role and has no work with a way".to_owned()),
            ),
            (
                "a plain task has no way",
                &plain,
                control,
                vec![start(None)],
                Err("start: this task is no standing role and has no work with a way".to_owned()),
            ),
        ] {
            assert_eq!(picked(task, tools, &batch).map(|_| ()), expected, "{what}");
        }
    }

    #[test]
    fn a_way_that_starts_with_an_agent_refuses_the_members_only_a_change_takes() {
        let file = temper_protocol_ways::stock_ways().iter().find(|file| file.name == b"goal").expect("stock goal");
        let goal = temper_protocol_ways::read_way(file.name, file.text).expect("stock goal reads");
        let base = || ChangeCall::words(b"Read the examples".as_slice().into(), None);
        for (what, call, start, expected) in [
            ("words alone", base(), true, None),
            ("a producer", ChangeCall { producer: Some(2), ..base() }, true, Some(("producer", "a producer"))),
            ("an llm choice", ChangeCall { llm_present: true, ..base() }, true, Some(("llm", "LLM roles"))),
            (
                "a landing",
                ChangeCall { landing: Some(temper_engine_domain_boundary::ChangeLanding::Goal), ..base() },
                true,
                Some(("landing", "a landing branch")),
            ),
            (
                "a source branch",
                ChangeCall { branch: Some(temper_engine_domain_boundary::ChangeBranch::Mine), ..base() },
                true,
                Some(("branch", "a source branch")),
            ),
            ("a merge", ChangeCall { merge: Some([1; 32]), ..base() }, true, Some(("merge", "a merge"))),
            (
                "a repair commit",
                ChangeCall { repairs: Some([2; 32]), ..base() },
                true,
                Some(("repairs", "a repair commit")),
            ),
            (
                "the producer before the llm choice",
                ChangeCall { producer: Some(1), llm_present: true, ..base() },
                true,
                Some(("producer", "a producer")),
            ),
            ("an empty plan named", ChangeCall { after_present: true, ..base() }, true, Some(("after", "after"))),
            ("a plan of a start only", ChangeCall { after_present: true, ..base() }, false, None),
        ] {
            let got = check_fields(&call, &goal, StartExecutor::Agent, start).err().map(refused);
            let expected = expected.map(|(key, value)| {
                alloc::format!("{key}: way `goal` starts with an agent; only a change takes {value}{ASK}")
            });
            assert_eq!(got, expected, "{what}");
        }
    }

    /// The edges the start picks, in call order, or its refusal.
    fn picked(task: &tasks::RunContext, tools: tasks::Tools, batch: &[StartCall]) -> Result<Vec<&'static str>, String> {
        let got = edges(FORGE, task, tools, batch).map(|picked| {
            picked
                .iter()
                .map(|edge| match edge {
                    Edge::Advisor => "advisor",
                    Edge::Recipe { recipe, .. } => match recipe.name.as_ref() {
                        b"fix" => "fix",
                        b"survey" => "survey",
                        b"ask" => "ask",
                        b"build" => "build",
                        other => panic!("an unexpected recipe: {other:?}"),
                    },
                })
                .collect::<Vec<_>>()
        });
        got.map_err(refused)
    }

    #[test]
    fn a_works_start_picks_each_edge_in_call_order() {
        let control = tasks::Tools(ToolFamilies::JIG.control.0);
        let outer = member(Some("outer"), &["fix", "survey"]);
        let asks = member(Some("outer"), &["ask"]);
        let advisor = StartCall { advisor: Some(true), ..start(None) };
        for (what, task, batch, expected) in [
            (
                "each edge in call order",
                &outer,
                vec![start(Some("fix")), start(Some("survey")), advisor],
                vec!["fix", "survey", "advisor"],
            ),
            (
                "an agent edge may agree",
                &outer,
                vec![StartCall { agree: Some(true), ..start(Some("survey")) }],
                vec!["survey"],
            ),
            ("a person's recipe is the only edge", &asks, vec![start(None)], vec!["ask"]),
        ] {
            assert_eq!(picked(task, control, &batch), Ok(expected), "{what}");
        }
    }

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
