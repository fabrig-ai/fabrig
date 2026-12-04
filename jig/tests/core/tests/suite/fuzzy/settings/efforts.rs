//! Cold cuts and keyed replay between effort edits (jig/docs/design/domain/testing.md, 4).

use crate::models::effort_replay::{
    Choice, Talk, advance, assert_holders, cold, introduce_level, remove_low, reorder, restore_levels, start,
};
use crate::settings::{conversation_answer, moving_change};
use crate::settings_support::{change, changed};
use jig_core_world::world::World;
use jig_domain_core::settings;
use jig_domain_people as people;
use skein_lib::Rng;
use skein_world::{sweep::cases, this_test};
use std::collections::BTreeMap;

fn checkpoint(world: &mut World, signed: u64, talks: [Talk; 3], revisions: [u32; 3], newest: u32) {
    assert_eq!(world.domain.settings().newest(), newest);
    let mut held = BTreeMap::from([(newest, 0)]);
    for (talk, revision) in talks.into_iter().zip(revisions) {
        talk.assert_state(world, signed, revision, None, newest, true);
        *held.entry(revision).or_default() += 1;
    }
    assert_holders(world, signed, &held.into_iter().collect::<Vec<_>>());
}

fn reply(newest: u32, moved: u32, stayed: u32) -> people::Reply {
    people::Reply::Outcome(people::Outcome::MovedToNewest { newest, moved, stayed })
}

#[test]
fn effort_edits_keep_the_same_names_and_exact_holders_through_replay() {
    cases(this_test!("effort_edits_keep_the_same_names_and_exact_holders_through_replay"), 1141..1153, |seed| {
        exercise(seed);
        Ok::<(), String>(())
    })
    .unwrap_or_else(|case| panic!("{case}"));
}

fn exercise(seed: u64) {
    let mut rng = Rng::new(seed);
    let low = if rng.below(2) == 0 { Choice::LowFirst } else { Choice::LowLater };
    let (mut world, mut signed, config) = start();
    let talks = std::array::from_fn(|i| {
        let talk = Talk::create(
            &mut world,
            signed,
            31 + u8::try_from(i).expect("three talks"),
            [Choice::High, low, Choice::Absent][i],
        );
        conversation_answer(&mut world, b"First answer");
        talk
    });
    checkpoint(&mut world, signed, talks, [1; 3], 1);

    let reordered = reorder(&world);
    moving_change(&mut world, signed, 34, 1, reordered);
    checkpoint(&mut world, signed, talks, [2; 3], 2);

    // The edit itself names the one conversation it makes incompatible. The
    // oracle does not ask the catalogue, charter resolver, or move predicate.
    let edits: [fn(&World) -> settings::Item; 2] = [remove_low, introduce_level];
    let first = usize::try_from(rng.below(2)).expect("two edits");
    let second = 1 - first;
    let first_blocked = first + 1;
    let second_blocked = second + 1;
    let first_edit = Box::new([edits[first](&world)]);
    changed(&change(&mut world, signed, 35, 2, first_edit.clone()), 3);
    checkpoint(&mut world, signed, talks, [2; 3], 3);

    let prepare_before_advance = rng.below(2) == 0;
    if prepare_before_advance {
        talks[first_blocked].prepare(&mut world, signed, 36, 2);
    }
    assert_eq!(advance(&mut world, signed, 37, 2), reply(3, 2, 1));
    if !prepare_before_advance {
        talks[first_blocked].prepare(&mut world, signed, 36, 2);
    }
    let mut revisions = [3; 3];
    revisions[first_blocked] = 2;
    checkpoint(&mut world, signed, talks, revisions, 3);

    let before_second_edit = rng.below(2) == 0;
    if before_second_edit {
        signed = cold(&mut world, &config);
        checkpoint(&mut world, signed, talks, revisions, 3);
    }
    let item = edits[second](&world);
    moving_change(&mut world, signed, 38, 3, item);
    revisions[0] = 4;
    checkpoint(&mut world, signed, talks, revisions, 4);
    if !before_second_edit {
        signed = cold(&mut world, &config);
        checkpoint(&mut world, signed, talks, revisions, 4);
    }

    // The same keys return their original decisions, not a stale edit or a move to revision 4.
    let before_replay = world.store.applied;
    changed(&change(&mut world, signed, 35, 2, first_edit), 3);
    assert_eq!(advance(&mut world, signed, 37, 2), reply(3, 2, 1));
    assert_eq!(world.store.applied, before_replay);
    checkpoint(&mut world, signed, talks, revisions, 4);
    talks[second_blocked].prepare(&mut world, signed, 39, 3);

    restore_levels(&mut world, signed, 40, 4);
    checkpoint(&mut world, signed, talks, revisions, 5);
    talks[0].prepare(&mut world, signed, 41, 5);
    revisions[0] = 5;
    checkpoint(&mut world, signed, talks, revisions, 5);
    let advancing = if rng.below(2) == 0 { [1, 2] } else { [2, 1] };
    for (i, request) in advancing.into_iter().zip(42..) {
        assert_eq!(advance(&mut world, signed, request, revisions[i]), reply(5, 1, 0));
        revisions[i] = 5;
        checkpoint(&mut world, signed, talks, revisions, 5);
    }
}
