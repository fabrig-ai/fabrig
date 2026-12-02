//! Copy the deployment's base charter words (temper/docs/design/domain/forge/temper-dir.md, 4.1).
use alloc::boxed::Box;
use jig_domain_contract::ops::REASON_NAMES;
use jig_domain_contract::settings::CharterPart;
use skein_lib::List;
use temper_charter_set::{WritePart, copy_charter};

/// Render a charter's base words in the same file form as `charter copy`.
#[must_use]
#[expect(clippy::disallowed_methods, reason = "the charter file form takes UTF-8 words and reason names")]
pub fn copy(instructions: &[u8], parts: &[CharterPart]) -> Option<Box<[u8]>> {
    let count = u32::try_from(parts.len()).expect("bounded charter parts");
    let mut reasons = List::with_capacity(count);
    for part in parts {
        if part.on.is_empty() || !part.on.is_known() {
            return None;
        }
        let mut selected = List::uncapped();
        for (index, name) in REASON_NAMES.iter().enumerate() {
            if part.on.0 & (1u32 << u32::try_from(index).expect("reason bit")) != 0 {
                selected
                    .push(core::str::from_utf8(name).expect("jig's reason names are ASCII"))
                    .expect("bounded reasons");
            }
        }
        reasons.push(selected).expect("one reason list per part");
    }
    let mut writing = List::with_capacity(count);
    for (part, selected) in parts.iter().zip(&reasons) {
        writing
            .push(WritePart { reasons: selected.as_slice(), text: core::str::from_utf8(&part.instructions).ok()? })
            .expect("one write part per charter part");
    }
    copy_charter(core::str::from_utf8(instructions).ok()?, writing.as_slice()).ok()
}
