//! Set one holding in the project read's whole roster (temper/docs/design/client/ctl/tools-acts.md, 1).
use super::{Failed, Prepared, Request};
use crate::jig::{
    call::{Call, Value, number, value},
    render::outcome::ActRead,
};
use jig_client::{Readout, contract as c};
use skein_lib::List;

// SetRoles.holdings in client-v45; Project.members can be larger.
const HOLDINGS: u32 = 32;
const TOO_MANY: Failed = Failed::Refused(b"project role: a roster can have at most 32 holdings");
pub(super) const UNKNOWN: Failed = Failed::Refused(b"project role: unknown project");

pub(super) fn request(call: &Call, page: &Readout) -> Option<Prepared> {
    match page {
        Readout::Jig(c::ReadResult::Value(c::ReadValue::Project(project))) => Some(set(call, project)),
        Readout::Jig(c::ReadResult::None(c::ReadNone::Unknown | c::ReadNone::Gone)) => Some(Err(UNKNOWN)),
        Readout::Jig(c::ReadResult::None(c::ReadNone::Refused)) => {
            Some(Err(Failed::Refused(b"project role: project not visible")))
        }
        Readout::Jig(_) | Readout::Family { .. } | Readout::Limit | Readout::NotServed { .. } => None,
    }
}

fn set(call: &Call, project: &c::Project) -> Prepared {
    // The document's cut flag includes lost members; never send a partial roster.
    if project.cut {
        return Err(Failed::Refused(b"project role: the project read is cut; cannot set its whole roster"));
    }
    let holding = c::Holding { party: number(call, 1).expect("party argument"), role: role(call) };
    let mut holdings = List::with_capacity(HOLDINGS);
    let mut found = false;
    for member in &project.members {
        let role = if member.party == holding.party {
            found = true;
            holding.role
        } else {
            member.role
        };
        if holdings.push(c::Holding { party: member.party, role }).is_err() {
            return Err(TOO_MANY);
        }
    }
    if !found && holdings.push(holding).is_err() {
        return Err(TOO_MANY);
    }
    let ask = c::Ask::SetRoles { project: project.number, holdings };
    Ok((Request::Act { ask, phase: None, read: Some(ActRead::ProjectRole(holding)) }, None))
}

fn role(call: &Call) -> c::HeldRole {
    let Some(Value::Word(word)) = value(call, 2) else { unreachable!("role argument") };
    match word {
        0 => c::HeldRole::Owner,
        1 => c::HeldRole::Maintainer,
        2 => c::HeldRole::Member,
        3 => c::HeldRole::Observer,
        _ => unreachable!("parsed project role"),
    }
}
