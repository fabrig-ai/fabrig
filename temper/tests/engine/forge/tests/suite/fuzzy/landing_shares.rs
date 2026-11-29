//! Seeded packing of sealed units (temper/docs/design/domain/landing-share.md, 3 and 8).
use super::super::trains::{recorded, shared_ready};
use core::convert::Infallible;
use skein_lib::Rng;
use skein_world::sweep::cases;
use temper_engine_domain_forge::{WaitingUnit, change_way::ChangeShare};
use temper_engine_forge_world::{
    REPO, World,
    landings::{self, CHANGE, LANDING, Trains},
};

const NAMES: [&[u8]; 3] = [b"night-batch", b"hand-it-over", b"quiet"];

struct Member {
    task: u64,
    way: u8,
    alone: bool,
    admits: Option<u8>,
    cap: Option<u16>,
}

type Members = Vec<(u64, u16)>;

fn draw(rng: &mut Rng) -> Vec<Vec<Member>> {
    let count = 2 + rng.below(3);
    let mut next = CHANGE;
    (0..count)
        .map(|index| {
            let room = 8 - (next - CHANGE) - (count - index - 1);
            (0..=rng.below(room.min(3)))
                .map(|_| {
                    let task = next;
                    next += 1;
                    Member {
                        task,
                        way: u8::try_from(rng.below(4)).expect("way index"),
                        alone: rng.below(8) == 0,
                        admits: (rng.below(3) == 0).then(|| u8::try_from(rng.below(8)).expect("way mask")),
                        cap: (rng.below(2) == 0).then(|| u16::try_from(1 + rng.below(5)).expect("drawn cap")),
                    }
                })
                .collect()
        })
        .collect()
}

// State the rule over complete queue prefixes, independently of the selector:
// each member's allow-list must cover the union of way names in all other units.
fn fits(prefix: &[Vec<Member>], batch: u16) -> bool {
    let total = prefix.iter().map(Vec::len).sum::<usize>();
    total <= usize::from(batch)
        && prefix.iter().enumerate().all(|(index, unit)| {
            let others = prefix.iter().enumerate().filter(|(i, _)| *i != index).flat_map(|(_, members)| members);
            let ways = others.fold(0, |bits, member| bits | (1 << member.way));
            unit.iter().all(|member| {
                !member.alone
                    && member.cap.is_none_or(|cap| total <= usize::from(cap))
                    && member.admits.is_none_or(|allowed| ways & !allowed == 0)
            })
        })
}

fn run(seed: u64, restart: bool) -> Vec<Members> {
    let mut rng = Rng::new(seed);
    let batch = u16::try_from(1 + rng.below(6)).expect("drawn batch");
    let mut waiting = draw(&mut rng);
    let mut world = landings::turn_in(World::batch_turn(seed, None));
    world.limit_landings(4);
    world.limit_landing_members(6);
    world.batch(batch);
    for member in waiting.iter().flatten() {
        let with = member.admits.map(|mask| {
            NAMES.iter().enumerate().filter(|(i, _)| mask & (1 << i) != 0).map(|(_, name)| (*name).into()).collect()
        });
        let share = if member.alone || with.is_some() || member.cap.is_some() {
            Some(ChangeShare { alone: member.alone, with, at_most: member.cap, combine: None })
        } else {
            None
        };
        shared_ready(&mut world, member.task, recorded(NAMES.get(usize::from(member.way)).copied(), share));
    }
    if restart {
        world.restart();
    }
    let mut trains = Trains::default();
    let mut landings = Vec::new();
    while !waiting.is_empty() {
        let count = (2..=waiting.len()).find(|n| !fits(&waiting[..*n], batch)).map_or(waiting.len(), |n| n - 1);
        let units: Vec<_> = waiting
            .iter()
            .map(|members| WaitingUnit {
                task: members[0].task,
                changes: members.iter().map(|member| member.task).collect(),
                refused: false,
            })
            .collect();
        let task = LANDING + u64::try_from(landings.len()).expect("drawn landing count");
        assert!(trains.judge_units(&mut world, REPO, b"main", &units), "seed {seed}: first unit always forms");
        let actual: Members = world.landing(task).landing.members.iter().map(|m| (m.change, m.unit)).collect();
        let expected: Members = waiting
            .drain(..count)
            .enumerate()
            .flat_map(|(number, members)| {
                members.into_iter().map(move |m| (m.task, u16::try_from(number).expect("drawn unit count")))
            })
            .collect();
        assert_eq!(actual, expected, "seed {seed}, batch {batch}, landing {task}");
        assert_eq!(trains.held, []);
        landings.push(actual);
        if !waiting.is_empty() {
            world.ended_landing_fixture(task);
        }
    }
    landings
}

#[test]
fn seeded_shares_pack_the_queue_prefix_and_replay_after_restart() {
    let test = skein_world::this_test!("seeded_shares_pack_the_queue_prefix_and_replay_after_restart");
    cases(test, 1..65, |seed| {
        assert_eq!(run(seed, false), run(seed, true), "seed {seed} replays");
        Ok::<(), Infallible>(())
    })
    .unwrap_or_else(|case| panic!("{case}"));
}
