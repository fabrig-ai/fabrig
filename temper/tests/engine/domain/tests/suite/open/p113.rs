//! P113: wait on another goal without borrowing a question's lifetime.
//! jig/docs/design/domain/tasks/lifecycle.md, 1, and jig/docs/design/domain/tasks/lifecycle-endings.md, 1.
use crate::forge_routes::{live_task, park_after_turn, questions};
use jig_domain_tasks as tasks;
use skein_lib::{Duration, Token};
use temper_engine_domain as engine;
use temper_engine_domain_world::{
    forge_routes::{Gate, StoryLimits, Until, World},
    protocol, starting,
};

const STEPS: u32 = 200; // Settle dependency admission and release within the one-hour forge stall.

const METHOD: &[u8] = br"
headline = 'Work after another goal'
start = 'goal'
[tasks.goal]
executor = { agent = 'goal' }
holds = ['branch']
lands = 'whole'
into = 'base'
delegates = { change = {} }
[tasks.change]
executor = 'change'
into = 'parent'
producer = 'build'
[tasks.build]
executor = { agent = 'implementer' }
contract = 'change'
";

fn goal(world: &mut World, key: u8, words: &[u8]) -> engine::Assignment {
    let mut work = starting::call(Some(b"p113"));
    work.words = words.into();
    work.values.budget = Some(tasks::TemplateBudget::Amount(200));
    work.values.priority = Some(3);
    let (task, _, _) = starting::started(starting::start(world, key, work), b"p113");
    for _ in 0..STEPS {
        if let Some(run) = world.assigned.iter().find(|run| run.task == task) {
            return run.clone();
        }
        world.tick();
    }
    panic!("goal {task} not assigned");
}

#[test]
fn a_change_waits_on_another_goal() {
    let mut world = World::configured_limits(
        true,
        true,
        false,
        1000,
        Gate::default(),
        None,
        StoryLimits {
            scripted_ways: true,
            goal_closer: true,
            slots: Some(3),
            stall: Some(Duration::from_secs(3600)),
            ..StoryLimits::default()
        },
    );
    world.fake_env.limits.limits.files = world.fake_env.limits.limits.files.max(4);
    world.fake_env.limits.limits.content_bytes = world.fake_env.limits.limits.content_bytes.max(512);
    let mut world = starting::method_world(
        world,
        &[
            (b".temper/ways.toml", b"offer = ['p113']\n"),
            (b".temper/ways/p113.toml", METHOD),
            (b".temper/charters/goal.md", b"+++\nsettings = 'goal'\n+++\nLead the work.\n"),
            (b".temper/charters/implementer.md", b"+++\nsettings = 'implementer'\n+++\nMake the change.\n"),
        ],
    );
    world.send(protocol::hello_slots(Token::new(7), 3, Box::new([])));
    let upstream = goal(&mut world, 92, b"Finish the prerequisite goal");
    let parent = goal(&mut world, 93, b"Make a change after the other goal");
    assert_eq!(live_task(&world, upstream.task).root, upstream.task);
    assert_eq!(live_task(&world, parent.task).root, parent.task);
    assert!(live_task(&world, parent.task).references.is_empty());

    let mut change = engine::ChangeCall::words(b"Wait for the prerequisite goal".as_slice().into(), None);
    change.after = Box::new([engine::ChangeAfter::Task(upstream.task)]);
    change.recipe = Some(b"change".as_slice().into());
    let answers = world.answers.len();
    questions::call(
        &mut world,
        &parent,
        94,
        engine::Tool::Start {
            batch: Box::new([engine::StartCall { wake_mark: false, call: change, advisor: None, agree: None }]),
        },
    );
    let Some(engine::CallAnswer::Delegated(made)) = world.answers.get(answers) else {
        panic!(
            "a change can depend on another goal without opening a question: answers={:?}; errors={:?}",
            &world.answers[answers..],
            world.call_errors
        );
    };
    let change = made[0].task;
    world.advance_ticks(STEPS);
    assert_eq!(live_task(&world, change).waiting_on.as_ref(), [upstream.task]);
    assert!(live_task(&world, change).questions.is_empty());
    assert!(world.store.change(change).expect("waiting change").questions.open.is_empty());
    assert!(!matches!(live_task(&world, parent.task).phase, tasks::Phase::Held { .. }));
    assert!(live_task(&world, parent.task).waiting_on.is_empty());
    assert!(live_task(&world, parent.task).questions.is_empty());
    let turns = live_task(&world, parent.task).turn();
    park_after_turn(&mut world, &parent, None, turns);
    world.until(Until::Ready);

    let words = b"Prerequisite complete".as_slice().into();
    let prerequisite = tasks::TaskResult::Report { words, raised: Box::new([]) };
    let event = world.protocol.answer(
        Token::new(7),
        upstream.task,
        upstream.attempt,
        0,
        tasks::End::Finished { result: prerequisite, cancel_delegates: false },
        engine::Parts::none(),
    );
    world.send(event);
    for _ in 0..STEPS {
        world.tick();
        if live_task(&world, change).waiting_on.is_empty() {
            break;
        }
    }
    assert!(live_task(&world, change).waiting_on.is_empty(), "the goal's end releases the change");
    let producer = questions::next_producer(&mut world, change);
    assert!(!matches!(live_task(&world, parent.task).phase, tasks::Phase::Held { .. }));

    // Finish the released change before the world's teardown checks restart equivalence.
    let words = b"No edit needed after the prerequisite".as_slice().into();
    let conclusion = tasks::TaskResult::NoChange { words, raised: Box::new([]) };
    let event = world.protocol.answer(
        Token::new(7),
        producer.task,
        producer.attempt,
        0,
        tasks::End::Finished { result: conclusion, cancel_delegates: false },
        engine::Parts::none(),
    );
    world.send(event);
    world.until(Until::Ready);
    world.close();
}
