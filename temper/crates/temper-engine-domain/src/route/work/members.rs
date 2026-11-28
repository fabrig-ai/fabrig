//! Make a creation from a work's held recipe (temper/docs/design/domain/ways/README.md, 3 and 6).
use super::{Command, Domain, Refusal, Requester, Start, core, forge, people, tasks, words};
use alloc::boxed::Box;
use skein_lib::{List, bytes};
use tasks::{Recipe, RecipeCharter, RecipeExecutor, Recipes, TemplateBudget, TemplateDeadline};
use temper_engine_domain_ways::{RECIPE_CHANGE, Unresolved, WorkDeadline};

pub(crate) struct Member {
    pub delegate: core::Delegate,
    pub symbols: Box<[people::Symbol]>,
    pub ignored: Box<[Box<[u8]>]>,
}

/// Fill a child from the caller's held edge, never from the project's newest files.
/// Jig still checks the edge, its lifetime count, and the creation's authority.
pub(crate) struct Making<'a> {
    pub call: &'a Start,
    pub requester: Requester,
}

pub(crate) fn make(domain: &Domain, task: u64, recipe: Option<&[u8]>, values: Making<'_>) -> Result<Member, Refusal> {
    let Making { call, requester } = values;
    let engine = domain.engine.core();
    let row = domain.tasks().task(task).ok_or(Refusal::Core(people::Refusal::Unknown))?;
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
        delegated(domain, recipes, from, recipe, call.command)?
    };
    fill(domain, requester, Some(task), recipes, recipe, call)
}

fn delegated<'a>(
    domain: &Domain,
    recipes: &'a Recipes,
    from: &Recipe,
    requested: Option<&[u8]>,
    command: Command,
) -> Result<&'a Recipe, Refusal> {
    let mut candidates = List::with_capacity(8);
    for edge in &from.delegates {
        let recipe = recipes.named(&edge.recipe).expect("a held delegate edge names a recipe");
        let fit = match &recipe.template.executor {
            RecipeExecutor::Agent(_) => {
                command == Command::Goal || (command == Command::Chat && recipe.template.flags.conversation)
            }
            RecipeExecutor::Procedure { connector, code } => {
                (*connector == domain.config.forge_connector
                    && *code == super::super::forge_route::CHANGE_CODE
                    && command == Command::Change)
                    || (*connector == core::RECURRING && *code == core::GATHERING && command == Command::Milestone)
            }
            RecipeExecutor::Person(_) => false,
        };
        if fit {
            if requested == Some(&recipe.name) {
                return Ok(recipe);
            }
            candidates.push(recipe).expect("a way bounds delegate edges");
        }
    }
    if requested.is_none() && candidates.len() == 1 {
        return Ok(*candidates.get(0).expect("one candidate"));
    }
    Err(recipe_refusal(&recipes.name, candidates.as_slice()))
}

fn recipe_refusal(way: &[u8], candidates: &[&Recipe]) -> Refusal {
    let mut parts: List<&[u8]> = List::uncapped();
    for part in [b"in way `".as_slice(), way, b"`, name one of the recipes this task can start: "] {
        parts.push(part).expect("the refusal's first words");
    }
    for (at, candidate) in candidates.iter().enumerate() {
        if at != 0 {
            parts.push(b", ").expect("one separator per candidate");
        }
        parts.push(&candidate.name).expect("one name per candidate");
    }
    if candidates.is_empty() {
        parts.push(b"none").expect("no candidate names");
    }
    Refusal::Words(bytes::concat(parts.as_slice()))
}

pub(super) fn fill(
    domain: &Domain,
    requester: Requester,
    parent: Option<u64>,
    recipes: &Recipes,
    recipe: &Recipe,
    call: &Start,
) -> Result<Member, Refusal> {
    let charter = recipe.charter_ref(&recipes.name);
    let charter_revision = match parent {
        Some(task) => domain.tasks().work_charters(task).unwrap_or(recipes.revision),
        None => recipes.revision,
    };
    let executor = executor(domain, call.project, charter_revision, recipe, charter.as_ref())?;
    let from = match requester {
        Requester::Person(_) => parent,
        Requester::Task(task) => Some(task),
    };
    let (mut authority, budget) = authority(domain, requester, from, recipe, call)?;
    let (llm, ignored) = super::models::choice(domain, executor, call.llm.as_ref(), call.values.llm.as_ref());
    let first = parent.is_none();
    let deadline = deadline(&mut authority, recipe.template.deadline, call.values.deadline, first);
    let dependencies = if first { dependencies(&call.after) } else { Box::new([]) };
    let parameters = parameters(domain, recipe, call)?;
    let template = &recipe.template;
    Ok(Member {
        delegate: core::Delegate {
            charter,
            recipe: Some(recipe.name.clone()),
            recipes: None,
            executor,
            charter_scope: tasks::CharterScope::Project,
            spec: tasks::Spec { asks: false, job: None, words: call.words.clone(), parameters, inputs: Box::new([]) },
            contract: template.contract.clone(),
            authority,
            deadline,
            llm: llm.or(template.llm.clone()),
            symbolic_grants: Box::new([]),
            dependencies,
            wake: template.wake,
            tracked: template.tracked,
            label: template.label,
            flags: template.flags,
            budget,
        },
        symbols: template.resources.clone(),
        ignored,
    })
}

fn deadline(
    authority: &mut tasks::Authority,
    template: TemplateDeadline,
    asked: Option<WorkDeadline>,
    first: bool,
) -> tasks::Deadline {
    // Only the first task takes the start's wall override. Jig still judges it against the offer.
    match asked {
        Some(WorkDeadline::At(at)) if first => {
            authority.budget.deadline = Some(at);
            return tasks::Deadline::Named;
        }
        Some(WorkDeadline::None) if first => {
            authority.budget.deadline = None;
            return tasks::Deadline::Named;
        }
        Some(WorkDeadline::Named | WorkDeadline::Span(_) | WorkDeadline::At(_) | WorkDeadline::None) | None => {}
    }
    match template {
        TemplateDeadline::Span(span) => tasks::Deadline::Span(span),
        TemplateDeadline::None => tasks::Deadline::Named,
        TemplateDeadline::Given => match asked {
            Some(WorkDeadline::Span(span)) => tasks::Deadline::Span(span),
            Some(WorkDeadline::Named | WorkDeadline::At(_) | WorkDeadline::None) | None => tasks::Deadline::Named,
        },
    }
}

fn dependencies(after: &[u64]) -> Box<[core::Dependency]> {
    let mut dependencies = List::with_capacity(u32::try_from(after.len()).expect("bounded start dependencies"));
    for &task in after {
        let dependency = core::Dependency::Existing(task);
        if !dependencies.as_slice().contains(&dependency) {
            dependencies.push(dependency).expect("at most one dependency per supplied task");
        }
    }
    dependencies.into_boxed()
}

fn executor(
    domain: &Domain,
    project: u32,
    revision: u64,
    recipe: &Recipe,
    charter: Option<&tasks::CharterRef>,
) -> Result<tasks::Executor, Refusal> {
    let engine = domain.engine.core();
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

pub(super) fn settings<'a>(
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
    domain: &Domain,
    requester: Requester,
    parent: Option<u64>,
    recipe: &Recipe,
    call: &Start,
) -> Result<(tasks::Authority, people::Budget), Refusal> {
    let engine = domain.engine.core();
    let mut authority = match requester {
        Requester::Person(person) => {
            match engine.creating_offer(call.project, person, domain.limits.tasks.tree_tasks) {
                Ok(offer) => core::task_authority(&offer),
                Err(why) => return Err(Refusal::Core(why)),
            }
        }
        Requester::Task(_) => parent_authority(domain.tasks(), parent.expect("task requester"))?,
    };
    if let (Requester::Person(_), Some(parent)) = (requester, parent) {
        let parent = parent_authority(domain.tasks(), parent)?;
        authority.delegation.depth = authority.delegation.depth.min(parent.delegation.depth);
        authority.delegation.tasks = authority.delegation.tasks.min(parent.delegation.tasks);
    }
    authority.delegation.depth = authority.delegation.depth.saturating_sub(recipe.template.shallower.max(1));
    authority.delegation.tasks = authority.delegation.tasks.saturating_sub(1);
    let budget = match recipe.template.budget {
        TemplateBudget::Given => call.values.budget.unwrap_or(TemplateBudget::AsAllowed { cap: None }),
        budget @ (TemplateBudget::Amount(_) | TemplateBudget::AsAllowed { .. }) => budget,
    };
    let budget = match budget {
        TemplateBudget::Amount(amount) => {
            authority.budget.spend = amount;
            people::Budget::Named
        }
        TemplateBudget::AsAllowed { cap } => people::Budget::AsAllowed { cap },
        TemplateBudget::Given => people::Budget::AsAllowed { cap: None },
    };
    Ok((authority, budget))
}

fn parent_authority(tasks: &tasks::Domain, task: u64) -> Result<tasks::Authority, Refusal> {
    let Some(context) = tasks.delegation(task) else { return Err(Refusal::Core(people::Refusal::Unknown)) };
    let mut authority = context.authority;
    authority.delegation.tasks = authority.delegation.tasks.min(context.tasks_left);
    Ok(authority)
}

fn parameters(domain: &Domain, recipe: &Recipe, call: &Start) -> Result<Box<[tasks::Parameter]>, Refusal> {
    if call.command == Command::Change {
        let repository = change_repository(domain, call)?;
        let [repository, base] = forge::routing::change_parameters(
            domain.config.forge_connector,
            repository.provider,
            repository.landing.clone(),
        );
        let mut parameters = List::with_capacity(4);
        parameters.push(repository).expect("one repository parameter");
        parameters.push(base).expect("one base parameter");
        let mut title = call.words.as_ref();
        for (at, byte) in call.words.iter().enumerate() {
            if *byte == b'\n' {
                let line = call.words.get(..at).expect("first line within words");
                title = line.strip_suffix(b"\r").unwrap_or(line);
                break;
            }
        }
        if !title.is_empty() {
            parameters.push(tasks::Parameter::Bytes { name: 10, value: title.into() }).expect("one title parameter");
        }
        for parameter in &recipe.parameters {
            if let tasks::Parameter::Bytes { name: RECIPE_CHANGE, value } = parameter {
                parameters
                    .push(tasks::Parameter::Bytes { name: forge::routing::WAY_CHANGE, value: value.clone() })
                    .expect("one way-change parameter");
            }
        }
        return Ok(parameters.into_boxed());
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

fn repository_parameter(domain: &Domain, provider: skein_forge::api::Repository) -> tasks::Parameter {
    tasks::Parameter::Resource {
        name: 1,
        connector: domain.config.forge_connector,
        resource: forge::tag(provider.forge, provider.repository),
    }
}

fn change_repository<'a>(domain: &'a Domain, call: &Start) -> Result<&'a forge::Repository, Refusal> {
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

pub(super) fn party(value: core::Delegate, symbols: Box<[people::Symbol]>) -> Result<people::Member, Refusal> {
    let Some(mut authority) = core::authority_to_people(&core::tasks_authority(&value.authority)) else {
        return Err(Refusal::Core(people::Refusal::Limit { which: people::LimitKind::Authority }));
    };
    // An application part takes the role's models, independently of the LLM choice.
    authority.models = None;
    let mut parameters = List::with_capacity(u32::try_from(value.spec.parameters.len()).expect("bounded parameters"));
    for parameter in value.spec.parameters {
        let parameter = match parameter {
            tasks::Parameter::Bytes { name, value } => people::Parameter::Bytes { name, value },
            tasks::Parameter::Number { name, value } => people::Parameter::Number { name, value },
            tasks::Parameter::Resource { name, connector, resource } => {
                people::Parameter::Resource { name, connector, resource }
            }
        };
        parameters.push(parameter).expect("one party parameter per task parameter");
    }
    let mut dependencies =
        List::with_capacity(u32::try_from(value.dependencies.len()).expect("bounded member dependencies"));
    for dependency in value.dependencies {
        let dependency = match dependency {
            core::Dependency::Batch(index) => people::Dependency::Batch(index),
            core::Dependency::Existing(task) => people::Dependency::Existing(task),
        };
        dependencies.push(dependency).expect("one party dependency per delegate dependency");
    }
    Ok(people::Member {
        charter: value.charter,
        recipe: value.recipe,
        recipes: value.recipes,
        executor: match value.executor {
            tasks::Executor::Agent { charter } => people::TaskExecutor::Agent { charter },
            tasks::Executor::Procedure { connector, code } => people::TaskExecutor::Procedure { connector, code },
            tasks::Executor::Person(address) => people::TaskExecutor::Person(match address {
                tasks::PersonAddress::Person(number) => people::PersonAddress::Person(number),
                tasks::PersonAddress::Role(number) => people::PersonAddress::Role(number),
            }),
            tasks::Executor::Job { .. } => return Err(Refusal::Core(people::Refusal::NotOffered)),
        },
        words: value.spec.words,
        parameters: parameters.into_boxed(),
        inputs: value.spec.inputs,
        contract: contract(value.contract)?,
        authority,
        budget: value.budget,
        deadline: match value.deadline {
            tasks::Deadline::Named => people::Deadline::Named,
            tasks::Deadline::Span(span) => people::Deadline::Span(span),
        },
        wake: match value.wake {
            Some(wake) => Some(party_wake(wake)),
            None => None,
        },
        dependencies: dependencies.into_boxed(),
        named: Box::new([]),
        symbols,
        tracked: value.tracked,
        label: value.label,
        flags: flags(value.flags),
        llm: match value.llm {
            Some(llm) => Some(super::models::party(llm)),
            None => None,
        },
    })
}

fn contract(value: tasks::Contract) -> Result<people::Contract, Refusal> {
    match value {
        tasks::Contract::Report { words } => Ok(people::Contract::Report { words }),
        tasks::Contract::Change { connector, kind, words, .. } => {
            Ok(people::Contract::Change { connector, kind, words })
        }
        tasks::Contract::Verdict { choices } => {
            let mut verdicts = List::with_capacity(u32::try_from(choices.len()).expect("bounded verdict choices"));
            for choice in choices {
                let mut fields = List::with_capacity(u32::try_from(choice.fields.len()).expect("bounded fields"));
                for field in choice.fields {
                    fields.push(people::FieldRule { name: field.name, max: field.max }).expect("one field per rule");
                }
                verdicts
                    .push(people::Verdict {
                        code: choice.code,
                        words: choice.words,
                        followups: choice.followups,
                        fields: fields.into_boxed(),
                    })
                    .expect("one party verdict per task verdict");
            }
            Ok(people::Contract::Verdict { choices: verdicts.into_boxed() })
        }
        tasks::Contract::Job { .. } | tasks::Contract::Approval { .. } => {
            Err(Refusal::Core(people::Refusal::NotOffered))
        }
    }
}

fn flags(value: tasks::Flags) -> people::Flags {
    people::Flags {
        conversation: value.conversation,
        listed: value.listed,
        retention: match value.retention {
            tasks::Retention::Kept => people::Retention::Kept,
            tasks::Retention::ForgottenOnceRead => people::Retention::ForgottenOnceRead,
        },
        ended_by: match value.ended_by {
            tasks::EndedBy::Result => people::EndedBy::Result,
            tasks::EndedBy::Requester => people::EndedBy::Requester,
            tasks::EndedBy::Standing => people::EndedBy::Standing,
            tasks::EndedBy::Closer(closer) => {
                people::EndedBy::Closer(people::Closer { connector: closer.connector, code: closer.code })
            }
        },
    }
}

fn party_wake(value: tasks::WakePolicy) -> people::WakePolicy {
    people::WakePolicy {
        words: wake_rule(value.words),
        notices: wake_rule(value.notices),
        news: wake_rule(value.news),
        results: match value.results {
            tasks::ResultsWake::Never => people::ResultsWake::Never,
            tasks::ResultsWake::Each => people::ResultsWake::Each,
            tasks::ResultsWake::LastOrFailure => people::ResultsWake::LastOrFailure,
        },
        questions: value.questions,
        answers: value.answers,
        timers: value.timers,
    }
}

fn wake_rule(value: tasks::WakeRule) -> people::WakeRule {
    match value {
        tasks::WakeRule::Never => people::WakeRule::Never,
        tasks::WakeRule::Immediate => people::WakeRule::Immediate,
        tasks::WakeRule::Batch { count, age } => people::WakeRule::Batch { count, age },
        tasks::WakeRule::Paced { span } => people::WakeRule::Paced { span },
    }
}
