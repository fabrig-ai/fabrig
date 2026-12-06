//! One read per exchange with opaque cursor bytes (protocol/client/README.md, 4).
use super::{Undecodable, documents, objects, output, pages};
use crate::Limits;
use crate::generated::client;
use alloc::boxed::Box;
use jig_client_domain::Readable;
use jig_client_domain::contract as c;
use jig_client_protocol_wire as w;
use jig_client_protocol_wire::Record as _;
use jig_client_protocol_wire::VERSION;
use skein_lib::{Reader, Writer, length::len_u64};

#[must_use]
#[expect(clippy::manual_map, reason = "step code makes optional translations explicit without function values")]
pub fn read(read: &c::Read) -> w::Read {
    match read {
        c::Read::Activity { task, before, thinking: _ } => {
            w::Read::Activity(w::ReadActivity { task: *task, before: cursor(before.as_ref()) })
        }
        c::Read::ActivityBeside { task, position, side, thinking: _ } => {
            w::Read::ActivityBeside(w::ReadActivityBeside {
                task: *task,
                position: *position,
                side: client::activity_side_to_record(side),
            })
        }
        c::Read::Tasks { query, live, ended } => w::Read::Tasks(w::ReadTasks {
            query: client::task_query_to_record(query),
            live: cursor(live.as_ref()),
            ended: cursor(ended.as_ref()),
        }),
        c::Read::Me => w::Read::Me,
        c::Read::Task { task } => w::Read::Task(w::ReadTask { task: *task }),
        c::Read::Proposal { proposal } => {
            w::Read::Proposal(w::ReadProposal { proposal: client::proposal_key_to_record(proposal) })
        }
        c::Read::Escalation { task } => w::Read::Escalation(w::ReadEscalation { task: *task }),
        c::Read::Question { task, message } => w::Read::Question(w::ReadQuestion { task: *task, message: *message }),
        c::Read::PersonTask { task } => w::Read::PersonTask(w::ReadPersonTask { task: *task }),
        c::Read::Result { task } => w::Read::Result(w::ReadResult { task: *task }),
        c::Read::Ended { task, after } => w::Read::Ended(w::ReadEnded { task: *task, after: cursor(after.as_ref()) }),
        c::Read::Timeline { task, after } => w::Read::Timeline(w::ReadTimeline {
            task: *task,
            after: match after {
                Some(value) => Some(w::Cursor { value: value.clone() }),
                None => None,
            },
        }),
        c::Read::History { task, subtree, after } => {
            w::Read::History(w::ReadHistory { task: *task, subtree: *subtree, after: cursor(after.as_ref()) })
        }
        c::Read::Inbox { group, project, kind, goal, after } => w::Read::Inbox(w::ReadInbox {
            group: client::inbox_read_group_to_record(group),
            project: *project,
            kind: match kind {
                Some(kind) => Some(client::inbox_group_to_record(kind)),
                None => None,
            },
            goal: *goal,
            after: cursor(after.as_ref()),
        }),
        c::Read::Spend { project, after } => {
            w::Read::Spend(w::ReadSpend { project: *project, after: cursor(after.as_ref()) })
        }
        c::Read::Project { project } => w::Read::Project(w::ReadProject { project: *project }),
        c::Read::Notes { scope, description, after } => w::Read::Notes(w::ReadNotes {
            scope: super::client::note_scope_to_record(scope),
            description: match description {
                Some(text) => Some(super::client::client_text_to_record(text)),
                None => None,
            },
            after: cursor(after.as_ref()),
        }),
        c::Read::Deployment => w::Read::Deployment,
        c::Read::Turn { task, attempt, turn } => {
            w::Read::Turn(w::ReadTurn { task: *task, attempt: *attempt, turn: *turn })
        }
        c::Read::Settings => w::Read::Settings,
        c::Read::Setting(held) => w::Read::Setting(client::read_setting_to_record(held)),
        c::Read::Revision(held) => w::Read::Revision(client::read_revision_to_record(held)),
        c::Read::Revisions(held) => w::Read::Revisions(client::read_revisions_to_record(held)),
        c::Read::TaskText { task, field, from } => w::Read::TaskText(w::ReadTaskText {
            task: *task,
            field: client::task_text_field_to_record(field),
            from: *from,
        }),
        c::Read::Waits { project, kind, party, due, after } => w::Read::Waits(w::ReadWaits {
            project: *project,
            kind: match kind {
                Some(kind) => Some(client::wait_kind_to_record(kind)),
                None => None,
            },
            party: *party,
            due: *due,
            after: cursor(after.as_ref()),
        }),
        c::Read::Words { task, message } => w::Read::Words(w::ReadWords { task: *task, message: *message }),
        c::Read::Processes { task, after } => {
            w::Read::Processes(w::ReadProcesses { task: *task, after: cursor(after.as_ref()) })
        }
        c::Read::Output { task, attempt, process, from } => w::Read::Output(w::ReadOutput {
            task: *task,
            attempt: *attempt,
            process: *process,
            from: client::output_from_to_record(from),
        }),
    }
}
#[expect(clippy::manual_map, reason = "step code translates the cursor without a function value")]
fn cursor(cursor: Option<&c::Cursor>) -> Option<w::Cursor> {
    match cursor {
        Some(value) => Some(super::client::cursor_to_record(value)),
        None => None,
    }
}

/// The read exchange's owner envelope; family records remain opaque.
pub fn owned(value: Readable, limits: &w::Limits) -> Result<w::Owned, w::Problem> {
    let (owner, version, record) = match value {
        Readable::Jig(value) => {
            let value = read(&value);
            let mut writer = Writer::new(skein_lib::length::usize_of(value.measure(limits)?));
            value.write(limits, &mut writer).expect("measured read");
            (w::Owner::Jig, VERSION, writer.finish())
        }
        Readable::Family { scope, window, record: value } => {
            let owner = w::Family { number: value.family };
            (w::Owner::Family(owner), value.version, super::envelope::record(scope, window, value, limits)?)
        }
    };
    Ok(w::Owned { owner, version, record })
}
#[must_use]
pub fn none(value: &w::ReadNone) -> c::ReadNone {
    client::read_none_to_domain(value.clone())
}

/// Decodes a whole discriminated document against the original client limits.
pub fn value(bytes: &[u8], limits: &Limits) -> Result<c::ReadValue, Undecodable> {
    value_selected(bytes, limits, false)
}

pub(crate) fn value_selected(bytes: &[u8], limits: &Limits, thinking: bool) -> Result<c::ReadValue, Undecodable> {
    if len_u64(bytes.len()) > limits.client().document_bytes {
        return Err(Undecodable::TooLarge);
    }
    let record = match w::ReadValue::decode(limits.receiving(), &mut Reader::new(bytes)) {
        Ok(record) => record,
        Err(problem) => return Err(super::classify(problem)),
    };
    Ok(match record {
        w::ReadValue::Settings(v) => {
            c::ReadValue::Settings(Box::new(match client::settings_document_to_domain(v, limits) {
                Ok(value) => value,
                Err(problem) => return Err(super::classify(problem)),
            }))
        }
        w::ReadValue::Setting(v) => {
            c::ReadValue::Setting(Box::new(match super::settings::restore_setting_document(&v, limits) {
                Ok(value) => value,
                Err(problem) => return Err(super::classify(problem)),
            }))
        }
        w::ReadValue::Revision(v) => {
            c::ReadValue::Revision(Box::new(match client::read_revision_answer_to_domain(v, limits) {
                Ok(value) => value.value,
                Err(problem) => return Err(super::classify(problem)),
            }))
        }
        w::ReadValue::Revisions(v) => c::ReadValue::Revisions(Box::new(client::revisions_page_to_domain(v))),
        w::ReadValue::Project(record) => c::ReadValue::Project(Box::new(documents::project(record, limits)?)),
        w::ReadValue::Ended(record) => c::ReadValue::Ended(Box::new(objects::ended(*record, limits)?)),
        w::ReadValue::Tasks(record) => c::ReadValue::Tasks(Box::new(pages::task_page(record, limits)?)),
        w::ReadValue::Waits(record) => match super::waits::page(record, limits) {
            Ok(page) => c::ReadValue::Waits(Box::new(page)),
            Err(problem) => return Err(super::classify(problem)),
        },
        w::ReadValue::Turn(record) => c::ReadValue::Turn(Box::new(super::turn::archive(record, limits)?)),
        w::ReadValue::TaskText(record) => c::ReadValue::TaskText(Box::new(task_text(record, limits)?)),
        w::ReadValue::Me(record) => c::ReadValue::Me(Box::new(documents::frame(record, limits)?)),
        w::ReadValue::Task(record) => c::ReadValue::Task(Box::new(documents::task(record, limits)?)),
        w::ReadValue::Proposal(record) => c::ReadValue::Proposal(Box::new(objects::proposal(record, limits)?)),
        w::ReadValue::Escalation(record) => c::ReadValue::Escalation(Box::new(objects::escalation(record, limits)?)),
        w::ReadValue::Words(record) => match super::client::words_to_domain(record, limits) {
            Ok(value) => c::ReadValue::Words(Box::new(value)),
            Err(problem) => return Err(super::classify(problem)),
        },
        w::ReadValue::Question(record) => c::ReadValue::Question(Box::new(objects::question(record, limits)?)),
        w::ReadValue::PersonTask(record) => c::ReadValue::PersonTask(Box::new(objects::person_task(record, limits)?)),
        w::ReadValue::Result(record) => c::ReadValue::Result(Box::new(objects::result(record, limits)?)),
        w::ReadValue::EndedPage(record) => c::ReadValue::EndedPage(Box::new(pages::ended_page(record, limits)?)),
        w::ReadValue::Timeline(record) => {
            let next = match record.next {
                Some(next) => Some(next.value),
                None => None,
            };
            let mut events = skein_lib::List::with_capacity(record.events.len());
            for event in record.events.into_boxed() {
                let event = match client::timeline_event_to_domain(event, limits) {
                    Ok(event) => event,
                    Err(problem) => return Err(super::classify(problem)),
                };
                events.push(event).expect("wire's counted history");
            }
            c::ReadValue::Timeline(Box::new(c::TimelinePage { events, next }))
        }
        w::ReadValue::History(record) => c::ReadValue::History(Box::new(pages::history_page(record, limits)?)),
        w::ReadValue::Processes(record) => match output::processes(record, limits) {
            Ok(page) => c::ReadValue::Processes(Box::new(page)),
            Err(problem) => return Err(super::classify(problem)),
        },
        w::ReadValue::Output(record) => match output::page(record, limits) {
            Ok(page) => c::ReadValue::Output(Box::new(page)),
            Err(problem) => return Err(super::classify(problem)),
        },
        w::ReadValue::Activity(record) => {
            c::ReadValue::Activity(Box::new(pages::activity_page_selected(record, limits, thinking)?))
        }
        w::ReadValue::Inbox(record) => c::ReadValue::Inbox(Box::new(pages::inbox_page(record, limits)?)),
        w::ReadValue::Spend(record) => c::ReadValue::Spend(Box::new(pages::spend_page(record, limits)?)),
        w::ReadValue::Notes(record) => c::ReadValue::Notes(Box::new(pages::note_page(record, limits)?)),
        w::ReadValue::Deployment(record) => c::ReadValue::Deployment(Box::new(documents::deployment(record, limits)?)),
    })
}

fn task_text(value: w::TaskText, limits: &Limits) -> Result<c::TaskText, Undecodable> {
    let Ok(text) = c::Text::new(value.words, limits.receiving().task_text_words) else {
        return Err(Undecodable::TooLarge);
    };
    let end = value.from.checked_add(len_u64(text.bytes().len())).ok_or(Undecodable::Malformed)?;
    let next = if end < value.total { Some(end) } else { None };
    if end > value.total || value.next != next || (value.next.is_some() && text.bytes().is_empty()) {
        return Err(Undecodable::Malformed);
    }
    Ok(c::TaskText {
        task: value.task,
        field: client::task_text_field_to_domain(value.field),
        from: value.from,
        total: value.total,
        next: value.next,
        text,
    })
}
