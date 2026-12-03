//! Model settings shared with application judgements (domain/engine/settings-catalogue.md, 1).
use crate::ops::STANDARD_SPEED;
use alloc::boxed::Box;
use skein_lib::Wall;

/// The most efforts a configured model declares (protocol/configuration-engine.md, 1).
pub const EFFORTS: u32 = 16;
/// The most bytes in an effort's name (smith's protocol/charter.md, sections 2 and 6).
pub const EFFORT_BYTES: u32 = 32;

/// A faster speed and its prices in the model's unit (domain/engine/settings-catalogue.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Speed {
    pub name: Box<[u8]>,
    pub also: Box<[Box<[u8]>]>,
    pub input_price: u64,
    pub cached_price: u64,
    /// `None` prices cache writes at the input rate.
    pub cache_write_price: Option<u64>,
    pub output_price: u64,
}

/// One configured model and its deployment-unit prices (domain/agent/charter.md, 5).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Model {
    pub provider: u32,
    pub dialect: u32,
    pub endpoint: u32,
    /// The endpoint's backend, when it takes program sources (protocol/configuration-engine.md, 1).
    pub program: Option<Box<[u8]>>,
    pub name: Box<[u8]>,
    /// The input tokens a conversation's window may hold on this model.
    pub window: u32,
    /// Prompt cache life in milliseconds; zero for none (domain/tasks/standing.md, 5.3).
    pub cache_life_ms: u32,
    /// The most output tokens one completion may have, thinking included.
    pub output: u32,
    pub input_price: u64,
    pub cached_price: u64,
    /// Cache writes, when priced apart from fresh input.
    pub cache_write_price: Option<u64>,
    pub output_price: u64,
    pub price_unit: u32,
    /// The efforts the model declares, by name in its order; a task's LLM choice names one by
    /// index, and none for a model that declares none (domain/tasks/README.md, 3).
    pub efforts: Box<[Box<[u8]>]>,
    /// On a configured model and a charter's, the default a task given no LLM choice takes,
    /// one of `efforts` by name, or `None` for its first (protocol/configuration-engine.md, 1).
    /// On a run's charter, its task's choice's (domain/engine/executors.md, 1), or `None` for the LLM
    /// provider's default when the model declares no efforts.
    pub effort: Option<Box<[u8]>>,
    /// The faster speeds the model declares, at most four, in the order given.
    pub speeds: Box<[Speed]>,
    /// On a configured model, its default, or `None` for standard. In a charter's value, the
    /// chosen speed by name, `standard`, or `None` to inherit the model's default. On a charter's
    /// resolution or a run's charter, the speed it takes, `None` for standard.
    pub speed: Option<Box<[u8]>>,
}

impl Model {
    /// An unoccupied catalogue position (domain/engine/settings-catalogue.md, 1).
    #[must_use]
    pub fn hole() -> Self {
        Self {
            provider: 0,
            dialect: 0,
            endpoint: 0,
            program: None,
            name: Box::default(),
            window: 0,
            cache_life_ms: 0,
            output: 0,
            input_price: 0,
            cached_price: 0,
            cache_write_price: None,
            output_price: 0,
            price_unit: 0,
            efforts: Box::default(),
            effort: None,
            speeds: Box::default(),
            speed: None,
        }
    }
    #[must_use]
    pub fn is_hole(&self) -> bool {
        self.name.is_empty()
    }

    /// The speed `speed` names among `speeds`; `None` at the standard speed.
    #[must_use]
    pub fn run_speed(&self) -> Option<&Speed> {
        self.speed_named(self.speed.as_deref()?)
    }

    /// A declared speed by its own name, never by an alias.
    #[must_use]
    #[expect(clippy::manual_find, reason = "a bounded search in the step subset, without a closure")]
    pub fn speed_named(&self, name: &[u8]) -> Option<&Speed> {
        for speed in &self.speeds {
            if speed.name.as_ref() == name {
                return Some(speed);
            }
        }
        None
    }

    /// A speed a choice may name: a declaration by its own name, `standard`, or no override.
    #[must_use]
    pub fn takes_speed(&self, name: Option<&[u8]>) -> bool {
        match name {
            Some(name) => name == STANDARD_SPEED || self.speed_named(name).is_some(),
            None => true,
        }
    }

    /// The explicit name to use if this model runs at standard
    /// (domain/engine/executors.md, 1). An `OpenAI` project may default to a faster speed.
    #[must_use]
    pub fn standard_speed_override(&self) -> Option<&'static [u8]> {
        const OPENAI: u32 = 3;
        if self.dialect == OPENAI && self.program.is_none() && !self.speeds.is_empty() {
            Some(b"default")
        } else {
            None
        }
    }

    /// The default effort a task given no LLM choice takes (domain/tasks/README.md, 3).
    #[must_use]
    pub fn default_effort(&self) -> Option<&[u8]> {
        match &self.effort {
            Some(effort) => Some(effort.as_ref()),
            None => match self.efforts.first() {
                Some(effort) => Some(effort.as_ref()),
                None => None,
            },
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ModelSource {
    Stock,
    List,
    Person,
}

/// One whole model setting (jig/docs/design/domain/engine/settings.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CatalogueModel {
    pub number: u32,
    pub model: Model,
    pub shown: Option<Box<[u8]>>,
    pub description: Option<Box<[u8]>>,
    pub picker: bool,
    pub withdrawn: bool,
    pub source: ModelSource,
    pub estimated: bool,
    pub first_read: Option<Wall>,
}
