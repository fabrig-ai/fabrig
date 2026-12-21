//! Make a creation from a work's held recipe.
use crate::change::{ChangeRefused, OpenedInput};
use alloc::boxed::Box;
use jig_domain_core as core;
use jig_domain_core_vocabulary::authority::deadline_after;
use jig_domain_core_vocabulary::{Model, documents, people, tasks};
use skein_lib::{Decimal, Env, List, Wall, bytes};
use tasks::{Recipe, RecipeCharter, RecipeExecutor, Recipes};
use temper_engine_domain_boundary::StartWork as Start;
use temper_engine_domain_forge as forge;
use temper_engine_domain_limits::Limits;
use temper_engine_domain_settings::work::WorkSettings;
use temper_engine_domain_ways::work::{
    self, Delegates, MemberValues, budget, change_parameters, delegated, models, recipe_refusal,
};
use temper_engine_domain_ways::work::{Refusal, Requester, words};
use temper_engine_domain_ways::{RECIPE_CHANGE, Resolved, Unresolved};
pub use work::Member;
use work::change::change_text;
use work::offers::{StartExecutor, recipe_executor};

#[derive(Clone, Copy, Debug)]
pub struct Inputs<'a> {
    pub forge: &'a forge::Domain,
    pub settings: &'a WorkSettings,
    pub models: &'a [Model],
    pub model_offer: &'a [documents::Offered],
    pub connector: u16,
}

impl<'a> Inputs<'a> {
    #[must_use]
    pub fn with_model_offer(mut self, project: Option<&'a documents::FrameProjectRole>) -> Self {
        if let Some(project) = project {
            self.model_offer = project.offer.as_slice();
        }
        self
    }
}

pub type CreatingOffer = Result<jig_domain_core_vocabulary::authority::Authority, people::Refusal>;

/// Fill a child from the caller's held edge, never from the project's newest files.
/// Jig still checks the edge, its lifetime count, and the creation's authority.
#[derive(Debug)]
pub struct Making<'a> {
    pub call: &'a Start,
    pub requester: Requester,
    pub offer: Option<&'a CreatingOffer>,
    pub caller: Option<&'a tasks::DelegationContext>,
}

pub fn make(
    inputs: Inputs<'_>,
    wall: Wall,
    row: &tasks::RunContext,
    recipe: Option<&[u8]>,
    values: Making<'_>,
    executor: Delegates,
) -> Result<Member, Refusal> {
    if row.project != values.call.project {
        return Err(Refusal::Core(people::Refusal::Unknown));
    }
    let Some(recipes) = crate::work_tools::work_recipes(row) else {
        let tool: &[u8] = match executor {
            Delegates::Any => b"start",
            Delegates::Agent => b"goal",
            Delegates::Change => b"change",
        };
        return Err(Refusal::Words(crate::work_tools::outside_work(inputs, row.project, tool)));
    };
    let recipe = edge(inputs.connector, row, recipes, recipe, executor)?;
    fill(inputs, wall, values, Some(row), recipes, recipe)
}

pub(crate) fn edge<'a>(
    connector: u16,
    row: &tasks::RunContext,
    recipes: &'a Recipes,
    recipe: Option<&[u8]>,
    executor: Delegates,
) -> Result<&'a Recipe, Refusal> {
    let Some(from) = row.recipe.as_deref() else {
        return Err(recipe_refusal(&recipes.name, &[]));
    };
    let from = recipes.named(from).expect("a live task's recipe is kept");
    delegated(connector, temper_engine_domain_translate::CHANGE_CODE, recipes, from, recipe, executor)
}

pub fn gather(inputs: Inputs<'_>, wall: Wall, row: &tasks::RunContext, values: Making<'_>) -> Result<Member, Refusal> {
    if row.project != values.call.project {
        return Err(Refusal::Core(people::Refusal::Unknown));
    }
    let Some(recipes) = row.recipes.as_deref() else {
        return Err(Refusal::Words(bytes::concat(&[
            b"--into: task ",
            Decimal::of(row.task).as_bytes(),
            b" has no way",
        ])));
    };
    if row.work_root != Some(row.task) {
        return Err(words(b"--into: name the work's root task"));
    }
    let from =
        recipes.named(row.recipe.as_deref().expect("a work root has a recipe")).expect("the root recipe is kept");
    let Some(gathers) = &from.gathers else {
        let executor = recipe_executor(from, inputs.connector, temper_engine_domain_translate::CHANGE_CODE);
        return Err(Refusal::Words(bytes::concat(&[
            b"--into: way `",
            &recipes.name,
            b"` starts with ",
            executor.subject(),
            b"; --into needs a gathering",
        ])));
    };
    let recipe = recipes.named(gathers).expect("the gathered recipe is kept");
    if values.call.from.is_some() {
        return Err(words(b"--into adds gathered work: leave out --from"));
    }
    check_inputs(inputs.connector, &recipes.name, recipe, values.call)?;
    fill(inputs, wall, values, Some(row), recipes, recipe)
}

pub fn check_inputs(connector: u16, way: &[u8], recipe: &Recipe, call: &Start) -> Result<(), Refusal> {
    let executor = recipe_executor(recipe, connector, temper_engine_domain_translate::CHANGE_CODE);
    if call.repository.is_some() && !takes_repository(connector, recipe) {
        return Err(Refusal::Words(bytes::concat(&[
            b"--repository: way `",
            way,
            b"` starts with ",
            executor.subject(),
            b", which holds no branch and makes no change",
        ])));
    }
    if call.values.priority.is_some() && executor != StartExecutor::Change && recipe.template.tracked.is_none() {
        return Err(Refusal::Words(bytes::concat(&[
            b"--priority: `",
            &recipe.name,
            b"`, the start of way `",
            way,
            b"`, isn't tracked; only tracked work has a priority",
        ])));
    }
    Ok(())
}

#[must_use]
pub fn takes_repository(connector: u16, recipe: &Recipe) -> bool {
    recipe_executor(recipe, connector, temper_engine_domain_translate::CHANGE_CODE) == StartExecutor::Change
        || recipe.template.resources.contains(&people::Symbol { connector, symbol: forge::GOAL_BRANCH_SYMBOL })
}

pub fn fill(
    inputs: Inputs<'_>,
    wall: Wall,
    values: Making<'_>,
    parent: Option<&tasks::RunContext>,
    recipes: &Recipes,
    recipe: &Recipe,
) -> Result<Member, Refusal> {
    fill_with_parameters(inputs, wall, values, parent, recipes, recipe, None)
}

/// A handed change supplies its already resolved repository, destination and source parameters.
pub fn fill_with_parameters(
    inputs: Inputs<'_>,
    wall: Wall,
    values: Making<'_>,
    parent: Option<&tasks::RunContext>,
    recipes: &Recipes,
    recipe: &Recipe,
    prepared: Option<Box<[tasks::Parameter]>>,
) -> Result<Member, Refusal> {
    let Making { call, requester, .. } = values;
    if holds_copy(inputs.connector, recipe)
        && let Err(reason) = temper_engine_domain_translate::copy_home(inputs.forge, call.project)
    {
        return Err(words(reason));
    }
    let charter = recipe.charter_ref(&recipes.name);
    let charter_revision = match parent {
        Some(task) => task.work_charters.unwrap_or(recipes.revision),
        None => recipes.revision,
    };
    let executor = executor(inputs, call.project, charter_revision, recipe, charter.as_ref())?;
    let (authority, budget, deadline_task) = authority(&values, parent, recipe)?;
    let bound = authority.budget.deadline;
    let charter_settings =
        if let tasks::Executor::Agent { charter } = executor { inputs.settings.charter(charter) } else { None };
    let catalogue = inputs.models;
    let (llm, ignored) = if let Some(whole) = &call.values.llm {
        (Some(whole.clone()), Box::default())
    } else if let Some(charter) = charter_settings {
        models::start_recipe_choice(
            catalogue,
            charter,
            authority.models,
            models::recorded_models(recipe),
            call.llm.as_ref(),
        )
    } else if let tasks::Executor::Agent { .. } = executor {
        (None, Box::default())
    } else {
        (None, models::non_agent_flags(call.llm.as_ref()))
    };
    let (llm, ignored) = if let Some(flags) = &call.llm
        && let Some(account) = flags.account
    {
        models::start_account(
            (llm, ignored),
            charter_settings,
            catalogue,
            authority.models,
            inputs.model_offer,
            account,
        )
    } else {
        (llm, ignored)
    };
    let parameters = match prepared {
        Some(parameters) => parameters,
        None => parameters(inputs, recipes, recipe, call)?,
    };
    let mut member = work::fill(
        recipe,
        MemberValues { call, charter, executor, authority, budget, llm, ignored, parameters, first: parent.is_none() },
    );
    if executor
        == (tasks::Executor::Procedure {
            connector: inputs.connector,
            code: temper_engine_domain_translate::CHANGE_CODE,
        })
        && let tasks::Contract::Change { kind, .. } = &mut member.delegate.contract
    {
        *kind = temper_engine_domain_translate::change_plan::recipe_change_result_kind(
            inputs.forge,
            call.project,
            &member.delegate.spec,
            recipe,
        )
        .ok_or(words(b"the change has no landing repository"))?;
    }
    if let Some(bound) = bound {
        let person_start = match requester {
            Requester::Person(_) => parent.is_none(),
            Requester::Task(_) => false,
        };
        check_deadline(&recipes.name, &recipe.name, &member.delegate, wall, bound, deadline_task, person_start)?;
    }
    Ok(member)
}

fn check_deadline(
    way: &[u8],
    recipe: &[u8],
    member: &core::Delegate,
    wall: Wall,
    bound: Wall,
    deadline_task: Option<u64>,
    person_start: bool,
) -> Result<(), Refusal> {
    let asked = match member.deadline {
        tasks::Deadline::Named => member.authority.budget.deadline,
        tasks::Deadline::Span(span) => Some(deadline_after(wall, span)),
    };
    if let Some(at) = asked
        && at <= bound
    {
        return Ok(());
    }
    let asked_wall;
    let asked = if let Some(at) = asked {
        asked_wall = at.utc_second();
        asked_wall.as_slice()
    } else {
        b"no deadline"
    };
    let number;
    let [holder, number, ends]: [&[u8]; 3] = if let Some(task) = deadline_task {
        number = Decimal::of(task);
        [b", when task ", number.as_bytes(), b" ends"]
    } else {
        [b", the latest your role allows", b"", b""]
    };
    let remedy = if person_start {
        b"; start it with --deadline no later than that".as_slice()
    } else {
        b"; its recipe's deadline must end by then"
    };
    Err(Refusal::Words(bytes::concat(&[
        b"deadline: way `",
        way,
        b"`'s `",
        recipe,
        b"` asks ",
        asked,
        b", later than ",
        &bound.utc_second(),
        holder,
        number,
        ends,
        remedy,
    ])))
}

fn executor(
    inputs: Inputs<'_>,
    project: u32,
    revision: u64,
    recipe: &Recipe,
    charter: Option<&tasks::CharterRef>,
) -> Result<tasks::Executor, Refusal> {
    let kept = inputs.settings;
    let executor = match &recipe.template.executor {
        RecipeExecutor::Procedure { connector, code } => {
            tasks::Executor::Procedure { connector: *connector, code: *code }
        }
        RecipeExecutor::Person(person) => tasks::Executor::Person(*person),
        RecipeExecutor::Agent(RecipeCharter::Deployment(charter)) => tasks::Executor::Agent { charter: *charter },
        RecipeExecutor::Agent(RecipeCharter::Project(_) | RecipeCharter::Composed) => {
            let reference = charter.expect("a project's recipe names its charter binding");
            let Some(settings) = settings(kept, project, revision, reference) else {
                return Err(Refusal::Unresolved(Unresolved::NoCharter(recipe.name.clone())));
            };
            let Some(charter) = kept.charter_named(settings) else {
                return Err(Refusal::Unresolved(Unresolved::NoCharter(settings.into())));
            };
            tasks::Executor::Agent { charter }
        }
    };
    Ok(executor)
}

#[must_use]
pub fn settings<'a>(
    engine: &'a WorkSettings,
    project: u32,
    revision: u64,
    reference: &tasks::CharterRef,
) -> Option<&'a [u8]> {
    let set = engine.set(project, revision)?;
    match reference {
        tasks::CharterRef::Composed { way, recipe } => Some(&set.composed_named(way, recipe)?.settings),
        tasks::CharterRef::Project(name) => {
            for charter in &set.charters {
                if charter.name == *name {
                    return Some(&charter.settings);
                }
            }
            None
        }
    }
}

fn authority(
    values: &Making<'_>,
    parent: Option<&tasks::RunContext>,
    recipe: &Recipe,
) -> Result<(tasks::Authority, people::Budget, Option<u64>), Refusal> {
    let (mut authority, deadline_task) = match values.requester {
        Requester::Person(_) => {
            let offer = match creating_offer(values.offer) {
                Ok(offer) => offer,
                Err(why) => return Err(Refusal::Core(why)),
            };
            let mut offered = core::task_authority(offer);
            let mut deadline_task = None;
            if let Some(task) = parent {
                let parent = parent_authority(task);
                offered.delegation.depth = offered.delegation.depth.min(parent.delegation.depth);
                offered.delegation.tasks = offered.delegation.tasks.min(parent.delegation.tasks);
                // Jig checks a party delegate against both. Only a given deadline takes this bound.
                if let Some(at) = parent.budget.deadline
                    && at <= offered.budget.deadline.unwrap_or(at)
                {
                    offered.budget.deadline = Some(at);
                    deadline_task = Some(task.task);
                }
            }
            (offered, deadline_task)
        }
        Requester::Task(number) => {
            let context = if let Some(caller) = values.caller {
                Some(caller)
            } else if let Some(parent) = parent {
                parent.handed_down.as_ref()
            } else {
                None
            };
            let context = context.ok_or(Refusal::Core(people::Refusal::Unknown))?;
            let mut authority = context.authority.clone();
            authority.delegation.tasks = authority.delegation.tasks.min(context.tasks_left);
            (authority, Some(number))
        }
    };
    let budget = budget(&mut authority, recipe, values.call.values.budget);
    Ok((authority, budget, deadline_task))
}

fn parent_authority(context: &tasks::RunContext) -> tasks::Authority {
    let mut authority = context.authority.clone();
    authority.delegation.tasks = authority.delegation.tasks.min(context.tasks_left);
    authority
}

fn parameters(
    inputs: Inputs<'_>,
    recipes: &Recipes,
    recipe: &Recipe,
    call: &Start,
) -> Result<Box<[tasks::Parameter]>, Refusal> {
    let executor = recipe_executor(recipe, inputs.connector, temper_engine_domain_translate::CHANGE_CODE);
    if executor == StartExecutor::Change {
        let repository = change_repository(inputs, call)?;
        let [repository, base] =
            forge::routing::change_parameters(inputs.connector, repository.provider, repository.landing.clone());
        return Ok(change_parameters([repository, base], &call.words, recipe));
    }
    if let Some(tag) = work::branch::repository(&recipes.parameters)
        && takes_repository(inputs.connector, recipe)
    {
        // A gathering's spec has no parameters. The holdings ask carries the work's choice.
        if executor == StartExecutor::Gathering {
            return Ok(Box::new([]));
        }
        let repository =
            inputs.forge.repository_tag(call.project, tag).ok_or(words(b"the work's repository is not adopted"))?;
        return Ok(Box::new([repository_parameter(inputs, repository.provider)]));
    }
    if let Some(named) = &call.repository {
        for repository in inputs.forge.readable_repositories(call.project) {
            if repository.owner == named.owner && repository.name == named.name {
                return Ok(Box::new([repository_parameter(inputs, repository.provider)]));
            }
        }
        return Err(words(b"the repository isn't readable in this project"));
    }
    if holds_copy(inputs.connector, recipe) {
        let Some(home) = inputs.forge.home(call.project) else { return Err(words(b"name a repository for the chat")) };
        return Ok(Box::new([repository_parameter(inputs, home.provider)]));
    }
    Ok(Box::new([]))
}

fn repository_parameter(inputs: Inputs<'_>, provider: skein_forge::api::Repository) -> tasks::Parameter {
    tasks::Parameter::Resource {
        name: 1,
        connector: inputs.connector,
        resource: forge::tag(provider.forge, provider.repository),
    }
}

fn change_repository<'a>(inputs: Inputs<'a>, call: &Start) -> Result<&'a forge::Repository, Refusal> {
    let repositories = inputs.forge.writable_repositories(call.project);
    let mut found = None;
    for repository in repositories {
        if let Some(named) = &call.repository
            && (repository.owner != named.owner || repository.name != named.name)
        {
            continue;
        }
        if found.is_some() {
            return Err(words(b"more than one writable repository matches; name the change's repository"));
        }
        found = Some(repository);
    }
    found.ok_or(words(b"no writable repository for the change in this project"))
}

fn creating_offer(
    offer: Option<&CreatingOffer>,
) -> Result<&jig_domain_core_vocabulary::authority::Authority, people::Refusal> {
    match offer {
        Some(Ok(authority)) => Ok(authority),
        Some(Err(why)) => Err(why.clone()),
        None => Err(people::Refusal::Unknown),
    }
}
fn holds_copy(connector: u16, recipe: &Recipe) -> bool {
    for symbol in &recipe.template.resources {
        if symbol.connector == connector && symbol.symbol == forge::COPY_SYMBOL {
            return true;
        }
    }
    false
}

/// A diff in the selected repository, supplied by a person, a chat or a write job.
#[derive(Debug)]
pub struct HandedChange {
    pub repository: forge::Repository,
    pub input: OpenedInput,
    pub title: Option<Box<[u8]>>,
    pub holder: Option<u64>,
}

/// Fill a root from its selected, resolved recipes. The door supplies the source,
/// not a second choice of change policy, and admits the returned member as its own.
pub fn resolved_root(
    inputs: Inputs<'_>,
    env: &Env<Limits>,
    values: Making<'_>,
    resolved: Resolved,
    handed: Option<HandedChange>,
) -> Result<Member, Refusal> {
    let recipe = resolved.recipes.named(&resolved.start).expect("the resolution includes its start recipe");
    let parameters = match handed {
        Some(handed) => Some(handed_parameters(inputs, env, recipe, &values.call.words, handed)?),
        None => None,
    };
    let mut member = fill_with_parameters(inputs, env.wall, values, None, &resolved.recipes, recipe, parameters)?;
    member.delegate.recipes = Some(Box::new(resolved.recipes));
    Ok(member)
}

fn handed_parameters(
    inputs: Inputs<'_>,
    env: &Env<Limits>,
    recipe: &Recipe,
    words: &[u8],
    HandedChange { repository, input, title, holder }: HandedChange,
) -> Result<Box<[tasks::Parameter]>, Refusal> {
    const BAD_SPEC: Refusal = Refusal::Core(people::Refusal::Limit { which: people::LimitKind::Spec });
    let text = change_text(&recipe.parameters, RECIPE_CHANGE).ok_or(BAD_SPEC)?;
    let change = temper_protocol_temper_dir::read_change(text).or(Err(BAD_SPEC))?;
    let base = match crate::catch_up::destination(inputs.forge, env, None, &repository, change.into) {
        Ok(base) => base,
        Err(ChangeRefused::Words(words)) => return Err(Refusal::Words(words)),
        Err(ChangeRefused::Refusal(_)) => return Err(BAD_SPEC),
    };
    let target = forge::routing::change_parameters(inputs.connector, repository.provider, base);
    let mut parameters = List::with_capacity(env.limits.tasks.parameters);
    let change = if title.is_some() {
        work::titled_change_parameters(target, title, recipe)
    } else {
        change_parameters(target, words, recipe)
    };
    for parameter in change {
        parameters.push(parameter).or(Err(BAD_SPEC))?;
    }
    match input {
        OpenedInput::Pushed { parameter } => {
            parameters.push(tasks::Parameter::Bytes { name: 19, value: parameter }).or(Err(BAD_SPEC))?;
            if let Some(holder) = holder {
                parameters.push(tasks::Parameter::Number { name: 20, value: holder }).or(Err(BAD_SPEC))?;
            }
        }
        OpenedInput::Written(value) => {
            parameters
                .push(tasks::Parameter::Bytes { name: forge::routing::WRITTEN_FILES, value })
                .or(Err(BAD_SPEC))?;
        }
    }
    Ok(parameters.into_boxed())
}

#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
#[expect(clippy::disallowed_types, reason = "tests compare texts with strings")]
mod start_inputs {
    use super::{Recipe, RecipeCharter, RecipeExecutor, Refusal, Start, check_inputs, tasks};
    use alloc::boxed::Box;
    use jig_domain_core_vocabulary::{GATHERING, RECURRING};
    use temper_engine_domain_translate::CHANGE_CODE;
    use temper_engine_domain_ways::work::creation;

    const FORGE: u16 = 3;
    const NO_BRANCH: &str =
        "--repository: way `plan` starts with a gathering, which holds no branch and makes no change";
    const UNTRACKED: &str =
        "--priority: `talk`, the start of way `quick-chat`, isn't tracked; only tracked work has a priority";
    const PRIORITY: u32 = 7;

    fn recipe(name: &str, executor: RecipeExecutor, tracked: Option<u32>) -> Recipe {
        Recipe {
            name: name.as_bytes().into(),
            template: tasks::RecipeTemplate {
                executor,
                contract: tasks::Contract::Report { words: 1 },
                shallower: 0,
                budget: tasks::TemplateBudget::Amount(1),
                deadline: tasks::TemplateDeadline::None,
                tracked,
                flags: tasks::Flags::PLAIN,
                label: 0,
                grace: None,
                llm: None,
                resources: Box::new([]),
                wake: None,
            },
            delegates: Box::new([]),
            gathers: None,
            kinds: Box::new([]),
            parameters: Box::new([]),
        }
    }

    fn start(repository: bool, priority: bool) -> Start {
        let mut call = creation(1, b"Do it".as_slice().into());
        if repository {
            call.repository = Some(temper_engine_domain_forge::DraftRepository {
                owner: b"org".as_slice().into(),
                name: b"repo".as_slice().into(),
            });
        }
        call.values.priority = priority.then_some(PRIORITY);
        call
    }

    fn refusal(checked: Result<(), Refusal>) -> Option<String> {
        match checked {
            Ok(()) => None,
            Err(Refusal::Words(words)) => Some(String::from_utf8_lossy(&words).into_owned()),
            Err(other) => panic!("a refusal in words: {other:?}"),
        }
    }

    #[test]
    fn only_a_start_that_uses_a_repository_accepts_one() {
        let change = RecipeExecutor::Procedure { connector: FORGE, code: CHANGE_CODE };
        let gathering = RecipeExecutor::Procedure { connector: RECURRING, code: GATHERING };
        let plan = recipe("milestone", gathering, None);
        let fix = recipe("change", change, None);
        for (recipe, repository, expected) in [(&plan, true, Some(NO_BRANCH)), (&plan, false, None), (&fix, true, None)]
        {
            let checked = check_inputs(FORGE, b"plan", recipe, &start(repository, false));
            assert_eq!(refusal(checked).as_deref(), expected, "{:?}, repository {repository}", recipe.name);
        }
    }

    #[test]
    fn only_a_tracked_start_or_change_accepts_priority() {
        let agent = RecipeExecutor::Agent(RecipeCharter::Deployment(1));
        let change = RecipeExecutor::Procedure { connector: FORGE, code: CHANGE_CODE };
        let talk = recipe("talk", agent.clone(), None);
        let goal = recipe("goal", agent, Some(PRIORITY));
        let fix = recipe("change", change, None);
        for (recipe, priority, expected) in
            [(&talk, true, Some(UNTRACKED)), (&talk, false, None), (&goal, true, None), (&fix, true, None)]
        {
            let checked = check_inputs(FORGE, b"quick-chat", recipe, &start(false, priority));
            assert_eq!(refusal(checked).as_deref(), expected, "{:?}, priority {priority}", recipe.name);
        }
    }
}
