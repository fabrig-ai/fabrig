//! Canonical project templates and charter sets (domain/engine/settings.md, 2; domain/engine/project-charters.md, 2).
use super::{CharterPart, parts_owned_bytes};
use crate::ops::{Cadence, Contract, Flags, LlmChoice, party::TemplateExecutor};
use crate::recipes::{Symbol, TemplateBudget, TemplateDeadline};
use alloc::boxed::Box;
use skein_lib::{Duration, len_u64};

/// The application's numbered defaults for one shape of work (protocol/configuration-templates.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Template {
    pub name: Option<Box<[u8]>>,
    pub number: u32,
    pub shown: Box<[u8]>,
    pub executor: TemplateExecutor,
    pub contract: Contract,
    pub shallower: u32,
    pub budget: TemplateBudget,
    pub deadline: TemplateDeadline,
    pub tracked: Option<u32>,
    pub flags: Flags,
    pub label: u32,
    pub grace: Option<Duration>,
    /// The LLM choice a task filled from it carries, with each model's effort and optional speed;
    /// none for its charter's default (protocol/configuration-templates.md, 1; domain/tasks/README.md, 3).
    pub llm: Option<LlmChoice>,
    /// Connectors' symbols a task filled from this template holds (protocol/configuration-templates.md, 3).
    pub resources: Box<[Symbol]>,
    pub cadence: Option<Cadence>,
}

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
    pub runs: Option<RunNames>,
}

/// The two names a charter gives its runs (jig/docs/design/domain/engine/settings.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct RunNames {
    pub first: Box<[u8]>,
    pub later: Box<[u8]>,
}

impl RunNames {
    #[must_use]
    pub fn is_valid(&self) -> bool {
        use crate::recipes::is_name;
        is_name(&self.first) && self.first.as_ref() != b"job" && is_name(&self.later) && self.later.as_ref() != b"job"
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ComposedCharter {
    pub way: Box<[u8]>,
    pub recipe: Box<[u8]>,
    pub settings: Box<[u8]>,
    pub instructions: Box<[u8]>,
    pub parts: Box<[CharterPart]>,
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
                .checked_add(parts_owned_bytes(&charter.parts)?)?;
            if let Some(runs) = &charter.runs {
                bytes = bytes.checked_add(len_u64(runs.first.len()))?.checked_add(len_u64(runs.later.len()))?;
            }
        }
        for charter in &self.composed {
            bytes = bytes
                .checked_add(len_u64(charter.way.len()))?
                .checked_add(len_u64(charter.recipe.len()))?
                .checked_add(len_u64(charter.settings.len()))?
                .checked_add(len_u64(charter.instructions.len()))?
                .checked_add(parts_owned_bytes(&charter.parts)?)?;
        }
        Some(bytes)
    }
}
