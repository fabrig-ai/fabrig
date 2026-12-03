//! Repair limits resolved at engine start (temper/docs/design/domain/red-repairs.md, 7–8).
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
