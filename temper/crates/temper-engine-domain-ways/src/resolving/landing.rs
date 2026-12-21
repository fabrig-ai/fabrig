//! Landing members are layered; path rules only add to the result.
use super::{Resolving, Unresolved, WorkValues, template};
use alloc::boxed::Box;
use skein_lib::{Decimal, List, bytes};
use temper_protocol_temper_dir::{
    Approval, CatchUp, Defaults, Executor, Freshness, GateFrom, Holding, Into, Landing, Name, Producer, Questions,
    Recipe, ResolvedLanding, Way, WayChange, WayGate, WayLlm, WayRule, WaysToml,
};

use temper_protocol_ways::{Grant, GrantValue};

#[derive(Debug)]
pub struct CharterNames<'a> {
    pub project: &'a [Name],
    pub composed: &'a [(Name, Name)],
    pub deployment: &'a [(Name, u32)],
}

#[derive(Debug)]
pub struct ChangeResolving<'a> {
    pub ways: Option<&'a WaysToml>,
    pub stock: bool,
    pub values: &'a WorkValues,
    pub charters: CharterNames<'a>,
}

pub(super) fn resolve(
    input: &ChangeResolving<'_>,
    way: &Way,
    row: &Recipe,
    stock: &Defaults,
    stock_tasks: &[Recipe],
) -> Result<WayChange, Unresolved> {
    resolve_with(
        &Inputs {
            way,
            ways: input.ways,
            stock_way: input.stock,
            values: input.values,
            bindings: Some(&input.charters),
        },
        row,
        stock,
        stock_tasks,
    )
}

// Landing text is also resolved before admission, when no charter has been bound.
pub(crate) struct Inputs<'a> {
    pub way: &'a Way,
    pub ways: Option<&'a WaysToml>,
    pub stock_way: bool,
    pub values: &'a WorkValues,
    pub bindings: Option<&'a CharterNames<'a>>,
}

pub(crate) fn resolve_with(
    input: &Inputs<'_>,
    row: &Recipe,
    stock: &Defaults,
    stock_tasks: &[Recipe],
) -> Result<WayChange, Unresolved> {
    let way = input.way;
    let into = row.into.unwrap_or(Into::Base);
    let defaults = match input.ways {
        Some(ways) => &ways.defaults,
        None => stock,
    };
    let (project_landing, stock_landing, project_gates, stock_gates) = match into {
        Into::Base => (&defaults.landing_base, &stock.landing_base, &defaults.gates_base, &stock.gates_base),
        Into::Parent => (&defaults.landing_held, &stock.landing_held, &defaults.gates_held, &stock.gates_held),
    };
    let landing = landing(input.values, into, &row.landing, project_landing, stock_landing);
    let (producer, producer_recipe, producer_llm, producer_doing) = match &row.producer {
        Some(Producer::Recipe(name)) => {
            let producer = named(&way.tasks, name)?;
            (
                Some(template::gate_charter(input.bindings, &way.name, producer, input.stock_way)?),
                Some(producer.name.clone()),
                models(producer),
                producer.doing.clone(),
            )
        }
        Some(Producer::Handed) | None => (None, None, None, None),
    };
    let handed = row.producer == Some(Producer::Handed);
    let mut gates = List::with_capacity(17);
    if let Some(names) = &row.gates {
        for name in names {
            let recipe = named(&way.tasks, name)?;
            gates
                .push(gate(input.bindings, &way.name, recipe, input.stock_way, GateFrom::Way, false)?)
                .expect("the reader bounds way gates");
        }
    } else {
        let names = project_gates.as_deref().or(stock_gates.as_deref()).unwrap_or_default();
        for name in names {
            add_default(input, &way.name, stock_tasks, &mut gates, name, false)?;
        }
    }
    let mut rules = List::with_capacity(8);
    for rule in &defaults.rules {
        let names = rule.gates.as_deref().unwrap_or_default();
        for name in names {
            add_default(input, &way.name, stock_tasks, &mut gates, name, true)?;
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
    let priority = if row.executor == Executor::Change {
        if row.name == way.start { input.values.priority.or(row.priority) } else { row.priority }
    } else {
        None
    };
    Ok(WayChange {
        into,
        producer,
        producer_recipe,
        producer_llm,
        producer_doing,
        handed,
        questions: Questions::Up,
        landing,
        gates: gates.into_boxed(),
        rules: rules.into_boxed(),
        priority,
        share: row.share.clone(),
        catch_up: row.catch_up.unwrap_or(CatchUp::WhenNeeded),
    })
}

fn landing(values: &WorkValues, into: Into, way: &Landing, defaults: &Landing, stock: &Landing) -> ResolvedLanding {
    let (ci, up_to_date, approvals) = match into {
        Into::Base => (values.ci, values.up_to_date, values.approvals.as_deref()),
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

/// Compare a role's named values with the landing they would replace. The floor and
/// path rules are additive; neither is part of the value the work can replace.
#[must_use]
pub fn loosens(input: &Resolving<'_>, way: &Way, grant: &Grant) -> Option<Box<[u8]>> {
    let values = input.values;
    let ci = values.ci == Some(false) && grant.gives(GrantValue::Ci) == Some(true);
    let up_to_date = values.up_to_date == Some(false) && grant.gives(GrantValue::UpToDate) == Some(true);
    let approvals = grant.gives(GrantValue::Approvals) == Some(true) && values.approvals.is_some();
    if !ci && !up_to_date && !approvals {
        return None;
    }
    let (stock, _) = temper_protocol_temper_dir::stock_defaults();
    let defaults = match input.ways {
        Some(ways) => &ways.defaults,
        None => &stock,
    };
    for recipe in &way.tasks {
        if (recipe.executor != Executor::Change && recipe.holds != Some(Holding::Branch))
            || recipe.into == Some(Into::Parent)
        {
            continue;
        }
        let below =
            landing(&WorkValues::EMPTY, Into::Base, &recipe.landing, &defaults.landing_base, &stock.landing_base);
        let value = if ci && below.ci {
            Some(b"ci: false would loosen true".as_slice().into())
        } else if up_to_date && below.up_to_date {
            Some(b"up_to_date: false would loosen true".as_slice().into())
        } else if approvals {
            approval_loosens(values.approvals.as_deref().expect("approval override"), &below.approvals)
        } else {
            None
        };
        if let Some(value) = value {
            return Some(bytes::concat(&[&value, b" for base landing of recipe `", &recipe.name, b"`"]));
        }
    }
    None
}

fn approval_loosens(given: &[Approval], below: &[Approval]) -> Option<Box<[u8]>> {
    for required in below {
        let mut provided = None;
        for approval in given {
            if approval.role == required.role {
                provided = Some(approval);
                break;
            }
        }
        let (people, freshness) = match provided {
            Some(approval) => (approval.people, approval.freshness),
            None => (0, Freshness::Clean),
        };
        if people < required.people || (freshness == Freshness::Clean && required.freshness == Freshness::Exact) {
            let role = Decimal::of(u64::from(required.role));
            let role = if required.role == 0 { b"owner" } else { role.as_bytes() };
            return Some(bytes::concat(&[
                b"approvals: ",
                role,
                b" would get ",
                Decimal::of(u64::from(people)).as_bytes(),
                freshness_words(freshness),
                b" but the layers below require ",
                Decimal::of(u64::from(required.people)).as_bytes(),
                freshness_words(required.freshness),
            ]));
        }
    }
    None
}

fn freshness_words(freshness: Freshness) -> &'static [u8] {
    match freshness {
        Freshness::Exact => b" exact",
        Freshness::Clean => b" clean",
    }
}

fn add_default(
    input: &Inputs<'_>,
    way: &[u8],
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
        .push(gate(input.bindings, way, recipe, stock, GateFrom::Defaults, path_only)?)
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
    charters: Option<&CharterNames<'_>>,
    way: &[u8],
    recipe: &Recipe,
    stock: bool,
    from: GateFrom,
    path_only: bool,
) -> Result<WayGate, Unresolved> {
    Ok(WayGate {
        from,
        name: recipe.name.clone(),
        charter: template::gate_charter(charters, way, recipe, stock)?,
        path_only,
        advisory: recipe.advisory.unwrap_or(false),
        freshness: recipe.freshness.unwrap_or(Freshness::Clean),
        lens: recipe.lens.clone(),
        max_verdicts: recipe.max_verdicts,
        llm: models(recipe),
        doing: recipe.doing.clone(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use jig_domain_core_vocabulary::tasks::PersonAddress;
    use temper_protocol_temper_dir::{read_way, read_ways_toml};
    use temper_protocol_ways::read_grant;

    const WAY: &[u8] = b"protected";
    const OWNER: Approval = Approval { role: 0, people: 1, freshness: Freshness::Clean };

    fn loosening(values: &WorkValues, recipe_landing: &[u8]) -> Option<Box<[u8]>> {
        let text = bytes::concat(&[
            b"headline = 'Protected change'\nstart = 'change'\n[tasks.change]\nexecutor = 'change'\nproducer = 'build'\n",
            recipe_landing,
            b"\n[tasks.build]\nexecutor = { agent = 'implementer' }\ncontract = 'change'\n",
        ]);
        let way = read_way(WAY, &text).expect("change way");
        let ways = read_ways_toml(b"offer = ['protected']\n[defaults]\nlanding = { base = { ci = false } }\n")
            .expect("project's landing defaults");
        let grant = read_grant(b"Watch\n\nWays: protected\nMay tighten: ci, approvals\n")
            .expect("role grant")
            .expect("the role names its ways");
        let input = Resolving {
            ways: Some(&ways),
            stock: false,
            name: WAY.into(),
            source: Box::default(),
            revision: 1,
            values,
            charters: &[],
            composed: &[],
            deployment: &[],
            shapes: &[],
            text_bytes: 0,
            requester: PersonAddress::Person(1),
            forge: 1,
        };
        loosens(&input, &way, &grant)
    }

    #[test]
    fn tighten_only_ci_cannot_weaken_the_recipes_base_rule() {
        for (ci, rule, expected) in [
            (
                false,
                b"landing = { ci = true }".as_slice(),
                Some(b"ci: false would loosen true for base landing of recipe `change`".as_slice()),
            ),
            (false, b"", None),
            (true, b"", None),
            (true, b"landing = { ci = true }", None),
        ] {
            let values = WorkValues { ci: Some(ci), ..WorkValues::EMPTY };
            assert_eq!(loosening(&values, rule).as_deref(), expected, "ci {ci} over {rule:?}");
        }
    }

    #[test]
    fn tighten_only_approvals_cannot_weaken_the_recipes_base_rule() {
        const PRESENT: &[u8] = b"landing = { approvals = [{ role = 'owner', people = 1 }] }";
        const EXACT: &[u8] = b"landing = { approvals = [{ role = 'owner', people = 1, freshness = 'exact' }] }";
        for (given, rule, expected) in [
            (
                [].as_slice(),
                PRESENT,
                Some(b"approvals: owner would get 0 clean but the layers below require 1 clean for base landing of recipe `change`".as_slice()),
            ),
            (
                [OWNER].as_slice(),
                EXACT,
                Some(b"approvals: owner would get 1 clean but the layers below require 1 exact for base landing of recipe `change`".as_slice()),
            ),
            ([OWNER].as_slice(), PRESENT, None),
            ([OWNER].as_slice(), b"".as_slice(), None),
            ([Approval { freshness: Freshness::Exact, ..OWNER }].as_slice(), EXACT, None),
        ] {
            let values = WorkValues { approvals: Some(given.into()), ..WorkValues::EMPTY };
            assert_eq!(loosening(&values, rule).as_deref(), expected, "{given:?} over {rule:?}");
        }
    }
}
