//! The worker's per-member prepare outcomes (domain/landing-prepare.md, 1.2).
use alloc::boxed::Box;
use temper_engine_domain_forge_landing::Outcome;

pub use temper_engine_domain_forge_landing::{HooksLeft, Settlement};

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Prepared {
    /// Position in the landing, counted from zero.
    pub member: u16,
    pub outcome: Outcome,
    pub files: Box<[u8]>,
    pub settled: Option<Settlement>,
    pub left: Option<HooksLeft>,
}
