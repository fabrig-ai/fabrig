//! A pinned body's first row, independent of wrapping (skein/docs/design/ui/screen.md, 5.2).

use skein_lib::List;
use skein_ui::{Role, Tree};

use super::{Info, canvas, first_line};
use crate::{Cell, Frame, Paint, Position, width};

pub(super) fn has_candidate(info: &List<Info>) -> bool {
    for node in info {
        if node.pin.is_some() {
            return true;
        }
    }
    false
}

pub(super) fn draw(tree: &Tree, info: &List<Info>, at: u32, row: u16, columns: u16, base: Paint, frame: &mut Frame) {
    let data = info.get(at).expect("pinned node information exists");
    let ground = if data.band.is_some() { data.paint } else { base };
    if data.band.is_some() {
        for column in 0..columns {
            frame.put(Position { row, column }, Cell { glyph: ' ', paint: ground });
        }
    }
    let mut line = Line { row, columns, column: 0, paint: data.paint, ground, wide_at_end: false };
    if let Some(mark) = data.mark {
        line.glyph(mark.glyph, mark.paint.over(data.paint), frame);
        for _space in 0..mark.gap {
            if !line.glyph(' ', data.paint, frame) {
                return;
            }
        }
    }
    text(tree, info, at, &mut line, frame);
}

fn text(tree: &Tree, info: &List<Info>, at: u32, line: &mut Line, frame: &mut Frame) {
    let last = at.saturating_add(tree.get(at).expect("pinned node exists").size);
    let mut end = last;
    let mut skip = at;
    let mut started = false;
    for index in at..last {
        if index >= end {
            break;
        }
        if index < skip {
            continue;
        }
        let node = tree.get(index).expect("pinned node descendant exists");
        if index != at {
            if info.get(index).expect("descendant information exists").look.is_some() {
                skip = index.saturating_add(node.size);
                continue;
            }
            // A paragraph can hold several inline runs. A second block is a new line
            // even when the tree has no newline byte between the two blocks.
            if node.role != Role::Text && node.role != Role::Link {
                if started {
                    break;
                }
                end = index.saturating_add(node.size);
            }
        }
        for run in &node.text {
            started = started || !run.text.is_empty();
            if !line.text(&run.text, frame) {
                return;
            }
        }
        if node.text.is_empty()
            && let Some(name) = &node.name
        {
            started = started || !name.is_empty();
            if !line.text(name, frame) {
                return;
            }
        }
    }
}

struct Line {
    row: u16,
    columns: u16,
    column: u16,
    paint: Paint,
    ground: Paint,
    wide_at_end: bool,
}

impl Line {
    fn text(&mut self, bytes: &[u8], frame: &mut Frame) -> bool {
        let line = first_line(bytes);
        let mut next = 0;
        for at in 0..line.len() {
            if at < next {
                continue;
            }
            let (glyph, length) = canvas::decode(line.get(at..).expect("first line offset exists"));
            next = at.saturating_add(length);
            if !self.glyph(glyph, self.paint, frame) {
                return false;
            }
        }
        line.len() == bytes.len()
    }

    fn glyph(&mut self, glyph: char, paint: Paint, frame: &mut Frame) -> bool {
        let cells = u16::from(width(glyph));
        if cells == 0 {
            return true;
        }
        if cells > self.columns.saturating_sub(self.column) {
            let last = self.columns.saturating_sub(1);
            if self.wide_at_end {
                self.put(last.saturating_sub(1), ' ', self.ground, frame);
            }
            self.put(last, '…', self.paint, frame);
            return false;
        }
        self.put(self.column, glyph, paint, frame);
        self.column = self.column.saturating_add(1);
        if cells == 2 {
            self.put(self.column, '\0', paint, frame);
            self.column = self.column.saturating_add(1);
        }
        self.wide_at_end = cells == 2 && self.column == self.columns;
        true
    }

    fn put(&self, column: u16, glyph: char, paint: Paint, frame: &mut Frame) {
        frame.put(Position { row: self.row, column }, Cell { glyph, paint });
    }
}
