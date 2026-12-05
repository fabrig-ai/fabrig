//! Bounded durable envelopes for provider-owned replay metadata.
//! Applications keep these bytes without knowing a provider's JSON fields.

use crate::{DocumentLimits, Error, Invalid, Json, Provider, Replay, Unsupported};
use alloc::boxed::Box;
use skein_lib::{Reader, Writer, usize_of};

const VERSION: u16 = 1;
/// Fixed version, provider tag and length overhead, beyond the raw opaque cap.
/// Receivers reserve `replay_bytes` so every admitted raw replay fits its envelope.
pub const REPLAY_HEADER_BYTES: u32 = 7;
/// Per-turn ceiling for decoded UTF-8 reasoning summary text, including line breaks.
pub const REASONING_SUMMARY_BYTES: u32 = 16 * 1024;

/// Maximum complete durable envelope for the supplied raw metadata allowance.
/// Checked overflow refuses configuration rather than reducing replay storage.
#[must_use]
pub const fn replay_bytes(limits: &DocumentLimits) -> Option<u32> {
    limits.bytes.checked_add(REPLAY_HEADER_BYTES)
}

/// Bounds replay transit.
/// Transit heap for encoding/decoding, including simultaneous raw/output bytes
/// and bounded JSON machines/token storage. Caller-owned input storage is separate.
#[must_use]
pub fn replay_bound(limits: &DocumentLimits) -> Option<u64> {
    crate::document::document_bound(limits)?
        .checked_add(u64::from(limits.bytes).checked_mul(2)?)?
        .checked_add(u64::from(REPLAY_HEADER_BYTES))
}

fn envelope(data: &[u8], provider: Provider, limits: &DocumentLimits) -> Result<Box<[u8]>, Error> {
    let length = u32::try_from(data.len()).or(Err(Error::limit(crate::Cap::Retained, limits.bytes)))?;
    let total = length.checked_add(REPLAY_HEADER_BYTES).ok_or(Error::limit(crate::Cap::Retained, limits.bytes))?;
    if length > limits.bytes {
        return Err(Error::limit(crate::Cap::Retained, limits.bytes));
    }
    let mut out = Writer::new(usize_of(total));
    out.put(&VERSION.to_be_bytes()).expect("measured replay header");
    let provider = match provider {
        Provider::OpenAi => 3_u8,
        Provider::Anthropic => 2_u8,
    };
    out.put(&[provider]).expect("measured provider tag");
    out.put(&length.to_be_bytes()).expect("measured replay length");
    out.put(data).expect("measured replay payload");
    Ok(out.finish())
}

impl Replay {
    /// Reads a UTF-8 prefix of the nonempty `OpenAI` Responses summary entries,
    /// joined with line breaks in replay order and capped by `REASONING_SUMMARY_BYTES`.
    /// An unreadable or unrecognized replay supplies no text.
    #[must_use]
    pub fn reasoning_summary(&self, bytes: u32) -> Box<[u8]> {
        if self.provider != Provider::OpenAi || bytes == 0 {
            return Box::new([]);
        }
        crate::openai::replay::summary(&self.value, usize_of(bytes.min(REASONING_SUMMARY_BYTES)))
    }

    /// Clears the `OpenAI` Responses summary lists in a read copy, keeping the
    /// remaining replay data. An unreadable Responses payload is refused, not
    /// returned unchanged. A rebuilt payload is admitted under `limits`.
    pub fn without_reasoning_summary(self, limits: &DocumentLimits) -> Result<Replay, Error> {
        if self.provider != Provider::OpenAi {
            return Ok(self);
        }
        match crate::openai::replay::without_summary(self.value, limits) {
            Ok(value) => Ok(Replay { provider: self.provider, value }),
            Err(error) => Err(crate::translate::decode_invalid(error, Invalid::Replay)),
        }
    }

    /// Encodes the ordinary envelope and reports whether it cleared a Responses summary list.
    /// The original remains available to an archival caller without cloning its document.
    pub fn ordinary_reasoning_bytes(&self, limits: &DocumentLimits) -> Result<(Box<[u8]>, bool), Error> {
        if self.provider == Provider::OpenAi {
            match crate::openai::replay::cleared_payload(&self.value, limits) {
                Ok(Some(data)) => {
                    match Json::from_bytes(&data, limits) {
                        Ok(value) => drop(value),
                        Err(error) => return Err(crate::translate::decode_invalid(error, Invalid::Replay)),
                    }
                    return Ok((envelope(&data, self.provider, limits)?, true));
                }
                Ok(None) => {}
                Err(error) => return Err(crate::translate::decode_invalid(error, Invalid::Replay)),
            }
        }
        Ok((self.to_bytes(limits)?, false))
    }

    /// Encodes complete metadata under the raw opaque cap plus the exported header.
    /// Unknown provider-owned fields stay in the envelope. Its interpretation
    /// and compatibility are checked again by the receiving Client.
    pub fn to_bytes(&self, limits: &DocumentLimits) -> Result<Box<[u8]>, Error> {
        let value = match Json::from_view(self.value.view(), limits) {
            Ok(value) => value,
            Err(error) => return Err(crate::translate::decode(error)),
        };
        let data = match value.to_bytes(limits) {
            Ok(data) => data,
            Err(error) => return Err(crate::translate::decode(error)),
        };
        envelope(&data, self.provider, limits)
    }

    /// Admits one complete bounded replay envelope. No trailing bytes, unknown
    /// version/tag or malformed JSON is accepted; Client checks block/dialect
    /// compatibility when the replay is used in a prompt.
    pub fn from_bytes(data: &[u8], limits: &DocumentLimits) -> Result<Replay, Error> {
        let maximum = replay_bytes(limits).ok_or(Error::limit(crate::Cap::Retained, limits.bytes))?;
        if data.len() > usize_of(maximum) {
            return Err(Error::limit(crate::Cap::Retained, limits.bytes));
        }
        let mut input = Reader::new(data);
        if input.u16() != Some(VERSION) {
            return Err(Error::Unsupported { cause: Unsupported::ReplayForm });
        }
        let provider = match input.u8() {
            Some(3) => Provider::OpenAi,
            Some(2) => Provider::Anthropic,
            Some(_) | None => return Err(Error::Unsupported { cause: Unsupported::ReplayForm }),
        };
        let length = input.u32().ok_or(Error::Invalid { cause: Invalid::Replay })?;
        if length > limits.bytes {
            return Err(Error::limit(crate::Cap::Retained, limits.bytes));
        }
        let data = input.bytes(length).ok_or(Error::Invalid { cause: Invalid::Replay })?;
        if input.remaining() != 0 {
            return Err(Error::Invalid { cause: Invalid::Replay });
        }
        let value = match Json::from_bytes(data, limits) {
            Ok(value) => value,
            Err(error) => return Err(crate::translate::decode(error)),
        };
        Ok(Replay { provider, value })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMITS: DocumentLimits = DocumentLimits { bytes: 2, strings: 2, tokens: 2, depth: 2 };
    const OPENAI: u8 = 3;
    const ANTHROPIC: u8 = 2;
    const SUMMARY_LIMITS: DocumentLimits =
        DocumentLimits { bytes: 20 * 1024, strings: 16 * 1024, tokens: 128, depth: 8 };
    const WIDE_READER: u32 = SUMMARY_LIMITS.bytes;
    const FIRST: &[u8] = r#"{"id":"r0","type":"reasoning","summary":[{"text":"é","type":"summary_text"},{"type":"summary_text","text":""},{"type":"other","text":"ignore"},{"type":"summary_text"},{"type":"summary_text","text":4},"skip",{"type":"summary_text","text":"猫z"}],"encrypted_content":"cipher-a","extra":{"summary":["keep nested"]}}"#.as_bytes();
    const FIRST_CLEARED: &[u8] = br#"{"id":"r0","type":"reasoning","summary":[],"encrypted_content":"cipher-a","extra":{"summary":["keep nested"]}}"#;
    const SECOND: &[u8] = br#"{"type":"reasoning","id":"r1","encrypted_content":"cipher-b","summary":[{"type":"summary_text","text":"later"}]}"#;
    const SECOND_CLEARED: &[u8] = br#"{"type":"reasoning","id":"r1","encrypted_content":"cipher-b","summary":[]}"#;
    const OTHER_ITEM: &[u8] = br#"{"type":"future","summary":[{"type":"summary_text","text":"not reasoning"}]}"#;
    const UNUSABLE_ENTRIES: &[u8] = br#"{"type":"reasoning","id":"r2","summary":[{"type":true,"text":"not visible"},{"type":"summary_text","text":null},false]}"#;
    const UNUSABLE_CLEARED: &[u8] = br#"{"type":"reasoning","id":"r2","summary":[]}"#;

    fn envelope(tag: u8, payload: &[u8]) -> Box<[u8]> {
        let length = u32::try_from(payload.len()).expect("bounded fixture");
        let capacity = length.checked_add(REPLAY_HEADER_BYTES).expect("bounded envelope");
        let mut out = Writer::new(usize_of(capacity));
        out.put(&[0, 1, tag]).expect("fixture version and provider");
        out.put(&length.to_be_bytes()).expect("fixture length");
        out.put(payload).expect("fixture payload");
        out.finish()
    }

    fn admitted(payload: &[u8]) -> Replay {
        Replay::from_bytes(&envelope(OPENAI, payload), &SUMMARY_LIMITS).expect("bounded replay fixture")
    }

    #[expect(clippy::disallowed_methods, reason = "unit fixtures join literal replay objects into an ordered array")]
    fn run(items: &[&[u8]]) -> Box<[u8]> {
        [b"[", items.join(&b',').as_slice(), b"]"].concat().into_boxed_slice()
    }

    #[test]
    fn display_reads_only_nonempty_summary_text_in_replay_order() {
        let ordered = run(&[FIRST, OTHER_ITEM, SECOND]);
        for (payload, expected) in [(FIRST, "é\n猫z"), (ordered.as_ref(), "é\n猫z\nlater")] {
            assert_eq!(admitted(payload).reasoning_summary(WIDE_READER).as_ref(), expected.as_bytes());
        }
    }

    #[test]
    fn unrecognized_or_unreadable_envelopes_supply_no_display_text() {
        let mixed = run(&[FIRST, b"null"]);
        for stored in [
            envelope(ANTHROPIC, FIRST),
            envelope(OPENAI, OTHER_ITEM),
            Box::from([0, 1, OPENAI].as_slice()),
            envelope(OPENAI, b"{\"type\":\"reasoning\""),
            envelope(OPENAI, b"true"),
            envelope(OPENAI, &mixed),
        ] {
            let text = match Replay::from_bytes(&stored, &SUMMARY_LIMITS) {
                Ok(replay) => replay.reasoning_summary(WIDE_READER),
                Err(_) => Box::new([]), // Unreadable envelopes are absent at a display boundary.
            };
            assert!(text.is_empty(), "envelope {stored:?} supplied display text");
        }
    }

    #[test]
    fn caller_limit_counts_utf8_bytes_and_inter_entry_newlines() {
        let replay = admitted(FIRST);
        for (bound, expected) in [
            (0, ""),
            (1, ""), // é needs two bytes.
            (2, "é"),
            (3, "é\n"),
            (5, "é\n"), // 猫 needs three bytes after the separator.
            (6, "é\n猫"),
            (7, "é\n猫z"),
        ] {
            assert_eq!(replay.reasoning_summary(bound).as_ref(), expected.as_bytes(), "bound {bound}");
        }
    }

    #[test]
    #[expect(clippy::disallowed_macros, reason = "the fixture builds entries spanning the display ceiling")]
    fn sixteen_kibibytes_caps_the_whole_run_including_separators() {
        const CEILING: u32 = 16 * 1024;
        const LAST_ENTRY: &str = "é猫"; // Only é fits after padding and the newline.
        const PADDING: usize = 16 * 1024 - "\né".len();
        let padding = "x".repeat(PADDING);
        let first = format!(r#"{{"type":"reasoning","summary":[{{"type":"summary_text","text":"{padding}"}}]}}"#);
        let last = format!(r#"{{"type":"reasoning","summary":[{{"type":"summary_text","text":"{LAST_ENTRY}"}}]}}"#);
        let replay = admitted(&run(&[first.as_bytes(), last.as_bytes()]));
        let expected = format!("{padding}\né");
        for bound in [CEILING, WIDE_READER] {
            assert_eq!(replay.reasoning_summary(bound).as_ref(), expected.as_bytes(), "bound {bound}");
        }
    }

    #[test]
    fn withheld_copy_roundtrips_with_lists_cleared_and_other_fields_intact() {
        let ordered = run(&[FIRST, OTHER_ITEM, UNUSABLE_ENTRIES, SECOND]);
        let ordered_cleared = run(&[FIRST_CLEARED, OTHER_ITEM, UNUSABLE_CLEARED, SECOND_CLEARED]);
        for (payload, cleared_payload) in [(FIRST, FIRST_CLEARED), (ordered.as_ref(), ordered_cleared.as_ref())] {
            let stored = envelope(OPENAI, payload);
            let replay = Replay::from_bytes(&stored, &SUMMARY_LIMITS).expect("populated archive");
            let cleared = replay.clone().without_reasoning_summary(&SUMMARY_LIMITS).expect("withheld copy");
            let encoded = cleared.to_bytes(&SUMMARY_LIMITS).expect("cleared envelope");
            assert_eq!(encoded, envelope(OPENAI, cleared_payload));
            let reread = Replay::from_bytes(&encoded, &SUMMARY_LIMITS).expect("read cleared form");
            assert!(reread.reasoning_summary(WIDE_READER).is_empty());
            assert_eq!(replay.to_bytes(&SUMMARY_LIMITS), Ok(stored));
        }
    }

    #[test]
    fn withholding_keeps_no_op_envelopes_byte_for_byte() {
        for (tag, payload) in [
            (ANTHROPIC, FIRST),
            (OPENAI, OTHER_ITEM),
            (OPENAI, FIRST_CLEARED),
            (OPENAI, br#"{"type":"reasoning","encrypted_content":"still opaque"}"#.as_slice()),
            (OPENAI, br#"{"item_id":"opaque metadata"}"#.as_slice()),
        ] {
            let stored = envelope(tag, payload);
            let replay = Replay::from_bytes(&stored, &SUMMARY_LIMITS).expect("admitted unchanged form");
            let withheld = replay.without_reasoning_summary(&SUMMARY_LIMITS).expect("no lists to clear");
            assert_eq!(withheld.to_bytes(&SUMMARY_LIMITS), Ok(stored));
        }
    }

    #[test]
    fn withholding_refuses_unreadable_responses_payload_shapes() {
        let mixed = run(&[FIRST, b"null"]);
        for payload in [
            b"true".as_slice(),
            mixed.as_ref(),
            br#"{"type":"future","type":"reasoning","summary":["ambiguous"]}"#,
            br#"{"type":"reasoning","summary":[],"summary":["ambiguous"]}"#,
            br#"{"type":false,"summary":["ambiguous"]}"#,
        ] {
            assert_eq!(
                admitted(payload).without_reasoning_summary(&SUMMARY_LIMITS),
                Err(Error::Invalid { cause: Invalid::Replay }),
            );
        }
    }

    #[test]
    fn withholding_respects_the_rebuilt_payload_byte_limit() {
        const EXACT: usize = FIRST_CLEARED.len();
        const ONE_SHORT: usize = EXACT - 1;
        let replay = admitted(FIRST);
        let exact = u32::try_from(EXACT).expect("bounded fixture");
        let short = u32::try_from(ONE_SHORT).expect("bounded fixture");
        for (bound, expected) in [
            (exact, Ok(admitted(FIRST_CLEARED))),
            (short, Err(Error::Limit { which: crate::Cap::Retained, bound: u64::from(short) })),
        ] {
            assert_eq!(
                replay.clone().without_reasoning_summary(&DocumentLimits { bytes: bound, ..SUMMARY_LIMITS }),
                expected,
            );
        }
    }

    #[test]
    fn unknown_provider_tags_including_one_are_refused() {
        for tag in [0, 1, 4, 255] {
            let envelope = [0, 1, tag, 0, 0, 0, 2, b'{', b'}'];
            assert_eq!(
                Replay::from_bytes(&envelope, &LIMITS),
                Err(Error::Unsupported { cause: Unsupported::ReplayForm }),
                "tag {tag}"
            );
        }
    }

    #[test]
    fn anthropic_and_openai_keep_their_stored_provider_tags() {
        for (tag, provider) in [(2, Provider::Anthropic), (3, Provider::OpenAi)] {
            let envelope = [0, 1, tag, 0, 0, 0, 2, b'{', b'}'];
            let replay = Replay::from_bytes(&envelope, &LIMITS).expect("known provider");
            assert_eq!(replay.provider, provider);
            assert_eq!(replay.to_bytes(&LIMITS).expect("bounded replay").as_ref(), envelope);
        }
    }
}
