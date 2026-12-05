//! The kept visit judged by the forge referee (temper/docs/design/playground.md, 9).

use temper_one_process_world::replay::{Replayed, whiteboard_arrival};
use temper_playground::stories::WHITEBOARD_RECORDING;

#[test]
#[ignore = "Whiteboard's kept log is recorded by hand, not per landing: record it, then run this"]
fn whiteboard_kept_log_replays_under_the_referee() {
    match whiteboard_arrival(WHITEBOARD_RECORDING) {
        Replayed::Complete => {}
        Replayed::Incomplete { why } => panic!("referee: {why}"),
        Replayed::Differs(differs) => panic!("Whiteboard replay differs at record {}", differs.line),
    }
}
