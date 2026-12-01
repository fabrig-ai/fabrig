//! Copy the deployment's base charter words (temper/docs/design/domain/forge/temper-dir.md, 4.1).
use alloc::boxed::Box;
use jig_domain_contract::ops::REASON_NAMES;
use jig_domain_contract::settings::{Charter, CharterFacts, CharterPart, Overlay};
use skein_lib::{List, Map};
use temper_charter_set::{WritePart, copy_charter, without_overlay};

type Files = Map<Box<[u8]>, Box<[u8]>>;

/// The deployment's configured charters before the root receives settings facts.
#[must_use]
pub fn configured(charters: &[Charter]) -> Files {
    let mut files = Map::uncapped();
    for charter in charters {
        keep(&mut files, charter, None);
    }
    files
}

/// The base texts from the last settings facts, not a settings preview.
#[must_use]
pub fn snapshot(charters: &[CharterFacts]) -> Files {
    let mut files = Map::uncapped();
    for facts in charters {
        keep(&mut files, &facts.made, facts.overlay.as_deref());
    }
    files
}

fn keep(files: &mut Files, charter: &Charter, overlay: Option<&Overlay>) {
    if let Some(name) = &charter.name
        && let Some(file) = words(charter, overlay)
    {
        let _earlier = files.insert(name.clone(), file).expect("bounded deployment charters");
    }
}

fn words(charter: &Charter, overlay: Option<&Overlay>) -> Option<Box<[u8]>> {
    let instructions = charter.policy.instructions.as_ref();
    let parts = charter.parts.as_ref();
    if let Some(overlay) = overlay {
        copy(without_overlay(instructions, &overlay.instructions)?, parts.strip_suffix(overlay.parts.as_ref())?)
    } else {
        copy(instructions, parts)
    }
}

#[expect(clippy::disallowed_methods, reason = "the charter file form takes UTF-8 words and reason names")]
fn copy(instructions: &[u8], parts: &[CharterPart]) -> Option<Box<[u8]>> {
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
