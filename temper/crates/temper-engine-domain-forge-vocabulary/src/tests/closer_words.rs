//! A closer's hold words for an outdated close, an ended catch-up and the branch reason of an ended step.
use crate::Ending;
use crate::closer_words::{branch_reason, catch_up_ended, outdated};
use temper_engine_domain_forge_change::{Cause, CloseAt, CloseOutdated};

const CLOSE: u64 = 20;
const CATCH_UP: u64 = 21;
const AT: CloseAt = CloseAt {
    branch: [0x12; 32],
    landing: [0xab; 32],
    asked: true,
    refused: None,
    outdated: Some(CloseOutdated::Window),
};
const WINDOW: &str = "it holds none of the commits main's published counts cover";
const UPDATE: &str =
    "Catch the goal up from main with a change naming main's tip and release the closer, or release it to";

#[test]
fn a_close_outdated_again_after_its_catch_up_names_both_changes() {
    for (finding, why) in [(CloseOutdated::Window, WINDOW), (CloseOutdated::Ancestry, "its ancestry was incomplete")] {
        let words = outdated(CLOSE, b"main", AT, finding, Ok((CATCH_UP, [0xcd; 32])));
        assert_eq!(
            words.as_ref(),
            format!(
                "the close step's change T20 found the goal's branch at 121212121212 outdated again, after its catch-up from main at cdcdcdcdcdcd, change T21, landed: {why}. {UPDATE} close again as it stands."
            )
            .as_bytes()
        );
    }
}

#[test]
fn a_catch_up_that_ended_without_landing_names_its_ending_and_the_outdated_close() {
    for (ended, words) in [
        (Some(Ending::Cancelled), "cancelled"),
        (Some(Ending::Failed { line: b"merge broke\nsecond line".as_slice().into() }), "failed: merge broke"),
        (Some(Ending::NoChange), "with no change"),
        (None, "without an ending account"),
    ] {
        assert_eq!(
            catch_up_ended(CATCH_UP, ended, CLOSE, b"main", AT, CloseOutdated::Window).as_ref(),
            format!(
                "the catch-up from main at abababababab, change T21, ended {words}, after the close step's change T20 found the goal's branch at 121212121212 outdated: {WINDOW}. {UPDATE} catch up again."
            )
            .as_bytes()
        );
    }
}

#[test]
fn a_step_ended_in_a_hold_on_its_branch_names_the_reason_and_a_stall_names_none() {
    // cause the change was held for when it ended, the reason its closer's hold words name
    for (held, reason) in [
        (Some(Cause::Repairs), Some(b"repairs".as_slice())),
        (Some(Cause::Runner), Some(b"its CI runner's re-runs".as_slice())),
        (Some(Cause::Resolutions), Some(b"conflict resolutions".as_slice())),
        (Some(Cause::Rejected), Some(b"a rejection".as_slice())),
        (Some(Cause::PullClosed), Some(b"its pull request closed".as_slice())),
        (Some(Cause::BranchMissing), Some(b"its branch missing".as_slice())),
        (Some(Cause::Stalled), None),
        (Some(Cause::Updates), None),
        (Some(Cause::BranchMoved), None),
        (Some(Cause::Retargeted), None),
        (Some(Cause::Failed), None),
        (Some(Cause::RedStands), None),
        (Some(Cause::CloseRefused), None),
        (Some(Cause::Questions), None),
        (None, None),
    ] {
        assert_eq!(branch_reason(held), reason, "{held:?}");
    }
}
