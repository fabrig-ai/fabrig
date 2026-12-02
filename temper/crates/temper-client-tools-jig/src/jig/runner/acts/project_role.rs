//! Set or remove one holding in the whole roster (temper/docs/design/client/ctl/tools-acts.md, 1).
use super::{Failed, Prepared, Request};
use crate::jig::{
    call::{Call, Value, number, value},
    render::{Text, outcome::ActRead},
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
    let party = number(call, 1).expect("party argument");
    let role = role(call);
    if role.is_none() {
        check_removal(project, party)?;
    }
    let mut holdings = List::with_capacity(HOLDINGS);
    let mut found = false;
    for member in &project.members {
        let role = if member.party == party {
            found = true;
            let Some(role) = role else { continue };
            role
        } else {
            member.role
        };
        if holdings.push(c::Holding { party: member.party, role }).is_err() {
            return Err(TOO_MANY);
        }
    }
    if !found
        && let Some(role) = role
        && holdings.push(c::Holding { party, role }).is_err()
    {
        return Err(TOO_MANY);
    }
    let ask = c::Ask::SetRoles { project: project.number, holdings };
    Ok((Request::Act { ask, phase: None, read: Some(ActRead::ProjectRole { party, role }) }, None))
}

fn check_removal(project: &c::Project, party: u64) -> Result<(), Failed> {
    let mut held = None;
    let mut another_owner = false;
    for member in &project.members {
        if member.party == party {
            held = Some(member.role);
        } else if member.role == c::HeldRole::Owner {
            another_owner = true;
        }
    }
    let Some(held) = held else {
        return Err(removal_refusal(party, project.number, b" holds no role in project ", b""));
    };
    if held == c::HeldRole::Owner && !another_owner {
        return Err(removal_refusal(
            party,
            project.number,
            b" is project ",
            b"'s only owner; make another party owner first",
        ));
    }
    Ok(())
}

fn removal_refusal(party: u64, project: u32, between: &[u8], after: &[u8]) -> Failed {
    let mut measure = Text::measure();
    refusal_text(party, project, between, after, &mut measure);
    let mut out = Text::writing_exact(measure);
    refusal_text(party, project, between, after, &mut out);
    Failed::RefusedDetail(out.finish())
}

fn refusal_text(party: u64, project: u32, between: &[u8], after: &[u8], out: &mut Text) {
    out.put(b"project role: party ");
    out.number(party);
    out.put(between);
    out.number(u64::from(project));
    out.put(after);
}

fn role(call: &Call) -> Option<c::HeldRole> {
    let Some(Value::Word(word)) = value(call, 2) else { unreachable!("role argument") };
    match word {
        0 => Some(c::HeldRole::Owner),
        1 => Some(c::HeldRole::Maintainer),
        2 => Some(c::HeldRole::Member),
        3 => Some(c::HeldRole::Observer),
        4 => None,
        _ => unreachable!("parsed project role"),
    }
}
