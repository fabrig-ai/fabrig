//! Landing members are layered; path rules only add to the result (temper/docs/design/domain/ways/README.md, 3 and 7).
use super::{Resolving, Unresolved, template};
use alloc::boxed::Box;
use skein_lib::{List, bytes};
use temper_protocol_temper_dir::{
    Defaults, Executor, Freshness, GateFrom, Into, Landing, Recipe, ResolvedLanding, WayChange, WayGate, WayLlm,
    WayRule,
};

pub(super) fn resolve(
    input: &Resolving<'_>,
    row: &Recipe,
    stock: &Defaults,
    stock_tasks: &[Recipe],
) -> Result<WayChange, Unresolved> {
    let into = row.into.unwrap_or(Into::Base);
    let defaults = match input.ways {
        Some(ways) => &ways.defaults,
        None => stock,
    };
    let (project_landing, stock_landing, project_gates, stock_gates) = match into {
        Into::Base => (&defaults.landing_base, &stock.landing_base, &defaults.gates_base, &stock.gates_base),
        Into::Parent => (&defaults.landing_held, &stock.landing_held, &defaults.gates_held, &stock.gates_held),
    };
    let landing = landing(input, into, &row.landing, project_landing, stock_landing);
    let project_questions = match input.ways {
        Some(ways) => ways.defaults.questions,
        None => None,
    };
    let questions = row.questions.or(project_questions).unwrap_or(input.questions);
    let (producer, producer_llm) = match &row.producer {
        Some(name) => {
            let producer = named(&input.way.tasks, name)?;
            (Some(template::gate_charter(input, producer, input.stock)?), models(producer))
        }
        None => (None, None),
    };
    let mut gates = List::with_capacity(17);
    if let Some(names) = &row.gates {
        for name in names {
            let recipe = named(&input.way.tasks, name)?;
            gates.push(gate(input, recipe, input.stock, GateFrom::Way, false)?).expect("the reader bounds way gates");
        }
    } else {
        let names = project_gates.as_deref().or(stock_gates.as_deref()).unwrap_or_default();
        for name in names {
            add_default(input, stock_tasks, &mut gates, name, false)?;
        }
    }
    let mut rules = List::with_capacity(8);
    for rule in &defaults.rules {
        let names = rule.gates.as_deref().unwrap_or_default();
        for name in names {
            add_default(input, stock_tasks, &mut gates, name, true)?;
        }
        let mut patterns = List::with_capacity(36);
        for set_name in &rule.sets {
            for set in &defaults.sets {
                if set.name != *set_name {
                    continue;
                }
                for pattern in &set.patterns {
                    patterns.push(pattern.clone()).expect("six sets of at most six patterns");
                }
                break;
            }
        }
        rules
            .push(WayRule {
                patterns: patterns.into_boxed(),
                unless_only: rule.unless_only.unwrap_or(false),
                ci: rule.ci.unwrap_or(false),
                up_to_date: rule.up_to_date.unwrap_or(false),
                approvals: rule.approvals.clone().unwrap_or_default(),
                gates: rule.gates.clone().unwrap_or_default(),
            })
            .expect("the reader bounds the rules");
    }
    Ok(WayChange {
        into,
        producer,
        producer_llm,
        questions,
        landing,
        gates: gates.into_boxed(),
        rules: rules.into_boxed(),
    })
}

fn landing(input: &Resolving<'_>, into: Into, way: &Landing, defaults: &Landing, stock: &Landing) -> ResolvedLanding {
    let (ci, up_to_date, approvals) = match into {
        Into::Base => (input.values.ci, input.values.up_to_date, input.values.approvals.as_deref()),
        Into::Parent => (None, None, None),
    };
    ResolvedLanding {
        ci: ci.or(way.ci).or(defaults.ci).or(stock.ci).unwrap_or(false),
        up_to_date: up_to_date.or(way.up_to_date).or(defaults.up_to_date).or(stock.up_to_date).unwrap_or(false),
        approvals: Box::from(
            approvals
                .or(way.approvals.as_deref())
                .or(defaults.approvals.as_deref())
                .or(stock.approvals.as_deref())
                .unwrap_or_default(),
        ),
    }
}

fn add_default(
    input: &Resolving<'_>,
    stock_tasks: &[Recipe],
    gates: &mut List<WayGate>,
    name: &[u8],
    path_only: bool,
) -> Result<(), Unresolved> {
    for gate in gates.as_slice() {
        if gate.from == GateFrom::Defaults && gate.name.as_ref() == name {
            return Ok(());
        }
    }
    let project = match input.ways {
        Some(ways) => find(&ways.tasks, name),
        None => None,
    };
    let (recipe, stock) = match project {
        Some(recipe) => (recipe, false),
        None => (named(stock_tasks, name)?, true),
    };
    gates
        .push(gate(input, recipe, stock, GateFrom::Defaults, path_only)?)
        .expect("eight way, eight defaults, and one stock gate");
    Ok(())
}

fn models(recipe: &Recipe) -> Option<WayLlm> {
    match &recipe.executor {
        Executor::Agent { llm, .. } => llm.clone(),
        Executor::Gathering | Executor::Person | Executor::Change => None,
    }
}

fn gate(
    input: &Resolving<'_>,
    recipe: &Recipe,
    stock: bool,
    from: GateFrom,
    path_only: bool,
) -> Result<WayGate, Unresolved> {
    Ok(WayGate {
        from,
        name: recipe.name.clone(),
        charter: template::gate_charter(input, recipe, stock)?,
        path_only,
        advisory: recipe.advisory.unwrap_or(false),
        freshness: recipe.freshness.unwrap_or(Freshness::Clean),
        lens: recipe.lens.clone(),
        llm: models(recipe),
    })
}

fn named<'a>(tasks: &'a [Recipe], name: &[u8]) -> Result<&'a Recipe, Unresolved> {
    match find(tasks, name) {
        Some(task) => Ok(task),
        None => Err(Unresolved::NoCharter(bytes::copy_of(name))),
    }
}

#[expect(clippy::manual_find, reason = "step code scans the reader's named recipes without a closure")]
fn find<'a>(tasks: &'a [Recipe], name: &[u8]) -> Option<&'a Recipe> {
    for task in tasks {
        if task.name.as_ref() == name {
            return Some(task);
        }
    }
    None
}
