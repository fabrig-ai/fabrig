//! A turn's changes in the conversation (temper/docs/design/client/tui/pages/copy.md, 10).
use super::{
    final_component,
    row::{CountLabel, Counts, Span, ink, line_width, paragraph, plain, prefix, span},
};
use crate::{
    look,
    view::foot::width,
    words::{Word, Words},
};
use alloc::boxed::Box;
use skein_lib::{List, bytes::concat};
use skein_ui::{Builder, Role, phrases::Hole};
use temper_client_domain::pages::chat::Chat;
use temper_client_protocol_wire::v1 as w;

const NAMED: u32 = 3;
const MARK: &[u8] = "±".as_bytes();
const ELLIPSIS: &[u8] = " …".as_bytes();

pub(in crate::view) fn read(chat: &Chat, attempt: u64) -> Option<&w::CopyChanges> {
    let w::CopyChangesShown::Changes(changes) = chat.copy_run_changes(attempt)? else { return None };
    if changes.files.is_empty() { None } else { Some(changes) }
}

#[derive(Debug)]
struct Name {
    bytes: Box<[u8]>,
    counts: CountLabel,
    width: u32,
}

impl Name {
    fn read(file: &w::CopyChangedFile) -> Self {
        let bytes = plain(final_component(&file.path));
        let counts = match &file.lines {
            w::CopyLines::Counted(n) => Counts::from_counts(n),
            w::CopyLines::Binary | w::CopyLines::Cut => Counts::NONE,
        }
        .label();
        let width = width(&bytes).saturating_add(count_width(&counts));
        Self { bytes, counts, width }
    }
}

fn text(bytes: &[u8]) -> Span<'_> {
    Span { bytes, style: None }
}

fn count_width(counts: &CountLabel) -> u32 {
    let n = line_width(&counts.spans(false));
    n.saturating_add(u32::from(n != 0))
}

fn append_counts<'a>(parts: &mut List<Span<'a>>, counts: &'a CountLabel) {
    let [added, removed] = counts.spans(false);
    if !added.bytes.is_empty() || !removed.bytes.is_empty() {
        parts.push(text(b" ")).expect("one space before counts");
        parts.push(added).expect("one addition count");
        parts.push(removed).expect("one removal count");
    }
}

// A named form keeps only complete names, including their counts.
fn named_fit(names: &[Name], room: u32, join: &[u8]) -> u32 {
    let mut used = width(b": ");
    let mut fit = 0_u32;
    let count = u32::try_from(names.len()).expect("at most three names");
    for (index, name) in names.iter().enumerate() {
        if index != 0 {
            used = used.saturating_add(width(join));
        }
        used = used.saturating_add(name.width);
        let next = u32::try_from(index).expect("at most three names").saturating_add(1);
        let suffix = if next == count { 0 } else { width(ELLIPSIS) };
        if used.saturating_add(suffix) > room {
            // A complete final name can still fit where the ellipsis would not.
            if used > room {
                break;
            }
        } else {
            fit = next;
        }
    }
    fit
}

pub(in crate::view) fn draw(b: &mut Builder, changes: &w::CopyChanges, columns: u32, words: &Words) {
    let n = changes.files.len();
    let one = n == 1 && changes.cut.is_none();
    let title = if changes.cut.is_some() {
        words.say(Word::CopyChangedCut, &[Hole::Number(u64::from(n))])
    } else if one {
        words.say(Word::CopyChangedOne, &[])
    } else {
        words.say(Word::CopyChangedMany, &[Hole::Number(u64::from(n))])
    };
    let hint = words.say(if one { Word::CopyShowsIt } else { Word::CopyShowsThem }, &[]);
    let hint = concat(&[&words.say(Word::Separator, &[]), &hint]);
    let join = words.say(Word::CopyJoinMiddle, &[]);
    let mut parts = List::uncapped();
    for part in [span(MARK, look::HINT), text(b" "), text(&title)] {
        parts.push(part).expect("summary heading fits memory");
    }
    let rest = columns.saturating_sub(line_width(parts.as_slice()));
    let mut names = List::with_capacity(NAMED);
    if n <= NAMED && width(&hint) <= rest {
        for file in &changes.files {
            names.push(Name::read(file)).expect("at most three names");
        }
    }
    let fit = named_fit(names.as_slice(), rest.saturating_sub(width(&hint)), &join);
    let total = Counts::sum(changes).label();
    if fit > 0 {
        parts.push(text(b": ")).expect("one list opener");
        for index in 0..fit {
            if index != 0 {
                parts.push(text(&join)).expect("one join between names");
            }
            let name = names.get(index).expect("a fitting name");
            parts.push(text(&name.bytes)).expect("one file name");
            append_counts(&mut parts, &name.counts);
        }
        if fit != n {
            parts.push(span(ELLIPSIS, look::HINT)).expect("one ellipsis ends the list");
        }
    } else {
        append_counts(&mut parts, &total);
    }
    if line_width(parts.as_slice()).saturating_add(width(&hint)) <= columns {
        parts.push(span(&hint, look::HINT)).expect("one key hint");
    }
    clipped(b, parts.as_slice(), columns);
}

fn clipped(b: &mut Builder, parts: &[Span<'_>], mut room: u32) {
    if line_width(parts) <= room {
        paragraph(b, parts);
        return;
    }
    b.open(Role::Paragraph);
    for part in parts {
        let fit = prefix(part.bytes, room);
        ink(b, Span { bytes: fit, style: part.style });
        if fit.len() != part.bytes.len() {
            break;
        }
        room = room.saturating_sub(width(fit));
    }
    b.close();
}
