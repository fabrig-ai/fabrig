//! The way and offer readers (temper/docs/design/protocol/way-file.md, 2, 7 and 9).
use crate::judge::{Report, name_words};
use crate::reading::{Format, Held, Kept, Reading};
use crate::way_checks::{agree, charters, depth, find, missing};
use crate::way_defaults::defaults;
use crate::way_reaches::reaches;
use crate::way_recipe::tasks;
use crate::way_toml::{File, line, unknown};
use crate::{Command, Defaults, DeploymentCharters, Executor, Fault, Name, Recipe, WAYS, WAYS_TOML, Way, WaysToml};
use alloc::boxed::Box;
use jig_domain_people::settings::is_name;
use skein_lib::{List, Set, bytes};
use skein_toml::{Table, Value};

/// Read the repository's offers and defaults without a tree's link checks.
/// # Errors
/// The file does not read at the supported format, or has faults in its values.
pub fn read_ways_toml(body: &[u8]) -> Result<WaysToml, Box<[Fault]>> {
    let mut file = match File::open(body, true) {
        Ok(file) => file,
        Err(faults) => return Err(faults.boxed(WAYS_TOML)),
    };
    let parsed = offers(&mut file, None);
    if file.faults.count() == 0 { Ok(parsed) } else { Err(file.faults.boxed(WAYS_TOML)) }
}

/// Read a way by stem, without checking its charter links against a tree.
/// # Errors
/// The name or file does not read, or the recipes do not agree.
pub fn read_way(name: &[u8], body: &[u8]) -> Result<Way, Box<[Fault]>> {
    let mut file = match File::open(body, true) {
        Ok(file) => file,
        Err(faults) => return Err(faults.boxed(&way_path(name))),
    };
    if !is_name(name) {
        file.faults.add(0, name_words(name));
    }
    let parsed = way(&mut file, name);
    if file.faults.count() == 0 { Ok(parsed) } else { Err(file.faults.boxed(&way_path(name))) }
}

pub(crate) fn check_ways(tree: &Reading, body: &[u8], deployment: &DeploymentCharters, report: &mut Report) {
    match File::open(body, true) {
        Ok(mut file) => {
            let parsed = offers(&mut file, Some(tree));
            file.faults.next_phase();
            check_commands(&mut file, tree, &parsed.default);
            file.faults.next_phase();
            charters(&mut file, &parsed.tasks, Some(tree), deployment);
            file.faults.report(WAYS_TOML, report);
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
) {
    let name = path
        .strip_prefix(b".temper/ways/")
        .expect("a way path in the tree")
        .strip_suffix(b".toml")
        .expect("a way file's extension");
    judge_way(name, path, body, Some(tree), deployment, report);
}

/// In stock mode (no tree), the deployment's charters are the named charters.
pub(crate) fn judge_way(
    name: &[u8],
    path: &[u8],
    body: &[u8],
    tree: Option<&Reading>,
    deployment: &DeploymentCharters,
    report: &mut Report,
) {
    match File::open(body, true) {
        Ok(mut file) => {
            let parsed = way(&mut file, name);
            file.faults.next_phase();
            charters(&mut file, &parsed.tasks, tree, deployment);
            file.faults.report(path, report);
        }
        Err(faults) => faults.report(path, report),
    }
}

fn way(file: &mut File, name: &[u8]) -> Way {
    let root = file.doc.root();
    file.keys(root, &[b"format", b"headline", b"line", b"start", b"tasks", b"reaches"]);
    let headline = if let Some(raw) = file.required(root, b"headline", 0) {
        file.text(raw, b"headline", 120, b"1 to 120 bytes of text with no control character").unwrap_or_default()
    } else {
        Box::default()
    };
    let description = if let Some(raw) = file.value(root, b"line") {
        file.text(raw, b"line", 480, b"1 to 480 bytes of text with no control character")
    } else {
        None
    };
    let start = if let Some(raw) = file.required(root, b"start", 0) {
        file.name(raw, b"start", b"a starting recipe name").unwrap_or_default()
    } else {
        Box::default()
    };
    let before = file.faults.count();
    let recipes = if let Some(raw) = file.required(root, b"tasks", 0) {
        tasks(file, raw, false).unwrap_or_default()
    } else {
        Box::default()
    };
    let complete = before == file.faults.count();
    if complete && !start.is_empty() && find(&recipes, &start).is_none() {
        let why = bytes::concat(&[b"`start` names `", &start, b"`, which is no recipe of this way"]);
        file.faults.add(file.at(root, b"start"), why);
    }
    let reaches = if let Some(raw) = file.value(root, b"reaches") { reaches(file, raw) } else { None };
    let parsed = Way { name: bytes::copy_of(name), headline, line: description, start, tasks: recipes, reaches };
    // Agreement uses complete recipes: a malformed member must not masquerade as an omission.
    if complete && let Some(table) = file.table_at(root, b"tasks") {
        file.faults.next_phase();
        agree(file, &parsed, table);
        file.faults.next_phase();
        depth(file, &parsed);
    }
    parsed
}

fn offers(file: &mut File, tree: Option<&Reading>) -> WaysToml {
    let root = file.doc.root();
    file.keys(root, &[b"format", b"offer", b"default", b"defaults", b"tasks"]);
    let offered = if let Some(raw) = file.required(root, b"offer", 0) {
        read_offer(file, raw, tree).unwrap_or_default()
    } else {
        Box::default()
    };
    let default = if let Some(raw) = file.value(root, b"default") {
        read_commands(file, raw, &offered).unwrap_or_default()
    } else {
        Box::default()
    };
    let before = file.faults.count();
    let recipes = if let Some(raw) = file.value(root, b"tasks") {
        tasks(file, raw, true).unwrap_or_default()
    } else {
        Box::default()
    };
    let tasks_valid = before == file.faults.count();
    let defaults = if let Some(raw) = file.value(root, b"defaults") {
        match defaults(file, raw, &recipes, tasks_valid) {
            Some(defaults) => defaults,
            None => Defaults::empty(),
        }
    } else {
        Defaults::empty()
    };
    WaysToml { offer: offered, default, defaults, tasks: recipes }
}

fn read_offer(file: &mut File, raw: Value, tree: Option<&Reading>) -> Option<Box<[Name]>> {
    if let Some(array) = file.array_at(file.doc.root(), b"offer", false)
        && file.elements(array).is_empty()
    {
        file.bad(raw, b"offer", b"at least one way name");
        return None;
    }
    let offered = file.names(raw, b"offer", b"an array of way names", 1, crate::FILE_BYTES)?;
    if let Some(tree) = tree {
        let array = file.array_at(file.doc.root(), b"offer", false).expect("the offer read an array");
        let mut names = offered.iter();
        let mut next = names.next();
        for index in file.elements(array) {
            let raw = file.element(array, index);
            if let Some(name) = next
                && file.string(raw) == Some(name)
            {
                let path = way_path(name);
                if missing(tree, WAYS, &path) {
                    file.faults.add(
                        line(raw.line),
                        bytes::concat(&[b"`offer` names `", name, b"`, and `", &path, b"` is missing"]),
                    );
                }
                next = names.next();
            }
        }
    }
    Some(offered)
}

fn read_commands(file: &mut File, raw: Value, offered: &[Name]) -> Option<Box<[(Command, Name)]>> {
    let table = file.table(raw, b"default", b"a table of start commands")?;
    let mut result = List::with_capacity(4);
    let mut names = Set::with_capacity(u32::try_from(offered.len()).expect("the input bounds the offer"));
    for name in offered {
        names.insert(name.as_ref()).expect("a slot per offered name");
    }
    for index in file.entries(table) {
        let entry = file.entry(table, index);
        let key = file.key(entry);
        let command = match key {
            b"chat" => Command::Chat,
            b"change" => Command::Change,
            b"goal" => Command::Goal,
            b"milestone" => Command::Milestone,
            _ => {
                let why = unknown(&bytes::concat(&[b"default.", key]));
                file.faults.add(line(entry.line), why);
                continue;
            }
        };
        let dotted = bytes::concat(&[b"default.", key]);
        if let Some(name) = file.name(entry.value, &dotted, b"a way name") {
            if names.contains(name.as_ref()) {
                result.push((command, name)).expect("TOML allows each of the four commands once");
            } else {
                file.faults.add(
                    line(entry.line),
                    bytes::concat(&[b"`", &dotted, b"` names `", &name, b"`, which `offer` doesn't"]),
                );
            }
        }
    }
    Some(result.into_boxed())
}

fn check_commands(file: &mut File, tree: &Reading, defaults: &[(Command, Name)]) {
    let Some(table) = file.table_at(file.doc.root(), b"default") else { return };
    for (command, name) in defaults {
        let path = way_path(name);
        if let Some(Kept::File { kind: Format::Way, held: Held::Bytes(body) }) = tree.entries.get(path.as_ref())
            && let Ok(mut way_file) = File::open(body, true)
        {
            let parsed = way(&mut way_file, name);
            if let Some(start) = find(&parsed.tasks, &parsed.start) {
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
        Executor::Agent { .. } if start.conversation == Some(true) => {
            (command == Command::Chat, b"an agent in a conversation")
        }
        Executor::Agent { .. } => (command == Command::Goal, b"an agent in no conversation"),
    };
    if !fits {
        let key = command.name();
        let why = bytes::concat(&[b"`default.", key, b"` names `", name, b"`, which starts with ", what]);
        file.faults.add(file.at(table, key), why);
    }
}

pub(crate) fn way_path(name: &[u8]) -> Box<[u8]> {
    bytes::concat(&[WAYS, b"/", name, b".toml"])
}
