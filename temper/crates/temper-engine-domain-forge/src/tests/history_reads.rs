//! History reads page through the rows a scripted root wrote.
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "ordinary test fixtures collect and inspect bounded fixture rows"
)]
use super::history_root::Root;
use super::*;
use crate::history::{Cursor, HOUR_NS, HistoryRange, Of, Query, Reply};

const EVENTS: u64 = 131_072;

fn root() -> Root {
    Root::new(EVENTS)
}
fn query(of: Of) -> Query {
    Query { project: 5, of, since: None, until: None, after: None }
}
fn wall(hour: u64) -> Wall {
    Wall::from_nanos(hour.checked_mul(HOUR_NS).expect("hour"))
}
fn page(reply: Reply) -> (Vec<u64>, Option<Cursor>, u64) {
    let Reply::Page { events, after, upper, .. } = reply else { panic!("history page, got {reply:?}") };
    (events.iter().map(|event| event.number).collect(), after, upper)
}

#[test]
fn project_change_and_landing_read_written_events_through_their_own_ranges() {
    let mut root = root();
    root.page_rows(1);
    root.write(51, wall(10), Some(61));
    root.write(52, wall(10), Some(62));
    root.write(51, wall(11), Some(62));
    assert_eq!(page(root.reply(1, query(Of::Project))), (vec![1, 2, 3], None, 3));
    let before = root.loads().len();
    assert_eq!(page(root.reply(2, query(Of::Change(51)))), (vec![1, 3], None, 3));
    assert!(
        root.loads()[before..].iter().all(|(range, _, _)| matches!(
            range,
            HistoryRange::Change { change: 51, .. } | HistoryRange::Numbers { .. }
        ))
    );
    assert!(root.loads()[before..].iter().any(|(range, _, _)| matches!(range, HistoryRange::Numbers { .. })));
    assert_eq!(page(root.reply(3, query(Of::Landing(62)))), (vec![2, 3], None, 3));
    assert!(root.loads().iter().any(|(range, _, _)| matches!(range, HistoryRange::Landing { landing: 62, .. })));
}

#[test]
fn forty_events_page_as_thirty_two_then_eight_at_the_first_upper_bound() {
    let mut root = root();
    for _ in 0_u32..40 {
        root.write(51, wall(10), Some(61));
    }
    let (numbers, after, upper) = page(root.reply(1, query(Of::Project)));
    assert_eq!(numbers, (1..=32).collect::<Vec<_>>());
    assert_eq!(upper, 40);
    assert_eq!(after, Some(Cursor { upper: 40, after: 32 }));
    root.write(51, wall(11), Some(61));
    let mut query = query(Of::Project);
    query.after = after;
    assert_eq!(page(root.reply(2, query)), ((33..=40).collect(), None, 40));
}

#[test]
fn time_filter_is_half_open_and_project_starts_at_the_since_hour_mark() {
    let mut root = root();
    root.write(51, wall(10), None);
    root.write(51, wall(11), None);
    root.write(51, wall(12), None);
    root.write(51, Wall::from_nanos(wall(12).as_nanos() + 5), None);
    root.write(51, wall(13), None);
    let mut q = query(Of::Project);
    q.since = Some(Wall::from_nanos(wall(12).as_nanos() + 1));
    q.until = Some(wall(13));
    assert_eq!(page(root.reply(1, q)), (vec![4], None, 5));
    assert_eq!(root.loads().first().unwrap().1, Some(Key::HistoryEvent { project: 5, number: 2 }));
    q.of = Of::Change(51);
    assert_eq!(page(root.reply(2, q)), (vec![4], None, 5));
}

#[test]
fn a_page_cuts_after_two_hundred_fifty_six_examined_rows() {
    let mut root = root();
    for _ in 0_u32..270 {
        root.write(51, wall(10), None);
    }
    let mut q = query(Of::Project);
    q.since = Some(wall(11));
    let (events, after, upper) = page(root.reply(1, q));
    assert_eq!(events, Vec::<u64>::new());
    assert_eq!(upper, 270);
    assert_eq!(after, Some(Cursor { upper: 270, after: 256 }));
    assert_eq!(root.loads().iter().map(|(_, _, most)| most).sum::<u32>(), 256);
    q.after = after;
    assert_eq!(page(root.reply(2, q)), (vec![], None, 270));
    // Both the index and the Numbers rows count toward the same bound.
    q.after = None;
    q.of = Of::Change(51);
    assert_eq!(page(root.reply(3, q)).1, Some(Cursor { upper: 270, after: 128 }));
}

#[test]
fn a_gone_cursor_names_the_first_survivor_or_none() {
    let mut root = root();
    for _ in 0_u32..4 {
        root.write(51, wall(10), Some(61));
    }
    for number in [2, 3] {
        root.erase(&Key::HistoryEvent { project: 5, number });
        root.erase(&Key::HistoryChange { project: 5, change: 51, number });
        root.erase(&Key::HistoryLanding { project: 5, landing: 61, number });
    }
    for (read, of) in [(1, Of::Project), (2, Of::Change(51)), (3, Of::Landing(61))] {
        let mut q = query(of);
        q.after = Some(Cursor { upper: 4, after: 2 });
        assert_eq!(root.reply(read, q), Reply::Gone { from: 2, first: Some(4) });
    }
    root.erase(&Key::HistoryEvent { project: 5, number: 4 });
    let mut q = query(Of::Project);
    q.after = Some(Cursor { upper: 4, after: 4 });
    assert_eq!(root.reply(4, q), Reply::Gone { from: 4, first: None });
}

#[test]
fn sweeping_change_is_empty_project_skips_it_and_its_cursor_is_gone() {
    let mut root = root();
    root.write(51, wall(10), Some(61));
    root.write(52, wall(10), Some(61));
    let project = root.d.history_projects.get_mut(&5).expect("project history");
    project.sweeping = Some(51);
    project.whole_since = Some(Wall::from_nanos(1));
    assert_eq!(page(root.reply(1, query(Of::Change(51)))), (vec![], None, 2));
    let project = root.reply(2, query(Of::Project));
    let Reply::Page { whole_since, .. } = &project else { panic!("project history page") };
    assert_eq!(*whole_since, Some(Wall::from_nanos(1)));
    assert_eq!(page(project), (vec![2], None, 2));
    assert_eq!(page(root.reply(3, query(Of::Landing(61)))), (vec![2], None, 2));
    let mut q = query(Of::Project);
    q.after = Some(Cursor { upper: 2, after: 1 });
    assert_eq!(root.reply(4, q), Reply::Gone { from: 1, first: Some(2) });
}

#[test]
fn eight_reads_are_admitted_failed_loads_answer_busy_and_late_answers_are_dropped() {
    let mut root = root();
    root.write(51, wall(10), None);
    root.hold();
    for read in 1..=8 {
        root.event(Event::ReadHistory { read, query: query(Of::Project) });
    }
    assert_eq!(root.reply(9, query(Of::Project)), Reply::Busy);
    root.event(Event::HistoryUnloaded { load: 1 });
    assert_eq!(root.finish(1), Reply::Busy);
    root.event(Event::HistoryLoaded { load: 1, rows: Box::new([]), next: None });
    assert_eq!(root.unclaimed(), [], "no second terminal for a retired load");
    // Drop the other reads through their load failures, then deliver all the late successes.
    for load in 2..=8 {
        root.event(Event::HistoryUnloaded { load });
        assert_eq!(root.finish(load), Reply::Busy);
    }
    root.release();
    assert_eq!(root.unclaimed(), [], "late answers of failed loads say nothing");
    assert_eq!(page(root.reply(10, query(Of::Project))).0, vec![1]);
}
