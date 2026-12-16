//! The TUI's pages on temper's client root (temper/docs/design/client/tui/README.md, 1, and temper/docs/design/client/tui/directory.md, 1, and temper/docs/design/client/tui/host.md, 1 and temper/docs/design/client/tui/pages/README.md and temper/docs/design/client/tui/theme.md and temper/docs/design/client/tui/README.md, 4 and temper/docs/design/client/tui/box.md).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
extern crate alloc;

mod approval;
mod box_line;
mod box_stage;
mod choices;
mod diff;
mod event;
pub mod limits;
pub mod look;
mod marks;
mod note;
mod origin;
pub mod paste;
mod place;
mod state;
pub mod theme;
mod view;
pub mod words;
pub use approval::{approval_address, may_ask_again, may_type_instead};
pub use box_line::BoxLine;
pub use box_stage::{BoxEnd, BoxStage};
pub use choices::{ReplyChoice, ReplyChoices, reply_choices};
pub use diff::{DiffLine, diff_lines};
pub use event::{
    EXIT, Event, LOG_COMMAND, Own, PROJECT_INPUT, Preference, QUIT, Row, Tab, WaitingPick, WalkStep, command_name,
};
pub use limits::limits;
pub use marks::marked;
pub use note::Note;
pub use origin::{Origin, Unaddressed};
pub use place::place;
pub use state::{
    BoxKey, BoxState, Browser, CloseFrom, Closing, ComposerPlace, Draft, FileInput, Handshake, Lending, Local, Notice,
    PathPhase, Refusal, Signing, THINKING_KEY, Told, Tui, Walk,
};
pub use theme::{Scheme, theme};
pub use view::copy::sync_offers;
pub use view::foot::lists::{command_for_input, landing_command, project_choice};
pub use view::{
    Arrow, HALVES, View, arrow, attended_chat, back, build, calls_key, can_save_file, can_send_file, change_page,
    escape, event, focus, landing, offered, offered_own, page_drawn, pane_key, picked_closable_chat, refused,
    rename_target, reply_number, sign_in_drawn, work_runs,
};

#[cfg(test)]
mod tests;
