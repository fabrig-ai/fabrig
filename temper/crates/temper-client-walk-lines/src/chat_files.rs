//! The chat-files journey's local input, staged before the terminal starts (temper/docs/design/client/tui/journeys.md, 9).

use crate::walk::{Client, Walk};

pub const JOURNEY: &str = "chat-files";
pub const INPUT_NAME: &str = "orchard note.txt";
pub const INPUT_BYTES: &[u8] = b"orchard-ticket=violet-73\ncrate-count=14\n";

#[must_use]
pub fn needed(walk: &Walk) -> bool {
    walk.chain.iter().any(|journey| journey.name == JOURNEY && journey.client == Client::Tui)
}
