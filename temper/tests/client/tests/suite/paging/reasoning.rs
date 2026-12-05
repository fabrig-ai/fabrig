//! Carry one summary through the engine, client link, Tasks and ctl (temper/docs/design/client/pages/tasks.md, 3–4).
use super::call;
use jig_client::{Readout, contract as c};
use jig_client_kit::harness::{ClientId, Until, World};
use serde_json::Value;
use skein_fake_person::{Find, Step};
use skein_lib::{Writer, bytes::find};
use skein_world::domain::Verdict;
use smith_domain_session::llm;
use temper_client_domain::{Address, address::TasksView};
use temper_client_world::{agent, app::Temper, fixtures, front::Joint};

const MARKER: &[u8] = b"Private count fixture";
const SUMMARY: &str = "**Private count fixture**\nCounted three entries.";
const NOTE: &[u8] = b"The entries agree.";
const OUTCOME: &[u8] = b"Counted: three.";
const ID: &[u8] = b"call_count";
const FIRST: u32 = 1;
const LATEST: u32 = 3;

fn body(number: u32) -> Box<[u8]> {
    // The completed Responses item, in its admitted replay envelope. Keep the
    // marker in readable summary text only, not in assistant notes or results.
    let item = br#"{"type":"reasoning","id":"rs_count","summary":[{"type":"summary_text","text":"**Private count fixture**\nCounted three entries."}]}"#;
    let mut replay = Writer::new(item.len() + 7);
    replay.put(&[0, 1, 3]).expect("Responses envelope");
    replay.put(&u32::try_from(item.len()).expect("fixture bytes").to_be_bytes()).expect("item length");
    replay.put(item).expect("synthetic reasoning item");
    let mut turn = temper_worker_domain_world::protocol::session_turn(number, 0, NOTE.len(), number == FIRST);
    turn.dialect = 3;
    turn.messages = Box::new([
        llm::Message {
            role: llm::Role::Assistant,
            content: Box::new([
                llm::Block::Opaque { bytes: replay.finish() },
                llm::Block::Text { text: NOTE.into(), replay: None },
                llm::Block::ToolCall(llm::ToolCall {
                    id: ID.into(),
                    name: b"count".as_slice().into(),
                    input: b"{}".as_slice().into(),
                    call: llm::Decoded::Historical,
                    replay: None,
                }),
            ]),
        },
        llm::Message {
            role: llm::Role::User,
            content: Box::new([llm::Block::ToolResult {
                id: ID.into(),
                result: llm::Returned::Text { text: OUTCOME.into(), error: false, replay: None },
            }]),
        },
    ]);
    smith_protocol_channel::encode_turn(
        &turn,
        &smith_transcript::CEILINGS,
        &temper_worker_domain_world::protocol::endpoints_with_dialect(3),
    )
    .expect("completed fixture turn")
}

fn history(world: &mut World<Temper, Joint>, withheld: bool) -> (u64, u64) {
    let front = world.front();
    let task = fixtures::chat(front, b"Count the entries");
    let attempt = front.engine.task(task).expect("running chat").attempt;
    let limits = fixtures::codec_for(&fixtures::roomy_reading_limits().client.domain);
    for number in FIRST..=LATEST {
        let source = body(number);
        assert!(find(&source, MARKER).is_some());
        let carried = if withheld {
            let bytes = jig_protocol_transcript::withhold(&limits, &source, &jig_protocol_transcript::Private::none())
                .expect("withheld turn encodes");
            assert_eq!(find(&bytes, MARKER), None, "no marker in the carried transcript");
            bytes
        } else {
            source
        };
        front.engine.send(temper_engine_domain_world::protocol::turn(
            fixtures::QUESTION_WORKER,
            task,
            attempt,
            number,
            0,
            None,
            &carried,
        ));
        front.engine.settle();
    }
    (task, attempt)
}

fn check_activity_read(world: &mut World<Temper, Joint>, person: ClientId, summary: bool) {
    let mut turns = 0;
    for (client, _, read) in &world.front().trace_reads().answers {
        if *client != person {
            continue;
        }
        let Readout::Jig(c::ReadResult::Value(c::ReadValue::Activity(page))) = read else { continue };
        for row in &page.rows {
            let Some((_, turn)) = row.decoded_turn() else { continue };
            turns += 1;
            let found: Vec<_> = turn
                .messages
                .iter()
                .flat_map(|m| m.blocks.iter())
                .filter_map(|block| if let c::Block::Thinking(words) = block { Some(words.bytes()) } else { None })
                .collect();
            if summary {
                assert_eq!(found, [SUMMARY.as_bytes()]);
            } else {
                assert_eq!(found, [] as [&[u8]; 0]);
            }
        }
    }
    assert!(turns > 0, "client really decoded an activity turn");
}

fn person_page(world: &mut World<Temper, Joint>, person: ClientId, address: Address, summary: bool) {
    world.front().trace_reads().answers.clear();
    world.go(person, address);
    world.person(person, vec![Step::See { find: Find::text(NOTE), within: fixtures::WITHIN }]);
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
    check_activity_read(world, person, summary);
    let text = temper_client_view_kit::text(world.tree(person));
    assert_eq!(find(&text, MARKER).is_some(), summary);
}

fn direct(world: &mut World<Temper, Joint>) -> ClientId {
    let limits = agent::limits().domain;
    world.front().next_client_limits(limits);
    world.client_with(fixtures::PARTY, fixtures::inbox(), limits, agent::direct_activity_json)
}

fn json(printed: &temper_client_tools::jig::Printed) -> Value {
    serde_json::from_slice(&printed.stdout).expect("valid JSON")
}

fn remove_thinking(page: &mut Value) -> Vec<Value> {
    let mut summaries = Vec::new();
    for row in page["rows"].as_array_mut().expect("whole activity rows") {
        if let Some(messages) = row
            .get_mut("event")
            .and_then(|event| event.get_mut("owner"))
            .and_then(|owner| owner.get_mut("decoded"))
            .and_then(|archive| archive.get_mut("turn"))
            .and_then(|turn| turn.get_mut("decoded"))
            .and_then(|turn| turn.get_mut("messages"))
            .and_then(Value::as_array_mut)
        {
            for message in messages {
                message["blocks"].as_array_mut().expect("whole blocks").retain(|block| {
                    if let Some(thinking) = block.get("thinking") {
                        summaries.push(thinking.clone());
                        false
                    } else {
                        true
                    }
                });
            }
        }
    }
    summaries
}

fn activity_json(world: &mut World<Temper, Joint>, task: u64, attempt: u64, withheld: bool) {
    use skein_lib::bytes::find;
    let direct = direct(world);
    let programmatic = fixtures::agent(world);
    let task = task.to_string();
    let args = [b"task".as_slice(), b"activity", task.as_bytes()];
    let tail = call(world, direct, &[&args[..], &[b"--json"]].concat());
    let tail = json(&tail);
    let cursor = tail["before"]["value"].as_str().expect("real older cursor").as_bytes();
    for (args, count) in [(vec![b"--json".as_slice()], 2), (vec![b"--before", cursor, b"--json"], 1)] {
        let args = &[&[b"task".as_slice(), b"activity", task.as_bytes()][..], &args].concat();
        let got = call(world, direct, args);
        assert_eq!(find(&got.stdout, MARKER).is_some(), !withheld);
        let mut got = json(&got);
        let summaries = remove_thinking(&mut got);
        assert_eq!(summaries, vec![Value::from(SUMMARY); if withheld { 0 } else { count }]);
        let plain = call(world, programmatic, args);
        assert_eq!(got, json(&plain), "ordinary blocks, part identities, outcomes and cursors do not change");
        for line in [NOTE, OUTCOME] {
            assert!(find(&plain.stdout, line).is_some());
        }
        assert_eq!(find(&plain.stdout, MARKER), None);
    }
    let text = call(world, direct, &args);
    assert_eq!(find(&text.stdout, MARKER), None);
    let name = format!("{attempt}.{FIRST}");
    let archive = call(world, direct, &[b"task", b"turn", task.as_bytes(), name.as_bytes(), b"--json"]);
    assert_eq!(find(&archive.stdout, MARKER), None);
    assert!(find(&archive.stdout, NOTE).is_some(), "archive really decoded the turn");
    let chat = call(world, direct, &[b"chat", b"show", task.as_bytes(), b"--json"]);
    assert_eq!(find(&chat.stdout, MARKER), None);
    assert!(find(&chat.stdout, NOTE).is_some(), "chat really decoded the turn");
}

#[test]
fn a_completed_summary_reaches_only_tasks_and_direct_activity_json() {
    for withheld in [false, true] {
        // The small world admits the fixture driver and two more sign-ins.
        let mut world = fixtures::roomy_reading_world(fixtures::SEED, 0);
        let (task, attempt) = history(&mut world, withheld);
        activity_json(&mut world, task, attempt, withheld);

        let mut world = fixtures::roomy_reading_world(fixtures::SEED, 0);
        let (task, _) = history(&mut world, withheld);
        let person = world.client(fixtures::PARTY, fixtures::inbox());
        let tasks = |task, raw| Address::Tasks { project: 1, task, view: TasksView::all(), raw };
        for raw in [false, true] {
            world.go(person, tasks(None, false));
            person_page(&mut world, person, tasks(Some(task), raw), !withheld);
        }
        if !withheld {
            person_page(&mut world, person, fixtures::chat_page(task), false);
            person_page(&mut world, person, fixtures::task_page(task), false);
        }
    }
}
