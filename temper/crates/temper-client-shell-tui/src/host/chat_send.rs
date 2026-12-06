//! Enter on the chat's box (temper/docs/design/client/tui/pages/chat.md, 1–2).
use super::{Act, Address, Host, Told, root, tui};
use root::pages::{
    chat::{Chat, SendBlock},
    needs,
};

#[derive(Clone, Copy)]
pub(super) struct Waiting {
    task: u64,
    reason: SendBlock,
}

impl Host {
    pub(super) fn retry_chat_send(&mut self) {
        let Some(waiting) = self.send_wait.take() else { return };
        let pages = self.root.pages();
        if self.closed
            || self.stopping
            || pages.chat_name().is_some()
            || pages.address() != &(Address::Chat { task: waiting.task })
        {
            return;
        }
        let Some(chat) = pages.chat() else { return };
        if waiting.reason == SendBlock::Uploading
            && !chat.sending_files()
            && chat
                .attachment_notices()
                .iter()
                .any(|notice| matches!(notice, root::pages::chat::files::AttachmentNotice::NotSent { .. }))
        {
            // The chat shows the upload refusal. Do not retry the failed file or send its words.
            if self.state().notice() == Some(&tui::Notice::SendAfterFiles) {
                self.notice_end = None;
                self.tell(Told::Notice { notice: None });
            }
            return;
        }
        // While the same reason still holds, don't copy or expand the draft on every delivery.
        if chat.send_block(self.root.client(), self.words(), self.beyond()) == Some(waiting.reason) {
            self.send_wait = Some(waiting);
            return;
        }
        let words = self.expanded_words();
        self.send_chat(words);
    }

    pub(super) fn expanded_words(&self) -> Result<Box<[u8]>, u64> {
        let pastes = self.state().pastes();
        let long = self.long_text();
        pastes.expand(self.words(), long).map_err(|over| {
            let bound = self.message_bound();
            let over = if bound < long { pastes.over(self.words(), bound) } else { over };
            over.saturating_add(self.beyond())
        })
    }

    pub(super) fn send_chat(&mut self, words: Result<Box<[u8]>, u64>) {
        let Some(chat) = self.root.pages().chat() else { return };
        let has_files = !chat.attachments().is_empty();
        let value = match &words {
            Ok(value) => value.as_ref(),
            Err(_) => self.words(),
        };
        let blank = value.is_empty() && self.beyond() == 0;
        if blank && (!has_files || chat.sending_files()) {
            return;
        }
        let task = chat.task;
        let reason = chat.send_block(self.root.client(), value, self.beyond());
        // If expansion itself overflowed, the visible placeholders cannot price the message.
        let reason = match (reason, &words) {
            (None | Some(SendBlock::Over { .. }), Err(over)) => Some(SendBlock::Over { over: *over }),
            (reason, _) => reason,
        };
        if let Some(reason) = reason {
            let (wait, notice) = match reason {
                SendBlock::Reading => (true, tui::Notice::SendAfterRead),
                SendBlock::LastMessage => (true, tui::Notice::SendAfterMessage),
                SendBlock::Uploading => (true, tui::Notice::SendAfterFiles),
                SendBlock::TaskRefused => (false, tui::Notice::UnreadChat),
                SendBlock::NoMessage => (false, tui::Notice::NoMessage),
                SendBlock::NoFiles => (false, tui::Notice::NoFiles),
                SendBlock::Over { over } => (false, tui::Notice::NotSent { over }),
                SendBlock::InvalidWords => (false, tui::Notice::InvalidMessage),
            };
            self.send_wait = wait.then_some(Waiting { task, reason });
            self.notice(notice);
            return;
        }
        let Ok(words) = words else { return };
        if has_files {
            self.send_composer(words, Act::UploadFiles);
            if blank {
                self.tell(Told::Cleared);
            } else if self.root.pages().chat().is_some_and(Chat::sending_files) {
                self.send_wait = Some(Waiting { task, reason: SendBlock::Uploading });
                self.notice(tui::Notice::SendAfterFiles);
            }
            return;
        }
        self.send_composer(words, Act::Send);
        if self.words().is_empty() {
            self.tell(Told::Cleared);
        }
    }

    pub(super) fn send_chat_reply(&mut self, object: jig_client::contract::ObjectKey, words: Box<[u8]>) {
        if !self.fits_message(&words) {
            return;
        }
        self.act(Act::Needs(needs::Act::OpenReply { object }));
        self.act(Act::CardWords { object, words });
        self.act(Act::Needs(needs::Act::SendReply { object }));
        if self.root.pages().needs().held(needs::Subject::Object(object)) {
            self.composer_words(Box::default());
            self.tell(Told::Cleared);
        } else {
            self.notice(tui::Notice::NoReply);
        }
    }
}
