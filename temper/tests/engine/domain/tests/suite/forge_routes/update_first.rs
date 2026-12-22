//! The goal fixture and helpers for a head behind its base. Its rules are the forge's unit tests: a green head waits
//! for its turn and a rule not asking an update sends none (`update_turn`, `update_facts`).
use super::goal_branch::branch_tip;
use super::*;
use temper_engine_domain_world::observed_run::ObservedRun;

const STEPS: u32 = 1000; // A full landing with fresh reads and hold release.

// The early-start goal fixture, with this story's landing rule on the goal branch.
pub(super) fn goal_world(up_to_date: bool) -> (World, ObservedRun, Box<[u8]>, u64) {
    goal_world_stall(up_to_date, None)
}

pub(super) fn goal_world_stall(up_to_date: bool, stall: Option<Duration>) -> (World, ObservedRun, Box<[u8]>, u64) {
    let world = World::configured_limits(
        true,
        true,
        true,
        STEPS,
        Gate::default(),
        None,
        goal_branch::with_goals(StoryLimits { slots: Some(4), stall, ..StoryLimits::default() }),
    )
    .with_landing_deployment(Box::new([engine::LandingRule {
        sets: Box::new([]),
        connector: 0,
        kind: 4,
        enforce: true,
        pattern: authority::Pattern {
            segments: [b"forge".as_slice(), b"forge.example", b"org", b"repo", b"branch"].map(Box::from).into(),
            last: authority::Last::Open(b"temper".as_slice().into()),
        },
        ci: up_to_date,
        up_to_date,
        pull_request: true,
        gates: Box::new([]),
        approvals: Box::new([]),
    }]));
    let mut world = goal_branch::method(world);
    world.send(protocol::hello_slots(Token::new(7), 4, Box::new([])));
    let goal = goal_branch::assign_goal(&mut world, 92, goal_branch::goal_request(goal_branch::DEFAULT_WORDS));
    world.until(Until::Ready);
    let branch = format!("temper/{}/g{}", goal.task, goal.task).into_bytes().into_boxed_slice();
    let main = branch_tip(&mut world, &branch);
    (world, goal, branch, main)
}

pub(super) fn finish(world: &mut World, producer: &engine::Assignment) {
    let event = world.protocol.answer(
        Token::new(7),
        producer.task,
        producer.attempt,
        5,
        tasks::End::Finished {
            result: tasks::TaskResult::Change {
                raised: Box::new([]),
                title: tasks::ChangeTitle::new(b"Add change".as_slice().into()),
                connector: 0,
                kind: 2,
                resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
                words: b"pushed".as_slice().into(),
            },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    world.send(event);
}

pub(super) fn status(world: &mut World, head: u64, state: raw::Check) {
    assert_eq!(
        world.external(
            1,
            raw::Op::Write(raw::Write::Status {
                commit: head,
                context: b"build".as_slice().into(),
                state,
                description: Box::new([]),
                link: Box::new([]),
            })
        ),
        raw::Answer::Done
    );
}

pub(super) fn move_base(world: &mut World, branch: &[u8]) -> u64 {
    fake::advance(&mut world.fake, &world.fake_env, b"org/repo", branch, b"other", b"base moved", 1)
        .expect("base moved after the producer pushed")
}
