//! Agreement of recipes, guardrails and charter links (temper/docs/design/protocol/way-file.md, 3.2–3.3 and 9).
use crate::reading::{Kept, Reading};
use crate::way_toml::{File, as_table, line, member};
use crate::{AgentCharter, CHARTERS, ContractKind, DeploymentCharters, Executor, Into, Recipe, Way};
use jig_domain_people::settings::is_name;
use skein_lib::{Set, bytes};
use skein_toml::Table;

#[expect(clippy::manual_find, reason = "step code walks recipes without closures")]
pub(crate) fn find<'a>(tasks: &'a [Recipe], name: &[u8]) -> Option<&'a Recipe> {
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
        if recipe.holds_branch == Some(true) {
            if !recipe.is_tracked() {
                file.faults
                    .add(file.at(table, b"tracked"), member(b"tracked", b"an agent holding a branch is tracked"));
            }
            if recipe.conversation == Some(true) {
                file.faults.add(
                    file.at(table, b"conversation"),
                    member(b"conversation", b"a conversation cannot hold a branch"),
                );
            }
        }
        check_procedure(file, way, table, recipe);
        for edge in recipe.delegates.as_deref().unwrap_or_default() {
            let delegates = file.table_at(table, b"delegates").expect("the recipe has a delegates table");
            link(file, way, recipe, b"delegates", &edge.recipe, file.at(delegates, &edge.recipe));
        }
        if let Some(child) = &recipe.gathers {
            link(file, way, recipe, b"gathers", child, file.at(table, b"gathers"));
        }
    }
    if let Some(start) = find(&way.tasks, &way.start)
        && is_parent_change(start)
    {
        file.faults.add(
            file.at(file.doc.root(), b"start"),
            member(b"start", b"a change into `parent` needs a starter holding a branch"),
        );
    }
}

fn check_procedure(file: &mut File, way: &Way, table: Table, recipe: &Recipe) {
    if let Some(name) = &recipe.producer {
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

fn agent(recipe: &Recipe) -> bool {
    match recipe.executor {
        Executor::Agent { .. } => true,
        Executor::Change | Executor::Gathering | Executor::Person => false,
    }
}

fn is_producer(tasks: &[Recipe], name: &[u8]) -> bool {
    for task in tasks {
        if task.producer.as_deref() == Some(name) {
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

fn is_parent_change(recipe: &Recipe) -> bool {
    recipe.executor == Executor::Change && recipe.into == Some(Into::Parent)
}

fn link(file: &mut File, way: &Way, parent: &Recipe, key: &[u8], name: &[u8], at: u32) {
    let Some(child) = find(&way.tasks, name) else {
        file.faults.add(at, bytes::concat(&[b"`", key, b"` names `", name, b"`, which is no recipe of this way"]));
        return;
    };
    if is_producer(&way.tasks, name) || is_gate(&way.tasks, name) {
        file.faults.add(at, bytes::concat(&[b"`", key, b"` names `", name, b"`, a procedure's producer or gate"]));
    }
    if is_parent_change(child) && parent.holds_branch != Some(true) {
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

/// Project mode has a tree; stock mode uses deployment names directly.
pub(crate) fn charters(file: &mut File, recipes: &[Recipe], source: Option<&Reading>, deployment: &DeploymentCharters) {
    let Some(tasks) = file.table_at(file.doc.root(), b"tasks") else { return };
    for recipe in recipes {
        match &recipe.executor {
            Executor::Agent { charter, settings } => {
                let task = file.table_at(tasks, &recipe.name).expect("a read recipe has a table");
                let executor = file.table_at(task, b"executor").expect("an agent has an executor table");
                match charter {
                    AgentCharter::Named(name) => {
                        let at = file.at(executor, b"agent");
                        charter_link(file, at, name, source, deployment);
                    }
                    AgentCharter::Composed { .. } => {
                        let charter = file.table_at(executor, b"agent").expect("a composed charter is a table");
                        composed_links(file, charter, source, deployment);
                    }
                }
                if let Some(name) = settings
                    && !offered(deployment, name)
                {
                    let why = bytes::concat(&[
                        b"`settings` names `",
                        name,
                        b"`, which this deployment's settings don't offer",
                    ]);
                    file.faults.add(file.at(executor, b"settings"), why);
                }
            }
            Executor::Change | Executor::Gathering | Executor::Person => {}
        }
    }
}

fn composed_links(file: &mut File, charter: Table, source: Option<&Reading>, deployment: &DeploymentCharters) {
    if let Some(array) = file.array_at(charter, b"instructions", false)
        && file.elements(array).end <= 8
    {
        for index in file.elements(array) {
            let raw = file.element(array, index);
            if let Some(name) = file.string(raw)
                && is_name(name)
            {
                let name = bytes::copy_of(name);
                charter_link(file, line(raw.line), &name, source, deployment);
            }
        }
    }
    if let Some(array) = file.array_at(charter, b"parts", true)
        && file.elements(array).end <= 16
    {
        for index in file.elements(array) {
            if let Some(part) = as_table(file.element(array, index))
                && let Some(raw) = file.value(part, b"file")
                && let Some(name) = file.string(raw)
                && is_name(name)
            {
                let name = bytes::copy_of(name);
                charter_link(file, line(raw.line), &name, source, deployment);
            }
        }
    }
}

fn charter_link(file: &mut File, at: u32, name: &[u8], source: Option<&Reading>, deployment: &DeploymentCharters) {
    match source {
        Some(tree) => {
            let path = bytes::concat(&[CHARTERS, b"/", name, b".md"]);
            if missing(tree, CHARTERS, &path) {
                file.faults.add(at, bytes::concat(&[b"`", name, b"` has no file: ", &path]));
            }
        }
        None => {
            if !offered(deployment, name) {
                file.faults.add(at, bytes::concat(&[b"`", name, b"` is no deployment charter"]));
            }
        }
    }
}

fn offered(deployment: &DeploymentCharters, name: &[u8]) -> bool {
    for charter in &deployment.offered {
        if charter.name.as_ref() == name {
            return true;
        }
    }
    false
}

pub(crate) fn missing(tree: &Reading, directory: &[u8], path: &[u8]) -> bool {
    // A present but ill-shaped entry has its own fault, and a cut listing proves no absence.
    if tree.entries.contains_key(path) {
        return false;
    }
    match tree.entries.get(directory) {
        Some(Kept::Directory { listed, cut }) => *listed && !*cut,
        Some(Kept::Fault(_) | Kept::File { .. }) => true,
        None => !tree.root_cut,
    }
}
