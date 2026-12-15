//! Worded items of the table that judges a run's call (temper/docs/design/domain/forge/attention.md, 5).

use alloc::boxed::Box;
use skein_lib::{Decimal, List, Writer, bytes, len_u64, usize_of};
use temper_protocol_reaches::{Class, Classes, Subject};

use crate::{BriefSource, BriefUnread};

const OPEN: &[u8] = b"Give `decided` the number of the item your choice falls under as its `under`; a choice under none takes its kind's own class. Paths, your words and your person's dial can still make a call ask.\n";

impl crate::Domain {
    /// Keep the worded lines as they stood when the brief was planned.
    #[must_use]
    pub fn decided_brief(classes: &Classes) -> Option<BriefSource> {
        Some(BriefSource::DecidedItems { lines: lines(classes)? })
    }

    /// Keep one group per table, in the order of its first question. Questions arrive oldest first.
    #[must_use]
    pub fn copy_decided_brief(questions: Box<[(u64, Classes)]>) -> Option<BriefSource> {
        let mut groups = List::uncapped();
        for (number, classes) in questions {
            add_question(&mut groups, number, classes);
        }
        let mut size = Writer::measure(usize::MAX);
        write_groups(&groups, &mut size);
        if size.written() == OPEN.len() {
            return None;
        }
        let mut out = Writer::new(size.written());
        write_groups(&groups, &mut out);
        Some(BriefSource::DecidedItems { lines: out.finish() })
    }
}

#[derive(Debug)]
struct Group {
    classes: Classes,
    questions: List<u64>,
}

fn add_question(groups: &mut List<Group>, number: u64, classes: Classes) {
    for group in groups.iter_mut() {
        if group.classes == classes {
            group.questions.push(number).expect("bounded open questions");
            return;
        }
    }
    let mut questions = List::uncapped();
    questions.push(number).expect("first question in the group");
    groups.push(Group { classes, questions }).expect("at most one group per open question");
}

fn write_groups(groups: &List<Group>, out: &mut Writer) {
    out.put(OPEN).expect("measured decided opening");
    for group in groups {
        write_items(&group.classes, group.questions.as_slice(), out);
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
    write_items(classes, &[], out);
}

fn write_items(classes: &Classes, questions: &[u64], out: &mut Writer) {
    let mut heading = !questions.is_empty();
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
        if heading {
            write_heading(questions, out);
            heading = false;
        }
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

fn write_heading(questions: &[u64], out: &mut Writer) {
    let heading: &[u8] = if questions.len() == 1 { b"For question " } else { b"For questions " };
    out.put(heading).expect("measured decided heading");
    for (index, &question) in questions.iter().enumerate() {
        if index != 0 {
            out.put(b", ").expect("measured question separator");
        }
        out.put(Decimal::of(question).as_bytes()).expect("measured question number");
    }
    out.put(b":\n").expect("measured decided heading end");
}

/// A cut keeps a prefix ending at an item's newline, followed by the normal forge marker.
pub(crate) fn render(lines: &[u8], budget: u32) -> Result<Box<[u8]>, BriefUnread> {
    crate::held::render_whole_lines(lines, b"- ", usize_of(budget))
}
