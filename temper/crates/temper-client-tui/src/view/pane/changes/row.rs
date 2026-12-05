//! The copy pane's fixed rows (temper/docs/design/client/tui/pages/copy.md, 10).
use crate::{look, view::foot::width};
use alloc::boxed::Box;
use skein_lib::{
    Decimal, Writer,
    bytes::{concat, zeroed},
};
use skein_ui::{Builder, Role, Run, Style};
use temper_client_domain::forge::words::lossy;
use temper_client_protocol_wire::v1 as w;

pub(super) const RULE: &[u8] = "─".as_bytes();
const CUT: &[u8] = "›".as_bytes();

// A path or diff line is bytes, not necessarily printable text or even UTF-8.
pub(super) fn plain(bytes: &[u8]) -> Box<[u8]> {
    let mut bytes = lossy(bytes);
    for byte in &mut bytes {
        if *byte == b'\n' {
            *byte = b'?';
        }
    }
    bytes
}

pub(super) fn spaces(columns: u32) -> Box<[u8]> {
    let mut out = zeroed(skein_lib::usize_of(columns));
    out.fill(b' ');
    out
}

pub(super) fn rules(columns: u32) -> Box<[u8]> {
    let columns = skein_lib::usize_of(columns);
    let mut out = Writer::new(columns.saturating_mul(RULE.len()));
    for _ in 0..columns {
        out.put(RULE).expect("one rule glyph per remaining cell");
    }
    out.finish()
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Span<'a> {
    pub bytes: &'a [u8],
    pub style: Option<Style>,
}

pub(super) const fn span(bytes: &[u8], style: Style) -> Span<'_> {
    Span { bytes, style: Some(style) }
}

pub(super) fn ink(b: &mut Builder, span: Span<'_>) {
    if span.bytes.is_empty() {
        return;
    }
    if let Some(style) = span.style {
        b.open(Role::Text);
        b.style(style);
        b.run(Run::Plain, span.bytes);
        b.close();
    } else {
        b.text(Run::Plain, span.bytes);
    }
}

pub(super) fn paragraph(b: &mut Builder, spans: &[Span<'_>]) {
    b.open(Role::Paragraph);
    for part in spans {
        ink(b, *part);
    }
    b.close();
}

pub(super) fn blank(b: &mut Builder) {
    paragraph(b, &[]);
}

pub(super) fn line_width(spans: &[Span<'_>]) -> u32 {
    let mut columns = 0_u32;
    for part in spans {
        columns = columns.saturating_add(width(part.bytes));
    }
    columns
}

#[expect(clippy::disallowed_methods, reason = "fixed rows cut valid UTF-8 by screen cell width")]
pub(super) fn prefix(bytes: &[u8], columns: u32) -> &[u8] {
    let mut used = 0_u32;
    for (at, glyph) in core::str::from_utf8(bytes).expect("fixed row words are UTF-8").char_indices() {
        used = used.saturating_add(u32::from(skein_ui_screen::width(glyph)));
        if used > columns {
            return bytes.get(..at).expect("the prefix is at a character boundary");
        }
    }
    bytes
}

pub(super) fn fixed(b: &mut Builder, spans: &[Span<'_>], columns: u32, path_cut: bool) {
    if columns == 0 {
        return;
    }
    if !path_cut && line_width(spans) <= columns {
        paragraph(b, spans);
        return;
    }
    let mut room = columns.saturating_sub(1);
    b.open(Role::Paragraph);
    for part in spans {
        let fit = prefix(part.bytes, room);
        ink(b, Span { bytes: fit, style: part.style });
        room = room.saturating_sub(width(fit));
        if fit.len() != part.bytes.len() {
            break;
        }
    }
    ink(b, Span { bytes: &spaces(room), style: None });
    ink(b, span(CUT, look::FAINT));
    b.close();
}

#[derive(Clone, Copy)]
pub(super) struct Counts {
    added: u64,
    removed: u64,
}

impl Counts {
    pub const NONE: Self = Self { added: 0, removed: 0 };

    pub fn sum(changes: &w::CopyChanges) -> Counts {
        let mut counts = Counts::NONE;
        for file in &changes.files {
            match &file.lines {
                w::CopyLines::Counted(n) => {
                    counts.added = counts.added.saturating_add(u64::from(n.added));
                    counts.removed = counts.removed.saturating_add(u64::from(n.removed));
                }
                w::CopyLines::Binary | w::CopyLines::Cut => {}
            }
        }
        counts
    }

    pub fn from_counts(n: &w::CopyLineCounts) -> Counts {
        Counts { added: u64::from(n.added), removed: u64::from(n.removed) }
    }

    pub fn label(self) -> CountLabel {
        let added = if self.added == 0 { Box::default() } else { concat(&[b"+", Decimal::of(self.added).as_bytes()]) };
        let removed = if self.removed == 0 {
            Box::default()
        } else {
            let gap = if added.is_empty() { b"".as_slice() } else { b" " };
            concat(&[gap, "−".as_bytes(), Decimal::of(self.removed).as_bytes()])
        };
        CountLabel { added, removed }
    }
}

#[derive(Debug)]
pub(super) struct CountLabel {
    added: Box<[u8]>,
    removed: Box<[u8]>,
}

impl CountLabel {
    pub fn spans(&self, faint: bool) -> [Span<'_>; 2] {
        [
            span(&self.added, if faint { look::FAINT } else { look::ADDED }),
            span(&self.removed, if faint { look::FAINT } else { look::REMOVED }),
        ]
    }
}

pub(super) fn heading(b: &mut Builder, head: Span<'_>, context: Span<'_>, counts: Counts, columns: u32) {
    let label = counts.label();
    let [added, removed] = label.spans(false);
    let count_width = line_width(&[added, removed]);
    let head_width = width(head.bytes);
    let all = line_width(&[head, context]);
    if count_width == 0 {
        paragraph(b, &[head, context]);
    } else if all.saturating_add(count_width).saturating_add(2) <= columns {
        let gap = spaces(columns.saturating_sub(all).saturating_sub(count_width));
        paragraph(b, &[head, context, Span { bytes: &gap, style: None }, added, removed]);
    } else if head_width.saturating_add(count_width).saturating_add(2) <= columns {
        let gap = spaces(columns.saturating_sub(head_width).saturating_sub(count_width));
        paragraph(b, &[head, Span { bytes: &gap, style: None }, added, removed]);
        paragraph(b, &[context]);
    } else {
        paragraph(b, &[head, context]);
        let gap = spaces(columns.saturating_sub(count_width));
        fixed(b, &[Span { bytes: &gap, style: None }, added, removed], columns, false);
    }
}
