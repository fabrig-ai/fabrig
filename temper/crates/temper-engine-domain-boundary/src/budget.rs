//! Count owned transcript bodies and completed brief text (domain/root.md, 4.1).
use crate::{Assignment, BriefBody, BriefSection, Record, Write};
use alloc::boxed::Box;

#[must_use]
pub fn turn_bytes(write: &Write) -> u64 {
    match write {
        Write::Save(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Part(part)))) => {
            skein_lib::len_u64(part.body.len())
        }
        Write::Save(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Turn(turn)))) => {
            skein_lib::len_u64(turn.transcript.len())
        }
        Write::Output { record, .. } => record.part.owned_bytes(),
        Write::Save(_)
        | Write::Erase(_)
        | Write::DropTranscript { .. }
        | Write::DropHistory { .. }
        | Write::Wires
        | Write::Opening(_)
        | Write::CopySettingsRevision(_) => 0,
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
    section_bytes(&assignment.sections)
        .checked_add(transcript_bytes(&assignment.transcript, &assignment.parts))
        .expect("assignment transcript and section bytes fit u64")
}

#[must_use]
pub fn transcript_bytes(transcript: &[Box<[u8]>], parts: &[jig_domain_link::KeptPart]) -> u64 {
    let mut bytes = 0_u64;
    for part in parts {
        bytes = bytes.checked_add(skein_lib::len_u64(part.body.len())).expect("assignment part bytes fit u64");
    }
    for body in transcript {
        bytes =
            bytes.checked_add(skein_lib::len_u64(body.len())).expect("assignment transcript and section bytes fit u64");
    }
    bytes
}
