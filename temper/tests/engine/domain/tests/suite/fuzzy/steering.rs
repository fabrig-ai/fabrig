//! Seeded turns and landing requests for a chat's milestone (temper/docs/design/domain/milestones.md, 11).
use crate::forge_routes::{
    goal_landing, live_task,
    work::copies::{
        first_turn,
        steering::{Story, add_after, push_goal_work},
    },
};
use skein_forge::api::Write;
use skein_lib::{Rng, Token, Wall};
use temper_engine_domain_world::protocol;

const GOALS: usize = 3; // A, B and C in the accepted offer.
const PATHS: [&[u8]; GOALS] = [b"layout.txt", b"read.txt", b"pages.txt"];
const CHANNEL: Token = Token::new(7);
const AMEND_B: u64 = 190;
const AMEND_C: u64 = 191;
const FIRST_TURN: u32 = 1;
// These seeds exercise all four amendment positions and out-of-order finishes.
const SEEDS: [u64; 8] = [0, 1, 2, 3, 4, 5, 6, 9];
const REPLAY: u64 = 4;

#[derive(Debug, PartialEq, Eq)]
struct Walk {
    turns: [usize; GOALS],
    amend_at: usize,
    requests: [usize; GOALS],
    writes: Vec<Write>,
    ends: [Wall; GOALS],
}

fn order(rng: &mut Rng) -> [usize; GOALS] {
    let mut order = [0, 1, 2];
    for i in (1..GOALS).rev() {
        order.swap(i, usize::try_from(rng.below((i + 1).try_into().expect("goal count"))).expect("goal index"));
    }
    order
}

fn walk(seed: u64) -> Walk {
    let mut rng = Rng::new(seed);
    let turns = order(&mut rng);
    let amend_at =
        usize::try_from(rng.below((GOALS + 1).try_into().expect("goal count plus one"))).expect("turn index");
    let requests = order(&mut rng);
    let mut story = Story::new();
    let [a, b, c] = story.goals;
    let runs = story.goals.map(|goal| first_turn(&mut story.world, goal));
    assert!(story.goals.iter().all(|goal| live_task(&story.world, *goal).dependencies.is_empty()));
    for step in 0..=GOALS {
        if step == amend_at {
            let chat = story.steer();
            add_after(&mut story.world, &chat, story.milestone, b, a, AMEND_B);
            add_after(&mut story.world, &chat, story.milestone, c, b, AMEND_C);
        }
        if let Some(&next) = turns.get(step) {
            let run = &runs[next];
            story.world.send(protocol::turn(
                CHANNEL,
                run.task,
                run.attempt,
                FIRST_TURN,
                0,
                None,
                b"Working on the goal",
            ));
            story.world.drain_cut();
        }
    }

    let world = &mut story.world;
    // Let every run ask before any goal can finish landing. These runs were
    // already claimed when amended; their added waits gate their closers.
    world.held_merge_calls = Some(Vec::new());
    for i in requests {
        let run = &runs[i];
        push_goal_work(world, run, PATHS[i], b"Implemented the agreed goal");
        goal_landing::report_read_goal(world, run);
        world.drain_cut();
    }
    assert_eq!(live_task(world, b).waiting_on.as_ref(), [a], "seed {seed}");
    assert_eq!(live_task(world, c).waiting_on.as_ref(), [b], "seed {seed}");
    assert!(
        live_task(world, b).closer.is_none() && live_task(world, c).closer.is_none(),
        "seed {seed}: no early closer"
    );
    world.release_merge_calls();
    let pulls =
        runs.each_ref().map(|run| goal_landing::wait_reviewed_goal_landing(world, run).pull.expect("landed pull"));
    let merged: Vec<u64> = world
        .writes
        .iter()
        .filter_map(|write| match write {
            Write::Merge { number, .. } => Some(*number),
            _ => None,
        })
        .collect();
    assert_eq!(merged, pulls, "seed {seed}: land A, B, C despite requests {requests:?}");
    let ends =
        story.goals.map(|goal| goal_landing::ended(world, goal).expect("goal ended").ended_at.expect("end time"));
    let writes = world.writes.clone();
    story.world.close();
    Walk { turns, amend_at, requests, writes, ends }
}

#[test]
fn amended_milestone_goals_land_in_dependency_order() {
    let mut amendment_positions = [false; GOALS + 1];
    let mut requested_out_of_order = false;
    for seed in SEEDS {
        let evidence = walk(seed);
        amendment_positions[evidence.amend_at] = true;
        requested_out_of_order |= evidence.requests != [0, 1, 2];
        if seed == REPLAY {
            assert_eq!(evidence, walk(seed), "turns, requests, forge writes and goal ends replay");
        }
    }
    assert_eq!(amendment_positions, [true; GOALS + 1]);
    assert!(requested_out_of_order);
}
