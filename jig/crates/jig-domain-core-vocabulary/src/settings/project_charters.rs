//! Sets of project charter words (jig/docs/design/domain/engine/project-charters.md, 2 and 6).

use super::check::{WordsFault, words_fault};
use crate::Limits;
use alloc::boxed::Box;
use jig_domain_people::settings::{NAME_BYTES, is_name};
use skein_lib::{Map, Set, bytes, len_u64, usize_of};

pub const SOURCE_BYTES: u32 = 256;

pub use jig_domain_contract::settings::{ComposedCharter, ProjectCharter, ProjectCharters, RunNames};

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ProjectChartersFault {
    Unknown,
    Stale,
    Stopping,
    Source { bound: u32 },
    Count { charter: Box<[u8]>, bound: u32 },
    Name { charter: Box<[u8]>, bound: u32 },
    SettingsName { charter: Box<[u8]>, bound: u32 },
    RunNames { charter: Box<[u8]> },
    Duplicate { charter: Box<[u8]> },
    Parts { charter: Box<[u8]>, bound: u32 },
    Reasons { charter: Box<[u8]> },
    Bytes { charter: Box<[u8]>, bound: u32 },
    FollowerCount { follower: Box<[u8]>, bound: u32 },
    FollowerName { follower: Box<[u8]>, bound: u32 },
    DuplicateFollower { follower: Box<[u8]> },
}

/// Validate the set's shape and words, without resolving settings names.
pub fn check(set: &ProjectCharters, limits: &Limits) -> Result<(), ProjectChartersFault> {
    use ProjectChartersFault as Fault;
    if set.source.len() > usize_of(SOURCE_BYTES) {
        return Err(Fault::Source { bound: SOURCE_BYTES });
    }
    let count = limits.tasks.charters;
    if let Some(extra) = set.charters.get(usize_of(count)) {
        return Err(Fault::Count { charter: named(&extra.name), bound: count });
    }
    let remaining = usize_of(count).saturating_sub(set.charters.len());
    if let Some(extra) = set.composed.get(remaining) {
        return Err(Fault::Count { charter: composed_name(&extra.way, &extra.recipe), bound: count });
    }
    let mut names = Set::with_capacity(u32::try_from(set.charters.len()).expect("set count checked"));
    for charter in &set.charters {
        if !is_name(&charter.name) {
            return Err(Fault::Name { charter: named(&charter.name), bound: NAME_BYTES });
        }
        if !names.insert(charter.name.as_ref()).expect("set count checked") {
            return Err(Fault::Duplicate { charter: charter.name.clone() });
        }
        if !is_name(&charter.settings) {
            return Err(Fault::SettingsName { charter: charter.name.clone(), bound: NAME_BYTES });
        }
        if let Some(runs) = &charter.runs
            && !runs.is_valid()
        {
            return Err(Fault::RunNames { charter: charter.name.clone() });
        }
        if let Some(fault) = words_fault(&charter.parts, Some(len_u64(charter.instructions.len())), limits) {
            return Err(charter_fault(fault, charter.name.clone(), limits));
        }
    }
    let mut keys = Set::with_capacity(u32::try_from(set.composed.len()).expect("set count checked"));
    for charter in &set.composed {
        let (way, recipe) = (charter.way.as_ref(), charter.recipe.as_ref());
        if !is_name(way) || !is_name(recipe) {
            return Err(Fault::Name { charter: composed_name(way, recipe), bound: NAME_BYTES });
        }
        if !keys.insert((way, recipe)).expect("set count checked") {
            return Err(Fault::Duplicate { charter: composed_name(way, recipe) });
        }
        if !is_name(&charter.settings) {
            return Err(Fault::SettingsName { charter: composed_name(way, recipe), bound: NAME_BYTES });
        }
        if let Some(fault) = words_fault(&charter.parts, Some(len_u64(charter.instructions.len())), limits) {
            return Err(charter_fault(fault, composed_name(way, recipe), limits));
        }
    }
    Ok(())
}

/// Followers belong to the entrance, not to the retained set.
pub fn check_followers(followers: &[Box<[u8]>], limits: &Limits) -> Result<(), ProjectChartersFault> {
    use ProjectChartersFault as Fault;
    let bound = limits.tasks.charters;
    if let Some(extra) = followers.get(usize_of(bound)) {
        return Err(Fault::FollowerCount { follower: named(extra), bound });
    }
    let mut names = Set::with_capacity(u32::try_from(followers.len()).expect("follower count checked"));
    for name in followers {
        if !is_name(name) {
            return Err(Fault::FollowerName { follower: named(name), bound: NAME_BYTES });
        }
        if !names.insert(name.as_ref()).expect("follower count checked") {
            return Err(Fault::DuplicateFollower { follower: name.clone() });
        }
    }
    Ok(())
}

fn charter_fault(fault: WordsFault, charter: Box<[u8]>, limits: &Limits) -> ProjectChartersFault {
    match fault {
        WordsFault::Parts => ProjectChartersFault::Parts { charter, bound: limits.tasks.charter_parts },
        WordsFault::Reasons => ProjectChartersFault::Reasons { charter },
        WordsFault::Bytes { .. } => ProjectChartersFault::Bytes { charter, bound: limits.run_bytes },
    }
}

fn name_prefix(name: &[u8]) -> &[u8] {
    name.get(..usize_of(NAME_BYTES)).unwrap_or(name)
}

fn named(name: &[u8]) -> Box<[u8]> {
    Box::from(name_prefix(name))
}

#[must_use]
pub fn composed_name(way: &[u8], recipe: &[u8]) -> Box<[u8]> {
    bytes::concat(&[name_prefix(way), b"/", name_prefix(recipe)])
}

/// One row per live agent and per live work's set, plus each project's newest.
#[must_use]
pub fn capacity(limits: &Limits) -> Option<u32> {
    limits.tasks.tasks.checked_mul(2)?.checked_add(limits.authority.projects)
}

/// The retained sets at their entrance bounds (excluding the child indexes).
#[must_use]
pub fn memory_bound(limits: &Limits) -> Option<u64> {
    let count = capacity(limits)?;
    let project =
        u64::from(NAME_BYTES).checked_mul(4)?.checked_add(u64::try_from(size_of::<ProjectCharter>()).ok()?)?;
    let composed =
        u64::from(NAME_BYTES).checked_mul(3)?.checked_add(u64::try_from(size_of::<ComposedCharter>()).ok()?)?;
    let charter = u64::from(limits.run_bytes).checked_add(project.max(composed))?;
    let set = u64::from(SOURCE_BYTES).checked_add(charter.checked_mul(u64::from(limits.tasks.charters))?)?;
    Map::<(u32, u64), ProjectCharters>::price(count)?.checked_add(set.checked_mul(u64::from(count))?)
}
