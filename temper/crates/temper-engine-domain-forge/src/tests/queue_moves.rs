//! Which ready change takes the queue's turn, once run against the fake forge.
use super::*;
use crate::domain::first_in_queue;
use crate::tests::{adopted, domain, env, fixtures, standing};
use skein_lib::Wall;
use temper_engine_domain_forge_change as change;

const LOW: u64 = fixtures::CHANGE;
const HIGH: u64 = LOW + 1;

/// Two ready changes of one queue: `LOW` asked for little (priority 10), `HIGH` for much (priority 0).
fn queue(low_since: Wall, high_since: Wall) -> Domain {
    let mut d = domain();
    d.repositories.insert(fixtures::opening_row().repository, Box::new(adopted())).unwrap();
    standing::without_standing_gate(&mut d, 5);
    for (task, priority, since) in [(LOW, 10_i32, low_since), (HIGH, 0_i32, high_since)] {
        let mut row = fixtures::opening_row();
        row.task = task;
        row.change.task = task;
        row.priority = priority;
        row.branch = format!("temper/{task}").into_bytes().into();
        row.pending = None;
        row.effect = change::EffectResult::None;
        row.pull = Some(task);
        row.change.ready_since = Some(since);
        row.change.last_head = Some(fixtures::HEAD);
        row.change.state = change::State::Queued { head: fixtures::HEAD, ready_since: since };
        d.changes.insert(task, row).unwrap();
    }
    d
}

#[test]
fn an_aged_low_priority_change_takes_its_turn_ahead_of_later_work() {
    let now = env().wall;
    let window = LIMITS.queue_window;
    let aged = Wall::from_nanos(now.as_nanos().saturating_sub(window.as_nanos()));
    let recent = Wall::from_nanos(now.as_nanos().saturating_sub(1_000_000_000));
    // Whichever of the two asks, the same change is first: the aged one, though its priority is lower.
    for (low_since, high_since, first) in [(aged, recent, LOW), (recent, recent, HIGH)] {
        let d = queue(low_since, high_since);
        for task in [LOW, HIGH] {
            assert_eq!(
                first_in_queue(&d, d.change(task).unwrap(), now, &LIMITS),
                Some(first),
                "asked by {task}, with {LOW} ready since {low_since:?}"
            );
        }
    }
}
