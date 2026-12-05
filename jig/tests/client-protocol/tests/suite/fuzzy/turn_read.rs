use crate::turn_read::{ReplayFixture, check_replay_archives};
use skein_lib::Rng;
use skein_world::{sweep::cases, this_test};
use std::convert::Infallible;

const FIRST_SEED: u64 = 8700;
const SEEDS: u64 = 24;
// The whole turn just fits or has at most seven excess bytes.
const SPARE_BYTES: u64 = 7;

#[test]
fn mixed_replay_keeps_one_withholding_pattern_on_both_reads() {
    use ReplayFixture::{Malformed, Reasoning, Unrelated};
    cases(
        this_test!("mixed_replay_keeps_one_withholding_pattern_on_both_reads"),
        FIRST_SEED..FIRST_SEED + SEEDS,
        |seed| {
            let mut rng = Rng::new(seed);
            let extra = if rng.chance(500) { Malformed } else { Reasoning };
            let mut replay = [Malformed, Reasoning, Unrelated, extra];
            for last in (1..replay.len()).rev() {
                let pick = rng.between(0, u64::try_from(last).expect("index fits"));
                replay.swap(usize::try_from(pick).expect("small draw"), last);
            }
            let spare = u32::try_from(rng.between(0, SPARE_BYTES)).expect("small draw");
            check_replay_archives(&replay, rng.chance(500), spare);
            Ok::<(), Infallible>(())
        },
    )
    .expect("ordinary blocks and withholding survive varied replay");
}
