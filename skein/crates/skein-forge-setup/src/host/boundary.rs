//! The owner's plans, answers and retained items (forge/setup/README.md, 4.3).
use crate::{
    github::manifest::Target,
    item::Item,
    reconcile::{Failure, Outcome},
};
use alloc::boxed::Box;
use core::num::{NonZeroU32, NonZeroU64};
use skein_lib::{Secret, Token};
/// An owner-provided file placed only when absent (forge/setup/forgejo.md, 1.9).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct File {
    pub path: Box<[u8]>,
    pub content: Box<[u8]>,
}
/// The repository a plan gives the bot access to (forge/setup/forgejo.md, 1.5).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Repository {
    Id(NonZeroU64),
    Path { owner: Box<[u8]>, name: Box<[u8]>, expected: Option<NonZeroU64> },
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Plan {
    /// The browser page for creating a GitHub App (5.1).
    Manifest { forge: u16, target: Target },
    /// Converts a manifest callback, retaining its items before Done (5.2).
    Convert { forge: u16, code: Secret, state: Box<[u8]> },
    /// Connects or replaces a pasted App while preserving identity (5.8).
    Paste { forge: u16, app: NonZeroU64 },
    /// The App install link with an Accept-purpose state (5.4 and 5.7).
    Install { forge: u16 },
    /// Verifies and retains an installation (5.4): admitted by the state its
    /// Install drew (5.7), or, with none, by the owner, for its person's own
    /// act under their sign-in.
    Accept { forge: u16, installation: NonZeroU64, state: Option<Box<[u8]>> },
    /// Reconcile either kind; GitHub requires an empty adopted set (5.6).
    Reconcile { forge: u16, adopted: Box<[u64]> },
    /// A connected Forgejo's two tokens, checked (4.6).
    Check { forge: u16 },
    /// The handed admin token, held only until the run ends (4.7).
    TakeOver { forge: u16, admin_token: Secret },
    /// The bot's access to the repository given by id or path (4.5).
    Adopt { forge: u16, repository: Repository },
    /// Makes a first repository, its access and missing files (4.9).
    Create { forge: u16, org: Box<[u8]>, repository: Box<[u8]>, files: Box<[File]> },
    /// Copies a public repository, its access and missing files (4.10).
    Copy { forge: u16, org: Box<[u8]>, repository: Box<[u8]>, from: Box<[u8]>, files: Box<[File]> },
    /// One picker page, from 1 (4.8). Forgejo takes no installation.
    /// Reads only: the host forwards no Write for it.
    Reachable { forge: u16, installation: Option<u64>, page: NonZeroU32 },
    /// The observed account of Welcome's explicitly named installation, read only.
    WelcomeRepository { forge: u16, installation: u64, account: u64, login: Box<[u8]> },
}
impl Plan {
    pub(super) fn forge(&self) -> u16 {
        match self {
            Self::Reconcile { forge, .. }
            | Self::Check { forge }
            | Self::TakeOver { forge, .. }
            | Self::Adopt { forge, .. }
            | Self::Create { forge, .. }
            | Self::Copy { forge, .. }
            | Self::Reachable { forge, .. }
            | Self::WelcomeRepository { forge, .. }
            | Self::Manifest { forge, .. }
            | Self::Convert { forge, .. }
            | Self::Paste { forge, .. }
            | Self::Install { forge }
            | Self::Accept { forge, .. } => *forge,
        }
    }
    /// Whether the plan may change the forge or the owner's items.
    pub(super) fn writes(&self) -> bool {
        match self {
            Self::Reconcile { .. }
            | Self::Check { .. }
            | Self::TakeOver { .. }
            | Self::Adopt { .. }
            | Self::Create { .. }
            | Self::Copy { .. }
            | Self::Manifest { .. }
            | Self::Convert { .. }
            | Self::Paste { .. }
            | Self::Install { .. }
            | Self::Accept { .. } => true,
            Self::Reachable { .. } | Self::WelcomeRepository { .. } => false,
        }
    }
    /// The plan's name, used in a failure the host reports at a GitHub App.
    pub(super) fn name(&self) -> &'static [u8] {
        match self {
            Self::Manifest { .. } => b"manifest",
            Self::Convert { .. } => b"convert",
            Self::Paste { .. } => b"paste",
            Self::Install { .. } => b"install",
            Self::Accept { .. } => b"accept",
            Self::Reconcile { .. } => b"reconcile",
            Self::Check { .. } => b"check",
            Self::TakeOver { .. } => b"take-over",
            Self::Adopt { .. } => b"adopt",
            Self::Create { .. } => b"create",
            Self::Copy { .. } => b"copy",
            Self::Reachable { .. } => b"reachable",
            Self::WelcomeRepository { .. } => b"welcome-repository",
        }
    }
    /// The dialects the plan is for.
    pub(super) fn dialect(&self) -> Dialect {
        match self {
            Self::Manifest { .. }
            | Self::Convert { .. }
            | Self::Paste { .. }
            | Self::Install { .. }
            | Self::Accept { .. }
            | Self::WelcomeRepository { .. } => Dialect::GitHub,
            Self::Reconcile { .. } | Self::Reachable { .. } => Dialect::Both,
            Self::Check { .. }
            | Self::TakeOver { .. }
            | Self::Adopt { .. }
            | Self::Create { .. }
            | Self::Copy { .. } => Dialect::Forgejo,
        }
    }
}
pub(super) enum Dialect {
    Forgejo,
    GitHub,
    Both,
}
/// Runtime forge membership (skein/docs/design/forge/setup/README.md, 4.3).
#[derive(Clone, Debug)]
#[cfg_attr(
    not(target_arch = "wasm32"),
    expect(clippy::large_enum_variant, reason = "runtime Add takes the forge settings as one owned value")
)]
pub enum Request {
    /// Takes a forge while the host runs; invalid settings, held numbers and excess forges are ignored.
    Add(super::settings::Forge),
    /// Ends the forge's runs with their Stop, aborts its connections and drops it.
    Remove {
        forge: u16,
    },
    Run {
        run: Token,
        plan: Plan,
    },
    Answer {
        run: Token,
        answer: Answer,
    },
    /// Ends every run unheard and aborts every connection; `Event::Closed` follows.
    Close,
    /// A close that does not wait (programming-model.md, 5.2): each run ends at once
    /// with its one `Event::Stop`, as at its deadline, then as `Close`. A close after it
    /// changes nothing, and so does an abort after a close, which aborted everything.
    Abort,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Answer {
    Read(Option<Secret>),
    Written,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Need {
    Read(Item),
    Write { item: Item, bytes: Secret },
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Event {
    Need { run: Token, need: Need },
    Done { run: Token, outcome: Outcome },
    Stop { run: Token, failure: Failure },
    Said { run: Token, words: Box<[u8]> },
    Closed,
}
