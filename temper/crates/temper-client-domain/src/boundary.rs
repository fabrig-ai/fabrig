//! Temper's child actions and the shell's obligations.
pub use crate::owner::Fact;
pub use crate::pages::{Given, Saved};
use crate::{Address, Place};
use alloc::boxed::Box;
use skein_lib::List;
/// A view act routed exhaustively to its child.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Approve(crate::approve::Act),
    Copy {
        words: Box<[u8]>,
    },
    /// The end of a login in the TUI's terminal (client/tui/box.md, Lending its terminal).
    LoginEnded {
        number: u32,
        exit: jig_client::contract::LoginExit,
    },
    Forge(crate::forge::Act),
    Pages(crate::pages::Act),
    Playground(PlaygroundAct),
}
/// Local controls for the playground guide (temper/docs/design/client/pages/welcome.md, 2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlaygroundAct {
    OpenGuide,
    CloseGuide,
    /// Arm for the native launchpad, which keeps the request unsent until Enter.
    StartTour {
        name: Box<[u8]>,
    },
    SelectTour {
        name: Box<[u8]>,
    },
    TakeTourStep {
        name: Box<[u8]>,
        revision: Option<u32>,
    },
    StartOver,
}
/// One external fact or act for the root to route.
#[derive(Debug)]
pub enum Event {
    Push(crate::pages::told::Report),
    /// The native client's ask for an approval (client/sign-in.md, 1.1).
    AskApproval {
        port: Option<u16>,
    },
    /// The grant returned by the native client's loopback listener (client/sign-in.md, 1.1).
    Granted {
        grant: skein_lib::Secret,
    },
    /// The TUI's launchpad reads (client/tui/pages/launchpad.md, 2).
    Launchpad,
    /// A change opened above the terminal’s current screen (client/tui/pages/change.md, 1).
    OpenTerminalChange {
        task: u64,
        known: bool,
    },
    CloseTerminalChange,
    TerminalChangeRefusalSeen,
    /// Whether the TUI's project list stands (client/tui/pages/launchpad.md, 7).
    Projects {
        open: bool,
    },
    /// Whether the launchpad's Status tab stands (client/tui/pages/status.md, 1).
    StatusTab {
        shown: bool,
    },
    /// The launchpad's Config tab is shown (temper/docs/design/client/tui/pages/config.md, 3 and 4).
    Config,
    /// Offer the terminal once, keeping its watch for the client's lifetime.
    Lends {
        terminal: u64,
    },
    /// The browser left full screen, whoever left it (client/pages/README.md).
    ScreenLeft,
    /// Whether the host's page is shown (client/pages/home.md, 1.1, The look).
    Visibility {
        shown: bool,
    },
    /// The shell's resolved look, from a kept setting or its default (temper/docs/design/client/pages/chat/terminal.md, 1).
    LookKept {
        look: crate::pages::terminal::Look,
    },
    Copied {
        token: u32,
        written: crate::copy::Written,
    },
    Files {
        files: List<Given>,
        more: u32,
    },
    Saved {
        task: u64,
        number: u64,
        saved: Saved,
    },
    Forge(crate::forge::Event),
    Start {
        address: Address,
        kept: List<jig_client::Record>,
        with: Option<jig_client::With>,
    },
    Went {
        place: Place,
    },
    /// A document resumed from the browser’s back-forward cache (client/web/addresses.md, 1).
    Returned {
        place: Place,
    },
    Act {
        action: Action,
    },
    Client {
        event: jig_client::Event,
    },
    /// A native host woke and takes its stream as gone, with a prompt retry.
    StreamWoke,
    AccountKey {
        value: skein_lib::Secret,
    },
    SignInAddress {
        value: skein_lib::Secret,
    },
    SignedOut,
    TabRefused,
    /// The browser's kept sign-in address (client/sign-in.md, 1).
    SignInKept {
        source: u32,
        address: Box<[u8]>,
        refused: bool,
    },
}
/// The words in a tab opened by a press (client/forge/deployment.md, GitHub's way, in a new tab).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opening {
    SignIn { provider: u32 },
    GitHub,
}
/// What the shell does with the press's tab (client/pages/accounts.md, The sign-in's tab).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tab {
    /// In the press's own turn, before the request is sent.
    Open { opening: Opening },
    /// The answer's address, its opener cut: once, from that answer.
    Point { to: Box<[u8]> },
    /// The whole manifest link: the browser points at its checked path on its own origin;
    /// the terminal prints it whole (client/forge/deployment.md, GitHub's way, in a new tab).
    PointOnOrigin { to: Box<[u8]> },
    /// An answer with no address, or one the page has left.
    Close,
}
/// One shell obligation; keyed sends come only from the table.
#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    Push(crate::pages::told::Duty),
    Pick {
        files: u32,
        bytes: u32,
    },
    Save {
        task: u64,
        number: u64,
        name: Box<[u8]>,
        bytes: Box<[u8]>,
    },
    /// Full screen in the turn of a person’s terminal act (client/pages/README.md).
    Screen {
        on: bool,
    },
    /// Keep the look in the step that changed it (client/pages/README.md).
    KeepLook {
        look: crate::pages::terminal::Look,
    },
    /// Keep an answered sign-in beside the client's records (client/sign-in.md, 1).
    KeepSignIn {
        source: u32,
        address: Box<[u8]>,
        refused: bool,
    },
    Tab {
        tab: Tab,
    },
    Copy {
        token: u32,
        words: Box<[u8]>,
    },
    Client {
        request: jig_client::Request,
    },
    /// What the unlinked client asks, which its host carries (jig's client/domain/client/vocabulary.md, 1.4).
    Unlinked {
        request: jig_client::UnlinkedRequest,
    },
    Show {
        address: Address,
        replace: bool,
    },
    /// Send the page away to this address, once (client/pages/README.md).
    Leave {
        to: Box<[u8]>,
        replace: bool,
    },
    SignOut,
    Dropped {
        count: u32,
    },
    Fact {
        fact: Fact,
    },
}
