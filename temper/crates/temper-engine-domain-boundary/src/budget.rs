//! Count owned transcript bodies and completed brief text (domain/root.md, 4.1).
use crate::{Assignment, BriefBody, BriefSection, Record, Write};
use jig_domain_hub_link::Payload;

#[must_use]
pub fn turn_bytes(write: &Write) -> u64 {
    if let Write::Save(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Part(part)))) = write {
        skein_lib::len_u64(part.body.len())
    } else if let Write::Save(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Turn(turn)))) =
        write
    {
        skein_lib::len_u64(turn.transcript.len())
    } else {
        0
    }
}

#[must_use]
pub fn payload_bytes(payload: &Payload) -> u64 {
    match payload {
        Payload::Turn { transcript, .. } => skein_lib::len_u64(transcript.len()),
        Payload::Part(part) => skein_lib::len_u64(part.body.len()),
        Payload::Busy | Payload::Answer { .. } | Payload::SettledCall(_) | Payload::InboxWord(_) => 0,
    }
}

#[must_use]
pub fn section_bytes(sections: &[BriefSection]) -> u64 {
    let mut bytes = 0_u64;
    for section in sections {
        if let crate::BriefKind::Forge(crate::ForgeBriefKind::Document(title)) = &section.kind {
            bytes = bytes.checked_add(skein_lib::len_u64(title.len())).expect("completed brief titles fit u64");
        }
        if let BriefBody::Text(text) = &section.body {
            bytes = bytes.checked_add(skein_lib::len_u64(text.len())).expect("completed brief text fits u64");
        }
    }
    bytes
}

#[must_use]
pub fn assignment_bytes(assignment: &Assignment) -> u64 {
    let mut bytes = section_bytes(&assignment.sections);
    for part in &assignment.parts {
        bytes = bytes.checked_add(skein_lib::len_u64(part.body.len())).expect("assignment part bytes fit u64");
    }
    for body in &assignment.transcript {
        bytes =
            bytes.checked_add(skein_lib::len_u64(body.len())).expect("assignment transcript and section bytes fit u64");
    }
    bytes
}
