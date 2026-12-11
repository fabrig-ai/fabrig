//! The whole encoded turn is the unit of a resume copy.

use super::*;
use skein_lib::List;
use skein_llm::Json;
use smith_transcript::{
    Affinity, Backend, Call, Message, Opaque, Opening, Returned, Role, Said, Text, ToolResult, TurnKind, Usage,
};

const DOCUMENT: DocumentLimits = DocumentLimits { bytes: 512, strings: 256, tokens: 128, depth: 8 };
const POPULATED: &[u8] = br#"[{"type":"reasoning","id":"r1","summary":[{"type":"summary_text","text":"synthetic first"}],"encrypted_content":"one"},{"type":"future","summary":["keep"]},{"id":"r2","encrypted_content":"two","type":"reasoning","summary":[{"type":"summary_text","text":"synthetic second"}]}]"#;
const ORDINARY: &[u8] = br#"[{"type":"reasoning","id":"r1","summary":[],"encrypted_content":"one"},{"type":"future","summary":["keep"]},{"id":"r2","encrypted_content":"two","type":"reasoning","summary":[]}]"#;

fn replay(provider: Provider, payload: &[u8]) -> Box<[u8]> {
    Replay { provider, value: Json::from_bytes(payload, &DOCUMENT).expect("synthetic document") }
        .to_bytes(&DOCUMENT)
        .expect("bounded envelope")
}

fn turn(opaque: Box<[u8]>) -> Turn {
    let call_id = Box::from(&b"call-7"[..]);
    let words = Block::Text(Text {
        text: Box::from(&b"words before the call"[..]),
        replay: Some(smith_transcript::Replay { dialect: 3, bytes: replay(Provider::OpenAi, b"{}") }),
    });
    let call = Block::Call(Call {
        id: Box::clone(&call_id),
        name: Box::from(&b"check"[..]),
        input: Box::from(&br#"{"target":"sample"}"#[..]),
        replay: None,
    });
    let answer = Block::Result(ToolResult {
        id: call_id,
        returned: Returned::Said(Said { text: Box::from(&b"sample answer"[..]), error: false }),
    });
    Turn {
        context_reference: None,
        kind: TurnKind::Ordinary,
        opening: Some(Opening {
            affinity: Affinity { key: [7; 16], thread: 0 },
            account: Some(12),
            backend: Backend::Direct,
        }),
        endpoint: Box::from(&b"sample"[..]),
        model: Box::from(&b"sample-model"[..]),
        effort: Some(Box::from(&b"low"[..])),
        dialect: 3,
        place: 1,
        usage: Usage { input: Some(10), output: Some(6), cache_read: Some(0), cache_write: None, reasoning: Some(2) },
        spent: 123,
        jobs: 4,
        messages: List::from_boxed(Box::new([
            Message {
                role: Role::Assistant,
                blocks: List::from_boxed(Box::new([words, Block::Opaque(Opaque { dialect: 3, bytes: opaque }), call])),
            },
            Message { role: Role::User, blocks: List::from_boxed(Box::new([answer])) },
        ])),
        system: Some(Box::from(&b"sample instructions"[..])),
    }
}

#[test]
fn a_resume_copy_changes_only_responses_summary_lists() {
    let original = turn(replay(Provider::OpenAi, POPULATED));
    let archived = original.encode(&CEILINGS).expect("encoded archived turn");
    let cleared = replay(Provider::OpenAi, ORDINARY);
    let limits = Limits { opaque_bytes: u32::try_from(cleared.len()).expect("bounded fixture"), ..CEILINGS };
    assert!(Turn::decode(&limits, &mut Reader::new(&archived)).is_err(), "raw display exceeds the ordinary bound");
    let copy = without_reasoning_summaries(&archived, &limits).expect("ordinary copy fits exactly");
    assert!(copy.len() < archived.len());
    assert_eq!(copy.get(..2), archived.get(..2), "same layout");
    assert_eq!(Turn::decode(&limits, &mut Reader::new(&copy)).expect("narrower turn"), turn(cleared));
    assert_eq!(Turn::decode(&CEILINGS, &mut Reader::new(&archived)), Ok(original));
    assert_eq!(without_reasoning_summaries(&copy, &limits), None, "no second saving");
    assert_eq!(
        without_reasoning_summaries(&archived, &Limits { opaque_bytes: limits.opaque_bytes - 1, ..limits }),
        None
    );
}

#[test]
fn unusable_or_unchanged_sources_do_not_claim_a_saving() {
    let payload = br#"{ "type": "reasoning", "summary": [] }"#;
    let mut noncanonical = skein_lib::Writer::new(payload.len() + 7);
    noncanonical.put(&[0, 1, 3]).expect("Responses envelope version and provider");
    noncanonical.put(&u32::try_from(payload.len()).expect("padded fixture").to_be_bytes()).expect("length");
    noncanonical.put(payload).expect("noncanonical replay");
    for input in [
        Box::<[u8]>::default(),
        Box::from(&b"broken replay"[..]),
        replay(Provider::OpenAi, b"[]"),
        noncanonical.finish(),
        replay(Provider::Anthropic, POPULATED),
        replay(Provider::OpenAi, br#"[{"type":"reasoning","summary":["synthetic"]},null]"#),
    ] {
        let source = turn(input);
        let bytes = source.encode(&CEILINGS).expect("ordinary record accepts opaque bytes");
        assert_eq!(without_reasoning_summaries(&bytes, &CEILINGS), None);
        assert_eq!(Turn::decode(&CEILINGS, &mut Reader::new(&bytes)), Ok(source));
    }
    let mut bytes = turn(replay(Provider::OpenAi, POPULATED)).encode(&CEILINGS).expect("current turn");
    assert_eq!(without_reasoning_summaries(&bytes[..bytes.len() - 1], &CEILINGS), None, "truncated record");
    bytes[1] = 7;
    assert_eq!(without_reasoning_summaries(&bytes, &CEILINGS), None, "old layout");
    assert_eq!(without_reasoning_summaries(&[], &CEILINGS), None, "no turn");
}
