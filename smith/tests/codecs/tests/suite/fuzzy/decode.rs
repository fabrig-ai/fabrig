//! Deterministic arbitrary bytes through each top-level family record
//! (protocol/charter.md, section 8; protocol/transcript.md, section 9;
//! protocol/channel.md, section 10).

use skein_lib::{Reader, Rng};
use smith_channel::Record;

macro_rules! check {
    ($bytes:expr, $family:ident, $record:ident) => {
        if let Ok(value) = $family::$record::decode(&$family::CEILINGS, &mut Reader::new($bytes)) {
            let bytes = value.encode(&$family::CEILINGS).expect("decoded value encodes");
            assert_eq!(bytes.as_ref(), $bytes);
        }
    };
}

fn check_all(bytes: &[u8]) {
    check!(bytes, smith_charter, Charter);
    check!(bytes, smith_charter, RunResult);
    check!(bytes, smith_transcript, Turn);
    check!(bytes, smith_channel, Start);
    check!(bytes, smith_channel, Message);
    check!(bytes, smith_channel, MessageRefused);
    check!(bytes, smith_channel, HostAnswer);
    check!(bytes, smith_channel, Acknowledge);
    check!(bytes, smith_channel, GrantRefresh);
    check!(bytes, smith_channel, Cancel);
    check!(bytes, smith_channel, Admitted);
    check!(bytes, smith_channel, Call);
    check!(bytes, smith_channel, Withdraw);
    check!(bytes, smith_channel, Turn);
    check!(bytes, smith_channel, Part);
    check!(bytes, smith_channel, PartKept);
    check!(bytes, smith_channel, KeptPart);
    check!(bytes, smith_channel, Drain);
    check!(bytes, smith_channel, Waiting);
    check!(bytes, smith_channel, Long);
    check!(bytes, smith_channel, LongDone);
    check!(bytes, smith_channel, Unauthorized);
    check!(bytes, smith_channel, Limited);
    check!(bytes, smith_channel, AccountRefused);
    check!(bytes, smith_channel, Fact);
    check!(bytes, smith_channel, Live);
    check!(bytes, smith_channel, Answer);
}

#[test]
fn arbitrary_and_mutated_wires_never_panic_and_round_trip_when_valid() {
    let mut rng = Rng::new(0x51_17_0c_0d_ec_01);
    let mut buffer = [0_u8; 128];
    for _round in 0_u32..10_000 {
        let length = usize::try_from(rng.below(129)).expect("bounded length");
        for byte in buffer.get_mut(..length).expect("within buffer") {
            *byte = u8::try_from(rng.next_u64() & 0xff).expect("low byte");
        }
        check_all(buffer.get(..length).expect("within buffer"));
    }

    for (family, version) in [("charter", 5), ("transcript", 8), ("channel", smith_channel::wire::VERSION)] {
        for value in crate::support::fixed_values::all(family, version)
            .into_iter()
            .filter(|value| value.name.starts_with("record_") && value.name.ends_with("_full.bin"))
        {
            let fixed_value = value.bytes;
            check_all(&fixed_value);
            for _round in 0_u32..100 {
                let mut mutated = fixed_value.clone();
                if !mutated.is_empty() {
                    let index = usize::try_from(rng.below(skein_lib::len_u64(mutated.len()))).expect("index fits");
                    *mutated.get_mut(index).expect("chosen byte") =
                        u8::try_from(rng.next_u64() & 0xff).expect("low byte");
                }
                check_all(&mutated);
            }
        }
    }
}

#[test]
fn resume_copy_preserves_every_ordinary_field_under_varied_replay_and_bounds() {
    use crate::support::replay::{ORDINARY, POPULATED, envelope};
    use skein_lib::List;
    use skein_llm::Provider;
    use smith_protocol_replay::without_reasoning_summaries;
    use smith_transcript::{Block, CEILINGS, Call, Message, Opaque, Role, Text, Turn, v8::Limits};

    let mut rng = Rng::new(0x9a_0c_28_05_17_38);
    let fixture = crate::support::fixed_values::fixed_value("transcript", 8, "record_turn_full.bin");
    let turn = Turn::decode(&CEILINGS, &mut Reader::new(&fixture)).expect("generated fixture");
    let array = |reasoning: &[u8]| {
        format!(r#"[{{"type":"future","summary":["keep"]}},{}]"#, std::str::from_utf8(reasoning).expect("JSON"))
    };
    let ordinary_object = envelope(Provider::OpenAi, ORDINARY);
    let ordinary_array = envelope(Provider::OpenAi, array(ORDINARY).as_bytes());
    let mut shrink = 0;
    let mut keep = 0;
    for _ in 0..768 {
        let turn = Turn { spent: rng.next_u64(), ..turn.clone() };
        let (stored, expected) = match rng.below(8) {
            0 => (envelope(Provider::OpenAi, POPULATED), Some(ordinary_object.clone())),
            1 => (envelope(Provider::OpenAi, array(POPULATED).as_bytes()), Some(ordinary_array.clone())),
            2 => (ordinary_object.clone(), None),
            3 => (envelope(Provider::Anthropic, POPULATED), None),
            4 => (envelope(Provider::OpenAi, br#"[{"type":"reasoning","summary":["synthetic"]},null]"#), None),
            5 => (envelope(Provider::OpenAi, br#"{"type":"reasoning","summary":[],"summary":["duplicate"]}"#), None),
            6 => {
                let mut malformed = envelope(Provider::OpenAi, POPULATED).into_vec();
                let position = usize::try_from(rng.below(7)).expect("replay header index");
                malformed[position] ^= 0x80;
                (malformed.into_boxed_slice(), None)
            }
            _ => (Box::<[u8]>::default(), None),
        };
        let order = usize::try_from(rng.below(3)).expect("rotation within content");
        let with_replay = |bytes| {
            let mut blocks = [
                Block::Opaque(Opaque { dialect: turn.dialect, bytes }),
                Block::Text(Text { text: b"ordinary words".as_slice().into(), replay: None }),
                Block::Call(Call {
                    id: b"sample-call".as_slice().into(),
                    name: b"check".as_slice().into(),
                    input: b"{}".as_slice().into(),
                    replay: None,
                }),
            ];
            blocks.rotate_left(order);
            let mut messages = List::with_capacity(CEILINGS.turn_messages);
            messages
                .push(Message { role: Role::Assistant, blocks: List::from_boxed(Box::new(blocks)) })
                .expect("assistant blocks");
            for message in &turn.messages {
                messages.push(message.clone()).expect("generated turn has room for one more message");
            }
            Turn { messages, ..turn.clone() }
        };
        let opaque_limit = match rng.below(4) {
            0 => 0,
            1 => u32::try_from(ordinary_object.len()).expect("object fits exactly"),
            2 => u32::try_from(ordinary_array.len()).expect("array fits exactly"),
            _ => CEILINGS.opaque_bytes,
        };
        let limits = Limits { opaque_bytes: opaque_limit, ..CEILINGS };
        let mut bytes = with_replay(stored).encode(&CEILINGS).expect("current turn");
        let replacement = match rng.below(5) {
            0 => {
                bytes[1] = 7;
                None
            }
            1 => {
                let end = bytes.len() - 1;
                bytes = bytes[..end].into();
                None
            }
            _ => expected.map(with_replay),
        };
        let result = without_reasoning_summaries(&bytes, &limits);
        if let Some((turn, encoded)) = replacement.and_then(|turn| turn.encode(&limits).ok().map(|bytes| (turn, bytes)))
        {
            let copy = result.expect("admitted ordinary copy");
            assert!(copy.len() < bytes.len());
            assert_eq!(Turn::decode(&limits, &mut Reader::new(&copy)), Ok(turn));
            assert_eq!(copy, encoded);
            shrink += 1;
        } else {
            assert_eq!(result, None, "no admissible saving");
            keep += 1;
        }
    }
    assert!(shrink > 0 && keep > shrink);
}
