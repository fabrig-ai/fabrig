//! Synthetic opaque replay for the transcript copy and limits tests.

use skein_llm::{DocumentLimits, Json, Provider, Replay};

pub(crate) const POPULATED: &[u8] = br#"{"type":"reasoning","id":"sample","summary":[{"type":"summary_text","text":"synthetic display"}],"encrypted_content":"opaque"}"#;
pub(crate) const ORDINARY: &[u8] = br#"{"type":"reasoning","id":"sample","summary":[],"encrypted_content":"opaque"}"#;

pub(crate) fn envelope(provider: Provider, payload: &[u8]) -> Box<[u8]> {
    let limits = DocumentLimits { bytes: 1024, strings: 1024, tokens: 256, depth: 8 };
    Replay { provider, value: Json::from_bytes(payload, &limits).expect("synthetic document") }
        .to_bytes(&limits)
        .expect("synthetic replay envelope")
}
