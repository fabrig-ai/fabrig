use crate::history::History;
#[test]
fn a_place_gone_to_is_reported_as_a_path() {
    let mut history = History::default();
    assert_eq!(history.gone_to(b"/notes/7?q=a", (30.0, 80.0)).as_ref(), b"/notes/7?q=a");
}
#[test]
fn an_entrys_scroll_is_restored_once() {
    let mut history = History::default();
    let _path = history.gone_to(b"/notes/7", (30.0, 80.0));
    assert_eq!(history.take_scroll(true), Some((30.0, 80.0)));
    assert_eq!(history.take_scroll(true), None);
}
#[test]
fn keeping_a_move_checkpoints_visible_scroll_instead_of_restoring() {
    const RECORDED: (f64, f64) = (30.0, 80.0);
    const VISIBLE: (f64, f64) = (5.0, 250.0);
    let mut history = History::default();
    let _path = history.gone_to(b"/notes/7", RECORDED);
    let checkpoint = history.keep(VISIBLE);
    assert_eq!(checkpoint, VISIBLE);
    assert_eq!(history.take_scroll(true), None);
}
const SAVED: (f64, f64) = (18.0, 670.0);
const LOADING: (f64, f64) = (0.0, 40.0);

#[test]
fn a_loading_entry_keeps_its_scroll_through_canonical_replacement() {
    let mut history = History::default();
    let _path = history.gone_to(b"/notes/7?ignored=1", SAVED);
    assert_eq!(history.take_scroll(false), None);
    assert_eq!(history.checkpoint(LOADING), None);
    assert_eq!(history.writing(true, LOADING), SAVED);
    assert_eq!(history.take_scroll(true), Some(SAVED));
    assert_eq!(history.checkpoint(SAVED), Some(SAVED));
}

#[test]
fn a_pending_restore_never_reaches_a_different_entry() {
    let mut history = History::default();
    let _path = history.gone_to(b"/notes/7", SAVED);
    assert_eq!(history.writing(false, LOADING), SAVED);
    assert_eq!(history.take_scroll(true), None, "a push leaves the pending entry");
    let _path = history.gone_to(b"/notes/7", SAVED);
    let _path = history.gone_to(b"/notes/7", LOADING);
    assert_eq!(history.take_scroll(true), Some(LOADING), "a pop replaces even a pending entry at the same path");
}

#[test]
fn only_a_kept_page_reports_a_return_to_its_entry() {
    let mut history = History::default();
    assert_eq!(history.shown(b"/notes/7?q=a", false), None);
    assert_eq!(history.shown(b"/notes/7?q=a", true).as_deref(), Some(b"/notes/7?q=a".as_slice()));
}
#[test]
fn the_title_joins_the_heading_and_application_name() {
    for (heading, expected) in [(b"Groceries".as_slice(), "Groceries · Notes"), (b"", "Notes")] {
        assert_eq!(crate::title::text(heading, b"Notes"), expected);
    }
}
