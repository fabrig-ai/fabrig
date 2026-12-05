use super::*;

fn replay(provider: u8, json: &[u8]) -> SBlock {
    let mut bytes = skein_lib::Writer::new(json.len().checked_add(7).unwrap());
    bytes.put(&[0, 1, provider]).unwrap();
    bytes.put(&u32::try_from(json.len()).unwrap().to_be_bytes()).unwrap();
    bytes.put(json).unwrap();
    SBlock::Opaque(smith::Opaque { dialect: u32::from(provider), bytes: bytes.finish() })
}

fn first() -> SBlock {
    replay(3, br#"{"type":"reasoning","id":"rs_one","encrypted_content":"cipher","summary":[{"type":"summary_text","text":"First."},{"type":"summary_text","text":""}]}"#)
}

fn second() -> SBlock {
    replay(3, r#"{"type":"reasoning","id":"rs_two","summary":[{"type":"summary_text","text":"Élan."},{"type":"summary_text","text":"Last."}]}"#.as_bytes())
}

#[test]
fn one_thinking_block_joins_responses_replay_before_assistant_content() {
    let body = encode(&source(&[
        message(smith::Role::User, &[SBlock::Text(text(b"Question"))]),
        message(smith::Role::Assistant, &[first()]),
        message(smith::Role::Assistant, &[second()]),
    ]));
    let limits = limits();
    let ordinary = conversation(&limits, &body).unwrap();
    let mut display = conversation_with_thinking(&limits, &body).unwrap();
    let blocks = &mut display.messages.get_mut(1).unwrap().blocks;
    let [Block::Thinking(summary), Block::Opaque { .. }] = blocks.as_slice() else { panic!("one assistant heading") };
    assert_eq!(summary.bytes(), "First.\nÉlan.\nLast.".as_bytes());
    *blocks = List::from_boxed(Box::from(&blocks.as_slice()[1..]));
    assert_eq!(display, ordinary);
    assert_eq!(decode(&limits, &body).unwrap(), ordinary);
    let brief = brief_text(&limits, &body).unwrap();
    assert!(skein_lib::bytes::find(&brief, b"First.").is_none());

    // Eight question bytes and two dialect bytes are already spent. The
    // nine spare bytes admit the first complete character of the next entry.
    let mut tight = limits;
    tight.turn.text = 19;
    let clipped = conversation_with_thinking(&tight, &body).unwrap();
    let Some(Block::Thinking(summary)) = clipped.messages.get(1).unwrap().blocks.get(0) else {
        panic!("a bounded summary")
    };
    assert_eq!(summary.bytes(), "First.\nÉ".as_bytes());
    assert!(!clipped.cut);
}

#[test]
fn an_admitted_rich_turn_has_the_same_ordinary_weight_and_text() {
    let body = |opaque| {
        encode(&source(&[
            message(smith::Role::Assistant, &[opaque, call(b"call"), SBlock::Text(text(b"Words"))]),
            message(
                smith::Role::User,
                &[result(
                    b"call",
                    smith::Returned::Said(smith::Said {
                        text: Box::from(b"Outcome\nKept result".as_slice()),
                        error: true,
                    }),
                )],
            ),
        ]))
    };
    let rich = body(first());
    let cleared = replay(3, br#"{"type":"reasoning","id":"rs_one","encrypted_content":"cipher","summary":[]}"#);
    let SBlock::Opaque(opaque) = &cleared else { panic!("ordinary replay") };
    let exact = u32::try_from(opaque.bytes.len()).unwrap();
    let ordinary = body(cleared);
    let mut limits = limits();
    limits.bytes = u32::try_from(rich.len()).unwrap();
    assert_eq!(decode(&limits, &rich), decode(&limits, &ordinary));
    assert_eq!(brief_text(&limits, &rich), brief_text(&limits, &ordinary));
    limits.turn.text = 16;
    limits.turn.blocks = 3;
    let expected = conversation(&limits, &ordinary).unwrap();
    assert!(expected.cut);
    let paired = call_at(&expected, 0, 1);
    assert_eq!(paired.number, 2);
    assert!(paired.failed);
    assert_eq!(conversation(&limits, &rich).unwrap(), expected);
    assert_eq!(conversation_with_thinking(&limits, &rich).unwrap(), expected);

    limits.smith.opaque_bytes = exact;
    assert_eq!(conversation_with_thinking(&limits, &rich).unwrap(), expected);
    limits.smith.opaque_bytes = exact - 1;
    assert_eq!(conversation(&limits, &rich), Err(Undecodable::TooLarge));
    limits.smith.opaque_bytes = exact;
    limits.bytes -= 1;
    assert_eq!(conversation(&limits, &rich), Err(Undecodable::TooLarge), "physical cap stands");
    assert_eq!(conversation(&limits, &ordinary).unwrap(), expected);
}

#[test]
fn unrecognized_replay_and_full_ordinary_budgets_leave_the_projection_unchanged() {
    let foreign = replay(2, br#"{"type":"thinking","thinking":"not a Responses summary"}"#);
    let malformed = SBlock::Opaque(smith::Opaque { dialect: DIALECT, bytes: Box::from(b"not replay".as_slice()) });
    let body = encode(&source(&[message(smith::Role::Assistant, &[malformed, foreign, SBlock::Text(text(b"Words"))])]));
    let mut limits = limits();
    assert_eq!(conversation_with_thinking(&limits, &body), conversation(&limits, &body));

    let body = encode(&source(&[
        message(smith::Role::Assistant, &[first(), call(b"call"), SBlock::Text(text(b"Words")), second()]),
        message(smith::Role::User, &[result(b"call", said(b"Outcome\nKept result"))]),
    ]));
    // Four ordinary assistant blocks fill the block budget in the first case;
    // in the second case the text budget is spent entirely on ordinary fields.
    for (blocks, text) in [(4, 1000), (5, 16)] {
        limits.turn.blocks = blocks;
        limits.turn.text = text;
        let ordinary = conversation(&limits, &body).unwrap();
        assert_eq!(ordinary.cut, text == 16);
        assert_eq!(call_at(&ordinary, 0, 1).number, 2);
        assert!(call_at(&ordinary, 0, 1).outcome.is_some());
        assert_eq!(conversation_with_thinking(&limits, &body).unwrap(), ordinary);
    }
}
