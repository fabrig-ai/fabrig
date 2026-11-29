//! Map the way's executors and flags to jig's work templates (temper/docs/design/domain/ways/README.md, 4–5).
use super::landing::CharterNames;
use super::{Resolving, Unresolved, WorkDeadline};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::{GATHERING, RECURRING, settings::templates::Template};
use jig_domain_tasks::{
    Closer, Contract, EndedBy, Flags, RecipeCharter, RecipeExecutor, RecipeTemplate, ResultsWake, Symbol,
    TemplateBudget, TemplateDeadline, Verdict, WakePolicy, WakeRule,
};
use skein_lib::{Duration, List};
use temper_engine_domain_forge_vocabulary::{COPY_SYMBOL, GOAL_BRANCH_SYMBOL};
use temper_protocol_temper_dir::{
    AgentCharter, CharterScope, ContractKind, Executor, GateCharter, Holding, Recipe, Wake,
};

// Forge procedure, closer and holding symbol also used by the root's change and goal builders.
pub(crate) const CHANGE_CODE: u32 = 2;
pub(crate) const GOAL_CLOSER_CODE: u32 = 6;

pub(super) fn resolve(input: &Resolving<'_>, row: &Recipe, start: bool) -> Result<RecipeTemplate, Unresolved> {
    let conversation = row.conversation.unwrap_or(false);
    let branch = row.holds == Some(Holding::Branch);
    let copy = row.holds == Some(Holding::Copy);
    let number = match row.executor {
        Executor::Gathering => 8,
        Executor::Agent { .. } if conversation => 1,
        Executor::Agent { .. } | Executor::Person | Executor::Change => 2,
    };
    let shape = named_shape(input.shapes, number);
    let Contract::Report { words } = shape.contract else {
        unreachable!("the deployment's chat, goal and milestone shapes supply the report byte limit")
    };
    let tracked = match row.executor {
        Executor::Gathering => true,
        Executor::Agent { .. } | Executor::Person => row.tracked.unwrap_or(branch),
        Executor::Change => false,
    };
    let mut template = RecipeTemplate {
        executor: executor(input, row)?,
        contract: contract(input, row, words),
        shallower: shape.shallower,
        budget: match row.budget {
            Some(amount) => TemplateBudget::Amount(amount),
            None => TemplateBudget::Given,
        },
        deadline: match row.deadline {
            Some(seconds) => TemplateDeadline::Span(Duration::from_secs(u64::from(seconds))),
            None => shape.deadline,
        },
        tracked: if tracked {
            Some(match row.priority.or(shape.tracked) {
                Some(priority) => priority,
                None => named_shape(input.shapes, 2).tracked.unwrap_or(1),
            })
        } else {
            None
        },
        flags: shape.flags,
        label: shape.label,
        grace: shape.grace,
        llm: None,
        resources: shape.resources.clone(),
        wake: None,
    };
    if let Some(wakes) = &row.wakes {
        template.wake = Some(wake(wakes));
    }
    template.flags.conversation = conversation;
    template.flags.ended_by = match row.executor {
        Executor::Gathering => EndedBy::Requester,
        Executor::Agent { .. } if branch => EndedBy::Closer(Closer { connector: input.forge, code: GOAL_CLOSER_CODE }),
        Executor::Agent { .. } if conversation && !copy => EndedBy::Requester,
        Executor::Person | Executor::Agent { .. } | Executor::Change => EndedBy::Result,
    };
    if conversation {
        template.flags.listed = true;
    }
    if branch {
        template.resources =
            with_symbol(Symbol { connector: input.forge, symbol: GOAL_BRANCH_SYMBOL }, &template.resources);
    }
    if copy {
        // jig subtracts this many levels, saturating at zero even for a root
        // made from its person's offer. A zero-depth creator cannot create a leaf.
        template.shallower = u32::MAX;
        template.resources = Box::new([Symbol { connector: input.forge, symbol: COPY_SYMBOL }]);
    }
    if row.executor == Executor::Change {
        template.shallower = 1;
        template.flags = Flags::PLAIN;
        template.label = 0;
        template.grace = None;
        template.resources = Box::default();
        template.wake = Some(WakePolicy::DEFAULT);
    }
    if start {
        if let Some(budget) = input.values.budget {
            template.budget = budget;
        }
        if let Some(deadline) = input.values.deadline {
            template.deadline = match deadline {
                WorkDeadline::Named | WorkDeadline::At(_) | WorkDeadline::None => TemplateDeadline::Given,
                WorkDeadline::Span(span) => TemplateDeadline::Span(span),
            };
        }
        if let Some(priority) = input.values.priority
            && template.tracked.is_some()
        {
            template.tracked = Some(priority);
        }
    }
    Ok(template)
}

fn with_symbol(symbol: Symbol, resources: &[Symbol]) -> Box<[Symbol]> {
    if resources.contains(&symbol) {
        return Box::from(resources);
    }
    let capacity = u32::try_from(resources.len()).expect("the deployment bounds template resources").saturating_add(1);
    let mut holds = List::with_capacity(capacity);
    for resource in resources {
        holds.push(*resource).expect("a slot per shape resource");
    }
    holds.push(symbol).expect("a slot for the branch");
    holds.into_boxed()
}

fn named_shape(shapes: &[Template], number: u32) -> &Template {
    for template in shapes {
        if template.number == number {
            return template;
        }
    }
    unreachable!("the deployment supplies the chat, goal and milestone templates")
}

fn executor(input: &Resolving<'_>, row: &Recipe) -> Result<RecipeExecutor, Unresolved> {
    Ok(match row.executor {
        Executor::Change => RecipeExecutor::Procedure { connector: input.forge, code: CHANGE_CODE },
        Executor::Gathering => RecipeExecutor::Procedure { connector: RECURRING, code: GATHERING },
        Executor::Person => RecipeExecutor::Person(input.requester),
        Executor::Agent { .. } => {
            RecipeExecutor::Agent(charter(&input.charter_names(), &input.name, row, input.stock)?)
        }
    })
}

fn charter(
    input: &CharterNames<'_>,
    name_of_way: &[u8],
    row: &Recipe,
    stock: bool,
) -> Result<RecipeCharter, Unresolved> {
    let Executor::Agent { charter, settings, .. } = &row.executor else {
        return Err(Unresolved::NoCharter(row.name.clone()));
    };
    if let Some(settings) = settings {
        deployment(input, settings)?;
    }
    match charter {
        AgentCharter::Named(name) if stock => Ok(RecipeCharter::Deployment(deployment(input, name)?)),
        AgentCharter::Named(name) if input.project.contains(name) => Ok(RecipeCharter::Project(name.clone())),
        AgentCharter::Named(name) => Err(Unresolved::NoCharter(name.clone())),
        AgentCharter::Composed { .. } => {
            for (way, recipe) in input.composed {
                if way.as_ref() == name_of_way && recipe == &row.name {
                    return Ok(RecipeCharter::Composed);
                }
            }
            Err(Unresolved::NoCharter(row.name.clone()))
        }
    }
}

fn deployment(input: &CharterNames<'_>, name: &temper_protocol_temper_dir::Name) -> Result<u32, Unresolved> {
    for (charter, number) in input.deployment {
        if charter == name {
            return Ok(*number);
        }
    }
    Err(Unresolved::NoCharter(name.clone()))
}

pub(super) fn gate_charter(
    input: &CharterNames<'_>,
    way: &[u8],
    row: &Recipe,
    stock: bool,
) -> Result<GateCharter, Unresolved> {
    let resolved = charter(input, way, row, stock)?;
    let Executor::Agent { charter, .. } = &row.executor else { unreachable!("only agents resolve to a charter") };
    Ok(match resolved {
        RecipeCharter::Project(name) => GateCharter { name, scope: CharterScope::Project },
        RecipeCharter::Deployment(_) => {
            let AgentCharter::Named(name) = charter else { unreachable!("a deployment charter has a name") };
            GateCharter { name: name.clone(), scope: CharterScope::Deployment }
        }
        RecipeCharter::Composed => GateCharter { name: row.name.clone(), scope: CharterScope::Composed },
    })
}

fn contract(input: &Resolving<'_>, row: &Recipe, words: u32) -> Contract {
    let kind = match row.executor {
        Executor::Change => return change(input.forge, 1, words),
        Executor::Gathering => return Contract::Report { words },
        Executor::Person => row.contract.unwrap_or(ContractKind::Verdict),
        Executor::Agent { .. } => row.contract.unwrap_or(ContractKind::Report),
    };
    match kind {
        ContractKind::Report => Contract::Report { words },
        ContractKind::Change => change(input.forge, 2, words),
        ContractKind::Verdict => {
            // Jig retains numbered choices, not their labels. Codes follow the way's label order.
            let count = match &row.labels {
                Some(labels) => u32::try_from(labels.len()).expect("the reader bounds the labels"),
                None => 2,
            };
            let mut choices = List::with_capacity(count);
            for code in 1..=count {
                choices.push(Verdict { code, words, followups: 0, fields: Box::default() }).expect("a slot per choice");
            }
            Contract::Verdict { choices: choices.into_boxed() }
        }
    }
}

fn change(connector: u16, kind: u16, words: u32) -> Contract {
    Contract::Change { connector, kind, words, choices: Box::default() }
}

fn wake(wakes: &[Wake]) -> WakePolicy {
    let mut policy = WakePolicy {
        words: WakeRule::Never,
        notices: WakeRule::Never,
        news: WakeRule::Never,
        results: ResultsWake::Never,
        questions: false,
        answers: false,
        timers: false,
    };
    for reason in wakes {
        match reason {
            Wake::Results => policy.results = ResultsWake::Each,
            Wake::Questions => {
                policy.questions = true;
                policy.answers = true;
            }
            Wake::News => policy.news = WakeRule::Immediate,
            Wake::Words => policy.words = WakeRule::Immediate,
            Wake::Timers => policy.timers = true,
        }
    }
    policy
}
