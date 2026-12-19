//! The words a close that did not judge the goal, or that refused it again, leaves its hold.
use crate::close::failed_words;
use crate::hold_account::replay;
use temper_engine_domain_forge_change as change;

const OLDER: &[u8] = b"exit 2: the goal is older than main's last twenty landings; update from main and close again";

#[test]
fn a_close_job_that_failed_or_was_lost_holds_without_judging_the_goal() {
    // detail, whether the job failed, whether its runner was lost, the hold's words
    for (detail, failed, lost, words) in [
        (
            OLDER,
            true,
            false,
            "the close check broke and didn't judge the goal: exit 2: the goal is older than main's last twenty landings; update from main and close again; its release runs it again.",
        ),
        (
            OLDER,
            true,
            true,
            "the close check's runner was lost and didn't judge the goal: exit 2: the goal is older than main's last twenty landings; update from main and close again; its release runs it again.",
        ),
        (
            OLDER,
            false,
            false,
            "the close check broke and didn't judge the goal: it finished with exit 2: the goal is older than main's last twenty landings; upda; its release runs it again.",
        ),
    ] {
        assert_eq!(failed_words(detail, failed, lost).as_ref(), words.as_bytes(), "failed {failed}, lost {lost}");
    }
}

#[test]
fn a_refused_close_with_unchanged_tips_replays_its_refusal_under_the_tips_it_stands_at() {
    let account = b"the close check refused the goal's branch at 121212121212, against main at abababababab with counts 333333333333: test A::rules rule_00; it checks again once the goal's branch or main moves.";
    let replayed = replay(change::Replay::CloseRefused { branch: [0x12; 32], landing: [0xab; 32] }, account, b"");
    assert_eq!(
        replayed.as_ref(),
        skein_lib::bytes::concat(&[
            b"not measured again: the goal's branch is at 121212121212 and main at abababababab, as when its close check refused; it checks again once either moves.\n\n",
            account,
        ])
        .as_ref()
    );
}
