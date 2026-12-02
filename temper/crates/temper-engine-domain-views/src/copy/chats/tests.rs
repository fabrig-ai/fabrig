//! The two bounded lists in the chats projection (temper/docs/design/domain/copies/following.md, 7).
use super::*;

#[test]
fn chats_selection_keeps_the_newest_and_breaks_ties_by_lower_task() {
    let mut selection = Selection::bounded();
    let cap = u64::from(forge::CHAT_ROWS);
    // Put the oldest chat in the list before the last candidate arrives.
    for chat in (2..=cap + 1).rev() {
        selection.keep(candidate(chat, u64::from(chat != cap)));
    }
    assert!(!selection.cut);
    assert_eq!(selection.rows.len(), forge::CHAT_ROWS);
    assert_eq!(selection.rows.first().unwrap().1.chat, 2);
    assert_eq!(selection.rows.last().unwrap().1.chat, cap);

    selection.keep(candidate(1, 1));
    assert!(selection.cut);
    assert_eq!(selection.rows.len(), forge::CHAT_ROWS);
    for ((_, row), expected) in selection.rows.iter().zip((1..cap).chain([cap + 1])) {
        assert_eq!(row.chat, expected);
    }
}

fn candidate(chat: u64, last_activity: u64) -> Candidate {
    Candidate { chat, project: 1, title: Box::new([]), last_activity: Wall::from_nanos(last_activity) }
}

#[test]
fn chats_work_tail_keeps_order_and_only_cuts_past_sixteen() {
    let cap = u64::from(forge::CHAT_ROOTS);
    for (count, expect_cut) in [(0, false), (cap, false), (cap + 1, true)] {
        // Task numbers are not the copy read's order.
        let mut source = List::with_capacity(forge::CHAT_ROOTS + 1);
        for task in (1..=count).rev() {
            source.push(work(task)).unwrap();
        }
        let (kept, cut) = newest_work(source.into_boxed());
        assert_eq!(cut, expect_cut);
        let kept_count = count.min(cap);
        assert_eq!(kept.len(), usize::try_from(kept_count).unwrap());
        for (row, task) in kept.iter().zip((1..=kept_count).rev()) {
            assert_eq!(row.task, task);
        }
    }
}

fn work(task: u64) -> forge::CopyStartedView {
    forge::CopyStartedView {
        offer: 1,
        way: Box::new([]),
        task,
        state: Box::new([]),
        milestone: None,
        reds: Box::new([]),
        questions: Box::new([]),
        answered: 0,
        cut: false,
        title: Box::new([]),
    }
}
