//! Integer JSON for supplied read facts.
use crate::jig::render::Parts;
use jig_client::contract::Block;
use skein_json::writer::{Encoder, Limits as JsonLimits};

#[derive(Clone, Copy)]
pub(super) struct ThinkingRoom {
    pub seen: bool,
    pub text: usize,
    pub encoded: u32,
}

impl ThinkingRoom {
    pub const OVERHEAD: u32 = 15; // {"thinking":""}, including the string's quotes.

    pub fn empty() -> Self {
        Self { seen: false, text: 0, encoded: 0 }
    }

    fn write(&mut self, bytes: &[u8], comma: bool, out: &mut Encoder) -> bool {
        self.seen = true;
        let overhead = Self::OVERHEAD.saturating_add(u32::from(comma));
        let spare = self.encoded.saturating_sub(overhead);
        if spare == 0 || self.text == 0 {
            return false;
        }
        let end = super::super::text_end(bytes, self.text);
        if end == 0 {
            return false;
        }
        let (end, size) = fit_string(bytes, end, spare);
        if end == 0 {
            return false;
        }
        self.text = self.text.checked_sub(end).expect("summary fits spare text room");
        self.encoded = self.encoded.checked_sub(overhead.saturating_add(size)).expect("summary fits JSON room");
        out.object_start();
        out.key(b"thinking");
        out.string(bytes.get(..end).expect("fitted UTF-8 prefix"));
        out.object_end();
        true
    }
}

// Use the writer's escaping rules, not a byte-to-JSON-length estimate. When
// only part of the text fits, search byte offsets then round down to UTF-8.
fn fit_string(bytes: &[u8], end: usize, spare: u32) -> (usize, u32) {
    let bounds = JsonLimits { depth: 0, length: spare.saturating_add(2) };
    if let Some(size) = string_cost(bytes, end, bounds) {
        return (end, size);
    }
    let mut low = 0_usize;
    let mut high = end;
    let mut size = 0;
    for _ in 0..usize::BITS {
        let mid = low.midpoint(high);
        if mid == low {
            break;
        }
        let end = super::super::text_end(bytes, mid);
        match string_cost(bytes, end, bounds) {
            Some(cost) => {
                low = mid;
                size = cost;
            }
            None => high = mid,
        }
    }
    (super::super::text_end(bytes, low), size)
}

fn string_cost(bytes: &[u8], end: usize, bounds: JsonLimits) -> Option<u32> {
    let mut measure = Encoder::measure(&bounds);
    measure.string(bytes.get(..end).expect("fitted UTF-8 prefix"));
    Some(measure.measured().ok()?.checked_sub(2).expect("string quotes"))
}

fn encode_block(value: &Block, comma: &mut bool, parts: &dyn Parts, out: &mut Encoder, budget: &mut super::Cut) {
    match value {
        Block::Thinking(text) => {
            if let Some(window) = &mut budget.turn
                && let Some(room) = window.thinking_mut()
                && room.write(text.bytes(), *comma, out)
            {
                *comma = true;
            }
        }
        Block::Text(field_0) => {
            out.object_start();
            out.key(b"text");
            budget.part((field_0).bytes(), Some(parts), out);
            out.object_end();
        }
        Block::Opaque { dialect, size } => {
            out.object_start();
            out.key(b"opaque");
            out.object_start();
            out.key(b"dialect");
            budget.words((dialect).bytes(), out);
            out.key(b"size");
            out.unsigned(*(size));
            out.object_end();
            out.object_end();
        }
        Block::Call(field_0) => {
            out.object_start();
            out.key(b"call");
            encode_call(field_0, Some(parts), out, budget);
            out.object_end();
        }
        Block::Result { call, summary, failed } => {
            out.object_start();
            out.key(b"result");
            out.object_start();
            out.key(b"call");
            out.unsigned(*(call));
            out.key(b"summary");
            budget.payload((summary).bytes(), Some(parts), out);
            out.key(b"failed");
            out.boolean(*(failed));
            out.object_end();
            out.object_end();
        }
    }
}

#[cfg(test)]
#[test]
fn thinking_uses_only_spare_text_and_escaped_json_bytes() {
    const WORDS: &[u8] = "É\n\"more\"".as_bytes();
    const ORDINARY: &[u8] = br#"["ordinary"]"#;
    fn page(out: &mut Encoder, mut room: ThinkingRoom) {
        out.array_start();
        room.write(WORDS, true, out);
        out.string(b"ordinary");
        out.array_end();
    }
    let cases: &[(usize, u32, &[u8])] = &[
        (1, 200, ORDINARY), // Not even É fits in the remaining text budget.
        (2, 200, "[{\"thinking\":\"É\"},\"ordinary\"]".as_bytes()),
        (100, 17, ORDINARY), // An object delimiter, array separator and É need 18 bytes.
        (100, 20, "[{\"thinking\":\"É\\n\"},\"ordinary\"]".as_bytes()),
    ];
    for &(text, encoded, expected) in cases {
        let room = ThinkingRoom { seen: false, text, encoded };
        let length = u32::try_from(ORDINARY.len()).expect("fixture bytes").checked_add(encoded).expect("fits");
        let bounds = JsonLimits { depth: 2, length };
        let mut measure = Encoder::measure(&bounds);
        page(&mut measure, room);
        let mut out = Encoder::write(measure.measured().expect("summary fits spare encoded room"), &bounds);
        page(&mut out, room);
        assert_eq!(out.finish().as_ref(), expected, "spare text {text}, JSON {encoded}");
    }
}

pub(super) fn encode_call(
    value: &jig_client::contract::Call,
    parts: Option<&dyn Parts>,
    out: &mut Encoder,
    budget: &mut super::Cut,
) {
    out.object_start();
    out.key(b"number");
    out.unsigned(value.number);
    out.key(b"tool");
    out.string(value.tool.bytes());
    out.key(b"input");
    budget.payload(value.input.bytes(), parts, out);
    out.key(b"outcome");
    match &value.outcome {
        Some(item_1) => {
            budget.payload((item_1).bytes(), parts, out);
        }
        None => out.null(),
    }
    out.key(b"failed");
    out.boolean(value.failed);
    out.key(b"answer");
    match value.answer {
        Some(word) => out.string(word),
        None => out.null(),
    }
    out.key(b"objects");
    out.array_start();
    for item_2 in &value.objects {
        super::encode_object_key(item_2, out, budget);
    }
    out.array_end();
    out.key(b"parts");
    out.array_start();
    for item_3 in &value.parts {
        super::encode_part(item_3, out, budget);
    }
    out.array_end();
    out.object_end();
}

pub(super) fn encode_current_call(
    value: &jig_client::contract::CurrentCall,
    out: &mut Encoder,
    budget: &mut super::Cut,
) {
    out.object_start();
    out.key(b"identity");
    super::encode_call_identity(&value.identity, out, budget);
    out.key(b"tool");
    out.string(value.tool.bytes());
    out.key(b"input");
    budget.words(value.input.bytes(), out);
    out.key(b"cut");
    out.boolean(value.cut);
    out.key(b"began");
    match &value.began {
        Some(item_1) => {
            out.unsigned((item_1).as_nanos());
        }
        None => out.null(),
    }
    out.object_end();
}

pub(super) fn encode_live_call(value: &jig_client::contract::LiveCall, out: &mut Encoder, budget: &mut super::Cut) {
    match value {
        jig_client::contract::LiveCall::Decoded(field_0) => {
            out.object_start();
            out.key(b"decoded");
            encode_call(field_0, None, out, budget);
            out.object_end();
        }
        jig_client::contract::LiveCall::Raw(field_0) => {
            out.object_start();
            out.key(b"raw");
            encode_current_call(field_0, out, budget);
            out.object_end();
        }
    }
}

pub(super) fn encode_message(
    value: &jig_client::contract::Message,
    parts: &dyn Parts,
    out: &mut Encoder,
    budget: &mut super::Cut,
) {
    out.object_start();
    out.key(b"speaker");
    encode_speaker(value.speaker, out, budget);
    out.key(b"blocks");
    out.array_start();
    // A summary adds one separator if the ordinary array already contains
    // anything, even when the summary is written before the first block.
    let mut comma = false;
    if let Some(window) = &budget.turn
        && let Some(room) = window.thinking()
        && room.encoded > 0
    {
        for block in &value.blocks {
            match block {
                Block::Thinking(_) => {}
                Block::Text(_) | Block::Opaque { .. } | Block::Call(_) | Block::Result { .. } => {
                    comma = true;
                    break;
                }
            }
        }
    }
    for item_1 in &value.blocks {
        encode_block(item_1, &mut comma, parts, out, budget);
    }
    out.array_end();
    out.object_end();
}

pub(super) fn encode_provisional_turn_name(
    value: &jig_client::contract::ProvisionalTurnName,
    out: &mut Encoder,
    _budget: &mut super::Cut,
) {
    out.object_start();
    out.key(b"attempt");
    out.unsigned(value.attempt);
    out.key(b"number");
    out.unsigned(u64::from(value.number));
    out.key(b"retry");
    out.unsigned(u64::from(value.retry));
    out.object_end();
}

pub(super) fn encode_speaker(value: jig_client::contract::Speaker, out: &mut Encoder, _budget: &mut super::Cut) {
    let value = &value;
    match value {
        jig_client::contract::Speaker::Person => out.string(b"person"),
        jig_client::contract::Speaker::Assistant => out.string(b"assistant"),
        jig_client::contract::Speaker::Tool => out.string(b"tool"),
        jig_client::contract::Speaker::System => out.string(b"system"),
    }
}

pub(super) fn encode_turn(
    value: &jig_client::contract::Turn,
    parts: &dyn Parts,
    out: &mut Encoder,
    budget: &mut super::Cut,
) {
    out.object_start();
    out.key(b"messages");
    out.array_start();
    for item_1 in &value.messages {
        encode_message(item_1, parts, out, budget);
    }
    out.array_end();
    out.key(b"used");
    encode_usage(&value.used, out, budget);
    out.key(b"spent");
    out.unsigned(value.spent);
    out.key(b"read_through");
    match &value.read_through {
        Some(item_2) => {
            out.unsigned(*(item_2));
        }
        None => out.null(),
    }
    out.key(b"cut");
    out.boolean(value.cut);
    out.object_end();
}

pub(super) fn encode_turn_name(value: &jig_client::contract::TurnName, out: &mut Encoder, _budget: &mut super::Cut) {
    out.object_start();
    out.key(b"attempt");
    out.unsigned(value.attempt);
    out.key(b"number");
    out.unsigned(u64::from(value.number));
    out.object_end();
}

pub(super) fn encode_turn_problem(
    value: &jig_client::contract::TurnProblem,
    out: &mut Encoder,
    _budget: &mut super::Cut,
) {
    match value {
        jig_client::contract::TurnProblem::Version { found } => {
            out.object_start();
            out.key(b"version");
            out.object_start();
            out.key(b"found");
            out.unsigned(u64::from(*(found)));
            out.object_end();
            out.object_end();
        }
        jig_client::contract::TurnProblem::Malformed => out.string(b"malformed"),
        jig_client::contract::TurnProblem::TooLarge { bytes } => {
            out.object_start();
            out.key(b"too_large");
            out.object_start();
            out.key(b"bytes");
            out.unsigned(*(bytes));
            out.object_end();
            out.object_end();
        }
    }
}

pub(super) fn encode_turn_read(
    value: &jig_client::contract::TurnRead,
    parts: &dyn Parts,
    out: &mut Encoder,
    budget: &mut super::Cut,
) {
    match value {
        jig_client::contract::TurnRead::Decoded(field_0) => {
            out.object_start();
            out.key(b"decoded");
            encode_turn(field_0, parts, out, budget);
            out.object_end();
        }
        jig_client::contract::TurnRead::Undecodable { why } => {
            out.object_start();
            out.key(b"undecodable");
            out.object_start();
            out.key(b"why");
            encode_turn_problem(why, out, budget);
            out.object_end();
            out.object_end();
        }
    }
}

pub(super) fn encode_usage(value: &jig_client::contract::Usage, out: &mut Encoder, _budget: &mut super::Cut) {
    out.object_start();
    out.key(b"input");
    out.unsigned(value.input);
    out.key(b"output");
    out.unsigned(value.output);
    out.key(b"cached");
    out.unsigned(value.cached);
    out.key(b"cache_written");
    out.unsigned(value.cache_written);
    out.object_end();
}
