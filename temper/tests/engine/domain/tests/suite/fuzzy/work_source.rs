//! Direct starts choose from the offered order (temper/docs/design/domain/forge/change/opened.md, 2).
use crate::forge_routes::work::{handed_ways, push_source, source_request, start_source};
use jig_domain_core::test_access;
use skein_lib::Rng;
use skein_world::sweep::cases;
use std::convert::Infallible;
use temper_engine_domain::commit_text;
use temper_engine_domain_forge::WorkOutcome;
use temper_engine_forge_world::translate;

const SEEDS: u64 = 8;
const SOURCE: &[u8] = b"pushed/example";
const COPY: &[u8] = b"temper/7/p7";
const LAND: &[u8] = b"land";
const SHIP: &[u8] = b"ship";
const GOAL: &[u8] = b"goal";

fn run(seed: u64) {
    let mut draws = Rng::new(seed);
    let (offers, first) = if draws.below(2) == 0 {
        (b"offer = ['goal', 'ship', 'land']\n".as_slice(), SHIP)
    } else {
        (b"offer = ['land', 'goal', 'ship']\n".as_slice(), LAND)
    };
    let mut world = handed_ways(offers);
    let base = world.main_tip();
    let head = push_source(&mut world, SOURCE, base);
    let at = commit_text(&translate::commit(head));
    let key_start = 100 + u8::try_from(draws.below(40)).expect("key range");
    for (offset, named) in [None, Some(LAND), None, Some(SHIP), None, Some(GOAL)].into_iter().enumerate() {
        let key = key_start + u8::try_from(offset).expect("six requests");
        let (source, commit) = match draws.below(4) {
            0 => (None, None),
            1 => (Some(COPY), None),
            2 => (Some(SOURCE), None),
            _ => (Some(SOURCE), Some(at.clone())),
        };
        let mut call = source_request(named, source.unwrap_or(SOURCE), commit);
        if source.is_none() {
            call.from = None;
        }
        let expected = match (named, source) {
            (None | Some(GOAL), None) => Some(GOAL),
            (None, Some(SOURCE)) => Some(first),
            (Some(way), Some(SOURCE)) if way != GOAL => Some(way),
            _ => None,
        };
        let before = world.root.deployment().tasks;
        let answer = start_source(&mut world, key, call.clone());
        match (&answer, expected) {
            (WorkOutcome::Started { task, way, .. }, Some(expected)) => {
                assert_eq!(way.as_ref(), expected, "seed {seed}");
                let kept = test_access::core(world.root.test_engine()).work(*task).expect("kept work");
                assert_eq!(kept.name.as_ref(), expected, "seed {seed}");
                assert_eq!(world.root.deployment().tasks, before + 1);
            }
            (WorkOutcome::Refused { .. }, None) => assert_eq!(world.root.deployment().tasks, before),
            other => panic!("seed {seed}, key {key}, expected the way or its refusal: {other:?}"),
        }
        // Force a second dispatch instead of matching the first recorded reply.
        world.work_answers.as_mut().expect("recording work answers").clear();
        let before_retry = world.root.deployment().tasks;
        assert_eq!(start_source(&mut world, key, call), answer);
        assert_eq!(world.root.deployment().tasks, before_retry, "replayed key {key}");
    }
    assert_eq!(world.fake.branch(b"org/repo", SOURCE), Some(head));
    world.close();
}

#[test]
fn pushed_start_selection_and_keys() {
    cases(skein_world::this_test!("pushed_start_selection_and_keys"), 0..SEEDS, |seed| {
        run(seed);
        Ok::<(), Infallible>(())
    })
    .unwrap_or_else(|case| panic!("{case}"));
}
