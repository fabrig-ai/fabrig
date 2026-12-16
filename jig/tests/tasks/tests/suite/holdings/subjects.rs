//! `message` by holding subject (jig/docs/design/domain/tasks/deferrals.md, 3 and 4).

use jig_core_kit::world::{Setup, World};
use jig_domain_contract::{Ask, Connector, Up, topics};
use jig_domain_core as core;
use jig_domain_tasks as tasks;
use jig_protocol_tools::{Decoded, Rendered, decode, render};
use jig_test_domain as root;
use skein_lib::{Duration, Queue, ReplyTo, Token};

const OWNER: u16 = 1;
const LATER_OWNER: u16 = 2;
const SUBJECT: &[u8] = b"finding 2/174";
const WORDS: &[u8] = b"grouping with 2/162";
const GENERATION: u64 = 4;
const PACE: Duration = Duration::from_secs(30 * 60);
const TICK: Duration = Duration::from_nanos(1);
const TOOL_LIMITS: jig_protocol_tools::Limits =
    jig_protocol_tools::Limits { input_bytes: 4096, words: 256, batch: 1, depth: 8 };

fn assign(world: &mut World, task: u64, owner: u16, generation: u64, wakes: bool) -> u64 {
    world.send(root::Event::connector_up(
        owner,
        Up::Topics(topics::Up::Hold {
            task,
            subject: SUBJECT.into(),
            generation,
            line: b"Review the report".as_slice().into(),
            wakes,
        }),
    ));
    holding(world, task, owner).entry.expect("holding offered")
}

fn row(world: &World, task: u64) -> &tasks::TaskRecord {
    world.domain.core().tasks.task(task).expect("live holder")
}

fn holding(world: &World, task: u64, owner: u16) -> &tasks::ConnectorHolding {
    row(world, task).connector_holdings().iter().find(|holding| holding.connector == owner).expect("current holding")
}

fn message(world: &mut World, completion: u32, input: &[u8]) -> (Rendered, Vec<(u16, u64, topics::HoldingNews)>) {
    let Decoded::Act(op) = decode(b"message", input, &TOOL_LIMITS) else { panic!("a message operation") };
    message_op(world, completion, op)
}

fn message_op(
    world: &mut World,
    completion: u32,
    op: jig_domain_contract::ops::Op,
) -> (Rendered, Vec<(u16, u64, topics::HoldingNews)>) {
    let key = world.call_key(completion);
    let env = world.env();
    let token = Token::new(700 + u64::from(completion));
    let event = world.run_act(key, ReplyTo::new(token), op, None);
    let mut out = Queue::uncapped();
    core::engine::step(
        world.domain.engine_mut(),
        &env.with(env.limits.engine),
        root::port_input(event).expect("run act"),
        &mut out,
    );
    let news: Vec<_> = out
        .iter()
        .filter_map(|request| {
            if let core::Request::Ask(
                Connector(to),
                Ask::Topics(topics::Ask::Holding { holder, subject, generation, news }),
            ) = request
            {
                assert_eq!((*holder, subject.as_ref()), (key.task, SUBJECT));
                Some((*to, *generation, news.clone()))
            } else {
                None
            }
        })
        .collect();
    root::accept_engine_outputs(&mut world.domain, &env, out);
    world.drain();
    let (to, answered, part) = world.answers.last().expect("named call answered");
    assert_eq!((*to, *answered), (token, key));
    (render(part), news)
}

fn delegate(world: &mut World) -> u64 {
    world.hold_procedures = true;
    world.delegate();
    world.procedure.expect("a delegated review")
}

fn watch(task: u64) -> String {
    format!(r#"{{"form":"defer","holding":"finding 2/174","words":"grouping with 2/162","until":{{"task":{task}}}}}"#)
}

fn finish_review(world: &mut World, task: u64) {
    let (step, connector, code, _) = *world.procedure_inputs.last().expect("review claimed");
    world.send(root::Event::connector_up(
        connector,
        Up::Procedures(jig_domain_contract::procedures::Up::Step {
            task,
            step,
            code: u32::from(code),
            decision: core::ProcedureStep::new(core::StepEnd::Result(tasks::TaskResult::Report {
                raised: Box::new([]),
                words: b"reviewed".as_slice().into(),
            })),
        }),
    ));
}

#[test]
fn a_run_defers_the_oldest_named_holding_whether_heard_or_unheard() {
    for heard in [false, true] {
        let mut world = World::new(Setup { seed: 7251, ..Setup::default() });
        let task = delegate(&mut world);
        let key = world.call_key(2);
        let entry = assign(&mut world, key.task, OWNER, GENERATION, heard);
        // The smaller generation number of the later owner is not its start order.
        world.advance(TICK);
        assign(&mut world, key.task, LATER_OWNER, GENERATION - 1, true);
        world.window_turn(1, 1, heard.then_some(entry), b"Consider the holding");
        assert_eq!(holding(&world, key.task, OWNER).state.heard.is_some(), heard);
        let (answer, news) = message(&mut world, key.completion, watch(task).as_bytes());
        assert_eq!((answer.error, answer.text.as_ref()), (false, b"finding 2/174 deferred".as_slice()));
        assert_eq!(
            news,
            [(
                OWNER,
                GENERATION,
                topics::HoldingNews::Deferred {
                    attempt: u32::try_from(key.attempt).expect("fixture attempt"),
                    until: tasks::DeferUntil::Task { task },
                    words: WORDS.into(),
                }
            )]
        );
        assert!(holding(&world, key.task, LATER_OWNER).state.deferral.is_none());
        // Let the test wait only on the deferral, not the other owner's holding.
        world.send(root::Event::connector_up(
            LATER_OWNER,
            Up::Topics(topics::Up::Settle { task: key.task, subject: SUBJECT.into(), generation: GENERATION - 1 }),
        ));
        world.park_for_message(1);
        world.advance(PACE);
        assert_eq!(row(&world, key.task).phase, tasks::Phase::Active(tasks::Active::Idle));
        assert!(holding(&world, key.task, OWNER).state.reminder.is_none());
        finish_review(&mut world, task);
        let met_words = format!(
            "Your deferral of finding 2/174 is met: task {task} has ended. You deferred it because grouping with 2/162. Settle it, or defer it again."
        );
        assert!(world.assignment().messages.iter().any(|entry| {
            entry.kind == tasks::MessageKind::HoldingMet && entry.words.as_ref() == met_words.as_bytes()
        }));
    }
}

#[test]
fn a_refused_subject_deferral_does_not_replace_a_condition_or_notify_an_owner() {
    let mut setup = Setup { seed: 7252, ..Setup::default() };
    setup.limits.engine.call_records = 8; // One retained answer for every case and the admitted deferral.
    let mut world = World::new(setup);
    let task = delegate(&mut world);
    let key = world.call_key(2);
    assign(&mut world, key.task, OWNER, GENERATION, true);
    world.window_turn(1, 1, None, b"Consider the holding");
    assert!(!message(&mut world, key.completion, watch(task).as_bytes()).0.error);
    let before = row(&world, key.task).clone();
    let cases: &[(&[u8], &[u8])] = &[
        (
            br#"{"form":"defer","holding":"finding 2/999","words":"grouping with 2/162","until":{"task":99}}"#,
            b"Refused: finding 2/999 is no holding of this task's",
        ),
        (
            br#"{"form":"defer","holding":"finding 2/174","words":"bad\nline","until":{"task":99}}"#,
            b"Refused: a deferral's words are 1 to 200 bytes on one line",
        ),
        (
            br#"{"form":"defer","holding":"finding 2/174","words":"waiting","until":{"answer":99}}"#,
            b"Refused: until answer 99: 99 is no open question of this task's",
        ),
        (
            br#"{"form":"defer","holding":"finding 2/174","words":"waiting","until":{"task":99}}"#,
            b"Refused: until task 99: 99 is not part of this task's work",
        ),
    ];
    for (index, &(input, expected)) in cases.iter().enumerate() {
        let completion = 3 + u32::try_from(index).expect("fixture completion");
        let (answer, news) = message(&mut world, completion, input);
        assert!(answer.error);
        assert_eq!(answer.text.as_ref(), expected);
        assert_eq!(news, []);
        let after = row(&world, key.task);
        assert_eq!(after.connector_holdings(), before.connector_holdings());
        assert_eq!(after.subscriptions, before.subscriptions);
    }
    let (answer, news) = message_op(
        &mut world,
        7,
        jig_domain_contract::ops::Op::DeferHolding {
            subject: SUBJECT.into(),
            until: tasks::DeferUntil::At { at: skein_lib::Wall::from_nanos(u64::MAX) },
            words: WORDS.into(),
        },
    );
    assert!(answer.error);
    assert_eq!(
        answer.text.as_ref(),
        b"Refused: until at: a deferral waits for an answer or a task's end, never a time"
    );
    assert_eq!(news, []);
    assert_eq!(row(&world, key.task).connector_holdings(), before.connector_holdings());
    assert_eq!(row(&world, key.task).subscriptions, before.subscriptions);
}

#[test]
fn another_message_offers_the_quiet_holding_for_a_fence_and_ordinary_reminders() {
    let mut world = World::new(Setup { seed: 7253, ..Setup::default() });
    let key = world.call_key(1);
    world.park_for_message(0);
    let number = assign(&mut world, key.task, OWNER, GENERATION, false);
    assert_eq!(row(&world, key.task).phase, tasks::Phase::Active(tasks::Active::Idle));
    world.say(86);
    let start = world.assignment();
    assert_ne!(start.attempt, key.attempt);
    assert!(start.messages.iter().any(|entry| entry.number == number && entry.kind == tasks::MessageKind::Holding));
    assert!(start.brief.iter().any(|section| {
        if let core::brief::GatherPlaced::Core { kind: core::brief::Core::Holdings, text } = section {
            skein_lib::bytes::find(text, b"finding 2/174: Review the report").is_some()
        } else {
            false
        }
    }));
    let attempt = start.attempt;
    let env = world.env();
    let event = root::port_input(root::Event::Turn {
        channel: Token::new(7),
        task: key.task,
        attempt,
        turn: 1,
        cumulative: 1,
        read: start.messages.last().map(|message| message.number),
        transcript: b"Read the holding".as_slice().into(),
        opens_window: true,
        refused: Box::new([]),
    })
    .expect("fence input");
    let mut out = Queue::uncapped();
    core::engine::step(world.domain.engine_mut(), &env.with(env.limits.engine), event, &mut out);
    let receipt =
        topics::HoldingNews::Heard { attempt: u32::try_from(attempt).expect("fixture attempt"), at: env.wall };
    assert_eq!(
        out.iter()
            .filter(|request| matches!(request,
        core::Request::Ask(Connector(OWNER), Ask::Topics(topics::Ask::Holding {
            holder, subject, generation: GENERATION, news,
        })) if *holder == key.task && subject.as_ref() == SUBJECT && news == &receipt))
            .count(),
        1
    );
    root::accept_engine_outputs(&mut world.domain, &env, out);
    world.drain();

    world.park_for_message(1);
    let reminder = |world: &World| {
        let assignment = world.assignment();
        let entry = assignment
            .messages
            .iter()
            .find(|entry| entry.kind == tasks::MessageKind::HoldingReminder)
            .expect("an owed quiet holding wakes with a reminder");
        assert_eq!(entry.words.as_ref(), b"You heard finding 2/174 and left it: settle it or defer it.");
        (assignment.attempt, entry.number)
    };
    let (reminded_attempt, entry) = reminder(&world);
    assert_ne!(reminded_attempt, attempt);
    world.window_turn(1, 1, Some(entry), b"Not settled yet");
    world.park_for_message(1);
    assert!(holding(&world, key.task, OWNER).state.reminder.is_none());
    let mark = holding(&world, key.task, OWNER).state.mark.expect("reminder fence sets the pace mark");
    let one_tick_before = mark.as_nanos() + PACE.as_nanos() - TICK.as_nanos();
    world.advance(Duration::from_nanos(one_tick_before - world.env().wall.as_nanos()));
    assert_eq!(row(&world, key.task).phase, tasks::Phase::Active(tasks::Active::Idle));
    world.advance(TICK);
    assert_ne!(reminder(&world).0, reminded_attempt);
}
