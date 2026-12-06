//! The tools through the engine and the scripted worker (copies/files.md, 5).
use jig_client_kit::harness::{ClientId, World};
use temper_client_tools::jig::Printed;
use temper_client_world::{
    agent,
    app::{Event, Temper},
    fixtures as f,
    front::Joint,
};
use temper_engine_domain as engine;
use temper_protocol_worker_wire::v1 as worker;
use worker::Record;

type ChatWorld = World<Temper, Joint>;
const PROJECT: u32 = 1;
const START: u8 = 97;
const BUDGET: u64 = 20;
const FIRST: &[u8] = b"1";
const BYTES: &[u8] = b"\x00\xff\n";
const HANDED: &[u8] = b"handed.bin";
const WAITING: &[u8] = b"waiting.bin";

fn chat() -> (ChatWorld, ClientId, engine::Assignment) {
    let mut world = f::copy_chat_world(f::SEED);
    f::open_copy_chat(world.front(), PROJECT, START, b"Send the report", BUDGET);
    let run = world.front().engine.last_assignment();
    let owner = f::agent(&mut world);
    (world, owner, run)
}

fn call(world: &mut ChatWorld, client: ClientId, argv: &[&[u8]]) -> Printed {
    let number = f::give(world, client, argv);
    f::answered(world, client, number)
}

fn waiting(world: &mut ChatWorld, client: ClientId, task: &[u8]) -> Printed {
    f::agent_ready(world, client);
    let number = world.root(client).agent().calls() + 1;
    let Event::Call { call, json, .. } = f::call(&[b"task", b"message", task, b"--file", WAITING, b"--key", b"attach"])
    else {
        unreachable!("task message call")
    };
    world.event(client, Event::MessageFiles { number, call, json, files: Box::new([BYTES.into()]) });
    f::answered(world, client, number)
}

/// The stand does not have a real checkout; it asks hand on its assigned worker lane.
fn hand(world: &mut ChatWorld, task: u64, attempt: u64, name: &[u8]) {
    let driver = &mut world.front().engine;
    let (number, event) = driver.protocol.ask_worker(
        (f::QUESTION_WORKER, task, attempt),
        &worker::Ask::Hand(worker::HandPiece {
            name: name.into(),
            size: u32::try_from(BYTES.len()).expect("fixture file size"),
            sha256: skein_lib::sha256::digest(BYTES),
            offset: 0,
            bytes: BYTES.into(),
        }),
    );
    driver.send(event);
    driver.settle();
    let answer = driver.delivered.iter().rev().find_map(|delivery| {
        if let engine::Delivery::Link { down: jig_domain_host::LinkDown::Asked { number: at, answer, .. }, .. } =
            delivery
            && *at == number
            && let jig_domain_host::AskAnswer::Bytes(bytes) = answer
        {
            worker::Answer::decode(&worker::CEILINGS, &mut skein_lib::Reader::new(bytes)).ok()
        } else {
            None
        }
    });
    assert!(matches!(answer, Some(worker::Answer::Handed(_))), "scripted hand: {answer:?}");
}

#[test]
fn task_show_reads_both_file_lists_from_the_engine() {
    let (mut world, owner, run) = chat();
    let task = run.task.to_string();
    hand(&mut world, run.task, run.attempt, HANDED);
    let sent = waiting(&mut world, owner, task.as_bytes());
    assert_eq!((sent.status, sent.stdout.as_ref()), (0, b"sent file 1: waiting.bin, 3 bytes\n".as_slice()));
    let show = [b"task".as_slice(), b"show", task.as_bytes()];
    let text = call(&mut world, owner, &show);
    let lines = format!(
        "handed file 1: handed.bin, 3 bytes, run {}\nsent file 1: waiting.bin, 3 bytes, waiting\n",
        run.attempt
    );
    assert!(skein_lib::bytes::find(&text.stdout, lines.as_bytes()).is_some(), "{text:?}");
    let json = call(&mut world, owner, &[&show[..], &[b"--json"]].concat());
    let json: serde_json::Value = serde_json::from_slice(&json.stdout).expect("task show JSON");
    assert_eq!(json["handed_files"][0]["name"], "handed.bin");
    assert_eq!(json["handed_files"][0]["run"], run.attempt);
    assert_eq!(json["sent_files"][0]["name"], "waiting.bin");
    assert_eq!(json["sent_files"][0]["state"], "waiting");
}

#[test]
fn task_file_returns_bytes_handed_by_a_live_run() {
    let (mut world, owner, run) = chat();
    hand(&mut world, run.task, run.attempt, HANDED);
    let read = call(&mut world, owner, &[b"task", b"file", run.task.to_string().as_bytes(), FIRST]);
    assert_eq!((read.status, read.stdout.as_ref()), (0, BYTES));
}

#[test]
fn task_file_refuses_an_evicted_file_by_number() {
    let (mut world, owner, run) = chat();
    // The small forge world holds three files and admits two in a turn.
    for name in [HANDED, b"also.bin"] {
        hand(&mut world, run.task, run.attempt, name);
    }
    let front = world.front();
    front.engine.answer(
        f::QUESTION_WORKER,
        run.task,
        run.attempt,
        0,
        jig_domain_tasks::End::Finished {
            result: jig_domain_tasks::TaskResult::Report { words: b"Ready".as_slice().into() },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    front.engine.settle();
    let task = run.task.to_string();
    call(&mut world, owner, &[b"task", b"message", task.as_bytes(), b"One more", b"--key", b"next"]);
    let next = world.front().hosted_attempt(run.task).expect("message wakes the chat again");
    for name in [b"new.bin".as_slice(), b"last.bin"] {
        hand(&mut world, run.task, next, name);
    }
    let read = call(&mut world, owner, &[b"task", b"file", task.as_bytes(), FIRST]);
    assert_eq!(
        (read.status, read.stdout.as_ref(), read.stderr.as_ref()),
        (2, b"".as_slice(), format!("handed file 1 of task {task} is no longer kept\n").as_bytes())
    );
}

#[test]
fn task_file_refuses_a_person_without_task_visibility() {
    const OUTSIDE_CLIENT: ClientId = ClientId(1); // The next device, after the owner's ctl.
    const OUTSIDE_PARTY: u64 = 6; // The next party in the copy-chat fixture's roster.
    const OUTSIDE_SUBJECT: u64 = 8;
    let (mut world, _owner, run) = chat();
    hand(&mut world, run.task, run.attempt, HANDED);
    world.front().bind_dismissal_person(OUTSIDE_CLIENT, OUTSIDE_PARTY, OUTSIDE_SUBJECT);
    let limits = agent::limits().domain;
    world.front().next_client_limits(limits);
    let outside = world.client_with(OUTSIDE_PARTY, f::inbox(), limits, agent::new);
    let task = run.task.to_string();
    let show = call(&mut world, outside, &[b"task", b"show", task.as_bytes()]);
    let file = call(&mut world, outside, &[b"task", b"file", task.as_bytes(), FIRST]);
    assert_eq!((file.status, file.stdout.as_ref(), file.stderr.as_ref()), (2, b"".as_slice(), show.stderr.as_ref()));
}
