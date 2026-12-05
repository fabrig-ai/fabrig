//! Shared columns and ruled rows (skein/docs/design/ui/screen.md, 5.5).

use skein_lib::List;
use skein_ui::{Role, Tree};

use super::canvas::{Canvas, Viewport};
use super::{Info, content, descriptions, roles, words};
use crate::{Align, Cell, Focus, Frame, Paint, Position, Size, Theme};

const FAINT: Paint = Paint { dim: true, ..Paint::NONE };
const HEAD: Paint = Paint { bold: true, ..Paint::NONE };
const BETWEEN: u32 = 3;

#[derive(Debug)]
pub(super) struct Columns {
    table: u32,
    widths: List<u32>,
    last: Option<u32>,
    shown: u16,
    offset: u16,
}

impl Columns {
    pub fn new(tree: &Tree, table: u32, info: &List<Info>, theme: &Theme, room: u16, frame: &mut Frame) -> Self {
        let size = tree.get(table).expect("table exists").size;
        let mut widths = List::with_capacity(size);
        let mut last = None;
        let begin = table.saturating_add(1);
        let mut next = begin;
        for row in begin..table.saturating_add(size) {
            if row < next {
                continue;
            }
            let node = tree.get(row).expect("table child exists");
            next = row.saturating_add(node.size);
            if node.role != Role::Row {
                continue;
            }
            let cells = cells(tree, row);
            for _column in widths.len()..cells.len() {
                widths.push(0).expect("columns fit table nodes");
            }
            if roles::empty_header_row(tree, row) {
                continue;
            }
            last = Some(row);
            for (column, at) in (0..cells.len()).zip(&cells) {
                let mut measure = Canvas::linear();
                let annotation = if column.saturating_add(1) == cells.len() { Some(row) } else { None };
                cell(tree, *at, annotation, info, theme, &mut measure, frame);
                let widest = widths.get_mut(column).expect("a column exists for each cell");
                *widest = (*widest).max(measure.longest_line());
            }
        }
        narrow(&mut widths, room);
        let shown = u16::try_from(extent(&widths, u32::MAX).min(u64::from(room))).expect("shown columns fit the room");
        let align = info.get(table).expect("table information exists").align;
        let offset = if align == Align::End { room.saturating_sub(shown) } else { 0 };
        Self { table, widths, last, shown, offset }
    }

    #[expect(clippy::too_many_arguments, reason = "the row and its descriptions share the walk's inputs")]
    pub fn row(
        &self,
        tree: &Tree,
        row: u32,
        info: &List<Info>,
        theme: &Theme,
        focus: &Focus,
        out: &mut Canvas,
        frame: &mut Frame,
    ) {
        let indent = out.indent();
        let end = row.saturating_add(tree.get(row).expect("row exists").size);
        let data = info.get(row).expect("row information exists");
        out.tag_focus(false);
        let empty_header = roles::empty_header_row(tree, row);
        if !empty_header {
            out.note_pin(data.pin);
            out.looks(Align::Start, data.band);
            self.grid(tree, row, info, theme, out, frame);
        }
        out.looks(data.align, data.band);
        let described = if empty_header { indent } else { indent.saturating_add(2) };
        descriptions(tree, row, end, described, info, theme, focus, out, frame);
        if !empty_header && self.last != Some(row) {
            self.rule(info, out, frame);
        }
    }

    fn grid(&self, tree: &Tree, row: u32, info: &List<Info>, theme: &Theme, out: &mut Canvas, frame: &mut Frame) {
        let cells = cells(tree, row);
        let mut rows = 1;
        for (column, at) in (0..cells.len()).zip(&cells) {
            let mut measure = Canvas::new(self.width(column), Paint::NONE, Viewport::measure(), 0);
            let annotation = if column.saturating_add(1) == cells.len() { Some(row) } else { None };
            out.measure_inside(&mut measure);
            cell(tree, *at, annotation, info, theme, &mut measure, frame);
            out.keep_measurements(&mut measure);
            rows = rows.max(measure.rows());
        }
        let view = out.table_view(rows);
        let size = Size { columns: self.shown, rows: view.height };
        let mut grid = Frame::new(size);
        let background = out.table_background();
        if view.draw {
            grid.clear(size, Cell { glyph: ' ', paint: background });
            let rule = FAINT.over(info.get(row).expect("row paint exists").paint);
            let mut left = 0;
            for column in 0..self.widths.len() {
                if left >= self.shown {
                    break;
                }
                if column != 0 {
                    for glyph in [' ', '│', ' '] {
                        if left == self.shown {
                            break;
                        }
                        for line in 0..size.rows {
                            grid.put(Position { row: line, column: left }, Cell { glyph, paint: rule });
                        }
                        left = left.saturating_add(1);
                    }
                }
                let width = self.width(column);
                if left < self.shown
                    && let Some(at) = cells.get(column)
                {
                    let mut draw = Canvas::new(width, background, Viewport { left, ..view }, 0);
                    let annotation = if column.saturating_add(1) == cells.len() { Some(row) } else { None };
                    cell(tree, *at, annotation, info, theme, &mut draw, &mut grid);
                }
                left = left.saturating_add(width);
            }
        }
        out.table_lines(rows, view.first, self.offset, &grid, frame);
    }

    fn width(&self, column: u32) -> u16 {
        // Fitted widths are at most the room, or at most two when the rules don't fit.
        u16::try_from(*self.widths.get(column).expect("measured column exists")).expect("fitted width fits u16")
    }

    fn rule(&self, info: &List<Info>, out: &mut Canvas, frame: &mut Frame) {
        let table = info.get(self.table).expect("table information exists");
        let paint = FAINT.over(table.paint);
        let indent = out.indent();
        out.start(indent.saturating_add(self.offset));
        out.looks(Align::Start, table.band);
        let mut left = self.shown;
        for column in 0..self.widths.len() {
            if left == 0 {
                break;
            }
            if column != 0 {
                for glyph in ["─", "┼", "─"] {
                    if left == 0 {
                        break;
                    }
                    out.safe(glyph.as_bytes(), paint, false, frame);
                    left = left.saturating_sub(1);
                }
            }
            let across = left.min(self.width(column));
            for _cell in 0..across {
                out.safe("─".as_bytes(), paint, false, frame);
            }
            left = left.saturating_sub(across);
        }
        out.blank_line(frame);
        out.start(indent);
    }
}

fn cells(tree: &Tree, row: u32) -> List<u32> {
    let size = tree.get(row).expect("row exists").size;
    let mut cells = List::with_capacity(size);
    let begin = row.saturating_add(1);
    let mut next = begin;
    for child in begin..row.saturating_add(size) {
        if child < next {
            continue;
        }
        let node = tree.get(child).expect("row child exists");
        if node.role.is_cell() {
            cells.push(child).expect("cells fit row nodes");
        }
        next = child.saturating_add(node.size);
    }
    cells
}

fn cell(
    tree: &Tree,
    at: u32,
    annotation: Option<u32>,
    info: &List<Info>,
    theme: &Theme,
    out: &mut Canvas,
    frame: &mut Frame,
) {
    let node = tree.get(at).expect("cell exists");
    let data = info.get(at).expect("cell information exists");
    let paint = data.paint;
    out.note_pin(data.pin);
    if node.role == Role::ColumnHeader {
        out.overlay(Some(HEAD));
    }
    content(tree, at, info, theme, false, out, frame);
    words::sort(node, paint, out, frame);
    out.overlay(None);
    if let Some(row) = annotation {
        let n = tree.get(row).expect("annotated row exists");
        let paint = info.get(row).expect("row paint exists").paint;
        words::states(n, paint, out, frame);
        words::position(tree, row, info, paint, out, frame);
    }
    out.finish(frame);
}

fn extent(widths: &List<u32>, cap: u32) -> u64 {
    let mut total = u64::from(widths.len().saturating_sub(1)).saturating_mul(u64::from(BETWEEN));
    for width in widths {
        total = total.saturating_add(u64::from((*width).min(cap)));
    }
    total
}

fn narrow(widths: &mut List<u32>, room: u16) {
    let mut high = u32::from(room).max(2);
    let room = u64::from(room);
    if extent(widths, u32::MAX) <= room {
        return;
    }
    // Giving one from the first widest column levels all the widest columns, then
    // takes one more from a prefix of those tied. Find the last whole level first.
    let mut low = 2;
    for _step in 0..u16::BITS {
        if low >= high {
            break;
        }
        let mid = low.saturating_add(high.saturating_sub(low).checked_div(2).expect("two is nonzero"));
        if extent(widths, mid) > room {
            high = mid;
        } else {
            low = mid.saturating_add(1);
        }
    }
    let mut excess = extent(widths, low).saturating_sub(room);
    for width in widths.iter_mut() {
        *width = (*width).min(low);
        if excess != 0 && low > 2 && *width == low {
            *width = width.saturating_sub(1);
            excess = excess.saturating_sub(1);
        }
    }
}
