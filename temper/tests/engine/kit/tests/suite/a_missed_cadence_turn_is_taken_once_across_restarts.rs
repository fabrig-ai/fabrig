//! A turn of a standing role's cadence that fell due while the deployment was down is taken when it starts
//! again, and not taken again when it restarts once more.
//!
//! A port of the client world's `person_task_tools::a_stock_roles_missed_turn_is_taken_once_across_restarts`.
//! The port keeps the two restarts and what the role was woken for; its role has an hourly cadence from the
//! deployment's own clock, not the stock role's weekly one.
use temper_engine_kit::{Cadence, Duration, deploy};

const HOUR: Duration = Duration::from_secs(3_600);
const MINUTE: Duration = Duration::from_secs(60);

#[test]
fn a_missed_cadence_turn_is_taken_once_across_restarts() {
    let mut d = deploy();
    let turn = d.wall_after(HOUR);
    let role = d.seat_cadenced_role(Cadence { anchor: turn, period: HOUR.saturating_mul(24) });
    // The deployment is down through the turn and starts again a minute after it.
    d.restart_after(HOUR.saturating_add(MINUTE));
    assert_eq!(d.cadence_turns(role), [turn], "the missed turn was taken at the start");
    let taken = d.runs(role);
    d.restart_after(MINUTE);
    assert_eq!(d.cadence_turns(role), [turn], "the turn was not taken again");
    assert_eq!(d.runs(role), taken, "the role had no new run");
    assert_eq!(d.unread(role), 0, "nothing is left unread for it");
    d.close();
}
