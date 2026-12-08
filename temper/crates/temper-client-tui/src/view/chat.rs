//! The chat's ordered conversation (temper/docs/design/client/tui/pages/chat.md, 1;
//! temper/docs/design/client/tui/pages/loading.md, 1 and 2).
use super::{
    copy, foot, pane,
    printed::{self, Printed},
    text, thinking, too_large, working,
};
use crate::{
    Tui,
    limits::BLINK,
    look,
    words::{Word, Words},
};
use alloc::boxed::Box;
use jig_client::{Handle, contract as c};
use skein_lib::{List, Wall, Writer};
use skein_ui::{Builder, Key, Role, Run as TextRun, Style, phrases::Hole};
use temper_client_domain::{
    Domain,
    pages::chat::{Earlier, document::Mode},
};
use temper_client_view_parts::{
    cards::{CardWords as _, P},
    shared::{self, RunCall, RunLine, TerminalWord},
};
use temper_client_view_words::words::{TimeForm, Word as Shared};

pub(super) mod files;
pub(crate) mod read;
mod run_end;

#[derive(Debug)]
pub(super) struct WritingSeen {
    task: u64,
    call: c::CallIdentity,
    at: Wall,
}

#[derive(Debug)]
pub(super) struct OpeningSeen {
    document: Handle,
    at: Wall,
}

#[derive(Debug)]
pub(crate) enum OpeningLine {
    Reading { since: Option<Wall> },
    Failed,
}

#[derive(Debug)]
pub(crate) struct Chat {
    pub head: Option<super::talk::Head>,
    pub to_end: u64,
    pub intro: Option<Box<[u8]>>,
    pub earlier: Option<Box<[u8]>>,
    pub opening: Option<OpeningLine>,
    pub padding: u16,
    pub entries: Box<[TranscriptEntry]>,
    /// Whether a summary stands with no person's words after it.
    pub recent_changes: bool,
    pub accepted: Box<[Box<[u8]>]>,
    pub notes: foot::Notes,
    pub pane: Option<pane::Pane>,
    pub wall: Wall,
}
impl Chat {
    /// Whether the entries hold a folded run, even while the draft covers the conversation.
    pub(super) fn has_run(&self) -> bool {
        for entry in &self.entries {
            match &entry.entry {
                Entry::Run(_) => return true,
                Entry::Said(_)
                | Entry::Delegate { .. }
                | Entry::Agent { .. }
                | Entry::Viewed(_)
                | Entry::Thinking { .. }
                | Entry::Worked { .. }
                | Entry::Changes(_)
                | Entry::RunEnd(_)
                | Entry::Status(_)
                | Entry::Call(_)
                | Entry::DelegateStarted { .. }
                | Entry::DelegateEnded { .. }
                | Entry::Proposal(_)
                | Entry::Handed
                | Entry::LiveRefusal(_) => {}
            }
        }
        false
    }

    fn all(&self) -> Option<&pane::Pane> {
        let pane = self.pane.as_ref()?;
        if pane.mode == Mode::Draft { Some(pane) } else { None }
    }

    pub(super) fn carry_on(&self, root: &Domain, active: bool) -> bool {
        if active || self.all().is_some() || !self.accepted.is_empty() {
            return false;
        }
        if let Some(TranscriptEntry { entry: Entry::RunEnd(line), .. }) = self.entries.last()
            && let Some(chat) = root.pages().chat()
        {
            return line.carry_on() && run_end::Status::read(root, chat, active) == run_end::Status::Quiet;
        }
        false
    }

    fn split(&self) -> Option<&pane::Pane> {
        let pane = self.pane.as_ref()?;
        if pane.mode == Mode::Split { Some(pane) } else { None }
    }

    fn conversation_columns(&self, columns: u16) -> u32 {
        let columns = if columns == 0 { 80 } else { u32::from(columns) };
        if self.split().is_some() { pane::conversation_columns(columns) } else { columns }
    }

    /// Time the writing branch from its first drawing, not from the last input piece.
    pub(super) fn time_writing(
        &mut self,
        chat: Option<&temper_client_domain::pages::chat::Chat>,
        seen: &mut Option<WritingSeen>,
    ) {
        let Some(chat) = chat else {
            *seen = None;
            return;
        };
        let Some(call) = chat.writing_call() else {
            *seen = None;
            return;
        };
        if let Some(first) = seen.as_ref()
            && (first.task != chat.task || first.call != call.identity)
        {
            *seen = None;
        }
        if self.all().is_some() {
            return;
        }
        for entry in &mut self.entries {
            match &mut entry.entry {
                Entry::Run(line) if line.running => {
                    let at = match seen {
                        Some(first) => first.at,
                        None => {
                            *seen = Some(WritingSeen { task: chat.task, call: call.identity.clone(), at: self.wall });
                            self.wall
                        }
                    };
                    line.began = Some(at);
                    return;
                }
                Entry::Run(_)
                | Entry::Said(_)
                | Entry::Delegate { .. }
                | Entry::Agent { .. }
                | Entry::Viewed(_)
                | Entry::Thinking { .. }
                | Entry::Worked { .. }
                | Entry::Changes(_)
                | Entry::RunEnd(_)
                | Entry::Status(_)
                | Entry::Call(_)
                | Entry::DelegateStarted { .. }
                | Entry::DelegateEnded { .. }
                | Entry::Proposal(_)
                | Entry::Handed
                | Entry::LiveRefusal(_) => {}
            }
        }
    }

    pub(super) fn time_opening(
        &mut self,
        chat: Option<&temper_client_domain::pages::chat::Chat>,
        seen: &mut Option<OpeningSeen>,
    ) {
        let Some(chat) = chat else {
            *seen = None;
            return;
        };
        match &mut self.opening {
            Some(OpeningLine::Reading { since }) => {
                if let Some(first) = seen.as_ref()
                    && first.document != chat.document
                {
                    *seen = None;
                }
                if let Some(pane) = &self.pane
                    && pane.mode == Mode::Draft
                {
                    return;
                }
                let first = seen.get_or_insert(OpeningSeen { document: chat.document, at: self.wall });
                *since = Some(first.at);
            }
            Some(OpeningLine::Failed) | None => *seen = None,
        }
    }

    pub(super) fn tick(&self) -> Option<Wall> {
        if self.all().is_some() {
            return None;
        }
        match self.opening {
            Some(OpeningLine::Reading { since: Some(since) }) => return working::next_second(since, self.wall),
            Some(OpeningLine::Reading { since: None } | OpeningLine::Failed) | None => {}
        }
        for entry in &self.entries {
            let blinking = match &entry.entry {
                Entry::Run(line) => line.running,
                Entry::Call(call) => call.under_way,
                Entry::Said(_)
                | Entry::Delegate { .. }
                | Entry::Agent { .. }
                | Entry::Viewed(_)
                | Entry::Thinking { .. }
                | Entry::Worked { .. }
                | Entry::Changes(_)
                | Entry::RunEnd(_)
                | Entry::Status(_)
                | Entry::DelegateStarted { .. }
                | Entry::DelegateEnded { .. }
                | Entry::Proposal(_)
                | Entry::Handed
                | Entry::LiveRefusal(_) => false,
            };
            if blinking {
                let elapsed = self.wall.as_nanos().rem_euclid(BLINK.as_nanos());
                let until = BLINK.as_nanos().checked_sub(elapsed).expect("elapsed within the blink period");
                return Some(Wall::from_nanos(self.wall.as_nanos().checked_add(until)?));
            }
        }
        None
    }
}
#[derive(Debug)]
pub(crate) struct TranscriptEntry {
    pub key: Key,
    pub entry: Entry,
    pub handed: Box<[files::Marked]>,
}

#[derive(Debug)]
pub(crate) enum Entry {
    Said(Box<[u8]>),
    Delegate { task: u64, words: Box<[u8]> },
    Agent { words: Box<[u8]>, growing: bool },
    Viewed(Box<[Piece]>),
    Thinking { summary: Box<str>, whole: bool },
    Run(RunLine),
    Call(RunCall),
    Worked { since: Wall, at: Wall },
    Changes(u64),
    RunEnd(run_end::Line),
    Status(Box<[u8]>),
    DelegateStarted { tag: Box<[u8]>, title: Box<[u8]> },
    DelegateEnded { tag: Box<[u8]>, title: Box<[u8]>, state: Box<[u8]> },
    Proposal(Box<[u8]>),
    LiveRefusal(jig_client::TooLarge),
    Handed,
}
#[derive(Debug)]
pub(crate) enum Piece {
    Text(Box<[u8]>),
    View(Printed),
    Chat(Box<[u8]>),
}
pub(crate) fn read(
    root: &Domain,
    tui: &Tui,
    words: &Words,
    wall: Wall,
    dropped: &[temper_client_protocol_wire::v1::HandedFileLine],
) -> Chat {
    let mut part = Chat {
        head: super::talk::read(root, words),
        to_end: 0,
        intro: None,
        earlier: None,
        opening: None,
        padding: tui.history_padding(),
        entries: Box::default(),
        recent_changes: false,
        accepted: Box::default(),
        notes: foot::read_notes(root, tui, words),
        pane: None,
        wall,
    };
    if let Some(chat) = root.pages().chat() {
        part.pane = pane::read(chat, tui.columns());
        if chat.opening_history() {
            part.opening = Some(OpeningLine::Reading { since: None });
            return part;
        }
        if chat.opening_history_failed() {
            part.opening = Some(OpeningLine::Failed);
            return part;
        }
        part.to_end = chat.to_end();
        part.intro = read::copy_intro(root, chat, words);
        let columns = part.conversation_columns(tui.columns());
        part.earlier = match chat.earlier() {
            Earlier::More => Some(hint(&words.say(Word::LoadingEarlierTurns, &[]), columns)),
            Earlier::Failed => Some(hint(&words.say(Word::EarlierTurnsFailed, &[]), columns)),
            Earlier::Start | Earlier::Bounded => None,
        };
        let (entries, recent_changes) = read::entries(root, chat, tui, words, columns, dropped);
        part.entries = entries;
        part.recent_changes = recent_changes;
        let mut lines = List::uncapped();
        for accept in chat.accepts() {
            if let Some(line) = copy::accepted(accept, words) {
                lines.push(line).expect("accepted notes fit memory");
            }
        }
        part.accepted = lines.into_boxed();
    }
    part
}
#[expect(clippy::disallowed_methods, reason = "the hint is clipped at validated UTF-8 word boundaries")]
fn hint(label: &[u8], columns: u32) -> Box<[u8]> {
    let label = super::one_line(label);
    if foot::width(&label) <= columns {
        return label;
    }
    let line = core::str::from_utf8(&label).expect("view words are UTF-8");
    let ellipsis = thinking::ELLIPSIS.as_bytes();
    let prefix = thinking::word_prefix(line, columns.saturating_sub(foot::width(ellipsis)));
    join(&[prefix.as_bytes(), ellipsis])
}

fn join(parts: &[&[u8]]) -> Box<[u8]> {
    let mut length = 0_usize;
    for part in parts {
        length = length.checked_add(part.len()).expect("view words fit memory");
    }
    let mut out = Writer::new(length);
    for part in parts {
        out.put(part).expect("parts measured");
    }
    out.finish()
}
/// The rule's short title (temper/docs/design/client/tui/pages/chat.md, 1, The rule above the box).
#[expect(clippy::disallowed_methods, reason = "the title's validated UTF-8 is cut at scalar boundaries")]
pub(crate) fn cut(title: &[u8], words: &Words) -> Box<[u8]> {
    let title = core::str::from_utf8(title).expect("view words are UTF-8");
    if title.chars().count() <= 20 {
        return title.as_bytes().into();
    }
    let mut end = 0;
    let mut word_end = None;
    let mut previous_end = 0;
    for (count, (at, character)) in title.char_indices().enumerate() {
        if character.is_whitespace() {
            word_end = Some(previous_end);
        }
        if count == 19 {
            end = at;
            break;
        }
        if !character.is_whitespace() {
            previous_end = at.checked_add(character.len_utf8()).expect("title fits memory");
        }
    }
    let end = match word_end {
        Some(end) => end,
        None => end,
    };
    join(&[title.as_bytes().get(..end).expect("title boundary"), &words.say(Word::Dots, &[])])
}
fn paragraphs(b: &mut Builder, bytes: &[u8], prefix: &[u8]) {
    let mut start = 0;
    let mut prefix = prefix;
    for (at, byte) in bytes.iter().enumerate() {
        if *byte == b'\n' {
            b.open(Role::Paragraph);
            text(b, Role::Text, prefix, None);
            text(b, Role::Text, bytes.get(start..at).expect("paragraph range"), None);
            b.close();
            prefix = b"";
            start = at.checked_add(1).expect("next paragraph within message");
        }
    }
    b.open(Role::Paragraph);
    text(b, Role::Text, prefix, None);
    text(b, Role::Text, bytes.get(start..).expect("last paragraph"), None);
    b.close();
}
fn run_name(b: &mut Builder, line: &RunLine) {
    if line.running {
        text(b, Role::Text, &line.name, None);
        return;
    }
    let mut at = 0;
    for count in &line.counts {
        let from = skein_lib::usize_of(count.from);
        let to = skein_lib::usize_of(count.to);
        text(b, Role::Text, line.name.get(at..from).expect("words before count"), None);
        text(b, Role::Text, line.name.get(from..to).expect("count in run name"), Some(look::NAME));
        at = to;
    }
    text(b, Role::Text, line.name.get(at..).expect("words after counts"), None);
}
fn call_time(began: Wall, wall: Wall, words: &Words) -> Option<Box<[u8]>> {
    let seconds = working::seconds(began, wall);
    if seconds < 2 {
        return None;
    }
    Some(working::time(seconds, words))
}
fn run_style(running: bool, wall: Wall) -> Style {
    let period = wall.as_nanos().div_euclid(BLINK.as_nanos());
    if running && period.rem_euclid(2) != 0 { look::RUN_OFF } else { look::RUN }
}
fn run_line(b: &mut Builder, line: &RunLine, words: &Words, wall: Wall) {
    b.style(run_style(line.running, wall));
    b.open(Role::Paragraph);
    run_name(b, line);
    if line.running {
        text(b, Role::Text, &words.say(Word::Dots, &[]), None);
    } else if let Some(description) = &line.description {
        text(b, Role::Text, b"  ", None);
        text(b, Role::Text, description, if line.failed > 0 { Some(look::RUN_FAILED) } else { None });
    }
    b.close();
    if let Some(call) = &line.call {
        b.open(Role::Paragraph);
        text(b, Role::Text, "└".as_bytes(), Some(look::FAINT));
        text(b, Role::Text, b"  ", None);
        text(b, Role::Text, call, None);
        if let Some(began) = line.began
            && let Some(time) = call_time(began, wall, words)
        {
            text(b, Role::Text, &words.say(Word::Separator, &[]), None);
            text(b, Role::Text, &time, None);
        }
        b.close();
    }
}
fn shown_call(b: &mut Builder, call: &RunCall, words: &Words, wall: Wall) {
    b.style(run_style(call.under_way, wall));
    b.open(Role::Paragraph);
    text(b, Role::Text, &call.tool, Some(look::NAME));
    if !call.argument.is_empty() {
        b.text(TextRun::Plain, b" ");
        b.text(TextRun::Plain, &call.argument);
    }
    b.close();
    if let Some(result) = &call.result {
        let paint = if call.failed { Some(look::RUN_FAILED) } else { None };
        b.open(Role::Item);
        b.style(look::RESULT);
        let mut start = 0;
        for (at, byte) in result.iter().chain(core::iter::once(&b'\n')).enumerate() {
            if *byte == b'\n' {
                let line = result.get(start..at).expect("result line");
                if start == 0 {
                    result_head(b, line, paint, words);
                } else {
                    b.open(Role::Paragraph);
                    if !line.is_empty() {
                        text(b, Role::Text, line, paint);
                    }
                    b.close();
                }
                start = at.saturating_add(1);
            }
        }
        b.close();
    }
}
// The result item and leading text cost two nodes. Later nonempty lines take
// two nodes each, empty ones one; neither the mark nor the margin takes text.
fn result_head(b: &mut Builder, line: &[u8], paint: Option<Style>, words: &Words) {
    b.open(Role::Text);
    if let Some(paint) = paint {
        b.style(paint);
        b.run(TextRun::Plain, &shared::say(words.view(), TerminalWord::Failed));
    }
    b.run(TextRun::Plain, line);
    b.close();
}
fn open_agent_blocks(b: &mut Builder) {
    b.style(look::AGENT);
    b.open(Role::Group);
    b.style(look::BULLETS);
    b.style(look::SPACED);
}
fn delegate_line(b: &mut Builder, lead: &[u8], title: &[u8], state: Option<&[u8]>, words: &Words) {
    b.style(look::AGENT);
    b.open(Role::Paragraph);
    text(b, Role::Text, lead, Some(look::HINT));
    text(b, Role::Text, title, None);
    if let Some(state) = state {
        text(b, Role::Text, &words.say(Word::Separator, &[]), Some(look::FAINT));
        text(b, Role::Text, state, Some(look::HINT));
    }
    b.close();
}
/// Draw an entry and say whether its last block has the growing end mark.
fn entry(
    b: &mut Builder,
    item: &TranscriptEntry,
    chat: Option<&temper_client_domain::pages::chat::Chat>,
    words: &Words,
    wall: Wall,
    columns: u32,
) -> bool {
    let mut growing_end = false;
    // A quiet row takes no item's mark, but holds its place like an item.
    b.open(match &item.entry {
        Entry::Worked { .. } | Entry::Changes(_) | Entry::RunEnd(_) | Entry::Status(_) | Entry::Handed => Role::Slot,
        Entry::Said(_)
        | Entry::Delegate { .. }
        | Entry::Agent { .. }
        | Entry::Viewed(_)
        | Entry::Thinking { .. }
        | Entry::Run(_)
        | Entry::Call(_)
        | Entry::DelegateStarted { .. }
        | Entry::DelegateEnded { .. }
        | Entry::Proposal(_)
        | Entry::LiveRefusal(_) => Role::Item,
    });
    b.key(item.key);
    match &item.entry {
        Entry::Said(bytes) => {
            b.style(look::SAID);
            paragraphs(b, bytes, b"");
        }
        Entry::Delegate { task, words: bytes } => {
            b.style(look::AGENT);
            let prefix =
                join(&[&words.view().say(Shared::Chat, &[Hole::Number(*task)]), &words.say(Word::Separator, &[])]);
            paragraphs(b, bytes, &prefix);
        }
        Entry::Agent { words: bytes, growing } => {
            open_agent_blocks(b);
            if *growing {
                skein_ui::markdown::read_growing(
                    bytes,
                    2,
                    |b| {
                        text(b, Role::Text, b" ", Some(look::END));
                        growing_end = true;
                    },
                    b,
                );
            } else {
                skein_ui::markdown::read(bytes, 2, b);
            }
            b.close();
        }
        Entry::Viewed(pieces) => {
            open_agent_blocks(b);
            for piece in pieces {
                match piece {
                    Piece::Text(bytes) => skein_ui::markdown::read(bytes, 2, b),
                    Piece::View(view) => printed::draw(b, view, words),
                    Piece::Chat(prompt) => temper_client_view_parts::views::quote(b, prompt),
                }
            }
            b.close();
        }
        Entry::Thinking { summary, whole } => thinking::draw(b, summary, *whole, columns),
        Entry::Run(line) => run_line(b, line, words, wall),
        Entry::Call(call) => shown_call(b, call, words, wall),
        Entry::Worked { since, at } => {
            let elapsed = working::time(working::seconds(*since, *at), words);
            let worked = words.say(Word::WorkedFor, &[Hole::Name(elapsed)]);
            let (clock, _) = words.view().time(TimeForm::Clock, *at, *at);
            let line = join(&[&worked, &words.say(Word::Separator, &[]), &clock]);
            text(b, Role::Paragraph, &line, Some(look::HINT));
        }
        Entry::Changes(attempt) => {
            if let Some(chat) = chat
                && let Some(changes) = pane::changes::summary::read(chat, *attempt)
            {
                pane::changes::summary::draw(b, changes, columns, words);
            }
        }
        Entry::RunEnd(line) => {
            let (line, style) = line.words(words);
            text(b, Role::Paragraph, &line, Some(style));
        }
        Entry::Status(line) => text(b, Role::Paragraph, line, Some(look::HINT)),
        Entry::DelegateStarted { tag, title } => {
            delegate_line(b, &join(&[b"Started ", tag, b": "]), title, None, words);
        }
        Entry::DelegateEnded { tag, title, state } => {
            delegate_line(b, &join(&[b"The ", tag, b" ended: "]), title, Some(state), words);
        }
        Entry::Handed => {}
        Entry::LiveRefusal(refused) => too_large(b, words, &words.view().say_card(P::ConversationLog, &[]), *refused),
        Entry::Proposal(title) => {
            b.style(look::AGENT);
            b.open(Role::Paragraph);
            text(b, Role::Text, &words.view().say(Shared::Proposal, &[]), Some(look::SIGNAL));
            text(b, Role::Text, b" ", None);
            text(b, Role::Text, title, None);
            b.close();
        }
    }
    files::draw_hints(b, &item.handed);
    b.close();
    growing_end
}
fn opening_label(opening: &OpeningLine, words: &Words, wall: Wall) -> Box<[u8]> {
    match opening {
        OpeningLine::Reading { since } => {
            let seconds = if let Some(since) = since { working::seconds(*since, wall) } else { 0 };
            if seconds == 0 {
                words.say(Word::LoadingConversation, &[])
            } else {
                words.say(Word::LoadingConversationTime, &[Hole::Name(working::time(seconds, words))])
            }
        }
        OpeningLine::Failed => words.say(Word::ConversationFailed, &[]),
    }
}

pub(super) fn draw(
    b: &mut Builder,
    part: &Chat,
    root: &Domain,
    row: &working::Row,
    columns: u16,
    escape: Option<working::Escape>,
    words: &Words,
) -> Option<Wall> {
    let body_columns = part.conversation_columns(columns);
    let columns = if columns == 0 { 80 } else { u32::from(columns) };
    let active = row.active();
    if let Some(pane) = part.all() {
        pane::draw(b, pane, root, columns, active, words);
        working::draw(b, row, columns, escape, true, words);
        return row.tick();
    }
    let split = part.split();
    for _ in 0..part.padding {
        text(b, Role::Paragraph, b"", None);
    }
    b.open(Role::Log);
    b.end_request(part.to_end);
    if let Some(hint) = &part.earlier {
        text(b, Role::Paragraph, hint, Some(look::HINT));
    }
    if let Some(intro) = &part.intro {
        b.style(look::SPACED);
        text(b, Role::Paragraph, intro, Some(look::HINT));
    }
    b.open(Role::List);
    b.style(look::SPACED);
    if let Some(head) = &part.head {
        super::talk::draw(b, head, body_columns, words);
    }
    let mut growing_end = false;
    let chat = root.pages().chat();
    for item in &part.entries {
        growing_end = entry(b, item, chat, words, part.wall, body_columns);
    }
    b.close();
    if let Some(opening) = &part.opening {
        let label = opening_label(opening, words, part.wall);
        text(b, Role::Paragraph, &hint(&label, body_columns), Some(look::HINT));
    }
    for line in &part.accepted {
        text(b, Role::Paragraph, line, Some(look::NOTE));
    }
    b.close();
    foot::draw_notes(b, &part.notes, words);
    if let Some(pane) = split {
        pane::draw(b, pane, root, columns, active, words);
    }
    // The growing end block is the sign of life until another entry follows it.
    let row = if growing_end && let working::Row::Active { .. } = row { &working::Row::Empty } else { row };
    working::draw(b, row, body_columns, escape, false, words);
    row.tick()
}
