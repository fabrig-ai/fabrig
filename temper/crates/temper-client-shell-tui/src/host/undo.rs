//! Undo for the active prompt (temper/docs/design/client/tui/host.md, 1).
use super::{Duties, Host};
use skein_ui::NodeId;
use skein_ui_screen::Focus;
use std::collections::VecDeque;
use temper_client_tui::{BoxKey, Event, paste::Pastes};

const EDITS: usize = 32;
const BYTES: usize = 512 * 1024;

type Prompt = (BoxKey, Option<u32>);

struct Edit {
    words: Box<[u8]>,
    pastes: Pastes,
    caret: u32,
    bytes: usize,
}

#[derive(Default)]
pub(super) struct History {
    edits: VecDeque<Edit>,
    bytes: usize,
    // The value left by the last edit or undo, not a programmatic replacement.
    current: Option<(Prompt, Box<[u8]>)>,
}

impl History {
    pub(super) fn clear(&mut self) {
        self.edits.clear();
        self.bytes = 0;
        self.current = None;
    }

    fn remember(&mut self, prompt: Prompt, before: &[u8], after: &[u8], pastes: &Pastes, caret: u32) {
        let bytes = before.len().saturating_add(pastes.byte_size());
        if bytes > BYTES {
            self.clear();
            return;
        }
        while self.edits.len() == EDITS || self.bytes > BYTES.saturating_sub(bytes) {
            let oldest = self.edits.pop_front().expect("only a filled history needs eviction");
            self.bytes = self.bytes.saturating_sub(oldest.bytes);
        }
        self.edits.push_back(Edit { words: before.into(), pastes: pastes.clone(), caret, bytes });
        self.bytes = self.bytes.saturating_add(bytes);
        self.current = Some((prompt, after.into()));
    }

    fn pop(&mut self) -> Option<Edit> {
        let edit = self.edits.pop_back()?;
        self.bytes = self.bytes.saturating_sub(edit.bytes);
        if self.edits.is_empty() {
            self.current = None;
        } else if let Some((_, words)) = &mut self.current {
            words.clone_from(&edit.words);
        }
        Some(edit)
    }
}

impl Host {
    fn undo_prompt(&self) -> Option<Prompt> {
        Some((self.box_key()?, self.root.pages().project()))
    }

    fn sending_prompt(&self) -> bool {
        let pages = self.root.pages();
        pages.chat().is_some_and(temper_client_domain::pages::chat::Chat::sending_files)
            || pages.chats().is_some_and(|chats| chats.start.is_some())
    }

    pub(super) fn remember_edit(&mut self, node: NodeId, event: &Event, before: &Focus) {
        if Some(node) != self.view.box_node() || self.root.pages().chat_name().is_some() || self.sending_prompt() {
            return;
        }
        let Event::Typed { value: after } = event else { return };
        let Some(prompt) = self.undo_prompt() else { return };
        let Some(value) = self.view.tree().find(node).and_then(|node| node.value.as_ref()) else { return };
        let words = value.text.as_ref();
        if words == after.as_ref() {
            return;
        }
        let end = u32::try_from(words.len()).expect("box text fits");
        let caret = if before.node == Some(node) { before.caret.min(end) } else { end };
        let pastes = self.state.as_ref().expect("started TUI").pastes();
        self.undo.remember(prompt, words, after, pastes, caret);
    }

    pub(super) fn forget_stale_undo(&mut self) {
        if self.undo.current.as_ref().is_some_and(|(prompt, words)| {
            self.sending_prompt() || self.undo_prompt() != Some(*prompt) || words.as_ref() != self.words()
        }) {
            self.undo.clear();
        }
    }

    fn can_undo(&self) -> bool {
        !self.view.list_focused()
            && !self.sending_prompt()
            && self.root.pages().chat_name().is_none()
            && self
                .view
                .box_node()
                .is_some_and(|node| self.focus.node == Some(node) && !self.view.tree().disabled(node))
    }

    pub(super) fn undo_event(&self) -> Option<Event> {
        if !self.can_undo() {
            return None;
        }
        let edit = self.undo.edits.back()?;
        Some(Event::Typed { value: edit.words.clone() })
    }

    pub(super) fn undo_edit(&mut self, duties: &mut Duties) {
        if self.can_undo()
            && let Some(edit) = self.undo.pop()
        {
            *self.state.as_mut().expect("started TUI").pastes_mut() = edit.pastes;
            self.focus.caret = edit.caret;
            self.event(Event::Typed { value: edit.words }, duties);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_history_discards_the_oldest_at_either_limit() {
        let prompt = (BoxKey::Launchpad, None);
        let pastes = Pastes::empty();
        let mut history = History::default();
        for caret in 0..=u32::try_from(EDITS).expect("edit count fits") {
            history.remember(prompt, b"", b"x", &pastes, caret);
        }
        for caret in (1..=u32::try_from(EDITS).expect("edit count fits")).rev() {
            assert_eq!(history.pop().expect("retained edit").caret, caret);
        }
        assert!(history.pop().is_none());

        let half = vec![b'x'; BYTES / 2];
        for caret in 0..3 {
            history.remember(prompt, &half, b"x", &pastes, caret);
        }
        assert_eq!(history.bytes, BYTES);
        assert_eq!(history.pop().expect("retained edit").caret, 2);
        assert_eq!(history.pop().expect("retained edit").caret, 1);
        assert!(history.pop().is_none());
    }
}
