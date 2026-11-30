use crate::parties::words::{count, done, person_delegate, seed_words, seen, word};
use jig_core_world::{
    fixtures,
    world::{Setup, World},
};
use jig_domain_core::{documents::InboxObject, reads::Group};
use jig_domain_people::Role;
use jig_domain_tasks::{Passed, PersonAddress};
use skein_lib::Rng;
use skein_world::{sweep::cases, this_test};

#[test]
fn words_needs_follow_the_held_rows_across_seeded_arrivals_seens_and_restarts() {
    cases(this_test!("words_needs_follow_the_held_rows_across_seeded_arrivals_seens_and_restarts"), 391..395, |seed| {
        let mut rng = Rng::new(seed);
        let (configuration, limits) = crate::person_support::person_world_fixture(seed);
        let mut world = World::new(Setup { seed, configuration: Some(configuration), limits, ..Setup::default() });
        world.reads = Some(jig_core_world::reads::Parties::new(world.store.applied));
        let owner = world.sign_in.expect("owner signed in");
        let other = fixtures::second_party(&mut world, b"another holder", Role::Owner);
        let run = world.assignments[0];
        let person = person_delegate(&mut world, run, 1, PersonAddress::Role(Role::Owner.number()));
        let tasks = [run.0, person];
        let mut held = [Vec::new(), Vec::new()];
        for step in 1..=12_u8 {
            let lane = usize::try_from(rng.below(2)).expect("two tasks");
            let task = tasks[lane];
            match rng.below(3) {
                0 if held[lane].len() < 3 => {
                    held[lane].push(u64::from(step));
                    let passed = (lane == 0).then_some(Passed { task, requester: true });
                    let words = held[lane].iter().map(|&number| word(number, passed)).collect();
                    seed_words(&mut world, task, words);
                    world.restart_with(crate::person_support::person_world_fixture(seed).0);
                }
                1 => {
                    let through = rng.below(u64::from(step) + 1);
                    let viewer = if lane == 1 && rng.below(2) == 0 { other } else { owner };
                    let mark = seen(&mut world, viewer, 161 + step, task, through);
                    done(&world, mark);
                    held[lane].retain(|&number| number > through);
                }
                _ => world.restart_with(crate::person_support::person_world_fixture(seed).0),
            }
            for (viewer, from) in [(owner, 0), (other, 1)] {
                let mut expected: Vec<_> = held[from..].iter().flatten().copied().collect();
                expected.sort_unstable();
                let mut actual: Vec<_> = fixtures::inbox_objects(&mut world, viewer, Group::Words)
                    .into_iter()
                    .map(|object| {
                        let InboxObject::Words { message } = object else { panic!("words group: {object:?}") };
                        message
                    })
                    .collect();
                actual.sort_unstable();
                assert_eq!(actual, expected, "seed {seed}, step {step}, viewer {viewer}");
                assert_eq!(usize::try_from(count(&mut world)).expect("word count"), expected.len());
            }
        }
        Ok::<(), String>(())
    })
    .expect("each seeded words scenario follows its model");
}
