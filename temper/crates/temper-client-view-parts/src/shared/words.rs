//! Words shared by the browser and TUI (temper/docs/design/client/tui/pages/launchpad.md, 2).
/// A run of calls (temper/docs/design/client/pages/README.md, its calls).
pub use crate::common::chat_line::{Run, RunStatus};
/// The terminal's vocabulary (temper/docs/design/client/pages/README.md, A chat's terminal).
pub use crate::words::terminal::TerminalWord;
use crate::words::{Times, Words};
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_lib::Wall;
use temper_client_domain::{
    Domain,
    pages::{
        all_home,
        home::Facts,
        needs::Need,
        terminal::{Command, Note},
    },
};

/// A watch's refused field and bound, with the part's own heading as its subject.
#[must_use]
pub fn too_large_details(w: &Words, subject: &[u8], too_large: jig_client::TooLarge) -> Box<[u8]> {
    use skein_ui::phrases::Hole;
    w.say(
        crate::words::Word::PartTooLargeReason,
        &[Hole::Name(subject.into()), Hole::Name(too_large.field.as_bytes().into()), Hole::Number(too_large.bound)],
    )
}

/// A chat's whole name, or its short heading, for the rename field.
#[must_use]
pub fn name_to_edit(chip: &c::Chip) -> Box<[u8]> {
    match &chip.name {
        Some(name) => name.bytes().into(),
        None => heading(chip.title.bytes()),
    }
}

/// A terminal phrase (temper/docs/design/client/pages/README.md, A chat's terminal).
#[must_use]
pub fn say(w: &Words, word: TerminalWord) -> Box<[u8]> {
    crate::words::terminal::say(w, word)
}
/// Home's headline and its next tick (temper/docs/design/client/pages/README.md, the headline).
#[must_use]
pub fn home_headline(w: &Words, name: &[u8], facts: &Facts, now: Wall) -> (Box<[u8]>, Option<Wall>) {
    let mut times = Times::new(now);
    let headline = if facts.to_begin() {
        w.say(crate::words::Word::HomeProjectReady, &[skein_ui::phrases::Hole::Name(name.into())])
    } else {
        crate::common::home::landed_sentence(w, facts, &mut times)
    };
    let _line = crate::common::home::top_line(w, facts, &mut times, facts.mode);
    (headline, times.next)
}
/// All projects' headline and its next tick (temper/docs/design/client/tui/pages/launchpad.md, 2).
#[must_use]
pub fn all_home_headline(w: &Words, facts: &all_home::Facts, now: Wall) -> (Box<[u8]>, Option<Wall>) {
    let mut times = Times::new(now);
    let headline = crate::common::all_home::headline(w, facts, &mut times);
    (headline, times.next)
}
/// All projects' lede, without its strong runs (temper/docs/design/client/tui/pages/launchpad.md, 2).
#[must_use]
pub fn joined_brief(_w: &Words, brief: &all_home::Brief) -> Box<[u8]> {
    let mut words: Box<[u8]> = Box::default();
    for (index, line) in brief.lines.iter().take(4).enumerate() {
        let gap: &[u8] = if index == 0 { b"" } else { b" " };
        words = skein_lib::bytes::concat(&[&words, gap, &line.name, b": ", &line.sentence]);
    }
    words
}
/// A Home chat row's state (temper/docs/design/client/pages/README.md, Home, Chats).
#[must_use]
pub fn chat_state(line: &c::TaskLine, me: &c::Me, w: &Words) -> Box<[u8]> {
    crate::common::chats::row_state(line, me, w).1
}
/// A launchpad chat's state class (temper/docs/design/client/tui/pages/launchpad.md, 4).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChatState {
    Waiting,
    Working,
    Idle,
}

/// The same words as `chat_state`, with their class for the launchpad's paints.
#[must_use]
pub fn chat_state_with_class(line: &c::TaskLine, me: &c::Me, w: &Words) -> (Box<[u8]>, ChatState) {
    let (style, words) = crate::common::chats::row_state(line, me, w);
    let class = if style == crate::look::STATUS_YOURS {
        ChatState::Waiting
    } else if style == crate::look::STATUS_ACTIVE {
        ChatState::Working
    } else {
        ChatState::Idle
    };
    (words, class)
}

/// A need's kind (temper/docs/design/client/tui/pages/launchpad.md, 5).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NeedKind {
    Question,
    Other,
}
/// A need's line (temper/docs/design/client/tui/pages/launchpad.md, 5).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NeedLine {
    pub kind: NeedKind,
    pub words: Box<[u8]>,
}
/// Home's need sentence (temper/docs/design/client/pages/README.md, Home, Needs you).
#[must_use]
pub fn need_line(need: &Need<'_>, w: &Words, budgets: c::Budgets) -> NeedLine {
    let (title, short, kind) = crate::common::home::need_words(need, w, budgets);
    NeedLine { kind, words: crate::common::home::need_sentence(&title, &short, w) }
}
/// A run's line (temper/docs/design/client/pages/README.md, its calls).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RunLine {
    pub name: Box<[u8]>,
    pub counts: Box<[RunCount]>,
    pub description: Option<Box<[u8]>>,
    pub failed: u64,
    pub running: bool,
    pub call: Option<Box<[u8]>>,
    pub began: Option<Wall>,
    /// With every call shown, the run's calls in order, the call under way last.
    pub calls: Box<[RunCall]>,
}
/// A call shown whole in the TUI (temper/docs/design/client/tui/pages/chat.md, 1).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RunCall {
    pub tool: Box<[u8]>,
    pub argument: Box<[u8]>,
    pub result: Option<Box<[u8]>>,
    pub failed: bool,
    pub under_way: bool,
}
/// A count's digits in a run's name, at byte offsets with an exclusive end.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RunCount {
    pub from: u32,
    pub to: u32,
}
/// The running line's words (temper/docs/design/client/pages/README.md, The running line).
#[must_use]
pub fn running(root: &Domain, w: &Words) -> Option<Box<[u8]>> {
    crate::common::terminal::running_words(root, w)
}
/// The picker's closed line (temper/docs/design/client/pages/README.md, the quiet line).
#[must_use]
pub fn closed_line(root: &Domain, task: Option<&c::Task>, w: &Words) -> Box<[u8]> {
    crate::choice::closed_line(root, task, w)
}
/// A chat's short heading (temper/docs/design/client/pages/README.md, A chat's heading is short).
#[must_use]
pub fn heading(title: &[u8]) -> Box<[u8]> {
    crate::common::chat::short_title(title)
}
/// A chat's short heading, using its name where it has one.
#[must_use]
pub fn chat_heading(chip: &c::Chip) -> Box<[u8]> {
    chat_heading_parts(chip).0
}
/// A chat's short heading and its whole words for the accessible name and hint
/// (temper/docs/design/client/pages/chat/README.md, 1).
#[must_use]
pub fn chat_heading_parts(chip: &c::Chip) -> (Box<[u8]>, &[u8]) {
    match &chip.name {
        Some(name) => {
            let whole = name.bytes();
            (crate::common::chat::cut_title(whole, crate::common::chat::SHORT_TITLE, true), whole)
        }
        None => {
            let whole = chip.title.bytes();
            (heading(whole), whole)
        }
    }
}
/// A chat's name or title cut to the row bound (temper/docs/design/client/pages/chat/README.md, 1).
#[must_use]
pub fn chat_row_title(chip: &c::Chip) -> Box<[u8]> {
    row_title(match &chip.name {
        Some(name) => name.bytes(),
        None => chip.title.bytes(),
    })
}
/// A task's title on a line (temper/docs/design/client/pages/shared-behaviour.md, 1).
#[must_use]
pub fn row_title(title: &[u8]) -> Box<[u8]> {
    crate::common::chat::row_title(title)
}
/// Whether a task's words are only its title (temper/docs/design/client/pages/shared-behaviour.md, 1).
#[must_use]
pub fn only_title(words: &c::DocumentText) -> bool {
    crate::common::chat::only_title(words)
}
/// The words after a title named by a card's from line (client/pages/needs-you.md, 1).
#[must_use]
pub fn after_title(words: &c::DocumentText) -> &[u8] {
    crate::common::chat::after_title(words)
}
/// Why a task is held, as one sentence (client/pages/needs-you.md, 1).
#[must_use]
pub fn hold_sentence(task: Option<&c::Task>, w: &Words, budgets: c::Budgets) -> Box<[u8]> {
    crate::common::ask::hold_sentence(task, w, budgets)
}
/// A command's words (temper/docs/design/client/pages/README.md, Commands).
#[must_use]
pub fn description(command: Command) -> &'static [u8] {
    crate::common::terminal::commands::description(command)
}
/// When a command is offered (temper/docs/design/client/pages/README.md, Commands).
#[must_use]
pub fn offered(root: &Domain, task: Option<&c::Task>, command: Command) -> bool {
    crate::common::terminal::commands::offered(root, task, command)
}
/// A terminal note's words (temper/docs/design/client/pages/README.md, The terminal's notes).
#[must_use]
pub fn note(note: &Note) -> Box<[u8]> {
    crate::common::terminal::commands::note(note)
}
