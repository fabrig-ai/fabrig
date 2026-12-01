use super::{forge, state, tasks};

#[test]
#[expect(
    clippy::disallowed_macros, clippy::match_like_matches_macro,
    reason = "the fixture matches phases without the step crate's disallowed macro"
)]
fn copy_states_follow_the_holder_the_asks_and_the_linked_change() {
    use forge::CopyState;
    const HEAD: [u8; 32] = [1; 32];
    const ONTO: [u8; 32] = [2; 32];
    let idle = tasks::Phase::Active(tasks::Active::Idle);
    let running = tasks::Phase::Active(tasks::Active::Running { attempt: 2 });
    let ended = tasks::Phase::Ended(tasks::Ending::Failed { reason: b"closed".as_slice().into() });
    let held_from_closing = tasks::Phase::Held {
        was: tasks::Was::Closing(tasks::Closing {
            stage: tasks::Stage::Delegates,
            ending: tasks::Ending::Failed { reason: b"closed".as_slice().into() },
        }),
        why: tasks::Hold::Waited,
        source: None,
    };
    let landing = forge::CopyChange { task: 31, offer: 2, landed: false, onto: None, commit: Some(HEAD) };
    let landed = forge::CopyChange { landed: true, onto: Some(ONTO), ..landing };
    let replay = forge::CopyDue::Replay { from: HEAD, onto: ONTO };
    for (phase, grace, asks, change, due, start, expected) in [
        (&idle, false, false, None, None, None, CopyState::Paused),
        (&running, false, false, None, None, None, CopyState::Pairing),
        (&idle, false, false, Some(landing), None, None, CopyState::Landing),
        (&running, false, true, Some(landing), None, None, CopyState::AsksYou),
        (&idle, false, false, Some(landed), Some(replay), None, CopyState::Landed),
        (&idle, false, false, Some(landed), Some(replay), Some(replay), CopyState::Paused),
        (&running, true, false, None, None, None, CopyState::Closed),
        (&held_from_closing, false, true, None, None, None, CopyState::Closed),
        (&ended, false, true, Some(landing), None, None, CopyState::Closed),
    ] {
        let mut copy = forge::CopyRecord::new(7, 1, HEAD);
        copy.change = change;
        copy.due = due;
        copy.turn = Some(forge::CopyTurn { attempt: 1, start });
        assert_eq!(
            state(
                &copy,
                grace || matches!(phase, tasks::Phase::Closing(_) | tasks::Phase::Ended(_) | tasks::Phase::Held { was: tasks::Was::Closing(_), .. }),
                if let tasks::Phase::Active(tasks::Active::Running { .. }) = phase { true } else { false },
                asks
            ),
            expected,
            "{phase:?}, asks: {asks}, change: {change:?}"
        );
    }
}
