//! A party’s model choices (jig/docs/design/domain/tasks/README.md, 3).

use alloc::boxed::Box;

/// One configured model with its effort and speed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ModelEffort {
    /// The configured model, in configuration's order.
    pub model: u8,
    /// One of the efforts the model declares, in its order; `None` is its LLM provider's default.
    pub effort: Option<u8>,
    /// A speed the model declares, `standard`, or `None` for the charter's resolution.
    pub speed: Option<skein_lib::Name<32>>,
}

/// What an agent task's runs' LLMs are: its main model and those its sub-agents may use.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct LlmChoice {
    /// Creator preference, separate from the task's last successfully claimed account.
    pub account: Option<u32>,
    pub main: Option<ModelEffort>,
    /// Bounded at admission.
    pub subagents: Option<Box<[ModelEffort]>>,
    pub later: Option<LlmLater>,
}

/// The choice every run whose reasons hold no `first` takes
/// (jig/docs/design/domain/tasks/README.md, 3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct LlmLater {
    pub main: Option<ModelEffort>,
    /// Each named once; bounded at admission.
    pub subagents: Option<Box<[ModelEffort]>>,
}

/// A literal ALL or a frozen mask into its record's model-name context (jig/docs/design/protocol/store/records.md, 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Models {
    All,
    Named(u64),
}
impl Models {
    pub const ALL: Self = Self::All;
    pub const NONE: Self = Self::Named(0);
    #[must_use]
    pub const fn bits(self) -> u64 {
        match self {
            Self::All => u64::MAX,
            Self::Named(bits) => bits,
        }
    }
    #[must_use]
    pub const fn is_all(self) -> bool {
        match self {
            Self::All => true,
            Self::Named(_) => false,
        }
    }
    #[must_use]
    pub const fn from_parts(bits: u64, all: bool) -> Self {
        if all { Self::All } else { Self::Named(bits) }
    }
    /// Reordering and removal affect effective authority, never a retained ask's identity.
    #[must_use]
    pub fn remap(self, moved: &[u64; 64]) -> Self {
        match self {
            Self::All => Self::All,
            Self::Named(bits) => {
                let mut result = 0;
                for (bit, today) in moved.iter().enumerate() {
                    if bits.checked_shr(u32::try_from(bit).expect("bounded bit")).unwrap_or(0) & 1 == 1 {
                        result |= today;
                    }
                }
                Self::Named(result)
            }
        }
    }
}
