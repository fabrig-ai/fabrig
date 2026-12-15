//! Chat files through ctl and the joined client page (temper/docs/design/domain/copies/files.md, 5;
//! temper/docs/design/client/pages/chat/files.md, 6).
use jig_client_kit::harness::{ClientId, Until, World};
use skein_fake_person::{Find, Step};
use skein_ui::Role;
use skein_world::domain::Verdict;
use temper_client_domain::pages::chat::Copy;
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
            result: jig_domain_tasks::TaskResult::Report { raised: Box::new([]), words: b"Ready".as_slice().into() },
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

fn file_act(act: temper_client_domain::pages::Act) -> Event {
    temper_client_domain::Event::Act { action: temper_client_domain::Action::Pages(act) }.into()
}

fn settle(world: &mut ChatWorld) {
    // Check each stage after its callbacks, without waiting for unrelated deadlines.
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
}

#[test]
fn the_copy_chat_page_uploads_files_before_message_words() {
    use temper_client_domain::{Address, Event, Given};

    const WORDS: &[u8] = b"Read the attached log";
    let (mut world, _, run) = chat();
    let person = world.client(f::PARTY, Address::Chat { task: run.task });
    settle(&mut world);
    let root = world.root(person).person();
    let chat = root.pages().chat().expect("copy chat opened");
    assert!(chat.takes_files(root.client()), "copy chat takes files: {:?}", chat.copy());
    world.event(
        person,
        Event::Files {
            files: skein_lib::List::from_boxed(Box::new([Given::Whole { name: WAITING.into(), bytes: BYTES.into() }])),
            more: 0,
        }
        .into(),
    );
    world.person(
        person,
        vec![
            Step::Type { find: Find::exactly_named(Role::TextArea, b"Message"), words: WORDS.into() },
            Step::Press { find: Find::exactly_named(Role::Button, b"Send") },
        ],
    );
    settle(&mut world);
    let chat = world.root(person).person().pages().chat().expect("copy chat stays open");
    assert!(
        matches!(
            chat.outcome,
            Some(jig_client::Outcome::Answered(jig_client::Answered::Jig(jig_client::contract::Answer::Done(_))))
        ),
        "message accepted: {:?}",
        chat.outcome
    );
    let Copy::Held(copy) = chat.copy() else { panic!("copy watch: {:?}", chat.copy()) };
    let size = u32::try_from(BYTES.len()).expect("fixture file size");
    assert!(
        copy.sent_files.iter().any(|file| {
            file.name.as_ref() == WAITING
                && file.size == size
                && file.state == temper_client_protocol_wire::v1::SentFileState::Waiting
        }),
        "waiting file: {:?}",
        copy.sent_files
    );

    let front = world.front();
    front.engine.answer(
        f::QUESTION_WORKER,
        run.task,
        run.attempt,
        0,
        jig_domain_tasks::End::Finished {
            result: jig_domain_tasks::TaskResult::Report { raised: Box::new([]), words: b"Ready".as_slice().into() },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    front.engine.settle();
    settle(&mut world);
    let front = world.front();
    let next = front.assignments.last().expect("the worker received the next assignment");
    assert_eq!(next.task, run.task);
    assert_ne!(next.attempt, run.attempt);
    assert_eq!(front.hosted_attempt(run.task), Some(next.attempt));
    assert!(next.messages.iter().any(|message| message.words.as_ref() == WORDS));
    let files = next.workspace.files.as_ref().expect("the next turn takes the waiting file");
    let [file] = files.waiting.as_ref() else { panic!("one waiting file, got {:?}", files.waiting) };
    assert_eq!(file.name.as_ref(), WAITING);
    assert_eq!(file.sha256, skein_lib::sha256::digest(BYTES));
}

#[test]
fn the_copy_chat_page_saves_bytes_handed_by_the_chat() {
    use temper_client_domain::{Address, Request, pages::Act};

    let (mut world, _, run) = chat();
    hand(&mut world, run.task, run.attempt, HANDED);
    let person = world.client(f::PARTY, Address::Chat { task: run.task });
    settle(&mut world);
    let chat = world.root(person).person().pages().chat().expect("copy chat opened");
    let Copy::Held(copy) = chat.copy() else { panic!("copy watch: {:?}", chat.copy()) };
    assert!(
        copy.handed_files.iter().any(|file| file.number == 1 && file.name.as_ref() == HANDED),
        "handed file: {:?}",
        copy.handed_files
    );
    world.event(person, file_act(Act::Download { number: 1 }));
    settle(&mut world);
    assert_eq!(
        world.front().saved_files.as_slice(),
        [(person, Request::Save { task: run.task, number: 1, name: HANDED.into(), bytes: BYTES.into() })]
    );
}
