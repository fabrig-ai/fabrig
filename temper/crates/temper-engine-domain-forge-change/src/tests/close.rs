//! Close producers.
use super::*;

const TIPS: crate::CloseAt = crate::CloseAt { branch: HEAD, landing: BASE, asked: true, refused: None, outdated: None };
const REFUSAL: crate::CloseAt = crate::CloseAt { refused: Some(crate::CloseRefused { counts: None }), ..TIPS };

fn close(requested: bool) -> (Change, Facts) {
    let mut c = change(State::Producing { requested });
    c.last_head = None;
    let mut f = facts();
    f.branch = None;
    f.pull = Pull::Missing;
    f.close = true;
    f.close_tips = Some(TIPS);
    f.delegate = requested.then_some(Delegate::Close);
    (c, f)
}

#[test]
fn a_close_changes_producer_is_the_close_job() {
    let (c, f) = close(false);
    let next = decide(&c, &f, &heard());
    assert_eq!(next.decision, Decision::Delegate(Delegate::Close));
    assert_eq!(next.change.state, State::Producing { requested: true });
}

#[test]
fn a_close_waits_while_its_closer_waits_for_work() {
    let (c, f) = close(false);
    let h = Heard { closer_waiting: true, ..heard() };
    let next = decide(&c, &f, &h);
    assert_eq!(next.decision, Decision::Wait { until: None });
    assert_eq!(next.change.state, c.state);
}

#[test]
fn a_close_with_unchanged_tips_holds_on_its_refusal() {
    let (c, mut f) = close(false);
    f.close_at = Some(REFUSAL);
    let h = Heard { delegate: Status::Failed, ..heard() };
    let next = decide(&c, &f, &h);
    assert_eq!(next.decision, Decision::ReplayJudgement(crate::Replay::CloseRefused { branch: HEAD, landing: BASE }));
    assert_eq!(
        next.change.state,
        State::Held {
            was: Box::new(State::Producing { requested: true }),
            hold: crate::Hold::new(Cause::CloseRefused, at(1))
        }
    );
}

#[test]
fn a_refused_close_restarts_if_either_tip_moved() {
    let (c, mut f) = close(false);
    f.close_at = Some(REFUSAL);
    let h = Heard { delegate: Status::Failed, ..heard() };
    for tips in [crate::CloseAt { branch: NEW, ..TIPS }, crate::CloseAt { landing: NEW, ..TIPS }] {
        f.close_tips = Some(tips);
        assert_eq!(decide(&c, &f, &h).decision, Decision::Delegate(Delegate::Close));
    }
}

#[test]
fn a_close_without_fresh_tips_waits() {
    let (c, mut f) = close(false);
    f.close_at = Some(TIPS);
    f.close_tips = None;
    let h = Heard { delegate: Status::Failed, ..heard() };
    assert_eq!(decide(&c, &f, &h).decision, Decision::Wait { until: None });
}

#[test]
fn a_close_with_a_head_opens_without_a_producer() {
    let (c, mut f) = close(false);
    f.branch = Some(NEW);
    let next = decide(&c, &f, &heard());
    assert_eq!(next.decision, Decision::None);
    assert_eq!(next.change.state, State::Opening { requested: false });
    assert_eq!(next.change.last_head, Some(NEW));
}

#[test]
fn a_close_job_that_pushed_nothing_ends_with_no_change() {
    let (c, f) = close(true);
    let h = Heard { delegate: Status::Passed, ..heard() };
    let next = decide(&c, &f, &h);
    assert_eq!(next.decision, Decision::NoChange);
    assert_eq!(next.change.state, State::NoChange { words: b"Nothing to settle.".as_slice().into() });
}

#[test]
fn an_outdated_close_job_ends_without_a_hold() {
    use crate::CloseOutdated;
    const BRANCH: [u8; 32] =
        [0xc0, 0xff, 0xee, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];
    for (finding, words) in [
        (CloseOutdated::Window, b"The close check didn't judge the goal's branch at c0ffee000001: it holds none of the commits main's published counts cover; it asks for the goal's catch-up from main.".as_slice()),
        (CloseOutdated::Ancestry, b"The close check didn't judge the goal's branch at c0ffee000001: its ancestry was incomplete; it asks for the goal's catch-up from main.".as_slice()),
    ] {
        let (c, mut f) = close(true);
        f.close_at = Some(crate::CloseAt { branch: BRANCH, outdated: Some(finding), ..TIPS });
        let h = Heard { delegate: Status::Passed, ..heard() };
        let next = decide(&c, &f, &h);
        assert_eq!(next.decision, Decision::NoChange);
        assert_eq!(next.change, Change { state: State::NoChange { words: words.into() }, ..c });
    }
}

#[test]
fn a_close_job_that_pushed_moves_the_change_to_opening() {
    let (c, mut f) = close(true);
    f.branch = Some(NEW);
    assert_eq!(decide(&c, &f, &heard()).change.state, State::Producing { requested: true });
    let h = Heard { delegate: Status::Passed, ..heard() };
    let next = decide(&c, &f, &h);
    assert_eq!(next.change.state, State::Opening { requested: false });
    assert_eq!(next.change.last_head, Some(NEW));
}

#[test]
fn a_failed_close_job_holds_the_producer() {
    let (c, mut f) = close(true);
    f.branch = Some(NEW);
    let h = Heard { delegate: Status::Failed, ..heard() };
    let next = decide(&c, &f, &h);
    assert_eq!(next.decision, Decision::Hold(Cause::Failed));
    assert_eq!(next.change.state, State::Held { was: Box::new(c.state), hold: crate::Hold::new(Cause::Failed, at(1)) });
}

fn held_close(cause: Cause) -> Change {
    let mut held = change(State::Held {
        was: Box::new(State::Producing { requested: true }),
        hold: crate::Hold::new(cause, at(1)),
    });
    held.last_head = None;
    held
}

/// A held close's release reads the tips again: the refusal stands only while neither tip moved and the release is
/// no measurement; any other release, and a broken close's, asks the check afresh.
#[test]
fn a_released_close_asks_again_unless_its_refusal_stands_at_unchanged_tips() {
    let moved_main = crate::CloseAt { landing: NEW, ..TIPS };
    let moved_goal = crate::CloseAt { branch: NEW, ..TIPS };
    for (cause, close_at, tips, measure, replayed) in [
        (Cause::CloseRefused, REFUSAL, TIPS, false, true),
        (Cause::CloseRefused, REFUSAL, TIPS, true, false),
        (Cause::CloseRefused, REFUSAL, moved_main, false, false),
        (Cause::CloseRefused, REFUSAL, moved_goal, false, false),
        (Cause::Failed, TIPS, TIPS, false, false),
    ] {
        let (_, mut f) = close(false);
        f.close_at = Some(close_at);
        f.close_tips = Some(tips);
        f.measure = measure;
        let h = Heard { delegate: Status::Failed, ..heard() };
        let next = decide(&released(&held_close(cause), at(2)), &f, &h);
        let case = format!("{cause:?} against {tips:?}, measuring: {measure}");
        if replayed {
            assert_eq!(
                next.decision,
                Decision::ReplayJudgement(crate::Replay::CloseRefused { branch: HEAD, landing: BASE }),
                "{case}"
            );
            continue;
        }
        assert_eq!(next.change.state, State::Producing { requested: false }, "{case}");
        if measure {
            // The engine clears the refusal a measurement is to judge afresh, as it steps the released change.
            f.close_at = Some(TIPS);
        }
        let again = decide(&next.change, &f, &h);
        assert_eq!(again.decision, Decision::Delegate(Delegate::Close), "{case}");
    }
}
