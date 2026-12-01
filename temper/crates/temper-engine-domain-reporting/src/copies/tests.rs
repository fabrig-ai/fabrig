use super::{forge, state, tasks};

#[test]
#[expect(
    clippy::match_like_matches_macro,
    reason = "the fixture matches phases without the step crate's disallowed macro"
)]
fn copy_states_follow_the_holder_the_asks_and_the_linked_change() {
    use forge::CopyState;
    const HEAD: [u8; 32] = [1; 32];
    const ONTO: [u8; 32] = [2; 32];
    let idle = tasks::Phase::Active(tasks::Active::Idle);
    let running = tasks::Phase::Active(tasks::Active::Running { attempt: 2 });
    let ended = tasks::Phase::Ended(tasks::Ending::Failed { reason: b"closed".as_slice().into() });
    let landing = forge::CopyChange { task: 31, offer: 2, landed: false, onto: None, commit: Some(HEAD) };
    let landed = forge::CopyChange { landed: true, onto: Some(ONTO), ..landing };
    let replay = forge::CopyDue::Replay { from: HEAD, onto: ONTO };
    for (phase, asks, change, due, start, expected) in [
        (&idle, false, None, None, None, CopyState::Paused),
        (&running, false, None, None, None, CopyState::Pairing),
        (&idle, false, Some(landing), None, None, CopyState::Landing),
        (&running, true, Some(landing), None, None, CopyState::AsksYou),
        (&idle, false, Some(landed), Some(replay), None, CopyState::Landed),
        (&idle, false, Some(landed), Some(replay), Some(replay), CopyState::Paused),
        (&ended, true, Some(landing), None, None, CopyState::Closed),
    ] {
        let mut copy = forge::CopyRecord::new(7, 1, HEAD);
        copy.change = change;
        copy.due = due;
        copy.turn = Some(forge::CopyTurn { attempt: 1, start });
        assert_eq!(
            state(
                &copy,
                if let tasks::Phase::Ended(_) = phase { true } else { false },
                if let tasks::Phase::Active(tasks::Active::Running { .. }) = phase { true } else { false },
                asks
            ),
            expected,
            "{phase:?}, asks: {asks}, change: {change:?}"
        );
    }
}
