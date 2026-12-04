//! Own-scope dial and project-scoped writes (temper/docs/design/client/forge/records.md, 6).
use super::{Limits, family, wire_limits};
use jig_client::{Ask, Family, Watchable, contract as c};
use temper_client_protocol_wire::v1::Record;
use temper_client_protocol_wire::{self as wire, v1 as w};

#[must_use]
pub fn watch(limits: &Limits) -> Option<Watchable> {
    let record = w::Watching { watch: w::Watch::Dial };
    Some(Watchable::Family {
        scope: c::Scope::Own,
        window: c::Window { rows: 0, after: None },
        record: Family {
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            bytes: record.encode(&wire_limits(limits)?).ok()?,
        },
    })
}

#[must_use]
pub fn document(record: &Family, limits: &Limits) -> Option<w::Dials> {
    if record.family != wire::FORGE || record.version != wire::CLIENT_VERSION {
        return None;
    }
    wire::decode_dials(&record.bytes, &wire_limits(limits)?)
}

#[must_use]
pub fn set(project: u32, position: w::ReachDial, limits: &Limits) -> Option<Ask> {
    family::scoped_request(c::Scope::Project(project), w::Request::SetDial(w::SetDial { project, position }), limits)
}
