//! Replay storage is charged at the bytes the completion holds (llm/wire.md, 1.2).
use skein_llm::{Block, Cap, Declared, Failure, Limits, Provider, client};
use skein_llm_world::{TERMINAL, World, call, events, limits, response};

#[test]
fn standard_client_preparation_stays_under_the_peak_ceiling() {
    // Bounds standard-client preparation across both provider dialects.
    const STANDARD_CLIENT_PEAK_CEILING: i64 = 2_000;
    let declared = Declared {
        window: 272_000,
        output: 32_000,
        reasoning_item: 65_536,
        tool_payload: 40_960,
        calls_per_response: 16,
        conversations: 6,
        tools: 0,
        history_items: 1,
    };
    let derived = Limits::derive(&declared).unwrap();
    for (provider, receiving) in [(Provider::OpenAi, 3_527_212), (Provider::Anthropic, 3_527_206)] {
        let mut bounds = derived.dialect(provider);
        bounds.http.request = 4096;
        bounds.http.read = 256;
        bounds.http.send = 31;
        bounds.sse.chunk = 128;
        let mut input = call(1);
        if provider == Provider::Anthropic {
            input.endpoint = skein_llm::Endpoint::anthropic();
            input.credential = Some(skein_llm::Credential::key(b"fixture".as_slice().into()));
        }
        let span = skein_heap::Span::start();
        let prepared = client::Client::prepare(input, &bounds).expect("standard client prepares");
        let peak = span.end().peak;
        assert!(peak <= STANDARD_CLIENT_PEAK_CEILING, "{provider:?}: {peak}");
        drop(prepared);
        assert_eq!(bounds.output_items, 34);
        assert_eq!(bounds.reasoning, 65_536);
        assert_eq!(bounds.receiving, receiving);
    }
}

fn replay_completion(payload: usize, entries: &str) -> World {
    let mut bounds = limits();
    bounds.answer = 64;
    bounds.reasoning = 256;
    bounds.receiving = 256;
    let done = format!(
        r#"{{"type":"response.output_item.done","output_index":0,"item":{{"id":"r","type":"reasoning","encrypted_content":"{}","summary":[{entries}]}}}}"#,
        "x".repeat(payload)
    );
    let documents = [
        r#"{"type":"response.output_item.added","output_index":0,"item":{"id":"r","type":"reasoning"}}"#,
        &done,
        r#"{"type":"response.output_item.added","output_index":1,"item":{"id":"m","type":"message"}}"#,
        r#"{"type":"response.output_item.done","output_index":1,"item":{"id":"m","type":"message","content":[{"type":"output_text","text":""}]}}"#,
        TERMINAL,
    ];
    let mut world = World::new(
        call(1),
        bounds,
        response(200, "Content-Type: text/event-stream\r\n", &events(&documents), false),
        1,
    );
    world.request(client::Request::Start);
    world.run();
    world.assert_once();
    world
}

#[test]
fn replay_at_the_receiving_share_is_held() {
    let world = replay_completion(33, "");
    let completion = world
        .seen
        .iter()
        .find_map(|event| match event {
            client::Event::Completed { completion, .. } => Some(completion),
            client::Event::Delta { .. }
            | client::Event::Block { .. }
            | client::Event::Failed { .. }
            | client::Event::Cancelled { .. }
            | client::Event::Reusable
            | client::Event::Close
            | client::Event::Closed => None,
        })
        .expect("replay fits the receiving reservation");
    let [Block::Reasoning { replay }, Block::Text { text, replay: Some(metadata) }] = completion.content.as_ref()
    else {
        panic!("reasoning followed by text")
    };
    assert_eq!(replay.value.document().len(), 11);
    assert_eq!(replay.value.document().text_len(), 73);
    assert!(text.is_empty());
    assert_eq!(metadata.value.document().len(), 4);
    assert_eq!(metadata.value.document().text_len(), 3);
    assert_eq!(world.machine.waiting(), client::Waiting::Idle);
}

#[test]
fn replay_one_byte_past_receiving_is_refused() {
    let world = replay_completion(34, "");
    assert!(world.seen.iter().any(|event| matches!(
        event,
        client::Event::Failed { failure: Failure::Limit { which: Cap::Answer, bound: 256 }, .. }
    )));
    assert!(!world.seen.iter().any(|event| matches!(event, client::Event::Completed { .. })));
}

#[test]
fn a_summary_cannot_spend_later_blocks_compact_room() {
    use super::summaries as s;
    // Use the exact same base as the two 256-byte receiving-edge tests.
    let quiet = replay_completion(33, "");
    let loud = replay_completion(33, &s::entry("optional"));
    assert_eq!(s::completed(&loud), s::completed(&quiet));
    assert_eq!(loud.machine.waiting(), client::Waiting::Idle);
}

#[test]
fn run_records_are_counted_again_after_grouping() {
    use super::summaries as s;
    // Two eleven-record base objects and their two run brackets. Each input
    // event has room for the six extra records, but the final run has none.
    const RUN_TOKENS: u32 = 24;
    let mut bounds = limits();
    bounds.tokens = RUN_TOKENS;
    let loud = s::run(
        &[
            s::opened(0, "reasoning", "a"),
            s::reasoning(0, "a", "x", &s::entry("one")),
            s::opened(1, "reasoning", "b"),
            s::reasoning(1, "b", "y", &s::entry("two")),
        ],
        bounds,
        19,
        7,
    );
    let [block] = s::completed(&loud).content.as_ref() else { panic!("one reasoning run") };
    assert!(s::display(block).is_empty());
}

#[test]
fn raw_replay_room_counts_run_wrappers_and_opaque_items() {
    use super::summaries as s;
    // The optional entry has 33 bytes of punctuation and fixed fields. Each
    // \u0000 costs six wire bytes; its decoded ownership is only one byte.
    // Two 66-byte objects, three run-wrapper bytes and the 36-byte future
    // item use 171 bytes. Two optional entries would reach 321, one over.
    const ITEM_BYTES: u32 = 160;
    const ITEM_SLOTS: u32 = 2;
    let mut bounds = limits();
    bounds.reasoning = ITEM_BYTES;
    bounds.output_items = ITEM_SLOTS;
    let escaped = r"\u0000".repeat(7);
    let documents = [
        s::opened(0, "reasoning", "a"),
        s::reasoning(0, "a", "x", &s::entry(&escaped)),
        s::opened(1, "reasoning", "b"),
        s::reasoning(1, "b", "y", &s::entry(&escaped)),
        s::opened(2, "future", "f"),
        r#"{"type":"response.output_item.done","output_index":2,"item":{"id":"f","type":"future","hint":""}}"#
            .to_owned(),
    ];
    let world = s::run(&documents, bounds, 17, 7);
    let [run, future] = s::completed(&world).content.as_ref() else { panic!("reasoning run and future replay") };
    assert_eq!(s::display(run).as_ref(), &[0; 7]);
    assert!(s::display(future).is_empty());
    let document = bounds.native().document();
    let bytes = s::completed(&world)
        .content
        .iter()
        .map(|block| {
            let Block::Reasoning { replay } = block else { unreachable!() };
            replay.value.to_bytes(&document).unwrap().len()
        })
        .sum::<usize>();
    assert!(bytes <= (ITEM_BYTES * ITEM_SLOTS) as usize);
}
