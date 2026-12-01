//! Links from way files into the tree (temper/docs/design/protocol/way-file.md, 9).
use crate::reading::{Format, Held, Kept, Reading};
use crate::{
    AgentCharter, CHARTERS, Command, DeploymentCharters, Executor, ExitKind, Name, Recipe, WAYS, WAYS_TOML, exit_kind,
    read_way,
};
use jig_domain_core_vocabulary::people::settings::is_name;
use skein_lib::bytes;
use skein_toml::Table;
use temper_protocol_ways::judgement::{File, Report, as_table, find, line, offer_names, offers, way, way_path};

pub(crate) fn check_ways(tree: &Reading, body: &[u8], deployment: &DeploymentCharters, report: &mut Report) {
    match File::open(body, true) {
        Ok(mut file) => {
            let offered = offer_names(&mut file);
            check_offer(&mut file, tree, &offered);
            let parsed = offers(&mut file, offered);
            file.faults_mut().next_phase();
            check_commands(&mut file, tree, &parsed.default);
            file.faults_mut().next_phase();
            check_landing_exits(&mut file, tree, &parsed.offer);
            file.faults_mut().next_phase();
            charters(&mut file, &parsed.tasks, Some(tree), deployment);
            if let Some(table) = file.table_at(file.root(), b"chat") {
                recipe_charters(&mut file, table, &parsed.chat, Some(tree), deployment);
            }
            file.report(WAYS_TOML, report);
        }
        Err(faults) => faults.report(WAYS_TOML, report),
    }
}

pub(crate) fn check_way(
    tree: &Reading,
    path: &[u8],
    body: &[u8],
    deployment: &DeploymentCharters,
    report: &mut Report,
    laid_on: Option<&Reading>,
) {
    let name = path
        .strip_prefix(b".temper/ways/")
        .expect("a way path in the tree")
        .strip_suffix(b".toml")
        .expect("a way file's extension");
    judge_way(name, path, body, Some(tree), deployment, report, laid_on);
}

/// In stock mode (no tree), the deployment's charters are the named charters.
pub(crate) fn judge_way(
    name: &[u8],
    path: &[u8],
    body: &[u8],
    tree: Option<&Reading>,
    deployment: &DeploymentCharters,
    report: &mut Report,
    laid_on: Option<&Reading>,
) {
    match File::open(body, true) {
        Ok(mut file) => {
            let hold_line = if let Some(below) = laid_on { below.method_file(path) != Some(body) } else { true };
            let parsed = way(&mut file, name, hold_line);
            file.faults_mut().next_phase();
            charters(&mut file, &parsed.tasks, tree, deployment);
            if let Some(tree) = tree {
                file.faults_mut().next_phase();
                share_links(&mut file, tree, &parsed.tasks);
            }
            file.report(path, report);
        }
        Err(faults) => faults.report(path, report),
    }
}

fn check_offer(file: &mut File, tree: &Reading, offered: &[Name]) {
    if offered.is_empty() {
        return;
    }
    let array = file.array_at(file.root(), b"offer", false).expect("the offer read an array");
    let mut names = offered.iter();
    let mut next = names.next();
    for index in file.elements(array) {
        let raw = file.element(array, index);
        if let Some(name) = next
            && file.string(raw) == Some(name)
        {
            let path = way_path(name);
            if missing(tree, WAYS, &path) {
                file.faults_mut().add(
                    line(raw.line),
                    bytes::concat(&[b"`offer` names `", name, b"`, and `", &path, b"` is missing"]),
                );
            }
            next = names.next();
        }
    }
}

fn check_landing_exits(file: &mut File, tree: &Reading, offered: &[Name]) {
    if offered.len() < 2 {
        return;
    }
    let mut first: Option<&[u8]> = None;
    for name in offered {
        if let Some(body) = way_body(tree, name)
            && let Ok(parsed) = read_way(name, body)
            && exit_kind(&parsed) == Some(ExitKind::Landing)
        {
            if let Some(first) = first {
                let why = bytes::concat(&[
                    b"`offer` names two landing exits, `",
                    first,
                    b"` and `",
                    name,
                    b"`; a project offers one",
                ]);
                let at = file.at(file.root(), b"offer");
                file.faults_mut().add(at, why);
                return;
            }
            first = Some(name);
        }
    }
}

fn share_links(file: &mut File, tree: &Reading, recipes: &[Recipe]) {
    let Some(tasks) = file.table_at(file.root(), b"tasks") else { return };
    for recipe in recipes {
        let Some(share) = &recipe.share else { continue };
        let Some(with) = &share.with else { continue };
        let task = file.table_at(tasks, &recipe.name).expect("a read recipe has a table");
        let share = file.table_at(task, b"share").expect("a read share has a table");
        let array = file.array_at(share, b"with", false).expect("the names came from a `with` array");
        let mut names = with.iter();
        let mut next = names.next();
        for index in file.elements(array) {
            let raw = file.element(array, index);
            if let Some(name) = next
                && file.string(raw) == Some(name)
            {
                let path = way_path(name);
                if missing(tree, WAYS, &path) {
                    file.faults_mut().add(
                        line(raw.line),
                        bytes::concat(&[b"`share.with` names `", name, b"`, which has no file: ", &path]),
                    );
                }
                next = names.next();
            }
        }
    }
}

fn way_body<'a>(tree: &'a Reading, name: &[u8]) -> Option<&'a [u8]> {
    let path = way_path(name);
    if let Some(Kept::File { kind: Format::Way, held: Held::Bytes(body) }) = tree.entries.get(path.as_ref()) {
        Some(body)
    } else {
        None
    }
}

fn check_commands(file: &mut File, tree: &Reading, defaults: &[(Command, Name)]) {
    let Some(table) = file.table_at(file.root(), b"default") else { return };
    for (command, name) in defaults {
        if let Some(body) = way_body(tree, name)
            && let Ok(mut way_file) = File::open(body, true)
        {
            let parsed = way(&mut way_file, name, false);
            if exit_kind(&parsed) == Some(ExitKind::Landing) {
                let key = command.name();
                let why = bytes::concat(&[
                    b"`default.",
                    key,
                    b"` names `",
                    name,
                    b"`, a landing exit, which only an accept starts",
                ]);
                let at = file.at(table, key);
                file.faults_mut().add(at, why);
            } else if let Some(start) = find(&parsed.tasks, &parsed.start) {
                check_command(file, table, *command, name, start);
            }
        }
    }
}

fn check_command(file: &mut File, table: Table, command: Command, name: &[u8], start: &Recipe) {
    let (fits, what): (bool, &[u8]) = match start.executor {
        Executor::Change => (command == Command::Change, b"a change"),
        Executor::Gathering => (command == Command::Milestone, b"a gathering"),
        Executor::Person => (false, b"a person"),
        Executor::Agent { .. } if start.conversation == Some(true) => (false, b"an agent in a conversation"),
        Executor::Agent { .. } => (command == Command::Goal, b"an agent in no conversation"),
    };
    if !fits {
        let key = command.name();
        let why = bytes::concat(&[b"`default.", key, b"` names `", name, b"`, which starts with ", what]);
        let at = file.at(table, key);
        file.faults_mut().add(at, why);
    }
}

/// Project mode has a tree; stock mode uses deployment names directly.
fn charters(file: &mut File, recipes: &[Recipe], source: Option<&Reading>, deployment: &DeploymentCharters) {
    let Some(tasks) = file.table_at(file.root(), b"tasks") else { return };
    for recipe in recipes {
        let task = file.table_at(tasks, &recipe.name).expect("a read recipe has a table");
        recipe_charters(file, task, recipe, source, deployment);
    }
}

fn recipe_charters(
    file: &mut File,
    table: Table,
    recipe: &Recipe,
    source: Option<&Reading>,
    deployment: &DeploymentCharters,
) {
    if let Executor::Agent { charter, settings, .. } = &recipe.executor {
        let executor = file.table_at(table, b"executor").expect("an agent has an executor table");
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
            let why = bytes::concat(&[b"`settings` names `", name, b"`, which this deployment's settings don't offer"]);
            let at = file.at(executor, b"settings");
            file.faults_mut().add(at, why);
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
                file.faults_mut().add(at, bytes::concat(&[b"`", name, b"` has no file: ", &path]));
            }
        }
        None => {
            if !offered(deployment, name) {
                file.faults_mut().add(at, bytes::concat(&[b"`", name, b"` is no deployment charter"]));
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

fn missing(tree: &Reading, directory: &[u8], path: &[u8]) -> bool {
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
