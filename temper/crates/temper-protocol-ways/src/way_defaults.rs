//! The project's defaults and gate recipes (temper/docs/design/protocol/way-file.md, 6).
use crate::way_checks::find;
use crate::way_landing::{landing, landing_fields, patterns, questions};
use crate::way_reaches::reaches;
use crate::way_recipe::gate_names;
use crate::way_toml::{File, line, member};
use crate::{DefaultRule, DefaultSet, Defaults, Landing, Name, Recipe};
use alloc::boxed::Box;
use skein_lib::{List, Set, bytes};
use skein_toml::{Table, Value};

pub(crate) fn defaults(file: &mut File, raw: Value, recipes: &[Recipe], tasks_valid: bool) -> Option<Defaults> {
    let table = file.table(raw, b"defaults", b"a table of project defaults")?;
    file.keys(table, &[b"landing", b"gates", b"reaches", b"questions", b"sets", b"rules"]);
    let mut result = Defaults::empty();
    if let Some(raw) = file.value(table, b"landing")
        && let Some(sides) = per_target(file, raw, b"landing")
    {
        result.landing_base = landing_at(file, sides, b"base");
        result.landing_held = landing_at(file, sides, b"held");
    }
    if let Some(raw) = file.value(table, b"gates")
        && let Some(sides) = per_target(file, raw, b"gates")
    {
        result.gates_base = gates_at(file, sides, b"base", recipes, tasks_valid);
        result.gates_held = gates_at(file, sides, b"held", recipes, tasks_valid);
    }
    if let Some(raw) = file.value(table, b"reaches") {
        result.reaches = reaches(file, raw);
    }
    if let Some(raw) = file.value(table, b"questions") {
        result.questions = questions(file, raw);
    }
    let before_sets = file.faults.count();
    if let Some(raw) = file.value(table, b"sets") {
        result.sets = read_sets(file, raw).unwrap_or_default();
    }
    let sets_valid = before_sets == file.faults.count();
    if let Some(raw) = file.value(table, b"rules") {
        let check_sets = if sets_valid { Some(result.sets.as_ref()) } else { None };
        let check_gates = if tasks_valid { Some(recipes) } else { None };
        result.rules = read_rules(file, raw, check_sets, check_gates).unwrap_or_default();
    }
    Some(result)
}

fn per_target(file: &mut File, raw: Value, key: &[u8]) -> Option<Table> {
    let table = file.table(raw, key, b"a table of `base` and `held`")?;
    file.keys(table, &[b"base", b"held"]);
    Some(table)
}

fn landing_at(file: &mut File, table: Table, key: &[u8]) -> Landing {
    if let Some(raw) = file.value(table, key) {
        landing(file, raw, key).unwrap_or(Landing::EMPTY)
    } else {
        Landing::EMPTY
    }
}

fn gates_at(file: &mut File, table: Table, key: &[u8], recipes: &[Recipe], check: bool) -> Option<Box<[Name]>> {
    let raw = file.value(table, key)?;
    let names = gate_names(file, raw, key)?;
    if check {
        check_gates(file, table, key, &names, recipes);
    }
    Some(names)
}

fn check_gates(file: &mut File, table: Table, key: &[u8], names: &[Name], recipes: &[Recipe]) {
    for name in names {
        if find(recipes, name).is_none() {
            let why = bytes::concat(&[b"`", key, b"` names `", name, b"`, which is no gate recipe in `[tasks]`"]);
            file.faults.add(file.name_line(table, key, name), why);
        }
    }
}

fn read_sets(file: &mut File, raw: Value) -> Option<Box<[DefaultSet]>> {
    let array = file.bounded(raw, b"sets", b"an array of at most 6 path sets", 0, 6, true)?;
    let mut sets = List::with_capacity(6);
    let mut seen = Set::with_capacity(6);
    for index in file.elements(array) {
        let raw = file.element(array, index);
        if let Some(set) = read_set(file, raw, &mut seen) {
            sets.push(set).expect("at most six sets");
        }
    }
    Some(sets.into_boxed())
}

fn read_set(file: &mut File, raw: Value, seen: &mut Set<Name>) -> Option<DefaultSet> {
    let table = file.table(raw, b"sets", b"a path set table with `name` and `patterns`")?;
    file.keys(table, &[b"name", b"patterns"]);
    let at = line(raw.line);
    let mut name = None;
    if let Some(raw) = file.required(table, b"name", at) {
        name = file.name(raw, b"name", b"a path set name");
        if let Some(name) = &name
            && !seen.insert(name.clone()).expect("a place for every path set")
        {
            let why = bytes::concat(&[b"`name`: path set `", name, b"` is defined twice"]);
            file.faults.add(line(raw.line), why);
        }
    }
    let mut found = None;
    if let Some(raw) = file.required(table, b"patterns", at) {
        found = patterns(file, raw, 6, b"an array of 1 to 6 path patterns");
    }
    Some(DefaultSet { name: name?, patterns: found? })
}

fn read_rules(
    file: &mut File,
    raw: Value,
    sets: Option<&[DefaultSet]>,
    gates: Option<&[Recipe]>,
) -> Option<Box<[DefaultRule]>> {
    let array = file.bounded(raw, b"rules", b"an array of at most 8 path rules", 0, 8, true)?;
    let mut rules = List::with_capacity(8);
    for index in file.elements(array) {
        let raw = file.element(array, index);
        if let Some(rule) = read_rule(file, raw, sets, gates) {
            rules.push(rule).expect("at most eight rules");
        }
    }
    Some(rules.into_boxed())
}

fn read_rule(
    file: &mut File,
    raw: Value,
    sets: Option<&[DefaultSet]>,
    recipes: Option<&[Recipe]>,
) -> Option<DefaultRule> {
    let table = file.table(raw, b"rules", b"a path rule table")?;
    let at = line(raw.line);
    rule_keys(file, table, at);
    let mut names = None;
    if let Some(raw) = file.required(table, b"sets", at) {
        names = file.names(raw, b"sets", b"an array of 1 to 6 path set names", 1, 6);
        if let Some(sets) = sets
            && let Some(names) = &names
        {
            check_sets(file, table, names, sets);
        }
    }
    let fields = landing_fields(file, table);
    let mut gates = None;
    if let Some(raw) = file.value(table, b"gates") {
        gates = gate_names(file, raw, b"gates");
        if let Some(recipes) = recipes
            && let Some(gates) = &gates
        {
            check_gates(file, table, b"gates", gates, recipes);
        }
    }
    Some(DefaultRule { sets: names?, ci: fields.ci, up_to_date: fields.up_to_date, approvals: fields.approvals, gates })
}

fn rule_keys(file: &mut File, table: Table, at: u32) {
    const ADDS: &[&[u8]] = &[b"ci", b"up_to_date", b"gates", b"approvals"];
    file.keys(table, &[b"sets", b"ci", b"up_to_date", b"gates", b"approvals", b"unless_only"]);
    if let Some(raw) = file.value(table, b"unless_only") {
        file.bad(raw, b"unless_only", b"this temper-engine reads no `unless_only` in a path rule");
    }
    for key in ADDS {
        if file.value(table, key).is_some() {
            return;
        }
    }
    file.faults.add(at, member(b"rules", b"a rule needs at least one of `ci`, `up_to_date`, `gates` or `approvals`"));
}

fn check_sets(file: &mut File, table: Table, names: &[Name], sets: &[DefaultSet]) {
    for name in names {
        if !has_set(sets, name) {
            let why = bytes::concat(&[b"`sets` names `", name, b"`, which is no path set in `[[defaults.sets]]`"]);
            file.faults.add(file.name_line(table, b"sets", name), why);
        }
    }
}

fn has_set(sets: &[DefaultSet], name: &[u8]) -> bool {
    for set in sets {
        if set.name.as_ref() == name {
            return true;
        }
    }
    false
}
