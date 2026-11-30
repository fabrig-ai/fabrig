//! Sets of project charter words (jig/docs/design/domain/engine/project-charters.md, 2 and 6).

use super::check::{WordsFault, words_fault};
use crate::{CharterPart, Limits};
use alloc::boxed::Box;
use jig_domain_people::settings::{NAME_BYTES, is_name};
use skein_lib::{Map, Set, bytes, len_u64, usize_of};

pub const SOURCE_BYTES: u32 = 256;
const FOLLOWERS: u32 = 8;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ProjectCharters {
    pub project: u32,
    pub revision: u64,
    pub source: Box<[u8]>,
    pub charters: Box<[ProjectCharter]>,
    pub composed: Box<[ComposedCharter]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ProjectCharter {
    pub name: Box<[u8]>,
    pub settings: Box<[u8]>,
    pub instructions: Box<[u8]>,
    pub parts: Box<[CharterPart]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ComposedCharter {
    pub way: Box<[u8]>,
    pub recipe: Box<[u8]>,
    pub settings: Box<[u8]>,
    pub instructions: Box<[u8]>,
    pub parts: Box<[CharterPart]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ProjectChartersFault {
    Unknown,
    Stale,
    Stopping,
    Source { bound: u32 },
    Count { charter: Box<[u8]>, bound: u32 },
    Name { charter: Box<[u8]>, bound: u32 },
    SettingsName { charter: Box<[u8]>, bound: u32 },
    Duplicate { charter: Box<[u8]> },
    Parts { charter: Box<[u8]>, bound: u32 },
    Reasons { charter: Box<[u8]> },
    Bytes { charter: Box<[u8]>, bound: u32 },
    FollowerCount { follower: Box<[u8]>, bound: u32 },
    FollowerName { follower: Box<[u8]>, bound: u32 },
    DuplicateFollower { follower: Box<[u8]> },
}

impl ProjectCharters {
    #[must_use]
    #[expect(clippy::manual_find, reason = "step code scans the retained set without a closure")]
    pub fn named(&self, name: &[u8]) -> Option<&ProjectCharter> {
        for charter in &self.charters {
            if charter.name.as_ref() == name {
                return Some(charter);
            }
        }
        None
    }

    #[must_use]
    #[expect(clippy::manual_find, reason = "step code scans the retained set without a closure")]
    pub fn composed_named(&self, way: &[u8], recipe: &[u8]) -> Option<&ComposedCharter> {
        for charter in &self.composed {
            if charter.way.as_ref() == way && charter.recipe.as_ref() == recipe {
                return Some(charter);
            }
        }
        None
    }

    /// The set's deep allocations, excluding its outer record slot.
    #[must_use]
    pub fn owned_bytes(&self) -> Option<u64> {
        let mut bytes = len_u64(self.source.len())
            .checked_add(u64::try_from(size_of_val(self.charters.as_ref())).ok()?)?
            .checked_add(u64::try_from(size_of_val(self.composed.as_ref())).ok()?)?;
        for charter in &self.charters {
            bytes = bytes
                .checked_add(len_u64(charter.name.len()))?
                .checked_add(len_u64(charter.settings.len()))?
                .checked_add(len_u64(charter.instructions.len()))?
                .checked_add(crate::parts_owned_bytes(&charter.parts)?)?;
        }
        for charter in &self.composed {
            bytes = bytes
                .checked_add(len_u64(charter.way.len()))?
                .checked_add(len_u64(charter.recipe.len()))?
                .checked_add(len_u64(charter.settings.len()))?
                .checked_add(len_u64(charter.instructions.len()))?
                .checked_add(crate::parts_owned_bytes(&charter.parts)?)?;
        }
        Some(bytes)
    }

    /// Validate the set's shape and words, without resolving settings names.
    pub fn check(&self, limits: &Limits) -> Result<(), ProjectChartersFault> {
        use ProjectChartersFault as Fault;
        if self.source.len() > usize_of(SOURCE_BYTES) {
            return Err(Fault::Source { bound: SOURCE_BYTES });
        }
        let count = limits.tasks.charters;
        if let Some(extra) = self.charters.get(usize_of(count)) {
            return Err(Fault::Count { charter: named(&extra.name), bound: count });
        }
        let remaining = usize_of(count).saturating_sub(self.charters.len());
        if let Some(extra) = self.composed.get(remaining) {
            return Err(Fault::Count { charter: composed_name(&extra.way, &extra.recipe), bound: count });
        }
        let mut names = Set::with_capacity(u32::try_from(self.charters.len()).expect("set count checked"));
        for charter in &self.charters {
            if !is_name(&charter.name) {
                return Err(Fault::Name { charter: named(&charter.name), bound: NAME_BYTES });
            }
            if !names.insert(charter.name.as_ref()).expect("set count checked") {
                return Err(Fault::Duplicate { charter: charter.name.clone() });
            }
            if !is_name(&charter.settings) {
                return Err(Fault::SettingsName { charter: charter.name.clone(), bound: NAME_BYTES });
            }
            if let Some(fault) = words_fault(&charter.parts, Some(len_u64(charter.instructions.len())), limits) {
                return Err(charter_fault(fault, charter.name.clone(), limits));
            }
        }
        let mut keys = Set::with_capacity(u32::try_from(self.composed.len()).expect("set count checked"));
        for charter in &self.composed {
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
}

/// Followers belong to the entrance, not to the retained set.
pub fn check_followers(followers: &[Box<[u8]>]) -> Result<(), ProjectChartersFault> {
    use ProjectChartersFault as Fault;
    if let Some(extra) = followers.get(usize_of(FOLLOWERS)) {
        return Err(Fault::FollowerCount { follower: named(extra), bound: FOLLOWERS });
    }
    let mut names = Set::with_capacity(FOLLOWERS);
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
    let charter = u64::from(limits.run_bytes)
        .checked_add(u64::from(NAME_BYTES).checked_mul(3)?)?
        .checked_add(u64::try_from(size_of::<ComposedCharter>()).ok()?)?;
    let set = u64::from(SOURCE_BYTES).checked_add(charter.checked_mul(u64::from(limits.tasks.charters))?)?;
    Map::<(u32, u64), ProjectCharters>::price(count)?.checked_add(set.checked_mul(u64::from(count))?)
}
