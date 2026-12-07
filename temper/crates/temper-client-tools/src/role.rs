//! Standing roles' file names and revision come from findings (temper/docs/design/client/forge/records.md, 7).
use crate::jig::{
    render::{self, RoleFiles},
    rows,
    runner::reads::{ROLE_FILES_SLOT, Reading},
};
use jig_client::{Readout, Watchable, contract as c};
use skein_lib::Map;
use temper_client_protocol_wire::{self as wire, v1 as w};

fn project(reading: &Reading) -> Option<u32> {
    let Readout::Jig(c::ReadResult::Value(value)) = reading.pages.get(&1)? else { return None };
    match reading.called.call.tool {
        rows::ROLE_LIST_AT => {
            let c::ReadValue::Tasks(_) = value else { return None };
            reading.project
        }
        rows::ROLE_SHOW_AT => {
            let (task, _) = render::read_task(value)?;
            Some(task.project)
        }
        _ => None,
    }
}

pub(crate) fn next(reading: &Reading) -> Option<(u32, Watchable)> {
    if reading.pages.contains_key(&ROLE_FILES_SLOT) || reading.documents.contains_key(&ROLE_FILES_SLOT) {
        return None;
    }
    Some((ROLE_FILES_SLOT, crate::finding::subject(project(reading)?, None, false)))
}

pub(crate) fn files(reading: &Reading) -> Result<Option<RoleFiles>, &'static [u8]> {
    const UNREAD: &[u8] = b"role files could not be read";
    let Some(Readout::Family { family: wire::FORGE, record: Some(bytes) }) = reading.pages.get(&ROLE_FILES_SLOT) else {
        return Err(UNREAD);
    };
    let doc = wire::decode_findings(bytes, &w::CEILINGS).ok_or(UNREAD)?;
    if Some(doc.project) != project(reading) {
        return Err(b"unexpected findings project");
    }
    let Some(held) = doc.roles_from else { return Ok(None) };
    let mut names = Map::with_capacity(held.roles.len());
    for role in held.roles.into_boxed() {
        let prior = names.insert(role.task, role.name).expect("one name per row fits");
        if prior.is_some() {
            return Err(b"multiple role files for one task");
        }
    }
    Ok(Some(RoleFiles { directory: b".temper/roles/", commit: held.revision.commit, names }))
}
