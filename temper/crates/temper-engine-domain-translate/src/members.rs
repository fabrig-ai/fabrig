//! Make a creation from a work's held recipe (temper/docs/design/domain/ways/README.md, 3 and 6).
use alloc::boxed::Box;
use jig_domain_core as core;
use jig_domain_core_vocabulary::authority::deadline_after;
use jig_domain_core_vocabulary::people;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{Decimal, Wall, bytes};
use tasks::{Recipe, RecipeCharter, RecipeExecutor, Recipes};
use temper_engine_domain_forge as forge;
use temper_engine_domain_ways::Unresolved;
use temper_engine_domain_ways::work::{
    self, MemberValues, budget, change_parameters, delegated, models, recipe_refusal,
};
use temper_engine_domain_ways::work::{Refusal, Requester, StartWork as Start, WorkCommand as Command, words};
pub use work::Member;

#[derive(Debug)]
pub struct Assembly<'a> {
    pub core: &'a core::Core,
    pub forge: &'a forge::Domain,
    pub connector: u16,
    pub tree_tasks: u32,
}

/// Fill a child from the caller's held edge, never from the project's newest files.
/// Jig still checks the edge, its lifetime count, and the creation's authority.
#[derive(Debug)]
pub struct Making<'a> {
    pub call: &'a Start,
    pub requester: Requester,
}

pub fn make(
    domain: &Assembly<'_>,
    wall: Wall,
    task: u64,
    recipe: Option<&[u8]>,
    values: Making<'_>,
) -> Result<Member, Refusal> {
    let Making { call, requester } = values;
    let engine = domain.core;
    let row = domain.core.tasks.task(task).ok_or(Refusal::Core(people::Refusal::Unknown))?;
    if row.project != call.project {
        return Err(Refusal::Core(people::Refusal::Unknown));
    }
    let Some(recipes) = engine.work(task) else {
        return Err(words(b"the task has no way; start from a template instead"));
    };
    let Some(from) = row.recipe.as_deref() else {
        return Err(recipe_refusal(&recipes.name, &[]));
    };
    let from = recipes.named(from).expect("a live task's recipe is kept");
    let recipe = if call.milestone == Some(task) {
        let Some(gathers) = &from.gathers else { return Err(words(b"the milestone's recipe gathers no goals")) };
        if recipe.is_some() && recipe != Some(gathers) {
            return Err(words(b"the milestone's gathers recipe decides the goal"));
        }
        recipes.named(gathers).expect("the recipe's gathered task is kept")
    } else {
        delegated(domain.connector, crate::CHANGE_CODE, recipes, from, recipe, call.command)?
    };
    fill(domain, wall, requester, Place::Child(task), recipes, recipe, call)
}

#[derive(Debug)]
pub enum Place<'a> {
    Root,
    Child(u64),
    Offer(&'a forge::Repository),
}

pub fn fill(
    domain: &Assembly<'_>,
    wall: Wall,
    requester: Requester,
    place: Place<'_>,
    recipes: &Recipes,
    recipe: &Recipe,
    call: &Start,
) -> Result<Member, Refusal> {
    if holds_copy(domain.connector, recipe)
        && let Err(reason) = crate::copy_home(domain.forge, call.project)
    {
        return Err(words(reason));
    }
    let (parent, repository) = match place {
        Place::Root => (None, None),
        Place::Child(task) => (Some(task), None),
        Place::Offer(repository) => (None, Some(repository)),
    };
    let charter = recipe.charter_ref(&recipes.name);
    let charter_revision = match parent {
        Some(task) => domain.core.tasks.work_charters(task).unwrap_or(recipes.revision),
        None => recipes.revision,
    };
    let executor = executor(domain, call.project, charter_revision, recipe, charter.as_ref())?;
    let (authority, budget, deadline_task) = authority(domain, requester, parent, recipe, call)?;
    let bound = authority.budget.deadline;
    let engine = domain.core;
    let mut offers = models::Offers::new();
    let charter_settings = if let tasks::Executor::Agent { charter } = executor
        && let Some(settings) = engine.charter(charter)
    {
        offers.push(settings);
        offers.view().get(charter)
    } else {
        None
    };
    let catalogue = &engine.settings.models;
    let (llm, ignored) = if let Some(whole) = &call.values.llm {
        (Some(whole.clone()), Box::default())
    } else if let Some(charter) = charter_settings
        && let Some(named) = models::recorded_models(recipe)
    {
        models::start_recipe_choice(catalogue, charter, authority.models, named, call.llm.as_ref())
    } else {
        models::choice(charter_settings, catalogue, executor, call.llm.as_ref(), None)
    };
    let parameters = parameters(domain, recipe, call, repository)?;
    let member = work::fill(
        recipe,
        MemberValues { call, charter, executor, authority, budget, llm, ignored, parameters, first: parent.is_none() },
    );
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
    domain: &Assembly<'_>,
    project: u32,
    revision: u64,
    recipe: &Recipe,
    charter: Option<&tasks::CharterRef>,
) -> Result<tasks::Executor, Refusal> {
    let engine = domain.core;
    let executor = match &recipe.template.executor {
        RecipeExecutor::Procedure { connector, code } => {
            tasks::Executor::Procedure { connector: *connector, code: *code }
        }
        RecipeExecutor::Person(person) => tasks::Executor::Person(*person),
        RecipeExecutor::Agent(RecipeCharter::Deployment(charter)) => tasks::Executor::Agent { charter: *charter },
        RecipeExecutor::Agent(RecipeCharter::Project(_) | RecipeCharter::Composed) => {
            let reference = charter.expect("a project's recipe names its charter binding");
            let Some(settings) = settings(engine, project, revision, reference) else {
                return Err(Refusal::Unresolved(Unresolved::NoCharter(recipe.name.clone())));
            };
            let Some(charter) = engine.charter_named(settings) else {
                return Err(Refusal::Unresolved(Unresolved::NoCharter(settings.into())));
            };
            tasks::Executor::Agent { charter }
        }
    };
    Ok(executor)
}

#[must_use]
pub fn settings<'a>(
    engine: &'a core::Core,
    project: u32,
    revision: u64,
    reference: &tasks::CharterRef,
) -> Option<&'a [u8]> {
    let set = engine.project_charter_set(project, revision)?;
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
    domain: &Assembly<'_>,
    requester: Requester,
    parent: Option<u64>,
    recipe: &Recipe,
    call: &Start,
) -> Result<(tasks::Authority, people::Budget, Option<u64>), Refusal> {
    let engine = domain.core;
    let (mut authority, deadline_task) = match requester {
        Requester::Person(person) => {
            let mut offered = match engine.creating_offer(call.project, person, domain.tree_tasks) {
                Ok(offer) => core::task_authority(&offer),
                Err(why) => return Err(Refusal::Core(why)),
            };
            let mut deadline_task = None;
            if let Some(task) = parent {
                let parent = parent_authority(engine.handed_down(task))?;
                offered.delegation.depth = offered.delegation.depth.min(parent.delegation.depth);
                offered.delegation.tasks = offered.delegation.tasks.min(parent.delegation.tasks);
                // Jig checks a party delegate against both. Only a given deadline takes this bound.
                if let Some(at) = parent.budget.deadline
                    && at <= offered.budget.deadline.unwrap_or(at)
                {
                    offered.budget.deadline = Some(at);
                    deadline_task = Some(task);
                }
            }
            (offered, deadline_task)
        }
        Requester::Task(task) => (parent_authority(engine.handed_down(task))?, Some(task)),
    };
    let budget = budget(&mut authority, recipe, call.values.budget);
    Ok((authority, budget, deadline_task))
}

fn parent_authority(context: Option<tasks::DelegationContext>) -> Result<tasks::Authority, Refusal> {
    let Some(context) = context else { return Err(Refusal::Core(people::Refusal::Unknown)) };
    let mut authority = context.authority;
    authority.delegation.tasks = authority.delegation.tasks.min(context.tasks_left);
    Ok(authority)
}

fn parameters(
    domain: &Assembly<'_>,
    recipe: &Recipe,
    call: &Start,
    repository: Option<&forge::Repository>,
) -> Result<Box<[tasks::Parameter]>, Refusal> {
    if call.command == Command::Change {
        let repository = match repository {
            Some(repository) => copy_repository(domain, call.project, repository)?,
            None => change_repository(domain, call)?,
        };
        let [repository, base] =
            forge::routing::change_parameters(domain.connector, repository.provider, repository.landing.clone());
        return Ok(change_parameters([repository, base], &call.words, recipe));
    }
    if let Some(repository) = repository {
        return Ok(Box::new([repository_parameter(domain, repository.provider)]));
    }
    if let Some(named) = &call.repository {
        for repository in &domain.forge.readable_repositories(call.project) {
            if repository.owner == named.owner && repository.name == named.name {
                return Ok(Box::new([repository_parameter(domain, repository.provider)]));
            }
        }
        return Err(words(b"the repository isn't readable in this project"));
    }
    if call.command == Command::Chat {
        let Some(home) = domain.forge.home(call.project) else { return Err(words(b"name a repository for the chat")) };
        return Ok(Box::new([repository_parameter(domain, home.provider)]));
    }
    Ok(Box::new([]))
}

fn repository_parameter(domain: &Assembly<'_>, provider: skein_forge::api::Repository) -> tasks::Parameter {
    tasks::Parameter::Resource {
        name: 1,
        connector: domain.connector,
        resource: forge::tag(provider.forge, provider.repository),
    }
}

fn copy_repository<'a>(
    domain: &Assembly<'_>,
    project: u32,
    copy: &'a forge::Repository,
) -> Result<&'a forge::Repository, Refusal> {
    for repository in domain.forge.writable_repositories(project) {
        if repository.provider == copy.provider {
            return Ok(copy);
        }
    }
    Err(words(b"the copy's repository isn't writable in this project"))
}

fn change_repository<'a>(domain: &'a Assembly<'_>, call: &Start) -> Result<&'a forge::Repository, Refusal> {
    let repositories = domain.forge.writable_repositories(call.project);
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

#[must_use]
pub fn holds_copy(connector: u16, recipe: &Recipe) -> bool {
    for symbol in &recipe.template.resources {
        if symbol.connector == connector && symbol.symbol == forge::COPY_SYMBOL {
            return true;
        }
    }
    false
}
