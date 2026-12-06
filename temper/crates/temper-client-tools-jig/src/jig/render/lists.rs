//! Rows keep whole identities and opaque cursors in calls that can be replayed.
use super::Text;
use crate::jig::runner::reads::INBOX_NEED_PARTS;
use crate::jig::runner::reads::Reading;
use crate::jig::{
    call::{Call, Value, Values},
    call::{number, value},
};
use alloc::boxed::Box;
use jig_client::{Readout, contract as c, words::Word};
use skein_lib::List;
use skein_ui::phrases::Phrasebook;
pub(super) fn tasks(page: &c::TaskPage, call: &Call, limits: &crate::jig::Limits, book: &Phrasebook, out: &mut Text) {
    let (rows, after) = if value(call, 4).is_some() {
        match &page.ended {
            c::EndedGroup::Rows { rows, after, .. } => (rows, after.as_ref()),
            c::EndedGroup::None => {
                out.put(b"no more\n");
                return;
            }
        }
    } else {
        (&page.live, page.live_after.as_ref())
    };
    for row in rows.as_slice().iter().take(usize::try_from(limits.rows).expect("rows fit")) {
        chip(&row.chip, book, out);
    }
    if super::document::subjects::tasks_eligible(call) {
        super::document::subjects::text_digest(b"tasks", &super::Part::TaskPage(page), limits, out);
    }
    next(call, 6, after, rows.is_empty(), out);
}
pub(super) fn task_read_on(page: &c::TaskPage, call: &Call) -> Option<Box<[u8]>> {
    Some(read_on(call, 6, task_after(page, call)?))
}
pub(super) fn task_after<'a>(page: &'a c::TaskPage, call: &Call) -> Option<&'a c::Cursor> {
    if value(call, 4).is_some() {
        match &page.ended {
            c::EndedGroup::Rows { after, .. } => after.as_ref(),
            c::EndedGroup::None => None,
        }
    } else {
        page.live_after.as_ref()
    }
}
pub(super) fn chip(chip: &c::Chip, book: &Phrasebook, out: &mut Text) {
    out.number(chip.task);
    out.put(b" \xc2\xb7 ");
    out.words(chip.title.bytes());
    out.put(b" \xc2\xb7 ");
    out.put(&book.say(0, Word::Phase(chip.phase).id(), &[]).expect("phase phrase").text);
    out.put(b"\n");
}
pub(super) fn tree(delivery: &c::Delivery, project: Option<u32>, book: &Phrasebook, out: &mut Text) {
    out.put(b"tree:\n");
    match delivery {
        c::Delivery::Tree(tree) => {
            chip(&tree.root, book, out);
            for row in &tree.rows {
                chip(&row.chip, book, out);
            }
            tree_cut(tree, project, book, out);
        }
        c::Delivery::Project(_)
        | c::Delivery::Me(_)
        | c::Delivery::Task(_)
        | c::Delivery::Proposal(_)
        | c::Delivery::Chips(_)
        | c::Delivery::Inbox(_)
        | c::Delivery::Tasks(_)
        | c::Delivery::Run(_)
        | c::Delivery::RunState(_)
        | c::Delivery::Settings(_)
        | c::Delivery::Deployment(_)
        | c::Delivery::Terminal(_)
        | c::Delivery::Summary(_)
        | c::Delivery::Accounts(_) => unreachable!("tree watch delivers a tree"),
    }
}
// The owner's counters retain their field order, independently of visible rows.
fn tree_cut(tree: &c::Tree, _project: Option<u32>, book: &Phrasebook, out: &mut Text) {
    let mut counts = [0u64; 10];
    for fold in &tree.folded {
        let p = fold.phases;
        for (count, supplied) in counts.iter_mut().zip([
            p.waiting,
            p.idle,
            p.starting,
            p.running,
            p.backing_off,
            p.closing,
            p.held,
            p.done,
            p.failed,
            p.cancelled,
        ]) {
            *count = count.checked_add(u64::from(supplied)).expect("bounded folded tasks");
        }
    }
    let mut total = 0u64;
    for count in counts {
        total = total.checked_add(count).expect("bounded folded tasks");
    }
    if total == 0 {
        return;
    }
    out.put(b"cut: ");
    out.number(total);
    out.put(b" more not shown (");
    let mut separator = b"".as_slice();
    for (count, phase) in counts.into_iter().zip([
        c::Phase::Waiting,
        c::Phase::Idle,
        c::Phase::Preparing,
        c::Phase::Running,
        c::Phase::BackingOff,
        c::Phase::Closing,
        c::Phase::Held,
        c::Phase::Done,
        c::Phase::Failed,
        c::Phase::Cancelled,
    ]) {
        if count > 0 {
            out.put(separator);
            out.number(count);
            out.put(b" ");
            out.put(&book.say(0, Word::Phase(phase).id(), &[]).expect("phase phrase").text);
            separator = b", ";
        }
    }
    out.put(b")\n");
    let project = {
        let c::ChipPhaseFacts { details, .. } = tree.root.details.as_ref();
        details.project
    };
    for index in 0..tree.folded.len() {
        let parent = tree.folded.get(index).expect("fold index").parent;
        let mut printed = false;
        for prior in tree.folded.as_slice().iter().take(usize::try_from(index).expect("fold index fits")) {
            printed |= prior.parent == parent;
        }
        if printed {
            continue;
        }
        read_on_prefix(tree.rows.is_empty(), out);
        let values = Box::new([
            Some(Values::One(Value::Project(crate::jig::call::Project::Number(project)))),
            None,
            None,
            None,
            None,
            None,
            None,
            Some(Values::One(Value::Number(parent))),
            None,
            None,
            None,
        ]);
        write_call(&Call { tool: 2, form: 0, values, key: None }, out);
        out.put(b"\n");
    }
}
pub fn next(call: &Call, index: usize, cursor: Option<&c::Cursor>, empty: bool, out: &mut Text) {
    let Some(cursor) = cursor else {
        out.put(b"no more\n");
        return;
    };
    read_on_prefix(empty, out);
    continuation(call, index, cursor, out);
    out.put(b"\n");
}
pub(super) fn read_on_prefix(empty: bool, out: &mut Text) {
    if empty {
        out.put(b"none on this page; ");
    }
    out.put(b"read on with: ");
}
#[must_use]
pub fn read_on(call: &Call, index: usize, cursor: &c::Cursor) -> Box<[u8]> {
    let mut measure = Text::measure();
    continuation(call, index, cursor, &mut measure);
    let mut out = Text::writing_exact(measure);
    continuation(call, index, cursor, &mut out);
    out.finish()
}
fn continuation(call: &Call, index: usize, cursor: &c::Cursor, out: &mut Text) {
    let mut call = call.clone();
    *call.values.get_mut(index).expect("continuation argument") =
        Some(Values::One(Value::Cursor(cursor.value.bytes().into())));
    if call.tool == crate::jig::rows::WAITS_AT {
        out.put(b"temper ctl ");
    }
    write_call(&call, out);
}
pub(super) fn write_call(call: &Call, out: &mut Text) {
    let mut call = call.clone();
    let mut argv = List::with_capacity(64);
    let tool = match call.tool {
        1 => &crate::jig::rows::INBOX,
        2 => &crate::jig::rows::TASKS,
        4 => &crate::jig::rows::CHAT,
        5 => &crate::jig::rows::ACTIVITY,
        crate::jig::rows::MILESTONE_LIST_AT => &crate::jig::rows::MILESTONE_LIST,
        crate::jig::rows::ROLE_LIST_AT => &crate::jig::rows::ROLE_LIST,
        crate::jig::rows::WAITS_AT => &crate::jig::rows::WAITS,
        crate::jig::rows::TASK_RUNS_AT => &crate::jig::rows::TASK_RUNS,
        _ => unreachable!("paged read"),
    };
    call.tool = 0;
    crate::jig::argv::back(&[tool], &call, &mut argv).expect("a parsed continuation call");
    for (index, word) in argv.as_slice().iter().enumerate() {
        if index > 0 {
            out.put(b" ");
        }
        argument(word, out);
    }
}
pub fn argument(word: &[u8], out: &mut Text) {
    let mut quoted = word.is_empty();
    for byte in word {
        if !byte.is_ascii_alphanumeric() && !b"-_./:".contains(byte) {
            quoted = true;
        }
    }
    if !quoted {
        out.put(word);
        return;
    }
    out.put(b"'");
    for byte in word {
        if *byte == b'\'' {
            out.put(b"'\\''");
        } else {
            out.put(&[*byte]);
        }
    }
    out.put(b"'");
}
pub(super) fn activity_limit(call: &Call, rows: u32) -> u32 {
    match number(call, 2) {
        Some(limit) => u32::try_from(limit).expect("parsed row bound").min(rows),
        None => rows,
    }
}

pub(super) fn inboxes(
    reading: &Reading,
    limits: &crate::jig::Limits,
    book: &Phrasebook,
    wall: skein_lib::Wall,
    out: &mut Text,
) {
    let rows = limits.rows;
    let start = out.written();
    let updates_fit = updates_fit(reading, rows);
    let mut offers_shown = false;
    for (local, page) in &reading.pages {
        if *local == 5 {
            reading.parts.inbox_offers_text(&reading.inbox, out);
            offers_shown = true;
            if !updates_fit {
                continue;
            }
        }
        match page {
            Readout::Jig(c::ReadResult::Value(c::ReadValue::Inbox(page))) => {
                for row in page.rows.as_slice().iter().take(usize::try_from(rows).expect("rows fit")) {
                    if !titled_proposal(row, reading, wall, out) {
                        inbox_row(row, book, Some(wall), out);
                    }
                    if let c::InboxObject::Question { message } = row.object {
                        question(reading, (row.task.number(), message), out);
                    }
                    if row.object == c::InboxObject::PersonTask {
                        card_about(row, reading, out);
                    }
                }
            }
            Readout::Limit | Readout::NotServed { .. } | Readout::Jig(_) | Readout::Family { .. } => {
                unreachable!("validated inbox page")
            }
        }
    }
    if !offers_shown {
        reading.parts.inbox_offers_text(&reading.inbox, out);
    }
    if reading.inbox.offers_only() {
        return;
    }
    let empty = out.written() == start;
    if super::document::subjects::inbox_eligible(&reading.called.call) {
        let normalized = crate::jig::digest::inbox(reading.documents.get(&3).expect("inbox watch"));
        super::document::subjects::text_digest(b"inbox", &normalized, limits, out);
    }
    next(&reading.called.call, 3, inbox_cursor(reading, rows).as_ref(), empty, out);
}
fn card_about(row: &c::InboxEntry, reading: &Reading, out: &mut Text) {
    if let Some(part) = temper_client_domain_forge::parts::need(row)
        && let Some(card) = part.card
    {
        print_card_about(card.asker, card.question, out);
        return;
    }
    if let Some(c::Delivery::Inbox(inbox)) = reading.documents.get(&INBOX_NEED_PARTS) {
        for watched in &inbox.needs {
            if watched.cursor == row.cursor
                && watched.project == row.project
                && let Some(part) = temper_client_domain_forge::parts::need(watched)
                && let Some(card) = part.card
            {
                print_card_about(card.asker, card.question, out);
                return;
            }
        }
    }
}

fn print_card_about(asker: u64, question: u64, out: &mut Text) {
    out.put(b"  asks about task ");
    out.put(skein_lib::Decimal::of(asker).as_bytes());
    out.put(b"'s question ");
    out.put(skein_lib::Decimal::of(question).as_bytes());
    out.put(b"\n");
}
fn titled_proposal(row: &c::InboxEntry, reading: &Reading, wall: skein_lib::Wall, out: &mut Text) -> bool {
    let c::InboxObject::Proposal { proposer, number } = row.object else { return false };
    let key = c::ProposalKey { proposer, number };
    let Some(Some(reason)) = reading.proposals.get(&key) else { return false };
    super::document::settings::proposal_text(key, out);
    out.put(b" \xc2\xb7 proposal \xc2\xb7 ");
    let title = match skein_lib::bytes::find(reason.bytes(), b"\n") {
        Some(end) => reason.bytes().get(..end).expect("first line"),
        None => reason.bytes(),
    };
    out.words(title);
    if row.project == Some(0) || !row.projects.is_empty() {
        out.put(b" \xc2\xb7 projects: ");
        super::document::projects_text(&row.projects, out);
    }
    super::document::waits::inbox_when(row, wall, out);
    out.put(b"\n");
    true
}

pub(super) fn updates_fit(reading: &Reading, rows: u32) -> bool {
    let needs = match reading.pages.get(&1) {
        Some(page) => inbox_page(page).0,
        None => 0,
    };
    let updates = match reading.pages.get(&5) {
        Some(page) => inbox_page(page).0,
        None => 0,
    };
    needs.checked_add(updates).expect("two bounded pages") <= rows
}
pub(super) fn inbox_cursor(reading: &Reading, rows: u32) -> Option<c::Cursor> {
    if let Some(page) = reading.pages.get(&1)
        && let Some(after) = inbox_page(page).1
    {
        return Some(group_cursor(0, Some(after)));
    }
    if !updates_fit(reading, rows) {
        return Some(group_cursor(1, None));
    }
    let page = reading.pages.get(&5)?;
    let after = inbox_page(page).1?;
    Some(group_cursor(1, Some(after)))
}
fn inbox_page(page: &Readout) -> (u32, Option<&c::Cursor>) {
    match page {
        Readout::Jig(c::ReadResult::Value(c::ReadValue::Inbox(page))) => (page.rows.len(), page.after.as_ref()),
        Readout::Limit | Readout::NotServed { .. } | Readout::Jig(_) | Readout::Family { .. } => {
            unreachable!("validated inbox page")
        }
    }
}
fn group_cursor(group: u8, after: Option<&c::Cursor>) -> c::Cursor {
    let after: &[u8] = match after {
        Some(after) => after.value.bytes(),
        None => &[],
    };
    let mut bytes = skein_lib::Writer::new(after.len().checked_add(1).expect("bounded cursor"));
    bytes.put(&[group]).expect("group byte");
    bytes.put(after).expect("whole cursor");
    c::Cursor::new(bytes.finish(), u32::MAX).expect("bounded cursor")
}
pub(super) fn owner_inbox_row(row: &c::InboxEntry, book: &Phrasebook, out: &mut Text) {
    inbox_row(row, book, None, out);
}
fn inbox_row(row: &c::InboxEntry, book: &Phrasebook, wall: Option<skein_lib::Wall>, out: &mut Text) {
    let key = row.card_key();
    object(key, out);
    if let Some(wall) = wall {
        super::document::waits::inbox_when(row, wall, out);
    }
    if let c::ObjectKey::PersonTask(task) = key {
        out.put(b"\n  read: task show ");
        out.number(task);
    }
    out.put(b"\n");
    if let c::TaskLink::Live(chip) | c::TaskLink::Retained { chip, .. } = &row.task
        && let c::ChipPhase::Held { reason: c::HoldCategory::Budget, .. } = (&(chip.details.as_ref()).phase)
    {
        super::document::budget_hold_text(chip.task, book, out);
    }
}
fn object(key: c::ObjectKey, out: &mut Text) {
    match key {
        c::ObjectKey::Task(task) => {
            out.number(task);
            out.put(b" \xc2\xb7 task");
        }
        c::ObjectKey::Proposal(proposal) => {
            super::document::settings::proposal_text(proposal, out);
            out.put(b" \xc2\xb7 proposal");
        }
        c::ObjectKey::Escalation(task) => {
            out.number(task);
            out.put(b" \xc2\xb7 escalation");
        }
        c::ObjectKey::Words { task, message } => {
            out.number(task);
            out.put(b" \xc2\xb7 words ");
            out.number(message);
        }
        c::ObjectKey::Question { task, message } => {
            out.number(task);
            out.put(b" \xc2\xb7 question ");
            out.number(message);
        }
        c::ObjectKey::PersonTask(task) => {
            out.number(task);
            out.put(b" \xc2\xb7 person task");
        }
        c::ObjectKey::Result(task) => {
            out.number(task);
            out.put(b" \xc2\xb7 result");
        }
        c::ObjectKey::Note { project, note } => {
            out.number(note);
            out.put(b" \xc2\xb7 note of project ");
            out.number(u64::from(project));
        }
    }
}

fn question(reading: &Reading, key: (u64, u64), out: &mut Text) {
    let Some(Some(question)) = reading.questions.get(&key) else { return };
    let cut = question.words.cut || question.words.bytes().len() > out.room();
    out.words(question.words.bytes());
    if cut {
        out.put(b" (cut)");
    }
    out.put(b"\n");
    if cut {
        out.put(b"read whole: ");
        out.put(reading.command_prefix);
        out.put(b"task activity ");
        out.number(question.task.task);
        out.put(b"\n");
    }
    out.put(b"answer: ");
    out.put(reading.command_prefix);
    out.put(b"task answer ");
    out.number(question.task.task);
    out.put(b" ");
    out.number(question.message);
    out.put(b" TEXT\n");
}
