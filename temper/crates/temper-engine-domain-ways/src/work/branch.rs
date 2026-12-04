//! A work's handed branch inputs (temper/docs/design/protocol/way-file.md, 4.4).
use alloc::boxed::Box;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{List, Writer, bytes};
use temper_engine_domain_forge_vocabulary as forge;

const START_COMMIT: u32 = 3;
const START_REPOSITORY: u32 = 4;
const START_SOURCE: u32 = 5;

pub fn pin_branch(recipes: &mut tasks::Recipes, commit: [u8; 32]) {
    add(recipes, tasks::Parameter::Bytes { name: START_COMMIT, value: forge::commit_text(&commit) });
}

pub fn keep_repository(recipes: &mut tasks::Recipes, tag: u64) {
    add(recipes, tasks::Parameter::Number { name: START_REPOSITORY, value: tag });
}

pub fn keep_source(recipes: &mut tasks::Recipes, source: &[u8]) {
    // Work recipe bytes must be UTF-8; forge ref names are bytes.
    let mut encoded = Writer::new(source.len().saturating_mul(2));
    for &byte in source {
        encoded.put(&forge::hex(byte)).expect("two digits per source byte");
    }
    let value = encoded.finish();
    add(recipes, tasks::Parameter::Bytes { name: START_SOURCE, value });
}

fn add(recipes: &mut tasks::Recipes, parameter: tasks::Parameter) {
    let mut parameters = List::uncapped();
    for kept in core::mem::replace(&mut recipes.parameters, Box::new([])) {
        parameters.push(kept).expect("the resolved work parameters");
    }
    parameters.push(parameter).expect("one more branch parameter");
    recipes.parameters = parameters.into_boxed();
}

#[must_use]
pub fn repository(parameters: &[tasks::Parameter]) -> Option<u64> {
    for parameter in parameters {
        if let tasks::Parameter::Number { name: START_REPOSITORY, value } = parameter {
            return Some(*value);
        }
    }
    None
}

#[must_use]
pub fn source(row: &tasks::RunContext, name_bytes: u32) -> Option<forge::ChangeSource> {
    let (pairs, rest) = start_bytes(row, START_SOURCE)?.as_chunks::<2>();
    if !rest.is_empty() {
        return None;
    }
    let mut source = Writer::new(pairs.len());
    for &[high, low] in pairs {
        let byte = (bytes::hex_value(high)? << 4_u8) | bytes::hex_value(low)?;
        source.put(&[byte]).ok()?;
    }
    forge::routing::change_source(&source.finish(), name_bytes)
}

#[must_use]
pub fn offered_branch(row: &tasks::RunContext) -> Option<[u8; 32]> {
    forge::routing::catch_up_commit(start_bytes(row, START_COMMIT)?)
}

fn start_bytes(row: &tasks::RunContext, which: u32) -> Option<&[u8]> {
    if row.work_root != Some(row.task) {
        return None;
    }
    let work = row.recipes.as_ref()?;
    work.named(row.recipe.as_deref()?)?;
    for parameter in &work.parameters {
        if let tasks::Parameter::Bytes { name, value } = parameter
            && *name == which
        {
            return Some(value);
        }
    }
    None
}

/// Moves replace recipe policy, not the inputs that started the work.
pub fn carry(from: &tasks::Recipes, into: &mut tasks::Recipes) {
    for parameter in &from.parameters {
        match parameter {
            tasks::Parameter::Bytes { name: START_COMMIT | START_SOURCE, .. }
            | tasks::Parameter::Number { name: START_REPOSITORY, .. } => add(into, parameter.clone()),
            tasks::Parameter::Bytes { .. } | tasks::Parameter::Number { .. } | tasks::Parameter::Resource { .. } => {}
        }
    }
}
