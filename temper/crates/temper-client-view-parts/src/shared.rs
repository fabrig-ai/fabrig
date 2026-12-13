//! Words and data shared by the browser and TUI (temper/docs/design/client/tui/pages/README.md, Its words).
//! Budget visibility follows temper/docs/design/client/pages/shared-behaviour.md, 1.
use alloc::boxed::Box;
use jig_client::contract::Budgets;
pub mod attention;
mod cards;
mod findings;
mod people;
pub use findings::finding_refusal;
pub use people::person_line;
mod lists;
mod needs;
mod question;
mod reach;
mod refusal;
pub use reach::{allowed, allowed_value, object, path, why, why_fact, why_words};
mod waiting;
mod words;
pub use crate::common::chats::chat_waits_take_status;
pub use cards::{DelegationLine, delegation_line, delegation_state, proposal_line, proposal_title};
pub use lists::{Choice, Confirmation, chats, confirmation, efforts, list_head, models, speeds};
pub use needs::{NeedAct, NeedMark, NeedPrompt, NeedTarget, need_prompts};
pub use question::{Question, QuestionChoice, question};
pub use refusal::{Feedback, answer_feedback, composer_refusals, live_tasks_words, outcome_feedback};
pub use refusal::{copy_start as copy_start_feedback, core_refusal_words, outcome_refusal, refusal};
pub use waiting::{TagForm, WaitingLine, since, tag_words, waited_state, waiting_line};
pub use words::{
    ChatState, NeedKind, NeedLine, Run, RunCall, RunCount, RunLine, RunStatus, TerminalWord, after_title,
    all_home_headline, chat_heading, chat_heading_parts, chat_state, chat_state_with_class, closed_line, description,
    heading, hold_sentence, home_headline, joined_brief, need_line, note, offered, only_title, open_chat_rename,
    row_title, running, say, too_large_details, work_state_with_class,
};

/// Whether `me`'s or the foreground inbox's watch is reopening
/// (temper/docs/design/client/view-navigation.md, 1).
#[must_use]
pub fn behind(root: &temper_client_domain::Domain) -> bool {
    let pages = root.pages();
    let me_behind = match root.client().document(temper_client_domain::pages::me_handle()) {
        Some(document) => document.state == jig_client::State::Behind,
        None => false,
    };
    let page_behind = match pages.inbox() {
        Some(inbox) => match root.client().document(inbox.entries) {
            Some(document) => document.state == jig_client::State::Behind,
            None => false,
        },
        None => false,
    };
    me_behind || page_behind
}

/// Read the live switch; a reader without `me` sees no budget facts.
#[must_use]
pub fn budgets(root: &temper_client_domain::Domain) -> Budgets {
    match root.pages().me(root.client()) {
        Some(me) => me.budgets,
        None => Budgets::Off,
    }
}

/// Ready's first usable ACCOUNT and whether its source is a program
/// (temper/docs/design/client/tui/box.md, Model's detail).
#[must_use]
pub fn model_account(root: &temper_client_domain::Domain, w: &crate::words::Words) -> Option<(Box<[u8]>, bool)> {
    let (row, source) = crate::common::accounts::usable_account(root)?;
    Some((
        crate::common::accounts::account_words(root, w, row, source, false),
        source.kind == jig_client::contract::AccountKind::Program,
    ))
}

/// Whether the open chat is active, including while words stream (client/pages/README.md).
#[must_use]
pub fn active(root: &temper_client_domain::Domain, w: &crate::words::Words) -> bool {
    crate::common::chats::active(root, w)
}

/// Whether the open chat's run line is under way (temper/docs/design/client/pages/README.md).
#[must_use]
pub fn working(root: &temper_client_domain::Domain, w: &crate::words::Words) -> bool {
    let Some(chat) = root.pages().chat() else { return false };
    crate::common::chats::working(root, w, &chat.thread)
}
