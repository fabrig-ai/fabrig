//! Synthetic v8 turns for store reads that distinguish display from ordinary replay.

use alloc::{boxed::Box, format, string::String};
use skein_lib::List;
use skein_llm::{DocumentLimits, Json, Provider, Replay};
use smith_transcript::v8::{self as wire, Record};

pub const SUMMARY_MARKER: &str = "display summary marker";

/// The two forms differ only in the Responses reasoning summary list.
#[must_use]
pub fn responses_turn(text: &[u8], summary: &str, place: u32) -> Box<[u8]> {
    let summary = if summary.is_empty() {
        String::from("[]")
    } else {
        format!(r#"[{{"type":"summary_text","text":"{summary}"}}]"#)
    };
    let json =
        format!(r#"[{{"type":"reasoning","id":"r1","encrypted_content":"synthetic replay","summary":{summary}}}]"#);
    let bytes = u32::try_from(json.len()).expect("bounded fixture");
    let limits = DocumentLimits { bytes, strings: bytes, tokens: bytes, depth: 8 };
    let replay = Replay {
        provider: Provider::OpenAi,
        value: Json::from_bytes(json.as_bytes(), &limits).expect("synthetic Responses replay"),
    };
    let blocks = List::from_boxed(Box::new([
        wire::Block::Opaque(wire::Opaque { dialect: 3, bytes: replay.to_bytes(&limits).expect("bounded replay") }),
        wire::Block::Text(wire::Text { text: Box::from(text), replay: None }),
    ]));
    let turn = wire::Turn {
        context_reference: None,
        system: None,
        kind: wire::TurnKind::Ordinary,
        opening: if place == 1 {
            Some(wire::Opening {
                affinity: wire::Affinity { key: [7; 16], thread: 0 },
                account: None,
                backend: wire::Backend::Direct,
            })
        } else {
            None
        },
        endpoint: Box::from(b"fake".as_slice()),
        model: Box::from(b"small".as_slice()),
        effort: None,
        dialect: 3,
        place,
        usage: wire::Usage { input: None, output: None, cache_read: None, cache_write: None, reasoning: None },
        spent: 0,
        jobs: 0,
        messages: List::from_boxed(Box::new([wire::Message { role: wire::Role::Assistant, blocks }])),
    };
    turn.encode(&wire::CEILINGS).expect("bounded turn fixture")
}
