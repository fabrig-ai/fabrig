//! The pane beside a chat (temper/docs/design/client/tui/pages/design-session.md, 1).
use super::text;
use crate::{
    look, marked,
    words::{Word, Words},
};
use alloc::boxed::Box;
use jig_client::{contract as c, thread::Line};
use skein_lib::{
    List, Wall,
    bytes::{concat, copy_of},
};
use skein_ui::{Builder, Role};
use temper_client_domain::{
    Domain,
    pages::chat::{
        Chat, Copy,
        document::{self, Mode, NoteChange},
    },
};

use temper_client_protocol_wire::v1::CopySince;

pub(super) mod changes;

/// The narrowest window in which both halves read.
pub const HALVES: u16 = 80;
pub(crate) const SIDE_PERCENT: u8 = 50;
pub(crate) const SIDE_PAD: u16 = 1;

pub(super) fn conversation_columns(columns: u32) -> u32 {
    // The side region rounds its share down; the body takes the rest.
    columns.saturating_sub(columns.saturating_mul(u32::from(SIDE_PERCENT)).div_euclid(100))
}

#[derive(Debug)]
pub(crate) struct Pane {
    pub mode: Mode,
    pub next: Mode,
    pub content: Content,
}

#[derive(Debug)]
pub(crate) enum Content {
    Copy { loading: Option<u64> },
    Document(Document),
}

#[derive(Debug)]
pub(crate) struct Document {
    name: Box<[u8]>,
    body: Box<[u8]>,
    new: Box<[usize]>,
    writing: bool,
}

pub(crate) fn shown(chat: &Chat, columns: u16) -> Option<Mode> {
    if chat.draft.is_none() && !chat.writing && !changes::held(chat) {
        return None;
    }
    Some(match chat.mode {
        Mode::Split if columns < HALVES => Mode::Draft,
        Mode::Chat => Mode::Chat,
        Mode::Split => Mode::Split,
        Mode::Draft => Mode::Draft,
    })
}

pub(crate) fn writes(chat: &Chat) -> Box<[NoteChange]> {
    let Some(draft) = &chat.draft else { return Box::default() };
    let mut writes = List::uncapped();
    for line in &chat.thread.lines() {
        match line {
            Line::Words { .. } => writes.clear(),
            Line::Activity { line } => {
                if let c::Activity::Words { by: c::Requester::Person(_), .. } = &line.source.line {
                    writes.clear();
                }
            }
            Line::Turn { turn, .. } => {
                for message in &turn.messages {
                    for block in &message.blocks {
                        if let c::Block::Call(call) = block
                            && !call.failed
                            && let Some(outcome) = &call.outcome
                            && let Some(write) = document::tool_write(call.tool.bytes(), outcome.bytes())
                            && write.note == draft.note
                        {
                            writes.push(write.change).expect("turn writes fit memory");
                        }
                    }
                }
            }
            Line::Undecoded { .. } | Line::Provisional { .. } => {}
        }
    }
    writes.into_boxed()
}

pub(crate) fn read(chat: &Chat, columns: u16) -> Option<Pane> {
    let mode = shown(chat, columns)?;
    let next = match mode {
        Mode::Chat if columns < HALVES => Mode::Draft,
        Mode::Chat => Mode::Split,
        Mode::Split => Mode::Draft,
        Mode::Draft => Mode::Chat,
    };
    if changes::held(chat) {
        return Some(Pane { mode, next, content: Content::Copy { loading: None } });
    }
    let (name, body, writing) = match &chat.draft {
        Some(draft) => (concat(&[&document::slug(&draft.title), b".md"]), copy_of(&draft.body), false),
        None => (copy_of(b"untitled.md"), Box::default(), true),
    };
    let new = marked(&body, &writes(chat));
    Some(Pane { mode, next, content: Content::Document(Document { name, body, new, writing }) })
}

pub(super) fn load_diff(
    pane: Option<&mut Pane>,
    chat: Option<&Chat>,
    seen: &mut Option<changes::FirstSeen>,
    wall: Wall,
) -> Option<Wall> {
    if let Some(pane) = pane
        && let Content::Copy { loading } = &mut pane.content
        && let Some(chat) = chat
    {
        let since = match pane.mode {
            Mode::Split => Some(CopySince::Turn),
            Mode::Draft => Some(CopySince::Base),
            Mode::Chat => None,
        };
        if let Some(since) = since {
            let (seconds, tick) = changes::loading(seen, chat, since, wall);
            *loading = seconds;
            return tick;
        }
    }
    *seen = None;
    None
}

// Only the pane disables flow reading: an empty info string keeps its fenced code.
fn code_flows(bytes: &[u8]) -> Box<[u8]> {
    let mut out = List::uncapped();
    let mut fenced = false;
    for line in bytes.split_inclusive(|byte| *byte == b'\n') {
        let mut line = line;
        if let Some(info) = line.strip_prefix(b"```") {
            if fenced {
                if info.trim_ascii().is_empty() {
                    fenced = false;
                }
            } else {
                fenced = true;
                if info.trim_ascii() == b"mermaid" {
                    line = if line.ends_with(b"\n") { b"```\n" } else { b"```" };
                }
            }
        }
        for byte in line {
            out.push(*byte).expect("pane Markdown fits memory");
        }
    }
    out.into_boxed()
}

pub(super) fn draw(b: &mut Builder, pane: &Pane, root: &Domain, columns: u32, active: bool, words: &Words) {
    b.open(Role::Region);
    let half = pane.mode == Mode::Split;
    if half {
        b.region(look::PANE);
    }
    match &pane.content {
        Content::Copy { loading } => {
            // The side region sets aside its divider and pads both edges of its content.
            let inset = u32::from(SIDE_PAD).saturating_mul(2).saturating_add(1);
            let available = if half {
                columns.saturating_sub(conversation_columns(columns)).saturating_sub(inset)
            } else {
                columns
            };
            if let Some(chat) = root.pages().chat()
                && let Copy::Held(copy) = chat.copy()
            {
                changes::draw(
                    b,
                    root,
                    chat,
                    copy,
                    changes::Room { columns: available, half, active, loading: *loading },
                    words,
                );
            }
        }
        Content::Document(document) => draw_document(b, document, half, words),
    }
    b.close();
}

fn draw_document(b: &mut Builder, document: &Document, half: bool, words: &Words) {
    b.open(Role::Paragraph);
    text(b, Role::Text, &document.name, Some(if document.writing { look::HINT } else { look::NAME }));
    if document.writing {
        text(b, Role::Text, &words.say(Word::PaneWriting, &[]), Some(look::HINT));
    }
    b.close();
    text(b, Role::Paragraph, b"", None);
    if document.writing {
        text(b, Role::Paragraph, &words.say(Word::PaneEmpty, &[]), Some(look::HINT));
    } else {
        b.open(Role::Group);
        b.style(look::BULLETS);
        let start = if half { document.new.first().copied().unwrap_or(0) } else { 0 };
        for (index, section) in document::sections(&document.body).enumerate() {
            if index < start {
                continue;
            }
            if index > start {
                text(b, Role::Paragraph, b"", None);
            }
            let bytes = code_flows(section.bytes);
            if document.new.contains(&index) && !section.heading.is_empty() {
                let end = skein_lib::bytes::find(&bytes, b"\n").unwrap_or(bytes.len());
                skein_ui::markdown::read_growing(
                    bytes.get(..end).expect("section heading"),
                    2,
                    |b| text(b, Role::Text, &words.say(Word::PaneNew, &[]), Some(look::SIGNAL)),
                    b,
                );
                skein_ui::markdown::read(bytes.get(end..).expect("section body"), 2, b);
            } else {
                skein_ui::markdown::read(&bytes, 2, b);
            }
        }
        b.close();
    }
}
