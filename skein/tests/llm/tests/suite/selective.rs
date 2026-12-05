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
