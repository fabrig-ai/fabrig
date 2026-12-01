//! Secrets are checked in root formatting, stored bytes and actual agent environments.
#[cfg(test)]
mod tests;
use crate::fixtures;
use aho_corasick::AhoCorasick;
use std::{cell::OnceCell, fmt};

const ISSUED: [(&str, &[u8]); 3] = [
    ("LLM access token", fixtures::LLM_TOKEN),
    ("git identity token", fixtures::GIT_TOKEN),
    ("forge API token", fixtures::API_TOKEN),
];

/// Reuse the search across the durable observer's file completions.
#[derive(Default)]
pub(super) struct StoreSearch(OnceCell<AhoCorasick>);

impl StoreSearch {
    pub(super) fn check(&self, bytes: &[u8]) -> Result<(), String> {
        let search = self.0.get_or_init(|| {
            let rendered = ISSUED.map(|(_, token)| format!("{token:?}"));
            let patterns = ISSUED.iter().zip(&rendered).flat_map(|((_, token), debug)| [*token, debug.as_bytes()]);
            AhoCorasick::new(patterns).expect("fixture token patterns")
        });
        // Lossy UTF-8 decoding cannot introduce either ASCII spelling. Only
        // a hit needs the ordered search that chooses which token to name.
        if search.is_match(bytes) { check(bytes, "store bytes") } else { Ok(()) }
    }
}

/// The issued value's name, never the value itself.
#[must_use]
pub fn in_bytes(bytes: &[u8]) -> Option<&'static str> {
    // The issued fixture tokens and their Debug representations are ASCII.
    // Lossy decoding preserves every ASCII run, even in binary store frames.
    let text = String::from_utf8_lossy(bytes);
    for (name, token) in ISSUED {
        let rendered = format!("{token:?}");
        if text.contains(std::str::from_utf8(token).expect("ASCII fixture token")) || text.contains(&rendered) {
            return Some(name);
        }
    }
    None
}
pub(crate) struct Roots<'a>(pub &'a temper_service::Service);
impl fmt::Debug for Roots<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt_roots(formatter)
    }
}
pub(crate) fn check(bytes: &[u8], place: &str) -> Result<(), String> {
    if let Some(name) = in_bytes(bytes) {
        return Err(format!("{name} in {place}"));
    }
    Ok(())
}
