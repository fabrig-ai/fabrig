use crate::history::{History, Position};

const fn page(x: f64, y: f64) -> Position {
    Position { page: (x, y), scrollport: None }
}
#[test]
fn a_place_gone_to_is_reported_as_a_path() {
    let mut history = History::default();
    assert_eq!(history.gone_to(b"/notes/7?q=a", page(30.0, 80.0)).as_ref(), b"/notes/7?q=a");
}
#[test]
fn an_entrys_scroll_is_restored_once() {
    let mut history = History::default();
    let _path = history.gone_to(b"/notes/7", page(30.0, 80.0));
    assert_eq!(history.take_scroll(true), Some(page(30.0, 80.0)));
    assert_eq!(history.take_scroll(true), None);
}
#[test]
fn keeping_a_move_checkpoints_visible_scroll_instead_of_restoring() {
    const RECORDED: Position = page(30.0, 80.0);
    const VISIBLE: Position = page(5.0, 250.0);
    let mut history = History::default();
    let _path = history.gone_to(b"/notes/7", RECORDED);
    let checkpoint = history.keep(VISIBLE);
    assert_eq!(checkpoint, VISIBLE);
    assert_eq!(history.take_scroll(true), None);
}
const SAVED: Position = page(18.0, 670.0);
const LOADING: Position = page(0.0, 40.0);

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
fn a_pending_scrollport_position_survives_canonical_replacement() {
    const RECORDED: Position = Position { page: SAVED.page, scrollport: Some(185.0) };
    const OTHER_ENTRY: Position = Position { page: SAVED.page, scrollport: Some(350.0) };
    const PATH: &[u8] = b"/notes/7";
    let mut history = History::default();
    let _path = history.gone_to(b"/notes/7?ignored=1", RECORDED);
    assert_eq!(history.take_scroll(false), None);
    assert_eq!(history.writing(true, LOADING), RECORDED);
    assert_eq!(history.take_scroll(true), Some(RECORDED));
    let _path = history.gone_to(PATH, OTHER_ENTRY);
    assert_eq!(history.take_scroll(true), Some(OTHER_ENTRY));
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
    assert_eq!(history.shown(b"/notes/7?q=a", false, None), None);
    assert_eq!(history.shown(b"/notes/7?q=a", true, None).as_deref(), Some(b"/notes/7?q=a".as_slice()));
}
#[test]
fn the_title_joins_the_heading_and_application_name() {
    for (heading, expected) in [(b"Groceries".as_slice(), "Groceries · Notes"), (b"", "Notes")] {
        assert_eq!(crate::title::text(heading, b"Notes"), expected);
    }
}
