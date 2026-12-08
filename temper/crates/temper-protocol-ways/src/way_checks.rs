//! Agreement of recipes, guardrails and charter links (temper/docs/design/protocol/way-file.md, 3.2–3.3 and 9).
use crate::way_toml::{File, member};
use crate::{ContractKind, Executor, ExitKind, Holding, Into, Producer, Recipe, Way, exit_kind};
use skein_lib::{Set, bytes};
use skein_toml::Table;

#[expect(clippy::manual_find, reason = "step code walks recipes without closures")]
#[must_use]
pub fn find<'a>(tasks: &'a [Recipe], name: &[u8]) -> Option<&'a Recipe> {
    for task in tasks {
        if task.name.as_ref() == name {
            return Some(task);
        }
    }
    None
}

pub(crate) fn agree(file: &mut File, way: &Way, tasks: Table) {
    for recipe in &way.tasks {
        let table = file.table_at(tasks, &recipe.name).expect("a read recipe has its table");
        if recipe.holds == Some(Holding::Branch) {
            if !recipe.is_tracked() {
                file.faults
                    .add(file.at(table, b"tracked"), member(b"tracked", b"an agent holding a branch is tracked"));
            }
            if recipe.executor == Executor::Gathering && recipe.into == Some(Into::Parent) {
                file.faults.add(file.at(table, b"into"), member(b"into", b"a gathering's branch lands into `base`"));
            }
            if recipe.conversation == Some(true) {
                file.faults.add(
                    file.at(table, b"conversation"),
                    member(b"conversation", b"a conversation cannot hold a branch"),
                );
            }
        }
        if let Executor::Agent { llm: Some(llm), .. } = &recipe.executor
            && llm.later.is_some()
            && (is_producer(&way.tasks, &recipe.name) || is_gate(&way.tasks, &recipe.name))
        {
            let executor = file.table_at(table, b"executor").expect("a model choice has an executor table");
            if let Some(raw) = file.value(executor, b"later") {
                crate::way_llm::refuse_later(file, raw);
            }
        }
        if recipe.priority.is_some()
            && !recipe.is_tracked()
            && let Executor::Agent { .. } | Executor::Person = recipe.executor
        {
            let why = bytes::concat(&[b"only tracked work has a priority; `", &recipe.name, b"` isn't tracked"]);
            file.faults.add(file.at(table, b"priority"), member(b"priority", &why));
        }
        check_procedure(file, way, table, recipe);
        check_gate_members(file, way, table, recipe);
        for edge in recipe.delegates.as_deref().unwrap_or_default() {
            let delegates = file.table_at(table, b"delegates").expect("the recipe has a delegates table");
            link(file, way, recipe, b"delegates", &edge.recipe, file.at(delegates, &edge.recipe));
        }
        if let Some(child) = &recipe.gathers {
            link(file, way, recipe, b"gathers", child, file.at(table, b"gathers"));
        }
    }
    if let Some(start) = find(&way.tasks, &way.start)
        && lands_into_parent(start)
        && !is_handed_change(start)
    {
        let why = if start.executor == Executor::Change {
            b"a change into `parent` needs a starter holding a branch".as_slice()
        } else {
            b"a branch into `parent` needs a starter holding a branch"
        };
        file.faults.add(file.at(file.doc.root(), b"start"), member(b"start", why));
    }
}

pub(crate) fn check_handed(file: &mut File, way: &Way, tasks: Table) {
    let landing = exit_kind(way) == Some(ExitKind::Landing);
    for recipe in &way.tasks {
        if !is_handed_change(recipe) {
            continue;
        }
        let table = file.table_at(tasks, &recipe.name).expect("a read recipe has its table");
        let start_of_exit = landing && recipe.name == way.start;
        if !start_of_exit {
            file.faults.add(
                file.at(table, b"producer"),
                member(b"producer", b"a handed change must be the start of a way taking `[\"diff\"]`"),
            );
        }
        if recipe.into != Some(Into::Base) {
            let at = if recipe.into.is_some() { file.at(table, b"into") } else { file.at(table, b"producer") };
            file.faults.add(at, member(b"into", b"a handed change lands into `base`"));
        }
    }
}

pub(crate) fn is_handed_change(recipe: &Recipe) -> bool {
    recipe.executor == Executor::Change && recipe.producer == Some(Producer::Handed)
}

fn check_procedure(file: &mut File, way: &Way, table: Table, recipe: &Recipe) {
    if let Some(Producer::Recipe(name)) = &recipe.producer {
        let good = if let Some(producer) = find(&way.tasks, name) {
            agent(producer) && producer.contract == Some(ContractKind::Change)
        } else {
            false
        };
        if !good {
            let why = bytes::concat(&[b"`producer` names `", name, b"`, not an agent with `contract = \"change\"`"]);
            file.faults.add(file.at(table, b"producer"), why);
        }
    }
    if recipe.contract == Some(ContractKind::Change) && !is_producer(&way.tasks, &recipe.name) {
        file.faults.add(
            file.at(table, b"contract"),
            member(b"contract", b"a change result must be named as a change's producer"),
        );
    }
    for name in recipe.gates.as_deref().unwrap_or_default() {
        let good = if let Some(gate) = find(&way.tasks, name) {
            agent(gate) && gate.contract == Some(ContractKind::Verdict) && gate.labels.is_none()
        } else {
            false
        };
        if !good {
            let why = bytes::concat(&[
                b"`gates` names `",
                name,
                b"`, not an agent with `contract = \"verdict\"` and no labels",
            ]);
            file.faults.add(file.name_line(table, b"gates", name), why);
        }
    }
}

fn check_gate_members(file: &mut File, way: &Way, table: Table, recipe: &Recipe) {
    if recipe.max_verdicts.is_some() {
        check_capped_review(file, way, table, recipe);
    }
    if recipe.lens.is_none() && recipe.advisory.is_none() && recipe.freshness.is_none() {
        return;
    }
    if is_gate(&way.tasks, &recipe.name) {
        return;
    }
    let members: &[(&[u8], bool)] = &[
        (b"lens", recipe.lens.is_some()),
        (b"advisory", recipe.advisory.is_some()),
        (b"freshness", recipe.freshness.is_some()),
    ];
    for &(key, present) in members {
        if present {
            let why =
                bytes::concat(&[b"`", key, b"`: `", &recipe.name, b"` is not named in a change's or branch's `gates`"]);
            file.faults.add(file.at(table, key), why);
        }
    }
}

fn check_capped_review(file: &mut File, way: &Way, table: Table, recipe: &Recipe) {
    let mut named = false;
    let mut only_produced_changes = true;
    for task in &way.tasks {
        for gate in task.gates.as_deref().unwrap_or_default() {
            if gate == &recipe.name {
                named = true;
                match &task.producer {
                    Some(Producer::Recipe(_)) if task.executor == Executor::Change => {}
                    Some(Producer::Recipe(_) | Producer::Handed) | None => only_produced_changes = false,
                }
            }
        }
    }
    if !named || !only_produced_changes || recipe.advisory == Some(true) || recipe.name == way.start {
        let key = b"max_verdicts";
        let why = b"only for a blocking review used solely in the `gates` of agent-produced changes";
        file.faults.add(file.at(table, key), member(key, why));
    }
}

fn agent(recipe: &Recipe) -> bool {
    match recipe.executor {
        Executor::Agent { .. } => true,
        Executor::Change | Executor::Gathering | Executor::Person => false,
    }
}

fn is_producer(tasks: &[Recipe], name: &[u8]) -> bool {
    for task in tasks {
        if let Some(Producer::Recipe(producer)) = &task.producer
            && producer.as_ref() == name
        {
            return true;
        }
    }
    false
}

fn is_gate(tasks: &[Recipe], name: &[u8]) -> bool {
    for task in tasks {
        for gate in task.gates.as_deref().unwrap_or_default() {
            if gate.as_ref() == name {
                return true;
            }
        }
    }
    false
}

fn lands_into_parent(recipe: &Recipe) -> bool {
    // A gathering's own destination is checked at its `into`.
    recipe.into == Some(Into::Parent) && recipe.executor != Executor::Gathering
}

fn link(file: &mut File, way: &Way, parent: &Recipe, key: &[u8], name: &[u8], at: u32) {
    let Some(child) = find(&way.tasks, name) else {
        file.faults.add(at, bytes::concat(&[b"`", key, b"` names `", name, b"`, which is no recipe of this way"]));
        return;
    };
    if is_producer(&way.tasks, name) || is_gate(&way.tasks, name) {
        file.faults.add(at, bytes::concat(&[b"`", key, b"` names `", name, b"`, a procedure's producer or gate"]));
    }
    if key == b"gathers" && parent.holds == Some(Holding::Branch) && !lands_into_parent(child) {
        file.faults.add(
            at,
            bytes::concat(&[
                b"`gathers` names `",
                name,
                b"`, which does not land into the gathering's branch; it needs `into = \"parent\"`",
            ]),
        );
    }
    if lands_into_parent(child) && parent.holds != Some(Holding::Branch) {
        file.faults.add(
            at,
            bytes::concat(&[
                b"`",
                key,
                b"` starts `",
                name,
                b"` into `parent`, but `",
                &parent.name,
                b"` holds no branch",
            ]),
        );
    }
}

pub(crate) fn depth(file: &mut File, way: &Way) {
    // At most five breadth levels. A cycle remains in the frontier past level four.
    let mut level = Set::with_capacity(crate::way_recipe::TASKS);
    level.insert(way.start.as_ref()).expect("one starting recipe");
    for _ in 0_u32..4 {
        let mut next = Set::with_capacity(crate::way_recipe::TASKS);
        for name in &level {
            if let Some(recipe) = find(&way.tasks, name) {
                if let Some(child) = recipe.gathers.as_deref()
                    && find(&way.tasks, child).is_some()
                {
                    next.insert(child).expect("at most eight recipes at a level");
                }
                for edge in recipe.delegates.as_deref().unwrap_or_default() {
                    if find(&way.tasks, &edge.recipe).is_some() {
                        next.insert(edge.recipe.as_ref()).expect("at most eight recipes at a level");
                    }
                }
            }
        }
        level = next;
    }
    if !level.is_empty() {
        file.faults.add(
            file.at(file.doc.root(), b"start"),
            bytes::copy_of(b"the task tree is deeper than 4 (a cycle is also too deep)"),
        );
    }
}
