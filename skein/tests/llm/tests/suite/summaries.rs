//! Synthetic completed reasoning, message and tool frames shared by the receive tests.
use skein_llm::{Block, Call, Completion, client};
use skein_llm_world::{World, call, events, response};

const TERMINAL: &str = r#"{"type":"response.completed","response":{"status":"completed"}}"#;

pub(super) fn opened(index: u32, kind: &str, id: &str) -> String {
    format!(r#"{{"type":"response.output_item.added","output_index":{index},"item":{{"id":"{id}","type":"{kind}"}}}}"#)
}

pub(super) fn reasoning(index: u32, id: &str, ciphertext: &str, entries: &str) -> String {
    format!(
        r#"{{"item":{{"summary":[{entries}],"encrypted_content":"{ciphertext}","id":"{id}","type":"reasoning"}},"output_index":{index},"type":"response.output_item.done"}}"#
    )
}

pub(super) fn entry(text: &str) -> String {
    format!(r#"{{"text":"{text}","type":"summary_text"}}"#)
}

pub(super) fn words(index: u32) -> [String; 3] {
    [
        opened(index, "message", "m"),
        format!(r#"{{"type":"response.output_text.delta","output_index":{index},"content_index":0,"delta":"hello"}}"#),
        format!(
            r#"{{"type":"response.output_item.done","output_index":{index},"item":{{"type":"message","id":"m","phase":"final_answer","content":[{{"type":"output_text","text":"hello"}}]}}}}"#
        ),
    ]
}

pub(super) fn tool(index: u32) -> [String; 2] {
    [
        opened(index, "function_call", "item|id"),
        format!(
            r#"{{"type":"response.output_item.done","output_index":{index},"item":{{"id":"item|id","type":"function_call","call_id":"call|id","name":"read","arguments":"{{\"p\":1}}"}}}}"#
        ),
    ]
}

pub(super) fn wire(documents: &[String], chunked: bool) -> Vec<u8> {
    let mut names: Vec<_> = documents.iter().map(String::as_str).collect();
    names.push(TERMINAL);
    response(200, "Content-Type: text/event-stream\r\n", &events(&names), chunked)
}

pub(super) fn run(documents: &[String], limits: client::Limits, seed: u64, fragment: u32) -> World {
    run_input(call(seed), limits, wire(documents, seed % 2 == 0), seed, fragment)
}

pub(super) fn run_input(input: Call, limits: client::Limits, wire: Vec<u8>, seed: u64, fragment: u32) -> World {
    let mut world = World::new(input, limits, wire, seed);
    world.fragmentation(fragment, 3);
    world.request(client::Request::Start);
    world.run();
    world.assert_once();
    assert_eq!(world.machine.waiting(), client::Waiting::Idle, "{:?}", world.seen);
    world
}

pub(super) fn completed(world: &World) -> &Completion {
    world
        .seen
        .iter()
        .find_map(|event| if let client::Event::Completed { completion, .. } = event { Some(completion) } else { None })
        .expect("completed and settled")
}

pub(super) fn display(block: &Block) -> Box<[u8]> {
    let Block::Reasoning { replay } = block else { panic!("expected a reasoning block") };
    replay.reasoning_summary(skein_llm::REASONING_SUMMARY_BYTES)
}
