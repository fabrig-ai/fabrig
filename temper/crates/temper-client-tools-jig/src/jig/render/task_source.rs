//! Source-text chunks and continuations (tools contract, 6.4).
use super::{Limits, Text};
use crate::jig::runner::specification::Specification;
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_json::writer::Encoder;

fn field(value: c::TaskTextField) -> &'static [u8] {
    match value {
        c::TaskTextField::Specification => b"specification",
        c::TaskTextField::Instructions => b"instructions",
        c::TaskTextField::Result => b"result",
    }
}

pub(super) fn call(task: u64, value: c::TaskTextField, from: u64, out: &mut Text) {
    out.put(b"task text ");
    out.number(task);
    out.put(b" --field ");
    out.put(field(value));
    out.put(b" --from ");
    out.number(from);
}

/// Source bytes admitted after reserving the text and JSON envelopes.
#[must_use]
pub fn capacity(limits: &Limits) -> usize {
    // JSON can require six bytes for one source byte; reserve room for its envelope.
    let room = limits.result_bytes.saturating_sub(512).checked_div(6).expect("nonzero divisor");
    let room = u64::from(limits.part.min(limits.text.saturating_sub(512))).min(room);
    usize::try_from(room).expect("text bound fits")
}

fn end(page: &c::TaskText, limits: &Limits) -> usize {
    skein_lib::bytes::utf8_prefix(page.text.bytes(), capacity(limits)).len()
}

pub(super) fn fits(page: &c::TaskText, limits: &Limits) -> bool {
    end(page, limits) > 0 || page.from == page.total
}

fn next(page: &c::TaskText, end: usize) -> Option<u64> {
    let offset = page.from.checked_add(u64::try_from(end).expect("chunk length fits")).expect("source bound");
    if offset < page.total { Some(offset) } else { None }
}

pub(super) fn page(from: u64, holds: u64, left: u64, bound: u64, out: &mut Text) {
    let bound = bound.max(1);
    let number = from.div_ceil(bound).saturating_add(1);
    let total = number.saturating_add(left.div_ceil(bound));
    out.put(b"page ");
    out.number(number);
    out.put(b" of ");
    out.number(total);
    out.put(b" holds ");
    out.number(holds);
    out.put(b" bytes; ");
}

pub(super) fn text(page: &c::TaskText, limits: &Limits, out: &mut Text) {
    let end = end(page, limits);
    if page.from > 0 || next(page, end).is_some() {
        out.put(field(page.field));
        out.put(b" ");
        let holds = u64::try_from(end).expect("source length fits");
        let left = page.total.saturating_sub(page.from).saturating_sub(holds);
        self::page(page.from, holds, left, u64::try_from(capacity(limits)).expect("page bound fits"), out);
        rest(page, end, out);
    }
    out.put(field(page.field));
    out.put(b" from ");
    out.number(page.from);
    out.put(b" of ");
    out.number(page.total);
    out.put(b" bytes:\n");
    out.words(page.text.bytes().get(..end).expect("chunk prefix"));
    out.put(b"\n");
    rest(page, end, out);
}

fn rest(page: &c::TaskText, end: usize, out: &mut Text) {
    match next(page, end) {
        Some(offset) => {
            out.number(page.total.checked_sub(offset).expect("source bound"));
            out.put(b" bytes left; read on with: ");
            call(page.task, page.field, offset, out);
            out.put(b"\n");
        }
        None => out.put(b"no more\n"),
    }
}

pub(super) fn encode(page: &c::TaskText, limits: &Limits, out: &mut Encoder) {
    let end = end(page, limits);
    out.object_start();
    out.key(b"task");
    out.unsigned(page.task);
    out.key(b"field");
    out.string(field(page.field));
    out.key(b"from");
    out.unsigned(page.from);
    out.key(b"total");
    out.unsigned(page.total);
    out.key(b"text");
    out.string(page.text.bytes().get(..end).expect("chunk prefix"));
    out.key(b"next");
    match next(page, end) {
        Some(offset) => out.unsigned(offset),
        None => out.null(),
    }
    out.object_end();
}

pub(super) fn summary(task: &c::Task, out: &mut Text) {
    if report_cut(task) {
        out.put(b"\nread result: ");
        call(task.chip.task, c::TaskTextField::Result, 0, out);
    }
    if task.spec.specification.words.cut {
        out.put(b"\nread specification: ");
        call(task.chip.task, c::TaskTextField::Specification, 0, out);
    }
    if let Some(words) = &task.instructions
        && words.cut
    {
        out.put(b"\nread instructions: ");
        call(task.chip.task, c::TaskTextField::Instructions, 0, out);
    }
}

pub(super) fn reads(task: &c::Task, out: &mut Encoder) {
    out.key(b"text_reads");
    out.object_start();
    for value in [c::TaskTextField::Specification, c::TaskTextField::Instructions, c::TaskTextField::Result] {
        if value == c::TaskTextField::Result && !report_cut(task) {
            continue;
        }
        out.key(field(value));
        out.string(&read_on(task.chip.task, value, 0));
    }
    out.object_end();
}

fn read_on(task: u64, field: c::TaskTextField, from: u64) -> Box<[u8]> {
    let mut measure = Text::measure();
    call(task, field, from, &mut measure);
    let mut text = Text::writing_exact(measure);
    call(task, field, from, &mut text);
    text.finish()
}

/// Print a task overview's asked words, using the retrieved prefix where available.
pub(super) fn asked(task: &c::Task, source: Option<&Specification>, out: &mut Text) {
    if let Some(source) = source {
        let shown = skein_lib::bytes::utf8_prefix(source.bytes.as_slice(), out.room());
        out.words(source.bytes.as_slice());
        asked_rest(task.chip.task, source, shown, out);
    } else {
        out.words(task.spec.specification.words.bytes());
    }
}

/// Print asked words and a continuation from the first undisplayed source byte.
pub(super) fn asked_text(task: u64, source: &Specification, room: usize, out: &mut Text) {
    let words = skein_lib::bytes::utf8_prefix(source.bytes.as_slice(), room);
    out.words(words);
    asked_rest(task, source, words, out);
}

fn asked_rest(task: u64, source: &Specification, shown: &[u8], out: &mut Text) {
    if let Some(offset) = asked_next(source, shown) {
        out.put(b"\n");
        if let Some(total) = source.total {
            out.number(total.saturating_sub(offset));
            out.put(b" bytes left; ");
        }
        out.put(b"read on with: ");
        call(task, c::TaskTextField::Specification, offset, out);
    }
}

pub(super) fn asked_json(task: u64, source: Option<&Specification>, room: usize, out: &mut Encoder) {
    out.key(b"asked");
    let Some(source) = source else {
        out.null();
        return;
    };
    let words = skein_lib::bytes::utf8_prefix(source.bytes.as_slice(), room);
    out.object_start();
    out.key(b"words");
    out.string(words);
    out.key(b"read_on");
    match asked_next(source, words) {
        Some(offset) => out.string(&read_on(task, c::TaskTextField::Specification, offset)),
        None => out.null(),
    }
    out.object_end();
}

fn asked_next(source: &Specification, words: &[u8]) -> Option<u64> {
    if source.more || words.len() < source.bytes.as_slice().len() {
        Some(skein_lib::len_u64(words.len()))
    } else {
        None
    }
}

fn report_cut(task: &c::Task) -> bool {
    let ending = match &task.result {
        Some(c::TaskResult::Ending(ending)) => ending.as_ref(),
        Some(c::TaskResult::Document(result)) => {
            if let Some(c::ResultValue::Report(words)) = &result.value {
                return words.cut;
            }
            match &result.ending {
                c::Ending::Task(ending) => ending.as_ref(),
                c::Ending::Done
                | c::Ending::Failed { .. }
                | c::Ending::Cancelled { .. }
                | c::Ending::Withdrawn { .. }
                | c::Ending::Deleted
                | c::Ending::Decided { .. } => return false,
            }
        }
        None => return false,
    };
    match ending {
        c::ChipEnding::Done(c::ResultValue::Report(words))
        | c::ChipEnding::Cancelled { result: Some(c::ResultValue::Report(words)), .. } => words.cut,
        c::ChipEnding::Done(_) | c::ChipEnding::Failed(_) | c::ChipEnding::Cancelled { .. } => false,
    }
}
