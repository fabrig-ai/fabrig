//! Recorded fixtures shared by temper's tests (temper/docs/design/testing/README.md, 5).

/// The B0 rung's recordings.
pub mod b0 {
    pub const LLM: &[u8] = include_bytes!("../b0/llm.json");
    pub const FORGE: &[u8] = include_bytes!("../b0/forge.json");
    pub const PERSON: &[u8] = include_bytes!("../b0/person.json");
    pub const TAKES: &[u8] = include_bytes!("../b0/takes.json");
}

/// The B1 rung's recordings.
pub mod b1 {
    pub const LLM: &[u8] = include_bytes!("../b1/llm.json");
    pub const FORGE: &[u8] = include_bytes!("../b1/forge.json");
    pub const PERSON: &[u8] = include_bytes!("../b1/person.json");
    pub const TAKES: &[u8] = include_bytes!("../b1/takes.json");
}

/// The turn-landing scripts object, not a full LLM document.
pub mod turn_landing {
    pub const SCRIPTS: &[u8] = include_bytes!("../turn-landing/scripts.json");
}
