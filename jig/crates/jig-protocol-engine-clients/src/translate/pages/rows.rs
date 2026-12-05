//! Bounded owner page pieces (protocol/client/wire.md, 1).
use super::super::{owner, pieces, task, w};
use crate::generated::client as mapped;
use alloc::boxed::Box;
use jig_client_protocol_wire::Record as _;
use jig_domain_core_vocabulary::documents as d;
use jig_domain_core_vocabulary::tasks as t;
use skein_lib::{List, Writer};

fn charge(size: u32, measure: u32, bound: u32, path: w::Path) -> Result<u32, w::Problem> {
    let invalid = w::Problem { path, reason: skein_codec::Reason::Bound };
    let size = size.checked_add(4).ok_or(invalid)?.checked_add(measure).ok_or(invalid)?;
    if size > bound {
        return Err(invalid);
    }
    Ok(size)
}
pub(super) fn activity_size(
    rows: &List<w::DecodedActivityLine>,
    bound: u32,
    limits: &w::Limits,
) -> Result<u32, w::Problem> {
    let mut size = 0;
    for row in rows {
        size = charge(size, row.measure(limits)?, bound, w::paths::ACTIVITY_PAGE_ROWS)?;
    }
    Ok(size)
}

pub(super) fn activity_pieces(rows: &List<w::DecodedActivityLine>, size: u32, limits: &w::Limits) -> Box<[u8]> {
    let mut out = Writer::new(skein_lib::length::usize_of(size));
    for row in rows {
        let measure = row.measure(limits).expect("ordinary row measured, optional bytes fit");
        out.put(&measure.to_be_bytes()).expect("priced piece prefix");
        row.write(limits, &mut out).expect("measured row");
    }
    out.finish()
}
pub(super) fn history_pieces(
    rows: &List<w::HistoryRow>,
    bound: u32,
    path: w::Path,
    limits: &w::Limits,
) -> Result<Box<[u8]>, w::Problem> {
    let mut size = 0;
    for row in rows {
        size = charge(size, row.measure(limits)?, bound, path)?;
    }
    let mut encoded = List::with_capacity(rows.len());
    for row in rows {
        let mut out = Writer::new(skein_lib::length::usize_of(row.measure(limits)?));
        row.write(limits, &mut out).or(Err(w::Problem { path, reason: skein_codec::Reason::Bound }))?;
        encoded.push(out.finish()).expect("selected rows fit");
    }
    pieces(&encoded, bound, path)
}
pub(super) fn inbox_pieces(
    rows: &List<w::InboxEntry>,
    bound: u32,
    path: w::Path,
    limits: &w::Limits,
) -> Result<Box<[u8]>, w::Problem> {
    let mut size = 0;
    for row in rows {
        size = charge(size, row.measure(limits)?, bound, path)?;
    }
    let mut encoded = List::with_capacity(rows.len());
    for row in rows {
        let mut out = Writer::new(skein_lib::length::usize_of(row.measure(limits)?));
        row.write(limits, &mut out).or(Err(w::Problem { path, reason: skein_codec::Reason::Bound }))?;
        encoded.push(out.finish()).expect("selected rows fit");
    }
    pieces(&encoded, bound, path)
}
pub(super) fn ended_pieces(
    rows: &List<w::EndedDelegate>,
    bound: u32,
    path: w::Path,
    limits: &w::Limits,
) -> Result<Box<[u8]>, w::Problem> {
    let mut size = 0;
    for row in rows {
        size = charge(size, row.measure(limits)?, bound, path)?;
    }
    let mut encoded = List::with_capacity(rows.len());
    for row in rows {
        let mut out = Writer::new(skein_lib::length::usize_of(row.measure(limits)?));
        row.write(limits, &mut out).or(Err(w::Problem { path, reason: skein_codec::Reason::Bound }))?;
        encoded.push(out.finish()).expect("selected rows fit");
    }
    pieces(&encoded, bound, path)
}
pub(super) fn note_pieces(
    rows: &List<w::Note>,
    bound: u32,
    path: w::Path,
    limits: &w::Limits,
) -> Result<Box<[u8]>, w::Problem> {
    let mut size = 0;
    for row in rows {
        size = charge(size, row.measure(limits)?, bound, path)?;
    }
    let mut encoded = List::with_capacity(rows.len());
    for row in rows {
        let mut out = Writer::new(skein_lib::length::usize_of(row.measure(limits)?));
        row.write(limits, &mut out).or(Err(w::Problem { path, reason: skein_codec::Reason::Bound }))?;
        encoded.push(out.finish()).expect("selected rows fit");
    }
    pieces(&encoded, bound, path)
}
pub(super) fn funding(value: &t::FundingRecord) -> w::FundingRecord {
    mapped::funding_record_to_record(value)
}
pub(super) fn note(models: &[crate::Model], value: &d::Note, limits: &w::Limits) -> Result<w::Note, w::Problem> {
    let scope = match &value.scope {
        d::NoteLocation::Party { party } => w::NoteScope::Party(w::NoteScopeParty { party: *party }),
        d::NoteLocation::Deployment => w::NoteScope::Deployment,
        d::NoteLocation::Project(value) => w::NoteScope::Project(w::NoteScopeProject { value: *value }),
        d::NoteLocation::Goal { project, task } => {
            w::NoteScope::Task(w::NoteScopeTask { project: *project, task: *task })
        }
        d::NoteLocation::Resources { project, scope } => w::NoteScope::Resource(w::NoteScopeResource {
            project: *project,
            connector: scope.connector,
            pattern: owner::pattern(&scope.segments, &scope.last),
        }),
    };
    if value.tasks.capacity() > limits.note_tasks.min(w::CEILINGS.note_tasks) {
        return Err(w::Problem { path: w::paths::NOTE_TASKS, reason: skein_codec::Reason::Bound });
    }
    let mut tasks = List::with_capacity(value.tasks.capacity());
    for value in &value.tasks {
        tasks.push(*value).expect("selected references fit");
    }
    Ok(w::Note {
        number: value.number,
        revision: w::Revision { value: u64::from(value.revision) },
        scope,
        description: owner::text(&value.description),
        body: owner::text(&value.body),
        writer: mapped::note_author_to_record(&value.writer),
        tasks,
        changed: match value.changed {
            Some(value) => Some(value.as_nanos()),
            None => None,
        },
        acts: task::offered(models, &value.acts, limits, limits.note_acts, w::paths::NOTE_ACTS)?,
        cut: value.cut,
    })
}
