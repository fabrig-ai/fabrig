//! A goal's documents across smith, the worker and the engine: a design, its correction heard by a running
//! change, and the keeping at the goal's end (temper/docs/design/domain/documents/README.md, 12).
//! The chat's save and offer run through the engine's own world (`forge_routes::work::copies`), since the
//! fake checkout this world drives refuses a copy's sequences.
use super::{Lane, Script, Token, World, call, engine, fake, parties, two_workers};
use skein_fake_llm_domain::api::{Part, Turn};
use temper_engine_domain::{Key, Record};
use temper_engine_domain_forge as forge;

const REMOTE: &[u8] = b"org/repo";
const FIRST: &[u8] = b"Keep one decision per change.\n";
const CORRECTION: &[u8] = b"Keep one review per change.\n";
const CORRECTED: &[u8] = b"The goal's documents moved to ";

fn config(seed: u64) -> engine::Config {
    let mut config = super::questioning_config(seed);
    config.core.defaults.charters[0].policy.modify = true;
    // The fixture starts the goal through the chat request; give it a finite report contract.
    let flags = &mut config.core.defaults.templates[0].flags;
    flags.ended_by = super::tasks::EndedBy::Result;
    flags.conversation = false;
    config.core.defaults.workers =
        Box::new([two_workers::worker(1, b"designer-worker"), two_workers::worker(2, b"producer-worker")]);
    config
}

fn limits(limits: &mut engine::Limits) {
    two_workers::limits(limits);
    limits.loads.loads = 3;
}

fn script(turns: impl Into<Box<[Turn]>>) -> Script {
    Script { cue: Box::default(), turns: turns.into() }
}

fn await_state(world: &mut World, description: &str, predicate: impl Fn(&World) -> bool) {
    for _ in 0..super::STEPS {
        if predicate(world) {
            return;
        }
        world.tick();
    }
    panic!("{description}: {:?}", world.observed);
}

fn report(world: &World, task: u64) -> Option<&forge::Documents> {
    let key = Key::Forge(forge::Key::Documents { work: task });
    let Some(Record::Forge { row }) = world.store.rows.get(&key) else { return None };
    let forge::Stored::Documents(documents) = row.as_ref() else { panic!("documents record") };
    Some(documents)
}

fn end(world: &mut World, task: u64, path: &[u8], content: &[u8]) {
    let documents = report(world, task).expect("saved documents").clone();
    world.close_numbered_chat(task, [81; 16]);
    let key = Key::Forge(forge::Key::KeptDocuments { work: task });
    let Some(Record::Forge { row }) = world.store.rows.get(&key) else { panic!("release kept the documents") };
    let forge::Stored::KeptDocuments(kept) = row.as_ref() else { panic!("kept row") };
    assert_eq!(Some(kept.commit), documents.head);
    let forge::KeptState::Kept { files, left } = &kept.state else { panic!("release read the kept documents") };
    assert_eq!(*left, 0);
    let [file] = files.as_ref() else { panic!("one kept document") };
    assert_eq!((file.name.as_ref(), file.bytes.as_ref()), (path, content));
    assert_eq!(
        world.forge.api(REMOTE, 1, fake::Op::Read(fake::Read::Ref { name: documents.reference })),
        Ok(fake::Answer::Commit(skein_fake_forge_domain::commit_count(&kept.commit).expect("fake commit"))),
        "release did not delete the documents ref"
    );
}

fn write(path: &str, text: &[u8]) -> Turn {
    let args = serde_json::json!({ "path": path, "content": std::str::from_utf8(text).unwrap() });
    call(b"write", &serde_json::to_vec(&args).unwrap())
}

fn deliver() -> Turn {
    call(b"deliver", br#"{"fields":{"title":"Revision","body":"Keep this version."}}"#)
}

fn say(world: &mut World, task: u64, key: u8) {
    world.act(
        parties::Ask::Say { task: parties::Task::Number(task), words: b"Continue".as_slice().into(), release: None },
        [key; 16],
    );
}

/// A successful read tool result holding these bytes: the fake model's prompt shows a tool output as its debug text.
fn read_result(lane: &Lane, words: &[u8]) -> bool {
    let shown = format!("{words:?}").into_bytes();
    lane.process.agent().prompts().iter().flat_map(|prompt| &prompt.messages).flat_map(|message| &message.parts).any(|part|
        matches!(part, Part::ToolOutput { output, is_error: false, .. } if output.windows(shown.len()).any(|bytes| bytes == shown)))
}

/// The lane that served a task's latest attempt.
fn latest(world: &World, task: u64) -> &Lane {
    let served = world.lanes.iter().filter(|lane| lane.assignment.as_ref().is_some_and(|run| run.task == task));
    served.max_by_key(|lane| lane.assignment.as_ref().map(|run| run.attempt)).expect("a lane served the task")
}

fn goal_documents() {
    const PATH: &str = "/documents/contracts.md";
    let designer = script(vec![
        write(PATH, FIRST),
        deliver(),
        call(b"change", br#"{"words":"Implement the design","landing":"goal","questions":"up"}"#),
        call(b"wait", b"{}"),
        // The coordinator's wake: the same task's next run corrects the documents it read.
        call(b"read", br#"{"path":"/documents/contracts.md"}"#),
        write(PATH, CORRECTION),
        deliver(),
        call(b"wait", b"{}"),
        // The change's end wakes it again; each wake parks it once more.
        call(b"wait", b"{}"),
        call(b"wait", b"{}"),
        call(b"wait", b"{}"),
    ]);
    let read = call(b"read", br#"{"path":"/documents/contracts.md"}"#);
    // The news wakes the first wait; the second parks the run.
    let reader = script(vec![
        read.clone(),
        call(b"wait", b"{}"),
        call(b"wait", b"{}"),
        // The next run reads the corrected snapshot.
        read,
        write("implementation.md", b"One review implemented.\n"),
        call(b"finish", br#"{"title":"Implement the design","body":"The correction is in place."}"#),
    ]);
    let seed = 926;
    let mut world = World::configured_limits(seed, designer, true, config, limits);
    world.goal_branch = true;
    world.lanes[0].process.held_query = Some(4);
    world.lanes.push(Lane::new(Token::new(8), 1, seed, reader, world.lanes[0].worker_env.limits.clone(), Box::new([])));
    world.lanes[1].process.held_query = Some(2);
    await_state(&mut world, "designer and producer reached their holds", |world| {
        world.lanes.iter().all(|lane| lane.process.model_held())
    });
    let goal = world.assignment().task;
    let first = report(&world, goal).expect("the designer's delivery saved the documents").head;
    let producer_run = world.lanes[1].assignment.clone().expect("producer assignment");
    let producer = producer_run.task;
    let reading = producer_run.workspace.documents.as_ref().expect("producer's read-only workspace item");
    assert_eq!(reading.start, first);
    assert!(!reading.writable && read_result(&world.lanes[1], FIRST));

    world.lanes[0].process.release_model();
    await_state(&mut world, "designer parked", |world| {
        world.lanes[0].process.answered.is_some() && world.observed.answers == 1
    });
    say(&mut world, goal, 82);
    await_state(&mut world, "the running producer received correction news", |world| {
        world.observed.messages.iter().any(|(_, words)| words.starts_with(CORRECTED))
    });
    let corrected = report(&world, goal).expect("corrected head").head;
    assert_ne!(corrected, first);
    assert_eq!(world.lanes[1].assignment.as_ref().unwrap().attempt, producer_run.attempt);
    assert!(world.lanes[1].process.model_held(), "the reader is still in the first attempt");
    assert!(read_result(&world.lanes[1], FIRST), "the first run read the first version");

    world.lanes[1].process.release_model();
    // The unread news wakes the parked producer: its next run starts at the corrected head, in either lane.
    await_state(&mut world, "producer finished the next run", |world| {
        let lane = latest(world, producer);
        lane.assignment.as_ref().is_some_and(|run| run.attempt > producer_run.attempt)
            && lane.process.answered.is_some()
    });
    let lane = latest(&world, producer);
    let resumed = lane.assignment.as_ref().expect("next attempt");
    assert_eq!(resumed.workspace.documents.as_ref().expect("corrected snapshot").start, corrected);
    assert!(!resumed.workspace.documents.as_ref().unwrap().writable);
    assert!(read_result(lane, CORRECTION));
    end(&mut world, goal, b"contracts.md", CORRECTION);
}

#[test]
fn a_design_correction_reaches_the_running_change_and_the_goals_documents_are_kept() {
    goal_documents();
}
