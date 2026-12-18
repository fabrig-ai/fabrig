use jig_client_kit::harness::{ClientId, Until, World};
use skein_fake_person::{Find, Step};
use skein_world::domain::Verdict;
use temper_client_tools::jig::Printed;
use temper_client_world::{app::Temper, fixtures, front::Joint};

// The agent's tools against the real engine's wire: the three stories where the tools' reading of what the engine
// answers (a wait's status, a read's cursor, a closed conversation) is the point. The rest of what an agent does
// is the tools' own (`temper-client-tools`) or the engine's (`temper-engine-kit-world`).

fn call(world: &mut World<Temper, Joint>, agent: ClientId, words: &[&[u8]]) -> Printed {
    let number = fixtures::give(world, agent, words);
    fixtures::answered(world, agent, number)
}

fn start_chat(world: &mut World<Temper, Joint>, agent: ClientId) -> Printed {
    call(
        world,
        agent,
        &[b"chat", b"start", b"--template", b"ask-temper", b"--project", b"1", b"--key", b"hello", b"Hello"],
    )
}

fn wait_for_reply(world: &mut World<Temper, Joint>, agent: ClientId, task: u64) -> Printed {
    let waiting = begin_reply_wait(world, agent, task);
    fixtures::answered(world, agent, waiting)
}

fn begin_reply_wait(world: &mut World<Temper, Joint>, agent: ClientId, task: u64) -> u32 {
    fixtures::give(world, agent, &[b"task", b"show", task.to_string().as_bytes(), b"--until", b"replied"])
}

/// temper/docs/design/client/ctl/tools-waiting.md, 1: a parked status does not answer untaken words.
#[test]
fn a_reply_wait_ignores_the_previous_reply_after_resuming() {
    use jig_domain_host::{AgentActivity, LinkUp};
    use skein_lib::Token;
    use temper_engine_domain::Parts;
    use temper_engine_domain_world::protocol;

    // The open-chat fixture's worker is on channel 7.
    const WORKER: Token = Token::new(7);
    const FOLLOW_UP: &[u8] = b"And the tests?";
    let mut world = fixtures::open_world(fixtures::SEED);
    let agent = fixtures::agent(&mut world);
    world.front().reply_at_once(b"The change is ready.");
    let task = fixtures::done_task(&start_chat(&mut world, agent));
    wait_for_reply(&mut world, agent, task);

    call(&mut world, agent, &[b"task", b"message", task.to_string().as_bytes(), FOLLOW_UP, b"--key", b"more"]);
    let attempt = world.front().hosted_attempt(task).expect("the follow-up resumed the chat");
    // The live run has not reported work on the words yet. Its status is still parked.
    world.front().engine.send(protocol::up(
        WORKER,
        LinkUp::Activity {
            run: Token::new(task),
            attempt: Token::new(attempt),
            activity: AgentActivity::Phase(jig_domain_link::Phase::Waiting),
        },
        Parts::none(),
    ));
    // A separate client starts the wait with no state from the message call.
    let reader = fixtures::agent(&mut world);
    let waiting = begin_reply_wait(&mut world, reader, task);
    world.run(Until::Done);
    assert!(world.root(reader).agent().printed(waiting).is_none(), "untaken follow-up words keep the wait open");

    world.front().asking_reply(task, b"The tests passed.");
    let reply = fixtures::answered(&mut world, reader, waiting);
    assert_eq!(reply.status, 0, "{reply:?}");
    assert!(reply.stdout.ends_with(b"met\n"), "{reply:?}");
}

/// temper/docs/design/client/ctl/testing.md, 2: activity's cursor bounds a chat read.
#[test]
fn an_activity_cursor_reads_the_first_reply_without_the_second() {
    const FIRST: &[u8] = b"The first QA reply is complete.";
    const SECOND: &[u8] = b"The queued QA words were answered.";
    let mut world = fixtures::open_world(fixtures::SEED);
    let agent = fixtures::agent(&mut world);
    world.front().reply_at_once(FIRST);
    let started = start_chat(&mut world, agent);
    let task = fixtures::done_task(&started);
    let first = wait_for_reply(&mut world, agent, task);
    assert_eq!(first.status, 0, "{first:?}");
    assert!(first.stdout.ends_with(b"met\n"), "{first:?}");
    world.front().reply_at_once(SECOND);
    let sent = call(
        &mut world,
        agent,
        &[b"task", b"message", task.to_string().as_bytes(), b"These are the queued QA words.", b"--key", b"more"],
    );
    assert_eq!(sent.status, 0, "{sent:?}");
    let second = wait_for_reply(&mut world, agent, task);
    assert_eq!(second.status, 0, "{second:?}");
    assert!(second.stdout.ends_with(b"met\n"), "{second:?}");
    let task = task.to_string();
    let activity = call(&mut world, agent, &[b"task", b"activity", task.as_bytes(), b"--json"]);
    assert_eq!(activity.status, 0, "{activity:?}");
    let page: serde_json::Value = serde_json::from_slice(&activity.stdout).expect("activity JSON");
    let cursor = page["before"]["value"].as_str().unwrap_or_else(|| panic!("activity's older-page cursor: {page}"));
    // Activity's smaller page gives an overlapping chat read, not chat show's continuation.
    let older = call(&mut world, agent, &[b"chat", b"show", task.as_bytes(), b"--before", cursor.as_bytes()]);
    assert_eq!(older.status, 0, "{older:?}");
    assert_eq!(older.stdout.windows(FIRST.len()).filter(|bytes| *bytes == FIRST).count(), 1, "{older:?}");
    assert_eq!(older.stdout.windows(SECOND.len()).filter(|bytes| *bytes == SECOND).count(), 0, "{older:?}");
    let latest = call(&mut world, agent, &[b"chat", b"show", task.as_bytes()]);
    assert_eq!(latest.status, 0, "{latest:?}");
    for reply in [FIRST, SECOND] {
        assert_eq!(latest.stdout.windows(reply.len()).filter(|bytes| *bytes == reply).count(), 1, "{latest:?}");
    }
}

const CLOSING_QUESTION: &[u8] = b"Close this running conversation";
const CLOSING_PREFIX: &[u8] = b"An uncommitted reply";
const CLOSING_COMMITTED: &[u8] = b"The committed conversation before closing";

fn chat_with_a_turn_in_flight() -> (World<Temper, Joint>, u64) {
    use temper_engine_domain as engine;
    let mut world = fixtures::open_world(fixtures::SEED);
    let task = fixtures::chat(world.front(), CLOSING_QUESTION);
    let attempt = world.front().engine.task(task).expect("running chat").attempt;
    let mut turn = temper_worker_domain_world::protocol::session_turn(1, 0, CLOSING_COMMITTED.len(), true);
    turn.messages[0].content =
        Box::new([smith_domain_session::llm::Block::Text { text: CLOSING_COMMITTED.into(), replay: None }]);
    let body = smith_protocol_channel::encode_turn(
        &turn,
        &smith_transcript::CEILINGS,
        &temper_worker_domain_world::protocol::endpoints(),
    )
    .expect("committed reply encodes");
    world.front().engine.send(temper_engine_domain_world::protocol::turn(
        skein_lib::Token::new(7),
        task,
        attempt,
        1,
        0,
        None,
        &body,
    ));
    world.front().engine.settle();
    world.front().engine.send(temper_engine_domain_world::protocol::up(
        skein_lib::Token::new(7),
        jig_domain_host::LinkUp::Piece {
            run: skein_lib::Token::new(task),
            attempt: skein_lib::Token::new(attempt),
            piece: jig_domain_host::Piece {
                turn: 2,
                retry: 0,
                kind: jig_domain_host::LiveKind::Text,
                offset: 0,
                bytes: CLOSING_PREFIX.into(),
            },
        },
        engine::Parts::none(),
    ));
    world.front().engine.settle();
    (world, task)
}

// temper/docs/design/client/ctl/README.md, 4; client/pages/README.md and client/root.md, 1.6.
#[test]
fn closing_during_a_turn_keeps_the_cancelled_conversation_readable() {
    use jig_domain_tasks as tasks;
    use skein_lib::Duration;
    use skein_ui::Role;
    use temper_engine_domain as engine;

    const REASON: &[u8] = b"Close this chat during its turn";
    const IN_FLIGHT_AND_ONE_CLOSING: u64 = 2;
    let (mut world, task) = chat_with_a_turn_in_flight();
    let person = world.client(fixtures::PARTY, fixtures::chat_page(task));
    world.person(person, vec![Step::See { find: Find::text(CLOSING_PREFIX), within: fixtures::WITHIN }]);
    assert_eq!(world.run(Until::Done).verdict, Verdict::Passed);
    let in_flight = world.front().engine.task(task).expect("running chat").attempt;
    let agent = fixtures::agent(&mut world);
    let closed = call(
        &mut world,
        agent,
        &[b"chat", b"close", task.to_string().as_bytes(), b"--reason", REASON, b"--key", b"close-running"],
    );
    assert_eq!(closed.status, 0, "{closed:?}");
    let grace =
        world.front().engine.task(task).expect("chat finishing its turn").grace.as_ref().expect("finish grace").until;
    let settled_by =
        skein_lib::Time::from_nanos(grace.as_nanos()).saturating_add(world.front().engine.env.limits.fleet.grace);
    let waiting =
        fixtures::give(&mut world, agent, &[b"task", b"show", task.to_string().as_bytes(), b"--until", b"ended"]);
    assert_eq!(world.run(Until::Time(settled_by)).verdict, Verdict::Passed);
    let ended = fixtures::answered(&mut world, agent, waiting);
    assert_eq!(ended.status, 0, "{ended:?}");
    assert!(world.now() <= settled_by.saturating_add(fixtures::WITHIN), "closing settles within its configured graces");
    let key = engine::Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(task)));
    let Some(engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)))) =
        world.front().engine.store.rows.get(&key)
    else {
        panic!("the cancelled conversation is retained");
    };
    assert!(
        matches!(&row.phase, tasks::Phase::Ended(tasks::Ending::Cancelled { by: tasks::Party::Person(fixtures::PARTY), reason, result: None, .. }) if reason.as_ref() == REASON),
        "{:?}",
        row.phase
    );
    assert!(row.attempt < in_flight + IN_FLIGHT_AND_ONE_CLOSING, "at most one closing run");
    assert!(world.front().engine.task(task).is_none());
    assert_eq!(world.front().runs_answered, 0, "uncommitted text is no completed result");

    let conversation = call(&mut world, agent, &[b"chat", b"show", task.to_string().as_bytes()]);
    assert_eq!(conversation.status, 0, "{conversation:?}");
    let text = std::str::from_utf8(&conversation.stdout).expect("conversation UTF-8");
    assert!(text.contains(std::str::from_utf8(CLOSING_COMMITTED).expect("committed UTF-8")), "{text}");
    assert!(
        !text.contains(std::str::from_utf8(CLOSING_PREFIX).expect("prefix UTF-8")),
        "provisional text is not committed: {text}"
    );
    world.go(person, fixtures::chat_page(task));
    world.person(
        person,
        vec![
            Step::See { find: Find::text(CLOSING_QUESTION), within: fixtures::WITHIN },
            Step::Gone { find: Find::named(Role::TextArea, b"Message"), within: fixtures::WITHIN },
        ],
    );
    assert_eq!(world.run(Until::Done).verdict, Verdict::Passed);
    let until = world.now().saturating_add(Duration::from_millis(100));
    assert_eq!(world.run(Until::Time(until)).verdict, Verdict::Passed);
    assert!(world.front().engine.task(task).is_none(), "reading does not restart closing work");
}
