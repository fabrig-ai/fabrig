//! The copy pane's diff (temper/docs/design/client/tui/pages/copy.md, 10, A diff).
use super::{
    Room, joined,
    row::{self, Span, plain, span},
};
use crate::{
    DiffLine, diff_lines, look,
    view::foot::width,
    words::{Word, Words},
};
use alloc::boxed::Box;
use skein_lib::{Decimal, List, bytes::concat};
use skein_ui::{Builder, Style, phrases::Hole};
use temper_client_protocol_wire::v1 as w;

pub(super) fn draw(b: &mut Builder, changes: &w::CopyChanges, room: Room, words: &Words) {
    let diff = diff_lines(&changes.diff);
    let digits = if room.half { 0 } else { gutter_width(&diff) };
    for line in &diff {
        match *line {
            DiffLine::Hunk { path, line } => {
                // The text describes paths in the same vocabulary as the bounded list.
                if path.len() > skein_lib::usize_of(w::CEILINGS.copy_changed_file_path) {
                    break;
                }
                hunk(b, path, line, room.columns, words);
            }
            DiffLine::Added { line, text } => {
                body(b, gutter(Some(line), digits), "+ ".as_bytes(), text, look::ADDED, room.columns);
            }
            DiffLine::Removed { text } => {
                body(b, gutter(None, digits), "− ".as_bytes(), text, look::REMOVED, room.columns);
            }
            DiffLine::Context { line, text } => {
                body(b, gutter(Some(line), digits), b"  ", text, look::HINT, room.columns);
            }
        }
    }
    omitted(b, changes, words);
    if let Some(path) = &changes.diff_cut {
        let note = words.say(Word::CopyDiffCut, &[Hole::Name(plain(path))]);
        row::paragraph(b, &[span(&note, look::FAINT)]);
    }
}

fn gutter_width(diff: &[DiffLine<'_>]) -> u32 {
    let mut last = None;
    for line in diff {
        match *line {
            DiffLine::Added { line, .. } | DiffLine::Context { line, .. } => last = Some(last.unwrap_or(0).max(line)),
            DiffLine::Hunk { .. } | DiffLine::Removed { .. } => {}
        }
    }
    // Even in an entirely removed diff there is a blank gutter.
    width(Decimal::of(u64::from(last.unwrap_or(0))).as_bytes())
}

fn gutter(line: Option<u32>, digits: u32) -> Box<[u8]> {
    if digits == 0 {
        return Box::default();
    }
    if let Some(line) = line {
        let number = Decimal::of(u64::from(line));
        let before = row::spaces(digits.saturating_sub(width(number.as_bytes())).saturating_add(1));
        concat(&[&before, number.as_bytes(), b" "])
    } else {
        row::spaces(digits.saturating_add(2))
    }
}

fn hunk(b: &mut Builder, path: &[u8], line: Option<u32>, columns: u32, words: &Words) {
    let detail = match line {
        Some(line) => words.say(Word::CopyHunkLine, &[Hole::Number(u64::from(line))]),
        None => words.say(Word::CopyHunkRemoved, &[]),
    };
    let separator = words.say(Word::Separator, &[]);
    let label = concat(&[row::RULE, b" ", &plain(path), &separator, &detail, b" "]);
    let rule = row::rules(columns.saturating_sub(width(&label)));
    row::fixed(b, &[span(&label, look::HUNK_RULE), span(&rule, look::HUNK_RULE)], columns, false);
}

fn body(b: &mut Builder, gutter: Box<[u8]>, mark: &[u8], text: &[u8], paint: Style, columns: u32) {
    let text = concat(&[mark, &plain(text)]);
    row::fixed(b, &[span(&gutter, look::FAINT), span(&text, paint)], columns, false);
}

fn omitted(b: &mut Builder, changes: &w::CopyChanges, words: &Words) {
    let mut omitted = List::with_capacity(changes.files.len());
    let mut moved = List::with_capacity(changes.files.len());
    for file in &changes.files {
        let path = file.path.as_ref();
        if let Some(cut) = &changes.diff_cut
            && path >= cut.as_ref()
        {
            continue;
        }
        match &file.change {
            w::CopyFileChange::Renamed(_) => moved.push(path).expect("one note per file"),
            w::CopyFileChange::Added | w::CopyFileChange::Removed | w::CopyFileChange::Modified => {
                let missing = match &file.lines {
                    w::CopyLines::Binary | w::CopyLines::Cut => true,
                    w::CopyLines::Counted(n) => n.added == 0 && n.removed == 0,
                };
                if missing {
                    omitted.push(path).expect("one note per file");
                }
            }
        }
    }
    let mut parts = List::<Span<'_>>::with_capacity(5);
    let hidden = joined(omitted.as_slice(), words);
    let names = joined(moved.as_slice(), words);
    let no_lines = words.say(if omitted.len() == 1 { Word::CopyNoLinesOne } else { Word::CopyNoLinesMany }, &[]);
    let unchanged = words.say(Word::CopyMovedUnchanged, &[]);
    if !omitted.is_empty() {
        parts.push(span(&hidden, look::HINT)).expect("the omitted paths");
        parts.push(span(&no_lines, look::HINT)).expect("the omitted paths' words");
    }
    if !moved.is_empty() {
        if !parts.is_empty() {
            parts.push(span(b" ", look::HINT)).expect("space between notes");
        }
        parts.push(span(&names, look::HINT)).expect("the renamed paths");
        parts.push(span(&unchanged, look::HINT)).expect("the renamed paths' words");
    }
    if !parts.is_empty() {
        row::paragraph(b, parts.as_slice());
    }
}
