//! Select a held recipe and assemble it from already resolved creation values.
#![expect(clippy::manual_map, reason = "step code maps optional member fields without closures")]
use super::{Refusal, StartWork};
use crate::{RECIPE_CHANGE, WorkDeadline};
use alloc::boxed::Box;
use jig_domain_core as core;
use jig_domain_core_vocabulary::people;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{List, bytes};
use tasks::{Recipe, RecipeExecutor, Recipes, TemplateBudget, TemplateDeadline};
use temper_engine_domain_forge_vocabulary as forge;

/// The executor a running work's tool delegates along an edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delegates {
    Any,
    Agent,
    Change,
}

pub fn delegated<'a>(
    forge: u16,
    change_code: u32,
    recipes: &'a Recipes,
    from: &Recipe,
    requested: Option<&[u8]>,
    executor: Delegates,
) -> Result<&'a Recipe, Refusal> {
    let mut candidates = List::with_capacity(8);
    for edge in &from.delegates {
        let recipe = recipes.named(&edge.recipe).expect("a held delegate edge names a recipe");
        let eligible = executor == Delegates::Any
            || match &recipe.template.executor {
                RecipeExecutor::Agent(_) => executor == Delegates::Agent,
                RecipeExecutor::Procedure { connector, code } => {
                    *connector == forge && *code == change_code && executor == Delegates::Change
                }
                RecipeExecutor::Person(_) => false,
            };
        if eligible {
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

#[must_use]
pub fn recipe_refusal(way: &[u8], candidates: &[&Recipe]) -> Refusal {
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
        TemplateDeadline::None => {
            authority.budget.deadline = None;
            tasks::Deadline::Named
        }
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

pub fn party(value: core::Delegate, symbols: Box<[people::Symbol]>) -> Result<people::Member, Refusal> {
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
        cadence: None,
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
            Some(llm) => super::models::party(llm),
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
pub fn budget(authority: &mut tasks::Authority, recipe: &Recipe, asked: Option<TemplateBudget>) -> people::Budget {
    authority.delegation.depth = authority.delegation.depth.saturating_sub(recipe.template.shallower.max(1));
    authority.delegation.tasks = authority.delegation.tasks.saturating_sub(1);
    let budget = match recipe.template.budget {
        TemplateBudget::Given => asked.unwrap_or(TemplateBudget::AsAllowed { cap: None }),
        budget @ (TemplateBudget::Amount(_) | TemplateBudget::AsAllowed { .. }) => budget,
    };
    match budget {
        TemplateBudget::Amount(amount) => {
            authority.budget.spend = amount;
            people::Budget::Named
        }
        TemplateBudget::AsAllowed { cap } => people::Budget::AsAllowed { cap },
        TemplateBudget::Given => people::Budget::AsAllowed { cap: None },
    }
}

#[must_use]
pub fn change_parameters(target: [tasks::Parameter; 2], words: &[u8], recipe: &Recipe) -> Box<[tasks::Parameter]> {
    let mut title = words;
    for (at, byte) in words.iter().enumerate() {
        if *byte == b'\n' {
            let line = words.get(..at).expect("first line within words");
            title = line.strip_suffix(b"\r").unwrap_or(line);
            break;
        }
    }
    let title = if title.is_empty() { None } else { Some(title.into()) };
    titled_change_parameters(target, title, recipe)
}

/// The title was supplied by the source, not cut from the change's words.
#[must_use]
pub fn titled_change_parameters(
    [repository, base]: [tasks::Parameter; 2],
    title: Option<Box<[u8]>>,
    recipe: &Recipe,
) -> Box<[tasks::Parameter]> {
    let mut parameters = List::with_capacity(4);
    parameters.push(repository).expect("one repository parameter");
    parameters.push(base).expect("one base parameter");
    if let Some(value) = title {
        parameters.push(tasks::Parameter::Bytes { name: 10, value }).expect("one title parameter");
    }
    for parameter in &recipe.parameters {
        if let tasks::Parameter::Bytes { name: RECIPE_CHANGE, value } = parameter {
            parameters
                .push(tasks::Parameter::Bytes { name: forge::routing::WAY_CHANGE, value: value.clone() })
                .expect("one way-change parameter");
        }
    }
    parameters.into_boxed()
}
#[derive(Debug)]
pub struct Member {
    pub delegate: core::Delegate,
    pub symbols: Box<[people::Symbol]>,
    pub ignored: Box<[Box<[u8]>]>,
}

#[derive(Debug)]
pub struct MemberValues<'a> {
    pub call: &'a StartWork,
    pub charter: Option<tasks::CharterRef>,
    pub executor: tasks::Executor,
    pub authority: tasks::Authority,
    pub budget: people::Budget,
    pub llm: Option<tasks::LlmChoice>,
    pub ignored: Box<[Box<[u8]>]>,
    pub parameters: Box<[tasks::Parameter]>,
    pub first: bool,
}

#[must_use]
pub fn fill(recipe: &Recipe, values: MemberValues<'_>) -> Member {
    let MemberValues { call, charter, executor, mut authority, budget, llm, ignored, parameters, first } = values;
    let deadline = deadline(&mut authority, recipe.template.deadline, call.values.deadline, first);
    let dependencies = dependencies(&call.after);
    let template = &recipe.template;
    Member {
        delegate: core::Delegate {
            wake_mark: false,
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
    }
}

#[cfg(test)]
mod tests {
    use super::{TemplateDeadline, WorkDeadline, core, deadline, dependencies, tasks};
    use skein_lib::{Duration, Wall};
    use temper_engine_step_kit::goal_hold;

    const CEILING: Wall = Wall::from_nanos(Duration::from_secs(120).as_nanos());
    const ASKED: Wall = Wall::from_nanos(Duration::from_secs(30).as_nanos());

    fn offered() -> tasks::Authority {
        tasks::Authority {
            tools: tasks::Tools(0),
            models: tasks::Models::NONE,
            grants: Box::new([]),
            delegation: tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 },
            budget: tasks::Budget { spend: 0, deadline: Some(CEILING) },
            notes: tasks::Scopes(0),
            note_resources: Box::new([]),
        }
    }

    #[test]
    fn only_a_works_first_task_takes_the_starts_wall_and_a_recipe_keeps_its_own_span() {
        const SPAN: Duration = Duration::from_secs(60);
        use TemplateDeadline as Template;
        use tasks::Deadline::{Named, Span};
        for (case, template, asked, first, expected) in [
            ("the offer's ceiling is kept", Template::Given, None, true, (Some(CEILING), Named)),
            ("a wall asked", Template::Given, Some(WorkDeadline::At(ASKED)), true, (Some(ASKED), Named)),
            ("no deadline asked", Template::Given, Some(WorkDeadline::None), true, (None, Named)),
            ("a span asked", Template::Given, Some(WorkDeadline::Span(SPAN)), true, (Some(CEILING), Span(SPAN))),
            ("the named deadline asked", Template::Given, Some(WorkDeadline::Named), true, (Some(CEILING), Named)),
            ("a recipe's span", Template::Span(SPAN), None, true, (Some(CEILING), Span(SPAN))),
            (
                "a wall over a recipe's span",
                Template::Span(SPAN),
                Some(WorkDeadline::At(ASKED)),
                true,
                (Some(ASKED), Named),
            ),
            ("no deadline over a recipe's span", Template::Span(SPAN), Some(WorkDeadline::None), true, (None, Named)),
            ("a recipe with none", Template::None, None, true, (None, Named)),
            (
                "a later task's wall is not taken",
                Template::Given,
                Some(WorkDeadline::At(ASKED)),
                false,
                (Some(CEILING), Named),
            ),
            (
                "a later task's none is not taken",
                Template::Given,
                Some(WorkDeadline::None),
                false,
                (Some(CEILING), Named),
            ),
            (
                "a later task keeps its recipe's span",
                Template::Span(SPAN),
                Some(WorkDeadline::At(ASKED)),
                false,
                (Some(CEILING), Span(SPAN)),
            ),
        ] {
            let mut authority = offered();
            let given = deadline(&mut authority, template, asked, first);
            assert_eq!((authority.budget.deadline, given), expected, "{case}");
        }
    }

    #[test]
    fn a_start_keeps_its_after_order_and_names_each_task_once() {
        let kept = dependencies(&[7, 3, 7, 9, 3]);
        assert_eq!(
            kept.as_ref(),
            [core::Dependency::Existing(7), core::Dependency::Existing(3), core::Dependency::Existing(9)]
        );
        assert!(dependencies(&[]).is_empty());
    }

    #[test]
    fn a_starts_deadline_follows_its_recipe_then_the_span_or_wall_it_asked() {
        let fixed = Wall::from_nanos(900);
        let span = |seconds| Duration::from_secs(seconds);
        let given = TemplateDeadline::Given;
        let held = Some(Wall::from_nanos(500));
        for (what, template, asked, first, expected, wall) in [
            (
                "a given template takes the asked span",
                given,
                Some(WorkDeadline::Span(span(300))),
                true,
                tasks::Deadline::Span(span(300)),
                held,
            ),
            ("and no span where none is asked", given, None, true, tasks::Deadline::Named, held),
            (
                "a named wall is the first task's alone",
                given,
                Some(WorkDeadline::At(fixed)),
                true,
                tasks::Deadline::Named,
                Some(fixed),
            ),
            (
                "the later tasks keep the span of their recipe",
                TemplateDeadline::Span(span(60)),
                Some(WorkDeadline::At(fixed)),
                false,
                tasks::Deadline::Span(span(60)),
                held,
            ),
            (
                "no wall clears the first task's deadline",
                given,
                Some(WorkDeadline::None),
                true,
                tasks::Deadline::Named,
                None,
            ),
            (
                "a recipe span wins over an asked span",
                TemplateDeadline::Span(span(60)),
                Some(WorkDeadline::Span(span(300))),
                true,
                tasks::Deadline::Span(span(60)),
                held,
            ),
            ("a recipe with none clears the wall", TemplateDeadline::None, None, true, tasks::Deadline::Named, None),
        ] {
            let mut authority = goal_hold::holder(Box::new([])).authority;
            authority.budget.deadline = held;
            assert_eq!(deadline(&mut authority, template, asked, first), expected, "{what}");
            assert_eq!(authority.budget.deadline, wall, "{what}: the wall");
        }
    }
}
