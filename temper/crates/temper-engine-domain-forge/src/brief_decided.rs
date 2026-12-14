//! Worded items of the table that judges a run's call (temper/docs/design/domain/forge/attention.md, 5).

use alloc::boxed::Box;
use skein_lib::{Decimal, Writer, bytes, len_u64, usize_of};
use temper_protocol_reaches::{Class, Classes, Subject};

use crate::{BriefSource, BriefUnread};

const OPEN: &[u8] = b"Give `decided` the number of the item your choice falls under as its `under`; a choice under none takes its kind's own class. Paths, your words and your person's dial can still make a call ask.\n";

impl crate::Domain {
    /// Keep the worded lines as they stood when the brief was planned.
    #[must_use]
    pub fn decided_brief(classes: &Classes) -> Option<BriefSource> {
        Some(BriefSource::DecidedItems { lines: lines(classes)? })
    }
}

pub(crate) fn lines(classes: &Classes) -> Option<Box<[u8]>> {
    let mut size = Writer::measure(usize::MAX);
    write_lines(classes, &mut size);
    if size.written() == OPEN.len() {
        return None;
    }
    let mut out = Writer::new(size.written());
    write_lines(classes, &mut out);
    Some(out.finish())
}

fn write_lines(classes: &Classes, out: &mut Writer) {
    out.put(OPEN).expect("measured decided opening");
    for (index, item) in classes.items.iter().enumerate() {
        let Subject::Kind(kind) = item.subject else { continue };
        if item.words.is_empty() {
            continue;
        }
        let class: &[u8] = match item.class {
            Class::Decide => b"decided",
            Class::Ask => b"asks",
            Class::MustAsk => b"asks whatever the dial",
            Class::Wait => continue,
        };
        let number = Decimal::of(len_u64(index.saturating_add(1)));
        for part in [b"- ".as_slice(), number.as_bytes(), b", ", kind.name(), b": "] {
            out.put(part).expect("measured decided item label");
        }
        for &byte in &item.words {
            out.put(&[if bytes::is_line_end(byte) { b' ' } else { byte }]).expect("measured decided item words");
        }
        out.put(b"; ").expect("measured decided class separator");
        out.put(class).expect("measured decided class");
        out.put(b".\n").expect("measured decided line end");
    }
}

/// A cut keeps a prefix ending at an item's newline, followed by the normal forge marker.
pub(crate) fn render(lines: &[u8], budget: u32) -> Result<Box<[u8]>, BriefUnread> {
    crate::held::render_whole_lines(lines, OPEN.len(), usize_of(budget))
}
