//! Shared chat items (temper/docs/design/client/view-crates.md, 3.3).
use crate::words::{Word, Words};
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_ui::phrases::Hole;
use temper_client_domain::Domain;

/// The line under a composer past what one message holds (temper/docs/design/client/view.md, 4).
pub fn composer_over(b: &mut skein_ui::Builder, words: &Words, characters: u64) {
    use skein_ui::Role;
    if characters == 0 {
        return;
    }
    let line = if characters == 1 {
        words.say(Word::ComposerOverOne, &[])
    } else {
        words.say(Word::ComposerOver, &[Hole::Name(crate::words::grouped(characters))])
    };
    crate::cards::text(b, Role::Status, &line);
}

/// A chat's heading is at most this many characters, its ellipsis included.
pub(crate) const SHORT_TITLE: usize = 72;

/// A chat's heading shows its title's short form (client/pages/README.md, A chat's heading is short).
pub(crate) fn short_title(title: &[u8]) -> Box<[u8]> {
    let mut start = title.len();
    for (index, byte) in title.iter().enumerate() {
        if !title_space(*byte) {
            start = index;
            break;
        }
    }
    let title = title.get(start..).expect("start is within the title");
    let mut end = title.len();
    for (index, byte) in title.iter().enumerate() {
        if *byte == b'\n' {
            end = index;
            break;
        }
        let next = index.checked_add(1).expect("title offset fits");
        if b".!?".contains(byte)
            && match title.get(next) {
                Some(byte) => title_space(*byte),
                None => true,
            }
        {
            end = next;
            break;
        }
    }
    let words = title.get(..end).expect("sentence ends within the title");
    for byte in words.iter().rev() {
        if !title_space(*byte) {
            break;
        }
        end = end.checked_sub(1).expect("trailing byte is within the words");
    }
    let words = title.get(..end).expect("trimmed words are within the title");
    cut_title(words, SHORT_TITLE, true)
}

/// A task's row title includes its ellipsis within this bound (client/pages/shared-behaviour.md, 1).
pub const ROW_TITLE: usize = 80;

/// A task's title on a line keeps punctuation at the cut (client/pages/shared-behaviour.md, 1).
#[must_use]
pub fn row_title(title: &[u8]) -> Box<[u8]> {
    cut_title(title, ROW_TITLE, false)
}

/// The words naming a task in the client, separate from the spec's first line.
#[must_use]
pub fn display_title(chip: &c::Chip) -> &[u8] {
    match &chip.name {
        Some(name) => name.bytes(),
        None => chip.title.bytes(),
    }
}

/// A task's title on a line, including jobs whose spec has no words.
/// temper/docs/design/client/pages/shared-behaviour.md, 1.
#[must_use]
pub fn task_row_title(chip: &c::Chip, words: &Words) -> Box<[u8]> {
    match chip.executor {
        c::ChipExecutor::Job { kind } => row_title(&job_title(kind, words)),
        c::ChipExecutor::Agent { .. }
        | c::ChipExecutor::Procedure { .. }
        | c::ChipExecutor::Party { .. }
        | c::ChipExecutor::Role { .. } => row_title(display_title(chip)),
    }
}

// The connector's job kinds (temper/docs/design/domain/worker/jobs.md, opening table).
fn job_title(kind: u32, words: &Words) -> Box<[u8]> {
    let word = match kind {
        1 => Word::TasksJobPrepare,
        2 => Word::TasksJobKey,
        3 => Word::TasksJobMerge,
        4 => Word::TasksJobClose,
        5 => Word::TasksJobFinish,
        6 => Word::TasksJobHead,
        7 => Word::TasksJobWrite,
        0 | 8..=u32::MAX => return words.say(Word::TasksJobNumber, &[Hole::Number(u64::from(kind))]),
    };
    words.say(word, &[])
}

/// Whether complete words contain only their title and trailing blanks (client/pages/shared-behaviour.md, 1).
#[must_use]
pub fn only_title(words: &c::DocumentText) -> bool {
    if words.cut {
        return false;
    }
    let Some(end) = skein_lib::bytes::find(words.bytes(), b"\n") else { return true };
    for byte in words.bytes().get(end..).expect("line feed is within the words") {
        if !title_space(*byte) {
            return false;
        }
    }
    true
}

/// Words past the title named in a card's from line (client/pages/needs-you.md, 1).
#[must_use]
pub fn after_title(words: &c::DocumentText) -> &[u8] {
    after_title_bytes(words.bytes())
}
pub(crate) fn after_title_bytes(words: &[u8]) -> &[u8] {
    let Some(end) = skein_lib::bytes::find(words, b"\n") else { return b"" };
    let rest = words.get(end.checked_add(1).expect("line feed within words")..).expect("past first line");
    for byte in rest {
        if !title_space(*byte) {
            return rest;
        }
    }
    b""
}

/// Cut at a word to a character bound, including the ellipsis (client/pages/work.md, 1).
/// Chat headings also trim punctuation at the cut (client/pages/README.md).
#[must_use]
pub fn cut_title(words: &[u8], bound: usize, trim_punctuation: bool) -> Box<[u8]> {
    if bound == 0 {
        return Box::default();
    }
    let mut characters = 0_usize;
    let mut hard_end = 0;
    let mut word_end = 0;
    // Text arrived validated; each non-continuation byte starts one scalar value.
    for (index, byte) in words.iter().enumerate() {
        if byte & 0xc0 != 0x80 {
            characters = characters.checked_add(1).expect("title character count fits");
            if characters > bound {
                break;
            }
            if characters == bound {
                hard_end = index;
            }
            if *byte == b' ' || *byte == b'\t' {
                word_end = index;
            }
        }
    }
    if characters <= bound {
        return skein_lib::bytes::copy_of(words);
    }
    let mut end = word_end;
    if trim_punctuation {
        for byte in words.get(..word_end).expect("word boundary is within the words").iter().rev() {
            if !title_space(*byte) && !b",;:".contains(byte) {
                break;
            }
            end = end.checked_sub(1).expect("trailing byte is within the prefix");
        }
    }
    if end == 0 {
        end = hard_end;
    }
    let prefix = words.get(..end).expect("cut is at a character boundary within the words");
    let mark = "…".as_bytes();
    let bytes = prefix.len().checked_add(mark.len()).expect("short title bytes fit");
    let mut out = skein_lib::Writer::new(bytes);
    out.put(prefix).expect("short title length counted");
    out.put(mark).expect("short title length counted");
    out.finish()
}

fn title_space(byte: u8) -> bool {
    b" \t\r\n".contains(&byte)
}

/// The delivered chat's chip decides its path and current navigation entry (client/pages/README.md).
#[must_use]
pub fn asking(root: &Domain) -> bool {
    let Some(chat) = root.pages().chat() else { return false };
    if chat.talk().is_some() {
        return false;
    }
    let Some(task) = chat.task(root.client()) else { return false };
    let Some(me) = root.pages().me(root.client()) else { return false };
    temper_client_domain::pages::chats::asking(me, task.project, &task.chip.executor)
}
