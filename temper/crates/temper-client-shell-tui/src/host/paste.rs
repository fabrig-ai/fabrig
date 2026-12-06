//! Key handling for the message box and link field (temper/docs/design/client/tui/pages/paste.md, 1).
use super::{Duties, Host};
use crate::limits::LINK;
use skein_lib::usize_of;
use skein_ui::{Act, Binding, Limits, Node, NodeId};
use skein_ui_screen::Focus;
use skein_ui_screen_terminal::{Command, Key, command};
use temper_client_tui::{self as tui, Notice, View, paste::Paste};

pub(super) enum EditKey {
    Input { node: NodeId, event: tui::Event, caret: u32, paste: Option<Paste> },
    Refused(Notice),
    Nothing,
}

impl Host {
    pub(super) fn long_text(&self) -> u32 {
        self.env.limits.client.domain.long_text
    }

    pub(super) fn message_bound(&self) -> u32 {
        self.root.pages().me(self.root.client()).map_or(self.long_text(), |me| me.words_bytes)
    }

    pub(super) fn paste_key(&self, key: &Key) -> Option<EditKey> {
        if !matches!(key, Key::Paste(_) | Key::PasteTooLong | Key::Backspace)
            || (*key == Key::Backspace && self.view.list_focused())
        {
            return None;
        }
        if let Some(node) = link_field(&self.view, &self.focus)
            && let Key::Paste(bytes) = key
        {
            return Some(self.paste_link(node, bytes));
        }
        if self.root.pages().chat_name().is_some() {
            return None;
        }
        let node = self.view.box_node()?;
        let words = &self.view.tree().find(node)?.value.as_ref()?.text;
        let at = if self.view.list_focused() {
            words.len()
        } else if self.focus.node == Some(node) {
            usize_of(self.focus.caret).min(words.len())
        } else {
            return None;
        };
        let pastes = self.state().pastes();
        let edit = if let Key::Paste(bytes) = key {
            match pastes.edit(words, at, bytes, self.message_bound()) {
                Ok(Some(edit)) => edit,
                Ok(None) => return Some(EditKey::Nothing),
                Err(over) => return Some(EditKey::Refused(Notice::NotPasted { over })),
            }
        } else if *key == Key::Backspace {
            pastes.backspace(words, at)?
        } else {
            return Some(EditKey::Refused(Notice::PasteTooLong));
        };
        // Root composers cannot hold more than long_text bytes of editable value.
        if edit.words.len() > usize_of(self.long_text()) {
            return Some(EditKey::Refused(Notice::PasteTooLong));
        }
        let event = tui::event(&self.view, node, Act::Input { value: edit.words })?;
        Some(EditKey::Input {
            node,
            event,
            caret: u32::try_from(edit.caret).expect("caret fits box value"),
            paste: edit.paste,
        })
    }

    fn paste_link(&self, node: &Node, bytes: &[u8]) -> EditKey {
        let mut focus = self.focus;
        let Some(value) = &node.value else { return EditKey::Nothing };
        let room = usize_of(LINK).saturating_sub(value.text.len());
        // Unlike a message, the link field takes just its fitting prefix.
        let bytes =
            temper_client_domain::pages::composer::held(bytes.into(), u32::try_from(room).expect("link bound fits")).0;
        let bounds = link_bounds(&self.bounds, node);
        let Command::Act { node, act } =
            command(&Key::Paste(bytes), self.tree(), &mut focus, &mut Box::default(), &bounds)
        else {
            return EditKey::Nothing;
        };
        let Some(event) = tui::event(&self.view, node, act) else { return EditKey::Nothing };
        EditKey::Input { node, event, caret: focus.caret, paste: None }
    }

    pub(super) fn apply_edit_key(&mut self, edit: EditKey, duties: &mut Duties) {
        match edit {
            EditKey::Input { node, event, caret, paste } => {
                let before = self.focus;
                self.remember_edit(node, &event, &before);
                self.focus.node = Some(node);
                self.focus.caret = caret;
                if let Some(paste) = paste {
                    let words = &self
                        .view
                        .tree()
                        .find(node)
                        .expect("box was drawn")
                        .value
                        .as_ref()
                        .expect("box has a value")
                        .text;
                    let pastes = self.state.as_mut().expect("started TUI").pastes_mut();
                    pastes.retain(words);
                    pastes.insert(paste);
                }
                self.event(event, duties);
            }
            EditKey::Refused(notice) => self.notice(notice),
            EditKey::Nothing => {}
        }
    }
}

pub(super) fn link_field<'a>(view: &'a View, focus: &Focus) -> Option<&'a Node> {
    let id = focus.node?;
    if view.tree().bound(id) == Some(Binding { owner: tui::look::OWNER, token: tui::look::LINK }) {
        view.tree().find(id)
    } else {
        None
    }
}

pub(super) fn link_bounds(bounds: &Limits, node: &Node) -> Limits {
    let value_bytes = node.value.as_ref().map_or(0, |value| u32::try_from(value.text.len()).expect("field fits"));
    let text_per_node = node.text_bytes().saturating_sub(value_bytes).saturating_add(LINK).min(bounds.text_per_node);
    Limits { text_per_node, ..*bounds }
}
