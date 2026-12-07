//! Repair limits resolved at engine start (temper/docs/design/domain/red-repairs.md, 7–8).
use core::ops::RangeInclusive;

pub const REPAIR_GOALS: RangeInclusive<u8> = 1..=16;
pub const REPAIR_ATTEMPTS: RangeInclusive<u8> = 1..=8;
pub const REPAIR_DEADLINE_MS: RangeInclusive<u64> = 3_600_000..=604_800_000;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct RepairSettings {
    pub goals: u8,
    pub attempts: u8,
    pub deadline_ms: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Repairs {
    pub goals: u8,
    pub attempts: u8,
    pub deadline_ms: u64,
}
