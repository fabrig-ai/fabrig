//! A standing task's Now, gathered before its notes index and placed whole
//! after its task (`jig/docs/design/domain/tasks/standing.md`, section 6).

use super::{Call, calls::call_decision};
use crate::{
    CallKey, CallPart, Core, Limits, Output,
    routing::{NoteRoute, Work},
    runs::preparation::{NoteBrief, TextKind, TextRoom},
};
use alloc::boxed::Box;
use jig_domain_brief as brief;
use jig_domain_notes as notes;
use jig_domain_tasks as tasks;
use skein_lib::{Decimal, Env, List, Queue, bytes, length::len_u64};

pub(crate) fn clear(core: &mut Core, task: u64) {
    core.preparation.clear_text(TextKind::Now, task);
}

fn scope(core: &Core, task: u64) -> Option<notes::Scope> {
    let context = core.preparation.context(task)?;
    if context.ended_by != tasks::EndedBy::Standing {
        return None;
    }
    Some(notes::Scope::Goal { project: context.project, goal: task })
}

#[derive(Debug, Hash)]
pub(crate) struct Write {
    pub(crate) entry: notes::New,
    pub(crate) headline: Option<Box<[u8]>>,
    pub(crate) change: Change,
    pub(crate) records: Box<[u64]>,
}

#[derive(Debug, Hash)]
pub(crate) enum Change {
    Whole { recalled: Option<u32> },
    Lines { recalled: u32, range: notes::LineRange },
}

pub(crate) fn write(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    out: &mut Queue<Output>,
    call: Call,
    write: Write,
) {
    let new = match write.change {
        Change::Whole { recalled } => recalled.is_none(),
        Change::Lines { .. } => false,
    };
    if new && write.entry.name != 0 {
        refuse(core, out, call, notes::Refusal::Exists);
    } else if !new && write.entry.name == 0 {
        refuse(core, out, call, notes::Refusal::Missing);
    } else if let Some(headline) = &write.headline
        && !valid_headline(headline)
    {
        refuse(core, out, call, notes::Refusal::Headline);
    } else if !candidate(core, call.key.task, &write.entry) {
        checked(core, env, work, out, call, write, false);
    } else if !notes::valid_new(&write.entry, &env.limits.notes) {
        refuse(core, out, call, notes::new_refusal(&write.entry, &env.limits.notes));
    } else if core.notes.holds(&write.entry.scope) && !core.notes.busy() {
        check_index(core, env, work, out, call, write);
    } else {
        let scope = write.entry.scope.clone();
        let owner = core.begin_note_route(NoteRoute::CheckNow { to: call.to, key: call.key, write: Box::new(write) });
        work.push(Work::Notes(notes::Event::Index { owner, scopes: List::from_boxed(Box::new([scope])), most: 0 }));
    }
}

fn candidate(core: &Core, task: u64, entry: &notes::New) -> bool {
    let Some(row) = core.tasks.task(task) else { return false };
    row.flags.ended_by == tasks::EndedBy::Standing
        && entry.scope == (notes::Scope::Goal { project: row.project, goal: task })
        && entry.description.as_ref() == b"now"
}

#[expect(clippy::disallowed_methods, reason = "the headline rule counts Unicode scalars even for typed calls")]
fn valid_headline(headline: &[u8]) -> bool {
    // A Unicode scalar takes at most four bytes. Stop before scanning oversized input.
    const MOST_BYTES: u32 = tasks::NOW_HEADLINE * 4;
    if headline.len() > skein_lib::length::usize_of(MOST_BYTES) {
        return false;
    }
    let Ok(text) = core::str::from_utf8(headline) else { return false };
    let mut count = 0;
    let mut words = false;
    for ch in text.chars() {
        if let '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}' = ch {
            return false;
        }
        count = u32::checked_add(count, 1).expect("bounded headline bytes");
        words |= !ch.is_whitespace();
    }
    words && count <= tasks::NOW_HEADLINE
}

pub(crate) fn check_index(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    out: &mut Queue<Output>,
    call: Call,
    write: Write,
) {
    if !core.current_proof(call.key.task, call.key.attempt) {
        core.calls.release_pending_call(call.key);
        return;
    }
    let is_now = match core.notes.first_described(&write.entry.scope, b"now") {
        None => true,
        // A new name follows all existing names; a revision can become the first.
        Some(name) => write.entry.name != 0 && write.entry.name <= name,
    };
    checked(core, env, work, out, call, write, is_now);
}

fn checked(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    out: &mut Queue<Output>,
    call: Call,
    write: Write,
    is_now: bool,
) {
    let Write { mut entry, headline, change, records } = write;
    if headline.is_some() != is_now {
        refuse(core, out, call, notes::Refusal::Headline);
        return;
    }
    if let Change::Whole { .. } = change
        && let Some(headline) = &headline
    {
        let separator: &[u8] = if entry.body.is_empty() { b"" } else { b"\n" };
        let size = entry.body.len().saturating_add(separator.len()).saturating_add(headline.len());
        let bound = env.limits.notes.body_bytes;
        if size > skein_lib::length::usize_of(bound) {
            refuse(
                core,
                out,
                call,
                notes::Refusal::PastBound { bytes: u32::try_from(size).unwrap_or(u32::MAX), bound },
            );
            return;
        }
        entry.body = bytes::concat(&[headline, separator, &entry.body]);
    }
    if entry.name == 0 {
        let Some(name) = crate::fresh(&mut core.counters, crate::Family::Message) else {
            refuse(core, out, call, notes::Refusal::Full);
            return;
        };
        entry.name = name;
    }
    entry.author = notes::Author::Task { task: call.key.task, attempt: call.key.attempt };
    let owner = core.begin_note_route(NoteRoute::Call { to: call.to, key: call.key, records, is_now });
    let event = match change {
        Change::Whole { recalled } => notes::Event::Write { owner, entry, recalled },
        Change::Lines { recalled, range } => {
            notes::Event::WriteLines { owner, entry, recalled, range, first_line: headline }
        }
    };
    work.push(Work::Notes(event));
}

fn refuse(core: &mut Core, out: &mut Queue<Output>, call: Call, why: notes::Refusal) {
    call_decision(core, out, call.to, call.key, CallPart::NoteRefused(why));
}

pub(crate) fn first_line(body: &[u8]) -> Box<[u8]> {
    let end = bytes::line_end(body).unwrap_or(body.len());
    let line = body.get(..end).expect("line end within body");
    Box::from(bytes::utf8_prefix(line, skein_lib::length::usize_of(tasks::NOW_LINE)))
}

pub(crate) fn written(work: &mut Queue<Work>, key: CallKey, line: Box<[u8]>) {
    work.push(Work::Tasks(tasks::Event::NowWritten { task: key.task, attempt: key.attempt, line }));
}

fn current(core: &Core, task: u64) -> bool {
    match core.preparation.context(task) {
        Some(context) => super::parts::preparation_current(core, context) && scope(core, task).is_some(),
        None => false,
    }
}

pub(crate) fn gather(core: &mut Core, work: &mut Queue<Work>, task: u64) -> bool {
    let Some(scope) = scope(core, task) else { return false };
    match core.preparation.gather_room(TextKind::Now, task) {
        TextRoom::Retained => return false,
        TextRoom::Full => {
            fail(work, task, brief::GatherFate::Capacity, b"no room for the index");
            return true;
        }
        TextRoom::Available => {}
    }
    let mut scopes = List::with_capacity(1);
    scopes.push(scope).expect("one task scope");
    let owner = core.begin_note_route(NoteRoute::Now { task });
    work.push(Work::Notes(notes::Event::Index { owner, scopes, most: 0 }));
    true
}

pub(crate) fn indexed(core: &mut Core, work: &mut Queue<Work>, task: u64) {
    if !current(core, task) {
        return;
    }
    let scope = scope(core, task).expect("standing task is preparing");
    let first = core.notes.first_described(&scope, b"now");
    match first {
        Some(name) => {
            let owner = core.begin_note_route(NoteRoute::Now { task });
            work.push(Work::Notes(notes::Event::Recall { owner, by: notes::Recall::Name { name }, page: 0 }));
        }
        None => {
            retain(core, work, task, render(None, 0, core.preparation.context(task).expect("preparing task").numbers));
        }
    }
}

pub(crate) fn recalled(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    task: u64,
    entries: List<notes::Entry>,
    more: bool,
) {
    if !current(core, task) {
        return;
    }
    if entries.len() == 1
        && !more
        && let Some(entry) = entries.get(0)
        && Some(entry.scope.clone()) == scope(core, task)
        && entry.description.as_ref() == b"now"
    {
        retain(
            core,
            work,
            task,
            render(
                Some(entry),
                env.limits.brief_core_budgets.now,
                core.preparation.context(task).expect("preparing task").numbers,
            ),
        );
    } else {
        fail(work, task, brief::GatherFate::Permanent, b"the note could not be read");
    }
}

fn retain(core: &mut Core, work: &mut Queue<Work>, task: u64, text: Box<[u8]>) {
    if core.preparation.retain_text(TextKind::Now, task, text) {
        work.push(Work::StartBrief { task });
    } else {
        fail(work, task, brief::GatherFate::Capacity, b"no room for the note");
    }
}

pub(crate) fn plan(
    core: &Core,
    limits: &Limits,
    work: &mut Queue<Work>,
    task: u64,
    wanted: &mut List<brief::Planned>,
) -> bool {
    if scope(core, task).is_none() {
        return true;
    }
    let Some(text) = text(core, task) else {
        fail(work, task, brief::GatherFate::Permanent, b"the note could not be read");
        return false;
    };
    // The body has its own bound; keep the title, instruction and overflow line too.
    let size = u32::try_from(text.len()).expect("bounded Now text");
    let position = wanted.len();
    if wanted
        .push(brief::Planned::Core { kind: brief::Core::Now, text, limit: size, priority: 0, required: true })
        .is_ok()
        && let Some(plan) = brief::plan(wanted.as_slice(), limits.brief.brief_bytes)
    {
        for placed in &plan.order {
            if placed.index == position && placed.size == size {
                return true;
            }
        }
    }
    fail(work, task, brief::GatherFate::Permanent, b"does not fit the brief's budget");
    false
}

pub(crate) fn refused(core: &mut Core, work: &mut Queue<Work>, task: u64, why: notes::Refusal) {
    clear(core, task);
    if !current(core, task) {
        return;
    }
    match why {
        notes::Refusal::Busy => {
            if core.notes.busy() {
                assert!(core.preparation.wait_for_notes(task, NoteBrief::Operation), "bounded waiting briefs");
            } else {
                super::results::clear(core, task);
                core.preparation.discard_attempt(task);
                core.preparation.discard_context(task);
                core.runs.discard_results(task);
                core.discard_transcript(task);
                assert!(core.preparation.wait_for_notes(task, NoteBrief::Activation), "bounded deferred briefs");
                work.push(Work::Tasks(tasks::Event::PreparationWaiting { task }));
            }
        }
        notes::Refusal::Full => fail(work, task, brief::GatherFate::Capacity, b"no room for the note"),
        notes::Refusal::Oversized
        | notes::Refusal::Exists
        | notes::Refusal::Missing
        | notes::Refusal::Moved { .. }
        | notes::Refusal::PastEnd { .. }
        | notes::Refusal::PastBound { .. }
        | notes::Refusal::RevisionExhausted
        | notes::Refusal::Headline => {
            fail(work, task, brief::GatherFate::Permanent, b"the note could not be read");
        }
    }
}

fn fail(work: &mut Queue<Work>, task: u64, fate: brief::GatherFate, words: &'static [u8]) {
    work.push(Work::PreparationFailed {
        task,
        failure: brief::GatherFailure { fate, section: b"now", words: Box::from(words) },
    });
}

fn render(entry: Option<&notes::Entry>, bound: u32, numbers: tasks::Numbers) -> Box<[u8]> {
    let spent = numbers.spent.checked_add(numbers.spent_below).expect("bounded period spend");
    let period = bytes::concat(&[
        b"This period: spent ",
        Decimal::of(spent).as_bytes(),
        b" of ",
        Decimal::of(numbers.budget).as_bytes(),
        b".\n",
    ]);
    let instruction = b"Write your Now in your own task's goal scope, described `now`, before you park.\n";
    let Some(entry) = entry else {
        return bytes::concat(&[b"None written yet.\n", &period, instruction]);
    };
    let name = Decimal::of(entry.name);
    let revision = Decimal::of(u64::from(entry.revision));
    let changed = Decimal::of(entry.changed.as_nanos());
    let title = bytes::concat(&[
        b"Note ",
        name.as_bytes(),
        b", revision ",
        revision.as_bytes(),
        b", written at ",
        changed.as_bytes(),
        b" ns since Unix epoch.\n",
    ]);
    let body = bytes::utf8_prefix(&entry.body, skein_lib::length::usize_of(bound));
    let marker = if body.len() < entry.body.len() {
        bytes::concat(&[
            b"\n[Now: ",
            Decimal::of(len_u64(entry.body.len())).as_bytes(),
            b" bytes of ",
            Decimal::of(u64::from(bound)).as_bytes(),
            b"; shorten it to the bound.]\n",
        ])
    } else {
        Box::default()
    };
    bytes::concat(&[&title, &period, instruction, b"\n", body, &marker])
}

pub(crate) fn text(core: &Core, task: u64) -> Option<Box<[u8]>> {
    scope(core, task)?;
    core.preparation.text(TextKind::Now, task)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn period_figures_follow_the_title_with_or_without_a_now() {
        let numbers = tasks::Numbers { budget: 10_000, spent: 1200, spent_below: 34, reserved: 100 };
        let entry = notes::Entry {
            name: 20,
            scope: notes::Scope::Goal { project: 1, goal: 1 },
            description: b"now".as_slice().into(),
            body: b"Watching".as_slice().into(),
            references: List::with_capacity(0),
            author: notes::Author::Task { task: 1, attempt: 3 },
            revision: 2,
            changed: skein_lib::Wall::EPOCH,
        };
        for (entry, title) in [
            (Some(&entry), b"Note 20, revision 2, written at 0 ns since Unix epoch.\n".as_slice()),
            (None, b"None written yet.\n".as_slice()),
        ] {
            let rendered = render(entry, 100, numbers);
            let expected = bytes::concat(&[title, b"This period: spent 1234 of 10000.\n"]);
            assert!(rendered.starts_with(&expected));
        }
    }
}
