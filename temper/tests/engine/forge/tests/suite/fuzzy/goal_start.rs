//! A pushed source stays the person's across retries and restarts (temper/docs/design/domain/forge/change/opened.md, 3).
use skein_forge::api::{Op, Read, Write};
use skein_lib::{Duration, Rng};
use std::convert::Infallible;
use temper_engine_domain_forge as top;
use temper_engine_forge_world::{
    LIMITS, REPO, World,
    restarts::{BRANCH, GOAL, goal_name},
    translate,
};

const MAIN: &[u8] = b"main";
const SOURCE: &[u8] = b"person-edit";
const ENTRY: u64 = 1;
const PROJECT: u32 = 5;
const READ_STEPS: u32 = 200;
const SETTLE: u64 = 5;

fn source() -> top::GoalBase {
    top::GoalBase::Source { project: PROJECT, branch: SOURCE.into(), at: None }
}

fn moves_and_restarts_after_observation(seed: u64) {
    let mut rng = Rng::new(seed);
    let mut world = World::new(seed);
    world.adopt();
    world.produce_on(SOURCE, MAIN);
    for _ in 0..rng.below(3) {
        world.push_as(SOURCE, b"before", b"pushed before taking", 2);
    }
    let expected = world.branch(SOURCE);
    world.hold_task(GOAL);
    world.lose_writes();
    world.event(top::Event::HoldGoal { entry: ENTRY, task: GOAL, resource: goal_name(), base: source() });
    let horizon = world.now().saturating_add(Duration::from_secs(SETTLE));
    for _ in 0..READ_STEPS {
        if matches!(world.stored().get(&top::Key::Hold(goal_name())),
            Some(top::Stored::Hold(hold)) if hold.start_head == Some(translate::commit(expected)))
        {
            break;
        }
        assert!(world.step_until(horizon), "seed {seed}: no source observation before the horizon");
    }
    let hold = world.hold(&goal_name()).expect("the work's branch hold");
    assert_eq!(hold.start_head, Some(translate::commit(expected)));
    assert!(!world.has_branch(BRANCH));
    let first_calls = world.take_calls();
    assert_eq!(first_calls.iter().filter(|op| is_source_read(op)).count(), 1);
    for _ in 0..rng.between(1, 3) {
        world.push_as(SOURCE, b"after", b"pushed after taking", 2);
    }
    let latest = world.branch(SOURCE);
    for _ in 0..rng.below(3) {
        world.restart();
        world.bind_goal_base(goal_name(), source());
    }
    world.answer_writes();
    world.run_for(SETTLE);
    assert_eq!(world.branch(BRANCH), expected, "seed {seed}: kept source head");
    assert_eq!(world.branch(SOURCE), latest, "seed {seed}: source stays the person's");
    assert_eq!(world.domain().close_base(REPO, BRANCH, &LIMITS).as_deref(), Some(MAIN));
    let calls = world.take_calls();
    assert!(calls.iter().all(|op| !is_source_read(op)), "seed {seed}: no re-reading a kept source");
    assert!(first_calls.iter().chain(&calls).all(|op| !matches!(op,
        Op::Write(Write::CreateBranch { branch, .. } | Write::DeleteBranch { branch }) if branch.as_ref() == SOURCE
    )));
}

fn is_source_read(op: &Op) -> bool {
    matches!(op, Op::Read(Read::Branch { branch }) if branch.as_ref() == SOURCE)
}

#[test]
fn a_kept_pushed_head_survives_seeded_moves_and_restarts() {
    let test = skein_world::this_test!("a_kept_pushed_head_survives_seeded_moves_and_restarts");
    skein_world::sweep::cases(test, 0..8, |seed| {
        moves_and_restarts_after_observation(seed);
        Ok::<(), Infallible>(())
    })
    .expect("source pin survives every cut");
}
