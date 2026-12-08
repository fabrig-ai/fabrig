//! Local attachments in the terminal's foot (temper/docs/design/client/tui/pages/README.md, 2, File commands).
use super::{Word, Words, look, text};
use crate::{FileInput, PathPhase, Tui, limits};
use alloc::boxed::Box;
use skein_lib::{List, bytes::utf8_prefix, usize_of};
use skein_ui::{Builder, Role, phrases::Hole};
use temper_client_domain::{
    forge::{files::NAME_RULE, words::lossy},
    pages::chat::{
        Chat,
        files::{AttachmentNotice, AttachmentState, COMPOSER_FILES},
    },
};

#[derive(Debug)]
pub(crate) struct Prompt {
    name: Box<[u8]>,
    value: Box<[u8]>,
    directory: Box<[u8]>,
    hint: Box<[u8]>,
    status: Option<Box<[u8]>>,
    refused: bool,
}

pub(super) fn prompt(tui: &Tui, chat: Option<&Chat>, words: &Words) -> Option<Prompt> {
    let (value, phase) = match tui.file_input()? {
        FileInput::Path { value, phase } => (value, phase),
        FileInput::Commands | FileInput::Downloads { .. } => return None,
    };
    let working = tui.working_directory();
    let directory = if working.is_empty() {
        words.say(Word::FileDirectoryUnknown, &[])
    } else {
        words.say(Word::FileDirectory, &[Hole::Name(display(working, limits::FILE_PATH_BYTES))])
    };
    let status = match phase {
        PathPhase::Editing => None,
        PathPhase::Reading => {
            let mut start = 0;
            for (at, byte) in value.iter().enumerate() {
                if *byte == b'/' {
                    start = at.saturating_add(1);
                }
            }
            let name = value.get(start..).expect("after the last slash or at the start");
            Some(words.say(Word::FileReading, &[Hole::Name(local_name(name, words))]))
        }
        PathPhase::Refused => {
            let mut refused = None;
            if let Some(chat) = chat {
                for notice in chat.attachment_notices() {
                    if let Some(line) = not_attached(notice, words) {
                        refused = Some(line);
                        break;
                    }
                }
            }
            refused
        }
    };
    Some(Prompt {
        name: words.say(Word::FilePath, &[]),
        value: value.clone(),
        directory,
        hint: words.say(Word::FilePathHint, &[]),
        status,
        refused: *phase == PathPhase::Refused,
    })
}

impl Prompt {
    pub(super) fn field(&self) -> (&[u8], &[u8]) {
        (&self.name, &self.value)
    }

    pub(super) fn title(&self, b: &mut Builder) {
        text(b, Role::Paragraph, &self.name, Some(look::NOTE));
    }

    pub(super) fn draw(&self, b: &mut Builder) {
        text(b, Role::Paragraph, &self.directory, Some(look::HINT));
        text(b, Role::Paragraph, &self.hint, Some(look::HINT));
        if let Some(status) = &self.status {
            text(b, Role::Paragraph, status, Some(if self.refused { look::REFUSED } else { look::HINT }));
        }
    }
}

pub(in crate::view) fn display(bytes: &[u8], bound: u32) -> Box<[u8]> {
    let bound = usize_of(bound);
    let prefix = bytes.get(..bytes.len().min(bound)).expect("prefix of the given bytes");
    let rendered = lossy(prefix);
    if bytes.len() <= bound && rendered.len() <= bound {
        return rendered;
    }
    skein_lib::bytes::concat(&[utf8_prefix(&rendered, bound.saturating_sub(3)), "…".as_bytes()])
}

fn local_name(name: &[u8], words: &Words) -> Box<[u8]> {
    if name.is_empty() { words.say(Word::FileNoName, &[]) } else { display(name, limits::FILE_NAME_DISPLAY) }
}

fn not_attached(notice: &AttachmentNotice, words: &Words) -> Option<Box<[u8]>> {
    let (name, why) = match notice {
        AttachmentNotice::Name { name } => (name, NAME_RULE.into()),
        AttachmentNotice::Unread { name } => (name, words.say(Word::FileUnread, &[])),
        AttachmentNotice::Past { name, size } => (name, words.say(Word::FileTooLarge, &[Hole::Number(*size)])),
        AttachmentNotice::Full { name } => {
            (name, words.say(Word::FileFull, &[Hole::Number(u64::from(COMPOSER_FILES))]))
        }
        AttachmentNotice::NotSent { .. } | AttachmentNotice::More { .. } => return None,
    };
    Some(words.say(Word::FileNotAttached, &[Hole::Name(local_name(name, words)), Hole::Name(why)]))
}

#[derive(Debug)]
pub(crate) struct Attached {
    names: Box<[Box<[u8]>]>,
    hint: Box<[u8]>,
}

pub(super) fn attached(chat: Option<&Chat>, words: &Words) -> Option<Attached> {
    let chat = chat?;
    if chat.attachments().is_empty() {
        return None;
    }
    let mut names = List::with_capacity(COMPOSER_FILES);
    let mut sending = None;
    for file in chat.attachments() {
        let name = lossy(file.name());
        let line = if file.size() == 1 {
            words.say(Word::FileSizeOne, &[Hole::Name(name.clone())])
        } else {
            words.say(Word::FileSize, &[Hole::Name(name.clone()), Hole::Number(u64::from(file.size()))])
        };
        names.push(line).expect("composer file count bounded");
        match file.state() {
            AttachmentState::Sending { .. } => sending = Some(name),
            AttachmentState::Standing | AttachmentState::Admitted { .. } => {}
        }
    }
    let hint = if let Some(name) = sending {
        words.say(Word::FileSending, &[Hole::Name(name)])
    } else if names.len() == 1 {
        words.say(Word::FileReady, &[])
    } else {
        words.say(Word::FilesReady, &[])
    };
    Some(Attached { names: names.into_boxed(), hint })
}

impl Attached {
    pub(super) fn before(&self, b: &mut Builder) {
        for name in &self.names {
            text(b, Role::Paragraph, name, Some(look::NOTE));
        }
    }

    pub(super) fn after(&self, b: &mut Builder) {
        text(b, Role::Paragraph, &self.hint, Some(look::HINT));
    }
}
