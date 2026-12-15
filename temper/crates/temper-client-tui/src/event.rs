//! The view's events (temper/docs/design/client/tui/pages/README.md and temper/docs/design/client/tui/box.md).
use alloc::boxed::Box;
use temper_client_domain::pages::terminal::Command;
use temper_client_view_parts::shared::NeedTarget;

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Event {
    Typed { value: Box<[u8]> },
    SignIn,
    TypeCode,
    Send,
    FileCommands,
    DismissFiles,
    SelectDownload { number: u64 },
    Command { command: Command },
    Act { act: temper_client_domain::pages::Act },
    Accept { object: jig_client::contract::ObjectKey, revision: Option<jig_client::contract::Revision> },
    Leave,
    Back,
    OpenChange { task: u64, known: bool },
    CloseChange,
    Aside { object: jig_client::contract::ObjectKey },
    OffersAside { chat: u64, through: u32, refusal: Option<usize> },
    ShowOffers { chat: u64 },
    Answer { words: Box<[u8]> },
    ReplyAside { turn: jig_client::contract::TurnName },
    Dismiss,
    BareWordAside,
    Stop,
    Stay,
    Log,
    Picked { row: Option<Row> },
    Waiting { pick: Option<WaitingPick> },
    Tab { tab: Tab },
    ClosedChats { shown: bool },
    Keys { shown: bool },
    WalkFrom { target: NeedTarget },
    Own { command: Own },
    Open { address: Box<[u8]> },
    Walk { target: NeedTarget, step: WalkStep },
    EndWalk,
    Calls,
    ChangePreference { preference: Preference },
    Theme { choice: Option<crate::theme::ThemeChoice> },
}

/// The open launchpad tab (temper/docs/design/client/tui/pages/launchpad.md, 1).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Chats,
    Needs,
    Team,
    Status,
    Config,
}

impl Tab {
    pub(crate) const fn drawn(team: bool) -> &'static [Self] {
        if team {
            &[Self::Chats, Self::Needs, Self::Team, Self::Status, Self::Config]
        } else {
            &[Self::Chats, Self::Needs, Self::Status, Self::Config]
        }
    }
}

/// The preferences in Config (temper/docs/design/client/tui/pages/config.md, 1).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Preference {
    Thinking,
    Theme,
    Dial,
    StatusAgent,
    RunConfinement,
}

/// A selectable row of the launchpad (temper/docs/design/client/tui/pages/launchpad.md, 7).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Row {
    Chat { task: u64 },
    Goal { task: u64 },
    EndedSummary { task: u64 },
    ShowMoreEnded { project: u32 },
    Need { target: NeedTarget },
    Role { project: u32, task: u64 },
    Preference { preference: Preference },
}

impl Row {
    pub(crate) const fn blocks_open(self) -> bool {
        match self {
            Self::EndedSummary { .. } | Self::ShowMoreEnded { .. } => true,
            Self::Chat { .. } | Self::Goal { .. } | Self::Need { .. } | Self::Role { .. } | Self::Preference { .. } => {
                false
            }
        }
    }
}

/// A seat in a conversation's waiting list; the task survives a move to Ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WaitingPick {
    pub conversation: jig_client::Handle,
    pub task: u64,
    pub index: u32,
}

/// The TUI's own command (temper/docs/design/client/tui/box.md).
pub const LOG_COMMAND: &[u8] = b"/log";

/// The TUI's closing command (temper/docs/design/client/tui/pages/README.md).
pub const QUIT: &[u8] = b"/quit";
/// Sent whole, the same closing command, never listed (client/tui/pages/README.md).
pub const EXIT: &[u8] = b"/exit";
/// The composer prefix that opens the project picker.
pub const PROJECT_INPUT: &[u8] = b"/project ";

/// The TUI's own commands (temper/docs/design/client/tui/pages/README.md).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Own {
    Talk,
    Ask,
    Project,
    Waiting,
    Send,
    Files,
    Web,
    Change,
    Rename,
    Close,
    SignIn,
    Theme,
}
impl Own {
    pub const ALL: [Own; 12] = [
        Own::Talk,
        Own::Ask,
        Own::Project,
        Own::Waiting,
        Own::Send,
        Own::Files,
        Own::Web,
        Own::Change,
        Own::Rename,
        Own::Close,
        Own::SignIn,
        Own::Theme,
    ];
    /// Commands that stand alone over a draft on Alt-/.
    #[must_use]
    pub const fn is_file(self) -> bool {
        match self {
            Self::Send | Self::Files => true,
            Self::Talk
            | Self::Ask
            | Self::Project
            | Self::Waiting
            | Self::Web
            | Self::Change
            | Self::Rename
            | Self::Close
            | Self::SignIn
            | Self::Theme => false,
        }
    }

    #[must_use]
    pub const fn name(self) -> &'static [u8] {
        match self {
            Self::Talk => b"/talk",
            Self::Ask => b"/ask",
            Self::Project => b"/project",
            Self::Waiting => b"/waiting",
            Self::Send => b"/send",
            Self::Files => b"/files",
            Self::Web => b"/web",
            Self::Change => b"/change",
            Self::Rename => b"/rename",
            Self::Close => b"/close",
            Self::SignIn => b"/sign-in",
            Self::Theme => b"/theme",
        }
    }
}
/// The TUI's name of a root command: `QUIT` for `Command::Exit`, else `command.name()`.
#[must_use]
pub fn command_name(command: Command) -> &'static [u8] {
    match command {
        Command::Exit => QUIT,
        Command::Model
        | Command::Effort
        | Command::Speed
        | Command::Draft
        | Command::Pause
        | Command::Close
        | Command::StartOver
        | Command::New
        | Command::Chats
        | Command::Theme
        | Command::Font
        | Command::Help => command.name(),
    }
}
/// An act on one need's prompt (temper/docs/design/client/tui/pages/README.md).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum WalkStep {
    Choose { words: Box<[u8]> },
    Open { address: Box<[u8]> },
    Next,
}
