//! Structure and codec of kind 12 (temper/docs/design/domain/forge/follows.md, 2).
use super::{Bounds, Follow, Refusal, within};
use crate::generated::client_wire::{follow_to_domain, follow_to_record};
use temper_client_protocol_wire::v1 as w;
use w::Record;

pub(super) fn judge(value: &Follow, bounds: &Bounds) -> Result<(), Refusal> {
    if !within(value.source.paths.len(), bounds.follow_paths) {
        return Err(Refusal::FollowPaths);
    }
    for path in &value.source.paths {
        if path.is_empty() || !within(path.len(), 256) || path.first() == Some(&b'/') || path.last() == Some(&b'/') {
            return Err(Refusal::FollowPath);
        }
        for pair in path.windows(2) {
            if pair == b"//" {
                return Err(Refusal::FollowPath);
            }
        }
    }
    if !within(value.source.branch.len(), bounds.name_bytes) || !within(value.target.branch.len(), bounds.name_bytes) {
        return Err(Refusal::FollowBranch);
    }
    if let Some(way) = &value.way
        && (way.is_empty() || !within(way.len(), 32) || !skein_lib::bytes::is_utf8(way))
    {
        return Err(Refusal::FollowWay);
    }
    for member in [&value.check.workflow, &value.check.artifact] {
        if member.is_empty() || !within(member.len(), 256) {
            return Err(Refusal::FollowCheck);
        }
    }
    Ok(())
}

/// The kind's wire record, shared by its entrances and store's matching record.
#[must_use]
pub fn follow_record(value: &Follow) -> Option<w::Follow> {
    let record = follow_to_record(value).ok()?;
    record.measure(&w::CEILINGS).ok()?;
    Some(record)
}

/// Move a decoded kind 12 into the domain, leaving judgement to its owner.
#[must_use]
pub fn follow_from(value: w::Follow) -> Follow {
    follow_to_domain(value)
}
