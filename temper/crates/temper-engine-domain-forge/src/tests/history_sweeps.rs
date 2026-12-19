//! Whole-change retention through the rows a scripted root kept and the connector's wall deadline.
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "ordinary test fixtures collect and inspect bounded fixture rows"
)]
use super::history_root::Root;
use super::*;
use crate::history::{HOUR_NS, HistoryRange};

const EVENTS: u64 = 131_072;

fn day(day: u64) -> Wall {
    Wall::from_nanos(day.checked_mul(24 * HOUR_NS).expect("day"))
}
fn gone(root: &Root, change: u64, erased: &[u64]) {
    assert_eq!(root.numbers(change), []);
    for number in erased {
        assert!(!root.has(&Key::HistoryEvent { project: 5, number: *number }));
        assert!(!root.has(&Key::HistoryChange { project: 5, change, number: *number }));
        assert!(!root.has(&Key::HistoryLanding { project: 5, landing: 61, number: *number }));
        assert!(!root.has(&Key::HistoryLast { project: 5, change, number: *number }));
    }
}

#[test]
fn hourly_age_sweep_takes_old_changes_whole_and_leaves_recent_history() {
    let mut root = Root::new(EVENTS);
    for change in [51, 51, 52, 52] {
        root.write(change, if change == 51 { day(0) } else { day(10) }, Some(61));
    }
    root.hour(day(14));
    root.settle();
    assert_eq!(root.numbers(51), [1, 2], "exactly fourteen days is not older");
    assert!(root.d.next_wall_deadline().is_some_and(|due| due <= day(15)));
    root.hour(day(15));
    root.settle();
    gone(&root, 51, &[1, 2]);
    assert_eq!(root.numbers(52), [3, 4]);
    assert_eq!(root.landing_numbers(61), [3, 4]);
    assert_eq!((root.project().kept, root.project().whole_since), (2, Some(day(0))));
    assert!(root.has(&Key::HistoryLast { project: 5, change: 52, number: 4 }));
}

#[test]
fn count_sweep_orders_by_last_event_not_first_and_never_splits_a_change() {
    for interleaved in [false, true] {
        let mut root = Root::new(10);
        let order = if interleaved {
            vec![51, 52, 52, 52, 52, 51, 51, 51, 53, 53, 53, 53]
        } else {
            vec![51, 51, 51, 51, 52, 52, 52, 52, 53, 53, 53, 53]
        };
        for change in order {
            root.write(change, day(0), Some(61));
        }
        root.settle();
        assert_eq!(root.project().kept, 8);
        if interleaved {
            gone(&root, 52, &[2, 3, 4, 5]);
            assert_eq!(root.numbers(51), [1, 6, 7, 8]);
        } else {
            gone(&root, 51, &[1, 2, 3, 4]);
            assert_eq!(root.numbers(52), [5, 6, 7, 8]);
        }
        assert_eq!(root.numbers(53), [9, 10, 11, 12]);
    }
}

fn forty() -> Root {
    let mut root = Root::new(40);
    root.page_rows(64);
    for _ in 0_u32..40 {
        root.write(51, day(0), Some(61));
    }
    root.hold();
    root.write(52, day(0), None);
    root.answer(); // Last: the first change's snapshot ends at 40.
    root.answer(); // Change: its first 32, leaving the next page in flight.
    root
}

#[test]
fn sweep_pages_erase_at_most_thirty_two_and_keep_a_concurrent_new_event() {
    let mut root = forty();
    assert_eq!((root.project().kept, root.project().sweeping), (9, Some(51)));
    assert_eq!(root.numbers(51), (33..=40).collect::<Vec<_>>());
    assert_eq!(root.loads().last().unwrap().2, 32);
    root.write(51, day(1), Some(61));
    root.answer();
    assert_eq!((root.project().kept, root.project().sweeping), (2, None));
    assert_eq!(root.numbers(51), [42]);
    assert_eq!(root.numbers(52), [41]);
    assert!(root.has(&Key::HistoryLast { project: 5, change: 51, number: 42 }));
    assert!(!root.has(&Key::HistoryLast { project: 5, change: 51, number: 40 }));
    root.release();
    assert_eq!(root.numbers(51), [42]);

    // A new row visible to the next Change load is still past the sweep's loaded last number.
    let mut root = Root::new(40);
    for _ in 0_u32..40 {
        root.write(51, day(0), Some(61));
    }
    root.hold();
    root.write(52, day(0), None);
    root.answer();
    root.write(51, day(1), Some(61));
    root.answer();
    root.answer();
    assert_eq!((root.project().kept, root.project().sweeping), (2, None));
    assert_eq!(root.numbers(51), [42]);
    root.release();
}

#[test]
fn sweep_keeps_the_last_mark_before_whole_since_hour_and_every_later_mark() {
    let mut root = Root::new(EVENTS);
    for hour in [1, 2, 3, 4] {
        root.write(51, Wall::from_nanos(hour * HOUR_NS), Some(61));
    }
    root.write(52, day(10), Some(61));
    root.hour(day(15));
    root.settle();
    assert_eq!(root.project().whole_since, Some(Wall::from_nanos(4 * HOUR_NS)));
    assert_eq!(root.project().marks.iter().map(|mark| mark.first).collect::<Vec<_>>(), [3, 4, 5]);
}

#[test]
fn refused_sweep_load_retries_on_the_next_write_or_hour_without_parallel_sweeps() {
    let mut root = Root::new(1);
    root.write(51, day(0), None);
    root.hold();
    root.write(52, day(0), None);
    let loads = root.loads().len();
    root.write(53, day(0), None);
    assert_eq!(root.loads().len(), loads, "one sweep in flight per project");
    root.refuse();
    assert_eq!(root.project().kept, 3);
    root.hour(day(1));
    root.release();
    assert_eq!(root.project().kept, 1);
    assert_eq!(root.numbers(53), [3]);
    assert!(root.loads().iter().any(|(range, _, most)| matches!(range, HistoryRange::Last { .. }) && *most == 1));
}
