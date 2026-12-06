//! The root's one chat rename (temper/docs/design/client/pages/chat/README.md, 1).
use super::{Pages, Request, composer};
use crate::owner::Owner;
use alloc::boxed::Box;
use jig_client::{Answered, Key, Outcome, Told, contract as c};
use skein_lib::Queue;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    Open { project: u32, task: u64, words: Box<[u8]> },
    Words { words: Box<[u8]> },
    Save,
    Cancel,
}

#[derive(Debug)]
pub struct ChatName {
    project: u32,
    task: u64,
    words: Box<[u8]>,
    opened: Box<[u8]>,
    request: Option<Key>,
    refusal: Option<Outcome>,
}

impl ChatName {
    #[must_use]
    pub const fn project(&self) -> u32 {
        self.project
    }
    #[must_use]
    pub const fn task(&self) -> u64 {
        self.task
    }
    #[must_use]
    pub fn words(&self) -> &[u8] {
        &self.words
    }
    #[must_use]
    pub const fn sending(&self) -> bool {
        self.request.is_some()
    }
    #[must_use]
    pub const fn refusal(&self) -> Option<&Outcome> {
        self.refusal.as_ref()
    }
}

pub(super) fn act(pages: &mut Pages, act: Act, out: &mut Queue<Request>) {
    match act {
        Act::Open { project, task, words } => {
            pages.chat_name =
                Some(Box::new(ChatName { project, task, opened: words.clone(), words, request: None, refusal: None }));
        }
        Act::Words { words } => {
            if let Some(name) = &mut pages.chat_name
                && !name.sending()
            {
                name.words = composer::held(words, c::TASK_NAME_BYTES).0;
                name.refusal = None;
            }
        }
        Act::Save => save(pages, out),
        Act::Cancel => close(pages),
    }
}

#[expect(clippy::disallowed_methods, reason = "the name field trims Unicode whitespace at the person's input boundary")]
fn save(pages: &mut Pages, out: &mut Queue<Request>) {
    let Some(name) = &mut pages.chat_name else { return };
    if name.sending() {
        return;
    }
    let Ok(words) = core::str::from_utf8(&name.words) else { return };
    let words = words.trim().as_bytes();
    if words.is_empty() || words == name.opened.as_ref() {
        close(pages);
        return;
    }
    let Ok(words) = c::Text::new(words.into(), c::TASK_NAME_BYTES) else { return };
    let ask = c::Ask::Amend {
        project: name.project,
        task: name.task,
        revision: None,
        change: Box::new(c::Amendment {
            cadence: None,
            addressed: None,
            spec: None,
            wake: None,
            dependencies: None,
            authority: None,
            instructions: None,
            tracked: None,
            llm: None,
            name: Some(words),
        }),
        reason: c::Text::new(Box::from(*b"Chat renamed"), u32::MAX).expect("fixed rename reason fits"),
    };
    pages.serial = pages.serial.checked_add(1).expect("page keys fit");
    let key = Key { asker: Owner::Pages.asker(), number: pages.serial };
    name.request = Some(key);
    name.refusal = None;
    out.push(Request::Client(jig_client::Event::Send {
        key,
        name: None,
        request: jig_client::Ask::Jig(Box::new(ask)),
    }));
}

pub(super) fn told(pages: &mut Pages, told: &Told) -> bool {
    let Some(name) = &mut pages.chat_name else { return false };
    match told {
        Told::Pending { key } if name.request == Some(*key) => true,
        Told::Answered { key, outcome } if name.request == Some(*key) => {
            if let Outcome::Answered(Answered::Jig(c::Answer::Done(c::Outcome::Document(
                c::DocumentOutcome::Amended { task },
            )))) = outcome
                && *task == name.task
            {
                close(pages);
            } else {
                name.request = None;
                name.refusal = Some(outcome.clone());
            }
            true
        }
        Told::Link { .. }
        | Told::Pending { .. }
        | Told::Answered { .. }
        | Told::Kept { .. }
        | Told::Dropped { .. }
        | Told::Changed { .. }
        | Told::Text { .. }
        | Told::Ended { .. }
        | Told::Page { .. } => false,
    }
}

fn close(pages: &mut Pages) {
    if let Some(name) = pages.chat_name.take()
        && let Some(chat) = &mut pages.chat
        && chat.task == name.task
    {
        chat.composer_focus = chat.composer_focus.checked_add(1).expect("focus count fits");
    }
}
