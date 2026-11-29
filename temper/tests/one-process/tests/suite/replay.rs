//! The kept visit judged by the forge referee (temper/docs/design/playground.md, 9).

use temper_one_process_world::replay::{Replayed, replay};
use temper_playground::stories::{A, A_RECORDING};

#[test]
#[ignore = "story A's kept log is recorded by hand, not per landing (2026-11-12): record it, then run this"]
fn story_a_kept_log_replays_under_the_referee() {
    let replayed = replay(&A, A_RECORDING);
    assert!(matches!(replayed, Replayed::Complete), "{replayed:#?}");
}
