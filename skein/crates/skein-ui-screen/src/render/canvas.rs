//! A streaming row buffer: storage follows columns and nodes, never text bytes
//! (skein/docs/design/ui/screen.md, 5.1 to 5.4).

use skein_lib::{List, usize_of};
use skein_ui::highlight::{Class, Language, Lexer};
use skein_ui::{EntryKind, Key, Node, Role, Tree};

use super::{Info, look_paint, words};
use crate::frame::refill;
use crate::{Align, Anchor, Cell, Focus, Frame, Mark, Paint, Position, RegionLook, Theme, width};

#[derive(Clone, Copy, Debug)]
pub(super) struct Viewport {
    pub first: u32,
    pub origin: u16,
    pub left: u16,
    pub height: u16,
    pub draw: bool,
}
impl Viewport {
    pub fn measure() -> Self {
        Self { first: 0, origin: 0, left: 0, height: 0, draw: false }
    }
}

#[derive(Clone, Copy, Debug)]
struct Ink {
    cell: Cell,
    focused: bool,
    caret: bool,
}
impl Ink {
    fn blank(paint: Paint) -> Self {
        Self { cell: Cell { glyph: ' ', paint }, focused: false, caret: false }
    }
}

#[derive(Clone, Copy, Debug)]
struct Edge {
    look: RegionLook,
    paint: Paint,
    left: u16,
    right: u16,
}

#[derive(Clone, Copy, Debug)]
struct PendingItem {
    at: u32,
    indent: u16,
    annotated: bool,
    description: bool,
}

#[derive(Clone, Copy, Debug)]
struct RowMark {
    mark: Mark,
    paint: Paint,
}

/// One lexer and its class paints for a fenced code block (skein/docs/design/ui/highlight.md, 2 and 3).
#[derive(Debug)]
struct Syntax {
    lexer: Lexer,
    keyword: Paint,
    string: Paint,
    comment: Paint,
    added: Paint,
    removed: Paint,
    focus: Paint,
}

impl Syntax {
    fn of_block(node: &Node, theme: &Theme, focused: bool) -> Option<Self> {
        if node.role != Role::Code {
            return None;
        }
        let keyword = look_paint(theme.style(theme.keyword), Paint::NONE);
        let string = look_paint(theme.style(theme.string), Paint::NONE);
        let comment = look_paint(theme.style(theme.comment), Paint::NONE);
        let added = look_paint(theme.style(theme.added), Paint::NONE);
        let removed = look_paint(theme.style(theme.removed), Paint::NONE);
        if [keyword, string, comment, added, removed] == [Paint::NONE; 5] {
            return None;
        }
        for token in &node.styles {
            if let Some(language) = Language::of_style(*token) {
                let focus = if focused { theme.focus } else { Paint::NONE };
                return Some(Self { lexer: Lexer::new(language), keyword, string, comment, added, removed, focus });
            }
        }
        None
    }

    fn paint(&self, class: Option<Class>, under: Paint) -> Paint {
        let paint = match class {
            Some(Class::Keyword) => self.keyword,
            Some(Class::String) => self.string,
            Some(Class::Comment) => self.comment,
            Some(Class::Added) => self.added,
            Some(Class::Removed) => self.removed,
            None => return under,
        };
        // The run already has the focus paint; a class cannot replace it.
        self.focus.over(paint.over(under))
    }
}

/// A gap waits for a child's first row, keeping the enclosing region's blank cells.
#[derive(Debug)]
struct Gap {
    end: u32,
    cells: List<Ink>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ItemStart {
    key: Key,
    row: u32,
}

#[derive(Debug)]
struct ItemRows {
    start: ItemStart,
    end: u32,
}

#[derive(Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "row occupancy, first-line capture, field clipping and focus tagging are independent"
)]
pub(super) struct Canvas {
    columns: u16,
    base: Paint,
    viewport: Viewport,
    // A row of blank cells in the base paint, copied over `cells` to reset them.
    blank: List<Ink>,
    cells: List<Ink>,
    first: List<Ink>,
    first_len: u16,
    row: u32,
    column: u16,
    content_start: u16,
    indent: u16,
    continuation: u16,
    left: u16,
    right: u16,
    dirty: bool,
    focused: Option<(u32, u32)>,
    edges: List<Edge>,
    items: List<PendingItem>,
    single: bool,
    clipped: bool,
    tagged: bool,
    code: bool,
    quote: bool,
    row_mark: Option<RowMark>,
    syntax: Option<Syntax>,
    cut: bool,
    align: Align,
    band: Option<Paint>,
    gap: Option<Gap>,
    linear: Option<LineWidth>,
    overlay: Option<Paint>,
    pins: Option<List<Option<u32>>>,
    pin_origin: u32,
    keyed: Option<List<ItemRows>>,
}

#[derive(Clone, Copy, Debug)]
struct LineWidth {
    longest: u32,
    current: u32,
}

impl Canvas {
    pub fn new(columns: u16, base: Paint, viewport: Viewport, nodes: u32) -> Self {
        let mut blank = List::with_capacity(u32::from(columns));
        refill(&mut blank, u32::from(columns), Ink::blank(base));
        let cells = blank.clone();
        let first = blank.clone();
        Self {
            columns,
            base,
            viewport,
            blank,
            cells,
            first,
            first_len: 0,
            row: 0,
            column: 0,
            content_start: columns,
            indent: 0,
            continuation: 0,
            left: 0,
            right: columns,
            dirty: false,
            focused: None,
            edges: List::with_capacity(nodes),
            items: List::with_capacity(nodes),
            single: false,
            clipped: false,
            tagged: false,
            code: false,
            quote: false,
            row_mark: None,
            syntax: None,
            cut: false,
            align: Align::Start,
            band: None,
            gap: None,
            linear: None,
            overlay: None,
            pins: None,
            pin_origin: 0,
            keyed: None,
        }
    }

    /// Measures the same glyph stream as a drawn line, without room, wrapping or ink.
    pub fn linear() -> Self {
        let mut out = Self::new(0, Paint::NONE, Viewport::measure(), 0);
        out.linear = Some(LineWidth { longest: 0, current: 0 });
        out
    }

    pub fn longest_line(&self) -> u32 {
        let measured = self.linear.expect("linear canvas measures widths");
        measured.longest.max(measured.current)
    }

    pub fn overlay(&mut self, paint: Option<Paint>) {
        self.overlay = paint;
    }

    pub fn measure_items(&mut self) {
        self.keyed = Some(List::uncapped());
    }

    pub fn start_item(&self, key: Option<Key>) -> Option<ItemStart> {
        self.keyed.as_ref()?;
        Some(ItemStart { key: key?, row: self.content_row() })
    }

    pub fn end_item(&mut self, start: Option<ItemStart>) {
        if let Some(start) = start
            && let Some(items) = &mut self.keyed
            && start.row < self.row
        {
            items.push(ItemRows { start, end: self.row }).expect("keyed spans fit memory");
        }
    }

    pub fn anchored_row(&self, focus: &Focus) -> Option<u32> {
        let anchor = focus.anchor?;
        if focus.scroll != anchor.scroll {
            return None;
        }
        for item in self.keyed.as_ref()? {
            if item.start.key == anchor.key {
                return Some(item.start.row.saturating_add(anchor.offset).min(item.end.saturating_sub(1)));
            }
        }
        None
    }

    pub fn anchor_at(&self, row: u32) -> Option<Anchor> {
        // Items are recorded on exit, so the innermost matching item wins.
        for item in self.keyed.as_ref()? {
            if item.start.row <= row && row < item.end {
                return Some(Anchor { key: item.start.key, offset: row.saturating_sub(item.start.row), scroll: row });
            }
        }
        None
    }

    pub fn measure_pins(&mut self, nodes: u32) {
        let mut starts = List::with_capacity(nodes);
        for _at in 0..nodes {
            starts.push(None).expect("one start per node");
        }
        self.pins = Some(starts);
    }

    fn content_row(&self) -> u32 {
        self.pin_origin.saturating_add(self.row).saturating_add(u32::from(self.gap.is_some()))
    }

    pub fn note_pin(&mut self, at: Option<u32>) {
        let row = self.content_row();
        if let Some(at) = at
            && let Some(starts) = &mut self.pins
        {
            let start = starts.get_mut(at).expect("pin node fits the body tree");
            if start.is_none() {
                *start = Some(row);
            }
        }
    }

    pub fn forget_empty_pin(&mut self, at: Option<u32>) {
        let end = self.pin_origin.saturating_add(self.rows());
        if !self.dirty
            && let Some(at) = at
            && let Some(starts) = &mut self.pins
        {
            let start = starts.get_mut(at).expect("pin node fits the body tree");
            if let Some(row) = *start
                && row >= end
            {
                *start = None;
            }
        }
    }

    pub fn pin_above(&self, first: u32) -> Option<u32> {
        let starts = self.pins.as_ref()?;
        for (at, row) in (0..starts.len()).zip(starts).rev() {
            if let Some(row) = *row
                && row <= first
            {
                return if row < first { Some(at) } else { None };
            }
        }
        None
    }

    // Table columns measure their lines separately, relative to their row in the body.
    pub fn measure_inside(&mut self, inner: &mut Self) {
        inner.pin_origin = self.content_row();
        inner.pins = self.pins.take();
    }

    pub fn keep_measurements(&mut self, inner: &mut Self) {
        self.pins = inner.pins.take();
    }

    pub fn gap(&mut self, end: u32, paint: Paint) {
        if self.gap.is_some() {
            return;
        }
        let (left, right) = match self.edges.last() {
            Some(edge) => {
                let side = match edge.look.border {
                    Some(border) => u16::from(border.sides),
                    None => 0,
                };
                (edge.left.saturating_add(side), edge.right.saturating_sub(side))
            }
            None => (0, self.columns),
        };
        let mut cells = self.cells.clone();
        for column in left..right {
            *cells.get_mut(u32::from(column)).expect("gap column exists") = Ink::blank(paint);
        }
        self.gap = Some(Gap { end, cells });
    }

    pub fn cancel_gap(&mut self, end: u32) {
        if let Some(gap) = &self.gap
            && gap.end == end
        {
            self.gap = None;
        }
    }

    pub fn first_line(columns: u16, base: Paint, nodes: u32) -> Self {
        let mut out = Self::new(columns, base, Viewport::measure(), nodes);
        out.single = true;
        out
    }
    pub fn columns(&self) -> u16 {
        self.columns
    }
    pub fn room(&self) -> u16 {
        self.right.saturating_sub(self.left)
    }
    pub fn rows(&self) -> u32 {
        self.row
    }
    pub fn focus_rows(&self) -> Option<(u32, u32)> {
        self.focused
    }
    pub fn indent(&self) -> u16 {
        self.indent
    }
    pub fn first_length(&self) -> u16 {
        self.first_len
    }
    pub fn start(&mut self, indent: u16) {
        self.indent = indent;
        self.continuation = indent;
        if !self.dirty {
            self.column = self.left.saturating_add(indent).min(self.right);
        }
    }
    pub fn tag_focus(&mut self, focused: bool) {
        self.tagged = focused;
    }
    pub fn clip_line(&mut self, clipped: bool) {
        self.clipped = clipped;
    }
    pub fn block(&mut self, node: &Node, theme: &Theme, mark: Option<Mark>, paint: Paint) {
        self.code = node.role == Role::Code;
        self.quote = node.role == Role::Quote && mark.is_none();
        self.syntax = Syntax::of_block(node, theme, self.tagged);
        if let Some(mark) = mark {
            self.row_mark = Some(RowMark { mark, paint });
            self.continuation(self.indent.saturating_add(1).saturating_add(u16::from(mark.gap)));
            self.column = self.column.max(self.line_start());
        }
    }

    pub fn end_block(&mut self) {
        self.code = false;
        self.quote = false;
        self.row_mark = None;
        self.syntax = None;
    }

    fn line_start(&self) -> u16 {
        let end = if self.row_mark.is_some() { self.right } else { self.right.saturating_sub(1) };
        self.left.saturating_add(self.continuation).min(end)
    }
    pub fn looks(&mut self, align: Align, band: Option<Paint>) {
        self.align = align;
        self.band = band;
    }
    pub fn line(&mut self) {
        self.dirty = self.dirty || self.room() > 0;
    }
    pub fn within_item(&self) -> bool {
        !self.items.is_empty()
    }
    pub fn description_indent(&self) -> u16 {
        match self.items.last() {
            Some(item) => item.indent,
            None => self.indent.saturating_add(2),
        }
    }
    pub fn continuation(&mut self, indent: u16) {
        self.continuation = indent;
    }

    pub fn mark_gap(&mut self, gap: u8, paint: Paint, focused: bool, frame: &mut Frame) {
        let gap = u16::from(gap);
        let spaces = if self.linear.is_some() {
            gap
        } else {
            // Keep the usual space after the mark; extra spaces must not wrap on their own.
            gap.min(self.right.saturating_sub(self.column).max(1))
        };
        for _space in 0..spaces {
            self.safe(b" ", paint, focused, frame);
        }
    }
    pub fn item_annotation(&mut self, at: u32) {
        self.items
            .push(PendingItem { at, indent: self.continuation, annotated: false, description: true })
            .expect("pending items fit nodes");
    }

    pub fn row_annotation(&mut self, at: u32) {
        self.items
            .push(PendingItem { at, indent: self.continuation, annotated: false, description: false })
            .expect("pending rows fit nodes");
    }

    pub fn control(&mut self, focused: bool, mark: char, paint: Paint, frame: &mut Frame) {
        if self.single {
            return;
        }
        self.glyph(if focused { mark } else { ' ' }, paint, focused, frame);
        self.glyph(' ', paint, focused, frame);
        self.continuation = self.indent.saturating_add(2);
    }

    pub fn safe(&mut self, bytes: &[u8], paint: Paint, focused: bool, frame: &mut Frame) {
        let paint = match self.overlay {
            Some(overlay) => overlay.over(paint),
            None => paint,
        };
        let mut next = 0;
        for at in 0..bytes.len() {
            if at < next {
                continue;
            }
            let (glyph, length) = decode(bytes.get(at..).expect("input offset exists"));
            next = at.saturating_add(length);
            self.glyph(glyph, paint, focused, frame);
        }
    }

    pub fn content(
        &mut self,
        bytes: &[u8],
        paint: Paint,
        focused: bool,
        tree: &Tree,
        info: &List<Info>,
        frame: &mut Frame,
    ) {
        let mut begin = 0;
        for (at, byte) in bytes.iter().enumerate() {
            if *byte != b'\n' {
                continue;
            }
            self.content_line(bytes.get(begin..at).expect("content segment exists"), paint, focused, frame);
            self.annotate_items(tree, info, frame);
            self.safe(b"\n", paint, focused, frame);
            if self.quote {
                self.safe(b"> ", paint, focused, frame);
            }
            begin = at.saturating_add(1);
        }
        let suffix = bytes.get(begin..).expect("content suffix exists");
        if self.code && self.row_mark.is_some() && !suffix.is_empty() {
            self.line();
        }
        self.content_line(suffix, paint, focused, frame);
    }

    fn content_line(&mut self, line: &[u8], paint: Paint, focused: bool, frame: &mut Frame) {
        if self.syntax.is_none() {
            self.safe(line, paint, focused, frame);
            return;
        }
        // A fence's body is one run. Class its whole lines, even beyond the cut,
        // so an offscreen comment delimiter still affects the next line.
        let mut at = 0;
        for _span in 0..line.len() {
            if at == line.len() {
                break;
            }
            let syntax = self.syntax.as_mut().expect("highlighted block has a lexer");
            let span = syntax.lexer.span(line, at);
            let paint = syntax.paint(span.class, paint);
            if !self.cut {
                self.safe(line.get(at..span.end).expect("span is in the line"), paint, focused, frame);
            }
            at = span.end;
        }
    }

    fn glyph(&mut self, glyph: char, paint: Paint, focused: bool, frame: &mut Frame) {
        if let Some(line) = &mut self.linear {
            if glyph == '\n' {
                line.longest = line.longest.max(line.current);
                line.current = 0;
            } else {
                line.current = line.current.saturating_add(u32::from(width(glyph)));
            }
            return;
        }
        let focused = focused || self.tagged;
        if self.single && self.row != 0 {
            return;
        }
        if glyph == '\n' && self.clipped {
            return;
        }
        if glyph == '\n' {
            self.blank_line(frame);
            // In marked code a newline ends its row; it does not draw another bar on its own.
            self.dirty = !self.code || self.row_mark.is_none();
            return;
        }
        if self.code && self.cut {
            return;
        }
        let pending_caret = match self.cells.get(u32::from(self.column)) {
            Some(ink) => ink.caret,
            None => false,
        };
        let count = u16::from(width(glyph));
        if count == 0 || self.room() == 0 {
            return;
        }
        let start = self.line_start();
        if count > self.right.saturating_sub(start) {
            self.cut = self.code;
            return;
        }
        if self.column.saturating_add(count) > self.right {
            if self.single || self.clipped || self.code {
                self.cut = self.code;
                return;
            }
            if let Some(ink) = self.cells.get_mut(u32::from(self.column)) {
                ink.caret = false;
            }
            if glyph == ' ' {
                self.commit(frame);
                if pending_caret {
                    self.caret(paint, frame);
                }
                return;
            }
            self.wrap(frame);
        }
        if self.column.saturating_add(count) > self.right {
            return;
        }
        let caret = pending_caret
            || match self.cells.get(u32::from(self.column)) {
                Some(ink) => ink.caret,
                None => false,
            };
        self.content_start = self.content_start.min(self.column);
        self.set(self.column, Ink { cell: Cell { glyph, paint }, focused, caret });
        self.column = self.column.saturating_add(1);
        if count == 2 {
            self.set(self.column, Ink { cell: Cell { glyph: '\0', paint }, focused, caret: false });
            self.column = self.column.saturating_add(1);
        }
        self.dirty = true;
    }

    fn wrap(&mut self, frame: &mut Frame) {
        let begin = self.line_start();
        let mut space = None;
        for column in begin..self.column {
            if self.cells.get(u32::from(column)).expect("column exists").cell.glyph == ' ' {
                space = Some(column);
            }
        }
        if let Some(space) = space {
            let old_end = self.column;
            // A bounded row holds the suffix while the preceding row is committed.
            let mut tail = List::with_capacity(u32::from(self.columns));
            for column in space.saturating_add(1)..old_end {
                tail.push(*self.cells.get(u32::from(column)).expect("suffix exists")).expect("suffix fits row");
            }
            for column in space..old_end {
                self.set(column, Ink::blank(self.background()));
            }
            self.column = space;
            self.commit(frame);
            self.column = begin;
            for ink in &tail {
                self.set(self.column, *ink);
                self.column = self.column.saturating_add(1);
            }
            self.dirty = !tail.is_empty();
            if self.dirty {
                self.content_start = begin;
            }
        } else {
            self.commit(frame);
            self.column = begin;
        }
    }

    fn set(&mut self, column: u16, ink: Ink) {
        if let Some(cell) = self.cells.get_mut(u32::from(column)) {
            *cell = ink;
        }
    }
    fn background(&self) -> Paint {
        match self.edges.last() {
            Some(edge) => edge.paint,
            None => self.base,
        }
    }
    fn reset(&mut self) {
        self.cells.clone_from(&self.blank);
        for edge in &self.edges {
            for column in edge.left..edge.right {
                if let Some(cell) = self.cells.get_mut(u32::from(column)) {
                    *cell = Ink::blank(edge.paint);
                }
            }
            if let Some(border) = edge.look.border
                && border.sides
            {
                for column in [edge.left, edge.right.saturating_sub(1)] {
                    if column < edge.right
                        && let Some(cell) = self.cells.get_mut(u32::from(column))
                    {
                        *cell = Ink {
                            cell: Cell { glyph: border.down, paint: border.paint.over(edge.paint) },
                            focused: false,
                            caret: false,
                        };
                    }
                }
            }
        }
        self.column = self.left.saturating_add(self.continuation).min(self.right);
        self.dirty = false;
        self.content_start = self.columns;
        self.cut = false;
    }
    fn commit(&mut self, frame: &mut Frame) {
        self.lay_line();
        if let Some(gap) = self.gap.take() {
            let cells = core::mem::replace(&mut self.cells, gap.cells);
            self.emit(frame);
            self.cells = cells;
        }
        self.emit(frame);
        self.reset();
    }

    fn emit(&mut self, frame: &mut Frame) {
        let visible = self.row >= self.viewport.first
            && self.row.saturating_sub(self.viewport.first) < u32::from(self.viewport.height);
        let screen_row = self
            .viewport
            .origin
            .saturating_add(u16::try_from(self.row.saturating_sub(self.viewport.first)).unwrap_or(u16::MAX));
        if self.row == 0 {
            self.first_len = self.column.saturating_sub(self.left);
            for (saved, cell) in self.first.iter_mut().zip(self.cells.iter()) {
                *saved = *cell;
            }
        }
        // A row holding any focused cell takes the focus once, however many of its cells are focused.
        for ink in &self.cells {
            if ink.focused {
                self.focused = Some(match self.focused {
                    Some((first, end)) => (first, end.max(self.row.saturating_add(1))),
                    None => (self.row, self.row.saturating_add(1)),
                });
                break;
            }
        }
        if visible && self.viewport.draw {
            for (column, ink) in (0..self.columns).zip(self.cells.iter()) {
                self.put(frame, Position { row: screen_row, column }, ink.cell);
                if ink.caret {
                    frame.set_cursor(Some(Position {
                        row: screen_row,
                        column: self.viewport.left.saturating_add(column),
                    }));
                }
            }
        }
        self.row = self.row.saturating_add(1);
    }
    fn put(&self, frame: &mut Frame, at: Position, cell: Cell) {
        frame.put(Position { row: at.row, column: self.viewport.left.saturating_add(at.column) }, cell);
    }

    fn lay_line(&mut self) {
        self.lay_mark();
        if let Some(paint) = self.band {
            // An item's prefix can precede its child's indentation.
            for column in self.left..self.right {
                if (column < self.content_start || column >= self.column)
                    && let Some(ink) = self.cells.get_mut(u32::from(column))
                {
                    ink.cell.paint = paint;
                }
            }
        }
        if self.align == Align::End && !self.single {
            let start = self.left.saturating_add(self.indent).min(self.right);
            let offset = self.right.saturating_sub(self.column);
            if offset > 0 && self.column > start {
                for column in (start..self.column).rev() {
                    let ink = *self.cells.get(u32::from(column)).expect("line cell exists");
                    self.set(column.saturating_add(offset), ink);
                }
                let paint = self.band.unwrap_or(self.background());
                for column in start..start.saturating_add(offset) {
                    self.set(column, Ink::blank(paint));
                }
                self.column = self.right;
            }
        }
    }
    // A row's mark is laid after wrapping, outside the range searched for a space.
    fn lay_mark(&mut self) {
        let Some(row) = self.row_mark else { return };
        let at = self.left.saturating_add(self.indent);
        if at >= self.right {
            return;
        }
        self.set(
            at,
            Ink {
                cell: Cell { glyph: row.mark.glyph, paint: row.mark.paint.over(row.paint) },
                focused: self.tagged,
                caret: false,
            },
        );
        let after = at.saturating_add(1);
        let start = self.line_start();
        if self.column > start {
            for column in after..start {
                self.set(column, Ink::blank(row.paint));
            }
        } else {
            // A blank line is just the glyph, without the gap.
            self.column = after;
        }
        self.content_start = self.content_start.min(at);
    }

    pub fn finish(&mut self, frame: &mut Frame) {
        if self.dirty {
            self.commit(frame);
        }
    }
    pub fn blank_line(&mut self, frame: &mut Frame) {
        self.commit(frame);
    }

    fn annotate_items(&mut self, tree: &Tree, info: &List<Info>, frame: &mut Frame) {
        if self.items.is_empty() {
            return;
        }
        let mut items = core::mem::replace(&mut self.items, List::with_capacity(tree.len()));
        for item in items.iter_mut() {
            if !item.annotated {
                let n = tree.get(item.at).expect("item exists");
                let paint = info.get(item.at).expect("item information exists").paint;
                words::states(n, paint, self, frame);
                words::position(tree, item.at, info, paint, self, frame);
                item.annotated = true;
            }
        }
        self.items = items;
    }

    pub fn finish_annotated(&mut self, tree: &Tree, info: &List<Info>, frame: &mut Frame) {
        self.annotate_items(tree, info, frame);
        let mut items = core::mem::replace(&mut self.items, List::with_capacity(tree.len()));
        self.finish(frame);
        if self.row_mark.is_some() {
            self.end_block();
        }
        let indent = self.indent;
        for item in &items {
            let n = tree.get(item.at).expect("item exists");
            if item.description
                && let Some(description) = &n.description
            {
                self.start(item.indent);
                self.safe(
                    description,
                    info.get(item.at).expect("item information exists").description_paint(),
                    false,
                    frame,
                );
                self.finish(frame);
            }
        }
        self.start(indent);
        items.clear();
        self.items = items;
    }

    pub fn enter_region(&mut self, look: RegionLook, paint: Paint, frame: &mut Frame) {
        self.finish(frame);
        self.looks(Align::Start, None);
        let edge = Edge { look, paint, left: self.left, right: self.right };
        self.edges.push(edge).expect("open regions fit nodes");
        self.reset();
        if look.border.is_some() {
            self.border(look, true, frame);
        }
        let side = match look.border {
            Some(border) => border.sides,
            None => false,
        };
        let inset = look.pad.saturating_add(u16::from(side));
        self.left = self.left.saturating_add(inset).min(self.right);
        self.right = self.right.saturating_sub(inset).max(self.left);
        self.column = self.left;
        // If border and padding exhaust the width, only the clipped border is drawn.
    }
    pub fn leave_region(&mut self, look: RegionLook, frame: &mut Frame) {
        self.finish(frame);
        self.looks(Align::Start, None);
        if look.border.is_some() {
            self.border(look, false, frame);
        }
        let edge = *self.edges.last().expect("region is open");
        self.edges.truncate(self.edges.len().saturating_sub(1));
        self.left = edge.left;
        self.right = edge.right;
        self.reset();
    }
    fn border(&mut self, look: RegionLook, top: bool, frame: &mut Frame) {
        let Some(border) = look.border else { return };
        let edge = *self.edges.last().expect("region is open");
        let paint = border.paint.over(edge.paint);
        for column in edge.left..edge.right {
            self.set(column, Ink { cell: Cell { glyph: border.across, paint }, focused: false, caret: false });
        }
        let [tl, tr, bl, br] = border.corners;
        if border.sides && edge.left < edge.right {
            self.set(
                edge.left,
                Ink { cell: Cell { glyph: if top { tl } else { bl }, paint }, focused: false, caret: false },
            );
            if edge.right.saturating_sub(edge.left) > 1 {
                self.set(
                    edge.right.saturating_sub(1),
                    Ink { cell: Cell { glyph: if top { tr } else { br }, paint }, focused: false, caret: false },
                );
            }
        }
        self.column = edge.right;
        self.blank_line(frame);
    }
    pub fn title(&mut self, title: &Canvas, end: &Canvas, look: RegionLook, frame: &mut Frame) {
        // The top border is the row just committed on entry.
        let title_row = self.row.saturating_sub(1);
        let Some(border) = look.border else { return };
        let edge = *self.edges.last().expect("region is open");
        let side = u16::from(border.sides);
        let limit = edge.right.saturating_sub(side);
        let mut column = edge.left.saturating_add(side).saturating_add(1);
        let paint = border.paint.over(edge.paint);
        if title_row < self.viewport.first
            || title_row.saturating_sub(self.viewport.first) >= u32::from(self.viewport.height)
            || !self.viewport.draw
        {
            return;
        }
        let row = self.viewport.origin.saturating_add(
            u16::try_from(title_row.saturating_sub(self.viewport.first)).expect("visible row fits u16"),
        );
        if title.first_len > 0 {
            if column < limit {
                self.put(frame, Position { row, column }, Cell { glyph: ' ', paint });
                column = column.saturating_add(1);
            }
            for ink in title.first.iter().take(usize::from(title.first_len)) {
                if column >= limit {
                    break;
                }
                if width(ink.cell.glyph) == 2 && column.saturating_add(1) >= limit {
                    break;
                }
                self.put(frame, Position { row, column }, ink.cell);
                column = column.saturating_add(1);
            }
            if column < limit {
                self.put(frame, Position { row, column }, Cell { glyph: ' ', paint });
            }
        }
        // Each part keeps its two spaces; two border cells follow the end's space.
        let needed = u32::from(title.first_len).saturating_add(u32::from(end.first_len)).saturating_add(6);
        if end.first_len > 0 && needed <= u32::from(limit.saturating_sub(edge.left.saturating_add(side))) {
            let mut column = edge.right.saturating_sub(3).saturating_sub(end.first_len);
            self.put(frame, Position { row, column: column.saturating_sub(1) }, Cell { glyph: ' ', paint });
            for ink in end.first.iter().take(usize::from(end.first_len)) {
                self.put(frame, Position { row, column }, ink.cell);
                column = column.saturating_add(1);
            }
            self.put(frame, Position { row, column }, Cell { glyph: ' ', paint });
        }
    }
    pub fn spread_line(&mut self, line: &Canvas, offset: u16, length: u16) {
        let end = length.min(line.first_len);
        for (column, ink) in (0..end).zip(line.first.iter()) {
            let at = self.left.saturating_add(offset).saturating_add(column);
            if at >= self.right {
                break;
            }
            if width(ink.cell.glyph) == 2 && column.saturating_add(1) >= end {
                break;
            }
            self.set(at, *ink);
        }
        self.column = self.right;
        self.dirty = true;
    }

    /// The visible portion of the next table row, plus the first line when capturing Spread.
    pub fn table_view(&self, rows: u32) -> Viewport {
        let start = self.row.saturating_add(u32::from(self.gap.is_some()));
        let (first, height) = if self.single && start == 0 {
            (0, 1)
        } else if self.viewport.draw {
            let first = self.viewport.first.saturating_sub(start);
            let last = self.viewport.first.saturating_add(u32::from(self.viewport.height)).saturating_sub(start);
            (first, u16::try_from(last.min(rows).saturating_sub(first)).expect("the slice fits the viewport height"))
        } else {
            (0, 0)
        };
        Viewport { first, height, origin: 0, left: 0, draw: height != 0 }
    }

    pub fn table_background(&self) -> Paint {
        self.band.unwrap_or(self.background())
    }

    /// Commits the visible lines of a grid row. Unseen lines still count toward scrolling.
    pub fn table_lines(&mut self, rows: u32, first: u32, offset: u16, grid: &Frame, frame: &mut Frame) {
        if first > 0 || grid.size().rows == 0 {
            // Commit once to consume a pending gap and record any first-line capture.
            self.blank_line(frame);
            self.row = self.row.saturating_add(if grid.size().rows == 0 { rows } else { first }.saturating_sub(1));
        }
        let start = self.left.saturating_add(self.indent).saturating_add(offset).min(self.right);
        for row in 0..grid.size().rows {
            self.content_start = start;
            self.column = start;
            let cells = grid.row(row).expect("visible table line exists");
            for cell in cells {
                if width(cell.glyph) == 2 && self.column.saturating_add(1) >= self.right {
                    break;
                }
                self.set(self.column, Ink { cell: *cell, focused: false, caret: false });
                self.column = self.column.saturating_add(1);
            }
            self.blank_line(frame);
        }
        if grid.size().rows != 0 {
            self.row = self.row.saturating_add(rows.saturating_sub(first).saturating_sub(u32::from(grid.size().rows)));
        }
    }

    pub fn field(&mut self, node: &Node, focus: &Focus, theme: &Theme, paint: Paint, frame: &mut Frame) {
        let focused = focus.node == Some(node.id);
        let value = match &node.value {
            Some(value) => value.text.as_ref(),
            None => b"",
        };
        let masked = node.entry == Some(EntryKind::Secret);
        let room = self.right.saturating_sub(self.column);
        if room == 0 {
            return;
        }
        let caret = usize_of(focus.caret).min(value.len());
        let mut before = 0_u32;
        let mut next = 0;
        for at in 0..caret {
            if at < next {
                continue;
            }
            let (glyph, length) = decode(value.get(at..).expect("value offset exists"));
            next = at.saturating_add(length);
            before = before.saturating_add(if masked { 1 } else { u32::from(width(glyph)) });
        }
        let offset = if node.role == Role::TextField && focused {
            before.saturating_sub(u32::from(room).saturating_sub(1))
        } else {
            0
        };
        let start = self.column;
        let mut cells = 0_u32;
        next = 0;
        if value.is_empty() {
            if focused {
                self.caret(paint, frame);
            }
            if let Some(placeholder) = &node.placeholder {
                self.field_bytes(placeholder, theme.placeholder.over(paint), focused, start, frame);
            }
            self.dirty = true;
            return;
        }
        for at in 0..value.len() {
            if at < next {
                continue;
            }
            let (mut glyph, length) = decode(value.get(at..).expect("value offset exists"));
            next = at.saturating_add(length);
            if masked {
                glyph = theme.glyphs.mask;
            }
            let count = u32::from(width(glyph));
            if cells < offset {
                cells = cells.saturating_add(count);
                continue;
            }
            if focused && at == caret {
                self.caret(paint, frame);
            }
            if node.role == Role::TextField {
                if glyph == '\n' {
                    glyph = ' ';
                }
                if self.column.saturating_add(u16::from(width(glyph))) > self.right {
                    break;
                }
            }
            self.glyph(glyph, paint, focused, frame);
        }
        if focused && caret == value.len() {
            self.caret(paint, frame);
        }
    }
    fn field_bytes(&mut self, bytes: &[u8], paint: Paint, focused: bool, start: u16, frame: &mut Frame) {
        let mut next = 0;
        for at in 0..bytes.len() {
            if at < next {
                continue;
            }
            let (glyph, length) = decode(bytes.get(at..).expect("placeholder offset exists"));
            next = at.saturating_add(length);
            if self.column.saturating_add(u16::from(width(glyph))) > self.right {
                break;
            }
            self.glyph(glyph, paint, focused, frame);
        }
        if focused && let Some(ink) = self.cells.get_mut(u32::from(start)) {
            ink.caret = true;
        }
    }
    fn caret(&mut self, paint: Paint, frame: &mut Frame) {
        if self.column >= self.right {
            if self.clipped {
                return;
            }
            self.wrap(frame);
        }
        if let Some(ink) = self.cells.get_mut(u32::from(self.column)) {
            ink.caret = true;
            ink.focused = true;
            ink.cell.paint = paint;
        }
        self.dirty = true;
    }
}

/// The sanitized width, saturated at the widest possible row.
pub(super) fn text_width(bytes: &[u8]) -> u16 {
    let mut cells = 0_u16;
    let mut next = 0;
    for at in 0..bytes.len() {
        if at < next {
            continue;
        }
        let (glyph, length) = decode(bytes.get(at..).expect("text offset exists"));
        next = at.saturating_add(length);
        cells = cells.saturating_add(u16::from(width(glyph)));
    }
    cells
}

/// One malformed byte becomes one replacement; no decoded text is collected.
pub(super) fn decode(bytes: &[u8]) -> (char, usize) {
    let Some(lead) = bytes.first().copied() else { return ('\u{fffd}', 0) };
    if lead < 128 {
        return (
            match lead {
                9 => ' ',
                10 => '\n',
                0..=31 | 127 => '\u{fffd}',
                _ => char::from(lead),
            },
            1,
        );
    }
    let (length, mut value, minimum) = match lead {
        194..=223 => (2, u32::from(lead & 0x1f), 0x80),
        224..=239 => (3, u32::from(lead & 0x0f), 0x800),
        240..=244 => (4, u32::from(lead & 0x07), 0x10000),
        _ => return ('\u{fffd}', 1),
    };
    for index in 1..length {
        let Some(byte) = bytes.get(index).copied() else { return ('\u{fffd}', 1) };
        if !(128..=191).contains(&byte) {
            return ('\u{fffd}', 1);
        }
        value = (value << 6_u32) | u32::from(byte & 0x3f);
    }
    if value < minimum {
        return ('\u{fffd}', 1);
    }
    match char::from_u32(value) {
        Some(glyph) => (if glyph.is_control() { '\u{fffd}' } else { glyph }, length),
        None => ('\u{fffd}', 1),
    }
}
