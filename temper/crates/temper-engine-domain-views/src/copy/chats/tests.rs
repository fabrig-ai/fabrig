//! The two bounded lists in the chats projection.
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

fn copy_view(state: forge::CopyState) -> forge::CopyView {
    forge::CopyView {
        branch: Box::new([]),
        head: [1; 32],
        base: [2; 32],
        saved: None,
        conflicts: Box::new([]),
        offer: None,
        offers: Box::new([]),
        change: Some(forge::CopyChangeView { task: 9, state: b"landing".as_slice().into(), applying_repair: None }),
        asks: Box::new([]),
        state,
        exits: Box::new([]),
        started: Box::new([work(5), work(6)]),
        attended: false,
        repair_holding: None,
        sent_files: Box::new([]),
        handed_files: Box::new([]),
    }
}

#[test]
fn a_chats_row_is_its_candidate_joined_with_the_copys_latest_view_unless_the_copy_has_closed() {
    use forge::CopyState::{AsksYou, Closed, Landed, Landing, Pairing, Paused};
    for state in [Pairing, Paused, AsksYou, Landing, Landed, Closed] {
        let view = copy_view(state);
        let (change, started) = (view.change.clone(), view.started.clone());
        let row = candidate(3, 7).join(view);
        if state == Closed {
            assert!(row.is_none(), "a closed copy has no row");
            continue;
        }
        let row = row.expect("an open copy has a row");
        // The candidate gives what the task shows of the chat; the copy gives the rest as the copy shows it.
        assert_eq!((row.chat, row.project, row.last_activity), (3, 1, Wall::from_nanos(7)), "{state:?}");
        assert_eq!((row.state, row.change, row.started, row.cut), (state, change, started, false), "{state:?}");
    }
}

#[test]
fn chats_of_two_projects_are_ordered_by_activity_alone() {
    let mut selection = Selection::bounded();
    // Chat 1 of project 1 was active first, then chat 2 of project 2, then chat 2 again: the order follows the
    // newest activity, whichever project holds it.
    for (chat, project, activity) in [(1, 1, 5), (2, 2, 4)] {
        selection.keep(Candidate { project, ..candidate(chat, activity) });
    }
    let order = |selection: &mut Selection| {
        let mut order = List::uncapped();
        while let Some(row) = selection.next_candidate() {
            order.push((row.chat(), row.project())).unwrap();
        }
        order.into_boxed()
    };
    assert_eq!(order(&mut selection).as_ref(), [(1, 1), (2, 2)]);
    for (chat, project, activity) in [(1, 1, 5), (2, 2, 6)] {
        selection.keep(Candidate { project, ..candidate(chat, activity) });
    }
    assert_eq!(order(&mut selection).as_ref(), [(2, 2), (1, 1)]);
}
