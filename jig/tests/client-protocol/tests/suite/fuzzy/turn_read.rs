use crate::turn_read::{ReplayFixture, check_replay_archives};
use skein_lib::Rng;
use skein_world::{sweep::cases, this_test};
use std::convert::Infallible;

const FIRST_SEED: u64 = 8700;
const SEEDS: u64 = 24;
// Vary spare carry room around the raw and cleared bounds.
const SPARE_BYTES: u64 = 7;

#[test]
fn mixed_replay_keeps_one_withholding_pattern_on_both_reads() {
    use ReplayFixture::{Malformed, Reasoning, Unrelated};
    cases(
        this_test!("mixed_replay_keeps_one_withholding_pattern_on_both_reads"),
        FIRST_SEED..FIRST_SEED + SEEDS,
        |seed| {
            let mut rng = Rng::new(seed);
            let reasoning = Reasoning {
                pad: usize::try_from(rng.between(0, 64)).expect("small draw"),
                quotes: usize::try_from(rng.between(0, 96)).expect("small draw"),
            };
            let extra = if rng.chance(500) { Malformed } else { reasoning };
            let mut replay = [Malformed, reasoning, Unrelated, extra];
            for last in (1..replay.len()).rev() {
                let pick = rng.between(0, u64::try_from(last).expect("index fits"));
                replay.swap(usize::try_from(pick).expect("small draw"), last);
            }
            let spare = u32::try_from(rng.between(0, SPARE_BYTES)).expect("small draw");
            check_replay_archives(&replay, rng.chance(500), rng.chance(500), spare, rng.chance(500));
            Ok::<(), Infallible>(())
        },
    )
    .expect("ordinary blocks and withholding survive varied replay");
}

#[test]
fn display_room_never_changes_the_ordinary_projection_or_window_order() {
    use crate::turn_read::check_display_window;
    use ReplayFixture::{Malformed, Reasoning, Unrelated};
    cases(this_test!("display_room_never_changes_the_ordinary_projection_or_window_order"), 8780..8804, |seed| {
        let mut rng = Rng::new(seed);
        let draws = usize::try_from(rng.between(0, 5)).expect("small draw");
        let mut replay = [Malformed; 5];
        for block in &mut replay[..draws] {
            *block = match rng.between(0, 3) {
                0 => Malformed,
                1 => Unrelated,
                _ => Reasoning {
                    pad: usize::try_from(rng.between(0, 64)).expect("small draw"),
                    quotes: usize::try_from(rng.between(0, 32)).expect("small draw"),
                },
            };
        }
        let calls = u32::try_from(rng.between(0, 4)).expect("small draw");
        let blocks = u32::try_from(rng.between(1, 12)).expect("small draw");
        let text = if rng.chance(333) { 4096 } else { u32::try_from(rng.between(1, 174)).expect("small draw") };
        let bytes = rng.between(1, 4096);
        let mut position = 0;
        let positions = std::array::from_fn(|_| {
            position += rng.between(1, 16);
            position
        });
        check_display_window(&replay[..draws], calls, blocks, text, bytes, positions);
        Ok::<(), Infallible>(())
    })
    .expect("optional blocks cannot displace ordinary content");
}
