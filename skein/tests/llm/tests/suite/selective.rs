use skein_llm::{Block, Failure, client};
use skein_llm_world::{TERMINAL, World, call, events, limits, response};

fn tiny() -> client::Limits {
    let mut bounds = limits();
    bounds.tokens = 64;
    bounds.retained = 512;
    bounds.strings = 64;
    bounds.input = 3;
    bounds.reasoning = 128;
    bounds.skip = 2_000_000;
    bounds
}

#[test]
fn a_synthetic_echo_heavy_completion_decodes_under_tiny_retained_limits() {
    use skein_llm::openai;
    const ECHO_BYTES: usize = 8192; // Each echo exceeds tiny()'s retained text and strings.
    let mut encoding = limits().native();
    encoding.request = 65_536;
    encoding.retained = 65_536;
    encoding.strings = 16_384;
    let request = openai::Request {
        model: b"synthetic".as_slice().into(),
        instructions: vec![b'i'; ECHO_BYTES].into(),
        tools: Box::new([openai::Tool {
            name: b"read".as_slice().into(),
            description: vec![b't'; ECHO_BYTES].into(),
            schema: skein_llm::Json::from_bytes(b"{}", &encoding.document()).unwrap(),
        }]),
        input: Box::new([openai::Input::Message {
            role: openai::Role::User,
            text: b"hello".as_slice().into(),
            id: None,
            phase: None,
            refusal: false,
        }]),
        effort: None,
        reasoning_summary: true,
        prompt_cache_key: None,
        service_tier: None,
        choice: skein_llm::ToolChoice::Auto,
    };
    // Synthetic: replaces the recorded completion's instructions/tools/attribution echoes.
    let usage = openai::Usage {
        input: Some(5256),
        output: Some(36),
        cache_read: Some(0),
        cache_write: Some(0),
        reasoning: Some(0),
    };
    let golden = openai::encode_peer_event(
        &openai::Event::Completed { stop: openai::Stop::EndTurn, usage, served: None },
        Some(&request),
        openai::Echo { instructions: true, tools: true, attribution_bytes: u32::try_from(ECHO_BYTES).unwrap() },
        &encoding,
    )
    .unwrap();
    let golden = std::str::from_utf8(&golden).unwrap();
    let mut world =
        World::new(call(1), tiny(), response(200, "Content-Type: text/event-stream\r\n", &events(&[golden]), true), 4);
    world.fragmentation(1, 3);
    world.request(client::Request::Start);
    world.run();
    world.assert_once();
    assert!(world.seen.iter().any(|event| matches!(event, client::Event::Completed { completion, .. }
        if completion.usage.input == Some(5256) && completion.usage.output == Some(36))));
}

#[test]
fn an_oversized_native_call_is_scanned_and_completes_without_its_arguments() {
    let arguments = "x".repeat(1 << 18);
    let done = format!(
        r#"{{"type":"response.output_item.done","output_index":0,"item":{{"arguments":"{arguments}","id":"i","call_id":"c","name":"read","type":"function_call"}}}}"#
    );
    let added = r#"{"type":"response.output_item.added","output_index":0,"item":{"id":"i","call_id":"c","name":"read","type":"function_call","arguments":""}}"#;
    let wire = response(200, "Content-Type: text/event-stream\r\n", &events(&[added, &done, TERMINAL]), true);
    let mut world = World::new(call(2), tiny(), wire, 7);
    world.fragmentation(251, 3);
    world.request(client::Request::Start);
    world.run();
    world.assert_once();
    assert!(
        world.seen.iter().any(|event| matches!(event, client::Event::Completed { completion, .. }
        if matches!(completion.content.as_ref(), [Block::Oversize { bytes: 262_144, .. }]))),
        "{:?}",
        world.seen
    );
}

#[test]
fn reasoning_one_byte_over_is_dropped_only_by_the_explicit_policy() {
    let content = "x".repeat(129);
    let added = r#"{"type":"response.output_item.added","output_index":0,"item":{"id":"r","type":"reasoning"}}"#;
    let done = format!(
        r#"{{"type":"response.output_item.done","output_index":0,"item":{{"encrypted_content":"{content}","summary":[],"id":"r","type":"reasoning"}}}}"#
    );
    for enabled in [false, true] {
        let mut bounds = tiny();
        bounds.drop_reasoning = enabled;
        let wire = response(200, "Content-Type: text/event-stream\r\n", &events(&[added, &done, TERMINAL]), false);
        let mut world = World::new(call(3), bounds, wire, 9);
        world.request(client::Request::Start);
        world.run();
        world.assert_once();
        if enabled {
            assert!(
                world.seen.iter().any(|event| matches!(event, client::Event::Completed { completion, .. }
                if matches!(completion.content.as_ref(), [Block::Dropped { bytes: 129 }]))),
                "{:?}",
                world.seen
            );
        } else {
            assert!(
                world.seen.iter().any(|event| matches!(
                    event,
                    client::Event::Failed {
                        failure: Failure::Limit { which: skein_llm::Cap::Reasoning, bound: 128 },
                        ..
                    }
                )),
                "{:?}",
                world.seen
            );
        }
    }
}

#[test]
fn malformed_ignored_extensions_still_fail_the_event() {
    for extension in [r"[1,]", r#""bad\x""#, r#"{"a" 1}"#] {
        let document =
            format!(r#"{{"type":"response.completed","response":{{"status":"completed","output":{extension}}}}}"#);
        let mut world = World::new(
            call(4),
            tiny(),
            response(200, "Content-Type: text/event-stream\r\n", &events(&[&document]), false),
            10,
        );
        world.request(client::Request::Start);
        world.run();
        world.assert_once();
        assert!(
            world.seen.iter().any(|event| matches!(event, client::Event::Failed { failure: Failure::Protocol, .. }))
        );
    }
}

#[test]
fn a_long_messages_argument_delta_counts_the_whole_scanned_fragment() {
    let arguments = "x".repeat(65_536);
    let delta = format!(
        r#"{{"type":"content_block_delta","index":0,"delta":{{"partial_json":"{arguments}","type":"input_json_delta"}}}}"#
    );
    let documents = [
        r#"{"type":"message_start","message":{"type":"message","role":"assistant","content":[],"usage":{"input_tokens":1}}}"#,
        r#"{"type":"content_block_start","index":0,"content_block":{"input":{},"id":"c","name":"read","type":"tool_use"}}"#,
        &delta,
        r#"{"type":"content_block_stop","index":0}"#,
        r#"{"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":1}}"#,
        r#"{"type":"message_stop"}"#,
    ];
    let mut input = call(5);
    input.endpoint = skein_llm::Endpoint::anthropic();
    input.credential = Some(skein_llm::Credential::key(b"test-oauth".as_slice().into()));
    input.prompt.affinity = None;
    let wire = response(200, "Content-Type: text/event-stream\r\n", &events(&documents), true);
    let mut world = World::new(input, tiny(), wire, 11);
    world.fragmentation(251, 3);
    world.request(client::Request::Start);
    world.run();
    world.assert_once();
    assert!(
        world.seen.iter().any(|event| matches!(event, client::Event::Completed { completion, .. }
        if matches!(completion.content.as_ref(), [Block::Oversize { bytes: 65_536, .. }]))),
        "{:?}",
        world.seen
    );
}

#[test]
fn responses_served_tier_is_optional_on_both_terminal_kinds() {
    use skein_llm::Stop;
    const LONG: &str = "abcdefghijklmnopqrstuvwxyzabcdefghijklmn";
    assert_eq!(LONG.len(), 40);
    for (tier, stop, served) in [
        (Some("ultrafast"), Stop::EndTurn, Some(b"ultrafast".as_slice())),
        (Some("priority"), Stop::MaxTokens, Some(b"priority".as_slice())),
        (None, Stop::EndTurn, None),
        (Some(LONG), Stop::EndTurn, None),
        (Some("Fast"), Stop::EndTurn, None),
    ] {
        let terminal = match stop {
            Stop::MaxTokens => {
                r#"{"type":"response.incomplete","response":{"status":"incomplete","incomplete_details":{"reason":"max_output_tokens"},"usage":{"output_tokens":9}}}"#
            }
            _ => r#"{"type":"response.completed","response":{"status":"completed","usage":{"output_tokens":9}}}"#,
        };
        let terminal = match tier {
            Some(tier) => terminal.replace(r#""response":{"#, &format!(r#""response":{{"service_tier":"{tier}","#)),
            None => terminal.to_owned(),
        };
        let mut input = call(1);
        input.prompt.speed = Some(b"fast".as_slice().into());
        let wire = response(200, "Content-Type: text/event-stream\r\n", &events(&[&terminal]), true);
        let mut world = World::new(input, tiny(), wire, 4);
        world.fragmentation(7, 1);
        world.request(client::Request::Start);
        world.run();
        world.assert_once();
        assert!(world.seen.iter().any(|event| matches!(event, client::Event::Completed { completion, .. }
            if completion.stop == stop && completion.usage.output == Some(9) && completion.served.as_deref() == served)),
            "{tier:?}/{stop:?}: {:?}", world.seen);
    }
}

#[test]
fn only_completed_typed_entries_supply_display_text() {
    use super::summaries as s;
    use skein_llm::Delta;
    const DELTA_BYTES: usize = 8192; // The tiny reasoning share is sixteen 128-byte items (2048 bytes).
    const TYPED: &str = r#"{"text":"one","type":"summary_text"},null,{"type":"future","text":"no"},{"type":"summary_text","text":[]},{"type":"summary_text","text":"bad","text":"duplicate"},{"type":"summary_text","text":"é"}"#;
    let delta = "d".repeat(DELTA_BYTES);
    for (entries, visible) in [("", ""), (TYPED, "one\né")] {
        let documents = [
            r#"{"item":{"summary":[{"type":"summary_text","text":"not completed"}],"id":"r","type":"reasoning"},"type":"response.output_item.added","output_index":0}"#.to_owned(),
            format!(r#"{{"delta":"{delta}","summary_index":0,"output_index":0,"type":"response.reasoning_summary_text.delta"}}"#),
            format!(r#"{{"type":"response.reasoning_summary_part.done","item":{{"content":"{delta}"}},"delta":"{delta}"}}"#),
            s::reasoning(0, "r", "cipher", entries),
        ];
        let world = s::run(&documents, tiny(), 21, 17);
        let [block] = s::completed(&world).content.as_ref() else { panic!("one reasoning block") };
        assert_eq!(s::display(block).as_ref(), visible.as_bytes());
        assert!(
            !world
                .seen
                .iter()
                .any(|event| matches!(event, client::Event::Delta { delta: Delta::Reasoning { .. }, .. }))
        );
        assert!(
            world
                .seen
                .iter()
                .any(|event| matches!(event, client::Event::Block { block: Block::Reasoning { replay }, .. }
            if replay.reasoning_summary(skein_llm::REASONING_SUMMARY_BYTES).is_empty()))
        );
    }
}

#[test]
fn summary_room_is_independent_of_mandatory_event_admission() {
    use super::summaries as s;
    const EVENT_TOKENS: u32 = 18; // Root has seven records; the empty-list item has eleven.
    const EVENT_TEXT: u32 = 92; // Key and scalar bytes for this completed reasoning fixture.
    const TEXT_BYTES: usize = 128;
    let base = tiny();
    let empty = s::reasoning(0, "r", "cipher", "");
    let clipped = "x".repeat(usize::try_from(base.strings).unwrap());
    for (bounds, text, expected) in [
        (client::Limits { tokens: EVENT_TOKENS, ..base }, "short".to_owned(), b"".as_slice()),
        (client::Limits { retained: EVENT_TEXT, ..base }, "short".to_owned(), b""),
        (client::Limits { reasoning: 512, ..base }, "x".repeat(TEXT_BYTES), clipped.as_bytes()),
        (client::Limits { reasoning: 96, ..base }, "this does not fit the item encoding".to_owned(), b""),
        (base, "short".to_owned(), b"short"),
    ] {
        let opened = s::opened(0, "reasoning", "r");
        let quiet = s::run(&[opened.clone(), empty.clone()], bounds, 9, 3);
        let loud = s::run(&[opened, s::reasoning(0, "r", "cipher", &s::entry(&text))], bounds, 9, 3);
        let [block] = s::completed(&loud).content.as_ref() else { panic!("one reasoning block") };
        assert_eq!(s::display(block).as_ref(), expected, "{bounds:?}");
        let mut normalized = s::completed(&loud).clone();
        let [Block::Reasoning { replay }] = normalized.content.as_mut() else { panic!("one reasoning block") };
        *replay = replay.clone().without_reasoning_summary(&bounds.native().document()).unwrap();
        assert_eq!(&normalized, s::completed(&quiet));
    }
}

#[test]
fn clipped_credential_echo_leaves_the_tight_mandatory_trace_intact() {
    use super::summaries as s;
    use skein_llm::Credential;
    // The collector can hold 170 decoded bytes. The event then leaves only
    // 58 bytes (170 - 92 base - 20 entry). Both cuts cross the second entry.
    const RETAINED: u32 = 170;
    const TOKENS: u32 = 26; // Fits the message and the augmented reasoning item.
    const TOOL_PAYLOAD: &str = r#"{"p":1}"#;
    const SAFE_PAD: usize = 34; // Leaves 21 bytes of the echo visible at the event cut.
    const ECHO_PAD: usize = 116; // Alone fits, but following the first entry crosses the collector's cut.
    let mut bounds = tiny();
    bounds.tokens = TOKENS;
    bounds.retained = RETAINED;
    bounds.input = u32::try_from(TOOL_PAYLOAD.len()).unwrap();
    bounds.reasoning = 320; // Raises the collector's string cap without limiting optional replay encoding.
    bounds.output_items = 3; // Reasoning, words and call, with no spare block slot.
    let first = format!("{}é", "x".repeat(SAFE_PAD));
    let value = format!("synthetic-private-prefix-{}", "y".repeat(ECHO_PAD));
    let entries = [s::entry(&first), s::entry(&value)].join(",");
    let response_with = |entries| {
        let mut documents = vec![s::opened(0, "reasoning", "r"), s::reasoning(0, "r", "cipher", entries)];
        documents.extend(s::words(1));
        documents.extend(s::tool(2));
        let mut frames: Vec<_> = documents.iter().map(String::as_str).collect();
        frames.push(TERMINAL);
        response(200, "Content-Type: text/event-stream\r\n", &events(&frames), true)
    };
    let run = |entries, credential: &str| {
        let mut input = call(1);
        input.credential = Some(Credential::bearer(credential.as_bytes().into()));
        s::run_input(input, bounds, response_with(entries), 22, 1)
    };
    let quiet = run("", &value);
    let echoed = run(&entries, &value);
    assert_eq!(echoed.seen, quiet.seen);
    let completion = s::completed(&echoed);
    assert_eq!(completion.usage.input, Some(8)); // Input excludes the four cached tokens.
    assert_eq!(completion.usage.output, Some(3));
    assert_eq!(completion.usage.cache_read, Some(4));
    let [
        Block::Reasoning { replay },
        Block::Text { text, replay: Some(message) },
        Block::ToolCall { id, name, arguments, replay: Some(tool) },
    ] = completion.content.as_ref()
    else {
        panic!("reasoning, ordinary words, and the tool call in order")
    };
    assert_eq!(
        (text.as_ref(), id.as_ref(), name.as_ref(), arguments.as_ref()),
        (b"hello".as_slice(), b"call|id".as_slice(), b"read".as_slice(), TOOL_PAYLOAD.as_bytes())
    );
    let document = bounds.native().document();
    assert_eq!(message.value.to_bytes(&document).unwrap().as_ref(), br#"{"id":"m","phase":"final_answer"}"#);
    assert_eq!(tool.value.to_bytes(&document).unwrap().as_ref(), br#"{"item_id":"item|id"}"#);
    let envelope = replay.to_bytes(&document).unwrap();
    let replay = skein_llm::Replay::from_bytes(&envelope, &document).unwrap();
    assert!(replay.reasoning_summary(skein_llm::REASONING_SUMMARY_BYTES).is_empty());
    assert_eq!(
        replay.value.to_bytes(&document).unwrap().as_ref(),
        br#"{"summary":[],"encrypted_content":"cipher","id":"r","type":"reasoning"}"#
    );

    let other_call = run(&entries, "another-synthetic-value");
    assert_eq!(
        s::display(&s::completed(&other_call).content[0]).as_ref(),
        format!("{first}\nsynthetic-private-pre").as_bytes()
    );
}

#[test]
fn a_shared_utf8_prefix_respects_item_and_run_order() {
    use super::summaries as s;
    use skein_llm::{REASONING_SUMMARY_BYTES, Stop};
    const FIRST: usize = 7000;
    const SECOND: usize = 8000;
    let ceiling = usize::try_from(REASONING_SUMMARY_BYTES).unwrap();
    // Leave room for the second object's one-byte separator, the next run's
    // separator, and only the first whole character of the next string.
    let third = format!("{}é猫not displayed", "z".repeat(ceiling - FIRST - SECOND - 5));
    let mut documents = vec![
        s::opened(0, "reasoning", "r0"),
        s::reasoning(0, "r0", "opaque-a", &s::entry(&"a".repeat(FIRST))),
        s::opened(1, "reasoning", "r1"),
        s::reasoning(1, "r1", "opaque-b", &s::entry(&"b".repeat(SECOND))),
    ];
    documents.extend(s::words(2));
    documents.extend([
        s::opened(3, "reasoning", "r3"),
        s::reasoning(3, "r3", "opaque-c", &s::entry(&third)),
        s::opened(4, "reasoning", "r4"),
        s::reasoning(4, "r4", "opaque-d", &s::entry("also not displayed")),
    ]);
    documents.extend(s::words(5));
    documents.extend(s::tool(6));
    let mut bounds = limits();
    bounds.reasoning = 20_000;
    bounds.strings = 20_000;
    bounds.retained = 22_000;
    bounds.output_items = 7;
    let world = s::run(&documents, bounds, 38, 37);
    let completion = s::completed(&world);
    assert_eq!(completion.stop, Stop::ToolUse);
    let [
        first,
        Block::Text { text: between, .. },
        second,
        Block::Text { text, replay: Some(message) },
        Block::ToolCall { id, name, arguments, replay: Some(tool) },
    ] = completion.content.as_ref()
    else {
        panic!("expected two reasoning runs, two messages and the tool call: {:?}", completion.content);
    };
    assert_eq!(s::display(first).as_ref(), format!("{}\n{}", "a".repeat(FIRST), "b".repeat(SECOND)).as_bytes());
    let other = s::display(second);
    assert_eq!(other.as_ref(), format!("{}é", "z".repeat(ceiling - FIRST - SECOND - 5)).as_bytes());
    assert_eq!(s::display(first).len() + 1 + other.len(), ceiling - 1);
    for (block, clear) in [
        (first, br#"[{"summary":[],"encrypted_content":"opaque-a","id":"r0","type":"reasoning"},{"summary":[],"encrypted_content":"opaque-b","id":"r1","type":"reasoning"}]"#.as_slice()),
        (second, br#"[{"summary":[],"encrypted_content":"opaque-c","id":"r3","type":"reasoning"},{"summary":[],"encrypted_content":"opaque-d","id":"r4","type":"reasoning"}]"#),
    ] {
        let Block::Reasoning { replay } = block else { unreachable!() };
        let document = bounds.native().document();
        let envelope = replay.to_bytes(&document).unwrap();
        let reread = skein_llm::Replay::from_bytes(&envelope, &document).unwrap();
        assert_eq!(reread.reasoning_summary(REASONING_SUMMARY_BYTES), s::display(block));
        assert_eq!(reread.without_reasoning_summary(&document).unwrap().value.to_bytes(&document).unwrap().as_ref(), clear);
    }
    let document = bounds.native().document();
    assert_eq!(between.as_ref(), b"hello");
    assert_eq!(text.as_ref(), b"hello");
    assert_eq!(message.value.to_bytes(&document).unwrap().as_ref(), br#"{"id":"m","phase":"final_answer"}"#);
    assert_eq!(id.as_ref(), b"call|id");
    assert_eq!(name.as_ref(), b"read");
    assert_eq!(arguments.as_ref(), br#"{"p":1}"#);
    assert_eq!(tool.value.to_bytes(&document).unwrap().as_ref(), br#"{"item_id":"item|id"}"#);
}
