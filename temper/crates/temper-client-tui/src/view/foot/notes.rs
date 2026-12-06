//! Notes following a body's entries (temper/docs/design/client/tui/pages/README.md and temper/docs/design/client/tui/box.md).
use super::{Words, look, text};
use crate::{
    Tui, limits,
    view::{
        front::{self, LogNote, StoppingNote},
        pane, playground, starting, welcome,
    },
    words::Word,
};
use alloc::boxed::Box;
use skein_lib::{List, Writer};
use skein_ui::{Builder, Role, phrases::Hole};
use temper_client_domain::{Address, Domain, pages::terminal::Note};
use temper_client_view_parts::shared;

#[derive(Debug)]
pub(crate) struct Notes {
    pub lines: Box<[Box<[u8]>]>,
    pub gave_up: Option<Box<[u8]>>,
    pub log: Option<LogNote>,
    pub stopping: Option<StoppingNote>,
    pub link: Option<Box<[u8]>>,
    pub terminal_login_too_large: Option<jig_client::TooLarge>,
}
impl Notes {
    pub(crate) fn rows(&self, width: usize, words: &Words) -> usize {
        use crate::view::launchpad::window::wrapped;
        use temper_client_view_words::words::Word as Shared;
        let mut rows = 0_usize;
        if let Some(refused) = self.terminal_login_too_large {
            let w = words.view();
            let subject = w.say(Shared::WelcomeClaudeLogin, &[]);
            rows = wrapped(&w.say(Shared::PartTooLarge, &[]), width)
                .saturating_add(wrapped(&shared::too_large_details(w, &subject, refused), width));
        }
        for note in &self.lines {
            rows = rows.saturating_add(wrapped(note, width));
        }
        if let Some(note) = &self.gave_up {
            rows = rows.saturating_add(wrapped(note, width));
        }
        if let Some(log) = &self.log {
            rows = rows.saturating_add(log_rows(log, None, None, width));
        }
        if let Some(stopping) = &self.stopping {
            rows = rows.saturating_add(log_rows(&stopping.log, Some(&stopping.hint), stopping.end.as_deref(), width));
        }
        if let Some(link) = &self.link {
            for (note, _) in link_lines(link, words) {
                rows = rows.saturating_add(wrapped(&note, width));
            }
        }
        rows
    }

    pub(crate) const fn follows_end(&self) -> bool {
        self.log.is_some() || self.stopping.is_some()
    }
}
pub(super) fn join(parts: &[&[u8]]) -> Box<[u8]> {
    let mut bytes = 0_usize;
    for part in parts {
        bytes = bytes.checked_add(part.len()).expect("view words fit memory");
    }
    let mut out = Writer::new(bytes);
    for part in parts {
        out.put(part).expect("parts counted");
    }
    out.finish()
}
fn help_line(name: &[u8], description: &[u8], longest: usize, lines: &mut List<Box<[u8]>>) {
    let padded = longest.checked_add(2).expect("command padding fits");
    let mut out = Writer::new(padded);
    out.put(name).expect("command fits longest");
    for _ in name.len()..padded {
        out.put(b" ").expect("padding counted");
    }
    lines.push(join(&[&out.finish(), description])).expect("help lines counted");
}
fn help(root: &Domain, tui: &Tui, words: &Words, lines: &mut List<Box<[u8]>>) {
    let commands = super::lists::command_items(root, tui, words);
    let mut longest = 0_usize;
    for command in &commands {
        longest = longest.max(command.name.len());
    }
    for command in commands {
        help_line(&command.name, &command.words, longest, lines);
    }
    let address = root.pages().address();
    let navigation = if let Address::Chat { .. } | Address::Talk { .. } = address {
        Some(Word::KeyBack)
    } else if tui.place().is_some() {
        Some(Word::KeyBack)
    } else if root.pages().project().is_some() && !starting::shown(root, tui) && !welcome::shown(root, tui) {
        Some(Word::KeyList)
    } else {
        None
    };
    let (esc, pane) = if let Address::Chat { .. } = address
        && tui.place().is_none()
    {
        if let Some(chat) = root.pages().chat()
            && pane::shown(chat, tui.columns()).is_some()
        {
            (Word::KeyEscPane, Some(Word::KeyPane))
        } else {
            (Word::KeyStop, None)
        }
    } else {
        (Word::KeyEsc, None)
    };
    let conversation = super::super::conversation_drawn(root, tui);
    let calls = conversation.then_some(Word::KeyCalls);
    for key in [
        Some(Word::KeyEnter),
        Some(Word::KeyTab),
        navigation,
        (navigation == Some(Word::KeyList)).then_some(Word::KeyConfig),
        Some(Word::KeyPage),
        Some(esc),
        pane,
        calls,
        conversation.then_some(Word::KeyWaiting),
        Some(if tui.front() { Word::KeyCloseFront } else { Word::KeyClose }),
    ]
    .into_iter()
    .flatten()
    {
        lines.push(words.say(key, &[])).expect("help keys counted");
    }
}
#[expect(clippy::manual_map, reason = "step code reads the optional printed link without a closure")]
pub(crate) fn read_notes(root: &Domain, tui: &Tui, words: &Words) -> Notes {
    let mut lines = List::with_capacity(
        8_u32
            .checked_mul(limits::HELP_LINES)
            .expect("eight help notes fit")
            .checked_add(2)
            .expect("walk and opener notes fit")
            .checked_add(limits::TOUR_NOTE_LINES)
            .expect("tour notes fit")
            .checked_add(limits::BOX_LOG)
            .expect("box log fits")
            .checked_add(2)
            .expect("box log and its notes fit"),
    );
    if let Some(tour) = chat_tour(root, words) {
        tour.append_to(&mut lines);
    }
    for note in root.pages().notes() {
        match note {
            Note::Help => help(root, tui, words, &mut lines),
            Note::Unknown { .. } | Note::Font { .. } | Note::Closed => {
                lines.push(shared::note(note)).expect("root notes counted");
            }
        }
    }
    if tui.walk().is_some()
        && let super::lists::WalkPrompt::Done = super::lists::walk(root, tui, words)
    {
        lines.push(words.say(Word::WalkDone, &[])).expect("walk note counted");
    }
    if let Some(address) = tui.not_opened() {
        lines.push(words.say(Word::OpenAt, &[Hole::Name(address.into())])).expect("opener note counted");
    }
    Notes {
        lines: lines.into_boxed(),
        terminal_login_too_large: root.terminal_login_too_large(),
        gave_up: front::gave_up_note(tui, words),
        log: front::log_note(tui, words),
        stopping: front::stopping_note(tui, words),
        link: if tui.link_not_opened() && tui.front() {
            match tui.printed() {
                Some(link) => Some(temper_client_domain::forge::words::lossy(link.expose())),
                None => None,
            }
        } else {
            None
        },
    }
}
fn chat_tour(root: &Domain, words: &Words) -> Option<playground::Note> {
    if let Address::Chat { .. } = root.pages().address() {
        let task = root.pages().chat()?.task(root.client())?;
        playground::note(root, task.project, words)
    } else {
        None
    }
}

pub(crate) fn draw_notes(b: &mut Builder, notes: &Notes, words: &Words) {
    draw_other_notes(b, notes, words);
    draw_link_note(b, notes, words);
}
pub(crate) fn draw_other_notes(b: &mut Builder, notes: &Notes, words: &Words) {
    if let Some(refused) = notes.terminal_login_too_large {
        use temper_client_view_words::words::Word as Shared;
        crate::view::too_large(b, words, &words.view().say(Shared::WelcomeClaudeLogin, &[]), refused);
    }
    for line in &notes.lines {
        text(b, Role::Paragraph, line, Some(look::NOTE));
    }
    if let Some(note) = &notes.gave_up {
        text(b, Role::Paragraph, note, Some(look::REFUSED));
    }
    if let Some(log) = &notes.log {
        text(b, Role::Paragraph, &log.head, Some(look::HEAD));
        draw_log(b, log, None, None);
    }
    if let Some(stopping) = &notes.stopping {
        text(b, Role::Paragraph, &stopping.log.head, Some(look::HEAD));
        draw_log(b, &stopping.log, Some(&stopping.hint), stopping.end.as_deref());
    }
}
pub(crate) fn draw_link_note(b: &mut Builder, notes: &Notes, words: &Words) {
    if let Some(link) = &notes.link {
        for (note, style) in link_lines(link, words) {
            text(b, Role::Paragraph, &note, style);
        }
    }
}
fn link_lines(link: &[u8], words: &Words) -> [(Box<[u8]>, Option<skein_ui::Style>); 7] {
    let authority = link.strip_prefix(b"http://").unwrap_or(link);
    let end = skein_lib::bytes::find(authority, b"/").unwrap_or(authority.len());
    let authority = authority.get(..end).expect("slash is in the link");
    let origin = crate::Origin::parse(&join(&[b"http://", authority])).expect("front link has a loopback origin");
    [
        (words.say(Word::LinkOpen, &[]), Some(look::NOTE)),
        (Box::default(), None),
        (link.into(), None),
        (Box::default(), None),
        (words.say(Word::LinkOnce, &[]), Some(look::HINT)),
        (words.say(Word::LinkFresh, &[]), Some(look::HINT)),
        (words.say(Word::ApprovalTunnel, &[Hole::Name(super::super::port(&origin))]), Some(look::HINT)),
    ]
}

fn log_rows(log: &LogNote, hint: Option<&[u8]>, end: Option<&[u8]>, width: usize) -> usize {
    use crate::view::launchpad::window::wrapped;
    let mut rows = wrapped(&log.head, width);
    let inside = width.saturating_sub(2); // Description is two columns in.
    for line in &log.lines {
        rows = rows.saturating_add(wrapped(line, inside));
    }
    for line in [hint, end].into_iter().flatten() {
        rows = rows.saturating_add(wrapped(line, inside));
    }
    rows
}

fn draw_log(b: &mut Builder, log: &LogNote, hint: Option<&[u8]>, end: Option<&[u8]>) {
    b.open(Role::Log);
    b.end_request(log.end);
    b.open(Role::Description);
    if let Some(hint) = hint {
        text(b, Role::Paragraph, hint, Some(look::HINT));
    }
    for line in &log.lines {
        text(b, Role::Paragraph, line, Some(look::NOTE));
    }
    if let Some(end) = end {
        text(b, Role::Paragraph, end, Some(look::NOTE));
    }
    b.close();
    b.close();
}
