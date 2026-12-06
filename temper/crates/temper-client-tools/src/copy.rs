//! The joined copy and documents sections of `task show` (temper/docs/design/domain/copies/README.md, 6).
use crate::jig::render::{TaskDetails, Text};
use jig_client::{Family, Readable, Readout, Watchable, contract as c};
use skein_json::writer::Encoder;
use skein_lib::Reader;
use temper_client_domain_forge::readout::{
    copy_json, copy_text, documents_json, documents_text, files_json, files_text,
};
use temper_client_protocol_wire::{self as wire, v1 as w};
use w::Record;

pub(super) fn read(project: u32, task: u64) -> Readable {
    let bytes = wire::reading(&w::Reading { read: w::Read::TaskDetails(w::TaskDetailsRead { task }) });
    Readable::Family {
        scope: c::Scope::Project(project),
        window: c::Window { rows: 1, after: None },
        record: Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes },
    }
}

pub(super) fn watch(task: u64) -> Watchable {
    let bytes = wire::watching(&w::Watching { watch: w::Watch::Copy(w::CopySubject { task }) });
    Watchable::Family {
        scope: c::Scope::Deployment,
        window: c::Window { rows: 1, after: None },
        record: Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes },
    }
}

pub(super) fn offered(record: &Family) -> bool {
    let Some(copy) = watched_copy(record) else { return false };
    copy.offer.is_some() || !copy.offers.is_empty()
}

fn watched_copy(record: &Family) -> Option<w::CopyAnswer> {
    if record.family != wire::FORGE || record.version != wire::CLIENT_VERSION {
        return None;
    }
    wire::decode_copy_answer(&record.bytes, &w::CEILINGS)
}

fn read_details(page: &Readout) -> Option<w::TaskDetailsAnswer> {
    let Readout::Family { family: wire::FORGE, record: Some(record) } = page else { return None };
    let mut reader = Reader::new(record);
    let answer = w::TaskDetailsAnswer::decode(&w::CEILINGS, &mut reader).ok()?;
    reader.is_empty().then_some(answer)
}

pub(super) fn present(page: &Readout) -> Option<bool> {
    Some(read_details(page)?.copy.is_some())
}

// The copy chat's recipe and conversation flags remain after its work record goes.
// See temper/docs/design/domain/copies/README.md, 6.
pub(super) fn recorded_chat(task: &c::Task) -> bool {
    task.flags.conversation && task.flags.ended_by == c::EndedBy::Result && task.recipe.as_deref() == Some(b"chat")
}

pub(super) fn text(details: TaskDetails<'_>, out: &mut Text) {
    match details {
        TaskDetails::Read(page) => {
            let Some(details) = read_details(page) else { return };
            if let Some(copy) = &details.copy {
                copy_text(copy, out);
            }
            documents_text(details.documents.as_ref(), out);
            if let Some(copy) = &details.copy {
                files_text(copy, out);
            }
        }
        TaskDetails::Watched(record) => {
            if let Some(copy) = watched_copy(record) {
                copy_text(&copy, out);
                files_text(&copy, out);
            }
        }
    }
}

pub(super) fn json(details: TaskDetails<'_>, out: &mut Encoder) {
    match details {
        TaskDetails::Read(page) => {
            let Some(details) = read_details(page) else { return };
            if let Some(copy) = &details.copy {
                copy_json(copy, out);
            }
            documents_json(details.documents.as_ref(), out);
            if let Some(copy) = &details.copy {
                files_json(copy, out);
            }
        }
        TaskDetails::Watched(record) => {
            if let Some(copy) = watched_copy(record) {
                copy_json(&copy, out);
                files_json(&copy, out);
            }
        }
    }
}
