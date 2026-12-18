//! A standing role on a cadence is woken once at each turn of it, and not before the first.
//!
//! A port of the client world's `person_task_tools::a_stock_owners_standing_role_reports_at_its_cadence`. The
//! port keeps the wake: one run at the turn, told the turn it is for. It drops the report the run writes and
//! the ctl's print of it (`role show --report`, a step test of `temper-client-tools`), and the stock role's own
//! phase, a Monday of 2026: the role here has an hourly cadence from the deployment's own clock.
use temper_engine_kit::{Cadence, Duration, deploy};

const HOUR: Duration = Duration::from_secs(3_600);

#[test]
fn a_standing_role_wakes_at_its_cadence() {
    let mut d = deploy();
    let first = d.wall_after(HOUR);
    let second = d.wall_after(HOUR.saturating_mul(2));
    let role = d.seat_cadenced_role(Cadence { anchor: first, period: HOUR });
    let seated = d.runs(role);
    assert!(d.cadence_turns(role).is_empty(), "the role is not woken before its first turn");
    d.pass(HOUR);
    assert_eq!(d.cadence_turns(role), [first], "the role was woken for its first turn");
    assert_eq!(d.runs(role), seated + 1, "it had one run for it");
    d.pass(HOUR);
    assert_eq!(d.cadence_turns(role), [first, second], "and one for the next turn");
    d.close();
}
