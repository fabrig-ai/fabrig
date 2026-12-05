//! Party note edits and run note requests translated through the notes child
//! (`domain/engine/vocabulary.md`, section 1.4; `domain/people/acts.md`, section 1).

use crate::engine::application;
use crate::engine::host::Assemble;
use crate::engine::{Peer, Request};
use crate::runs::preparation::NoteBrief;
use crate::{
    CallPart, Core, Key, Limits, Output, Record, RoutedCall, Write,
    engine::store,
    reads::Answer,
    routing::{
        NoteRoute, Work,
        flight::Flight,
        party::dispatch::{Party, Routed},
        refusals::note_person_refusal,
        run::{Call, calls::call_decision, now},
    },
};
use alloc::boxed::Box;
use jig_domain_authority as authority;
use jig_domain_notes as notes;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Env, Id, List, Queue, ReplyTo, Token};

pub(crate) mod charter;

pub(crate) fn route_notes(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    event: notes::Event,
) -> Queue<Output> {
    let mut child = Queue::uncapped();
    crate::routing::step::step_notes(core, env, event, &mut child);
    tag_notes(core, env, work, child)
}

pub(crate) fn loaded(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    owner: Token,
    result: store::Answer,
) -> Queue<Output> {
    if core.notes.erasing_charter() {
        return charter::lines_loaded(core, env, work, owner, result);
    }
    let event = page(owner, result, &env.limits.notes).unwrap_or(notes::Event::LoadFailed { owner });
    route_notes(core, env, work, event)
}

fn page(owner: Token, result: store::Answer, limits: &notes::Limits) -> Option<notes::Event> {
    let store::Answer::Rows(store::Rows::Records { records, more }) = result else { return None };
    let count = u32::try_from(records.len()).ok()?;
    if count > limits.load_rows || (count == 0 && more) {
        return None;
    }
    let mut rows = List::with_capacity(count);
    for record in records {
        let Record::Notes(record) = record else { return None };
        let valid = match &record {
            notes::Record::Entry(entry) => notes::valid_entry(entry, limits),
            notes::Record::Line(line) => notes::valid_line(line, limits),
        };
        if !valid {
            return None;
        }
        rows.push(record).expect("one note per record");
    }
    Some(notes::Event::Loaded { owner, rows: notes::Rows { records: rows }, more })
}

fn load(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    out: &mut Queue<Output>,
    owner: Token,
    range: notes::Range,
) {
    if core.loads.room(&env.limits) {
        out.push(core.loads.notes(owner, range));
    } else if !core.stopping() && (core.notes.erasing_charter() || preparation_page(core, owner)) {
        // Local load pressure is not a store refusal. Keep the notes operation
        // while this page takes a turn with point reads.
        core.loads.wait_notes(owner, range);
    } else if let notes::Range::Project { .. } = range {
        // The child retries deletion on failure. Keep that one retry for the
        // next free slot, rather than feeding it failures in this decision.
        let mut child = Queue::uncapped();
        crate::routing::step::step_notes(core, env, notes::Event::LoadFailed { owner }, &mut child);
        let Some(notes::Request::Load { owner, range }) = child.pop() else {
            unreachable!("project deletion retries a failed page")
        };
        assert!(child.is_empty(), "one retry per failed page");
        if !core.stopping() {
            core.loads.retry_notes(owner, range);
        }
    } else {
        work.push(Work::Notes(notes::Event::LoadFailed { owner }));
    }
}

fn preparation_page(core: &Core, load: Token) -> bool {
    let Some(owner) = core.notes.read_owner(load) else { return false };
    let Some(Flight::Note(route)) = core.flights.get(Id::from_token(owner)) else { return false };
    match route {
        NoteRoute::Brief { .. } | NoteRoute::Preferences { .. } | NoteRoute::Now { .. } => true,
        NoteRoute::Call { .. }
        | NoteRoute::CheckNow { .. }
        | NoteRoute::Person { .. }
        | NoteRoute::Deletion { .. }
        | NoteRoute::AbandonedPreparation => false,
    }
}

pub(crate) fn person_note_scope(project: u32, scope: people::NoteScope) -> notes::Scope {
    match scope {
        people::NoteScope::Party { party } => notes::Scope::Party { party },
        people::NoteScope::Deployment => notes::Scope::Deployment,
        people::NoteScope::Project => notes::Scope::Project { project },
        people::NoteScope::Goal { goal } => notes::Scope::Goal { project, goal },
        people::NoteScope::Resources { connector, pattern } => {
            let mut segments = List::with_capacity(u32::try_from(pattern.segments.len()).expect("bounded pattern"));
            for segment in pattern.segments {
                segments.push(segment).expect("pattern segment room");
            }
            let last = match pattern.last {
                people::Last::Exact(value) => notes::Last::Exact(value),
                people::Last::Open(value) => notes::Last::Open(value),
            };
            notes::Scope::Resources {
                project,
                connector,
                pattern: notes::Pattern { segments: segments.into_boxed(), last },
            }
        }
    }
}

pub(crate) fn person_note_change(change: people::NoteChange) -> notes::Change {
    match change {
        people::NoteChange::Correct { description, body, references, recalled } => {
            let mut kept = List::with_capacity(u32::try_from(references.len()).expect("bounded references"));
            for reference in references {
                kept.push(reference).expect("reference room");
            }
            notes::Change::Correct { description, body, references: kept, recalled }
        }
        people::NoteChange::Delete { recalled } => notes::Change::Delete { recalled },
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "the child routes share one decision queue and retain distinct brief index refusals"
)]
pub(crate) fn tag_notes(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    mut child: Queue<notes::Request>,
) -> Queue<Output> {
    let mut out = Queue::uncapped();
    // A write emits its saved entry and then its acknowledgement in this batch.
    let mut first_line = None;
    for _ in 0..child.len() {
        match child.pop().expect("note output count") {
            notes::Request::CheckCharter { owner, charter, scopes } => {
                charter::check(core, env, work, &mut out, owner, charter, scopes);
            }
            notes::Request::CharterFinished { owner, erased, result } => {
                use application::EraseCharterNotesFailure as Failure;
                let result = match result {
                    Ok(()) => Ok(()),
                    Err(notes::CharterRefusal::Busy) => Err(Failure::Busy),
                    Err(notes::CharterRefusal::InvalidPage) => Err(Failure::InvalidPage),
                    Err(notes::CharterRefusal::LoadFailed) => unreachable!("load failures keep their store reason"),
                };
                charter::report(&mut out, owner, erased, result);
            }
            notes::Request::ProjectDropped { owner } => {
                crate::admission::deletion::notes_dropped(core, env, owner, &mut out);
            }
            notes::Request::Save { record } => {
                match &record {
                    notes::Record::Entry(entry) => {
                        if entry.description.as_ref() == b"now" {
                            first_line = Some(now::first_line(&entry.body));
                        }
                    }
                    notes::Record::Line(line) => crate::routing::view::part_marks::note(core, &line.scope),
                }
                out.push(Output::Port(Request::Write(Write::Save(Record::Notes(record)))));
            }
            notes::Request::Erase { key } => {
                if let notes::Key::Line { scope, .. } = &key {
                    crate::routing::view::part_marks::note(core, scope);
                }
                out.push(Output::Port(Request::Write(Write::Erase(Key::Notes(key)))));
            }
            notes::Request::Load { owner, range } => {
                load(core, env, work, &mut out, owner, range);
            }
            notes::Request::Written { owner, name, revision, change } => match core.flights.take_note(owner) {
                Some(NoteRoute::Call { to, key, records, is_now }) => {
                    if is_now {
                        now::written(work, key, first_line.take().expect("Now write emitted an entry"));
                    }
                    if !records.is_empty() {
                        let token = core
                            .flights
                            .fly_call(to.into_token(), RoutedCall::RecordNote { key, name, revision, change });
                        work.push(Work::Tasks(tasks::Event::RecordWords {
                            reply_to: ReplyTo::new(token),
                            task: key.task,
                            messages: records,
                        }));
                        continue;
                    }
                    call_decision(
                        core,
                        &mut out,
                        to,
                        key,
                        CallPart::NoteWritten {
                            name,
                            revision,
                            lines: change.lines,
                            added: change.added,
                            removed: change.removed,
                            first: change.first,
                            recorded: Box::new([]),
                            unknown: Box::new([]),
                        },
                    );
                }
                Some(NoteRoute::Person { request }) => {
                    work.push(Work::People(people::Event::Decided {
                        request,
                        outcome: people::Outcome::NoteEdited { name },
                    }));
                }
                Some(
                    NoteRoute::Brief { .. }
                    | NoteRoute::Preferences { .. }
                    | NoteRoute::Now { .. }
                    | NoteRoute::CheckNow { .. }
                    | NoteRoute::AbandonedPreparation
                    | NoteRoute::Deletion { .. },
                ) => {
                    unreachable!("note reads and project deletion cannot write an entry")
                }
                None => {}
            },
            notes::Request::Deleted { owner, name } => match core.flights.take_note(owner) {
                Some(NoteRoute::Person { request }) => {
                    work.push(Work::People(people::Event::Decided {
                        request,
                        outcome: people::Outcome::NoteEdited { name },
                    }));
                }
                Some(NoteRoute::Call { to, key, .. }) => {
                    call_decision(core, &mut out, to, key, CallPart::NoteDeleted { name });
                }
                Some(
                    NoteRoute::Brief { .. }
                    | NoteRoute::Preferences { .. }
                    | NoteRoute::Now { .. }
                    | NoteRoute::CheckNow { .. }
                    | NoteRoute::AbandonedPreparation
                    | NoteRoute::Deletion { .. },
                ) => {
                    unreachable!("note indexes and project deletion cannot delete one entry")
                }
                None => {}
            },
            notes::Request::Recalled { owner, entries, more } => match core.flights.take_note(owner) {
                Some(NoteRoute::Call { to, key, .. }) => {
                    let part = match recalled(core, key.task, entries, more) {
                        Some(Answer::Recalled { entries, more }) => CallPart::NoteRecalled { entries, more },
                        Some(answer) => unreachable!("recall produced a different read answer: {answer:?}"),
                        None => CallPart::ToolDenied {
                            answer: authority::Answer::Refuse,
                            findings: Box::new([authority::Finding::Scope { source: authority::Source::Task }]),
                        },
                    };
                    call_decision(core, &mut out, to, key, part);
                }
                Some(NoteRoute::Now { task }) => {
                    now::recalled(core, env, work, task, entries, more);
                }
                Some(
                    NoteRoute::Person { .. }
                    | NoteRoute::Brief { .. }
                    | NoteRoute::Preferences { .. }
                    | NoteRoute::CheckNow { .. }
                    | NoteRoute::Deletion { .. },
                ) => {
                    unreachable!("a run owns this recall")
                }
                Some(NoteRoute::AbandonedPreparation) => {}
                None => out.push(Output::Port(Request::Now(Peer::Application(application::Out::Recalled {
                    owner,
                    entries,
                    more,
                })))),
            },
            notes::Request::Indexed { owner, lines, more } => match core.flights.take_note(owner) {
                Some(NoteRoute::Brief { task }) => work.push(Work::BriefNotes { task, lines, more }),
                Some(NoteRoute::Preferences { task }) => {
                    append(crate::routing::run::preferences::indexed(core, env, work, task, lines, more), &mut out);
                }
                Some(NoteRoute::Now { task }) => now::indexed(core, work, task),
                Some(NoteRoute::CheckNow { to, key, write }) => {
                    now::check_index(core, env, work, &mut out, Call { to, key }, *write);
                }
                Some(NoteRoute::Call { .. } | NoteRoute::Person { .. } | NoteRoute::Deletion { .. }) => {
                    unreachable!("brief preparation owns note index")
                }
                Some(NoteRoute::AbandonedPreparation) => {}
                None => {
                    out.push(Output::Port(Request::Now(Peer::Application(application::Out::Indexed {
                        owner,
                        lines,
                        more,
                    }))));
                }
            },
            notes::Request::Refused { owner, why } => match core.flights.take_note(owner) {
                Some(NoteRoute::Call { to, key, .. } | NoteRoute::CheckNow { to, key, .. }) => match why {
                    notes::Refusal::Busy => {
                        core.calls.release_pending_call(key);
                        if core.current_proof(key.task, key.attempt) {
                            out.push(Output::Port(Request::Now(Peer::Hosting(Assemble::NoteBusy { to, key }))));
                        }
                    }
                    notes::Refusal::Oversized
                    | notes::Refusal::Full
                    | notes::Refusal::Exists
                    | notes::Refusal::Missing
                    | notes::Refusal::Moved { .. }
                    | notes::Refusal::PastEnd { .. }
                    | notes::Refusal::PastBound { .. }
                    | notes::Refusal::RevisionExhausted
                    | notes::Refusal::Headline => {
                        call_decision(core, &mut out, to, key, CallPart::NoteRefused(why));
                    }
                },
                Some(NoteRoute::Person { request }) => {
                    work.push(Work::People(people::Event::Decided { request, outcome: note_person_refusal(why) }));
                }
                Some(NoteRoute::Brief { task }) => match why {
                    notes::Refusal::Busy => {
                        if core.notes.busy() {
                            wait_for_notes(core, work, task, NoteBrief::Operation);
                        } else {
                            defer_brief(core, work, task);
                        }
                    }
                    notes::Refusal::Full => work.push(Work::PreparationFailed {
                        task,
                        failure: jig_domain_brief::GatherFailure {
                            fate: jig_domain_brief::GatherFate::Capacity,
                            section: b"notes",
                            words: Box::from(b"no room for the index".as_slice()),
                        },
                    }),
                    notes::Refusal::Oversized
                    | notes::Refusal::Exists
                    | notes::Refusal::Missing
                    | notes::Refusal::Moved { .. }
                    | notes::Refusal::PastEnd { .. }
                    | notes::Refusal::PastBound { .. }
                    | notes::Refusal::RevisionExhausted
                    | notes::Refusal::Headline => {
                        work.push(Work::PreparationFailed {
                            task,
                            failure: jig_domain_brief::GatherFailure {
                                fate: jig_domain_brief::GatherFate::Permanent,
                                section: b"notes",
                                words: Box::from(b"the index could not be read".as_slice()),
                            },
                        });
                    }
                },
                Some(NoteRoute::Preferences { task }) => {
                    append(crate::routing::run::preferences::refused(core, env, work, task, why), &mut out);
                }
                Some(NoteRoute::Now { task }) => now::refused(core, work, task, why),
                Some(NoteRoute::Deletion { project }) => crate::admission::deletion::notes_refused(core, project),
                Some(NoteRoute::AbandonedPreparation) => {}
                None => {
                    out.push(Output::Port(Request::Now(Peer::Application(application::Out::NotesRefused {
                        owner,
                        why,
                    }))));
                }
            },
        }
    }
    resume_brief(core, work);
    out
}

/// Only the preparation that asked for notes may use the answer. Keep the
/// route until the child answers, so that its terminal is consumed here.
pub(crate) fn abandon_preparation(core: &mut Core, task: u64) {
    core.preparation.cancel_note_wait(task);
    let mut owner = None;
    for (id, flight) in core.flights.iter() {
        if let Flight::Note(
            NoteRoute::Brief { task: preparing }
            | NoteRoute::Preferences { task: preparing }
            | NoteRoute::Now { task: preparing },
        ) = flight
            && *preparing == task
        {
            owner = Some(id);
            break;
        }
    }
    if let Some(owner) = owner {
        core.flights.abandon_preparation(owner);
    }
}

pub(crate) fn resume_brief(core: &mut Core, work: &mut Queue<Work>) {
    if !core.notes.busy()
        && !core.charter_notes.waiting()
        && let Some(task) = core.preparation.take_note_operation()
    {
        work.push(Work::StartBrief { task });
    }
}

fn defer_brief(core: &mut Core, work: &mut Queue<Work>, task: u64) {
    crate::routing::run::results::clear(core, task);
    core.preparation.discard_attempt(task);
    core.preparation.discard_context(task);
    core.runs.discard_results(task);
    core.discard_transcript(task);
    if wait_for_notes(core, work, task, NoteBrief::Activation) {
        work.push(Work::Tasks(tasks::Event::PreparationWaiting { task }));
    }
}

/// One wait per live task; a full table pauses as capacity
/// (`jig/docs/design/domain/engine/briefs.md`, 2.2).
pub(crate) fn wait_for_notes(core: &mut Core, work: &mut Queue<Work>, task: u64, wait: NoteBrief) -> bool {
    if core.preparation.wait_for_notes(task, wait) {
        return true;
    }
    work.push(Work::PreparationFailed {
        task,
        failure: jig_domain_brief::GatherFailure {
            fate: jig_domain_brief::GatherFate::Capacity,
            section: b"notes",
            words: Box::from(b"no room for the index".as_slice()),
        },
    });
    false
}

fn recalled(core: &Core, task: u64, entries: List<notes::Entry>, more: bool) -> Option<Answer> {
    for entry in &entries {
        if !core.note_readable(task, &entry.scope) {
            return None;
        }
    }
    Some(Answer::Recalled { entries: entries.into_boxed(), more })
}

pub(crate) fn edit_note_request(
    core: &mut Core,
    routed: &mut Routed,
    party: Party,
    name: u64,
    scope: Box<people::NoteScope>,
    change: people::NoteChange,
) {
    let Party { request, person, project, .. } = party;

    let act = match &change {
        people::NoteChange::Correct { .. } => crate::acts::Act::EditNote,
        people::NoteChange::Delete { .. } => crate::acts::Act::DeleteNote,
    };
    let allowed = match scope.as_ref() {
        people::NoteScope::Party { party: owner } => {
            project == people::DEPLOYMENT && crate::reads::party::scope_visible(core, person, *owner)
        }
        people::NoteScope::Deployment
        | people::NoteScope::Project
        | people::NoteScope::Goal { .. }
        | people::NoteScope::Resources { .. } => true,
    };
    let admission =
        if allowed { crate::acts::note(core, person, project, &scope, act) } else { Err(people::Refusal::Unknown) };
    if let Err(why) = admission {
        routed.work.push(Work::People(people::Event::Decided { request, outcome: people::Outcome::refused(why) }));
    } else {
        let owner = core.begin_note_route(NoteRoute::Person { request });
        let scope = person_note_scope(project, *scope);
        let change = person_note_change(change);
        routed.work.push(Work::Notes(notes::Event::Edit { owner, party: person, name, scope, change }));
    }
}

fn append(mut from: Queue<Output>, to: &mut Queue<Output>) {
    for _ in 0..from.len() {
        to.push(from.pop().expect("preference output count"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::core;
    use skein_lib::{Time, Token, Wall};

    #[test]
    fn an_unclaimed_index_answer_keeps_its_owner_and_payload() {
        let (mut core, limits) = core();
        let owner = Token::new(u64::MAX);
        let mut lines = List::with_capacity(1);
        lines
            .push(notes::Line {
                scope: notes::Scope::Goal { project: 1, goal: 41 },
                name: 7,
                description: b"now".as_slice().into(),
                revision: 2,
            })
            .expect("one line");
        let mut child = Queue::uncapped();
        child.push(notes::Request::Indexed { owner, lines: lines.clone(), more: 3 });
        let mut out =
            tag_notes(&mut core, &Env { now: Time::ZERO, wall: Wall::EPOCH, limits }, &mut Queue::uncapped(), child);
        let Some(Output::Port(Request::Now(answer))) = out.pop() else { panic!("root index answer") };
        let Peer::Application(application::Out::Indexed { owner: echoed, lines: got, more }) = answer else {
            panic!("index answer")
        };
        assert_eq!(echoed, owner);
        assert_eq!(got, lines);
        assert_eq!(more, 3);
        assert!(out.is_empty());
    }

    #[test]
    fn an_unclaimed_recall_answer_keeps_its_owner_and_payload() {
        let (mut core, limits) = core();
        let owner = Token::new(u64::MAX);
        let mut entries = List::with_capacity(1);
        entries
            .push(notes::Entry {
                scope: notes::Scope::Goal { project: 1, goal: 41 },
                name: 7,
                description: b"now".as_slice().into(),
                body: b"Repairing the test.".as_slice().into(),
                references: List::with_capacity(0),
                author: notes::Author::Task { task: 41, attempt: 1 },
                revision: 2,
                changed: Wall::from_nanos(5),
            })
            .expect("one entry");
        let mut child = Queue::uncapped();
        child.push(notes::Request::Recalled { owner, entries: entries.clone(), more: true });
        let mut out =
            tag_notes(&mut core, &Env { now: Time::ZERO, wall: Wall::EPOCH, limits }, &mut Queue::uncapped(), child);
        let Some(Output::Port(Request::Now(answer))) = out.pop() else { panic!("root recall answer") };
        let Peer::Application(application::Out::Recalled { owner: echoed, entries: got, more }) = answer else {
            panic!("recall answer")
        };
        assert_eq!(echoed, owner);
        assert_eq!(got, entries);
        assert!(more);
        assert!(out.is_empty());
    }
}
