//! A standing role whose cadence is amended is woken at its new turns, not at the turn the old cadence had.
//!
//! A port of the client world's `person_task_tools::a_person_amends_a_standing_roles_cadence_and_replaces_its_next_turn`.
//! The port keeps the old turn passing in silence and the new turn waking the role. The ctl's `--cadence` flag
//! and its sending are step tests of `temper-client-tools` (`amend_controls`); the role's weekly and daily
//! cadences are here an hourly one moved by half an hour.
use temper_engine_kit::{Cadence, Duration, deploy};

const HOUR: Duration = Duration::from_secs(3_600);
const HALF: Duration = Duration::from_secs(1_800);

#[test]
fn an_amended_cadence_replaces_the_next_turn() {
    let mut d = deploy();
    let old = d.wall_after(HOUR);
    let new = d.wall_after(HOUR.saturating_add(HALF));
    let role = d.seat_cadenced_role(Cadence { anchor: old, period: HOUR.saturating_mul(24) });
    d.amend_cadence(role, Cadence { anchor: new, period: HOUR.saturating_mul(24) });
    d.pass(HOUR);
    assert!(d.cadence_turns(role).is_empty(), "the former turn woke nothing");
    d.pass(HALF);
    assert_eq!(d.cadence_turns(role), [new], "the new turn woke the role");
    d.close();
}
