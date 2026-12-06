use super::fixtures::{self, LIMITS};
use crate::{Align, Cell, Focus, Frame, Paint, Position, Size, Theme, render};
use skein_ui::{Builder, EntryKind, Role, State, Style, Tree};

// The specification's frame sizes; the extra narrow case leaves only borders.
const SIDE: Size = Size { columns: 60, rows: 16 };
const OPTIONS: Size = Size { columns: 60, rows: 14 };
const BANDS: Size = Size { columns: 40, rows: 12 };
const BANDS_SMALL: Size = Size { columns: 20, rows: 5 };
const NARROW: Size = Size { columns: 1, rows: 3 };
const TEXT: Size = Size { columns: 24, rows: 8 };
const FIELDS: Size = Size { columns: 32, rows: 10 };
const SCROLL: Size = Size { columns: 30, rows: 8 };
const ROLES: Size = Size { columns: 80, rows: 24 };
// More rows and columns than SCROLL has; two rows expose upward caret scrolling.
const OVERSIZED: Size = Size { columns: 100, rows: 40 };
const TWO_FIELDS: Size = Size { columns: 32, rows: 2 };
const NO_ROWS: Size = Size { columns: 30, rows: 0 };
const NO_COLUMNS: Size = Size { columns: 0, rows: 8 };
// Ten cells force the area onto three rows, leaving the fourth for Tail.
const FIELD_EDGE: Size = Size { columns: 10, rows: 4 };
// ui/screen.md, section 9, and the task's whole-tree frame at six 24-row pages.
const EVERY: Size = Size { columns: 80, rows: 24 };
const EVERY_TALL: Size = Size { columns: 80, rows: 144 };
// A titled frame, two empty body rows and one spread footer row.
const PADDED_BANDS: Size = Size { columns: 16, rows: 6 };

#[test]
fn region_padding_keeps_columns_clear_without_adding_rows() {
    let tree = fixtures::styled_bands();
    let mut theme = fixtures::theme();
    for region in &mut theme.regions {
        region.pad = 1;
    }
    let mut frame = Frame::new(PADDED_BANDS);
    render(&tree, &theme, PADDED_BANDS, &mut Focus::default(), &mut frame);
    assert_eq!(frame.text().as_ref(), b"+- Title ------+\n| Inside       |\n+--------------+\n\n\n End\n");
}

#[test]
fn border_titles_keep_their_heading_paint() {
    let tree = fixtures::styled_bands();
    let mut frame = Frame::new(PADDED_BANDS);
    render(&tree, &fixtures::theme(), PADDED_BANDS, &mut Focus::default(), &mut frame);
    // The title follows the corner, an across glyph and a space.
    assert_eq!(frame.row(0).expect("top border exists").get(3), Some(&Cell { glyph: 'T', paint: fixtures::RED_PAINT }));
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the frame's validated print gives readable paint mismatches")]
fn body_headings_use_themes_paint_but_border_titles_do_not() {
    let mut b = Builder::new(&LIMITS);
    b.open(Role::Page);
    b.open(Role::Banner);
    b.region(fixtures::TOP);
    b.open(Role::Heading { level: 1 });
    b.open(Role::Text);
    b.style(fixtures::BLUE);
    b.text(skein_ui::Run::Plain, b"Title");
    b.close();
    b.close();
    b.close();
    b.open(Role::Main);
    b.region(fixtures::SIDE);
    for (level, words) in [(1, b"First".as_slice()), (2, b"Second"), (3, b"Purpose")] {
        fixtures::leaf(&mut b, Role::Heading { level }, words);
    }
    b.open(Role::Heading { level: 4 });
    b.text(skein_ui::Run::Plain, b"Fourth ");
    b.open(Role::Text);
    b.style(fixtures::BLUE);
    b.text(skein_ui::Run::Plain, b"ink");
    b.close();
    b.close();
    fixtures::leaf(&mut b, Role::Paragraph, b"Plain");
    b.close();
    b.close();
    let tree = fixtures::finish(b);
    let mut theme = fixtures::theme();
    theme.heading = fixtures::RED_PAINT;
    for look in &mut theme.regions {
        if look.region == fixtures::SIDE {
            look.place = crate::Place::Body;
            look.border = None;
            look.pad = 0;
            look.paint.fore = fixtures::BLUE_PAINT.fore;
        }
    }
    let size = Size { columns: 16, rows: 7 };
    let mut frame = Frame::new(size);
    render(&tree, &theme, size, &mut Focus::default(), &mut frame);
    assert_eq!(
        frame.text().as_ref(),
        b"+- Title ------+\n+--------------+\nFirst\nSecond\nPurpose\nFourth ink\nPlain\n"
    );
    let print = frame.print();
    assert_eq!(
        core::str::from_utf8(&print).unwrap(),
        "+- Title ------+\n\
         +--------------+\n\
         First\n\
         Second\n\
         Purpose\n\
         Fourth ink\n\
         Plain\n\
         --\n\
         aaabbbbbaaaaaaaa\n\
         aaaaaaaaaaaaaaaa\n\
         cccccddddddddddd\n\
         ccccccdddddddddd\n\
         cccccccddddddddd\n\
         ccccccceeedddddd\n\
         dddddddddddddddd\n\
         --\n\
         a: bold\n\
         b: fore #0000FF italic\n\
         c: fore #FF0000 back #202020 bold\n\
         d: fore #0000FF back #202020\n\
         e: fore #0000FF back #202020 bold italic\n\
         no cursor\n",
    );
}

// Two focus columns, five run columns and one blank to expose a band or alignment.
const INLINE: Size = Size { columns: 8, rows: 1 };
const INLINE_BUTTON: &[u8] = b"Mixed";
const INLINE_NODE_PAINT: Paint = Paint {
    fore: fixtures::RED_PAINT.fore,
    back: fixtures::REGION_PAINT.back,
    dim: true,
    underline: true,
    ..Paint::NONE
};

fn inline_button() -> (Tree, Theme) {
    use skein_ui::Run;
    let mut b = Builder::new(&LIMITS);
    b.open(Role::Page);
    b.open(Role::Main);
    b.region(fixtures::SIDE);
    b.open(Role::Button);
    b.name(INLINE_BUTTON);
    b.bind(fixtures::binding());
    b.style(fixtures::RUN);
    b.open(Role::Text);
    b.run(Run::Strong, b"S");
    b.run(Run::Plain, b" p ");
    b.run(Run::Emphasis, b"E");
    b.close();
    b.close();
    b.close();
    b.close();
    let mut theme = fixtures::theme();
    theme.base.underline = true;
    theme.focus.fore = fixtures::BAND_PAINT.back;
    for look in &mut theme.regions {
        if look.region == fixtures::SIDE {
            look.place = crate::Place::Body;
            look.border = None;
            look.pad = 0;
        }
    }
    for look in &mut theme.styles {
        if look.style == fixtures::RUN {
            look.paint.fore = fixtures::RED_PAINT.fore;
        }
        if look.style == fixtures::OPTION {
            look.paint.fore = fixtures::BLUE_PAINT.fore;
            look.align = Align::End;
            look.band = true;
        }
    }
    (fixtures::finish(b), theme)
}

fn assert_inline_row(tree: &Tree, theme: &Theme, focused: bool, [node, strong, emphasis]: [Paint; 3]) {
    let mut frame = Frame::new(INLINE);
    let mut focus = Focus { node: focused.then_some(fixtures::id(tree, INLINE_BUTTON)), ..Focus::default() };
    render(tree, theme, INLINE, &mut focus, &mut frame);
    let expected = [
        Cell { glyph: if focused { '>' } else { ' ' }, paint: node },
        Cell { glyph: ' ', paint: node },
        Cell { glyph: 'S', paint: strong },
        Cell { glyph: ' ', paint: node },
        Cell { glyph: 'p', paint: node },
        Cell { glyph: ' ', paint: node },
        Cell { glyph: 'E', paint: emphasis },
        Cell { glyph: ' ', paint: Paint { underline: true, ..fixtures::REGION_PAINT } },
    ];
    assert_eq!(frame.row(0).expect("inline row exists"), expected, "focused={focused}");
}

#[test]
fn inline_looks_paint_only_their_runs_beneath_focus() {
    let (tree, theme) = inline_button();
    let focused = Paint { fore: fixtures::BAND_PAINT.back, reverse: true, ..INLINE_NODE_PAINT };
    for (has_focus, node, run_fore) in
        [(false, INLINE_NODE_PAINT, fixtures::BLUE_PAINT.fore), (true, focused, focused.fore)]
    {
        let strong = Paint { fore: run_fore, bold: true, ..node };
        let emphasis = Paint { fore: run_fore, italic: true, ..node };
        assert_inline_row(&tree, &theme, has_focus, [node, strong, emphasis]);
    }
}

#[test]
fn unbound_inline_looks_leave_the_node_paint_alone() {
    const MISSING: Style = Style { owner: fixtures::OWNER, token: 12 };
    let (tree, mut theme) = inline_button();
    for (strong, emphasis) in [(None, Some(MISSING)), (Some(MISSING), None)] {
        theme.strong = strong;
        theme.emphasis = emphasis;
        assert_inline_row(&tree, &theme, false, [INLINE_NODE_PAINT; 3]);
    }
}

#[test]
#[expect(clippy::disallowed_macros, reason = "hand-written frames are the independent every-role oracle")]
#[expect(clippy::disallowed_types, reason = "lossy strings make the golden's failed byte comparison readable")]
fn every_role_state_and_property_is_laid() {
    let tree = fixtures::every();
    let theme = fixtures::theme();
    let check = fixtures::selected_check(&tree);
    for (name, size, expected) in [
        ("every", EVERY, include_bytes!("golden/every.txt").as_slice()),
        ("every-tall", EVERY_TALL, include_bytes!("golden/every-tall.txt").as_slice()),
    ] {
        // Keep the check in view in the short frame; the fixture's field request
        // has already been honoured. The tall frame shows the same focus in context.
        let mut focus = Focus { node: Some(check), honoured: 1, ..Focus::default() };
        let mut frame = Frame::new(size);
        render(&tree, &theme, size, &mut focus, &mut frame);
        let printed = frame.print();
        assert_eq!(String::from_utf8_lossy(&printed), String::from_utf8_lossy(expected), "{name}");
        assert_eq!(printed.as_ref(), expected, "{name}");
    }
}

#[test]
#[expect(clippy::disallowed_macros, reason = "hand-written frames are the renderer's independent oracle")]
#[expect(clippy::disallowed_types, reason = "lossy strings make a failed byte comparison readable in test diagnostics")]
#[expect(clippy::too_many_lines, reason = "all golden rows share one renderer test process")]
fn golden_frames_lay_bands_text_fields_scroll_and_roles() {
    use core::fmt::Write;
    let mut failures = String::new();
    let side = fixtures::side(true);
    let side_none = fixtures::side(false);
    let entries = fixtures::entries();
    let options = fixtures::options(false, false, true);
    let following = fixtures::following(30, Some(1), false, false);
    let looks = fixtures::looks();
    let bands = fixtures::bands();
    let text = fixtures::text();
    let fields = fixtures::fields();
    let scroll = fixtures::scroll();
    let roles = fixtures::roles();
    let theme = fixtures::theme();
    for (name, tree, size, node, caret, expected) in [
        ("side", &side, SIDE, Some(fixtures::id(&side, b"Draft")), 0, include_bytes!("golden/side.txt").as_slice()),
        ("side-none", &side_none, SIDE, None, 0, include_bytes!("golden/side-none.txt").as_slice()),
        (
            "entries",
            &entries,
            Size { columns: 60, rows: 20 },
            Some(fixtures::id(&entries, b"Command")),
            1,
            include_bytes!("golden/entries.txt").as_slice(),
        ),
        (
            "bands",
            &bands,
            BANDS,
            Some(fixtures::id(&bands, b"Second")),
            0,
            include_bytes!("golden/bands.txt").as_slice(),
        ),
        (
            "options",
            &options,
            OPTIONS,
            Some(fixtures::id(&options, b"Command")),
            1,
            include_bytes!("golden/options.txt").as_slice(),
        ),
        (
            "follow",
            &following,
            BANDS,
            Some(fixtures::id(&following, b"Ask")),
            0,
            include_bytes!("golden/follow.txt").as_slice(),
        ),
        ("narrow", &bands, NARROW, None, 0, include_bytes!("golden/narrow.txt").as_slice()),
        (
            "bands-small",
            &bands,
            BANDS_SMALL,
            Some(fixtures::id(&bands, b"Second")),
            0,
            include_bytes!("golden/bands-small.txt").as_slice(),
        ),
        ("text", &text, TEXT, None, 0, include_bytes!("golden/text.txt").as_slice()),
        (
            "fields",
            &fields,
            FIELDS,
            Some(fixtures::id(&fields, b"Name")),
            3,
            include_bytes!("golden/fields.txt").as_slice(),
        ),
        (
            "fields-scrolled",
            &fields,
            FIELDS,
            Some(fixtures::id(&fields, b"Overflow")),
            35,
            include_bytes!("golden/fields-scrolled.txt").as_slice(),
        ),
        (
            "scroll",
            &scroll,
            SCROLL,
            Some(fixtures::id(&scroll, b"End")),
            0,
            include_bytes!("golden/scroll.txt").as_slice(),
        ),
        ("roles", &roles, ROLES, None, 0, include_bytes!("golden/roles.txt").as_slice()),
        ("looks", &looks, ROLES, Some(fixtures::id(&looks, b"Ask")), 0, include_bytes!("golden/looks.txt").as_slice()),
        (
            "looks-narrow",
            &looks,
            Size { columns: 30, rows: 12 },
            Some(fixtures::id(&looks, b"Ask")),
            0,
            include_bytes!("golden/looks-narrow.txt").as_slice(),
        ),
    ] {
        let mut frame = Frame::new(size);
        let mut focus = Focus { node, caret, ..Focus::default() };
        render(tree, &theme, size, &mut focus, &mut frame);
        let printed = frame.print();
        if printed.as_ref() != expected {
            writeln!(
                failures,
                "{name}:\n{}\nexpected:\n{}",
                String::from_utf8_lossy(&printed),
                String::from_utf8_lossy(expected)
            )
            .expect("diagnostic");
        }
    }
    assert!(failures.is_empty(), "{failures}");
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the fixture's side frames are compared to committed prints")]
#[expect(clippy::disallowed_types, reason = "lossy strings make the golden's failed byte comparison readable")]
fn a_side_region_scrolls_clamps_and_reopens_at_its_head() {
    let side = fixtures::side(true);
    let folded = fixtures::side(false);
    let theme = fixtures::theme();
    let mut frame = Frame::new(SIDE);
    let node = Some(fixtures::id(&side, b"Draft"));
    let mut focus = Focus { node, ..Focus::default() };
    render(&side, &theme, SIDE, &mut focus, &mut frame);
    let first = frame.print();
    let at_head = focus;
    assert_eq!(at_head.side_rows, 12);
    for (before, after, print) in [
        (5, 5, include_bytes!("golden/side-scrolled.txt").as_slice()),
        (u32::MAX, 9, include_bytes!("golden/side-clamped.txt").as_slice()),
    ] {
        focus.side_scroll = before;
        render(&side, &theme, SIDE, &mut focus, &mut frame);
        assert_eq!(focus, Focus { side_scroll: after, ..at_head });
        assert_eq!(String::from_utf8_lossy(&frame.print()), String::from_utf8_lossy(print));
    }
    for (tree, size) in [
        (&folded, SIDE),
        (&side, NO_ROWS),
        (&side, NO_COLUMNS),
        (&side, NARROW),
        (&side, Size { columns: 60, rows: 1 }),
    ] {
        focus.side_scroll = 5;
        render(tree, &theme, size, &mut focus, &mut frame);
        assert_eq!((focus.side_scroll, focus.side_rows), (0, 0), "{size:?}");
        focus.node = node;
        render(&side, &theme, SIDE, &mut focus, &mut frame);
        assert_eq!(frame.print(), first, "reopened after {size:?}");
    }
}

fn markdown_tree(input: &[u8]) -> Tree {
    // One level for the table or links and one for the fixture's inline markup.
    let limits = skein_ui::Limits { markdown_depth: 2, ..LIMITS };
    let mut b = Builder::new(&limits);
    b.open(Role::Page);
    skein_ui::markdown::read(input, 0, &mut b);
    b.close();
    fixtures::finish(b)
}

#[expect(clippy::disallowed_types, reason = "lossy strings make the golden's failed byte comparison readable")]
fn assert_markdown_frame(input: &[u8], size: Size, theme: &Theme, expected: &[u8]) {
    let tree = markdown_tree(input);
    let mut frame = Frame::new(size);
    render(&tree, theme, size, &mut Focus::default(), &mut frame);
    let printed = frame.print();
    assert_eq!(String::from_utf8_lossy(&printed), String::from_utf8_lossy(expected));
    assert_eq!(printed.as_ref(), expected);
}

#[test]
#[expect(
    clippy::disallowed_macros,
    reason = "the hand-written frames independently pin the Markdown layout and paints"
)]
fn markdown_blocks_and_runs_take_their_theme_paints() {
    // Both paragraphs and the link fit, the long code line cuts, and the quote wraps.
    const SIZE: Size = Size { columns: 28, rows: 8 };
    let input = b"a `b` c [go](https://a.test)\n\n```\nfirst\n\n012345678901234567890123456789\n```\n\n> alpha beta gamma delta epsilon zeta eta\n\nAfter.";
    for (theme, expected) in [
        (fixtures::markdown_theme(), include_bytes!("golden/markdown-painted.txt").as_slice()),
        (fixtures::theme(), include_bytes!("golden/markdown-unpainted.txt").as_slice()),
    ] {
        assert_markdown_frame(input, SIZE, &theme, expected);
    }
}

const FENCED_CODE: &[u8] = "\
```rust
fn a() {} // b
let s: &'static str = \"中\";
```
```text
fn a() {} // b
```
```diff
+++ new
--- old
+added
-removed
 same
```
```rust
/* first
fn still comment
```
```rust
fn clean() {}
```
"
.as_bytes();
// Eleven source lines; even the widest Rust line and its bar fit.
const FENCED_CODE_SIZE: Size = Size { columns: 29, rows: 11 };

#[test]
#[expect(clippy::disallowed_macros, reason = "the golden pins the paints of every code span and block mark")]
fn code_paints_follow_the_language_and_reset_between_blocks() {
    assert_markdown_frame(
        FENCED_CODE,
        FENCED_CODE_SIZE,
        &fixtures::markdown_theme(),
        include_bytes!("golden/highlight-painted.txt"),
    );
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the golden pins the layout and colours at the cut")]
fn cut_code_is_coloured_and_lexed_past_the_edge() {
    // Twelve source columns after the bar cut through the string and before the comment opener.
    const SIZE: Size = Size { columns: 13, rows: 4 };
    assert_markdown_frame(
        b"```rust\nlet s = \"abcdefghi\";\nfn abcdefghijklmnop /*\nfn tail\n*/ fn end\n```",
        SIZE,
        &fixtures::markdown_theme(),
        include_bytes!("golden/highlight-cut.txt"),
    );
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the golden pins the pre-highlight code and block mark")]
fn no_class_tokens_keep_the_original_code_block_paint() {
    let mut theme = fixtures::markdown_theme();
    theme.keyword = None;
    theme.string = None;
    theme.comment = None;
    theme.added = None;
    theme.removed = None;
    assert_markdown_frame(FENCED_CODE, FENCED_CODE_SIZE, &theme, include_bytes!("golden/highlight-unpainted.txt"));
}

#[test]
fn a_link_only_repeats_an_address_its_label_does_not_say() {
    // Both links, including the second one's address, fit on their own row.
    const SIZE: Size = Size { columns: 31, rows: 2 };
    let tree = markdown_tree(b"[https://a.test](https://a.test)\n\n[https://A.test](https://a.test)");
    let mut frame = Frame::new(SIZE);
    render(&tree, &fixtures::markdown_theme(), SIZE, &mut Focus::default(), &mut frame);
    assert_eq!(frame.text().as_ref(), b"https://a.test\nhttps://A.test <https://a.test>\n");
}

#[test]
fn a_table_measures_inline_code_without_its_backticks() {
    // The two-column table fits with room left over; its first column is two cells.
    const SIZE: Size = Size { columns: 10, rows: 3 };
    let tree = markdown_tree(b"| x | y |\n| --- | --- |\n| `xy` | z |");
    let mut frame = Frame::new(SIZE);
    render(&tree, &fixtures::markdown_theme(), SIZE, &mut Focus::default(), &mut frame);
    assert_eq!(frame.text().as_ref(), "x  │ y\n───┼──\nxy │ z\n".as_bytes());
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the hand-written grids pin text and paint at each room")]
#[expect(clippy::disallowed_types, reason = "lossy strings make the golden's failed byte comparison readable")]
fn tables_share_ruled_columns() {
    let goals = fixtures::goals_table();
    let ragged = fixtures::ragged_table();
    let theme = fixtures::theme();
    for (tree, columns, rows, expected) in [
        (&goals, 102, 6, include_bytes!("golden/table-wide.txt").as_slice()),
        (&goals, 60, 8, include_bytes!("golden/table-narrowed.txt").as_slice()),
        (&goals, 32, 13, include_bytes!("golden/table-wrapped.txt").as_slice()),
        (&goals, 12, 9, include_bytes!("golden/table-cut.txt").as_slice()),
        (&ragged, 22, 7, include_bytes!("golden/table-ragged.txt").as_slice()),
    ] {
        let size = Size { rows, columns };
        let mut frame = Frame::new(size);
        render(tree, &theme, size, &mut Focus::default(), &mut frame);
        let printed = frame.print();
        assert_eq!(String::from_utf8_lossy(&printed), String::from_utf8_lossy(expected), "{columns} columns");
    }

    // A viewport can start and end inside one logical table row.
    let size = Size { columns: 32, rows: 3 };
    let mut frame = Frame::new(size);
    let mut focus = Focus { scroll: 5, ..Focus::default() };
    render(&goals, &theme, size, &mut focus, &mut frame);
    assert_eq!(
        frame.text().as_ref(),
        "        │ become       │\n        │ private to   │\n        │ the engine   │\n".as_bytes()
    );

    // At room two the cut table still lays a wide glyph and its continuation.
    let size = Size { columns: 2, rows: 5 };
    let mut frame = Frame::new(size);
    render(&ragged, &theme, size, &mut Focus::default(), &mut frame);
    assert_eq!(
        frame.row(4).expect("first data line"),
        [Cell { glyph: '界', paint: fixtures::BLUE_PAINT }, Cell { glyph: '\0', paint: fixtures::BLUE_PAINT },]
    );
    let cut = Size { columns: 1, rows: 5 };
    render(&ragged, &theme, cut, &mut Focus::default(), &mut frame);
    assert_eq!(frame.row(4).expect("clipped data line"), [Cell::BLANK]);
}

#[test]
#[expect(clippy::too_many_lines, reason = "focus, paint and caret rows share one test process")]
fn rendering_honours_focus_paints_scroll_and_frame_bounds() {
    let mut b = Builder::new(&LIMITS);
    b.open(Role::Page);
    b.open(Role::Main);
    b.region(fixtures::TOP);
    b.style(fixtures::RED);
    b.open(Role::TextField);
    b.name(b"Requested");
    b.bind(fixtures::binding());
    b.style(fixtures::BLUE);
    b.value(b"abc", 0);
    b.focus(4);
    b.close();
    b.close();
    fixtures::button(&mut b, b"Old");
    b.close();
    let requests = fixtures::finish(b);
    let side = fixtures::side(true);
    let side_none = fixtures::side(false);
    let draft = fixtures::id(&side, b"Draft");
    let later = fixtures::id(&side, b"Later");
    let scroll = fixtures::scroll();
    let fields = fixtures::fields();
    let theme = fixtures::theme();
    let requested = fixtures::id(&requests, b"Requested");
    let old = fixtures::id(&requests, b"Old");
    let end = fixtures::id(&scroll, b"End");
    // The scroll story has 21 rows; eight visible rows need offset 13.
    let small = SCROLL;
    let large = OVERSIZED;
    for (name, tree, initial, size, most, expected, cursor) in [
        (
            "side focus does not move the following body",
            &side,
            Focus { node: Some(draft), ..Focus::default() },
            SIDE,
            SIDE,
            Focus {
                node: Some(draft),
                scroll: 20,
                rows: 12,
                follow: true,
                ended: 1,
                side_rows: 12,
                ..Focus::default()
            },
            Some(Position { row: 3, column: 41 }),
        ),
        (
            "clipped side focus is not brought into view",
            &side,
            Focus { node: Some(later), ..Focus::default() },
            SIDE,
            SIDE,
            Focus {
                node: Some(later),
                scroll: 20,
                rows: 12,
                follow: true,
                ended: 1,
                side_rows: 12,
                ..Focus::default()
            },
            None,
        ),
        (
            "without a side the log wraps at the frame width",
            &side_none,
            Focus::default(),
            SIDE,
            SIDE,
            Focus { scroll: 4, rows: 12, follow: true, ended: 1, ..Focus::default() },
            None,
        ),
        (
            "new request",
            &requests,
            Focus { node: Some(old), caret: 1, scroll: 0, honoured: 3, ..Focus::default() },
            small,
            small,
            Focus { node: Some(requested), caret: 3, scroll: 0, honoured: 4, rows: 5, ..Focus::default() },
            Some(Position { row: 1, column: 17 }),
        ),
        (
            "old request",
            &requests,
            Focus { node: Some(old), caret: 1, scroll: 0, honoured: 5, ..Focus::default() },
            small,
            small,
            Focus { node: Some(old), caret: 1, scroll: 0, honoured: 5, rows: 5, ..Focus::default() },
            None,
        ),
        (
            "equal request",
            &requests,
            Focus { node: Some(old), caret: 1, scroll: 0, honoured: 4, ..Focus::default() },
            small,
            small,
            Focus { node: Some(old), caret: 1, scroll: 0, honoured: 4, rows: 5, ..Focus::default() },
            None,
        ),
        (
            "gone focus",
            &Tree::new(0),
            Focus { node: Some(old), caret: 1, scroll: 99, honoured: 5, ..Focus::default() },
            small,
            small,
            Focus { node: None, caret: 1, scroll: 0, honoured: 5, rows: 8, ..Focus::default() },
            None,
        ),
        (
            "noninteractive focus",
            &requests,
            Focus {
                node: Some(requests.get(0).expect("page exists").id),
                caret: 0,
                scroll: 0,
                honoured: 5,
                ..Focus::default()
            },
            small,
            small,
            Focus { node: None, caret: 0, scroll: 0, honoured: 5, rows: 5, ..Focus::default() },
            None,
        ),
        (
            "application follows without log",
            &scroll,
            Focus { follow: true, ..Focus::default() },
            small,
            small,
            Focus { scroll: 13, rows: 8, follow: true, ..Focus::default() },
            None,
        ),
        (
            "least scroll",
            &scroll,
            Focus { node: Some(end), ..Focus::default() },
            small,
            small,
            Focus { node: Some(end), caret: 0, scroll: 13, honoured: 0, rows: 8, follow: true, ..Focus::default() },
            None,
        ),
        (
            "visible focus preserves scroll",
            &scroll,
            Focus { node: Some(end), caret: 0, scroll: 13, honoured: 0, ..Focus::default() },
            small,
            small,
            Focus { node: Some(end), caret: 0, scroll: 13, honoured: 0, rows: 8, follow: true, ..Focus::default() },
            None,
        ),
        (
            "focus above the viewport",
            &fields,
            Focus { node: Some(fixtures::id(&fields, b"Name")), caret: 3, scroll: 4, honoured: 0, ..Focus::default() },
            TWO_FIELDS,
            TWO_FIELDS,
            Focus {
                node: Some(fixtures::id(&fields, b"Name")),
                caret: 3,
                scroll: 0,
                honoured: 0,
                rows: 2,
                ..Focus::default()
            },
            Some(Position { row: 0, column: 11 }),
        ),
        (
            "zero rows",
            &scroll,
            Focus { node: Some(end), caret: 0, scroll: 99, honoured: 0, ..Focus::default() },
            NO_ROWS,
            NO_ROWS,
            Focus { node: Some(end), caret: 0, scroll: 0, honoured: 0, rows: 0, ..Focus::default() },
            None,
        ),
        (
            "zero columns",
            &scroll,
            Focus { node: Some(end), caret: 0, scroll: 99, honoured: 0, ..Focus::default() },
            NO_COLUMNS,
            NO_COLUMNS,
            Focus { node: Some(end), caret: 0, scroll: 0, honoured: 0, rows: 0, ..Focus::default() },
            None,
        ),
        (
            "oversized render",
            &scroll,
            Focus { node: Some(end), ..Focus::default() },
            large,
            small,
            Focus { node: Some(end), caret: 0, scroll: 13, honoured: 0, rows: 8, follow: true, ..Focus::default() },
            None,
        ),
    ] {
        let mut focus = initial;
        let mut frame = Frame::new(most);
        render(tree, &theme, size, &mut focus, &mut frame);
        assert_eq!(focus, expected, "{name}");
        assert_eq!(frame.scroll(), expected.scroll, "{name}");
        assert_eq!(frame.cursor(), cursor, "{name}");
        assert_eq!(frame.size(), most, "{name}");
        let mut reference = Frame::new(most);
        let mut reference_focus = initial;
        render(tree, &theme, most, &mut reference_focus, &mut reference);
        assert_eq!(frame, reference, "{name}: each dimension is cut to most");
    }
    let under = Paint {
        fore: Some(crate::Rgb { red: 0, green: 255, blue: 0 }),
        back: Some(crate::Rgb { red: 255, green: 255, blue: 255 }),
        dim: true,
        ..Paint::NONE
    };
    for (name, region, expected) in [
        ("nearest token last", Paint::NONE, Paint { bold: true, ..fixtures::BLUE_PAINT }),
        (
            "tokens over region",
            under,
            Paint {
                bold: true,
                dim: true,
                back: Some(crate::Rgb { red: 255, green: 255, blue: 255 }),
                ..fixtures::BLUE_PAINT
            },
        ),
    ] {
        let mut theme = fixtures::theme();
        theme.regions.get_mut(0).expect("top look exists").paint = region;
        let mut frame = Frame::new(small);
        let mut focus = Focus { honoured: 5, ..Focus::default() };
        render(&requests, &theme, small, &mut focus, &mut frame);
        let cell = match frame.row(1) {
            Some(row) => row.get(3),
            None => None,
        };
        assert_eq!(cell, Some(&Cell { glyph: 'R', paint: expected }), "{name}");
    }
    for (name, role, value, entry, caret, expected, cursor) in [
        (
            "field end scroll",
            Role::TextField,
            b"abcdefghij".as_slice(),
            EntryKind::Text,
            Some(10),
            "> F: ghij\nTail\n\n\n",
            Some(Position { row: 0, column: 9 }),
        ),
        (
            "wide value caret",
            Role::TextField,
            "a界bc".as_bytes(),
            EntryKind::Text,
            Some(4),
            "> F: a界bc\nTail\n\n\n",
            Some(Position { row: 0, column: 8 }),
        ),
        (
            "mask per character",
            Role::TextField,
            "a\u{301}界".as_bytes(),
            EntryKind::Secret,
            None,
            "  F: ●●●\nTail\n\n\n",
            None,
        ),
        (
            "area caret wraps",
            Role::TextArea,
            b"one two three".as_slice(),
            EntryKind::Text,
            Some(13),
            "> F: one\n  two\n  three\nTail\n",
            Some(Position { row: 2, column: 7 }),
        ),
        (
            "field newline is space",
            Role::TextField,
            b"ab\ncd".as_slice(),
            EntryKind::Text,
            None,
            "  F: ab cd\nTail\n\n\n",
            None,
        ),
        (
            "placeholder caret",
            Role::TextField,
            b"".as_slice(),
            EntryKind::Text,
            Some(0),
            "> F: hint\nTail\n\n\n",
            Some(Position { row: 0, column: 5 }),
        ),
    ] {
        let tree = fixtures::field_tail(role, value, entry);
        let mut focus = match caret {
            Some(caret) => Focus { node: Some(fixtures::id(&tree, b"F")), caret, ..Focus::default() },
            None => Focus::default(),
        };
        let mut frame = Frame::new(FIELD_EDGE);
        render(&tree, &theme, FIELD_EDGE, &mut focus, &mut frame);
        assert_eq!(frame.text().as_ref(), expected.as_bytes(), "{name}");
        assert_eq!(frame.cursor(), cursor, "{name}");
    }
    let mut b = Builder::new(&LIMITS);
    b.open(Role::Page);
    for text in [b"First".as_slice(), b"Last"] {
        b.open(Role::ContentInfo);
        b.region(fixtures::BOTTOM);
        fixtures::leaf(&mut b, Role::Status, text);
        b.close();
    }
    b.close();
    let footers = fixtures::finish(b);
    // The lowest footer gets the only row, before the earlier footer.
    let one_row = Size { rows: 1, columns: 10 };
    let mut frame = Frame::new(one_row);
    render(&footers, &theme, one_row, &mut Focus::default(), &mut frame);
    assert_eq!(frame.text().as_ref(), b"Last\n");

    // The option uses its select's disabled state; every other control owns it.
    let control_size = Size { columns: 40, rows: 2 };
    for (role, state, disabled, bound, available, expected) in [
        (Role::Choice, State::Selected, false, true, true, "> (*) Choose\n\n"),
        (Role::Choice, State::Current, false, true, true, "> ( ) Choose (current)\n\n"),
        (Role::Check, State::Selected, false, true, true, "> [x] Choose\n\n"),
        (Role::Check, State::Pressed, false, true, true, "> [x] Choose\n\n"),
        (Role::Check, State::Required, false, true, true, "> [ ] Choose (required)\n\n"),
        (Role::Option, State::Selected, false, true, true, "Select:\n  > (*) Choose\n"),
        (Role::Option, State::Current, false, true, true, "Select:\n  > ( ) Choose (current)\n"),
        (Role::Tab, State::Selected, false, true, true, "> Choose (selected)\n\n"),
        (Role::MenuItem, State::Pressed, false, true, true, "> Choose (pressed)\n\n"),
        (Role::Check, State::Pressed, true, true, false, "  [x] Choose (disabled)\n\n"),
        (Role::Option, State::Selected, true, true, false, "Select: (disabled)\n    (*) Choose (disabled)\n"),
        (Role::Option, State::Selected, false, false, false, "Select:\n    (*) Choose\n"),
    ] {
        let tree = fixtures::role_control(role, state, disabled, bound);
        let id = fixtures::id(&tree, b"Choose");
        let mut focus = Focus { node: Some(id), ..Focus::default() };
        let mut frame = Frame::new(control_size);
        render(&tree, &theme, control_size, &mut focus, &mut frame);
        assert_eq!(focus.node, available.then_some(id), "{role:?} {state:?} disabled={disabled} bound={bound}");
        assert_eq!(frame.text().as_ref(), expected.as_bytes(), "{role:?} {state:?} disabled={disabled} bound={bound}");
        assert_eq!(frame.cursor(), None, "non-field controls have no caret");
        let text_column = if role == Role::Option { 4 } else { 2 };
        let text_row = u16::from(role == Role::Option);
        let cell = frame.row(text_row).expect("control row exists").get(text_column).expect("mark or name exists");
        assert_eq!(cell.paint.reverse, available, "the focused mark and text take the focus paint");
    }

    // Rows name semantic edges; sizes expose each complete layout with no padding rows.
    for (name, tree, size, expected) in [
        (
            "items keep inline runs before nested blocks",
            inline_items(),
            Size { columns: 40, rows: 3 },
            "- How temper works: a box.\n  - nested\n1. use `code` here\n",
        ),
        (
            "item runs wrap at their hanging indentation",
            inline_items(),
            Size { columns: 20, rows: 5 },
            "- How temper works:\n  a box.\n  - nested\n1. use `code` here\n\n",
        ),
        (
            "disclosure descriptions",
            fixtures::disclosures(),
            Size { columns: 20, rows: 5 },
            "unnamed description\nchild\nMore? first\n  next (expanded)\n  child\n",
        ),
        (
            "empty headers and data, outside headers",
            fixtures::table_edges(),
            Size { columns: 40, rows: 12 },
            concat!(
                "table\nheader row\nempty header\n                              │\n",
                "  data row\n  empty data cell\n──────────────────────────────┼─\nbetween\n",
                "data                          │\ncontinued (selected) (2 of 9) │\nSorted (descending)\noutside row\n",
            ),
        ),
        (
            "row wraps within its columns",
            fixtures::wrapped_row(),
            Size { columns: 20, rows: 3 },
            "alpha beta │ epsilon\ngamma      │\ndelta      │\n",
        ),
        (
            "code cuts, quote marks repeat, progress and unnamed fallback",
            fixtures::blocks(),
            Size { columns: 12, rows: 7 },
            "    12345678\n    abcdefg\n    ok\n> one\n> two\nWork:\nfallback\n",
        ),
        (
            "whole log, menu, nested tree positions and first-line states",
            fixtures::log_menu_tree(),
            Size { columns: 40, rows: 11 },
            "Log:\n  oldest\n  newest\nMenu:\n    Run\n- branch (expanded) (2 of 3)\n  continued\n  item description\n  - inner (1)\n- Details: (expanded) (3 of 3)\n    detail\n",
        ),
    ] {
        let mut frame = Frame::new(size);
        render(&tree, &theme, size, &mut Focus::default(), &mut frame);
        assert_eq!(frame.text().as_ref(), expected.as_bytes(), "{name}");
    }
}

#[test]
#[expect(clippy::disallowed_types, reason = "a string collects every field row's mismatch before failing")]
#[expect(clippy::use_debug, reason = "failed rows report the field cells and cursor")]
fn field_labels_follow_the_nearest_token() {
    use core::fmt::Write;
    let theme = fixtures::theme();
    let mut failures = String::new();
    for (name, role, value, entry, caret, nearer_label, expected, cursor) in [
        (
            "value and caret",
            Role::TextField,
            b"ab".as_slice(),
            EntryKind::Text,
            2,
            false,
            "> ab\nTail\n\n\n",
            Position { row: 0, column: 4 },
        ),
        (
            "placeholder paint",
            Role::TextField,
            b"".as_slice(),
            EntryKind::Text,
            0,
            false,
            "> Ask temp\nTail\n\n\n",
            Position { row: 0, column: 2 },
        ),
        (
            "area wraps at focus columns",
            Role::TextArea,
            b"one two three".as_slice(),
            EntryKind::Text,
            13,
            false,
            "> one two\n  three\nTail\n\n",
            Position { row: 1, column: 7 },
        ),
        (
            "secret masks characters",
            Role::TextField,
            "a\u{301}界".as_bytes(),
            EntryKind::Secret,
            6,
            false,
            "> ●●●\nTail\n\n\n",
            Position { row: 0, column: 5 },
        ),
        (
            "nearer token restores label",
            Role::TextField,
            b"ab".as_slice(),
            EntryKind::Text,
            2,
            true,
            "> F: ab\nTail\n\n\n",
            Position { row: 0, column: 7 },
        ),
        (
            "value scrolls to caret",
            Role::TextField,
            b"abcdefghij".as_slice(),
            EntryKind::Text,
            10,
            false,
            "> defghij\nTail\n\n\n",
            Position { row: 0, column: 9 },
        ),
    ] {
        let tree = fixtures::field_look(role, value, entry, nearer_label, &[]);
        let field = fixtures::id(&tree, b"F");
        let mut focus = Focus { node: Some(field), caret, ..Focus::default() };
        let mut frame = Frame::new(FIELD_EDGE);
        render(&tree, &theme, FIELD_EDGE, &mut focus, &mut frame);
        let text = frame.text();
        if text.as_ref() != expected.as_bytes() || frame.cursor() != Some(cursor) {
            writeln!(
                &mut failures,
                "{name}: text {text:?}, cursor {:?}; expected {expected:?}, {cursor:?}",
                frame.cursor()
            )
            .expect("writing to a string succeeds");
        }
        if value.is_empty() {
            let paint = theme.focus.over(theme.placeholder.over(theme.base));
            for cell in frame.row(0).expect("field row exists").iter().skip(2) {
                if cell.paint != paint {
                    writeln!(&mut failures, "{name}: placeholder cell {cell:?}, expected {paint:?}")
                        .expect("writing to a string succeeds");
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures}");
}

#[test]
#[expect(clippy::disallowed_types, reason = "a string collects every field row's mismatch before failing")]
#[expect(clippy::use_debug, reason = "failed rows report the field bytes")]
fn unlabelled_fields_lay_their_value_alone() {
    use core::fmt::Write;
    let theme = fixtures::theme();
    // One field row and Tail; the width leaves room for any unwanted annotation.
    let size = Size { columns: 80, rows: 2 };
    let mut failures = String::new();
    for (name, role, value, entry, states, labelled, expected) in [
        (
            "submitting placeholder",
            Role::TextArea,
            b"".as_slice(),
            EntryKind::Text,
            &[State::SubmitsOnEnter][..],
            false,
            "> Ask temper\nTail\n",
        ),
        (
            "submitting value",
            Role::TextArea,
            b"Hello".as_slice(),
            EntryKind::Text,
            &[State::SubmitsOnEnter][..],
            false,
            "> Hello\nTail\n",
        ),
        (
            "entry and states",
            Role::TextField,
            b"Hello".as_slice(),
            EntryKind::Email,
            &[State::Required, State::Invalid][..],
            false,
            "> Hello\nTail\n",
        ),
        (
            "disabled field",
            Role::TextArea,
            b"Hello".as_slice(),
            EntryKind::Text,
            &[State::Disabled][..],
            false,
            "  Hello\nTail\n",
        ),
        (
            "labelled submitting value",
            Role::TextArea,
            b"Hello".as_slice(),
            EntryKind::Text,
            &[State::SubmitsOnEnter][..],
            true,
            "> F: Hello (enter sends)\nTail\n",
        ),
        (
            "labelled entry and states",
            Role::TextField,
            b"Hello".as_slice(),
            EntryKind::Email,
            &[State::Required, State::Invalid][..],
            true,
            "> F: Hello (email) (invalid) (required)\nTail\n",
        ),
    ] {
        let tree = fixtures::field_look(role, value, entry, labelled, states);
        let mut focus = Focus { node: Some(fixtures::id(&tree, b"F")), ..Focus::default() };
        let mut frame = Frame::new(size);
        render(&tree, &theme, size, &mut focus, &mut frame);
        let text = frame.text();
        if text.as_ref() != expected.as_bytes() {
            writeln!(&mut failures, "{name}: text {text:?}; expected {expected:?}")
                .expect("writing to a string succeeds");
        }
    }
    assert!(failures.is_empty(), "{failures}");
}

#[test]
#[expect(clippy::disallowed_types, reason = "the diagnostic collects every failed table row")]
#[expect(clippy::use_debug, reason = "description rows report the role and mismatched cell")]
#[expect(clippy::too_many_lines, reason = "look contract rows share text and cell assertions")]
fn rendering_lays_end_alignment_bands_and_title_parts() {
    use core::fmt::Write;
    let mut failures = String::new();
    let theme = fixtures::theme();
    // Eight columns expose the exact-width edge and leave a four-cell padded interior.
    let line_size = Size { columns: 8, rows: 1 };
    let band_size = Size { columns: 8, rows: 4 };
    let band_paint = Paint { back: fixtures::BAND_PAINT.back, ..fixtures::RED_PAINT };
    let edge_paint = Paint { back: fixtures::REGION_PAINT.back, ..fixtures::RED_PAINT };
    let border_paint = Paint { bold: true, ..fixtures::REGION_PAINT };
    let end_title = b"Hello / Ask T2 on box";
    // The 21-cell end part needs six more inner columns; a box adds two sides.
    let rule_fit = Size { columns: 27, rows: 2 };
    let rule_narrow = Size { columns: 26, rows: 2 };
    let box_fit = Size { columns: 29, rows: 2 };
    let box_narrow = Size { columns: 28, rows: 2 };
    let title_size = Size { columns: 40, rows: 2 };
    for (name, tree, size, expected, cells) in [
        (
            "first side in preorder alone is laid",
            fixtures::side_regions(&[fixtures::SIDE, fixtures::SIDE]),
            Size { columns: 20, rows: 3 },
            "Body      │ First\n          │\n          │\n",
            &[
                (Position { row: 0, column: 10 }, Cell { glyph: '│', paint: border_paint }),
                (Position { row: 2, column: 19 }, Cell { glyph: ' ', paint: fixtures::REGION_PAINT }),
            ][..],
        ),
        (
            "a region without a look stays in the body before the side",
            fixtures::side_regions(&[skein_ui::Region { owner: fixtures::OWNER, number: 99 }, fixtures::SIDE]),
            Size { columns: 20, rows: 3 },
            "Body      │ Second\nFirst     │\n          │\n",
            &[][..],
        ),
        (
            "side width rounds down at odd columns",
            fixtures::side_regions(&[fixtures::SIDE]),
            Size { columns: 19, rows: 3 },
            "Body      │ First\n          │\n          │\n",
            &[(Position { row: 0, column: 10 }, Cell { glyph: '│', paint: border_paint })][..],
        ),
        (
            "a zero-width side draws nothing and stays out of body measure",
            fixtures::side_regions(&[fixtures::SIDE]),
            Size { columns: 1, rows: 5 },
            "B\no\nd\ny\n\n",
            &[][..],
        ),
        (
            "divider exhausts side width",
            fixtures::side_regions(&[fixtures::SIDE]),
            Size { columns: 2, rows: 5 },
            "B│\no│\nd│\ny│\n │\n",
            &[][..],
        ),
        (
            "padding exhausts side width",
            fixtures::side_regions(&[fixtures::SIDE]),
            Size { columns: 6, rows: 3 },
            "Bod│\ny  │\n   │\n",
            &[(Position { row: 0, column: 4 }, Cell { glyph: ' ', paint: fixtures::REGION_PAINT })][..],
        ),
        (
            "bottom and top leave no rows for the side",
            fixtures::side(true),
            Size { columns: 20, rows: 1 },
            "Ready\n",
            &[][..],
        ),
        (
            "spaced options menu",
            fixtures::spaced_options(),
            Size { columns: 20, rows: 5 },
            "  F:\n  One\n\n  Two\nAfter\n",
            &[][..],
        ),
        (
            "gap uses region paint without token attributes",
            fixtures::entry_spacing(false, false, true),
            Size { columns: 20, rows: 7 },
            "╭──────────────────╮\n│ Before           │\n│ First            │\n│                  │\n│ Last             │\n│ After            │\n╰──────────────────╯\n",
            &[(Position { row: 3, column: 2 }, Cell { glyph: ' ', paint: fixtures::REGION_PAINT })][..],
        ),
        (
            "spaced first and last children have no outer gap",
            fixtures::entry_spacing(false, false, false),
            Size { columns: 20, rows: 5 },
            "Before\nFirst\n\nLast\nAfter\n",
            &[(Position { row: 2, column: 0 }, Cell::BLANK)][..],
        ),
        (
            "spaced grandchildren stay adjacent",
            fixtures::entry_spacing(true, false, false),
            Size { columns: 20, rows: 7 },
            "Before\nFirst\ninner\n\nLast\ninner\nAfter\n",
            &[(Position { row: 3, column: 0 }, Cell::BLANK)][..],
        ),
        (
            "children laid as no row take no gap",
            fixtures::entry_spacing(false, true, false),
            Size { columns: 20, rows: 5 },
            "Before\nFirst\n\nLast\nAfter\n",
            &[][..],
        ),
        (
            "numbered item ignores mark",
            fixtures::entry_mark(true, true),
            Size { columns: 20, rows: 1 },
            "3. Words\n",
            &[(Position { row: 0, column: 0 }, Cell { glyph: '3', paint: fixtures::DIM })][..],
        ),
        (
            "nearest token mark wins",
            fixtures::entry_mark(false, true),
            Size { columns: 20, rows: 1 },
            "▸ Words\n",
            &[(Position { row: 0, column: 0 }, Cell { glyph: '▸', paint: fixtures::DIM })][..],
        ),
        (
            "ancestor mark reaches item",
            fixtures::entry_mark(false, false),
            Size { columns: 20, rows: 1 },
            "✦ Words\n",
            &[
                (Position { row: 0, column: 0 }, Cell { glyph: '✦', paint: fixtures::ACCENT }),
                (Position { row: 0, column: 2 }, Cell { glyph: 'W', paint: Paint::NONE }),
            ][..],
        ),
        (
            "options names without descriptions stay unpadded",
            fixtures::options(false, false, false),
            Size { columns: 24, rows: 8 },
            "────────────────────────\n  Command: /\n  /model\n  /new\n  /chats\n  /theme\n  /help\n────────────────────────\n",
            &[(Position { row: 2, column: 8 }, Cell { glyph: ' ', paint: Paint::NONE })][..],
        ),
        ("exact room", fixtures::look_line(b"12345678", fixtures::END, None), line_size, "12345678\n", &[][..]),
        ("nearest end under start", fixtures::look_line(b"End", fixtures::END, None), line_size, "     End\n", &[][..]),
        (
            "band over region",
            fixtures::look_line(b"a\nb", fixtures::BAND, Some(fixtures::LOOKS_TOP)),
            band_size,
            "╭──────╮\n│ a    │\n│ b    │\n╰──────╯\n",
            &[
                (Position { row: 1, column: 0 }, Cell { glyph: '│', paint: edge_paint }),
                (Position { row: 1, column: 2 }, Cell { glyph: 'a', paint: band_paint }),
                (Position { row: 1, column: 5 }, Cell { glyph: ' ', paint: band_paint }),
                (Position { row: 2, column: 5 }, Cell { glyph: ' ', paint: band_paint }),
            ][..],
        ),
        (
            "title before end",
            fixtures::end_title(),
            Size { columns: 12, rows: 2 },
            "+- Title --+\n+----------+\n",
            &[][..],
        ),
        (
            "rule title at the end",
            fixtures::title_parts(fixtures::TITLED_RULES, b"", end_title),
            title_size,
            "─────────────── Hello / Ask T2 on box ──\n────────────────────────────────────────\n",
            &[
                (Position { row: 0, column: 1 }, Cell { glyph: '─', paint: border_paint }),
                (Position { row: 0, column: 16 }, Cell { glyph: 'H', paint: edge_paint }),
            ][..],
        ),
        (
            "box title at the end only",
            fixtures::title_parts(fixtures::LOOKS_TOP, b"", end_title),
            title_size,
            "╭────────────── Hello / Ask T2 on box ─╮\n╰──────────────────────────────────────╯\n",
            &[
                (Position { row: 0, column: 2 }, Cell { glyph: '─', paint: border_paint }),
                (Position { row: 0, column: 16 }, Cell { glyph: 'H', paint: edge_paint }),
            ][..],
        ),
        (
            "rule title start and end",
            fixtures::title_parts(fixtures::TITLED_RULES, b"Title", b"long end"),
            title_size,
            "─ Title ──────────────────── long end ──\n────────────────────────────────────────\n",
            &[
                (Position { row: 0, column: 2 }, Cell { glyph: 'T', paint: edge_paint }),
                (Position { row: 0, column: 29 }, Cell { glyph: 'l', paint: edge_paint }),
            ][..],
        ),
        (
            "rule title too narrow",
            fixtures::title_parts(fixtures::TITLED_RULES, b"", end_title),
            rule_narrow,
            "──────────────────────────\n──────────────────────────\n",
            &[(Position { row: 0, column: 1 }, Cell { glyph: '─', paint: border_paint })][..],
        ),
        (
            "rule end title fits exactly",
            fixtures::title_parts(fixtures::TITLED_RULES, b"", end_title),
            rule_fit,
            "── Hello / Ask T2 on box ──\n───────────────────────────\n",
            &[(Position { row: 0, column: 3 }, Cell { glyph: 'H', paint: edge_paint })][..],
        ),
        (
            "box end title fits exactly",
            fixtures::title_parts(fixtures::LOOKS_TOP, b"", end_title),
            box_fit,
            "╭─── Hello / Ask T2 on box ─╮\n╰───────────────────────────╯\n",
            &[(Position { row: 0, column: 5 }, Cell { glyph: 'H', paint: edge_paint })][..],
        ),
        (
            "box end title too narrow",
            fixtures::title_parts(fixtures::LOOKS_TOP, b"", end_title),
            box_narrow,
            "╭──────────────────────────╮\n╰──────────────────────────╯\n",
            &[(Position { row: 0, column: 2 }, Cell { glyph: '─', paint: border_paint })][..],
        ),
        (
            "rule title at the start only",
            fixtures::title_parts(fixtures::TITLED_RULES, b"Title", b""),
            Size { columns: 12, rows: 2 },
            "─ Title ────\n────────────\n",
            &[(Position { row: 0, column: 2 }, Cell { glyph: 'T', paint: edge_paint })][..],
        ),
    ] {
        let mut frame = Frame::new(size);
        render(&tree, &theme, size, &mut Focus::default(), &mut frame);
        if frame.text().as_ref() != expected.as_bytes() {
            writeln!(failures, "{name}: text {} differs from {expected}", String::from_utf8_lossy(&frame.text()))
                .expect("diagnostic writes");
        }
        for (at, cell) in cells {
            let drawn = match frame.row(at.row) {
                Some(row) => row.get(usize::from(at.column)),
                None => None,
            };
            if drawn != Some(cell) {
                writeln!(failures, "{name}: paint or glyph differs at {} {}", at.row, at.column)
                    .expect("diagnostic writes");
            }
        }
    }
    for (role, row, column) in [(Role::Group, 1, 2), (Role::Item, 2, 4), (Role::Disclosure, 1, 8)] {
        let tree = fixtures::described(role);
        let size = Size { columns: 24, rows: 5 };
        let mut frame = Frame::new(size);
        render(&tree, &theme, size, &mut Focus::default(), &mut frame);
        let expected = Cell { glyph: 'W', paint: fixtures::DIM.over(fixtures::REGION_PAINT) };
        let cell = frame.row(row).expect("description row exists").get(column);
        if cell != Some(&expected) {
            writeln!(failures, "description paint replaces all tokens for {role:?}: {cell:?}, expected {expected:?}")
                .expect("diagnostic writes");
        }
    }
    assert!(failures.is_empty(), "{failures}");
}

#[test]
fn a_two_column_mark_gap_hangs_the_whole_item() {
    // Twenty columns leave seventeen for the words, enough to wrap both lines.
    const SIZE: Size = Size { columns: 20, rows: 4 };
    let mut theme = fixtures::theme();
    for look in &mut theme.styles {
        if look.style == fixtures::RUN {
            look.mark = Some(crate::Mark { glyph: '└', paint: fixtures::DIM, gap: 2 });
        }
    }
    let mut b = Builder::new(&LIMITS);
    b.open(Role::Page);
    b.open(Role::Item);
    b.style(fixtures::RUN);
    b.text(skein_ui::Run::Plain, b"alpha beta gamma delta epsilon");
    b.open(Role::Paragraph);
    b.text(skein_ui::Run::Plain, b"zeta later paragraph");
    b.close();
    b.close();
    b.close();
    let mut frame = Frame::new(SIZE);
    render(&b.finish(), &theme, SIZE, &mut Focus::default(), &mut frame);
    assert_eq!(
        frame.text().as_ref(),
        "└  alpha beta gamma\n   delta epsilon\n   zeta later\n   paragraph\n".as_bytes()
    );
}

#[test]
#[expect(clippy::disallowed_types, reason = "the diagnostic reports every scroll contract row")]
#[expect(clippy::use_debug, reason = "failed rows report the focus state and first line")]
fn body_scroll_follows_end_requests_growth_and_visible_focus() {
    use core::fmt::Write;
    let mut failures = String::new();
    let theme = fixtures::theme();
    // The three-row foot leaves nine rows; thirty entries need scroll 21.
    for (name, entries, request, continues, body_focus, initial, scroll, follow, ended, first) in [
        (
            "new request",
            30,
            Some(2),
            false,
            false,
            Focus { ended: 1, ..Focus::default() },
            21,
            true,
            2,
            b"22".as_slice(),
        ),
        (
            "equal request stays away",
            35,
            Some(1),
            false,
            false,
            Focus { scroll: 7, ended: 1, ..Focus::default() },
            7,
            false,
            1,
            b"8",
        ),
        (
            "older request stays away",
            35,
            Some(1),
            false,
            false,
            Focus { scroll: 7, ended: 2, ..Focus::default() },
            7,
            false,
            2,
            b"8",
        ),
        (
            "continued log",
            30,
            Some(2),
            true,
            false,
            Focus { follow: true, scroll: 7, ..Focus::default() },
            7,
            false,
            2,
            b"8",
        ),
        ("body focus wins", 30, None, false, true, Focus { follow: true, ..Focus::default() }, 0, true, 0, b"> Before"),
        ("paged to end", 30, None, false, false, Focus { scroll: 21, ..Focus::default() }, 21, true, 0, b"22"),
        ("short body", 3, None, false, false, Focus::default(), 0, false, 0, b"1"),
    ] {
        let tree = fixtures::following(entries, request, continues, body_focus);
        let mut focus = initial;
        focus.node = Some(fixtures::id(&tree, if body_focus { b"Before" } else { b"Ask" }));
        let mut frame = Frame::new(BANDS);
        render(&tree, &theme, BANDS, &mut focus, &mut frame);
        let top = frame.text();
        if (focus.scroll, focus.follow, focus.ended, focus.rows) != (scroll, follow, ended, 9)
            || first_line(&top) != first
        {
            writeln!(failures, "{name}: {focus:?}, first {:?}", first_line(&top)).expect("diagnostic");
        }
    }
    let mut focus = Focus::default();
    for (name, entries, clear, scroll, first) in [
        ("start", 30, false, 21, b"22".as_slice()),
        ("grown five", 35, false, 26, b"27"),
        ("cleared then grown", 40, true, 26, b"27"),
    ] {
        let tree = fixtures::following(entries, Some(1), false, false);
        focus.node = Some(fixtures::id(&tree, b"Ask"));
        if clear {
            focus.follow = false;
        }
        let mut frame = Frame::new(BANDS);
        render(&tree, &theme, BANDS, &mut focus, &mut frame);
        if (focus.scroll, focus.follow, focus.ended, focus.rows) != (scroll, !clear, 1, 9)
            || first_line(&frame.text()) != first
        {
            writeln!(failures, "{name}: {focus:?}").expect("diagnostic");
        }
    }
    assert!(failures.is_empty(), "{failures}");
}

fn keyed_body(before: &[&[u8]], held: bool) -> Tree {
    let mut b = Builder::new(&LIMITS);
    b.open(Role::Page);
    b.open(Role::Log);
    for line in before {
        b.open(Role::Paragraph);
        b.text(skein_ui::Run::Plain, line);
        b.close();
    }
    if held {
        b.open(Role::Item);
        b.key(skein_ui::Key { owner: fixtures::SAID.owner, kind: 1, a: 2, b: 0 });
        b.text(skein_ui::Run::Plain, b"First\nMiddle\nLast");
        b.close();
    }
    for line in [b"Tail 1", b"Tail 2", b"Tail 3", b"Tail 4", b"Tail 5"] {
        b.open(Role::Paragraph);
        b.text(skein_ui::Run::Plain, line);
        b.close();
    }
    b.close();
    b.close();
    b.finish()
}

#[test]
fn reading_back_keeps_the_keyed_item_and_its_row() {
    const SIZE: Size = Size { columns: 12, rows: 3 };
    let theme = fixtures::theme();
    let mut focus = Focus { scroll: 2, ..Focus::default() };
    let mut frame = Frame::new(SIZE);
    let original = keyed_body(&[b"Before"], true);
    render(&original, &theme, SIZE, &mut focus, &mut frame);
    let shown = frame.text();
    assert_eq!(shown.as_ref(), b"  Middle\n  Last\nTail 1\n");
    for (before, scroll) in [
        (&[b"Added".as_slice(), b"Before"][..], 3),
        (&[b"Added".as_slice(), b"Before enough words to add rows"][..], 5),
        (&[b"Added".as_slice(), b"Before"][..], 3),
        (&[][..], 1),
    ] {
        let tree = keyed_body(before, true);
        render(&tree, &theme, SIZE, &mut focus, &mut frame);
        assert_eq!((frame.scroll(), frame.text()), (scroll, shown.clone()));
        render(&tree, &theme, SIZE, &mut focus, &mut frame);
        assert_eq!((frame.scroll(), frame.text()), (scroll, shown.clone()));
    }

    let gone = keyed_body(&[], false);
    render(&gone, &theme, SIZE, &mut focus, &mut frame);
    assert_eq!((frame.scroll(), first_line(&frame.text())), (1, b"Tail 2".as_slice()));

    focus.scroll = 2;
    render(&gone, &theme, SIZE, &mut focus, &mut frame);
    assert!(focus.follow);
    render(&original, &theme, SIZE, &mut focus, &mut frame);
    assert_eq!(frame.text().as_ref(), b"Tail 3\nTail 4\nTail 5\n");
}

// A said item has ten text cells after its mark and gap: each prompt wraps to two rows.
const PIN_BODY: Size = Size { columns: 12, rows: 3 };

fn pin_frame(tree: &Tree, size: Size, mut focus: Focus, pinned: bool) -> (Frame, Focus) {
    let mut theme = fixtures::theme();
    for look in &mut theme.styles {
        if look.style == fixtures::SAID {
            look.pinned = pinned;
        }
    }
    let mut frame = Frame::new(size);
    render(tree, &theme, size, &mut focus, &mut frame);
    (frame, focus)
}

#[test]
fn body_pins_the_last_scrolled_away_prompt() {
    let tree = fixtures::pinned_log(fixtures::PROMPTS, None, false);
    // Before is row 0, the prompts start on 1 and 5, and the replies follow each.
    for (name, scroll, want) in [
        ("in view", 0, "Before\n❯ one two\n  three four\n"),
        ("scrolled into a turn", 3, "❯ one two t…\n- a\n- b\n"),
        ("later prompt below the top", 4, "❯ one two t…\n- b\n❯ five six\n"),
        ("back to the next prompt", 5, "❯ five six\n  seven\n- c\n"),
        ("later prompt wins", 7, "❯ five six …\n- c\n- d\n"),
    ] {
        let (frame, focus) = pin_frame(&tree, PIN_BODY, Focus { scroll, ..Focus::default() }, true);
        assert_eq!(frame.text().as_ref(), want.as_bytes(), "{name}");
        assert_eq!((focus.scroll, frame.scroll(), focus.rows), (scroll, scroll, PIN_BODY.rows), "{name}");
    }
}

#[test]
fn pinned_body_keeps_following_the_last_content_rows() {
    // Seven rows start at the reply before the second prompt. Reserving one row
    // starts the content at the second prompt without changing which pin was selected.
    const WINDOW: Size = Size { rows: 7, ..PIN_BODY };
    const REQUEST: u64 = 9;
    let tree = fixtures::pinned_log(fixtures::PROMPTS, Some(REQUEST), false);
    let (plain, plain_focus) = pin_frame(&tree, WINDOW, Focus::default(), false);
    let (pinned, focus) = pin_frame(&tree, WINDOW, Focus::default(), true);
    let (plain, pinned_text) = (plain.text(), pinned.text());
    assert_eq!(plain.strip_prefix(b"- b\n"), Some("❯ five six\n  seven\n- c\n- d\n- e\n- f\n".as_bytes()));
    assert_eq!(pinned_text.strip_prefix("❯ one two t…\n".as_bytes()), plain.strip_prefix(b"- b\n"));
    assert_eq!((focus.rows, focus.follow, focus.ended), (plain_focus.rows, true, REQUEST));
    assert_eq!((focus.scroll, pinned.scroll()), (5, 5));
}

#[test]
fn pinned_line_cuts_to_cells_and_stops_at_first_break() {
    let [first_prompt, second_prompt] = fixtures::PROMPTS;
    for (name, first, want) in [
        ("one row, not wrapped", first_prompt, "❯ one two t…"),
        ("split paragraph", b"short\nsecond paragraph", "❯ short"),
        ("exactly full", b"abcdefghij", "❯ abcdefghij"),
        ("ellipsis replaces a wide glyph's continuation", "abcdefgh中x".as_bytes(), "❯ abcdefgh …"),
        ("wide glyph past the last cell", "abcdefghi中".as_bytes(), "❯ abcdefghi…"),
    ] {
        let tree = fixtures::pinned_log([first, second_prompt], None, false);
        // Row 2 is below the first prompt's start, whether its own lines wrap or not.
        let (frame, _) = pin_frame(&tree, PIN_BODY, Focus { scroll: 2, ..Focus::default() }, true);
        assert_eq!(first_line(&frame.text()), want.as_bytes(), "{name}");
        let (mark, rest) = frame.row(0).expect("pinned row").split_first().expect("mark and text");
        assert_eq!(*mark, Cell { glyph: '❯', paint: fixtures::DIM.over(fixtures::BAND_PAINT) }, "{name}");
        for cell in rest {
            assert_eq!(cell.paint, fixtures::BAND_PAINT, "{name}: band and mark gap");
        }
    }
}

#[test]
fn pinned_body_leaves_all_side_region_rows_untouched() {
    const HALF: Size = Size { columns: 24, ..PIN_BODY };
    let tree = fixtures::pinned_log(fixtures::PROMPTS, None, true);
    let (frame, focus) = pin_frame(&tree, HALF, Focus { scroll: 3, ..Focus::default() }, true);
    assert_eq!(
        frame.text().as_ref(),
        "❯ one two t…│ Side one\n- a         │ Side two\n- b         │ Side end\n".as_bytes()
    );
    assert_eq!((focus.scroll, focus.rows), (3, HALF.rows));
}

#[test]
#[expect(clippy::disallowed_types, reason = "the diagnostic reports every active item contract row")]
#[expect(clippy::use_debug, reason = "failed rows report the active item")]
#[expect(clippy::manual_map, reason = "the subset uses an explicit match instead of a closure")]
fn options_keep_an_enabled_active_item_only_while_field_focused() {
    use core::fmt::Write;
    let mut failures = String::new();
    for (name, disabled, omitted, current, focused, expected) in [
        ("selected initially", false, false, None, true, Some(b"/new".as_slice())),
        ("kept", false, false, Some(b"/help".as_slice()), true, Some(b"/help".as_slice())),
        ("disabled", true, false, Some(b"/new".as_slice()), true, Some(b"/model".as_slice())),
        ("gone", false, true, Some(b"/new".as_slice()), true, Some(b"/model".as_slice())),
        ("lost focus", false, false, Some(b"/help".as_slice()), false, None),
    ] {
        let tree = fixtures::options(disabled, omitted, true);
        let active = match current {
            // The removed item uses an id absent from the new tree.
            Some(name) if omitted && name == b"/new" => Some(skein_ui::NodeId(u32::MAX)),
            Some(name) => Some(fixtures::id(&tree, name)),
            None => None,
        };
        let node = if focused { Some(fixtures::id(&tree, b"Command")) } else { None };
        let mut focus = Focus { node, active, ..Focus::default() };
        let mut frame = Frame::new(OPTIONS);
        render(&tree, &fixtures::theme(), OPTIONS, &mut focus, &mut frame);
        let expected = match expected {
            Some(name) => Some(fixtures::id(&tree, name)),
            None => None,
        };
        if focus.active != expected {
            writeln!(failures, "{name}: {:?}", focus.active).expect("diagnostic");
        }
    }
    let tree = fixtures::following(3, None, false, false);
    let mut focus =
        Focus { node: Some(fixtures::id(&tree, b"Ask")), active: Some(skein_ui::NodeId(u32::MAX)), ..Focus::default() };
    let mut frame = Frame::new(BANDS);
    render(&tree, &fixtures::theme(), BANDS, &mut focus, &mut frame);
    if focus.active.is_some() {
        writeln!(failures, "menu gone: {:?}", focus.active).expect("diagnostic");
    }
    assert!(failures.is_empty(), "{failures}");
}

#[test]
fn active_name_paint_replaces_tokens_only_for_the_active_name() {
    let tree = fixtures::options(false, false, true);
    let region = Paint { underline: true, ..Paint::NONE };
    for replacement in [None, Some(Paint::NONE), Some(Paint { italic: true, ..fixtures::DIM })] {
        let mut theme = fixtures::theme();
        theme.focus = fixtures::ACCENT;
        for look in &mut theme.regions {
            if look.region == fixtures::RULES {
                look.paint = region;
            }
        }
        for look in &mut theme.styles {
            if look.style == fixtures::RED {
                look.active_name = replacement;
            }
        }
        let composed = fixtures::RED_PAINT.over(region);
        let name = replacement.unwrap_or(fixtures::RED_PAINT).over(region);
        let active = theme.focus.over(theme.active.over(composed));
        let expected = theme.focus.over(theme.active.over(name));
        let mut focus = Focus { node: Some(fixtures::id(&tree, b"Command")), ..Focus::default() };
        let mut frame = Frame::new(OPTIONS);
        render(&tree, &theme, OPTIONS, &mut focus, &mut frame);
        let mut found = 0_usize;
        for row in 0..OPTIONS.rows {
            let cells = frame.row(row).unwrap();
            if cells[2].glyph != '/' || cells[3].glyph == ' ' {
                continue;
            }
            found += 1;
            if cells[0].glyph == theme.glyphs.focus {
                assert_eq!(cells[2].paint, expected, "active name");
                assert_eq!(cells[0].paint, active, "focus mark");
                assert_eq!(cells[11].paint, active, "description");
                assert_eq!(cells[59].paint, theme.active.over(composed), "band");
            } else {
                assert_eq!(cells[2].paint, composed, "inactive name");
            }
            if cells[3].glyph == 'c' {
                assert_eq!((cells[0].glyph, cells[1].glyph), (' ', ' '), "disabled focus columns");
                for cell in &cells[2..8] {
                    assert_eq!(cell.paint, composed, "disabled name");
                }
            }
        }
        assert_eq!(found, 5);
    }
}

#[test]
fn focused_value_paint_leaves_the_focus_paint_on_the_mark_alone() {
    let own = fixtures::BLUE_PAINT.over(fixtures::DIM).over(fixtures::BAND_PAINT);
    let accent = Paint { reverse: true, ..fixtures::ACCENT };
    let coloured = Paint { underline: true, ..fixtures::RED_PAINT };
    for (earlier, later, expected) in [
        (None, None, accent.over(own)),
        (None, Some(Paint::NONE), own),
        (None, Some(coloured), coloured.over(own)),
        (Some(coloured), Some(Paint::NONE), own),
        (Some(Paint::NONE), None, own),
    ] {
        for (labelled, focused) in [(true, true), (false, true), (true, false), (false, false)] {
            let mut theme = fixtures::theme();
            theme.focus = accent;
            for look in &mut theme.regions {
                if look.region == fixtures::BOTTOM {
                    look.place = crate::Place::Body;
                    look.arrange = crate::Arrange::Lines;
                    look.paint = fixtures::BAND_PAINT;
                }
            }
            for look in &mut theme.styles {
                if look.style == fixtures::BLUE {
                    look.focused_value = earlier;
                }
                if look.style == fixtures::NO_LABEL {
                    look.focused_value = later;
                    look.label = labelled;
                }
            }
            for (role, value, cells, caret, placeholder) in [
                (Role::TextField, b"ab".as_slice(), &[(0, 5, 'a'), (0, 6, 'b')][..], (0, 7), false),
                (Role::TextField, b"".as_slice(), &[(0, 5, 'h')][..], (0, 5), true),
                (
                    Role::TextArea,
                    b"ab\ncd".as_slice(),
                    &[(0, 5, 'a'), (0, 6, 'b'), (1, 2, 'c'), (1, 3, 'd')][..],
                    (1, 4),
                    false,
                ),
            ] {
                let tree = fixtures::styled_field(role, value);
                let mut focus = Focus::default();
                if focused {
                    focus.node = Some(fixtures::id(&tree, b"F"));
                    focus.caret = u32::try_from(value.len()).unwrap();
                }
                let mut frame = Frame::new(FIELDS);
                render(&tree, &theme, FIELDS, &mut focus, &mut frame);
                let mark = if focused { theme.focus.over(own) } else { own };
                let first = frame.row(0).unwrap();
                assert_eq!(first[0], Cell { glyph: if focused { theme.glyphs.focus } else { ' ' }, paint: mark });
                if labelled {
                    for (column, glyph) in [(2, 'F'), (3, ':'), (4, ' ')] {
                        assert_eq!(first[column], Cell { glyph, paint: mark }, "label");
                    }
                }
                let value_paint = if focused { expected } else { own };
                let value_paint = if placeholder { theme.placeholder.over(value_paint) } else { value_paint };
                for (row, column, glyph) in cells {
                    let column = if !labelled && *row == 0 { column - 3 } else { *column };
                    assert_eq!(frame.row(*row).unwrap()[column], Cell { glyph: *glyph, paint: value_paint }, "value");
                }
                let (row, column) = caret;
                let column = if !labelled && row == 0 { column - 3 } else { column };
                let cursor = Position { row, column };
                assert_eq!(frame.cursor(), focused.then_some(cursor), "caret position");
                if focused {
                    assert_eq!(frame.row(row).unwrap()[usize::from(column)].paint, value_paint, "caret paint");
                }
            }
        }
    }
}

fn first_line(text: &[u8]) -> &[u8] {
    let end = skein_lib::bytes::find(text, b"\n").expect("a frame ends every row");
    text.get(..end).expect("the first line ends in the frame")
}

fn inline_items() -> Tree {
    let limits = skein_ui::Limits { markdown_depth: 3, ..LIMITS };
    let mut b = Builder::new(&limits);
    b.open(Role::Page);
    skein_ui::markdown::read(b"- **How temper works**: a box.\n  - nested\n\n1. use `code` here", 0, &mut b);
    b.close();
    fixtures::finish(b)
}

#[test]
fn a_meter_draws_its_name_and_runs_as_a_progress_does() {
    let size = Size { columns: 24, rows: 2 };
    let mut outputs = skein_lib::List::with_capacity(2);
    for role in [Role::Progress, Role::Meter] {
        let mut b = Builder::new(&LIMITS);
        b.open(Role::Page);
        b.open(Role::Main);
        b.open(role);
        b.name(b"Week");
        b.fraction(skein_ui::Fraction { done: 2900, total: 10000 });
        b.run(skein_ui::Run::Plain, b"29% used");
        b.close();
        b.close();
        b.close();
        let mut frame = Frame::new(size);
        let mut focus = Focus::default();
        render(&b.finish(), &fixtures::theme(), size, &mut focus, &mut frame);
        assert_eq!(frame.text().as_ref(), b"Week: 29% used\n\n");
        assert_eq!(focus.node, None);
        outputs.push(frame.print()).expect("two frames fit");
    }
    assert_eq!(outputs.get(0), outputs.get(1));
}
