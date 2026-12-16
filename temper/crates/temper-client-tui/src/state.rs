//! The TUI's own state beside the client root (temper/docs/design/client/tui/pages/README.md and temper/docs/design/client/tui/box.md and temper/docs/design/client/sign-in.md, 1.1).
use crate::{BoxEnd, BoxLine, BoxStage, Row, Scheme, Tab, limits, theme::ThemeChoice};
use alloc::boxed::Box;
use jig_client::contract::{ObjectKey, TurnName};
use skein_lib::{Duration, List, Lru, Map, Queue, Secret, Set, Wall, bytes::copy_of};
use temper_client_domain::{Address, Domain};
use temper_client_view_parts::shared::NeedTarget;

/// The thinking preference kept in the TUI's small store (temper/docs/design/client/tui/pages/config.md, 2).
pub const THINKING_KEY: &[u8] = b"thinking";

const LAUNCHPAD_WAIT: Duration = Duration::from_secs(3);

pub(crate) fn home_project(root: &Domain) -> Option<u32> {
    let project = root.pages().project()?;
    if *root.pages().address() == (Address::Home { project }) { Some(project) } else { None }
}

pub(crate) fn bare_word(value: &[u8]) -> bool {
    !value.is_empty() && !value.starts_with(b"/") && unbroken_word(value)
}

#[expect(clippy::disallowed_methods, reason = "commands reject Unicode whitespace in UTF-8 composer words")]
pub(crate) fn unbroken_word(value: &[u8]) -> bool {
    let Ok(value) = core::str::from_utf8(value) else { return false };
    for character in value.chars() {
        if character.is_whitespace() {
            return false;
        }
    }
    true
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Download {
    pub since: Wall,
    pub first_byte: Option<Wall>,
    pub last_growth: Wall,
}

#[derive(Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the TUI holds independent sign-in, credential, front and note facts"
)]
pub struct Tui {
    address: crate::Origin,
    handshake: Option<Handshake>,
    field: Box<[u8]>,
    command_words: Box<[u8]>,
    file_directory: Box<[u8]>,
    file_input: Option<FileInput>,
    bare_word_aside: bool,
    pastes: crate::paste::Pastes,
    kept_words: Lru<BoxKey, Draft>,
    signing: Signing,
    local: Local,
    browser: Option<Browser>,
    listener_opening: bool,
    pasted: bool,
    signed_out: bool,
    unkept: bool,
    linked: bool,
    openings: u64,
    revision: u64,
    written: u64,
    columns: u16,
    body_rows: u16,
    history_padding: u16,
    follows_end: bool,
    aside: Option<ObjectKey>,
    offers_aside: Map<u64, u32>,
    offer_refusal_aside: Option<(u64, usize)>,
    reply_aside: Option<TurnName>,
    notice: Option<Notice>,
    closing: Option<Closing>,
    closed_chats: Queue<u64>,
    lending: Option<Lending>,
    logins_taken: Set<u32>,
    focus: u64,
    box_written: u64,
    picked: Option<(Row, bool)>,
    kept_pick: Option<(u32, Row, bool)>,
    wanted_chat: Option<u64>,
    place: Option<ComposerPlace>,
    boxed: bool,
    front: bool,
    plain: bool,
    version: Box<[u8]>,
    set_up: bool,
    me_read: bool,
    box_log_path: Box<[u8]>,
    site: Box<[u8]>,
    download: Option<Download>,
    starting: Queue<Box<[u8]>>,
    box_stage: BoxStage,
    stop_asked: bool,
    printed: Option<Secret>,
    link_live: bool,
    first_live: Option<Wall>,
    launchpad_ended: bool,
    last_linked: Option<bool>,
    link_not_opened: bool,
    box_log: Queue<Box<[u8]>>,
    restarting: Option<Box<[u8]>>,
    gave_up: Option<Box<[u8]>>,
    quitting: bool,
    log_shown: bool,
    calls_shown: bool,
    walk: Option<Walk>,
    tabs: Tabs,
    keys_shown: bool,
    not_opened: Option<Box<[u8]>>,
    thinking_shown: bool,
    theme_choice: ThemeChoice,
    terminal_scheme: Option<Scheme>,
    theme_list: bool,
    talk_list: bool,
    waiting_pick: Option<crate::WaitingPick>,
    proposals_aside: List<ObjectKey>,
}
/// The launchpad's seating, kept with its pick (temper/docs/design/client/tui/pages/launchpad.md, 7).
#[derive(Debug)]
struct Tabs {
    project: Option<u32>,
    open: Tab,
    closed: bool,
    first: usize,
}
impl Tabs {
    const fn new(project: Option<u32>) -> Self {
        Self { project, open: Tab::Chats, closed: false, first: 0 }
    }
}

/// A TUI chat before its first message (temper/docs/design/client/tui/pages/README.md, 2).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum ComposerPlace {
    Ask,
    NewChat,
}

/// Which box owns unsent words (temper/docs/design/client/tui/pages/README.md, 1).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum BoxKey {
    Launchpad,
    Chat { task: u64 },
    Talk { task: u64 },
    Place { place: ComposerPlace },
}

/// The login lent until its end (client/tui/box.md, Lending its terminal).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Lending {
    pub number: u32,
    pub name: Box<[u8]>,
    pub unlend: bool,
}
/// The box's state, given up winning (temper/docs/design/client/tui/box.md).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BoxState<'a> {
    Running,
    Starting { name: &'a [u8] },
    Restarting { step: &'a [u8] },
    Stopping,
    Stopped { end: BoxEnd },
    GaveUp { step: &'a [u8] },
}
/// The sign-in from the engine's link (temper/docs/design/client/tui/pages/README.md).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Local {
    Idle,
    Signing,
    Ended,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Browser {
    Opening,
    Opened,
    None,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Signing {
    Idle,
    Refused(Refusal),
    Asked,
    Answered { lost: bool },
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Refusal {
    NotALink,
    OtherAddress { address: Box<[u8]> },
}
/// A chat confirmed closed here, until its answer or another screen (client/tui/pages/chat.md, 1).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Closing {
    pub task: u64,
    pub project: u32,
    pub title: Option<Box<[u8]>>,
    pub from: CloseFrom,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CloseFrom {
    Chat,
    Row { next: Option<Row> },
}
/// A box's unsent value and the text its placeholders stand for.
#[derive(Debug)]
pub struct Draft {
    pub words: Box<[u8]>,
    pub pastes: crate::paste::Pastes,
}

/// The terminal's local file commands, path box and downloads pane (temper/docs/design/client/tui/pages/README.md, 2).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum FileInput {
    Commands,
    Downloads { selected: Option<u64> },
    Path { value: Box<[u8]>, phase: PathPhase },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PathPhase {
    Editing,
    Reading,
    Refused,
}

/// A one-line notice on the quiet line (temper/docs/design/client/tui/pages/README.md).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Notice {
    Started { name: Box<[u8]> },
    Unknown { words: Box<[u8]> },
    NoChange { task: u64 },
    SigningIn,
    Keys,
    PasteTooLong,
    NotPasted { over: u64 },
    NotSent { over: u64 },
    SendAfterRead,
    SendAfterMessage,
    SendAfterFiles,
    UnreadChat,
    NoMessage,
    NoFiles,
    FileUnavailable,
    DownloadsUnavailable,
    DownloadSaved { path: Box<[u8]> },
    FilePathTooLong,
    InvalidMessage,
    NoReply,
    LoginSignedIn,
    LoginCancelled,
    LoginNotFinished,
    Left { name: Box<[u8]>, minutes: u64, cost: Option<u64> },
    Closed { task: u64, title: Option<Box<[u8]>> },
    CloseFailed { outcome: jig_client::Outcome },
    RenameFailed { outcome: jig_client::Outcome },
    NoRole { project: Box<[u8]>, words: Box<[u8]> },
    NoProject { words: Box<[u8]> },
    Theme { choice: ThemeChoice, terminal: Option<Scheme> },
    DialSaved { project: Box<[u8]>, position: temper_client_domain::pages::how::ReachDial },
    DialUnchanged,
    StatusAgentSaved { project: Box<[u8]>, on: bool },
    StatusAgentUnchanged,
    RunConfinementSaved { project: Box<[u8]>, on: bool },
    RunConfinementUnchanged,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Told {
    FileInput {
        input: Option<FileInput>,
    },
    Handshake {
        failed: Option<Handshake>,
    },
    /// A chat before its first words, over the root's page (client/tui/pages/README.md, 2).
    Place {
        place: Option<ComposerPlace>,
    },
    Lending {
        number: u32,
        name: Box<[u8]>,
    },
    Waiting {
        pick: Option<crate::WaitingPick>,
    },
    Unlend,
    Lent,
    Send,
    Walk {
        first: NeedTarget,
    },
    Walked {
        target: NeedTarget,
    },
    EndWalk,
    Tab {
        tab: Tab,
    },
    ClosedChats {
        shown: bool,
    },
    Keys {
        shown: bool,
    },
    Window {
        first: usize,
    },
    /// The forges document's printed-link sign-in (client/tui/box-web.md, 1).
    Linked {
        linked: bool,
    },
    LinkNotOpened,
    NotOpened {
        address: Option<Box<[u8]>>,
    },
    Size {
        columns: u16,
    },
    /// Room left by the top and bottom bands, before seating the chat's waiting list.
    Body {
        rows: u16,
    },
    /// Blank rows above a short conversation laid at the body's bottom.
    HistoryPadding {
        rows: u16,
    },
    /// Whether the host's conversation body follows the end.
    Following {
        end: bool,
    },
    Went,
    LaunchpadHidden {
        project: u32,
    },
    LaunchpadShown {
        project: Option<u32>,
    },
    Closing {
        chat: Option<Closing>,
    },
    Closed {
        task: u64,
    },
    FocusBox,
    ReplacedBox,
    Picked {
        row: Option<Row>,
        in_list: bool,
    },
    WantChat {
        task: Option<u64>,
    },
    Boxed,
    Cleared,
    BareWordAside {
        aside: bool,
    },
    Aside {
        object: Option<ObjectKey>,
    },
    OffersAside {
        chat: u64,
        through: u32,
        refusal: Option<usize>,
    },
    ShowOffers {
        chat: u64,
    },
    ReplyAside {
        turn: TurnName,
    },
    Notice {
        notice: Option<Notice>,
    },
    Local {
        local: Local,
    },
    Typed {
        value: Box<[u8]>,
    },
    /// Replace the no-project composer without changing the sign-in field.
    CommandWords {
        value: Box<[u8]>,
    },
    Refused {
        refusal: Refusal,
    },
    Asked,
    Browse,
    Listener {
        opening: bool,
    },
    Opened {
        opened: bool,
    },
    Answered {
        lost: bool,
    },
    Link {
        link: jig_client::Link,
        at: Wall,
    },
    /// A frame drew the launchpad after its start wait.
    LaunchpadWaitEnded,
    Kept {
        written: bool,
    },
    Front {
        set_up: bool,
        box_log: Box<[u8]>,
        site: Box<[u8]>,
    },
    /// The root has read `me` in front at least once in this run.
    MeRead,
    /// The authority of the first local link handed by the box.
    Address {
        address: crate::Origin,
    },
    Stage {
        stage: BoxStage,
        at: Wall,
    },
    BoxLine {
        line: BoxLine,
    },
    Quitting,
    Stay,
    Log,
    Calls,
    Thinking {
        shown: bool,
    },
    Theme {
        choice: ThemeChoice,
        terminal: Option<Scheme>,
    },
    TalkList {
        open: bool,
    },
    ProposalAside {
        object: ObjectKey,
    },
    ThemeList {
        open: bool,
    },
}
/// The last TLS failure's words (temper/docs/design/client/tui/host.md, 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handshake {
    Untrusted,
    Expired,
    NotYetValid,
    OtherName,
    Failed,
}

impl Tui {
    #[must_use]
    pub fn new(address: &crate::Origin) -> Tui {
        Tui {
            address: address.clone(),
            handshake: None,
            field: copy_of(b""),
            command_words: Box::default(),
            file_directory: Box::default(),
            file_input: None,
            bare_word_aside: false,
            pastes: crate::paste::Pastes::empty(),
            kept_words: Lru::with_capacity(limits::KEPT),
            signing: Signing::Idle,
            local: Local::Idle,
            browser: None,
            listener_opening: false,
            pasted: false,
            signed_out: false,
            unkept: false,
            linked: false,
            openings: 1,
            revision: 0,
            written: 0,
            columns: 0,
            body_rows: 0,
            history_padding: 0,
            follows_end: false,
            aside: None,
            offers_aside: Map::uncapped(),
            offer_refusal_aside: None,
            reply_aside: None,
            notice: None,
            closing: None,
            closed_chats: Queue::with_capacity(limits::CLOSED_CHATS),
            lending: None,
            logins_taken: Set::with_capacity(u32::MAX),
            focus: 1,
            box_written: 0,
            front: false,
            plain: false,
            version: Box::default(),
            set_up: false,
            me_read: false,
            box_log_path: Box::default(),
            site: Box::default(),
            download: None,
            starting: Queue::with_capacity(limits::STARTING),
            box_stage: BoxStage::Finding,
            stop_asked: false,
            printed: None,
            link_live: false,
            first_live: None,
            launchpad_ended: false,
            last_linked: None,
            link_not_opened: false,
            box_log: Queue::with_capacity(limits::BOX_LOG),
            restarting: None,
            gave_up: None,
            quitting: false,
            log_shown: false,
            calls_shown: false,
            walk: None,
            tabs: Tabs::new(None),
            keys_shown: false,
            not_opened: None,
            picked: None,
            kept_pick: None,
            wanted_chat: None,
            place: None,
            boxed: false,
            thinking_shown: false,
            theme_choice: ThemeChoice::Auto,
            terminal_scheme: None,
            theme_list: false,
            talk_list: false,
            waiting_pick: None,
            proposals_aside: List::uncapped(),
        }
    }
    #[must_use]
    pub const fn handshake(&self) -> Option<Handshake> {
        self.handshake
    }
    #[must_use]
    pub fn address(&self) -> &crate::Origin {
        &self.address
    }
    #[must_use]
    pub fn field(&self) -> &[u8] {
        &self.field
    }
    /// Words in the command-only composer while no project is selected.
    #[must_use]
    pub fn command_words(&self) -> &[u8] {
        &self.command_words
    }

    /// Set before the first frame; the host resolves relative paths from these bytes.
    pub fn file_directory(&mut self, directory: Box<[u8]>) {
        self.file_directory = directory;
    }

    pub(crate) fn working_directory(&self) -> &[u8] {
        &self.file_directory
    }

    #[must_use]
    pub const fn file_input(&self) -> Option<&FileInput> {
        self.file_input.as_ref()
    }

    pub(crate) const fn bare_word_aside(&self) -> bool {
        self.bare_word_aside
    }

    /// Keep a dismissed list aside until the launchpad's box stops holding a bare word
    /// (temper/docs/design/client/tui/pages/launchpad.md, 7, *Commands from a bare word*).
    pub fn sync_bare_word(&mut self, root: &Domain) {
        if !self.bare_word_aside || self.place.is_some() || home_project(root).is_none() {
            return;
        }
        let value = match root.pages().chats() {
            Some(chats) => &chats.words,
            None => &self.command_words,
        };
        if !bare_word(value) {
            self.step(Told::BareWordAside { aside: false });
        }
    }
    #[must_use]
    pub const fn pastes(&self) -> &crate::paste::Pastes {
        &self.pastes
    }
    pub const fn pastes_mut(&mut self) -> &mut crate::paste::Pastes {
        &mut self.pastes
    }
    /// Keep a box's unsent words and pastes in this run only. An empty box takes no slot.
    pub fn keep_words(&mut self, key: BoxKey, draft: Draft) {
        if draft.words.is_empty() {
            self.kept_words.remove(key);
        } else {
            self.kept_words.insert(key, draft);
        }
    }
    /// Once a box stands again, its draft belongs to it, not the table.
    #[must_use]
    pub fn take_words(&mut self, key: BoxKey) -> Option<Draft> {
        self.kept_words.remove(key)
    }
    #[must_use]
    pub const fn signing(&self) -> &Signing {
        &self.signing
    }
    #[must_use]
    pub const fn local(&self) -> Local {
        self.local
    }
    #[must_use]
    pub(crate) const fn listener_opening(&self) -> bool {
        self.listener_opening
    }
    #[must_use]
    pub const fn browser(&self) -> Option<Browser> {
        self.browser
    }
    #[must_use]
    pub const fn pasted(&self) -> bool {
        self.pasted
    }
    #[must_use]
    pub const fn signed_out(&self) -> bool {
        self.signed_out
    }
    #[must_use]
    pub const fn unkept(&self) -> bool {
        self.unkept
    }
    #[must_use]
    pub const fn openings(&self) -> u64 {
        self.openings
    }
    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }
    pub(crate) const fn written(&self) -> u64 {
        self.written
    }
    /// Whether every call is shown, for this TUI run only.
    #[must_use]
    pub const fn calls_shown(&self) -> bool {
        self.calls_shown
    }
    #[must_use]
    pub const fn columns(&self) -> u16 {
        self.columns
    }
    /// Rows available to the body in the last frame, or zero before the first frame.
    #[must_use]
    pub const fn body_rows(&self) -> u16 {
        self.body_rows
    }

    #[must_use]
    pub const fn history_padding(&self) -> u16 {
        self.history_padding
    }

    #[must_use]
    pub const fn follows_end(&self) -> bool {
        self.follows_end
    }
    #[must_use]
    pub const fn aside(&self) -> Option<ObjectKey> {
        self.aside
    }

    pub(crate) fn offers_aside(&self, chat: u64) -> Option<u32> {
        self.offers_aside.get(&chat).copied()
    }

    pub(crate) fn offer_refusal_hidden(&self, chat: u64, count: usize) -> bool {
        self.offer_refusal_aside == Some((chat, count))
    }

    pub(crate) fn hide_offer_refusal(&mut self, chat: u64, count: usize) -> bool {
        let changed = !self.offer_refusal_hidden(chat, count);
        self.offer_refusal_aside = Some((chat, count));
        changed
    }
    #[must_use]
    pub const fn reply_aside(&self) -> Option<TurnName> {
        self.reply_aside
    }
    #[must_use]
    pub fn lending(&self) -> Option<&Lending> {
        self.lending.as_ref()
    }
    #[must_use]
    pub fn login_taken(&self, number: u32) -> bool {
        self.logins_taken.contains(&number)
    }
    #[must_use]
    pub fn notice(&self) -> Option<&Notice> {
        self.notice.as_ref()
    }
    #[must_use]
    pub fn closing(&self) -> Option<&Closing> {
        self.closing.as_ref()
    }

    #[must_use]
    pub fn closed_chat(&self, task: u64) -> bool {
        for closed in &self.closed_chats {
            if *closed == task {
                return true;
            }
        }
        false
    }

    #[must_use]
    pub const fn focus(&self) -> u64 {
        self.focus
    }
    #[must_use]
    pub const fn box_written(&self) -> u64 {
        self.box_written
    }
    /// The terminal and build facts of the two-line header (client/tui/pages/header.md).
    pub fn header(&mut self, plain: bool, version: Box<[u8]>) {
        self.plain = plain;
        self.version = version;
    }
    #[must_use]
    pub const fn plain(&self) -> bool {
        self.plain
    }
    #[must_use]
    pub fn version(&self) -> &[u8] {
        &self.version
    }
    #[must_use]
    pub const fn front(&self) -> bool {
        self.front
    }
    #[must_use]
    pub const fn set_up(&self) -> bool {
        self.set_up
    }
    #[must_use]
    pub const fn me_read(&self) -> bool {
        self.me_read
    }
    #[must_use]
    pub fn box_log(&self) -> &[u8] {
        &self.box_log_path
    }
    #[must_use]
    pub const fn printed(&self) -> Option<&Secret> {
        self.printed.as_ref()
    }
    /// The printed link while live: no sign-in by it seen since its `link` line.
    #[must_use]
    pub const fn live_link(&self) -> Option<&Secret> {
        if self.link_live { self.printed.as_ref() } else { None }
    }
    #[must_use]
    pub const fn last_linked(&self) -> Option<bool> {
        self.last_linked
    }
    #[must_use]
    pub const fn link_not_opened(&self) -> bool {
        self.link_not_opened
    }
    #[expect(clippy::disallowed_methods, reason = "the borrowed log iterator maps each owned line through Box::as_ref")]
    pub fn box_lines(&self) -> impl Iterator<Item = &[u8]> {
        self.box_log.iter().map(Box::as_ref)
    }
    #[must_use]
    pub const fn box_stage(&self) -> &BoxStage {
        &self.box_stage
    }
    pub(crate) const fn stop_asked(&self) -> bool {
        self.stop_asked
    }
    #[must_use]
    pub fn box_state(&self) -> BoxState<'_> {
        if let Some(step) = &self.gave_up {
            return BoxState::GaveUp { step };
        }
        match self.box_stage {
            BoxStage::Ended { end } => BoxState::Stopped { end },
            BoxStage::Stopping => BoxState::Stopping,
            BoxStage::Finding
            | BoxStage::Fetching { .. }
            | BoxStage::Starting
            | BoxStage::Running
            | BoxStage::Failed { .. } => match &self.restarting {
                Some(step) => BoxState::Restarting { step },
                None => match self.starting.iter().next() {
                    Some(name) => BoxState::Starting { name },
                    None => BoxState::Running,
                },
            },
        }
    }
    #[must_use]
    pub fn site(&self) -> &[u8] {
        &self.site
    }
    pub(crate) const fn download(&self) -> Option<Download> {
        self.download
    }
    fn stage(&mut self, stage: BoxStage, at: Wall) -> bool {
        let before = match &self.box_stage {
            BoxStage::Ended { .. } => return false,
            BoxStage::Failed { .. } => {
                let BoxStage::Ended { .. } = &stage else { return false };
                None
            }
            BoxStage::Fetching { done, .. } => Some(*done),
            BoxStage::Finding | BoxStage::Starting | BoxStage::Running | BoxStage::Stopping => None,
        };
        let (stage, download) = match stage {
            BoxStage::Failed { why } => {
                let first = skein_lib::bytes::find(&why, b"\n").unwrap_or(why.len());
                let end = first.min(usize::try_from(limits::LOG_LINE).expect("log bound fits memory"));
                (BoxStage::Failed { why: copy_of(why.get(..end).expect("bounded first line")) }, None)
            }
            BoxStage::Fetching { done, .. } => {
                let mut download = self.download.unwrap_or(Download { since: at, first_byte: None, last_growth: at });
                if done > 0 && download.first_byte.is_none() {
                    download.first_byte = Some(at);
                }
                if let Some(before) = before
                    && done > before
                {
                    download.last_growth = at;
                }
                (stage, Some(download))
            }
            BoxStage::Finding
            | BoxStage::Starting
            | BoxStage::Running
            | BoxStage::Stopping
            | BoxStage::Ended { .. } => (stage, None),
        };
        let changed = self.box_stage != stage || self.download != download;
        self.download = download;
        if stage == BoxStage::Stopping {
            self.stop_asked = true;
        }
        self.box_stage = stage;
        changed
    }
    #[must_use]
    pub const fn quitting(&self) -> bool {
        self.quitting
    }
    #[must_use]
    pub const fn log_shown(&self) -> bool {
        self.log_shown
    }
    #[must_use]
    pub fn walk(&self) -> Option<&Walk> {
        self.walk.as_ref()
    }
    #[must_use]
    pub const fn tab(&self) -> Tab {
        self.tabs.open
    }
    #[must_use]
    pub const fn closed_chats_shown(&self) -> bool {
        self.tabs.closed
    }
    #[must_use]
    pub(crate) const fn keys_shown(&self) -> bool {
        self.keys_shown
    }
    #[must_use]
    pub(crate) const fn window_first(&self) -> usize {
        self.tabs.first
    }
    #[must_use]
    pub fn not_opened(&self) -> Option<&[u8]> {
        self.not_opened.as_deref()
    }
    /// The person’s preference for showing agent thinking in conversations.
    #[must_use]
    pub const fn thinking_shown(&self) -> bool {
        self.thinking_shown
    }
    #[must_use]
    pub const fn theme_choice(&self) -> ThemeChoice {
        self.theme_choice
    }
    #[must_use]
    pub const fn terminal_scheme(&self) -> Option<Scheme> {
        self.terminal_scheme
    }
    #[must_use]
    pub const fn theme_list(&self) -> bool {
        self.theme_list
    }
    #[must_use]
    pub const fn talk_list(&self) -> bool {
        self.talk_list
    }
    #[must_use]
    pub const fn waiting_pick(&self) -> Option<crate::WaitingPick> {
        self.waiting_pick
    }
    #[must_use]
    pub fn proposal_aside(&self, object: &ObjectKey) -> bool {
        self.proposals_aside.as_slice().contains(object)
    }
    fn clear_launchpad(&mut self) -> bool {
        let changed = self.walk.is_some() || self.not_opened.is_some() || self.theme_list || self.talk_list;
        self.walk = None;
        self.theme_list = false;
        self.talk_list = false;
        self.not_opened = None;
        self.waiting_pick.take().is_some() || changed
    }
    fn box_line(&mut self, line: BoxLine) -> bool {
        match line {
            BoxLine::Starting { name } => {
                if self.starting.room() == 0 {
                    return false;
                }
                for kept in &self.starting {
                    if kept == &name {
                        return false;
                    }
                }
                self.starting.push(name);
                true
            }
            BoxLine::Started { name } | BoxLine::Dormant { name } => {
                let mut changed = false;
                for _ in 0..self.starting.len() {
                    let kept = self.starting.pop().expect("one name per counted entry");
                    if kept == name {
                        changed = true;
                    } else {
                        self.starting.push(kept);
                    }
                }
                changed
            }
            BoxLine::Link { url } => {
                let changed = self.printed.as_ref() != Some(&url) || !self.link_live;
                self.printed = Some(url);
                self.link_live = true;
                changed
            }
            BoxLine::Log { line } => {
                if self.box_log.room() == 0 {
                    self.box_log.pop().expect("a full log has an oldest line");
                }
                self.box_log.push(line);
                true
            }
            BoxLine::Restarting { step } => {
                let changed = self.restarting.as_ref() != Some(&step);
                self.restarting = Some(step);
                changed
            }
            BoxLine::Running { step } => {
                if self.restarting.as_ref() == Some(&step) {
                    self.restarting = None;
                    true
                } else {
                    false
                }
            }
            BoxLine::GaveUp { step } => {
                if self.gave_up.is_none() {
                    self.gave_up = Some(step);
                    true
                } else {
                    false
                }
            }
        }
    }
    #[must_use]
    pub const fn place(&self) -> Option<ComposerPlace> {
        self.place
    }
    #[must_use]
    pub const fn picked(&self) -> Option<(Row, bool)> {
        self.picked
    }
    #[must_use]
    pub const fn wanted_chat(&self) -> Option<u64> {
        self.wanted_chat
    }
    #[expect(clippy::manual_map, reason = "step code constructs the optional pick without a closure")]
    fn set_pick(&mut self, row: Option<Row>, in_list: bool) -> bool {
        let picked = match row {
            Some(row) => Some((row, in_list)),
            None => None,
        };
        let list_focused = match picked {
            Some((_, held)) => held,
            None => false,
        };
        if !list_focused && let Some((_, true)) = self.picked {
            self.focus = self.focus.saturating_add(1);
        }
        let changed = self.picked != picked;
        self.picked = picked;
        changed
    }
    #[must_use]
    pub const fn boxed(&self) -> bool {
        self.boxed
    }
    fn empty(&mut self) {
        self.field = copy_of(b"");
        self.written = self.written.saturating_add(1);
    }
    fn set_local(&mut self, local: Local) -> bool {
        let mut changed = self.local != local;
        if local == Local::Ended {
            if self.local != Local::Ended {
                let focus = self.focus.saturating_add(1);
                changed |= self.focus != focus;
                self.focus = focus;
            }
            changed |= self.signing != Signing::Idle || self.pasted || !self.field.is_empty();
            if !self.field.is_empty() {
                self.empty();
            }
            self.signing = Signing::Idle;
            self.pasted = false;
        }
        self.local = local;
        changed
    }
    pub(crate) fn launchpad_deadline(&self) -> Option<Wall> {
        let at = self.first_live?;
        if self.launchpad_ended {
            return None;
        }
        Some(Wall::from_nanos(at.as_nanos().saturating_add(LAUNCHPAD_WAIT.as_nanos())))
    }
    fn set_link(&mut self, link: jig_client::Link, at: Wall) -> bool {
        let first = link == jig_client::Link::Live && self.first_live.is_none();
        if first {
            self.first_live = Some(at);
        }
        match link {
            jig_client::Link::SignedOut => {
                if self.linked {
                    self.signing = Signing::Idle;
                    self.browser = None;
                    self.pasted = false;
                    self.empty();
                    self.linked = false;
                    self.signed_out = true;
                    self.place = None;
                    self.openings = self.openings.saturating_add(1);
                    self.focus = self.focus.saturating_add(1);
                    true
                } else {
                    false
                }
            }
            jig_client::Link::Starting
            | jig_client::Link::Live
            | jig_client::Link::Offline
            | jig_client::Link::OutOfDate => {
                if !self.linked {
                    self.focus = self.focus.saturating_add(1);
                }
                let changed = self.signing != Signing::Idle
                    || !self.field.is_empty()
                    || !self.linked
                    || self.signed_out
                    || self.local != Local::Idle;
                if changed {
                    self.empty();
                }
                self.signing = Signing::Idle;
                self.local = Local::Idle;
                self.linked = true;
                self.signed_out = false;
                changed || first
            }
        }
    }
    #[expect(clippy::too_many_lines, reason = "one dispatch updates the TUI's independent surface facts")]
    pub fn step(&mut self, told: Told) {
        let changed = match told {
            Told::Handshake { failed } => {
                let changed = self.handshake != failed;
                self.handshake = failed;
                changed
            }
            Told::Place { place } => {
                let changed = self.place != place;
                self.place = place;
                if changed {
                    self.focus = self.focus.saturating_add(1);
                }
                changed
            }
            Told::Lending { number, name } => {
                self.logins_taken.insert(number).expect("at most every login number");
                self.lending = Some(Lending { number, name, unlend: false });
                true
            }
            Told::Unlend => match &mut self.lending {
                Some(lending) => {
                    let changed = !lending.unlend;
                    lending.unlend = true;
                    changed
                }
                None => false,
            },
            Told::Lent => self.lending.take().is_some(),
            Told::Waiting { pick } => core::mem::replace(&mut self.waiting_pick, pick) != pick,
            Told::TalkList { open } => {
                let changed = self.talk_list != open;
                self.talk_list = open;
                changed
            }
            Told::ProposalAside { object } => {
                if self.proposal_aside(&object) {
                    false
                } else {
                    self.proposals_aside.push(object).expect("set aside cards fit memory");
                    true
                }
            }
            Told::Send => {
                let changed = self.link_not_opened;
                self.link_not_opened = false;
                changed
            }
            Told::Walk { first } => {
                let changed = match &self.walk {
                    Some(walk) => walk.first != first || !walk.shown.is_empty(),
                    None => true,
                };
                self.walk = Some(Walk { first, shown: List::with_capacity(limits::WALK) });
                changed
            }
            Told::Walked { target } => match &mut self.walk {
                Some(walk) if !walk.shown(&target) && walk.shown.room() > 0 => {
                    walk.shown.push(target).expect("room for a shown need");
                    true
                }
                Some(_) | None => false,
            },
            Told::EndWalk => self.walk.take().is_some(),
            Told::Tab { tab } => {
                if self.tabs.open == tab {
                    false
                } else {
                    self.tabs.open = tab;
                    self.tabs.first = 0;
                    self.set_pick(None, false);
                    true
                }
            }
            Told::ClosedChats { shown } => {
                let changed = self.tabs.closed != shown;
                self.tabs.closed = shown;
                changed
            }
            Told::Keys { shown } => core::mem::replace(&mut self.keys_shown, shown) != shown,
            Told::Window { first } => {
                let changed = self.tabs.first != first;
                self.tabs.first = first;
                changed
            }
            Told::Linked { linked } => {
                let changed = self.last_linked != Some(linked);
                if linked && self.last_linked != Some(true) {
                    self.link_live = false;
                }
                self.last_linked = Some(linked);
                changed
            }
            Told::LinkNotOpened => {
                let changed = !self.link_not_opened;
                self.link_not_opened = true;
                changed
            }
            Told::NotOpened { address } => {
                let changed = self.not_opened != address;
                self.not_opened = address;
                changed
            }
            Told::MeRead => {
                let changed = self.front && !self.me_read;
                self.me_read |= self.front;
                changed
            }
            Told::Front { set_up, box_log, site } => {
                let changed = !self.front || self.set_up != set_up || self.box_log_path != box_log || self.site != site;
                self.front = true;
                self.set_up = set_up;
                self.box_log_path = box_log;
                self.site = site;
                changed
            }
            Told::Address { address } => {
                let changed = self.address != address;
                self.address = address;
                changed
            }
            Told::Stage { stage, at } => self.stage(stage, at),
            Told::BoxLine { line } => self.box_line(line),
            Told::Quitting => {
                let changed = !self.quitting;
                self.quitting = true;
                changed
            }
            Told::Stay => {
                let changed = self.quitting;
                self.quitting = false;
                changed
            }
            Told::Log => {
                let changed = !self.log_shown;
                self.log_shown = true;
                changed
            }
            Told::Calls => {
                self.calls_shown = !self.calls_shown;
                true
            }
            Told::Size { columns } => {
                let changed = self.columns != columns;
                self.columns = columns;
                changed
            }
            Told::HistoryPadding { rows } => {
                let changed = self.history_padding != rows;
                self.history_padding = rows;
                changed
            }
            Told::Body { rows } => {
                let changed = self.body_rows != rows;
                self.body_rows = rows;
                changed
            }
            Told::Following { end } => {
                let changed = self.follows_end != end;
                self.follows_end = end;
                changed
            }
            Told::Closing { chat } => {
                let changed = self.closing != chat;
                self.closing = chat;
                changed
            }
            Told::Closed { task } => {
                if self.closed_chat(task) {
                    false
                } else {
                    if self.closed_chats.len() == limits::CLOSED_CHATS {
                        self.closed_chats.pop();
                    }
                    self.closed_chats.push(task);
                    true
                }
            }
            Told::Went => {
                self.offer_refusal_aside = None;
                self.closing = None;
                let focus = self.focus.saturating_add(1);
                let written = self.box_written.saturating_add(1);
                let changed = self.focus != focus
                    || self.box_written != written
                    || self.log_shown
                    || self.link_not_opened
                    || self.picked.is_some()
                    || self.wanted_chat.is_some();
                let cleared = self.clear_launchpad();
                let hid_keys = core::mem::replace(&mut self.keys_shown, false);
                self.log_shown = false;
                self.link_not_opened = false;
                self.picked = None;
                self.wanted_chat = None;
                self.focus = focus;
                self.command_words = Box::default();
                self.box_written = written;
                changed || cleared || hid_keys
            }
            Told::FocusBox => {
                self.focus = self.focus.saturating_add(1);
                true
            }
            Told::ReplacedBox => {
                self.focus = self.focus.saturating_add(1);
                self.box_written = self.box_written.saturating_add(1);
                true
            }
            Told::LaunchpadHidden { project } => {
                self.kept_pick = None;
                if let Some((row, in_list)) = self.picked {
                    self.kept_pick = Some((project, row, in_list));
                }
                let hid_keys = core::mem::replace(&mut self.keys_shown, false);
                self.set_pick(None, false) || hid_keys
            }
            Told::LaunchpadShown { project } => {
                let changed = self.tabs.project != project;
                if changed {
                    self.tabs = Tabs::new(project);
                }
                let picked = match self.kept_pick.take() {
                    Some((held, row, in_list)) if project == Some(held) => self.set_pick(Some(row), in_list),
                    Some(_) | None => changed && self.set_pick(None, false),
                };
                changed || picked
            }
            Told::Picked { row, in_list } => self.set_pick(row, in_list),
            Told::WantChat { task } => {
                let changed = self.wanted_chat != task;
                self.wanted_chat = task;
                changed
            }
            Told::Boxed => {
                let changed = !self.boxed;
                self.boxed = true;
                changed
            }
            Told::CommandWords { value } => {
                let changed = self.command_words != value;
                self.command_words = value;
                changed
            }
            Told::Cleared => {
                let cleared = self.set_pick(None, false) | self.clear_launchpad();
                self.command_words = Box::default();
                let written = self.box_written.saturating_add(1);
                let changed = self.box_written != written || self.log_shown || self.link_not_opened;
                self.log_shown = false;
                self.link_not_opened = false;
                self.box_written = written;
                changed || cleared
            }
            Told::BareWordAside { aside } => {
                let changed = self.bare_word_aside != aside;
                self.bare_word_aside = aside;
                changed
            }
            Told::Aside { object } => {
                let changed = self.aside != object;
                self.aside = object;
                changed
            }
            Told::OffersAside { chat, through, refusal } => {
                let before = self.offers_aside.insert(chat, through).expect("asides grow with the chats set aside");
                let changed = if let Some(count) = refusal { self.hide_offer_refusal(chat, count) } else { false };
                changed || before != Some(through)
            }
            Told::ShowOffers { chat } => self.offers_aside.remove(&chat).is_some(),
            Told::ReplyAside { turn } => {
                let changed = self.reply_aside != Some(turn);
                self.reply_aside = Some(turn);
                changed
            }
            Told::FileInput { input } => {
                let changed = self.file_input != input;
                self.file_input = input;
                changed
            }
            Told::Notice { notice } => {
                let changed = self.notice != notice;
                self.notice = notice;
                changed
            }
            Told::Local { local } => self.set_local(local),
            Told::Typed { value } => {
                let signing = match self.signing {
                    Signing::Refused(..) | Signing::Answered { .. } | Signing::Idle => Signing::Idle,
                    Signing::Asked => Signing::Asked,
                };
                let ended = !value.is_empty() && self.walk.take().is_some();
                let changed = self.field != value || self.signing != signing || ended;
                self.field = value;
                self.signing = signing;
                changed
            }
            Told::Refused { refusal } => {
                let signing = Signing::Refused(refusal);
                let changed = self.signing != signing;
                self.signing = signing;
                changed
            }
            Told::Asked => {
                let changed = self.signing != Signing::Asked
                    || !self.field.is_empty()
                    || !self.pasted
                    || self.local == Local::Ended;
                if self.local == Local::Ended {
                    self.local = Local::Idle;
                }
                if changed {
                    self.empty();
                }
                self.signing = Signing::Asked;
                self.pasted = true;
                changed
            }
            Told::Listener { opening } => {
                let changed = self.listener_opening != opening;
                self.listener_opening = opening;
                changed
            }
            Told::Browse => {
                let changed = self.browser != Some(Browser::Opening) || self.pasted;
                self.browser = Some(Browser::Opening);
                self.pasted = false;
                changed
            }
            Told::Opened { opened } => {
                let browser = Some(if opened { Browser::Opened } else { Browser::None });
                let changed = self.browser != browser;
                self.browser = browser;
                changed
            }
            Told::Answered { lost } => match self.signing {
                Signing::Asked => {
                    self.signing = Signing::Answered { lost };
                    true
                }
                Signing::Idle | Signing::Refused(..) | Signing::Answered { .. } => false,
            },
            Told::Link { link, at } => self.set_link(link, at),
            Told::LaunchpadWaitEnded => {
                // The frame already reflects this transition, so it needs no new revision.
                self.launchpad_ended = true;
                false
            }
            Told::Kept { written } => {
                let changed = self.unkept == written;
                self.unkept = !written;
                changed
            }
            Told::Thinking { shown } => {
                let changed = self.thinking_shown != shown;
                self.thinking_shown = shown;
                changed
            }
            Told::Theme { choice, terminal } => {
                let changed = self.theme_choice != choice || self.terminal_scheme != terminal;
                self.theme_choice = choice;
                self.terminal_scheme = terminal;
                changed
            }
            Told::ThemeList { open } => {
                let changed = self.theme_list != open;
                self.theme_list = open;
                changed
            }
        };
        if changed {
            self.revision = self.revision.saturating_add(1);
        }
    }
}

/// The needs already shown during this walk (temper/docs/design/client/tui/pages/README.md).
#[derive(Debug)]
pub struct Walk {
    shown: List<NeedTarget>,
    first: NeedTarget,
}
impl Walk {
    #[must_use]
    pub fn shown(&self, target: &NeedTarget) -> bool {
        self.shown.as_slice().contains(target)
    }
    #[must_use]
    pub const fn first(&self) -> NeedTarget {
        self.first
    }
}
