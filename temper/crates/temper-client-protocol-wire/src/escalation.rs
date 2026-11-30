//! Admission for a finding escalation (temper/docs/design/domain/escalations.md, 2).
use crate::v1::{self, Record, paths};
use skein_codec::Reason;

/// Check the act before sending, with the same member bounds as admission.
/// # Errors
/// Returns the path of the first rejected member.
pub fn check_escalation(number: u32, act: &v1::Escalate, limits: &v1::Limits) -> Result<(), v1::Problem> {
    act.measure(limits)?;
    if let Some(path) = malformed(number, act) {
        return Err(path.problem(Reason::Malformed));
    }
    Ok(())
}

// The codec has already checked byte lengths and list maxima on a received request.
pub(super) fn malformed(number: u32, act: &v1::Escalate) -> Option<v1::Path> {
    if number == 0 {
        return Some(paths::ESCALATE_MORE);
    }
    for (index, &next) in act.more.iter().enumerate() {
        let previous = act.more.as_slice().get(..index).expect("earlier findings");
        if next == 0 || next == number || previous.contains(&next) {
            return Some(paths::ESCALATE_MORE);
        }
    }
    if !words(&act.question) {
        return Some(paths::ESCALATE_QUESTION);
    }
    if act.choices.len() < 2 {
        return Some(paths::ESCALATE_CHOICES);
    }
    for choice in &act.choices {
        if !words(choice) {
            return Some(paths::ESCALATE_CHOICES);
        }
    }
    if reserved(&act.context) {
        return Some(paths::ESCALATE_CONTEXT);
    }
    if !words(&act.noun) {
        return Some(paths::ESCALATE_NOUN);
    }
    if !act.phrase.is_empty() && !words(&act.phrase) {
        return Some(paths::ESCALATE_PHRASE);
    }
    if let Some(repair) = act.repair
        && u32::from(repair) >= act.choices.len()
    {
        return Some(paths::ESCALATE_REPAIR);
    }
    None
}

fn reserved(context: &[u8]) -> bool {
    let mut start = true;
    for (at, &byte) in context.iter().enumerate() {
        if start {
            let line = context.get(at..).expect("context offset");
            if line.starts_with(b"Saw: ")
                || line.starts_with(b"Choice: ")
                || line.starts_with(b"Findings: ")
                || line.starts_with(b"Group: ")
            {
                return true;
            }
        }
        start = byte == b'\n';
    }
    false
}

#[expect(
    clippy::disallowed_methods,
    reason = "escalation words admit UTF-8 without control characters at the boundary"
)]
fn words(bytes: &[u8]) -> bool {
    let Ok(text) = core::str::from_utf8(bytes) else { return false };
    for character in text.chars() {
        if character.is_control() {
            return false;
        }
    }
    !bytes.is_empty()
}
