//! The fixed task query and the task owner's whole lines.
use super::{documents, facts, w};
use crate::Limits;
use crate::generated::client;
use jig_client_domain::contract as c;
use skein_lib::Wall;

pub(super) fn flags(value: &w::TaskFlags) -> c::TaskFlags {
    client::task_flags_to_domain(value.clone())
}
pub(super) fn waits(value: &w::WaitsOn) -> c::WaitsOn {
    client::waits_on_to_domain(value.clone())
}
pub fn line(value: &w::TaskLine, limits: &Limits) -> Result<c::TaskLine, w::Problem> {
    line_from_record(value.clone(), limits)
}

pub(crate) fn line_from_record(value: w::TaskLine, limits: &Limits) -> Result<c::TaskLine, w::Problem> {
    Ok(c::TaskLine {
        parts: row_parts(value.parts)?,
        summary_only: value.summary_only,
        work: value.work,
        recipe: value.recipe,
        recipes: work_recipes(value.recipes),
        chip: documents::chip_fields(&value.chip, limits)?,
        project: value.project,
        requester: facts::requester(&value.requester),
        tracked: value.tracked,
        label: value.label,
        flags: flags(&value.flags),
        changed: Wall::from_nanos(value.changed),
        last_activity: Wall::from_nanos(value.last_activity),
        ended_at: match value.ended_at {
            None => None,
            Some(v) => Some(Wall::from_nanos(v)),
        },
        budget: facts::budget(&value.budget),
        waits_on: waits(&value.waits_on),
        wait: super::waits::first(value.wait, limits)?,
        nearest: super::waits::nearest(value.nearest),
        phases: documents::phase_counts_fields(&value.phases),
        delegates_done: value.delegates_done,
        delegates_total: value.delegates_total,
        closer: value.closer,
        ordinary_delegates: match value.ordinary_delegates {
            Some(counts) => client::ordinary_delegates_to_domain(counts),
            None => c::OrdinaryDelegates {
                done: value.delegates_done,
                total: value.delegates_total,
                ..c::OrdinaryDelegates::ZERO
            },
        },
        held_below: value.held_below,
        conversation: match &value.conversation {
            None => None,
            Some(v) => Some(client::conversation_read_to_domain(v.clone())),
        },
    })
}

pub(super) fn work_recipes(recipes: Option<w::WorkRecipes>) -> Option<c::WorkRecipes> {
    match recipes {
        Some(recipes) => Some(client::work_recipes_to_domain(recipes)),
        None => None,
    }
}

fn row_parts(value: skein_lib::List<w::RowPart>) -> Result<skein_lib::List<c::RowPart>, w::Problem> {
    let mut parts = skein_lib::List::with_capacity(value.len());
    for part in value.into_boxed() {
        let part = super::client::row_part_to_domain(part)?;
        parts.push(part).expect("same part count");
    }
    Ok(parts)
}

/// Contextual checks happen before a decoded answer or delivery leaves the link.
pub(crate) fn check_rows(
    rows: &skein_lib::List<c::TaskLine>,
    asks: &skein_lib::List<c::PartAsk>,
) -> Result<(), super::Undecodable> {
    for row in rows {
        check_parts(&row.parts, asks)?;
    }
    Ok(())
}

pub(crate) fn check_parts(
    parts: &skein_lib::List<c::RowPart>,
    asks: &skein_lib::List<c::PartAsk>,
) -> Result<(), super::Undecodable> {
    if parts.len() != asks.len() {
        return Err(super::Undecodable::Malformed);
    }
    for (part, ask) in parts.iter().zip(asks.iter()) {
        match part {
            c::RowPart::Value(value) => {
                if value.family != ask.owner || value.version != ask.version {
                    return Err(super::Undecodable::Malformed);
                }
            }
            c::RowPart::Nothing | c::RowPart::Unknown | c::RowPart::Failed(_) | c::RowPart::NotServed(_) => (),
        }
    }
    Ok(())
}
