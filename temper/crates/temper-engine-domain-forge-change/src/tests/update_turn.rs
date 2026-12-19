//! A change behind its base takes the base's commit on its turn, and a released updates hold takes a fresh allowance.
use super::*;
use crate::{ReleaseTrigger, Way};

fn behind() -> Facts {
    Facts { contains_base: Status::Failed, ..facts() }
}

#[test]
fn a_green_change_behind_its_base_updates_only_on_its_turn() {
    for (state, first, owns_turn, expected) in [
        (State::Queued { head: HEAD, ready_since: at(0) }, false, false, Decision::Wait { until: None }),
        (
            State::First { head: HEAD, ready_since: at(0) },
            true,
            true,
            Decision::Effect(Effect::Update { head: HEAD, base: BASE }),
        ),
    ] {
        let mut c = change(state);
        c.ready_since = Some(at(0));
        c.owns_turn = owns_turn;
        let f = Facts { first, ..behind() };
        let next = decide(&c, &f, &heard());
        assert_eq!(next.decision, expected, "{:?}", c.state);
        if owns_turn {
            assert_eq!(next.change.state, State::Updating { from: HEAD, base: BASE, ready_since: at(0) });
            assert_eq!(next.change.updates, 1);
            assert!(next.change.owns_turn, "the update keeps the turn");
        } else {
            assert_eq!(next.change.state, c.state, "its result stays until its turn");
            assert_eq!(next.change.updates, 0);
        }
    }
}

#[test]
fn a_released_updates_hold_waits_for_its_readback_then_decides_with_a_fresh_allowance() {
    let updating = State::Updating { from: HEAD, base: BASE, ready_since: at(0) };
    let mut held =
        change(State::Held { was: Box::new(updating.clone()), hold: crate::Hold::new(Cause::Updates, at(3)) });
    held.updates = LIMITS.updates;
    held.ready_since = Some(at(0));
    for way in [Way::Queue, Way::Turn] {
        held.way = way;
        let lifted =
            crate::release(&held, ReleaseTrigger::Task { owes_readback: true, close: false }, None, None, at(10))
                .expect("task release")
                .change;
        assert_eq!(lifted.released, Some(Cause::Updates), "{way:?}: the uncertain update is read back first");
        assert_eq!(lifted.state, held.state, "{way:?}: the hold's predecessor is kept");
        assert_eq!(lifted.updates, LIMITS.updates, "{way:?}");
        // The readback shows the update made: the branch moved on and holds the base.
        let read = Facts { branch: Some(NEW), pull: Pull::Open { head: NEW }, ..facts() };
        let next = decide(&lifted, &read, &Heard { released: true, ..heard() });
        assert_eq!(next.change.released, None, "{way:?}");
        assert!(!matches!(next.decision, Decision::Hold(_)), "{way:?}: no new hold: {:?}", next.decision);
        assert_eq!(next.change.updates, 0, "{way:?}: a fresh allowance");
    }
}
