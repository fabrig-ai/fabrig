use jig_core_world::world::Setup;
use jig_core_world::world::World;
use jig_domain_core as core;
use jig_domain_core::engine::host::Hosting;
use jig_domain_core::test_access;
use jig_domain_link::{Form, Hello, Scheme};
use jig_domain_link::{JobBound, JobKind};
use jig_domain_tasks as tasks;
use jig_test_domain as root;
use skein_lib::{ReplyTo, Token};

fn activity(world: &World) -> Vec<tasks::Line> {
    world
        .store
        .rows
        .values()
        .filter_map(|row| {
            if let root::Record::Core(core::Record::Tasks(tasks::Stored::Activity(row))) = row {
                Some(row.line.clone())
            } else {
                None
            }
        })
        .collect()
}

fn a_chat_answers_parks_and_resumes() {
    let mut world = World::new(Setup { seed: 101, ..Setup::default() });
    assert!(matches!(activity(&world).last(), Some(tasks::Line::RunBegan { fresh: None, .. })));
    let first = world.assigned.as_ref().expect("chat assigned").attempt;
    world.turn(1, 3, None, b"first opaque turn");
    world.park_for_message(3);
    let parked = world.store.applied;
    world.park_for_message(3);
    assert_eq!(world.store.applied, parked, "duplicate terminal changes nothing");
    let read = world.say(71);
    let second = world.assigned.as_ref().expect("woken chat");
    assert!(second.attempt > first);
    assert_eq!(second.transcript.as_ref(), [Box::<[u8]>::from(&b"first opaque turn"[..])]);
    world.turn(1, 2, Some(read), b"second opaque turn");
    assert!(world.store.rows.values().any(|row| matches!(row, root::Record::Core(core::Record::Core(core::CoreRecord::Turn(turn))) if turn.transcript.as_ref()==b"second opaque turn")), "{:?}", world.trace);
    world.park_for_message(2);
    world.say(72);
    let third = world.assigned.as_ref().expect("chat resumes across attempts");
    assert!(third.transcript.len() == 2, "{:?}", world.trace);
    assert_eq!(
        third.transcript.as_ref(),
        [Box::<[u8]>::from(&b"first opaque turn"[..]), Box::<[u8]>::from(&b"second opaque turn"[..])]
    );
    let task = third.task;
    assert!(matches!(activity(&world).last(), Some(tasks::Line::RunBegan { resumed: true, fresh: None, .. })));
    assert_eq!(world.spent(), 5, "each attempt's accepted spend is charged once");
    crate::parking::finish_and_close(&mut world, 0, b"done", 59);
    assert!(world.store.rows.contains_key(&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(task)))));
}

fn a_turn_admits_its_read_fence_and_spend_together_and_duplicates_change_nothing() {
    let mut world = World::new(Setup { seed: 102, ..Setup::default() });
    let message = world.say(73);
    let rows = world.store.rows.clone();
    let commits = world.store.applied;
    world.turn(1, 5, Some(message + 1), b"invalid offered read");
    assert_eq!(world.store.rows, rows, "an unoffered read cannot charge or take words");
    assert_eq!(world.store.applied, commits);
    world.turn(1, 5, Some(message), b"valid turn");
    assert_eq!(world.spent(), 5);
    let rows = world.store.rows.clone();
    let commits = world.store.applied;
    world.turn(1, 5, Some(message), b"valid turn");
    assert_eq!(world.store.rows, rows, "duplicate accepted turn preserves the exact proof and transcript");
    assert_eq!(world.store.applied, commits);
}

fn settled_delivery_evidence_survives_restart_and_resume_until_a_turn_carries_it() {
    let mut world = World::new(Setup { seed: 103, ..Setup::default() });
    world.turn(1, 1, None, b"turn");
    let right = world.host_call(b"call-name", b"deliver", b"opaque-input", true);
    let key = world.call_key(2);
    assert_eq!(world.host_calls[0].3.name.as_ref(), b"call-name");
    assert_eq!(world.host_calls[0].3.tool.as_ref(), b"deliver");
    assert_eq!(world.host_calls[0].3.input.as_ref(), b"opaque-input");
    assert!(world.host_calls[0].3.writes);
    world.send(root::Event::Engine(core::Event::Hosting(core::engine::host::Hosting::Decided {
        to: ReplyTo::new(right),
        key,
        part: core::CallPart::Unavailable,
    })));
    let evidence = Box::<[u8]>::from(&b"\x01opaque delivery evidence\x00"[..]);
    let settled = core::SettledCall {
        serial: 0,
        tool: b"deliver".as_slice().into(),
        answer: core::SettledAnswer::Delivery { outcome: core::DeliveryOutcome::Delivered, evidence: evidence.clone() },
    };
    world.send(root::Event::Engine(core::Event::Hosting(Hosting::Rendered {
        to: ReplyTo::new(right),
        key,
        call: settled,
    })));
    assert_eq!(world.host_answers.len(), 1);
    let saved = world.host_answers[0].1.clone();
    assert_ne!(saved.serial, 0);
    world.park_for_message(1);
    world.restart(103, false);
    world.send(root::Event::Engine(jig_domain_core::Event::Host(
        jig_domain_core::engine::host::Channel(Token::new(7)),
        jig_domain_core::engine::host::In::Hello {
            worker: 0,
            hello: Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::default(),
                bounds: jig_test_profile::fixtures::bounds(),
                stop_bound: skein_lib::Duration::from_millis(100),
                slots: 1,
                workstreams: Box::new([]),
                hosting: Box::new([]),
            },
        },
    )));
    world.grant_account(1);
    let read = world.say(74);
    assert!(!world.assigned.as_ref().expect("resumed chat").answered.is_empty(), "{:?}", world.trace);
    assert_eq!(world.assigned.as_ref().expect("resumed chat").answered.as_ref(), [core::Settled { key, call: saved }]);
    world.turn(1, 1, Some(read), b"answers carried by this turn");
    assert!(!world.store.rows.contains_key(&root::Key::Core(core::Key::Core(core::CoreKey::Call(key)))));
    world.park_for_message(1);
    world.say(75);
    assert!(world.assigned.as_ref().expect("resumed again").answered.is_empty());
}

fn a_chat_past_the_resume_limit_starts_fresh() {
    let mut world = World::new(Setup { seed: 104, ..Setup::default() });
    world.turn(1, 1, None, &[b'a'; 200]);
    world.turn(2, 2, None, &[b'b'; 100]);
    world.park_for_message(2);
    world.say(76);
    assert!(world.assigned.as_ref().expect("fresh chat").transcript.is_empty());
    assert!(matches!(
        activity(&world).last(),
        Some(tasks::Line::RunBegan { resumed: false, fresh: Some(tasks::Fresh::Limit), .. })
    ));
}

// The reference root asks resume_bytes (256), below the store page bound.
const WINDOW_ROOM: usize = 256;
// Fixed turn metadata with read=None, plus the 12-byte frame wrapper.
const WINDOW_FRAME_FIELDS: usize = 56;
// A protocol rendering need not retain opaque replay bytes; ten text bytes per turn
// leaves both neighbours and the cut marker within the fixture's 128-byte tail.
fn window_text(body: &[u8]) -> Option<Box<[u8]>> {
    Some(body.get(..10)?.into())
}

fn window_page_case(seed: u64, bodies: &[&[u8]], resume: bool, tail: Option<&[u8]>) {
    let mut world = World::new(Setup { seed, ..Setup::default() });
    world.store.transcript_text(window_text);
    let task = world.assigned.as_ref().expect("chat assigned").task;
    for (index, body) in bodies.iter().enumerate() {
        world.turn(u32::try_from(index + 1).expect("fixture turn number"), 0, None, body);
    }
    world.park_for_message(0);
    let tries = jig_core_world::fixtures::live_row(&world, task).tries();
    let refusals = jig_core_world::fixtures::live_row(&world, task).run().expect("hosted fixture").refusals;
    let assignments = world.assignments.len();
    world.say(91);
    assert_eq!(world.domain.take_brief_failure(), None, "a turn's size must not fail its brief");
    assert_eq!(jig_core_world::fixtures::live_row(&world, task).tries(), tries);
    assert_eq!(jig_core_world::fixtures::live_row(&world, task).run().expect("hosted fixture").refusals, refusals);
    assert_eq!(world.assignments.len(), assignments + 1, "assigned without retry_due");
    let assignment = world.assigned.as_ref().expect("woken chat assigned at once");
    assert_eq!(assignment.run.policy.resume, resume);
    let expected: Vec<Box<[u8]>> = if resume { bodies.iter().map(|body| Box::from(*body)).collect() } else { vec![] };
    assert_eq!(assignment.transcript.as_ref(), expected);
    assert_eq!(run_helpers::tail(&world), tail);
}

fn a_window_turn_charging_exactly_the_room_resumes_whole() {
    window_page_case(171, &[&[b'a'; WINDOW_ROOM - WINDOW_FRAME_FIELDS]], true, None);
}

fn a_window_turn_just_past_the_room_starts_fresh_with_a_marker() {
    window_page_case(
        173,
        &[&[b'a'; WINDOW_ROOM - WINDOW_FRAME_FIELDS + 1]],
        false,
        Some(b"[a turn too large to load]\n"),
    );
}

fn a_large_tool_turn_keeps_its_place_between_other_texts() {
    window_page_case(
        174,
        &[&[b'a'; 100], &[b'b'; 4096], &[b'c'; 50]],
        false,
        Some(b"aaaaaaaaaa[a turn too large to load]\ncccccccccc"),
    );
}

fn transcript_engine(window: (u64, u32)) -> core::engine::Engine {
    let limits = jig_test_profile::limits().engine;
    let config = jig_test_profile::config(105).core;
    let mut engine = jig_test_profile::new_engine(config, &limits).expect("fixture core configuration");
    let core = test_access::core_mut(&mut engine);
    core.begin_transcript(1, 3, None);
    core.runs.transcript_mut(1).expect("begun transcript").window = Some(window);
    engine
}

fn stored_turn(attempt: u64, turn: u32, body: &[u8]) -> core::TurnRecord {
    core::TurnRecord {
        opens_window: true,
        task: 1,
        attempt,
        turn,
        spent: 0,
        read: None,
        at: skein_lib::Wall::EPOCH,
        transcript: body.into(),
    }
}

fn loaded_transcript_pages_reject_repeated_and_reversed_turns() {
    let mut engine = transcript_engine((2, 2));
    let core = test_access::core_mut(&mut engine);
    assert!(!core.append_transcript(1, stored_turn(2, 1, b"before window"), None));
    assert!(core.append_transcript(1, stored_turn(2, 2, b"turn"), None));
    assert!(!core.append_transcript(1, stored_turn(2, 2, b"turn"), None));
    assert!(!core.append_transcript(1, stored_turn(1, 2, b"old"), None));
    assert_eq!(test_access::core(&engine).runs.transcript(1).expect("loaded transcript").bytes, 8);
}

fn a_chat_resumed_after_a_compaction_is_sent_only_its_window() {
    let mut world = World::new(Setup { seed: 115, ..Setup::default() });
    world.turn(1, 1, None, &[b'a'; 200]);
    park_chat(&mut world, 1);
    world.say(86);
    world.window_turn(1, 1, None, b"compacted window");
    world.turn(2, 2, None, b"window continuation");
    park_chat(&mut world, 2);
    world.say(87);
    assert_eq!(
        world.assigned.as_ref().expect("resumed compacted chat").transcript.as_ref(),
        [Box::<[u8]>::from(&b"compacted window"[..]), Box::<[u8]>::from(&b"window continuation"[..])]
    );
}

fn a_window_past_the_resume_limit_starts_fresh_with_its_tail() {
    let mut world = World::new(Setup { seed: 116, ..Setup::default() });
    world.turn(1, 1, None, b"earlier window");
    world.window_turn(2, 2, None, &[b'b'; 200]);
    park_chat(&mut world, 2);
    world.say(88);
    world.turn(1, 1, None, &[b'c'; 100]);
    park_chat(&mut world, 1);
    world.say(90);
    let fresh = world.assigned.as_ref().expect("fresh chat");
    assert!(!fresh.run.policy.resume);
    assert!(fresh.transcript.is_empty());
    let mut engine = transcript_engine((2, 2));
    let core = test_access::core_mut(&mut engine);
    assert!(core.append_transcript(1, stored_turn(2, 2, &[b'b'; 200]), Some(Box::from(&[b'b'; 200][..]))));
    assert!(core.append_transcript(1, stored_turn(3, 1, &[b'c'; 100]), Some(Box::from(&[b'c'; 100][..]))));
    let tail = core::read_brief_part(
        test_access::core(&engine),
        core::BriefTextLimits { parts: 2, read_bytes: 128, brief_bytes: 256 },
        1,
        core::BriefPart::TranscriptTail,
    )
    .expect("window tail");
    assert_eq!(tail.as_ref(), [b'c'; 100]);
}

use crate::run_helpers;

fn an_unusable_transcript_fails_transient_and_the_next_conversation_starts_fresh() {
    let mut world = World::new(Setup { seed: 106, ..Setup::default() });
    world.turn(1, 1, None, b"unusable bytes");
    world.park_for_message(1);
    let read = world.say(77);
    assert_eq!(world.assigned.as_ref().expect("resumed attempt").transcript.len(), 1);
    host_ending(&mut world, transcript_failure(), 0);
    world.retry_due();
    let fresh = world.assigned.as_ref().expect("fresh retry");
    assert!(!fresh.run.policy.resume);
    assert!(fresh.transcript.is_empty());
    world.turn(1, 1, Some(read), b"fresh conversation");
    world.park_for_message(1);
    world.say(78);
    assert_eq!(
        world.assigned.as_ref().expect("resumed usable conversation").transcript.as_ref(),
        [Box::<[u8]>::from(&b"fresh conversation"[..])]
    );
}

fn settled_answers_resume_in_commit_order_and_a_replay_preserves_exact_bytes() {
    let mut world = World::new(Setup { seed: 107, ..Setup::default() });
    for (completion, name) in [(4, &b"first"[..]), (2, &b"second"[..])] {
        let before = world.host_calls.len();
        world.send_host_call(completion, name, b"read", b"{}", false);
        assert_eq!(world.host_calls.len(), before + 1, "the fresh call reaches its handler");
        let right = world.host_calls[before].0;
        let key = world.call_key(completion);
        world.send(root::Event::Engine(core::Event::Hosting(core::engine::host::Hosting::Decided {
            to: ReplyTo::new(right),
            key,
            part: core::CallPart::Unavailable,
        })));
        world.send(root::Event::Engine(core::Event::Hosting(Hosting::Rendered {
            to: ReplyTo::new(right),
            key,
            call: core::SettledCall {
                serial: 0,
                tool: b"read".as_slice().into(),
                answer: core::SettledAnswer::Host { error: true, body: b"exact original".as_slice().into() },
            },
        })));
    }
    let first = world.host_answers[0].1.clone();
    let key = world.call_key(4);
    let before = world.store.applied;
    let calls = world.host_calls.len();
    let answers = world.host_answers.len();
    world.send_host_call(key.completion, b"first", b"read", b"{}", false);
    assert_eq!(world.host_calls.len(), calls, "a settled call is not asked again");
    assert_eq!(world.host_answers.len(), answers + 1, "the replay gets a new relay");
    assert_eq!(world.host_answers.last().expect("replayed answer").1, first);
    assert_eq!(world.store.applied, before);
    world.park_for_message(0);
    world.say(79);
    let answers = &world.assigned.as_ref().expect("resumed answers").answered;
    assert_eq!(answers.len(), 2);
    assert_eq!(answers[0].key, key);
    assert_eq!(answers[1].key, core::CallKey { completion: 2, ..key });
    assert!(answers[0].call.serial < answers[1].call.serial);
}

#[test]
fn start_messages_survive_a_loss_before_the_first_turn_oldest_first() {
    let mut world = World::new(Setup { seed: 120, ..Setup::default() });
    world.park_for_message(0);
    world.say(91);
    world.say(92);
    world.end(tasks::End::Failed(tasks::Class::Lost), 0);
    world.retry_due();
    let first = world.assigned.as_ref().expect("start with waiting messages").messages.clone();
    assert_eq!(first.len(), 2);
    assert!(first[0].number < first[1].number);
    world.end(tasks::End::Failed(tasks::Class::Lost), 0);
    world.retry_due();
    assert_eq!(world.assigned.as_ref().expect("retry carries unread start").messages, first);
}

fn a_woken_chats_start_carries_its_waiting_words_oldest_first() {
    let mut world = World::new(Setup { seed: 141, ..Setup::default() });
    let first = world.say(84);
    let second = world.say(85);
    park_chat(&mut world, 0);
    let messages = &world.assigned.as_ref().expect("woken chat").messages;
    assert_eq!(messages.iter().map(|word| word.number).collect::<Vec<_>>(), [first, second]);
    assert_eq!(messages[0].words.as_ref(), [84]);
    assert_eq!(messages[1].words.as_ref(), [85]);
}

fn a_start_carries_at_most_the_runs_inbox() {
    let (config, mut limits) = jig_core_world::world::fixture(142, false);
    limits.engine.tasks.run_inbox = 1;
    let mut world = World::new(Setup { seed: 142, configuration: Some(config), limits, ..Setup::default() });
    let first = world.say(86);
    let second = world.say(87);
    park_chat(&mut world, 0);
    let assigned = world.assigned.as_ref().expect("woken chat");
    assert_eq!(assigned.messages.iter().map(|word| word.number).collect::<Vec<_>>(), [first]);
    let key = root::Key::Core(core::Key::Core(core::CoreKey::RunProof(assigned.task)));
    let root::Record::Core(core::Record::Core(core::CoreRecord::RunProof(proof))) = &world.store.rows[&key] else {
        panic!("durable claim proof")
    };
    assert_eq!(proof.offered, Some(first));
    assert!(world.store.rows.values().any(|row| matches!(row,
        root::Record::Core(core::Record::Tasks(tasks::Stored::Live(task)))
        if task.inbox.iter().any(|word| word.number == second))));
}

fn relays_wait_while_the_runs_inbox_is_full() {
    let (config, mut limits) = jig_core_world::world::fixture(143, false);
    limits.engine.tasks.run_inbox = 1;
    let mut world = World::new(Setup { seed: 143, configuration: Some(config), limits, ..Setup::default() });
    let first = world.say(88);
    let second = world.say(89);
    assert_eq!(world.inbound.iter().map(|word| word.number).collect::<Vec<_>>(), [first]);
    world.turn(1, 1, Some(first), b"reads the first words");
    assert_eq!(world.inbound.iter().map(|word| word.number).collect::<Vec<_>>(), [first, second]);
}

fn a_run_reading_nothing_is_relayed_nothing_more() {
    let (config, mut limits) = jig_core_world::world::fixture(144, false);
    limits.engine.tasks.run_inbox = 1;
    let mut world = World::new(Setup { seed: 144, configuration: Some(config), limits, ..Setup::default() });
    let first = world.say(90);
    world.say(91);
    world.turn(1, 1, None, b"reads no message");
    assert_eq!(world.inbound.iter().map(|word| word.number).collect::<Vec<_>>(), [first]);
}

fn answer_with_messages(world: &mut World, read: Option<u64>, refused: &[u64]) {
    let assignment = world.assigned.as_ref().expect("assigned chat");
    world.send(root::Event::Answer {
        channel: Token::new(7),
        task: assignment.task,
        attempt: assignment.attempt,
        cumulative: 1,
        end: tasks::End::Parked,
        read,
        refused: refused.into(),
    });
}

fn recorded_terminal_ends(world: &World) -> impl Iterator<Item = &tasks::End> {
    world.store.rows.values().filter_map(|row| {
        let root::Record::Core(core::Record::Core(core::CoreRecord::RunProof(proof))) = row else {
            return None;
        };
        proof.terminal.as_ref().map(|terminal| &terminal.end)
    })
}

fn invalid_answer_recorded(world: &World) -> bool {
    recorded_terminal_ends(world).any(|end| {
        matches!(
            end,
            tasks::End::FailedWithReason { class: tasks::Class::Invalid, reason }
                if reason.as_ref() == b"it read a message it was never offered"
        )
    })
}

fn an_answer_whose_fence_passes_its_last_turn_fails_invalid() {
    let mut world = World::new(Setup { seed: 145, ..Setup::default() });
    let first = world.say(92);
    world.turn(1, 1, Some(first), b"reads the first words");
    let second = world.say(93);
    answer_with_messages(&mut world, Some(second), &[]);
    assert!(
        invalid_answer_recorded(&world),
        "trace: {:?}; recorded terminal ends: {:?}",
        world.trace,
        recorded_terminal_ends(&world).collect::<Vec<_>>()
    );
}

fn an_answer_refusing_an_unoffered_word_fails_invalid() {
    let mut world = World::new(Setup { seed: 146, ..Setup::default() });
    world.turn(1, 1, None, b"reads no words");
    answer_with_messages(&mut world, None, &[999]);
    assert!(
        invalid_answer_recorded(&world),
        "trace: {:?}; recorded terminal ends: {:?}",
        world.trace,
        recorded_terminal_ends(&world).collect::<Vec<_>>()
    );
}

fn a_refusal_frees_the_runs_inbox_for_its_next_waiting_word() {
    let (config, mut limits) = jig_core_world::world::fixture(147, false);
    limits.engine.tasks.run_inbox = 1;
    let mut world = World::new(Setup { seed: 147, configuration: Some(config), limits, ..Setup::default() });
    let first = world.say(94);
    let second = world.say(95);
    world.turn_refusing(1, 1, None, &[first], b"refuses the first words");
    assert_eq!(world.inbound.iter().map(|word| word.number).collect::<Vec<_>>(), [first, second]);
}

fn a_refused_message_survives_a_later_fence_and_wakes_its_task_as_the_run_parks() {
    let mut world = World::new(Setup { seed: 148, ..Setup::default() });
    let first = world.say(80);
    let second = world.say(81);
    let attempt = assigned_chat(&world).attempt;
    world.turn_refusing(1, 1, Some(second), &[first], b"reads the second words only");
    park_chat(&mut world, 1);
    let woken = assigned_chat(&world);
    assert!(woken.attempt > attempt, "{:?}", world.trace);
    assert_eq!(woken.messages.first().map(|word| word.number), Some(first));
}

fn a_message_left_unread_wakes_its_task_as_the_run_parks() {
    let mut world = World::new(Setup { seed: 149, ..Setup::default() });
    let first = world.say(82);
    world.turn(1, 1, Some(first), b"reads the first words");
    let unread = world.say(83);
    let attempt = assigned_chat(&world).attempt;
    park_chat(&mut world, 1);
    let woken = assigned_chat(&world);
    assert!(woken.attempt > attempt, "{:?}", world.trace);
    assert_eq!(woken.messages.first().map(|word| word.number), Some(unread));
}

fn quiet_news_left_unread_waits_for_the_next_activation() {
    let (config, mut limits) = jig_core_world::world::fixture(150, false);
    limits.engine.tasks.inbox_bytes = 256;
    let mut world = World::new(Setup { seed: 150, configuration: Some(config), limits, ..Setup::default() });
    let task = assigned_chat(&world).task;
    subscribe_topic(&mut world, task, 10);
    subscribe_topic(&mut world, task, 11);
    world.send(root::Event::Engine(jig_domain_core::Event::Connector(
        jig_domain_contract::Connector(1),
        jig_domain_contract::Up::Topics(jig_domain_contract::topics::Up::Notice {
            task,
            word: inbox_notice(9001, tasks::MessageKind::News { subscription: 10, class: tasks::NewsClass::Kept }),
        }),
    )));
    let assigned = world.assignments.len();
    park_chat(&mut world, 0);
    assert_eq!(world.assignments.len(), assigned, "quiet news does not wake a parked chat");
    world.send(root::Event::Engine(jig_domain_core::Event::Connector(
        jig_domain_contract::Connector(1),
        jig_domain_contract::Up::Topics(jig_domain_contract::topics::Up::Notice {
            task,
            word: inbox_notice(9002, tasks::MessageKind::News { subscription: 11, class: tasks::NewsClass::Wakes }),
        }),
    )));
    assert_eq!(world.assignments.len(), assigned + 1);
    assert!(world.assigned.as_ref().expect("next activation").messages.iter().any(|word| word.number == 9001));
}

fn inbox_notice(number: u64, kind: tasks::MessageKind) -> tasks::Word {
    tasks::Word {
        forced: false,
        number,
        from: tasks::Party::Deployment { project: 1 },
        kind,
        words: b"inbox notice".as_slice().into(),
        at: skein_lib::Wall::EPOCH,
        hits: 1,
        eligible: false,
        each: false,
        passed: None,
    }
}

fn subscribe_topic(world: &mut World, task: u64, number: u64) {
    world.send(root::Event::Engine(jig_domain_core::Event::Connector(
        jig_domain_contract::Connector(1),
        jig_domain_contract::Up::Topics(jig_domain_contract::topics::Up::Subscribe {
            task,
            subscription: tasks::Subscription {
                number,
                kind: tasks::SubscriptionKind::Topic { connector: 0, topic: number },
            },
            reply: ReplyTo::new(Token::new(9000 + number)),
        }),
    )));
    let key = root::Key::Core(core::Key::Tasks(tasks::Key::Live(task)));
    assert!(matches!(&world.store.rows[&key],
        root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row)))
        if row.subscriptions.iter().any(|subscription| subscription.number == number)));
}

fn assigned_chat(world: &World) -> &root::Assignment {
    world.assigned.as_ref().expect("assigned chat")
}

// Each scenario keeps its own fresh world and all original assertions.
// A shared entrypoint avoids one process startup per short scenario.
#[test]
fn runs_scenarios() {
    let mut bundle = super::bundle::Bundle::default();
    crate::bundle::case!(bundle, 148, a_refused_message_survives_a_later_fence_and_wakes_its_task_as_the_run_parks);
    crate::bundle::case!(bundle, 149, a_message_left_unread_wakes_its_task_as_the_run_parks);
    crate::bundle::case!(bundle, 150, quiet_news_left_unread_waits_for_the_next_activation);
    crate::bundle::case!(bundle, 145, an_answer_whose_fence_passes_its_last_turn_fails_invalid);
    crate::bundle::case!(bundle, 146, an_answer_refusing_an_unoffered_word_fails_invalid);
    crate::bundle::case!(bundle, 147, a_refusal_frees_the_runs_inbox_for_its_next_waiting_word);
    crate::bundle::case!(bundle, 143, relays_wait_while_the_runs_inbox_is_full);
    crate::bundle::case!(bundle, 144, a_run_reading_nothing_is_relayed_nothing_more);
    crate::bundle::case!(bundle, 141, a_woken_chats_start_carries_its_waiting_words_oldest_first);
    crate::bundle::case!(bundle, 142, a_start_carries_at_most_the_runs_inbox);
    crate::bundle::case!(bundle, 101, a_chat_answers_parks_and_resumes);
    crate::bundle::case!(bundle, 102, a_turn_admits_its_read_fence_and_spend_together_and_duplicates_change_nothing);
    crate::bundle::case!(bundle, 103, settled_delivery_evidence_survives_restart_and_resume_until_a_turn_carries_it);
    crate::bundle::case!(bundle, 104, a_chat_past_the_resume_limit_starts_fresh);
    crate::bundle::case!(bundle, 115, a_chat_resumed_after_a_compaction_is_sent_only_its_window);
    crate::bundle::case!(bundle, 116, a_window_past_the_resume_limit_starts_fresh_with_its_tail);
    crate::bundle::case!(bundle, 105, loaded_transcript_pages_reject_repeated_and_reversed_turns);
    crate::bundle::case!(bundle, 106, an_unusable_transcript_fails_transient_and_the_next_conversation_starts_fresh);
    crate::bundle::case!(bundle, 107, settled_answers_resume_in_commit_order_and_a_replay_preserves_exact_bytes);
    crate::bundle::case!(bundle, 171, a_window_turn_charging_exactly_the_room_resumes_whole);
    crate::bundle::case!(bundle, 173, a_window_turn_just_past_the_room_starts_fresh_with_a_marker);
    crate::bundle::case!(bundle, 174, a_large_tool_turn_keeps_its_place_between_other_texts);
}

#[test]
fn a_resuming_charters_first_claim_records_its_own_attempt() {
    let world = World::new(Setup { seed: 108, ..Setup::default() });
    let assigned = world.assigned.as_ref().expect("first chat assignment");
    let key = root::Key::Core(core::Key::Core(core::CoreKey::RunProof(assigned.task)));
    let root::Record::Core(core::Record::Core(core::CoreRecord::RunProof(proof))) = &world.store.rows[&key] else {
        panic!("durable claim proof")
    };
    assert_eq!(proof.conversation, assigned.attempt);
}

#[test]
fn a_conversations_attempts_name_one_first_attempt() {
    let mut world = World::new(Setup { seed: 109, ..Setup::default() });
    let first = world.assigned.as_ref().expect("first assignment").attempt;
    for key in [81, 82] {
        world.turn(1, 1, None, b"conversation turn");
        world.park_for_message(1);
        world.say(key);
        let assigned = world.assigned.as_ref().expect("resumed chat");
        let key = root::Key::Core(core::Key::Core(core::CoreKey::RunProof(assigned.task)));
        let root::Record::Core(core::Record::Core(core::CoreRecord::RunProof(proof))) = &world.store.rows[&key] else {
            panic!("durable resumed claim")
        };
        assert_eq!(proof.conversation, first);
        assert!(proof.attempt > first);
    }
}

fn reserve_fixture(seed: u64, spend: u64) -> (root::Config, root::Limits) {
    let (mut config, limits) = jig_core_world::world::fixture(seed, false);
    config.core.defaults.charters[0].policy.model.price_unit = 1_000;
    config.core.settings.models[0].price_unit = 1_000;
    let mut rules = config.core.defaults.rules.clone();
    rules.maximum_run_spend = spend;
    let policy = config.core.seed_projects[0].policy.policy.clone();
    config.core.defaults.rules =
        (jig_domain_authority::Domain::new(rules, limits.engine.authority).expect("authority bounds")).rules().clone();
    config.core.seed_projects[0].policy.policy = policy;
    (config, limits)
}

#[test]
fn a_chat_whose_spend_is_below_its_reserve_is_held_for_budget() {
    let (config, limits) = reserve_fixture(139, 19);
    let world = World::new(Setup {
        seed: 139,
        configuration: Some(config),
        limits,
        require_assignment: false,
        ..Setup::default()
    });
    assert!(world.assigned.is_none());
    assert!(world.store.rows.values().any(|row| matches!(row,
        root::Record::Core(core::Record::Tasks(tasks::Stored::Live(task)))
        if matches!(task.phase, tasks::Phase::Held { why: tasks::Hold::Budget, .. }))));
}

/// An open chat whose allowance cannot fund its run is held, saying so, and stays open as time passes: it is not
/// ended and no run is made for it.
#[test]
fn an_open_chat_that_meets_its_budget_is_held_and_stays_open() {
    use jig_core_world::fixtures::live_row;
    let (config, limits) = reserve_fixture(143, 19);
    let mut world = World::new(Setup {
        seed: 143,
        configuration: Some(config),
        limits,
        require_assignment: false,
        ..Setup::default()
    });
    world.advance(skein_lib::Duration::from_secs(24 * 60 * 60));
    let row = live_row(&world, 1);
    assert!(
        matches!(row.phase, tasks::Phase::Held { why: tasks::Hold::Budget, .. }),
        "the chat is held for budget: {:?}",
        row.phase
    );
    assert!(row.flags.conversation, "the held task is the open chat");
    assert!(
        !world.store.rows.contains_key(&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(1)))),
        "the chat is not ended"
    );
    assert!(world.assigned.is_none(), "no run was made for it");
    assert!(!activity(&world).iter().any(|line| matches!(line, tasks::Line::RunBegan { .. })), "no run began");
}

#[test]
fn a_chat_whose_spend_holds_its_reserve_is_assigned() {
    let (config, limits) = reserve_fixture(140, 20);
    let world = World::new(Setup { seed: 140, configuration: Some(config), limits, ..Setup::default() });
    assert_eq!(world.assigned.as_ref().expect("chat assigned at floor").run.budget, 20);
}

fn named_chat(config: &root::Config, limits: &root::Limits, spend: u64) -> jig_domain_people::PartyIntent {
    use jig_domain_contract::ops::{Batch, Op};
    use jig_domain_people::Budget;
    use jig_test_profile::fixtures::{Creating, create_chat};
    let given = Creating::new(&config.core, limits.engine.tasks.tree_tasks);
    let mut initial = create_chat(&given, 1, 0, b"small chat".as_slice().into());
    let Op::Create { batch: Batch::People(batch) } = initial.ops.get_mut(0).expect("one initial operation") else {
        panic!("initial chat")
    };
    batch[0].budget = Budget::Named;
    batch[0].authority.spend = spend;
    initial
}

fn enforce(world: &mut World, key: u8, budgets: core::settings::Budgets) {
    use jig_core_world::fixtures::ask_as;
    use jig_domain_people as people;
    let signed = world.sign_in.expect("deployment owner signed in");
    ask_as(
        world,
        signed,
        key,
        people::PartyIntent::one(
            people::ApplicationScope::Deployment,
            jig_domain_contract::ops::Op::SetBudgets { budgets },
        ),
    );
    assert_eq!(world.people_answers.last(), Some(&people::Reply::Outcome(people::Outcome::BudgetsSet { budgets })));
}

#[test]
fn budgets_off_releases_a_short_chat_in_the_switch_commit() {
    use jig_core_world::fixtures::live_row;
    let (config, limits) = reserve_fixture(141, 20);
    let initial = named_chat(&config, &limits, 19);
    let mut world = World::new(Setup {
        seed: 141,
        configuration: Some(config),
        initial: Some(initial),
        limits,
        require_assignment: false,
        ..Setup::default()
    });
    assert!(matches!(live_row(&world, 1).phase, tasks::Phase::Held { why: tasks::Hold::Budget, .. }));
    enforce(&mut world, 47, core::settings::Budgets::Off);
    let assigned = world.assigned.as_ref().expect("budget hold released");
    assert_eq!(assigned.run.budget, 20);
    assert_eq!(live_row(&world, assigned.task).numbers.reserved, 20);
}

#[test]
fn budgets_on_keeps_the_live_runs_reservation_and_holds_its_next_run() {
    use jig_core_world::fixtures::live_row;
    let (mut config, limits) = reserve_fixture(142, 20);
    config.core.budgets = core::settings::Budgets::Off;
    let initial = named_chat(&config, &limits, 0);
    let within = named_chat(&config, &limits, 40);
    let mut world = World::new(Setup {
        seed: 142,
        configuration: Some(config),
        initial: Some(initial),
        limits,
        ..Setup::default()
    });
    let assigned = world.assigned.as_ref().expect("zero budget task assigned");
    let (task, attempt) = (assigned.task, assigned.attempt);
    assert_eq!(assigned.run.budget, 20);
    world.turn(1, 3, None, b"overspent while off");
    enforce(&mut world, 48, core::settings::Budgets::On);
    assert_eq!(live_row(&world, task).numbers.reserved, 17);
    world.turn(2, 6, None, b"spent after switching on");
    world.park_for_message(6);
    assert_eq!(live_row(&world, task).numbers, tasks::Numbers { budget: 0, spent: 6, spent_below: 0, reserved: 0 });
    world.say(49);
    let row = live_row(&world, task);
    assert_eq!(row.attempt, attempt);
    assert!(matches!(row.phase, tasks::Phase::Held { why: tasks::Hold::Budget, .. }));
    let signed = world.sign_in.expect("signed in");
    jig_core_world::fixtures::ask_as(&mut world, signed, 50, within);
    let within = world.assigned.as_ref().expect("task within its budget still runs");
    assert_ne!(within.task, task);
    assert_eq!(within.run.budget, 20);
}

#[test]
fn a_resumed_run_names_its_first_runs_attempt() {
    let mut world = World::new(Setup { seed: 110, ..Setup::default() });
    let first = world.assigned.as_ref().expect("first assignment").attempt;
    for key in [83, 84] {
        world.turn(1, 1, None, b"conversation turn");
        world.park_for_message(1);
        world.say(key);
        let assignment = world.assigned.as_ref().expect("resumed assignment");
        assert_eq!(assignment.conversation, first);
        assert!(assignment.attempt > first);
    }
}

fn untooled_world() -> World {
    use jig_domain_accounts as accounts;
    let (mut config, mut limits) = super::credentials::program_configuration(183);
    limits.engine.fleet.workers = 2;
    config.core.defaults.workers = [b"box-1", b"box-2"]
        .iter()
        .enumerate()
        .map(|(index, name)| core::settings::WorkerSetting {
            number: u32::try_from(index + 1).expect("two fixture workers"),
            name: name.as_slice().into(),
            places: 1,
            digest: Some([7; 32]),
            withdrawn: false,
        })
        .collect();
    let initial = jig_test_profile::fixtures::create_chat(
        &jig_test_profile::fixtures::Creating::new(&config.core, limits.engine.tasks.tree_tasks),
        1,
        0,
        b"use the tools".as_slice().into(),
    );
    let mut rows = jig_test_profile::fixtures::account_rows(&config.core.settings.llm_providers).into_vec();
    for row in &mut rows {
        if let root::Record::Core(core::Record::Accounts(accounts::Stored::Account { holder, .. })) = row {
            *holder = accounts::Holder::Party(1);
        }
        if let root::Record::Core(core::Record::Accounts(accounts::Stored::Source { kind, name, .. })) = row {
            *kind = accounts::Kind::Program;
            *name = b"claude-alice".as_slice().into();
        }
    }
    rows.push(root::Record::Core(core::Record::Accounts(accounts::Stored::Issued {
        number: 1,
        holder: accounts::Holder::Party(1),
        name: b"claude-alice".as_slice().into(),
        signed_out: false,
    })));
    World::new(Setup {
        seed: 183,
        configuration: Some(config),
        limits,
        initial: Some(initial),
        rows: Some(rows.into_boxed_slice()),
        ..Setup::default()
    })
}

fn untooled_on(world: &mut World, channel: Token) {
    use jig_domain_host as host;
    world.answer_run(
        channel,
        Token::new(world.task()),
        Token::new(world.attempt()),
        host::RunAnswer {
            bound: None,
            cut: Box::new([]),
            turns: 0,
            spent: 0,
            read: None,
            refused: Box::new([]),
            ending: host::Ending::Failed {
                failure: host::Failure::Run(host::RunFailure::Untooled),
                detail: b"not the task's reason".as_slice().into(),
                work: host::Work { left: None, saved: None },
                model: None,
            },
        },
    );
}

fn untooled_hello(world: &mut World, channel: Token, worker: u32) {
    world.send(root::Event::Engine(jig_domain_core::Event::Host(
        jig_domain_core::engine::host::Channel(channel),
        jig_domain_core::engine::host::In::Hello {
            worker,
            hello: Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::new([]),
                bounds: jig_test_profile::fixtures::bounds(),
                stop_bound: skein_lib::Duration::from_millis(100),
                slots: 1,
                workstreams: Box::new([]),
                hosting: Box::new([]),
            },
        },
    )));
}

#[test]
fn an_untooled_program_leaves_each_place_until_a_worker_reopens() {
    use jig_domain_fleet as fleet;
    use jig_domain_link::SourceName;
    for reopen in [true, false] {
        let mut world = untooled_world();
        let task = world.task();
        let first = world.attempt();
        assert_eq!(world.received_grant().unwrap().0, Token::new(7));
        untooled_on(&mut world, Token::new(7));
        let reason: Box<[u8]> =
            b"claude_code started without smith's tools: account claude-alice on worker box-1".as_slice().into();
        let row = world.domain.core().tasks.task(task).unwrap().clone();
        assert_eq!(row.tries(), tasks::Tries::NONE);
        assert_eq!(
            row.run().expect("hosted fixture").retry_notice,
            Some(tasks::RetryNotice::Refused { count: 1, reason: Some(reason.clone()) })
        );
        assert!(matches!(row.phase, tasks::Phase::Active(tasks::Active::BackingOff { .. })));
        assert!(world.store.rows.values().any(|row| matches!(row,
        root::Record::Core(core::Record::Core(core::CoreRecord::Terminal(terminal)))
        if terminal.task == task && terminal.attempt == first && terminal.end == tasks::End::RefusedWithReason { reason: reason.clone() }
    )));
        untooled_on(&mut world, Token::new(7));
        assert_eq!(world.domain.core().tasks.task(task).unwrap(), &row, "a duplicate ends no second time");
        world.retry_due();
        assert_eq!(
            funding_wait(&mut world, task),
            Some(core::documents::TaskRunWait::Account {
                account: Some(0),
                source: Some(1),
                why: core::documents::TaskWaitWhy::Untooled { worker: 1 },
            })
        );
        untooled_hello(&mut world, Token::new(8), 1);
        assert!(world.attempt() > first);
        assert_eq!(world.received_grant().unwrap().0, Token::new(8));
        assert_eq!(
            world.received_grant().unwrap().3.form,
            Form::Program(SourceName::new(b"claude-alice").expect("fixture source"))
        );
        untooled_on(&mut world, Token::new(8));
        assert_eq!(
            world.domain.core().fleet.untooled(Token::new(task)),
            Some(fleet::Untooled {
                channel: Token::new(8),
                worker: 1,
                source: SourceName::new(b"claude-alice").expect("fixture source"),
            })
        );
        let last = world.attempt();
        world.assigned = None;
        world.advance(skein_lib::Duration::from_secs(10));
        assert!(world.assigned.is_none(), "no place left: no timer-driven attempt");
        assert_eq!(world.domain.core().tasks.task(task).unwrap().attempt, last);
        assert!(world.domain.core().run_choice(task).is_err());
        assert_eq!(
            funding_wait(&mut world, task),
            Some(core::documents::TaskRunWait::Account {
                account: Some(0),
                source: Some(1),
                why: core::documents::TaskWaitWhy::Untooled { worker: 2 },
            })
        );
        let channel = if reopen {
            world.send(root::Event::Engine(jig_domain_core::Event::Host(
                jig_domain_core::engine::host::Channel(Token::new(7)),
                jig_domain_core::engine::host::In::Lost,
            )));
            untooled_hello(&mut world, Token::new(9), 0);
            Token::new(9)
        } else {
            world.send(jig_test_domain::test_support::drive(jig_test_domain::test_support::fleet_input(
                fleet::Event::Check {
                    channel: Token::new(7),
                    name: SourceName::new(b"claude-alice").expect("fixture source"),
                },
            )));
            Token::new(7)
        };
        assert_eq!(world.received_grant().unwrap().0, channel);
        assert!(world.attempt() > last);
        assert_eq!(world.domain.core().tasks.task(task).unwrap().tries(), tasks::Tries::NONE);
        assert_eq!(funding_wait(&mut world, task), None);
    }
}

fn park_with_saved_resource(world: &mut World, channel: Token, spent: u64, saved: tasks::SavedResource) {
    use core::engine::host;
    use jig_domain_link::{Ending, RunAnswer, Work};

    let (task, attempt) = (world.task(), world.attempt());
    world.await_timer(task);
    world.send(root::Event::Engine(core::Event::Host(
        host::Channel(channel),
        host::In::Ended(Box::new(host::Ended {
            run: Token::new(task),
            attempt: Token::new(attempt),
            answer: host::Answer::Run(Box::new(RunAnswer {
                bound: None,
                cut: Box::new([]),
                turns: 1,
                spent,
                read: None,
                refused: Box::new([]),
                ending: Ending::Parked { work: Work { left: None, saved: None } },
            })),
            end: None,
            stopped: tasks::RunStop::empty(),
            saved: Some(Box::new([saved])),
            invalid_saved: false,
            invalid: false,
            part: None,
        })),
    )));
}

#[test]
fn a_holder_check_resumes_a_saved_chat_after_both_workers_refuse_as_untooled() {
    use jig_core_world::fixtures::{ask, live_row};
    use jig_domain_contract::{ops::Op, requests::ApplicationScope};
    use jig_domain_people as people;
    use skein_lib::Duration;

    const FIRST_WORKER: Token = Token::new(7);
    const SECOND_WORKER: Token = Token::new(8);
    const PROGRAM_SOURCE: u32 = 1;
    const SPENT: u64 = 3;
    const TRANSCRIPT: &[u8] = b"turn before parking";
    const WORD: u8 = b'Y';

    let mut world = untooled_world();
    let (task, first) = (world.task(), world.attempt());
    let saved = tasks::SavedResource { connector: 1, path: Box::new([Box::from(*b"work")]) };
    let window = Some(core::CurrentWindow { attempt: first, turn: 1, closed: false });
    world.window_turn(1, SPENT, None, TRANSCRIPT);
    park_with_saved_resource(&mut world, FIRST_WORKER, SPENT, saved.clone());
    let parked = live_row(&world, task);
    assert_eq!(parked.phase, tasks::Phase::Active(tasks::Active::Idle));
    assert_eq!(parked.turn(), 1);
    assert_eq!(parked.numbers.spent, SPENT);
    assert_eq!(parked.saved(), std::slice::from_ref(&saved));

    untooled_hello(&mut world, SECOND_WORKER, 1);
    let mut assignments = world.assignments.len();
    let message = world.say(WORD);
    let mut last = first;
    for (channel, refusals) in [(FIRST_WORKER, 1), (SECOND_WORKER, 2)] {
        assignments += 1;
        assert_eq!(world.assignments.len(), assignments);
        assert_eq!(world.task(), task);
        let attempt = world.attempt();
        assert!(attempt > last);
        last = attempt;
        assert_eq!(current_window_proof(&world).placement, Some(channel));
        untooled_on(&mut world, channel);
        let row = live_row(&world, task);
        assert!(matches!(row.phase, tasks::Phase::Active(tasks::Active::BackingOff { .. })));
        assert_eq!(row.run().expect("hosted chat").refusals, refusals);
        assert_eq!(row.tries(), tasks::Tries::NONE);
        assert_eq!(row.numbers.spent, SPENT);
        assert_eq!(row.saved(), std::slice::from_ref(&saved));
        assert_eq!(current_window_proof(&world).window, window);
        world.advance(Duration::from_secs(10));
    }

    let waiting = live_row(&world, task);
    assert_eq!(waiting.phase, tasks::Phase::Active(tasks::Active::Due));
    assert_eq!(waiting.attempt, last, "past backoff, no place means no new attempt");
    assert_eq!(world.assignments.len(), assignments);
    let [pending] = waiting.inbox.as_ref() else { panic!("one unread message: {:?}", waiting.inbox) };
    assert_eq!(pending.number, message);
    assert_eq!(pending.words.as_ref(), [WORD]);
    assert_eq!(
        funding_wait(&mut world, task),
        Some(core::documents::TaskRunWait::Account {
            account: Some(0),
            source: Some(PROGRAM_SOURCE),
            why: core::documents::TaskWaitWhy::Untooled { worker: 2 },
        })
    );

    world.domain.script_workspaces();
    ask(
        &mut world,
        74,
        people::PartyIntent::one(
            ApplicationScope::Own,
            Op::AccountChange {
                holder: people::AccountHolder::Own,
                change: people::AccountChange::CheckProgram { source: PROGRAM_SOURCE },
            },
        ),
    );
    assert_eq!(world.people_answers.last(), Some(&people::Reply::Outcome(people::Outcome::AccountChanged)));
    let plan = world.domain.take_workspace().expect("the holder's check starts workspace planning");
    // Workspace planning takes its saved resources from this task's run context.
    let context = world.domain.core().tasks.run_context(task).expect("chat being prepared");
    assert_eq!(context.phase, tasks::Phase::Active(tasks::Active::Preparing));
    assert_eq!(context.previous_attempt, last);
    assert_eq!(context.saved.as_ref(), std::slice::from_ref(&saved));
    world.send(plan);

    assert_eq!(world.assignments.len(), assignments + 1);
    let resumed = world.assigned.as_ref().expect("assigned after the holder checked the program");
    assert_eq!((resumed.task, resumed.conversation), (task, first));
    assert!(resumed.attempt > last);
    assert_eq!(resumed.transcript.as_ref(), [Box::<[u8]>::from(TRANSCRIPT)]);
    let [unread] = resumed.messages.as_ref() else { panic!("one offered message: {:?}", resumed.messages) };
    assert_eq!(unread.number, message);
    assert_eq!(unread.words.as_ref(), [WORD]);
    let proof = current_window_proof(&world);
    assert_eq!(proof.placement, Some(FIRST_WORKER));
    assert_eq!(proof.window, window);
    assert_eq!(proof.outstanding.as_ref(), [message]);
    assert_eq!(live_row(&world, task).tries(), tasks::Tries::NONE);
    assert_eq!(funding_wait(&mut world, task), None);
}

fn transcript_failure() -> jig_domain_host::Ending {
    jig_domain_host::Ending::Failed {
        failure: jig_domain_host::Failure::Run(jig_domain_host::RunFailure::Transcript),
        detail: Box::new([]),
        work: jig_domain_host::Work { left: None, saved: None },
        model: None,
    }
}

fn host_ending(world: &mut World, ending: jig_domain_host::Ending, spent: u64) {
    world.answer_run(
        Token::new(7),
        Token::new(world.task()),
        Token::new(world.attempt()),
        jig_domain_host::RunAnswer {
            bound: None,
            cut: Box::new([]),
            read: None,
            refused: Box::new([]),
            turns: world.domain.core().tasks.task(world.task()).expect("answer's task").turn(),
            spent,
            ending,
        },
    );
}

fn hold_after_invalid_starts<'a>(world: &'a mut World, why: &[u8]) -> &'a tasks::TaskRecord {
    use jig_domain_host as host;
    let task = world.task();
    let allowance = world.env().limits.engine.tasks.retries.permanent.retries;
    for count in 0..=allowance {
        if count > 0 {
            world.retry_due();
        }
        host_ending(
            world,
            host::Ending::Refused(host::Refusal::Invalid(host::Invalid::Start {
                cause: host::StartCause::Other,
                why: Box::from(why),
            })),
            0,
        );
    }
    let row = world.domain.core().tasks.task(task).expect("held task");
    assert_eq!(row.tries(), tasks::Tries { permanent: allowance + 1, ..tasks::Tries::NONE });
    row
}

/// An invalid start names what was wrong.
#[test]
fn an_invalid_starts_reason_reaches_its_permanent_failure_hold() {
    let mut world = World::new(Setup { seed: 144, ..Setup::default() });
    let why = b"assignment cannot encode: charter.fixed_owned 82,884, bound 65,536, wire ceiling 67,108,864";
    let row = hold_after_invalid_starts(&mut world, why);
    let tasks::Phase::Held { why: held, source: Some(source), .. } = &row.phase else {
        panic!("exhausted invalid starts have a hold source");
    };
    assert_eq!(*held, tasks::Hold::Failures(tasks::Class::Permanent));
    assert_eq!(**source, tasks::HoldSource::Preparation { words: Box::from(why.as_slice()) });
}

/// A missing ripgrep reason survives in the hold.
#[test]
fn a_ripgrep_start_refusal_remains_visible_on_its_hold() {
    const WHY: &[u8] = b"ripgrep (rg) not found on the agents' PATH or at /usr/bin/rg; list and search need it";
    let mut world = World::new(Setup { seed: 144, ..Setup::default() });
    let diagnostic = [WHY, b"\ncleanup diagnostic"].concat();
    let row = hold_after_invalid_starts(&mut world, &diagnostic);
    let tasks::Phase::Held { why: tasks::Hold::Failures(tasks::Class::Permanent), source: Some(source), .. } =
        &row.phase
    else {
        panic!("exhausted ripgrep refusals have a permanent failure hold");
    };
    let tasks::HoldSource::Preparation { words } = source.as_ref() else { panic!("hold keeps the preparation reason") };
    assert!(words.starts_with(WHY));
    let explanation = tasks::hold_words(None, row).expect("hold has words");
    assert!(explanation.bytes.starts_with(&[b"It ran out of tries for permanent failures: ".as_slice(), WHY].concat()));
}

#[test]
fn an_unrelated_infrastructure_try_does_not_disable_a_later_windows_resume() {
    use jig_domain_host as host;
    let mut world = World::new(Setup { seed: 118, ..Setup::default() });
    host_ending(
        &mut world,
        host::Ending::Failed {
            failure: host::Failure::Unprepared(host::Preparation::Transient),
            detail: Box::from(b"fetch: TimedOut".as_slice()),
            work: host::Work { left: None, saved: None },
            model: None,
        },
        0,
    );
    let task = world.domain.core().tasks.task(world.task()).expect("live chat");
    assert_eq!(task.tries().infrastructure, 1);
    assert_eq!(task.tries().transient, 0);
    assert!(matches!(task.phase, tasks::Phase::Active(tasks::Active::BackingOff { .. })));
    assert_eq!(
        task.run().expect("hosted fixture").retry_notice,
        Some(tasks::RetryNotice::Failed {
            class: tasks::Class::Infrastructure,
            count: 1,
            allowance: world.env().limits.engine.tasks.retries.infrastructure.retries,
            reason: Some(Box::from(b"fetch: TimedOut".as_slice())),
        })
    );
    world.retry_due();
    let conversation = world.attempt();
    world.window_turn(1, 1, None, b"window after preparation retry");
    world.end(tasks::End::Failed(tasks::Class::Lost), 1);
    world.retry_due();
    let assignment = world.assigned.as_ref().expect("retry resumes the open window");
    assert_eq!(assignment.conversation, conversation);
    assert_eq!(assignment.transcript.as_ref(), [Box::<[u8]>::from(&b"window after preparation retry"[..])]);
    assert_eq!(world.domain.core().tasks.task(world.task()).expect("live chat").tries().infrastructure, 1);
}

#[test]
fn unusable_history_closes_its_committed_window_before_the_retry() {
    use jig_domain_host as host;
    for ending in [
        host::Ending::Failed {
            failure: host::Failure::Run(host::RunFailure::Transcript),
            detail: Box::new([]),
            work: host::Work { left: None, saved: None },
            model: None,
        },
        host::Ending::Refused(host::Refusal::Invalid(host::Invalid::Transcript)),
        host::Ending::Refused(host::Refusal::Invalid(host::Invalid::Start {
            cause: host::StartCause::Transcript,
            why: b"unusable".as_slice().into(),
        })),
    ] {
        let mut world = World::new(Setup { seed: 119, ..Setup::default() });
        world.store.transcript_text(window_text);
        world.window_turn(1, 1, None, b"saved tail");
        world.park_for_message(1);
        world.say(90);
        host_ending(&mut world, ending, 0);
        assert!(current_window_proof(&world).window.expect("closed history retained").closed);
        world.retry_due();
        let fresh = world.assigned.as_ref().expect("fresh attempt");
        assert!(fresh.transcript.is_empty());
        assert_eq!(fresh.conversation, fresh.attempt);
        assert_eq!(run_helpers::tail(&world), Some(b"saved tail".as_slice()));
        assert_eq!(world.domain.core().tasks.task(world.task()).expect("live chat").tries().transient, 1);
    }
}

#[test]
fn a_fresh_start_after_a_transient_failure_names_its_own() {
    let mut world = World::new(Setup { seed: 111, ..Setup::default() });
    let first = world.assigned.as_ref().expect("first assignment").attempt;
    world.turn(1, 1, None, b"old conversation");
    host_ending(&mut world, transcript_failure(), 1);
    world.retry_due();
    let assignment = world.assigned.as_ref().expect("fresh assignment");
    assert!(assignment.attempt > first);
    assert_eq!(assignment.conversation, assignment.attempt);
    assert!(assignment.transcript.is_empty());
}

fn account_failed(world: &mut World) {
    world.send(root::Event::Engine(core::Event::Account(jig_domain_accounts::Event::Component(
        jig_domain_accounts::FromComponent::Failed { account: 1, failure: jig_domain_accounts::Failure::SignInAgain },
    ))));
}
fn account_granted(world: &mut World) {
    world.send(root::Event::Engine(core::Event::Account(jig_domain_accounts::Event::Component(
        jig_domain_accounts::FromComponent::Granted {
            form: Form::Credential(Scheme::Bearer),
            account: 1,
            generation: 9,
            valid: skein_lib::Duration::from_secs(60),
        },
    ))));
}
#[test]
fn a_run_waits_while_its_account_must_sign_in_again() {
    let mut world = World::new(Setup { seed: 141, ..Setup::default() });
    world.park_for_message(0);
    account_failed(&mut world);
    let assigned = world.assignments.len();
    world.say(83);
    assert_eq!(world.assignments.len(), assigned);
    assert!(world.store.rows.values().any(|row| matches!(row,
        root::Record::Core(core::Record::Tasks(tasks::Stored::Live(task)))
        if matches!(task.phase, tasks::Phase::Active(tasks::Active::Due)))));
}
#[test]
fn a_run_waiting_for_its_account_starts_once_granted() {
    let mut world = World::new(Setup { seed: 142, ..Setup::default() });
    world.park_for_message(0);
    account_failed(&mut world);
    let assigned = world.assignments.len();
    world.say(84);
    assert_eq!(world.assignments.len(), assigned);
    account_granted(&mut world);
    assert_eq!(world.assignments.len(), assigned + 1);
    assert_eq!(world.assigned.as_ref().expect("assigned after grant").grants[0].generation, 9);
}
#[test]
fn an_account_unusable_at_the_second_check_waits_and_is_not_held() {
    let mut world = World::new(Setup { seed: 143, ..Setup::default() });
    world.turn(1, 1, None, b"turn to resume");
    world.park_for_message(1);
    world.fail_account_before_workspace = true;
    let assigned = world.assignments.len();
    world.say(85);
    assert_eq!(world.assignments.len(), assigned);
    assert!(world.store.rows.values().any(|row| matches!(row,
        root::Record::Core(core::Record::Tasks(tasks::Stored::Live(task)))
        if matches!(task.phase, tasks::Phase::Active(tasks::Active::Due)))));
    account_granted(&mut world);
    assert_eq!(world.assignments.len(), assigned + 1);
}

fn current_window_proof(world: &World) -> &core::RunProof {
    let task = world.assigned.as_ref().expect("assigned chat").task;
    let key = root::Key::Core(core::Key::Core(core::CoreKey::RunProof(task)));
    let root::Record::Core(core::Record::Core(core::CoreRecord::RunProof(proof))) = &world.store.rows[&key] else {
        panic!("durable window proof")
    };
    proof
}

#[test]
fn a_window_turn_moves_the_tasks_window_in_its_commit() {
    let mut world = World::new(Setup { seed: 113, ..Setup::default() });
    let attempt = world.assigned.as_ref().expect("assigned chat").attempt;
    world.turn(1, 1, None, b"opening turn");
    assert_eq!(current_window_proof(&world).window, Some(core::CurrentWindow { attempt, turn: 1, closed: false }));
    world.window_turn(2, 2, None, b"compacted window");
    assert_eq!(current_window_proof(&world).window, Some(core::CurrentWindow { attempt, turn: 2, closed: false }));
    let proof = current_window_proof(&world);
    let key = root::Key::Core(core::Key::Core(core::CoreKey::Turn { task: proof.task, attempt, turn: 2 }));
    let root::Record::Core(core::Record::Core(core::CoreRecord::Turn(turn))) = &world.store.rows[&key] else {
        panic!("committed window turn")
    };
    assert!(turn.opens_window);
    world.park_for_message(2);
    world.say(85);
    assert_eq!(current_window_proof(&world).window, Some(core::CurrentWindow { attempt, turn: 2, closed: false }));
}

#[test]
fn a_fresh_start_clears_the_window_until_its_first_turn() {
    let mut world = World::new(Setup { seed: 114, ..Setup::default() });
    world.window_turn(1, 1, None, b"old window");
    host_ending(&mut world, transcript_failure(), 1);
    world.retry_due();
    let attempt = current_window_proof(&world).attempt;
    assert_eq!(current_window_proof(&world).window, None);
    world.turn(1, 1, None, b"fresh first turn");
    assert_eq!(current_window_proof(&world).window, Some(core::CurrentWindow { attempt, turn: 1, closed: false }));
}

#[test]
fn a_transcript_read_as_unread_fails_the_run_and_the_next_starts_fresh() {
    let mut world = World::new(Setup { seed: 117, ..Setup::default() });
    world.turn(1, 1, None, b"unread window");
    park_chat(&mut world, 1);
    let task = current_window_proof(&world).task;
    world.store.unread_transcript(task);
    let assigned = world.assignments.len();
    world.say(89);
    assert_eq!(world.assignments.len(), assigned);
    world.retry_due();
    let fresh = world.assigned.as_ref().expect("fresh retry after unread transcript");
    assert_eq!(world.assignments.len(), assigned + 1);
    assert!(!fresh.run.policy.resume);
    assert!(fresh.transcript.is_empty());
    // The store deliberately keeps the transcript unreadable after the run recovers.
    world.broken();
}

fn park_chat(world: &mut World, spent: u64) {
    world.park_for_message(spent);
}

// The effect fixture grants its caller the role's 300-unit task budget.
const CALLER_BUDGET: u64 = 300;
// The role's period ceiling is 500; replenishing it leaves 200 beyond the caller.
const REPLENISHED_POOL: u64 = 500;
// The configured project period is 1000, doubled by the settings story.
const RAISED_PROJECT_SPEND: u64 = 2000;
// job_world declares this kind, its byte bounds and its one-minute deadline.
const TIER_JOB: u32 = 7;
const TIER_SPEC_BYTES: u32 = 64;
const TIER_RESULT_BYTES: u32 = 32;
const TIER_DEADLINE: skein_lib::Duration = skein_lib::Duration::from_secs(60);

fn live_funding_work() -> World {
    use jig_core_world::fixtures::{delegate, job_world, live_row, member};
    let (mut world, procedure) = job_world(160, true);
    let child = jig_core_world::fixtures::job(&world, TIER_JOB, b"tier".as_slice().into(), TIER_DEADLINE);
    let (step, connector, code, _) = world.procedure_inputs.last().expect("tier procedure");
    let event = jig_domain_contract::procedures::Up::Step {
        task: procedure,
        step: *step,
        code: u32::from(*code),
        decision: core::ProcedureStep {
            card: None,
            ops: Box::new([jig_domain_contract::ops::Op::Create {
                batch: jig_domain_contract::ops::Batch::Tasks(Box::new([child])),
            }]),
            ..core::ProcedureStep::new(core::StepEnd::Wait)
        },
    };
    world.send(root::Event::connector_up(*connector, jig_domain_contract::Up::Procedures(event)));
    world.job_hello(
        Token::new(8),
        1,
        Box::new([JobBound {
            kind: JobKind(TIER_JOB),
            spec: TIER_SPEC_BYTES,
            result: TIER_RESULT_BYTES,
            deadline: TIER_DEADLINE,
        }]),
    );
    assert_eq!(world.jobs.len(), 1);
    let run = world.assignments[0];
    let child = member(&world, tasks::Executor::Agent { charter: 1 }, b"second change");
    let second = delegate(&mut world, run, 2, child);
    assert!(matches!(live_row(&world, second).phase, tasks::Phase::Active(tasks::Active::Running { .. })));
    world
}

fn funding_chat(world: &mut World, key: u8) -> Option<u64> {
    let ask = jig_core_world::fixtures::chat(world, 1, b"third change".as_slice().into());
    crate::read_support::request(world, key, ask);
    match world.people_answers.last().expect("chat answer") {
        jig_domain_people::Reply::Outcome(jig_domain_people::Outcome::Created { first, .. }) => Some(*first),
        jig_domain_people::Reply::Outcome(jig_domain_people::Outcome::Refused(jig_domain_people::Refused {
            at: None,
            why:
                jig_domain_people::Why::Refusal(jig_domain_people::Refusal::Authority {
                    lacking: jig_domain_people::Lack::Funding | jig_domain_people::Lack::Budget { left: 0, .. },
                    ..
                }),
        })) => None,
        answer @ (jig_domain_people::Reply::Signer(_)
        | jig_domain_people::Reply::SignedIn { .. }
        | jig_domain_people::Reply::SignedOut
        | jig_domain_people::Reply::Renewed { .. }
        | jig_domain_people::Reply::Outcome(_)
        | jig_domain_people::Reply::Again(_)
        | jig_domain_people::Reply::Full { .. }
        | jig_domain_people::Reply::Refused(_)) => {
            panic!("chat admission: {answer:?}")
        }
    }
}

fn raise_run_funding(world: &mut World) {
    use jig_domain_core::settings;
    let mut rules = world.domain.settings().rules().clone();
    rules.period_spend *= 2;
    world.send(root::Event::Engine({
        let change = Box::new(settings::Change {
            against: world.domain.settings().newest(),
            running: settings::Running::Stays,
            items: Box::new([settings::Item {
                setting: settings::Setting::Rules,
                edit: settings::Edit::Set(settings::Value::Rules(Box::new(rules))),
            }]),
        });
        jig_domain_core::Event::Party(jig_domain_core::engine::party::In::Act {
            act: Box::new(jig_domain_contract::ops::Act::one(
                jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(160)),
                    sign_in: world.session(),
                    key: [160; 16],
                },
                jig_domain_contract::requests::ApplicationScope::Deployment,
                jig_domain_contract::ops::Op::ChangeSettings {
                    against: change.against,
                    digest: [160; 32],
                    projects: core::settings::application::projects(&change.items),
                },
            )),
            carrying: Some(core::Carrying::Settings(change)),
            models: Box::new([]),
        })
    }));
    assert_eq!(world.domain.settings().newest(), 2);
    crate::read_support::request(
        world,
        161,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::ChangePolicy {
                change: jig_domain_people::PolicyChange::ProjectSpend { period_spend: RAISED_PROJECT_SPEND },
            },
        ),
    );
    crate::read_support::request(
        world,
        162,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::SetPool { person: 1, budget: REPLENISHED_POOL },
        ),
    );
}

pub(super) fn funding_wait(world: &mut World, task: u64) -> Option<core::documents::TaskRunWait> {
    use jig_core_world::reads;
    world.reads = Some(reads::Parties::new(world.store.applied));
    reads::ask(world, 160, core::reads::Read::Task { task });
    let core::reads::Answer::Document(document) = reads::latest(world) else {
        panic!("task document: {:?}", reads::latest(world))
    };
    let core::documents::Document::Task(document) = document.as_ref() else { panic!("task document") };
    document.run_wait
}

fn release_funding_task(world: &mut World, task: u64) {
    crate::read_support::request(
        world,
        165,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Stop { task, reason: Box::from(b"Parking the task".as_slice()) },
        ),
    );
    let revision = jig_core_world::fixtures::live_row(world, task).revisions.hold;
    crate::read_support::request(
        world,
        166,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Release { task, revision, again: None },
        ),
    );
    assert!(matches!(
        world.people_answers.last(),
        Some(jig_domain_people::Reply::Outcome(jig_domain_people::Outcome::Released { .. }))
    ));
}

fn funding_room(world: &mut World) {
    let (task, attempt) = world.assignments[0];
    world.send(root::Event::Answer {
        channel: Token::new(7),
        task,
        attempt,
        cumulative: 0,
        end: tasks::End::Parked,
        read: None,
        refused: Box::new([]),
    });
}

#[test]
fn a_due_change_dispatches_after_funding_changes_with_live_work() {
    use jig_core_world::fixtures::live_row;
    for old_first in [false, true] {
        replaced_funding_workspace(old_first);
    }
    for (grant_first, stop) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut world = replenished_work();
        account_failed(&mut world);
        let task = funding_chat(&mut world, 164).expect("funded third chat");
        assert_eq!(live_row(&world, task).phase, tasks::Phase::Active(tasks::Active::Due));
        let wait = funding_wait(&mut world, task);
        assert!(
            matches!(
                wait,
                Some(core::documents::TaskRunWait::Account {
                    why: core::documents::TaskWaitWhy::Source(core::documents::TaskSourceState::NeedsSignIn),
                    ..
                })
            ),
            "the blocked task names the sign-in needed to proceed: {wait:?}"
        );
        if stop {
            release_funding_task(&mut world, task);
        }
        if grant_first {
            account_granted(&mut world);
        } else {
            funding_room(&mut world);
        }
        if live_row(&world, task).phase == tasks::Phase::Active(tasks::Active::Due) {
            assert!(funding_wait(&mut world, task).is_some());
        }
        if grant_first {
            funding_room(&mut world);
        } else {
            account_granted(&mut world);
        }
        world.advance(skein_lib::Duration::from_secs(1));
        assert_funded_assignment(&world, task);
    }
}

fn replaced_funding_workspace(old_first: bool) {
    let mut world = replenished_work();
    world.domain.script_workspaces();
    let task = funding_chat(&mut world, 164).expect("funded third chat");
    let old = world.domain.take_workspace().expect("first preparation in flight");
    release_funding_task(&mut world, task);
    let current = world.domain.take_workspace().expect("released preparation in flight");
    if old_first {
        world.send(old);
        world.send(current);
    } else {
        world.send(current);
        world.send(old);
    }
    world.advance(skein_lib::Duration::from_secs(1));
    assert_funded_assignment(&world, task);
}

fn assert_funded_assignment(world: &World, task: u64) {
    use jig_core_world::fixtures::live_row;
    assert_eq!(world.assignments.iter().filter(|(assigned, _)| *assigned == task).count(), 1);
    for other in [task, world.assignments[1].0, world.jobs[0].1.run.raw()] {
        assert!(matches!(live_row(world, other).phase, tasks::Phase::Active(tasks::Active::Running { .. })));
    }
}

fn replenished_work() -> World {
    let mut world = live_funding_work();
    crate::read_support::request(
        &mut world,
        159,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::SetPool { person: 1, budget: CALLER_BUDGET },
        ),
    );
    assert!(matches!(
        world.people_answers.last(),
        Some(jig_domain_people::Reply::Outcome(jig_domain_people::Outcome::PoolSet { .. }))
    ));
    assert_eq!(funding_chat(&mut world, 163), None, "the exhausted pool refuses the third chat");
    raise_run_funding(&mut world);
    world
}

#[test]
fn named_model_failures_retry_and_hold_with_only_the_calls_words() {
    use jig_domain_host as host;
    for (kind, evidence, status, class, class_word, words) in [
        (
            host::ModelFailureKind::Unavailable,
            host::ModelEvidence::Unsent,
            Some(403),
            tasks::Class::Infrastructure,
            "infrastructure",
            b"anthropic claude-opus-5-5: unavailable, status 403, unsent".as_slice(),
        ),
        (
            host::ModelFailureKind::Invalid,
            host::ModelEvidence::Response,
            Some(400),
            tasks::Class::Run,
            "run",
            b"anthropic claude-opus-5-5: invalid, status 400, response".as_slice(),
        ),
    ] {
        let mut setup = Setup { seed: 150, ..Setup::default() };
        setup.limits.engine.tasks.retries.infrastructure.retries = 12;
        setup.limits.engine.tasks.retries.run.retries = 3;
        let mut world = World::new(setup);
        let run_tries = if class == tasks::Class::Infrastructure {
            world.end(tasks::End::Failed(tasks::Class::Run), 0);
            world.retry_due();
            1
        } else {
            0
        };
        let allowance = world.env().limits.engine.tasks.retries.of(class).retries;
        for count in 1..=allowance + 1 {
            host_ending(
                &mut world,
                host::Ending::Failed {
                    failure: host::Failure::Run(host::RunFailure::Model),
                    detail: b"provider body must not be shown".as_slice().into(),
                    work: host::Work { left: None, saved: None },
                    model: Some(host::ModelFailure {
                        endpoint: b"anthropic".as_slice().into(),
                        model: b"claude-opus-5-5".as_slice().into(),
                        kind,
                        evidence,
                        status,
                        refusal: None,
                    }),
                },
                0,
            );
            let task = world.domain.core().tasks.task(world.task()).expect("live chat");
            assert_eq!(task.tries().of(class), count);
            if class == tasks::Class::Infrastructure {
                assert_eq!(task.tries().run, run_tries);
            }
            if count <= allowance {
                assert!(matches!(task.phase, tasks::Phase::Active(tasks::Active::BackingOff { .. })));
                assert_eq!(
                    task.run().expect("hosted fixture").retry_notice,
                    Some(tasks::RetryNotice::Failed { class, count, allowance, reason: Some(words.into()) })
                );
                world.retry_due();
                assert!(world.assigned.is_some(), "the hosted run retries");
            } else {
                assert_eq!(
                    task.phase,
                    tasks::Phase::Held {
                        was: tasks::Was::Active(tasks::Active::Due),
                        why: tasks::Hold::Failures(class),
                        source: Some(Box::new(tasks::HoldSource::Preparation { words: words.into() })),
                    }
                );
            }
        }
        let task = world.task();
        world.reads = Some(jig_core_world::reads::Parties::new(world.store.applied));
        jig_core_world::reads::ask(&mut world, 91, core::reads::Read::Task { task });
        let core::reads::Answer::Document(document) = jig_core_world::reads::latest(&world) else {
            panic!("task document")
        };
        let core::documents::Document::Task(document) = document.as_ref() else { panic!("task document") };
        let hold = document.hold.as_ref().expect("model failure hold");
        assert_eq!(hold.reason, tasks::Hold::Failures(class));
        // A hold explains the class, its start and its way out, but only
        // the structured model failure supplies its source.
        let words = std::str::from_utf8(words).expect("fixture words");
        let expected = format!(
            "It ran out of tries for {class_word} failures: {words}. Held since 1970-01-01T00:00Z. \
             Release it to try again; amend it first if its instructions failed it."
        );
        assert_eq!(hold.words.as_ref().expect("call words").bytes.as_ref(), expected.as_bytes());
        world.close();
    }
}
