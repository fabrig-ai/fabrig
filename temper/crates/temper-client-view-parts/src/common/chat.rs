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

/// A task's title on a line, including jobs whose spec has no words.
/// temper/docs/design/client/pages/shared-behaviour.md, 1.
#[must_use]
pub fn task_row_title(chip: &c::Chip, words: &Words) -> Box<[u8]> {
    match chip.executor {
        c::ChipExecutor::Job { kind } => row_title(&job_title(kind, words)),
        c::ChipExecutor::Agent { .. }
        | c::ChipExecutor::Procedure { .. }
        | c::ChipExecutor::Party { .. }
        | c::ChipExecutor::Role { .. } => row_title(chip.title.bytes()),
    }
}

// The connector's job kinds (temper/docs/design/domain/worker/jobs.md, opening table).
#[must_use]
pub fn job_title(kind: u32, words: &Words) -> Box<[u8]> {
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

/// The title of an unnamed part, without the job kind already shown on its tag.
#[must_use]
pub fn part_job_title(kind: u32, words: &Words) -> Box<[u8]> {
    let title = job_title(kind, words);
    if let Some(colon) = skein_lib::bytes::find(&title, b": ") {
        let mut line = skein_lib::bytes::copy_of(title.get(colon.saturating_add(2)..).expect("suffix after job kind"));
        if let Some(first) = line.first_mut() {
            first.make_ascii_uppercase();
        }
        return line;
    }
    title
}

/// The connector job kind shown on a task or recipe tag.
#[must_use]
pub const fn job_kind(kind: u32) -> Option<Word> {
    match kind {
        1 => Some(Word::TasksKindPrepare),
        2 => Some(Word::TasksKindKey),
        3 => Some(Word::TasksKindMerge),
        4 => Some(Word::TasksKindClose),
        5 => Some(Word::TasksKindFinish),
        6 => Some(Word::TasksKindHead),
        7 => Some(Word::TasksKindWrite),
        0 | 8..=u32::MAX => None,
    }
}

/// Whether complete words contain only their title and trailing blanks (client/pages/shared-behaviour.md, 1).
#[must_use]
pub fn only_title(words: &c::DocumentText, title: &[u8]) -> bool {
    !words.cut && words_past_title(words.bytes(), title) == Some(b"".as_slice())
}

/// Card words with their first line omitted only if the card already names that title (client/pages/needs-you.md, 1).
#[must_use]
pub fn after_title<'a>(words: &'a c::DocumentText, title: &[u8]) -> &'a [u8] {
    words_past_title(words.bytes(), title).unwrap_or(words.bytes())
}

/// The words after an exact matching title line, if the first line matches.
#[must_use]
pub fn words_past_title<'a>(words: &'a [u8], title: &[u8]) -> Option<&'a [u8]> {
    let Some(end) = skein_lib::bytes::find(words, b"\n") else {
        return if words == title { Some(b"") } else { None };
    };
    if words.get(..end).expect("first line is within the words") != title {
        return None;
    }
    let rest = words.get(end.checked_add(1).expect("line feed within words")..).expect("past first line");
    for byte in rest {
        if !title_space(*byte) {
            return Some(rest);
        }
    }
    Some(b"")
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
