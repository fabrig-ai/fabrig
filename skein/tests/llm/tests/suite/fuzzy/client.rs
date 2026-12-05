//! Seeded fragmentation, delayed grants, premature lower close and stalls
//! (skein/docs/design/testing/sweeps.md, 4.2 to 4.5).

use skein_llm::{Failure, client};
use skein_llm_world::{World, call, limits, text_response};
use skein_world::{sweep::cases, this_test};
use std::convert::Infallible;

#[test]
fn fragmentation_and_delayed_room_keep_the_same_completion() {
    let test = this_test!("fragmentation_and_delayed_room_keep_the_same_completion");
    cases(test, 1..=128, |seed| {
        let mut world = World::new(call(seed), limits(), text_response(seed % 2 == 0), seed);
        world.fragmentation(u32::try_from(seed % 73 + 1).unwrap(), u32::try_from(seed % 7).unwrap());
        world.request(client::Request::Start);
        world.run();
        world.assert_once();
        assert!(
            world.seen.iter().any(|e| matches!(e, client::Event::Completed { .. })),
            "seed {seed}: {:?}",
            world.seen
        );
        Ok::<(), Infallible>(())
    })
    .unwrap_or_else(|case| panic!("{case}"));
}

fn closing_cut(seed: u64, wire_len: usize) -> usize {
    let len = u64::try_from(wire_len).expect("fixture length fits in u64");
    usize::try_from(seed.wrapping_mul(17) % len).expect("cut is less than the wire length")
}

#[test]
fn closing_cut_accepts_full_width_seeds() {
    let wire_len = text_response(false).len();
    // Multiplying -1 by 17 in wrapping arithmetic gives -17.
    let wrapped = u64::MAX - 16;
    assert_eq!(u64::try_from(closing_cut(u64::MAX, wire_len)).unwrap(), wrapped % u64::try_from(wire_len).unwrap());
}

#[test]
fn closing_and_stalling_at_seeded_turns_never_duplicates_outcomes() {
    let test = this_test!("closing_and_stalling_at_seeded_turns_never_duplicates_outcomes");
    cases(test, 1..=128, |seed| {
        let wire = text_response(seed % 2 == 0);
        let cut = closing_cut(seed, wire.len());
        let mut world = World::new(call(seed), limits(), wire[..cut].to_vec(), seed);
        world.fragmentation(u32::try_from(seed % 19 + 1).unwrap(), 2);
        world.request(client::Request::Start);
        for _ in 0..seed % 71 {
            if !world.tick(true) {
                break;
            }
        }
        match seed % 3 {
            0 => world.request(client::Request::Cancel),
            1 => world.abort(Failure::TimedOut { phase: skein_llm::Phase::Whole }),
            2 => world.settle(),
            _ => unreachable!(),
        }
        world.settle();
        world.settle();
        world.request(client::Request::Cancel);
        world.assert_once();
        Ok::<(), Infallible>(())
    })
    .unwrap_or_else(|case| panic!("{case}"));
}

#[test]
fn reset_between_every_routing_turn_preserves_one_terminal() {
    // This includes resets while HTTP/SSE/dialect local work is buffered;
    // the owner is allowed to learn that its lower stream died at any turn.
    for cut in 0..256 {
        let mut world = World::new(call(cut + 1), limits(), text_response(false), 7);
        world.fragmentation(19, 2);
        world.request(client::Request::Start);
        for _ in 0..cut {
            if !world.tick(true) {
                break;
            }
        }
        world.transport_failed();
        world.settle();
        world.settle();
        world.assert_once();
    }
}

#[test]
fn anthropic_seeded_fragmentation_and_grants_preserve_completion() {
    // Handwritten synthetic Messages stream, including split UTF-8 and signed
    // thinking replay, independent of the product request/event encoders.
    let documents = [
        r#"{"type":"message_start","message":{"type":"message","role":"assistant","content":[],"usage":{"input_tokens":7,"output_tokens":1}}}"#,
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"Plan 🌍"}}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"signed-opaque"}}"#,
        r#"{"type":"content_block_stop","index":0}"#,
        r#"{"type":"content_block_start","index":1,"content_block":{"type":"text","text":""}}"#,
        r#"{"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"Hello 🌍"}}"#,
        r#"{"type":"content_block_stop","index":1}"#,
        r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":9}}"#,
        r#"{"type":"message_stop"}"#,
    ];
    let test = this_test!("anthropic_seeded_fragmentation_and_grants_preserve_completion");
    cases(test, 1..=128, |seed| {
        let mut input = call(seed);
        input.endpoint = skein_llm::Endpoint::anthropic();
        input.credential = Some(skein_llm::Credential::key(b"synthetic-oauth-token".to_vec().into()));
        input.prompt.affinity = None;
        input.prompt.max_output_tokens = Some(1024);
        let wire = skein_llm_world::response(
            200,
            "Content-Type: text/event-stream\r\n",
            &skein_llm_world::events(&documents),
            seed % 2 == 0,
        );
        let mut world = World::new(input, limits(), wire, seed);
        world.fragmentation(u32::try_from(seed % 73 + 1).unwrap(), u32::try_from(seed % 7).unwrap());
        world.request(client::Request::Start);
        world.run();
        world.assert_once();
        let answer = world
            .seen
            .iter()
            .find_map(
                |event| {
                    if let client::Event::Completed { completion, .. } = event { Some(completion) } else { None }
                },
            )
            .unwrap();
        assert_eq!(answer.stop, skein_llm::Stop::EndTurn, "seed {seed}");
        assert_eq!(answer.usage.input, Some(7));
        assert_eq!(answer.usage.output, Some(9));
        assert_eq!(answer.content.len(), 2);
        assert!(matches!(&answer.content[0], skein_llm::Block::Reasoning { .. }));
        assert!(
            matches!(&answer.content[1], skein_llm::Block::Text { text, .. } if text.as_ref() == "Hello 🌍".as_bytes())
        );
        assert_eq!(world.machine.waiting(), client::Waiting::Idle);
        Ok::<(), Infallible>(())
    })
    .unwrap_or_else(|case| panic!("{case}"));
}

#[test]
fn randomized_receiving_limits_name_the_cap_and_the_bound_that_was_passed() {
    use skein_llm::Cap;
    let test = this_test!("randomized_receiving_limits_name_the_cap_and_the_bound_that_was_passed");
    cases(test, 1..=96, |seed| {
        let mut bounds = limits();
        let bound = u32::try_from(seed % 7 + 1).unwrap();
        let which = match seed % 6 {
            0 => {
                bounds.tokens = bound;
                Cap::Tokens
            }
            1 => {
                bounds.retained = bound;
                Cap::Retained
            }
            2 => {
                bounds.answer = bound;
                Cap::Answer
            }
            3 | 4 => {
                bounds.skip = bound;
                Cap::Skip
            }
            5 => {
                bounds.output_items = 1;
                Cap::OutputItems
            }
            _ => unreachable!(),
        };
        let expected_bound = if which == Cap::OutputItems { 1 } else { u64::from(bound) };
        let mut input = call(seed);
        input.prompt.messages = Box::new([]);
        let wire = if which == Cap::OutputItems {
            let documents = [
                skein_llm_world::TEXT_ADDED,
                skein_llm_world::TEXT_DONE,
                r#"{"type":"response.output_item.added","output_index":1,"item":{"id":"second","type":"message"}}"#,
                r#"{"type":"response.output_item.done","output_index":1,"item":{"id":"second","type":"message","content":[{"type":"output_text","text":"more"}]}}"#,
                skein_llm_world::TERMINAL,
            ];
            skein_llm_world::response(
                200,
                "Content-Type: text/event-stream\r\n",
                &skein_llm_world::events(&documents),
                false,
            )
        } else {
            text_response(seed % 2 == 0)
        };
        let mut world = World::new(input, bounds, wire, seed);
        world.fragmentation(u32::try_from(seed % 19 + 1).unwrap(), 1);
        world.request(client::Request::Start);
        world.run();
        world.settle();
        world.assert_once();
        let failures: Vec<_> = world
            .seen
            .iter()
            .filter_map(|event| match event {
                client::Event::Failed { failure, evidence, .. } => Some((*failure, *evidence)),
                _ => None,
            })
            .collect();
        assert_eq!(
            failures,
            [(Failure::Limit { which, bound: expected_bound }, client::Evidence::Response { status: 200 })],
            "seed {seed}"
        );
        // The independently written tape exceeds each tiny cap: its answer is
        // Hello plus native identity, its first document has more than seven
        // tokens/bytes, and its SSE framing has more than seven bytes. An item
        // cap of one cannot accept its second output block.
        assert!(expected_bound < 8);
        Ok::<(), Infallible>(())
    })
    .unwrap_or_else(|case| panic!("{case}"));
}

fn responses_replay_item(rng: &mut skein_lib::Rng, id: &str, words: &[&str]) -> (String, String) {
    let entries = words
        .iter()
        .map(|text| {
            if rng.chance(500) {
                format!(r#"{{"text":"{text}","type":"summary_text"}}"#)
            } else {
                format!(r#"{{"type":"summary_text","text":"{text}"}}"#)
            }
        })
        .collect::<Vec<_>>()
        .join(",");
    let summary = format!(r#""summary":[{entries}]"#);
    let id = format!(r#""id":"{id}""#);
    let mut members = [
        (id.as_str(), id.as_str()),
        (r#""type":"reasoning""#, r#""type":"reasoning""#),
        (r#""encrypted_content":"cipher""#, r#""encrypted_content":"cipher""#),
        (summary.as_str(), r#""summary":[]"#),
    ];
    let positions = u64::try_from(members.len()).expect("fixed field count");
    members.rotate_left(usize::try_from(rng.below(positions)).expect("bounded member rotation"));
    let retained = members.map(|(retained, _)| retained).join(",");
    let withheld = members.map(|(_, withheld)| withheld).join(",");
    (format!("{{{retained}}}"), format!("{{{withheld}}}"))
}

#[test]
fn seeded_replay_order_and_wire_cuts_keep_normalized_writer_parity() {
    use skein_llm::{Block, Json, Message, Provider, REASONING_SUMMARY_BYTES, Replay, Role, openai};

    const SEEDS: u64 = 64;
    const SUMMARY_BYTES: u64 = 256; // Long entries stay within the fixture's document bounds.
    const SHORT_REPEATS: u64 = 7; // Up to 35 UTF-8 bytes from repeating the two glyphs.
    const SMALL_BOUND: u64 = 24; // Clips inside entries and around the intervening newline.
    const MAX_CUT: u64 = 73; // Within the fixture's 256-byte reads, with cuts inside fields.
    const ROOM_DELAY: u32 = 3;
    let test = this_test!("seeded_replay_order_and_wire_cuts_keep_normalized_writer_parity");
    cases(test, 1..=SEEDS, |seed| {
        let mut rng = skein_lib::Rng::new(seed);
        let long = "r".repeat(usize::try_from(rng.below(SUMMARY_BYTES) + 1).expect("bounded summary"));
        let short = "猫é".repeat(usize::try_from(rng.below(SHORT_REPEATS) + 1).expect("bounded summary"));
        let mut items = [("left", ["", "é猫", long.as_str()]), ("right", [short.as_str(), "", "done"])];
        for (_, entries) in &mut items {
            let positions = u64::try_from(entries.len()).expect("fixed entry count");
            entries.rotate_left(usize::try_from(rng.below(positions)).expect("bounded entry rotation"));
            if rng.chance(500) {
                entries.reverse();
            }
        }
        if rng.chance(500) {
            items.reverse();
        }
        let joined = items
            .iter()
            .flat_map(|(_, entries)| entries)
            .copied()
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        let [(first, first_cleared), (second, second_cleared)] =
            items.map(|(id, entries)| responses_replay_item(&mut rng, id, &entries));
        let retained = format!("[{first},{second}]");
        let normalized = format!("[{first_cleared},{second_cleared}]");
        let bounds = limits();
        let native_bounds = bounds.native();
        let document = native_bounds.document();
        let replay = Replay {
            provider: Provider::OpenAi,
            value: Json::from_bytes(retained.as_bytes(), &document).expect("bounded retained run"),
        };
        let stored = replay.to_bytes(&document).expect("archive envelope");
        let decoded = Replay::from_bytes(&stored, &document).expect("decode archive envelope");
        let small = u32::try_from(rng.below(SMALL_BOUND)).expect("bounded display bytes");
        for bound in [small, REASONING_SUMMARY_BYTES] {
            let end = joined.floor_char_boundary(usize::try_from(bound).expect("bounded display bytes"));
            assert_eq!(decoded.reasoning_summary(bound).as_ref(), &joined.as_bytes()[..end]);
        }
        let withheld = decoded.without_reasoning_summary(&document).expect("withheld copy");
        assert_eq!(
            withheld.value.to_bytes(&document).expect("bounded withheld payload").as_ref(),
            normalized.as_bytes()
        );
        let mut input = call(seed);
        input.prompt.affinity = None;
        input.prompt.reasoning_effort = Some(b"low".as_slice().into());
        input.prompt.messages = Box::new([Message {
            role: Role::Assistant,
            content: Box::new([Block::Reasoning { replay: replay.clone() }]),
        }]);
        let reasoning_summary = rng.chance(500);
        let native = openai::Request {
            model: input.prompt.model.clone(),
            instructions: input.prompt.instructions.clone(),
            tools: Box::new([]),
            input: Box::new([openai::Input::Opaque { value: replay.value }]),
            effort: input.prompt.reasoning_effort.clone(),
            reasoning_summary,
            prompt_cache_key: None,
            service_tier: None,
            choice: input.prompt.choice.clone(),
        };
        let expected = openai::encode_request(&native, &native_bounds).expect("owned writer");
        let measured = client::measure_request_with_summary(input, &bounds, false, reasoning_summary)
            .expect("bounded Responses request");
        let machine = client::Client::prepare_measured(measured).expect("borrowed writer");
        let mut world = World::prepared(machine, bounds, text_response(rng.chance(500)), seed);
        world.fragmentation(u32::try_from(rng.below(MAX_CUT) + 1).expect("bounded cut"), ROOM_DELAY);
        world.request(client::Request::Start);
        world.run();
        world.assert_once();
        let head = skein_lib::bytes::find(&world.sent, b"\r\n\r\n").expect("request head") + b"\r\n\r\n".len();
        let body = world.sent.get(head..).expect("written body");
        assert_eq!(body, expected.as_ref());
        assert!(skein_lib::bytes::find(body, normalized.as_bytes()).is_some());
        Ok::<(), Infallible>(())
    })
    .unwrap_or_else(|case| panic!("{case}"));
}

#[test]
fn selective_known_events_ignore_seeded_extensions_and_field_order() {
    let test = this_test!("selective_known_events_ignore_seeded_extensions_and_field_order");
    cases(test, 1..=256, |seed| {
        for provider in [skein_llm::Provider::OpenAi, skein_llm::Provider::Anthropic] {
            let mut rng = skein_lib::Rng::new(seed);
            let noise =
                "x".repeat(usize::try_from(rng.next_u64() % 2048).expect("seeded value fits the configured bound"));
            let extra = format!(r#""extension_{seed}":{{"future":[null,1,{{"wire":"{noise}"}}]}}"#);
            let documents = match provider {
                skein_llm::Provider::OpenAi => {
                    let item = if seed % 2 == 0 {
                        format!(
                            r#"{{{extra},"id":"m","content":[{{{extra},"text":"hello","type":"output_text"}}],"type":"message"}}"#
                        )
                    } else {
                        format!(
                            r#"{{"type":"message","id":"m","content":[{{"type":"output_text","text":"hello",{extra}}}],{extra}}}"#
                        )
                    };
                    vec![
                        format!(
                            r#"{{{extra},"type":"response.output_item.added","output_index":0,"item":{{"id":"m","type":"message"}}}}"#
                        ),
                        format!(r#"{{"type":"response.output_item.done","output_index":0,"item":{item},{extra}}}"#),
                        format!(
                            r#"{{"type":"response.completed","response":{{{extra},"output":["{noise}"],"status":"completed","usage":{{{extra},"input_tokens":3,"output_tokens":2}}}},{extra}}}"#
                        ),
                    ]
                }
                skein_llm::Provider::Anthropic => vec![
                    format!(
                        r#"{{{extra},"type":"message_start","message":{{{extra},"type":"message","role":"assistant","content":[],"usage":{{"input_tokens":3,{extra}}}}}}}"#
                    ),
                    format!(
                        r#"{{"type":"content_block_start","index":0,"content_block":{{{extra},"text":"hello","type":"text"}}}}"#
                    ),
                    format!(r#"{{{extra},"type":"content_block_stop","index":0}}"#),
                    format!(
                        r#"{{"type":"message_delta","delta":{{"stop_reason":"end_turn"}},"usage":{{{extra},"output_tokens":2}}}}"#
                    ),
                    format!(r#"{{{extra},"type":"message_stop"}}"#),
                ],
            };
            let refs: Vec<_> = documents.iter().map(String::as_str).collect();
            let wire = skein_llm_world::response(
                200,
                "Content-Type: text/event-stream\r\n",
                &skein_llm_world::events(&refs),
                seed % 2 == 0,
            );
            let mut bounds = skein_llm_world::limits_for(provider);
            bounds.tokens = 64;
            bounds.retained = 512;
            bounds.strings = 64;
            bounds.input = 64;
            bounds.reasoning = 128;
            bounds.skip = 16_384;
            let mut input = call(seed);
            if provider == skein_llm::Provider::Anthropic {
                input.endpoint = skein_llm::Endpoint::anthropic();
                input.credential = Some(skein_llm::Credential::key(b"test-oauth".to_vec().into()));
                input.prompt.affinity = None;
            }
            let mut world = World::new(input, bounds, wire, seed);
            world.fragmentation(
                u32::try_from(rng.next_u64() % 73 + 1).expect("seeded value fits the configured bound"),
                3,
            );
            world.request(client::Request::Start);
            world.run();
            world.assert_once();
            assert!(world.seen.iter().any(|event| matches!(event, client::Event::Completed { completion, .. }
                if completion.usage.input == Some(3) && completion.usage.output == Some(2)
                && matches!(completion.content.as_ref(), [skein_llm::Block::Text { text, .. }] if text.as_ref() == b"hello"))), "{provider:?} seed {seed}: {:?}", world.seen);
        }
        Ok::<(), Infallible>(())
    })
    .unwrap_or_else(|case| panic!("{case}"));
}

#[test]
fn summary_noise_preserves_the_mandatory_trace_and_settlement() {
    use super::super::summaries as s;
    use skein_llm::Block;
    const SEEDS: u64 = 128;
    const MAX_ENTRIES: u64 = 256;
    const MAX_DELTA: u64 = 1536;
    const MIN_TOKENS: u64 = 24; // Base message with phase and the two-item reasoning run.
    const MIN_TEXT: u64 = 131; // Base message with phase, plus possible optional slack.
    const MIN_STRINGS: u64 = 26; // Longest mandatory event kind in this fixture.
    let test = this_test!("summary_noise_preserves_the_mandatory_trace_and_settlement");
    cases(test, 1..=SEEDS, |seed| {
        let mut rng = skein_lib::Rng::new(seed);
        let mut bounds = limits();
        bounds.tokens = u32::try_from(rng.between(MIN_TOKENS, 42)).unwrap();
        bounds.retained = u32::try_from(rng.between(MIN_TEXT, 216)).unwrap();
        bounds.strings = u32::try_from(rng.between(MIN_STRINGS, 64)).unwrap();
        bounds.reasoning = u32::try_from(rng.between(96, 180)).unwrap();
        let fragment = u32::try_from(rng.between(1, 73)).unwrap();
        let mut quiet = Vec::new();
        let mut loud = Vec::new();
        for (index, id, encrypted) in [(0, "first", "a\\\"a"), (1, "second", "b\\\\b")] {
            let opened = s::opened(index, "reasoning", id);
            quiet.push(opened.clone());
            loud.push(opened);
            let mut delta = [
                format!(r#""output_index":{index}"#),
                format!(r#""delta":"{}""#, "é".repeat(usize::try_from(rng.between(1, MAX_DELTA)).unwrap())),
                r#""summary_index":0"#.to_owned(),
                r#""type":"response.reasoning_summary_text.delta""#.to_owned(),
            ];
            delta.rotate_left(usize::try_from(rng.below(4)).unwrap());
            loud.push(format!("{{{}}}", delta.join(",")));
            let entries = summary_noise(&mut rng, MAX_ENTRIES);
            let root_order = usize::try_from(rng.below(3)).unwrap();
            let item_order = usize::try_from(rng.below(4)).unwrap();
            quiet.push(ordered_summary_event(index, id, encrypted, "", root_order, item_order));
            loud.push(ordered_summary_event(index, id, encrypted, &entries, root_order, item_order));
        }
        quiet.extend(s::words(2));
        loud.extend(s::words(2));
        quiet.extend(s::tool(3));
        loud.extend(s::tool(3));
        let control = s::run(&quiet, bounds, seed, fragment);
        let with_summaries = s::run(&loud, bounds, seed, fragment);
        let mut trace = with_summaries.seen;
        let document = bounds.native().document();
        for event in &mut trace {
            if let client::Event::Completed { completion, .. } = event {
                for block in &mut completion.content {
                    if let Block::Reasoning { replay } = block {
                        *replay = replay.clone().without_reasoning_summary(&document).unwrap();
                    }
                }
            }
        }
        assert_eq!(trace, control.seen, "seed {seed}");
        Ok::<(), Infallible>(())
    })
    .unwrap_or_else(|case| panic!("{case}"));
}

#[test]
fn credential_echoes_do_not_survive_seeded_summary_cuts() {
    use super::super::summaries as s;
    use skein_llm::{Block, Credential};
    const SEEDS: u64 = 64;
    const VALUE: &str = "faux-key\"\\tail";
    const ALTERNATE: &str = "faux-key\"\\else";
    const EVENT_TEXT: u32 = 92; // The empty-list reasoning event's decoded text.
    const ENTRY_TEXT: u32 = 20; // Key and tag bytes of the admitted entry.
    const SPELLINGS: &[&str] = &[r#"faux-key\"\\tail"#, r"faux\u002dkey\u0022\u005ctail", r"faux-key\u0022\\\u0074ail"];
    let test = this_test!("credential_echoes_do_not_survive_seeded_summary_cuts");
    cases(test, 1..=SEEDS, |seed| {
        let mut rng = skein_lib::Rng::new(seed);
        let mut bounds = limits();
        bounds.tokens = 26;
        bounds.retained = u32::try_from(rng.between(132, 168)).unwrap();
        bounds.strings = u32::try_from(rng.between(26, 64)).unwrap();
        bounds.reasoning = 320;
        let fragment = u32::try_from(rng.between(1, 57)).unwrap();
        let prefix = "é".repeat(usize::try_from(rng.between(7, 17)).unwrap());
        let decoded = format!("{prefix}{VALUE} end");
        let spelling = SPELLINGS[usize::try_from(rng.below(SPELLINGS.len() as u64)).unwrap()];
        let entries = s::entry(&format!("{prefix}{spelling} end"));
        let own_echo = rng.chance(500);
        let order = (usize::try_from(rng.below(3)).unwrap(), usize::try_from(rng.below(4)).unwrap());
        let run = |entries| {
            let mut input = skein_llm_world::call(seed);
            let value = if own_echo { VALUE } else { ALTERNATE };
            input.credential = Some(Credential::bearer(value.as_bytes().into()));
            let mut frames = vec![
                s::opened(0, "reasoning", "r"),
                ordered_summary_event(0, "r", "cipher", entries, order.0, order.1),
            ];
            frames.extend(s::words(1));
            frames.extend(s::tool(2));
            s::run_input(input, bounds, s::wire(&frames, seed % 2 == 0), seed, fragment)
        };
        let quiet = run("");
        let mut loud = run(&entries);
        let room = usize::try_from((bounds.retained - EVENT_TEXT - ENTRY_TEXT).min(bounds.strings)).unwrap();
        let expected = if own_echo { "" } else { &decoded[..decoded.floor_char_boundary(room)] };
        assert_eq!(s::display(&s::completed(&loud).content[0]).as_ref(), expected.as_bytes(), "seed {seed}");
        for event in &mut loud.seen {
            if let client::Event::Completed { completion, .. } = event {
                let Block::Reasoning { replay } = &mut completion.content[0] else { panic!("ordered reasoning") };
                *replay = replay.clone().without_reasoning_summary(&bounds.native().document()).unwrap();
            }
        }
        assert_eq!(loud.seen, quiet.seen, "mandatory completion and settlement: seed {seed}");
        Ok::<(), Infallible>(())
    })
    .unwrap_or_else(|case| panic!("{case}"));
}

fn summary_noise(rng: &mut skein_lib::Rng, maximum: u64) -> String {
    const ENTRIES: &[&str] = &[
        r#"{"type":"summary_text","text":"x"}"#,
        r#"{"text":"猫","type":"summary_text"}"#,
        r#"{"type":"future","text":"ignore"}"#,
        r#"{"type":"summary_text","text":null}"#,
        r#"{"type":"summary_text","text":""}"#,
        r#"{"type":"summary_text","type":"summary_text","text":"duplicate"}"#,
        r#"[{"type":"summary_text","text":"nested"}]"#,
        "false",
    ];
    let count = rng.between(1, maximum);
    (0..count)
        .map(|_| ENTRIES[usize::try_from(rng.below(ENTRIES.len() as u64)).expect("seeded entry index")])
        .collect::<Vec<_>>()
        .join(",")
}

fn ordered_summary_event(
    index: u32,
    id: &str,
    encrypted: &str,
    entries: &str,
    root_order: usize,
    item_order: usize,
) -> String {
    let mut item = [
        format!(r#""summary":[{entries}]"#),
        format!(r#""encrypted_content":"{encrypted}""#),
        format!(r#""id":"{id}""#),
        r#""type":"reasoning""#.to_owned(),
    ];
    item.rotate_left(item_order);
    let mut root = [
        format!(r#""output_index":{index}"#),
        format!(r#""item":{{{}}}"#, item.join(",")),
        r#""type":"response.output_item.done""#.to_owned(),
    ];
    root.rotate_left(root_order);
    format!("{{{}}}", root.join(","))
}
