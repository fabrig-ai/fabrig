//! Unlinked siblings land in seeded queue order (temper/docs/design/domain/forge/change/drift.md, 1).
use crate::goal_siblings::{BASE, land, pull_base, siblings};
use core::convert::Infallible;
use skein_world::{
    streams::{Stream, Streams},
    sweep::cases,
};

#[test]
fn four_siblings_land_in_seeded_order_with_pull_bases_at_push() {
    let test = skein_world::this_test!("four_siblings_land_in_seeded_order_with_pull_bases_at_push");
    cases(test, 1..=4, |seed| {
        let streams = Streams::new(seed);
        let mut rng = streams.rng(Stream::Workload, "goal siblings' queue order");
        let mut order = [51, 52, 53, 54];
        for last in (1..order.len()).rev() {
            let pick = rng.below(u64::try_from(last + 1).expect("queue length"));
            order.swap(last, usize::try_from(pick).expect("drawn queue position"));
        }
        let mut world = siblings(streams, &order, true);
        let original = world.branch(BASE);
        for (index, task) in order.into_iter().enumerate() {
            assert_eq!(pull_base(&world, task), original, "before change {task} takes its turn");
            land(&mut world, task, index != 0);
        }
        let tip = world.branch(BASE);
        for task in order {
            assert_eq!(
                world.commit_file(tip, format!("change-{task}").as_bytes()),
                Some(b"work for the goal".as_slice())
            );
        }
        world.check().expect("the forge world settles");
        Ok::<(), Infallible>(())
    })
    .unwrap_or_else(|case| panic!("{case}"));
}
