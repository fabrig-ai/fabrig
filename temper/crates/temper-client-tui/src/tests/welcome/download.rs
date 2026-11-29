//! The box's row at its widths and times (temper/docs/design/client/tui/box-startup.md, 1–2).
use super::{FULL, ONCE, OPEN, PENDING, STARTING, at, f, frame, front, starting_tui};
use crate::{BoxEnd, BoxLine, BoxStage, Local, Told, Tui, View, look};
use skein_lib::{Secret, Wall};
use skein_ui::{Node, Role};

const TOTAL: u64 = 24_100_000;
const LONG: &str = "Downloading temper-box, once for this build";
const SHORT: &str = "Downloading temper-box";
const W: u64 = 10_000_000_000;

pub(super) fn wall(millis: u64) -> Wall {
    Wall::from_nanos(W.checked_add(millis.checked_mul(1_000_000).unwrap()).unwrap())
}

pub(super) fn fetch(tui: &mut Tui, done: u64, total: Option<u64>, millis: u64) {
    tui.step(Told::Stage { stage: BoxStage::Fetching { done, total }, at: wall(millis) });
}

fn first_run() -> Tui {
    let mut tui = front(None);
    tui.step(Told::Local { local: Local::Signing });
    tui.step(Told::Stage { stage: BoxStage::Finding, at: wall(0) });
    tui
}

fn row(view: &View, starting: bool) -> &Node {
    for node in view.tree().nodes() {
        let found =
            if starting { node.styles.as_slice() == [look::BOX_STEP] } else { node.region == Some(look::BOX_ROW) };
        if found {
            return node;
        }
    }
    unreachable!("startup row")
}

fn row_text(view: &View, starting: bool) -> Box<[u8]> {
    f::text(view.tree(), row(view, starting))
}

#[test]
#[expect(clippy::disallowed_methods, reason = "download assertions count and compare visible cells")]
#[expect(clippy::disallowed_macros, reason = "test rows spell out their expected labels and bar widths")]
fn the_welcomes_download_row_narrows_in_order() {
    let root = f::signed_out();
    let mut tui = first_run();
    fetch(&mut tui, 0, Some(TOTAL), 0);
    fetch(&mut tui, 241_000, Some(TOTAL), 0);
    fetch(&mut tui, 15_400_000, Some(TOTAL), 17_600);
    let mut view = f::view_of(f::words());
    let tip = " · about 10 s left";
    for (columns, label, full, empty, end) in [
        (150, LONG, 20, 12, tip),
        (114, LONG, 20, 12, tip),
        (113, SHORT, 20, 12, tip),
        (93, SHORT, 20, 12, tip),
        (92, SHORT, 20, 11, tip),
        (80, SHORT, 12, 7, tip),
        (77, SHORT, 10, 6, tip),
        (76, SHORT, 10, 6, ""),
        (50, SHORT, 10, 6, ""),
        (0, LONG, 20, 12, tip),
    ] {
        tui.step(Told::Size { columns });
        at(&mut view, &root, &tui, wall(17_600));
        let want = format!("{label}  {}{}  15.4 of 24.1 MB{end}", "━".repeat(full), "─".repeat(empty));
        let painted = row_text(&view, false);
        if columns == 50 {
            let cut = want.char_indices().nth(48).unwrap().0;
            assert_eq!(painted.as_ref(), &want.as_bytes()[..cut]);
            let frame = frame(&view, skein_ui_screen::Size { columns, rows: FULL.rows }).print();
            let screen = core::str::from_utf8(&frame).unwrap();
            assert!(screen.lines().any(|line| line.trim() == want[..cut].trim()), "the row stays on one line");
            assert!(!screen.contains("of 24.1 MB"), "no continuation");
        } else {
            assert_eq!(painted.as_ref(), want.as_bytes(), "{columns} columns");
        }
    }
    let tree = view.tree();
    for (span, style) in [
        (LONG, Some(look::HINT)),
        ("  ", None),
        ("━━━━━━━━━━━━━━━━━━━━", None),
        ("────────────", Some(look::FAINT)),
        ("15.4 of 24.1 MB", Some(look::HINT)),
        (tip, Some(look::HINT)),
    ] {
        assert_eq!(f::find(tree, Role::Text, span.as_bytes()).styles.as_slice(), style.as_slice(), "{span:?}");
    }
    let mut tui = first_run();
    let mut view = f::view_of(f::words());
    fetch(&mut tui, 1, Some(64), 0);
    at(&mut view, &root, &tui, wall(1_000));
    assert!(
        row_text(&view, false).starts_with("Downloading temper-box, once for this build  ━─".as_bytes()),
        "half a cell rounds up"
    );
}

#[test]
fn download_estimates_wait_for_a_sample_and_round_like_the_browser() {
    let root = f::signed_out();
    let mut tui = first_run();
    fetch(&mut tui, 0, Some(TOTAL), 0);
    fetch(&mut tui, 12_050_000, Some(TOTAL), 2_000);
    for (millis, suffix) in [
        (4_999, "12.0 of 24.1 MB"),
        (6_999, "12.0 of 24.1 MB"),
        (7_000, "12.0 of 24.1 MB · about 5 s left"),
        (9_499, "12.0 of 24.1 MB · about 5 s left"),
        (9_500, "12.0 of 24.1 MB · about 10 s left"),
    ] {
        let mut view = f::view_of(f::words());
        at(&mut view, &root, &tui, wall(millis));
        assert!(row_text(&view, false).ends_with(suffix.as_bytes()), "{millis}: {suffix}");
    }
    let mut tui = first_run();
    fetch(&mut tui, 0, Some(TOTAL), 0);
    fetch(&mut tui, 1_000_000, Some(TOTAL), 0);
    let mut view = f::view_of(f::words());
    at(&mut view, &root, &tui, wall(2_999));
    assert!(row_text(&view, false).ends_with(b"1.0 of 24.1 MB"), "no estimate even at a slow rate before 3 s");
    fetch(&mut tui, 2_000_000, Some(TOTAL), 10_000);
    at(&mut view, &root, &tui, wall(10_000));
    assert!(row_text(&view, false).ends_with(" · about 2 min left".as_bytes()));
}

#[test]
fn a_stalled_download_holds_its_bar_and_names_the_site() {
    let root = f::signed_out();
    let mut tui = first_run();
    tui.step(Told::Size { columns: 150 });
    fetch(&mut tui, 0, Some(TOTAL), 0);
    fetch(&mut tui, 241_000, Some(TOTAL), 0);
    fetch(&mut tui, 5_000_000, Some(TOTAL), 2_000);
    let mut view = f::view_of(f::words());
    at(&mut view, &root, &tui, wall(16_900));
    assert!(row_text(&view, false).ends_with("5.0 of 24.1 MB · about 1 min left".as_bytes()));
    at(&mut view, &root, &tui, wall(17_100));
    assert_eq!(
        row_text(&view, false).as_ref(),
        "Downloading temper-box, once for this build  ━━━━━━━─────────────────────────  waiting for fabrig.ai…"
            .as_bytes()
    );
}

#[test]
fn an_unsized_download_has_only_its_figure_or_the_waiting_words() {
    let root = f::signed_out();
    for (done, want) in [
        (12_399_999, b"Downloading temper-box, once for this build  12.3 MB".as_slice()),
        (u64::MAX, b"Downloading temper-box, once for this build  18446744073709.5 MB".as_slice()),
    ] {
        let mut tui = first_run();
        fetch(&mut tui, done, None, 0);
        let mut view = f::view_of(f::words());
        at(&mut view, &root, &tui, wall(1_000));
        assert_eq!(row_text(&view, false).as_ref(), want);
        assert_eq!(view.tick(), Some(wall(15_000)), "no estimate without a size");
        at(&mut view, &root, &tui, wall(15_000));
        assert_eq!(
            row_text(&view, false).as_ref(),
            "Downloading temper-box, once for this build  waiting for fabrig.ai…".as_bytes()
        );
        assert_eq!(view.tick(), None);
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "startup positions are checked as rendered screen lines")]
fn the_welcome_keeps_the_links_place_while_starting_and_stopping() {
    let root = f::signed_out();
    let mut tui = first_run();
    tui.step(Told::Size { columns: FULL.columns });
    let mut view = f::view_of(f::words());
    for (stage, reported, drawn, link_row) in [
        (BoxStage::Finding, 0, 0, STARTING),
        (BoxStage::Fetching { done: TOTAL, total: Some(TOTAL) }, 1_000, 2_000, STARTING),
        (BoxStage::Starting, 3_000, 3_000, STARTING),
        (BoxStage::Stopping, 4_000, 4_000, ""),
        (BoxStage::Ended { end: BoxEnd::Exited { code: 0 } }, 5_000, 5_000, ""),
    ] {
        tui.step(Told::Stage { stage, at: wall(reported) });
        at(&mut view, &root, &tui, wall(drawn));
        assert_eq!(view.tick(), None);
        let printed = frame(&view, FULL).print();
        let screen = core::str::from_utf8(&printed).unwrap();
        for (index, want) in [(4, PENDING), (5, ""), (6, link_row), (7, ""), (8, ONCE)] {
            assert_eq!(screen.lines().nth(index).unwrap().trim(), want, "row {index}");
        }
        if link_row == STARTING {
            let tree = view.tree();
            assert_eq!(f::find(tree, Role::Text, STARTING.as_bytes()).styles.as_slice(), &[look::HINT]);
            assert!(f::text(tree, f::bottom_halves(tree).1).is_empty());
        }
    }
    let mut tui = first_run();
    let mut view = f::view_of(f::words());
    tui.step(Told::Stage { stage: BoxStage::Failed { why: b"fetch failed".as_slice().into() }, at: wall(0) });
    at(&mut view, &root, &tui, wall(0));
    let printed = frame(&view, FULL).print();
    let screen = core::str::from_utf8(&printed).unwrap();
    assert_eq!(screen.lines().nth(4).unwrap().trim(), PENDING);
    assert!(screen.contains("temper-box could not start: fetch failed"));
    assert!(screen.contains("Ctrl+C closes; temper then says what to do."));
    assert!(!screen.contains(ONCE));

    let link = b"http://127.0.0.1:8/sign-in?secret=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
    let mut tui = first_run();
    let mut view = f::view_of(f::words());
    at(&mut view, &root, &tui, wall(0));
    tui.step(Told::BoxLine { line: BoxLine::Link { url: Secret::new(link.as_slice().into()) } });
    at(&mut view, &root, &tui, wall(0));
    let printed = frame(&view, FULL).print();
    let screen = core::str::from_utf8(&printed).unwrap();
    assert_eq!(screen.lines().nth(4).unwrap().trim(), OPEN);
    assert_eq!(screen.lines().nth(6).unwrap().trim().as_bytes(), link);
    assert_eq!(screen.lines().nth(8).unwrap().trim(), ONCE);
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the marked row's frame verifies the step indentation and crop")]
fn the_starting_download_step_keeps_its_mark_and_drops_the_estimate_first_at_80() {
    let root = f::signed_out();
    let mut tui = starting_tui();
    fetch(&mut tui, 12_300_000, Some(TOTAL), 0);
    let mut view = f::view_of(f::words());
    for (columns, want) in [
        (80, "Downloading temper-box  ━━━━━━━━────────  12.3 of 24.1 MB"),
        (81, "Downloading temper-box  ━━━━━━━━────────  12.3 of 24.1 MB · about 10 s left"),
    ] {
        tui.step(Told::Size { columns });
        at(&mut view, &root, &tui, wall(10_000));
        assert_eq!(row_text(&view, true).as_ref(), want.as_bytes());
        let tree = view.tree();
        for (piece, style) in [(SHORT, look::HEAD), ("────────", look::FAINT), ("12.3 of 24.1 MB", look::HINT)]
        {
            assert_eq!(f::find(tree, Role::Text, piece.as_bytes()).styles.as_slice(), &[style]);
        }
        assert!(f::find(tree, Role::Text, "━━━━━━━━".as_bytes()).styles.is_empty());
        let size = skein_ui_screen::Size { columns, rows: FULL.rows };
        let printed = frame(&view, size).print();
        let screen = core::str::from_utf8(&printed).unwrap();
        let line = screen.lines().nth(5).unwrap();
        assert_eq!(line.strip_prefix("   ▸ "), Some(want));
    }
}

#[test]
fn both_startup_screens_wake_for_changes_without_a_stage_report() {
    let root = f::signed_out();
    for starting in [false, true] {
        let mut tui = if starting { starting_tui() } else { first_run() };
        let mut view = f::view_of(f::words());
        fetch(&mut tui, 0, Some(TOTAL), 0);
        at(&mut view, &root, &tui, wall(900));
        assert_eq!(view.tick(), Some(wall(1_000)));
        assert_eq!(row_text(&view, starting).as_ref(), STARTING.as_bytes());
        at(&mut view, &root, &tui, wall(1_000));
        assert_eq!(view.tick(), Some(wall(15_000)));
        assert!(row_text(&view, starting).ends_with(b"0.0 of 24.1 MB"));
        fetch(&mut tui, 1_000_000, Some(TOTAL), 2_000);
        at(&mut view, &root, &tui, wall(2_000));
        assert_eq!(view.tick(), Some(wall(5_000)));
        assert!(row_text(&view, starting).ends_with(b"1.0 of 24.1 MB"));
        at(&mut view, &root, &tui, wall(5_000));
        assert_eq!(view.tick(), Some(wall(6_000)));
        assert!(row_text(&view, starting).ends_with(b" about 1 min left"));
        fetch(&mut tui, 1_000_000, Some(TOTAL), 16_500);
        at(&mut view, &root, &tui, wall(16_500));
        assert_eq!(view.tick(), Some(wall(17_000)), "an unchanged report doesn't extend the wait");
        at(&mut view, &root, &tui, wall(17_000));
        assert_eq!(view.tick(), None);
        assert!(row_text(&view, starting).ends_with("waiting for fabrig.ai…".as_bytes()));
        fetch(&mut tui, TOTAL, Some(TOTAL), 17_001);
        at(&mut view, &root, &tui, wall(17_001));
        assert_eq!(view.tick(), None);
        assert_eq!(row_text(&view, starting).as_ref(), STARTING.as_bytes());
    }
}
