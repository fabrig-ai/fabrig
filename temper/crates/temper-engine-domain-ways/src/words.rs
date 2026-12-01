//! Agent card words (temper/docs/design/domain/forge/change/branch-path.md).
use alloc::boxed::Box;
use skein_lib::bytes;

/// The named tool families, followed by the charter's merge boundary.
#[must_use]
#[expect(clippy::fn_params_excessive_bools, reason = "the contract names five independent tool-family flags")]
pub fn can(inspect: bool, modify: bool, shell: bool, agents: bool, settings: bool) -> Box<[u8]> {
    capabilities(inspect, modify, shell, agents, settings, b"change and push its branch")
}

/// The same capability words for an agent working in a copy rather than on a branch.
#[must_use]
#[expect(clippy::fn_params_excessive_bools, reason = "the contract names five independent tool-family flags")]
pub fn chat_can(inspect: bool, modify: bool, shell: bool, agents: bool, settings: bool) -> Box<[u8]> {
    capabilities(inspect, modify, shell, agents, settings, b"change its copy")
}

#[expect(clippy::fn_params_excessive_bools, reason = "the contract names five independent tool-family flags")]
fn capabilities(inspect: bool, modify: bool, shell: bool, agents: bool, settings: bool, change: &[u8]) -> Box<[u8]> {
    let mut parts = skein_lib::List::with_capacity(9); // Four families and the boundary, with separators.
    for (held, words) in [
        (inspect, b"read the code and the forge".as_slice()),
        (modify, change),
        (shell, b"run commands"),
        (agents, b"start sub-agents"),
    ] {
        if held {
            parts.push(words).expect("one phrase per family");
            parts.push(b"; ").expect("one separator per family");
        }
    }
    if parts.is_empty() {
        return if settings {
            b"read temper's records and the forge; propose settings; never change anything".as_slice().into()
        } else {
            b"read the facts in its task; never merge".as_slice().into()
        };
    }
    parts.push(b"never merge").expect("room for the boundary");
    bytes::concat(parts.as_slice())
}

/// Keep `value` whole within `bound`, otherwise cut at the last word's end with "…".
/// With no space in reach, cut at a character's end; invalid UTF-8 or a bound below three gives nothing.
#[must_use]
pub fn cut_on_word(value: &[u8], bound: usize) -> Box<[u8]> {
    let marker = "…".as_bytes();
    if bound < marker.len() || !bytes::is_utf8(value) {
        return Box::default();
    }
    if value.len() <= bound {
        return value.into();
    }
    let room = bound.checked_sub(marker.len()).expect("marker fits bound");
    let mut word_end = None;
    let mut trimmed_end = 0;
    for (at, byte) in value.iter().enumerate() {
        if at > room {
            break;
        }
        if *byte == b' ' {
            word_end = Some(trimmed_end);
        } else {
            trimmed_end = at.checked_add(1).expect("character within input");
        }
    }
    let prefix = match word_end {
        Some(end) => value.get(..end).expect("word within input"),
        None => bytes::utf8_prefix(value, room),
    };
    bytes::concat(&[prefix, marker])
}

/// When a role runs and what it does, cut on a word within the card's `WHO` bound.
#[must_use]
pub fn role_who(when: &[u8], does: &[u8]) -> Box<[u8]> {
    use crate::WHO;
    if does.is_empty() || when.len() >= WHO.saturating_sub(b": ".len()) {
        return cut_on_word(when, WHO);
    }
    let room = WHO.saturating_sub(when.len()).saturating_sub(b": ".len());
    bytes::concat(&[when, b": ", &cut_on_word(does, room)])
}

/// Through the first ". " or ".\n", trimmed, then cut on a word within `bound`.
#[must_use]
pub fn first_sentence(instructions: &[u8], bound: usize) -> Box<[u8]> {
    let mut sentence = instructions;
    for (at, pair) in instructions.windows(2).enumerate() {
        if pair == b". " || pair == b".\n" {
            let end = at.checked_add(1).expect("full stop within input");
            sentence = instructions.get(..end).expect("sentence prefix");
            break;
        }
    }
    cut_on_word(sentence.trim_ascii(), bound)
}

/// An agent stop with no readable instructions still describes its actor.
pub(crate) const AGENT_LINE: &[u8] = b"An agent does this part of the work.";

/// The unquoted "Asked to", folded onto one line for the card.
#[must_use]
pub fn line_from_asked(asked: &[u8]) -> Box<[u8]> {
    let asked = cut_on_word(asked.trim_ascii(), asked_room());
    if asked.is_empty() {
        return AGENT_LINE.into();
    }
    if !asked.contains(&b'\n') && !asked.contains(&b'\r') {
        return asked;
    }
    let mut words = skein_lib::List::with_capacity(u32::try_from(asked.len()).expect("quoted sentence bound"));
    let mut after_break = false;
    for &byte in &asked {
        if byte == b'\r' || byte == b'\n' {
            after_break = true;
            continue;
        }
        if after_break && byte != b' ' && words.as_slice().last() != Some(&b' ') {
            words.push(b' ').expect("replaces a line break");
        }
        after_break = false;
        words.push(byte).expect("fits the unquoted sentence");
    }
    words.into_boxed()
}

/// Room inside the curly quotes of an agent's "Asked to".
#[must_use]
pub const fn asked_room() -> usize {
    crate::ASKED.saturating_sub("“”".len())
}

/// The first sentence of charter instructions, as a card line.
#[must_use]
pub fn instruction_line(instructions: &[u8]) -> Box<[u8]> {
    line_from_asked(&first_sentence(instructions, asked_room()))
}
