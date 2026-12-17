//! Reports in and duties out (temper/docs/design/client/tui/host.md, 1).
mod chat_send;
mod files;
mod paste;
mod undo;

use crate::limits::{self, Limits};
use jig_client::{Link, Message, With, contract::LoginExit};
use skein_lib::{Duration, Env, List, Queue, Secret, Set, Time, Token, Wall};
use skein_ui::{Patch, phrases::Hole};
use skein_ui_screen::{Anchor, Cell, Focus, Frame, Rgb, Size, Theme};
use skein_ui_screen_terminal::{Command, Key, alias, command};
use temper_client_domain::{
    self as root, Address, Event, Given, Place,
    address::Filter,
    pages::{
        Act,
        chat::{
            Earlier,
            document::Mode,
            files::{DownloadNotice, DownloadProgress},
        },
        chat_name,
        how::{self, ReachDial},
        needs, run_confinement, status_agent,
        terminal::{self, Command as TuiCommand, Font, Look},
    },
};
use temper_client_shell_terminal::route::{self, Down, Duty};
use temper_client_tui::theme::{THEME_KEY, ThemeChoice};
use temper_client_tui::{self as tui, BoxKey, ComposerPlace, Local, Note, Refusal, Told};
use temper_client_view::{shared, words::Word as SharedWord};

pub const LOCAL_READS: u8 = 3;
pub const LOCAL_AGAIN: Duration = Duration::from_secs(1);
pub const EXPIRY_SLACK: Duration = Duration::from_secs(60);
const HISTORY_LEAD_SCREENS: u32 = 3;

#[derive(Clone, Copy, PartialEq, Eq)]
struct HistoryWindow {
    document: jig_client::Handle,
    version: u64,
}

struct BehindChange {
    focus: Focus,
    words: Box<[u8]>,
}

/// The conversation or its opening hint (temper/docs/design/client/tui/pages/chat.md, 1).
#[derive(Clone, Copy)]
struct HistoryBody {
    window: HistoryWindow,
    // Absent while the page has only its opening hint.
    earlier: Option<Earlier>,
}

impl HistoryBody {
    fn transcript(self) -> Option<HistoryWindow> {
        self.earlier.map(|_| self.window)
    }

    fn bottom(self, held: Option<HistoryWindow>) -> bool {
        self.earlier.is_none() || self.earlier == Some(Earlier::More) || held == Some(self.window)
    }
}

struct Attendance {
    chat: u64,
    renew: Time,
}

struct Need {
    held: bool,
    reads: u8,
    digest: Option<[u8; 32]>,
    phase: Phase,
}
#[derive(Clone, Copy)]
enum Phase {
    Reading,
    Signing(Option<Token>),
    Again(Time),
}

enum Opening {
    Approval { number: u64 },
    Link,
    Page { address: Box<[u8]> },
}

enum Listener {
    None,
    Opening { asked: Option<root::asked::State> },
    Open { port: u16, asking: bool },
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "terminal capability, local link, box placement, front and prior setup are independent start facts"
)]
pub struct Start {
    pub size: Size,
    pub scheme: Option<tui::Scheme>,
    pub background: Option<Rgb>,
    pub plain: bool,
    pub version: Box<[u8]>,
    pub address: tui::Origin,
    pub local: bool,
    pub boxed: bool,
    pub kept: Vec<jig_client::Record>,
    pub credential: Option<Secret>,
    pub note: Option<tui::Note>,
    pub project: Option<u32>,
    /// Whether the TUI is in front of a box.
    pub front: bool,
    pub set_up: bool,
    pub box_log: Box<[u8]>,
    pub site: Box<[u8]>,
    /// Directory relative paths start in, or empty when unavailable.
    pub working: Box<[u8]>,
}

/// The startup files that belong to one engine, not to the front's preview.
#[derive(Clone)]
pub(crate) struct OriginFiles {
    pub address: tui::Origin,
    pub kept: Vec<jig_client::Record>,
    pub credential: Option<Secret>,
    pub note: Option<tui::Note>,
    pub project: Option<u32>,
}

pub enum Report {
    Start(Start),
    Wake,
    Due,
    Key(Key),
    Resize(Size),
    Heard(jig_client::Event),
    Kept {
        written: bool,
    },
    Opened {
        opened: bool,
    },
    Local {
        link: Option<Secret>,
    },
    /// The result of the composer's `read` duty.
    Read(Given),
    /// The result of the download's `save` duty.
    Written {
        task: u64,
        number: u64,
        written: Result<Box<[u8]>, Box<[u8]>>,
    },
    Handshake {
        failed: Option<tui::Handshake>,
    },
    Listening {
        port: Option<u16>,
    },
    Returned(crate::loopback::Returned),
    /// A line of the box's, read.
    Front(temper_client_tui::BoxLine),
    Stage(tui::BoxStage),
    Lent {
        number: u32,
        exit: LoginExit,
    },
}

/// The box's first stop closes its life pipe; the second sends SIGTERM.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    First,
    Second,
}

/// A login taking the terminal (client/tui/box.md, Lending its terminal).
#[derive(Debug, PartialEq, Eq)]
pub struct Lend {
    pub number: u32,
    pub name: Box<[u8]>,
    pub line: Box<[u8]>,
}

/// A checked download ready for the run to write.
#[derive(Debug, PartialEq, Eq)]
pub struct Save {
    pub task: u64,
    pub number: u64,
    pub name: Box<[u8]>,
    pub bytes: Box<[u8]>,
}

#[expect(clippy::struct_excessive_bools, reason = "independent duties of the host seam")]
#[derive(Default)]
pub struct Duties {
    pub asked: Vec<jig_client::Request>,
    pub keep: Option<Option<Secret>>,
    pub note: Option<tui::Note>,
    pub address: Option<tui::Origin>,
    pub visited: Option<u32>,
    pub local: bool,
    /// The attachment's path exactly as it was typed.
    pub read: Option<Box<[u8]>>,
    pub save: Option<Save>,
    pub open: Option<Box<[u8]>>,
    pub listen: bool,
    pub unlisten: bool,
    pub answer: Option<crate::loopback::Answer>,
    pub close: bool,
    pub stop: Option<Stop>,
    pub lend: Option<Lend>,
    pub unlend: bool,
}

pub struct Settings {
    pub limits: Limits,
    /// Whether the run has a download directory; only the run needs its path.
    pub download_directory: bool,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "closing, browsing, address persistence and local sign-in are independent host facts"
)]
pub struct Host {
    #[cfg(test)]
    events: Vec<core::mem::Discriminant<Event>>,
    #[cfg(test)]
    project_events: Vec<bool>,
    projects_open: bool,
    #[cfg(test)]
    status_tab_events: Vec<bool>,
    status_tab_project: Option<u32>,
    config_project: Option<u32>,
    root: root::Domain,
    state: Option<tui::Tui>,
    view: tui::View,
    env: Env<root::Limits>,
    out: Queue<root::Request>,
    patches: Queue<Patch>,
    bounds: skein_ui::Limits,
    theme: Theme,
    size: Size,
    background: Option<Rgb>,
    terminal: Option<tui::Scheme>,
    choice: ThemeChoice,
    // Each write in asked order: true for the root, false for the host.
    root_writes: Queue<bool>,
    boxed: bool,
    focus: Focus,
    behind_keys: Option<(u32, bool, Option<Anchor>)>,
    behind_change: Vec<BehindChange>,
    deleted: Box<[u8]>,
    undo: undo::History,
    frame: Frame,
    #[cfg(test)]
    built_for: u16,
    #[cfg(test)]
    laid_for: Vec<u16>,
    conversation: Option<HistoryWindow>,
    bottom_history: Option<HistoryWindow>,
    waiting_caret: Option<(jig_client::Handle, u32)>,
    draft_shown: bool,
    mapping: jig_client_protocol_http::Mapping,
    credential: Option<Secret>,
    signing: Set<Token>,
    local: bool,
    files: files::Files,
    download_directory: bool,
    note: Option<Note>,
    project: Option<u32>,
    need: Option<Need>,
    notice_end: Option<Time>,
    send_wait: Option<chat_send::Waiting>,
    rename_noticed: bool,
    attending: Option<Attendance>,
    local_signing: bool,
    asked_opening: Option<u64>,
    browse: bool,
    approval_number: u64,
    listener: Listener,
    opens: Queue<Opening>,
    addressed: bool,
    closed: bool,
    stopping: bool,
    handed: bool,
    front_files: Option<OriginFiles>,
    front_theme: Option<ThemeChoice>,
    terminal_number: u64,
}

impl Host {
    #[must_use]
    pub fn new(settings: &Settings, seed: u64, now: Time, wall: Wall) -> Host {
        let words = limits::checked(&settings.limits).expect("TUI capacities are checked");
        Self::with_checked_words(settings, words, seed, now, wall)
    }

    /// A host on bounds and words already checked: a caller that starts many checks them once.
    #[must_use]
    pub fn with_checked(bounds: limits::Checked, download_directory: bool, seed: u64, now: Time, wall: Wall) -> Host {
        let (limits, words) = bounds.into_parts();
        Self::with_checked_words(&Settings { limits, download_directory }, words, seed, now, wall)
    }

    #[cfg(test)]
    pub(crate) const fn view_words(&self) -> &temper_client_view::words::Words {
        self.view.words().view()
    }

    /// The words have passed the native and TUI capacity checks with these settings.
    pub(crate) fn with_checked_words(
        settings: &Settings,
        words: tui::words::Words,
        seed: u64,
        now: Time,
        wall: Wall,
    ) -> Host {
        let limits = &settings.limits;
        // The terminal measures its own opening and lead (tui/pages/chat.md, 1, Reading back).
        let client = root::Limits { opening: root::limits::Opening::Tail, ..limits.native.client };
        let mut root = root::Domain::for_terminal(&client, seed);
        root.enable_chat_thinking();
        Host {
            #[cfg(test)]
            events: Vec::new(),
            #[cfg(test)]
            project_events: Vec::new(),
            projects_open: false,
            #[cfg(test)]
            status_tab_events: Vec::new(),
            status_tab_project: None,
            config_project: None,
            root,
            state: None,
            view: tui::View::new(&limits.view, words),
            env: Env { now, wall, limits: client },
            out: Queue::uncapped(),
            patches: Queue::with_capacity(limits.view.patches),
            bounds: limits.view,
            theme: tui::theme(tui::Scheme::Dark, None),
            size: Size { rows: 0, columns: 0 },
            background: None,
            terminal: None,
            choice: ThemeChoice::Auto,
            root_writes: Queue::uncapped(),
            boxed: false,
            focus: Focus::default(),
            behind_keys: None,
            behind_change: Vec::new(),
            deleted: Box::default(),
            undo: undo::History::default(),
            #[cfg(not(test))]
            frame: Frame::new(limits.most),
            #[cfg(test)]
            frame: crate::testing::blank_frame(limits.most),
            #[cfg(test)]
            built_for: 0,
            #[cfg(test)]
            laid_for: Vec::new(),
            conversation: None,
            bottom_history: None,
            waiting_caret: None,
            draft_shown: false,
            mapping: jig_client_protocol_http::Mapping::with_page(b"/jig", temper_client_domain::sign_in::LINK_PAGE)
                .expect("temper mapping"),
            credential: None,
            signing: Set::with_capacity(temper_client_shell_terminal::limits::EXCHANGES),
            local: false,
            files: files::Files::default(),
            download_directory: settings.download_directory,
            note: None,
            project: None,
            need: None,
            notice_end: None,
            send_wait: None,
            rename_noticed: false,
            attending: None,
            local_signing: false,
            asked_opening: None,
            browse: false,
            approval_number: 0,
            listener: Listener::None,
            opens: Queue::uncapped(),
            addressed: false,
            closed: false,
            stopping: false,
            handed: false,
            front_files: None,
            front_theme: None,
            terminal_number: skein_lib::Rng::new(seed).next_u64(),
        }
    }

    pub fn clocks(&mut self, now: Time, wall: Wall) {
        self.env.now = now;
        self.env.wall = wall;
    }

    /// Sample every live iteration, including idle ones. Replay has only kept
    /// turns, so it sets the clocks and replays the wake as a report instead.
    pub(crate) fn sample_clocks(&mut self, now: Time, wall: Wall) -> bool {
        let wall_elapsed = wall.as_nanos().saturating_sub(self.env.wall.as_nanos());
        let elapsed = now.as_nanos().saturating_sub(self.env.now.as_nanos());
        self.clocks(now, wall);
        self.root.client().silence_span().is_some_and(|span| wall_elapsed.saturating_sub(elapsed) > span.as_nanos())
    }

    #[expect(clippy::too_many_lines, reason = "one report follows the host seam through its ordered duties")]
    pub fn report(&mut self, report: Report) -> Duties {
        if self.state.is_none() {
            assert!(matches!(report, Report::Start(_)), "a report before the TUI's start");
        }
        if self.closed && !matches!(report, Report::Heard(_) | Report::Kept { .. } | Report::Lent { .. }) {
            return Duties {
                answer: matches!(report, Report::Returned(_)).then_some(crate::loopback::Answer::NotFound),
                unlisten: matches!(report, Report::Listening { port: Some(_) }),
                ..Duties::default()
            };
        }
        let mut duties = Duties::default();
        if self.refused() {
            match report {
                Report::Returned(_) => duties.answer = Some(crate::loopback::Answer::NotFound),
                Report::Listening { port } => duties.unlisten = port.is_some(),
                Report::Key(Key::Control(b'c')) => self.close(&mut duties),
                Report::Resize(size) => self.size = size,
                Report::Start(_)
                | Report::Due
                | Report::Wake
                | Report::Key(_)
                | Report::Heard(_)
                | Report::Kept { .. }
                | Report::Opened { .. }
                | Report::Handshake { .. }
                | Report::Local { .. }
                | Report::Read(_)
                | Report::Written { .. }
                | Report::Front(_)
                | Report::Stage(_)
                | Report::Lent { .. } => {}
            }
            self.settle_report(&mut duties);
            self.draw_report(&mut duties);
            return duties;
        }
        let project = self.root.pages().project();
        let renaming_box = self.root.pages().chat_name().is_some() && self.root.pages().chat().is_some();
        let due = matches!(report, Report::Due);
        let check_send = matches!(report, Report::Due | Report::Wake | Report::Heard(_));
        if matches!(&report, Report::Key(_)) && self.state().wanted_chat().is_some() {
            // Even a key with no event keeps the focus where it was drawn.
            self.tell(Told::WantChat { task: None });
        }
        match report {
            Report::Listening { port } => self.listening(port, &mut duties),
            Report::Returned(returned) => duties.answer = Some(self.returned(&returned)),
            Report::Lent { number, exit } => self.lent(number, exit),
            Report::Local { link } => self.found(link),
            Report::Read(file) => self.attachment_read(file),
            Report::Written { task, number, written } => self.written(task, number, written),
            Report::Handshake { failed } => self.tell(Told::Handshake { failed }),
            Report::Front(line) => {
                if let tui::BoxLine::Started { name } = &line {
                    self.notice(tui::Notice::Started { name: name.clone() });
                }
                self.tell(Told::BoxLine { line });
            }
            Report::Stage(stage) => self.stage(stage, &mut duties),
            Report::Start(start) => self.start(start, &mut duties),
            Report::Wake => self.step(Event::StreamWoke),
            Report::Due => {
                if self.notice_end.is_some_and(|end| end <= self.env.now) {
                    self.notice_end = None;
                    self.tell(Told::Notice { notice: None });
                }
                root::fire(&mut self.root, &self.env, &mut self.out);
                if let Some(need) = &mut self.need
                    && let Phase::Again(at) = need.phase
                    && at <= self.env.now
                {
                    need.reads = need.reads.checked_add(1).expect("bounded local reads");
                    need.phase = Phase::Reading;
                    duties.local = true;
                }
            }
            Report::Key(key) => {
                let key = self.page_alias(&key).unwrap_or(key);
                if matches!(key, Key::AltPageUp | Key::AltPageDown) {
                    self.page_pane(&key);
                } else if self.state().file_input().is_some() {
                    self.file_key(&key, &mut duties);
                } else if let Some(event) = self.key_before_reader(&key) {
                    self.event(event, &mut duties);
                } else if self.view.waiting_focused() {
                    if key == Key::Control(b'c') {
                        self.tell(Told::Waiting { pick: None });
                        self.quit(&mut duties);
                    }
                } else if self.view.keys_shown() {
                    if key == Key::Control(b'c') {
                        self.tell(Told::Keys { shown: false });
                        self.quit(&mut duties);
                    } else if matches!(key, Key::PageUp | Key::PageDown) {
                        let result = command(&key, self.view.tree(), &mut self.focus, &mut self.deleted, &self.bounds);
                        assert!(matches!(result, Command::Moved | Command::Nothing), "page keys only scroll");
                    }
                } else if key == Key::ControlUnderscore {
                    self.undo_edit(&mut duties);
                } else if let Some(edit) = self.paste_key(&key) {
                    self.apply_edit_key(edit, &mut duties);
                } else {
                    let before = self.focus;
                    let command = list_command(&self.view, &key, &mut self.focus, &mut self.deleted, &self.bounds);
                    if matches!(key, Key::PageUp | Key::PageDown) && self.view.row_name_node().is_none() {
                        self.relayout_history();
                    }
                    match command {
                        Command::Act { node, act } => {
                            if let Some(event) = tui::event(&self.view, node, act) {
                                self.remember_edit(node, &event, &before);
                                self.event(event, &mut duties);
                            }
                        }
                        Command::Close => self.quit(&mut duties),
                        Command::Nothing => match self.key_without_act(&key) {
                            Some(tui::Event::Command { command: TuiCommand::Pause }) => {
                                // Esc stops the turn without submitting or clearing the box.
                                self.act(Act::Stop);
                            }
                            Some(event) => self.event(event, &mut duties),
                            None if self.view.list_focused()
                                && matches!(key, Key::Char(_))
                                && (key != Key::Char('o') || self.view.tab() != Some(tui::Tab::Config)) =>
                            {
                                self.notice(tui::Notice::Keys);
                            }
                            None => {}
                        },
                        Command::Moved => {}
                    }
                }
            }
            Report::Resize(size) => self.resize(size),
            Report::Heard(event) => self.heard(event),
            Report::Kept { written } => self.tell(Told::Kept { written }),
            Report::Opened { opened } => match self.opens.pop() {
                Some(Opening::Page { address }) => self.tell(Told::NotOpened { address: (!opened).then_some(address) }),
                Some(Opening::Approval { number }) => {
                    if number == self.approval_number {
                        self.tell(Told::Opened { opened });
                    }
                }
                None => self.tell(Told::Opened { opened }),
                Some(Opening::Link) => {
                    if !opened {
                        self.tell(Told::LinkNotOpened);
                    }
                }
            },
        }
        if self.refused() {
            self.undo.clear();
            self.out.clear();
            let mut duties = Duties { answer: duties.answer, unlisten: duties.unlisten, ..Duties::default() };
            self.unlisten(&mut duties);
            self.settle_report(&mut duties);
            self.draw();
            return duties;
        }
        self.route(&mut duties);
        root::take(&mut self.root, &self.env, &mut self.out);
        self.route(&mut duties);
        if self.state().front() && self.root.pages().me(self.root.client()).is_some() {
            self.tell(Told::MeRead);
        }
        self.closed_chat();
        self.launchpad(project);
        if check_send {
            self.retry_chat_send();
        }
        self.route(&mut duties);
        if let Some(aside) = self.state().aside()
            && !self.aside_stands(aside)
        {
            self.tell(Told::Aside { object: None });
        }
        if self.root.pages().chat_name().is_none()
            && !self.words().is_empty()
            && tui::reply_number(&self.view, self.words()).is_none()
            && let Some(event) = self.view.reply_aside()
        {
            self.event(event, &mut duties);
        }
        let link = self.root.client().link();
        let state = link.state;
        let live = state == Link::Live && link.party.is_some();
        let credential = link.credential.cloned();
        let expires = link.expires;
        if credential.is_some() && state != Link::SignedOut {
            self.need = None;
        }
        self.tell(Told::Link { link: state, at: self.env.wall });
        if credential != self.credential
            && (credential.is_some() || state == Link::SignedOut)
            && !self.need.as_ref().is_some_and(|need| need.held && state == Link::SignedOut)
        {
            let dropped = self.credential.is_some() && credential.is_none();
            duties.keep = Some(credential.clone());
            self.credential = credential;
            if dropped {
                self.ended(&mut duties);
            }
        }
        if live && !self.addressed {
            duties.address = Some(self.state().address().clone());
            self.addressed = true;
        }
        if live
            && let Some(expires) = expires
            && self.note != Some(Note::Until(expires))
        {
            self.note = Some(Note::Until(expires));
            duties.note = self.note;
        }
        self.lending(&mut duties);
        self.approval(&mut duties);
        self.attend(due);
        self.settle_report(&mut duties);
        if self.need.as_ref().is_some_and(|need| matches!(need.phase, Phase::Signing(None))) {
            self.end_local();
        }

        self.dial_notice();
        self.status_agent_notice();
        self.run_confinement_notice();
        self.keep_row_rename();
        self.rename_outcome(renaming_box);
        if self.words().is_empty() {
            self.state.as_mut().expect("started TUI").pastes_mut().retain(b"");
        }
        let linked = self.root.forge().linked().unwrap_or(false);
        if self.state().last_linked() != Some(linked) {
            self.tell(Told::Linked { linked });
        }
        self.draw_report(&mut duties);
        self.forget_stale_undo();
        self.read_history(&mut duties);
        if !self.closed
            && let Some(project) = self.project_drawn()
            && self.project != Some(project)
        {
            self.project = Some(project);
            duties.visited = Some(project);
        }
        duties
    }

    /// Recordings without project records used the first project on every return to the start.
    pub(crate) fn report_before_projects(&mut self, report: Report) -> Duties {
        let mut duties = self.report(report);
        self.project = None;
        duties.visited = None;
        duties
    }

    fn settle_report(&mut self, duties: &mut Duties) {
        let refused = self.refused();
        if self.closed || self.stopping || refused {
            if refused && !self.projects_open {
                return;
            }
            self.projects(false);
        } else if self.projects_open || self.words().starts_with(tui::PROJECT_INPUT) {
            // Another list or screen can cover the picker despite the prefix.
            self.build_view();
            self.projects(self.view.projects_open());
        }
        root::settle(&mut self.root, &self.env, &mut self.out);
        self.route(duties);
    }

    fn projects(&mut self, open: bool) {
        if open != self.projects_open {
            self.projects_open = open;
            self.step(Event::Projects { open });
        }
    }

    fn attend(&mut self, due: bool) {
        if self.closed {
            return;
        }
        let shown = if self.stopping { None } else { tui::attended_chat(&self.root, self.state()) };
        if let Some(attending) = &self.attending
            && Some(attending.chat) != shown
        {
            let chat = attending.chat;
            self.attending = None;
            self.act(Act::Attend { chat, leave: true });
        }
        if let Some(chat) = shown
            && self.attending.as_ref().is_none_or(|attending| due && attending.renew <= self.env.now)
        {
            self.attending = Some(Attendance { chat, renew: self.env.now.saturating_add(tui::limits::ATTEND) });
            self.act(Act::Attend { chat, leave: false });
        }
    }

    fn refused(&self) -> bool {
        self.state.as_ref().is_some_and(|state| tui::refused(&self.root, state))
    }

    // The frame, not the selected tab, decides when to open a tab's reads.
    fn draw_report(&mut self, duties: &mut Duties) {
        self.draw();
        if tui::change_page(&self.root).is_some() {
            return;
        }
        let project = if self.closed || self.stopping { None } else { self.shown_launchpad() };
        let tab = self.view.tab();
        let status_tab = if tab == Some(tui::Tab::Status) { project } else { None };
        let config = if tab == Some(tui::Tab::Config) { project } else { None };
        let open_config = config.is_some() && config != self.config_project;
        self.config_project = config;
        if status_tab == self.status_tab_project && !open_config {
            return;
        }
        if status_tab != self.status_tab_project {
            if self.status_tab_project.is_some() {
                self.step(Event::StatusTab { shown: false });
            }
            self.status_tab_project = status_tab;
            if status_tab.is_some() {
                self.step(Event::StatusTab { shown: true });
            }
        }
        if open_config {
            self.step(Event::Config);
        }
        root::settle(&mut self.root, &self.env, &mut self.out);
        self.route(duties);
        self.draw();
    }

    fn draw(&mut self) {
        let scheme = match self.root.pages().look().theme {
            terminal::Theme::Dark => tui::Scheme::Dark,
            terminal::Theme::Light => tui::Scheme::Light,
        };
        self.theme = tui::theme(scheme, self.background);
        self.change_focus();
        self.build_view();
        if tui::change_page(&self.root).is_some() {
            return;
        }
        if self.state().tab() == tui::Tab::Team && self.view.tab() == Some(tui::Tab::Status) {
            self.open_tab(tui::Tab::Status, false);
            self.build_view();
        }
        if self.state().wanted_chat().is_some() && self.view.chat_return_seen() {
            self.tell(Told::WantChat { task: None });
        }
        if self.state().picked() != self.view.picked() {
            match self.view.picked() {
                Some((row, in_list)) => self.tell(Told::Picked { row: Some(row), in_list }),
                None => self.clear_pick(),
            }
            self.build_view();
        }
        if self.state().waiting_pick().is_some() && !self.view.waiting_focused() {
            self.tell(Told::Waiting { pick: None });
        }
        if self.view.list_focused() {
            self.focus.node = None;
        }
        self.waiting_focus();
        self.restore_file_caret();
    }

    fn change_focus(&mut self) {
        if let Some(task) = self.root.terminal_change_refused() {
            self.step(Event::TerminalChangeRefusalSeen);
            self.notice(tui::Notice::NoChange { task });
        }
        let depth = usize::try_from(self.root.terminal_change_depth()).expect("change pages fit");
        if depth > self.behind_change.len() {
            self.behind_change.push(BehindChange { focus: self.focus, words: self.state().command_words().into() });
            self.tell(Told::CommandWords { value: Box::default() });
            self.focus = Focus::default();
        } else if depth < self.behind_change.len() {
            self.behind_change.truncate(depth + 1);
            let behind = self.behind_change.pop().expect("there was a change page");
            self.tell(Told::CommandWords { value: behind.words });
            self.focus = behind.focus;
        }
    }

    fn waiting_focus(&mut self) {
        if self.view.waiting_focused() {
            if self.waiting_caret.is_none()
                && let Some(chat) = self.root.pages().chat()
            {
                self.waiting_caret = Some((chat.document, self.focus.caret));
            }
            self.focus.node = None;
        } else if let Some((document, caret)) = self.waiting_caret.take()
            && self.root.pages().chat().is_some_and(|chat| chat.document == document)
            && let Some(node) = self.view.box_node()
        {
            if let Some(request) = self.view.tree().find(node).and_then(|node| node.focus) {
                self.focus.honoured = self.focus.honoured.max(request);
            }
            self.focus.node = Some(node);
            self.focus.caret = caret.min(u32::try_from(self.words().len()).expect("box text fits"));
        }
    }

    fn build_view(&mut self) {
        self.sync_file_input();
        let keys_were_shown = self.view.keys_shown();
        let state = self.state.as_mut().expect("started TUI");
        state.sync_bare_word(&self.root);
        tui::sync_offers(state, &self.root);
        if tui::build(
            &mut self.view,
            self.state.as_ref().expect("started TUI"),
            &self.root,
            self.env.wall,
            &mut self.patches,
        ) {
            self.tell(Told::LaunchpadWaitEnded);
        }
        self.patches.clear();
        let keys_are_shown = self.view.keys_shown();
        if keys_are_shown && !keys_were_shown {
            self.behind_keys = Some((self.focus.scroll, self.focus.follow, self.focus.anchor.take()));
            self.focus.scroll = 0;
            self.focus.follow = false;
        } else if !keys_are_shown && let Some((scroll, follow, anchor)) = self.behind_keys.take() {
            self.focus.scroll = scroll;
            self.focus.follow = follow;
            self.focus.anchor = anchor;
        }
        #[cfg(test)]
        {
            self.built_for = self.state().body_rows();
        }
    }

    fn start(&mut self, start: Start, duties: &mut Duties) {
        assert!(self.state.is_none(), "the TUI starts once");
        // The front can draw and take terminal keys before it knows its engine.
        let preview =
            if start.front { crate::start::selected_address(None, None, None) } else { start.address.clone() };
        let mut state = tui::Tui::new(&preview);
        state.header(start.plain, start.version);
        state.file_directory(start.working);
        self.state = Some(state);
        if start.front {
            self.tell(Told::Front { set_up: start.set_up, box_log: start.box_log, site: start.site });
            self.tell(Told::Stage { stage: tui::BoxStage::Finding, at: self.env.wall });
            self.handed = true;
        }
        self.background = start.background;
        self.terminal = start.scheme;
        self.boxed = start.boxed;
        if self.boxed {
            self.tell(Told::Boxed);
        }
        self.resize(start.size);
        self.local = start.front || start.local;
        let files = OriginFiles {
            address: start.address,
            kept: start.kept,
            credential: start.credential,
            note: start.note,
            project: start.project,
        };
        if start.front {
            self.front_files = Some(files);
            self.look();
            self.step(Event::Launchpad);
            self.step(Event::Lends { terminal: self.terminal_number });
            self.need_local(true, duties);
        } else {
            self.start_client(files, false);
            if self.credential.is_none() {
                self.begin_local(duties);
            }
        }
    }

    pub(crate) fn front_files(&mut self, files: OriginFiles) {
        assert!(self.handed, "files are supplied before the handed link");
        self.front_files = Some(files);
    }

    fn start_client(&mut self, files: OriginFiles, front: bool) {
        self.credential.clone_from(&files.credential);
        self.note = files.note;
        self.project = files.project;
        let mut kept = List::with_capacity(u32::try_from(files.kept.len()).expect("bounded store"));
        let mut thinking_shown = false;
        for record in files.kept {
            if record.key.as_ref() == THEME_KEY {
                self.choice = ThemeChoice::read(&record.bytes);
            } else if record.key.as_ref() == tui::THINKING_KEY {
                thinking_shown = record.bytes.as_ref() == b"shown";
            } else {
                kept.push(record).expect("counted store");
            }
        }
        if let Some(choice) = self.front_theme.take() {
            self.choice = choice;
        }
        self.step(Event::Start {
            address: Address::Inbox { filter: Filter::ALL },
            kept,
            with: if front { None } else { files.credential.map(With::Held) },
        });
        self.look();
        self.tell(Told::Thinking { shown: thinking_shown });
        self.step(Event::Launchpad);
    }

    fn look(&mut self) {
        self.tell(Told::Theme { choice: self.choice, terminal: self.terminal });
        self.step(Event::LookKept {
            look: Look {
                terminal: true,
                theme: match self.choice.scheme(self.terminal) {
                    tui::Scheme::Dark => terminal::Theme::Dark,
                    tui::Scheme::Light => terminal::Theme::Light,
                },
                font: Font::DejaVu,
                ..Look::default()
            },
        });
    }

    fn lending(&mut self, duties: &mut Duties) {
        if !self.state().front() || self.closed {
            return;
        }
        let Some(login) = self.root.terminal_login() else { return };
        if let Some(lending) = self.state().lending() {
            if login.number == lending.number && login.cancelled && !lending.unlend {
                duties.unlend = true;
                self.tell(Told::Unlend);
            }
        } else if !login.cancelled && !self.state().login_taken(login.number) {
            let number = login.number;
            let name = login.name.clone();
            duties.lend =
                Some(Lend { number, name: name.clone(), line: self.view.words().say(tui::words::Word::LendLine, &[]) });
            self.tell(Told::Lending { number, name });
        }
    }

    fn lent(&mut self, number: u32, exit: LoginExit) {
        let Some(lending) = self.state().lending() else { return };
        if lending.number != number {
            return;
        }
        let notice = if lending.unlend {
            tui::Notice::LoginCancelled
        } else if exit == (LoginExit::Exited { code: 0 }) {
            tui::Notice::LoginSignedIn
        } else {
            tui::Notice::LoginNotFinished
        };
        self.step(Event::Act { action: root::Action::LoginEnded { number, exit } });
        self.tell(Told::Lent);
        self.notice(notice);
    }

    fn begin_local(&mut self, duties: &mut Duties) {
        if self.closed
            || !self.local
            || self.note == Some(Note::SignedOut)
            || self.root.client().link().state != Link::SignedOut
        {
            return;
        }
        self.need_local(false, duties);
    }

    fn need_local(&mut self, held: bool, duties: &mut Duties) {
        self.need = Some(Need { held, reads: 1, digest: None, phase: Phase::Reading });
        self.tell(Told::Local { local: Local::Signing });
        duties.local = true;
    }

    fn ended(&mut self, duties: &mut Duties) {
        if let Some(Note::Until(until)) = self.note
            && self.env.wall.as_nanos().saturating_add(EXPIRY_SLACK.as_nanos()) < until.as_nanos()
        {
            self.note = Some(Note::SignedOut);
            duties.note = self.note;
        } else {
            self.begin_local(duties);
        }
    }

    fn found(&mut self, bytes: Option<Secret>) {
        if !self.need.as_ref().is_some_and(|need| matches!(need.phase, Phase::Reading)) {
            return;
        }
        let Some(bytes) = bytes else {
            self.end_local();
            return;
        };
        let Ok(link) = jig_client_protocol_http::printed(&self.mapping, bytes.expose()) else {
            self.end_local();
            return;
        };
        if self.handed {
            let Ok(address) = tui::Origin::parse(&skein_lib::bytes::concat(&[b"http://", &link.host])) else {
                self.end_local();
                return;
            };
            let files = self.front_files.take().filter(|files| files.address == address).unwrap_or_else(|| {
                OriginFiles { address: address.clone(), kept: Vec::new(), credential: None, note: None, project: None }
            });
            self.tell(Told::Address { address });
            self.handed = false;
            self.start_client(files, true);
        } else if !same_origin(self.state().address(), &link.host) {
            self.end_local();
            return;
        }
        let digest = skein_lib::sha256::digest(link.secret.expose());
        let need = self.need.as_mut().expect("local read's need");
        if need.digest == Some(digest) {
            self.again_local();
            return;
        }
        need.digest = Some(digest);
        need.phase = Phase::Signing(None);
        let held = if need.held { self.credential.clone() } else { None };
        self.local_signing = true;
        self.step(Event::Client {
            event: jig_client::Event::SignIn { with: With::Link { secret: link.secret, held } },
        });
    }

    fn again_local(&mut self) {
        let need = self.need.as_mut().expect("local answer's need");
        if need.reads < LOCAL_READS {
            need.phase = Phase::Again(self.env.now.saturating_add(LOCAL_AGAIN));
        } else {
            self.end_local();
        }
    }

    fn end_local(&mut self) {
        self.need = None;
        self.tell(Told::Local { local: Local::Ended });
    }

    fn state(&self) -> &tui::Tui {
        self.state.as_ref().expect("started TUI")
    }

    fn relayout_history(&mut self) {
        self.bottom_history = None;
        self.view.release_catch_up_space();
    }

    fn resize(&mut self, size: Size) {
        self.relayout_history();
        self.size = size;
        // The view prices its fixed-width rows using the same ceiling as the frame.
        self.tell(Told::Size { columns: size.columns.min(self.frame.most().columns) });
    }

    fn tell(&mut self, told: Told) {
        self.state.as_mut().expect("started TUI").step(told);
    }

    fn step(&mut self, event: Event) {
        #[cfg(test)]
        self.events.push(core::mem::discriminant(&event));
        #[cfg(test)]
        if let Event::Projects { open } = &event {
            self.project_events.push(*open);
        }
        #[cfg(test)]
        if let Event::StatusTab { shown } = &event {
            self.status_tab_events.push(*shown);
        }
        root::step(&mut self.root, &self.env, event, &mut self.out);
        self.sync_file_input();
    }

    fn aside_stands(&self, object: jig_client::contract::ObjectKey) -> bool {
        if self.state().walk().is_some() {
            shared::need_prompts(&self.root, self.view.words().view()).iter().any(|prompt| {
                prompt.target == shared::NeedTarget::Object(object) && matches!(prompt.act, shared::NeedAct::Answer(_))
            })
        } else {
            shared::question(&self.root, self.view.words().view()).is_some_and(|question| question.object == object)
        }
    }

    fn clear_pick(&mut self) {
        self.tell(Told::Picked { row: None, in_list: false });
    }

    fn typed(&mut self, value: Box<[u8]>) {
        self.send_wait = None;
        if self.state().aside().is_none() && self.state().walk().is_some() && !value.is_empty() {
            self.tell(Told::EndWalk);
        }
        if let Some((row, _)) = self.state().picked() {
            self.tell(Told::Picked { row: value.starts_with(b"/").then_some(row), in_list: false });
        }
        if tui::sign_in_drawn(&self.root, self.state()) {
            if !self.state().address().at_name() {
                self.tell(Told::Typed { value });
            }
        } else {
            self.composer_words(value);
        }
    }

    #[expect(clippy::too_many_lines, reason = "one exhaustive dispatch binds each TUI event to its host acts")]
    fn event(&mut self, event: tui::Event, duties: &mut Duties) {
        if self.refused() {
            return;
        }
        match event {
            tui::Event::Own { command } => self.own(command, duties),
            tui::Event::OpenChange { task, known } => self.open_change(task, known),
            tui::Event::CloseChange => self.close_change(),
            tui::Event::FileCommands => self.file_menu(),
            tui::Event::DismissFiles => self.dismiss_file_input(),
            tui::Event::SelectDownload { number } => self.select_download(number),
            tui::Event::Open { address } => self.open(address, duties),
            tui::Event::WalkFrom { target } => {
                self.clear_pick();
                self.tell(Told::Cleared);
                self.tell(Told::Walk { first: target });
                self.focus.active = None;
            }
            tui::Event::Walk { target, step } => {
                match step {
                    tui::WalkStep::Choose { words } => {
                        if let shared::NeedTarget::Object(object) = target {
                            self.act(Act::Needs(needs::Act::Choose { object, words }));
                        }
                    }
                    tui::WalkStep::Open { address } => self.open(address, duties),
                    tui::WalkStep::Next => {}
                }
                self.tell(Told::Walked { target });
            }
            tui::Event::EndWalk => self.tell(Told::EndWalk),
            tui::Event::Calls => self.tell(Told::Calls),
            tui::Event::Typed { value } => {
                if tui::change_page(&self.root).is_some() {
                    self.write_composer_words(value);
                    return;
                }
                if self.root.pages().chat_name().is_some() {
                    self.act(Act::ChatName(chat_name::Act::Words { words: value }));
                    return;
                }
                self.tell(Told::TalkList { open: false });
                if !value.is_empty()
                    && let Some(event @ (tui::Event::Aside { .. } | tui::Event::OffersAside { .. })) =
                        tui::escape(&self.view)
                {
                    self.event(event, duties);
                }
                self.tell(Told::ThemeList { open: false });
                self.typed(value);
            }
            tui::Event::ChangePreference { preference } => match preference {
                tui::Preference::Thinking => {
                    let shown = !self.state().thinking_shown();
                    self.tell(Told::Thinking { shown });
                    self.keep_preference(tui::THINKING_KEY, if shown { b"shown" } else { b"hidden" }, duties);
                }
                tui::Preference::Theme => {
                    let choice = match self.choice {
                        ThemeChoice::Auto => ThemeChoice::Light,
                        ThemeChoice::Light => ThemeChoice::Dark,
                        ThemeChoice::Dark => ThemeChoice::Auto,
                    };
                    self.keep_theme(choice, duties);
                }
                tui::Preference::Dial => self.change_dial(),
                tui::Preference::StatusAgent => self.change_status_agent(),
                tui::Preference::RunConfinement => self.change_run_confinement(),
            },
            tui::Event::Theme { choice } => {
                self.tell(Told::ThemeList { open: false });
                if let Some(choice) = choice {
                    self.keep_theme(choice, duties);
                    self.tell(Told::Cleared);
                    self.notice(tui::Notice::Theme { choice, terminal: self.terminal });
                }
            }
            tui::Event::Waiting { pick } => self.tell(Told::Waiting { pick }),
            tui::Event::Picked { row } => {
                self.focus.scroll = 0;
                self.tell(Told::Picked { row, in_list: row.is_some() });
            }
            tui::Event::Tab { tab } => self.open_tab(tab, self.view.list_focused()),
            tui::Event::Keys { shown } => self.tell(Told::Keys { shown }),
            tui::Event::ClosedChats { shown } => {
                self.tell(Told::ClosedChats { shown });
                if !shown && let Some(row) = self.view.hiding_closed_pick() {
                    self.tell(Told::Picked { row, in_list: row.is_some() });
                }
                self.focus.scroll = 0;
            }
            tui::Event::TypeCode => {
                if tui::may_type_instead(self.state(), &self.root) {
                    self.unlisten(duties);
                    self.next_approval();
                    self.step(Event::AskApproval { port: None });
                    self.tell(Told::Opened { opened: false });
                }
            }
            tui::Event::SignIn if self.state().address().at_name() => {
                if tui::may_ask_again(self.state(), &self.root) {
                    self.ask(duties);
                }
            }
            tui::Event::SignIn if self.state().field().is_empty() && tui::may_ask_again(self.state(), &self.root) => {
                self.ask(duties);
            }
            tui::Event::SignIn => match jig_client_protocol_http::printed(&self.mapping, self.state().field()) {
                Err(_) => self.tell(Told::Refused { refusal: Refusal::NotALink }),
                Ok(link) if !same_origin(self.state().address(), &link.host) => {
                    self.tell(Told::Refused { refusal: Refusal::OtherAddress { address: link.host } });
                }
                Ok(link) => {
                    self.local_signing = false;
                    self.step(Event::Client {
                        event: jig_client::Event::SignIn {
                            with: With::Link { secret: link.secret, held: self.credential.clone() },
                        },
                    });
                }
            },
            tui::Event::Command { command: TuiCommand::Exit } => {
                self.tell(Told::Cleared);
                self.quit(duties);
            }
            tui::Event::Command { command: TuiCommand::New } => self.new_chat(),
            tui::Event::Command { command } => {
                let picked = self.state().picked();
                if matches!(command, TuiCommand::Model | TuiCommand::Effort | TuiCommand::Speed) {
                    self.focus.active = None;
                }
                self.act(Act::Terminal(terminal::Act::Run { command }));
                self.tell(Told::Cleared);
                if command == TuiCommand::Help
                    && let Some((row @ tui::Row::Chat { .. }, _)) = picked
                {
                    // Help's commands are read against the row it was given on.
                    self.tell(Told::Picked { row: Some(row), in_list: true });
                }
            }
            tui::Event::Stop => self.stop(duties),
            tui::Event::Stay => self.tell(Told::Stay),
            tui::Event::Log => {
                if self.state().front() {
                    let show_log = !self.state().log_shown();
                    self.act(Act::Terminal(terminal::Act::Dismiss));
                    self.tell(Told::Cleared);
                    if show_log {
                        self.tell(Told::Log);
                    }
                }
            }
            tui::Event::Send => self.send(duties),
            tui::Event::Act { act: Act::Confirm } => self.confirm(),
            tui::Event::Act { act: Act::Go { address } } => self.choose_address(address),
            tui::Event::Act { act: act @ Act::Terminal(terminal::Act::ChooseModel { .. }) } => {
                self.focus.active = None;
                self.act(act);
            }
            tui::Event::Act { act } => self.act(act),
            tui::Event::Aside { object } => {
                if matches!(object, jig_client::contract::ObjectKey::Proposal(_))
                    && self.root.pages().chat().is_some_and(|chat| chat.talk().is_some())
                {
                    self.tell(Told::ProposalAside { object });
                } else {
                    self.tell(Told::Aside { object: Some(object) });
                }
            }
            tui::Event::OffersAside { chat, through, refusal } => {
                self.tell(Told::OffersAside { chat, through, refusal });
            }
            tui::Event::ShowOffers { chat } => self.tell(Told::ShowOffers { chat }),
            tui::Event::Accept { object, revision } => {
                self.act(Act::Decide { object, revision, act: jig_client::contract::ActKind::Accept });
                self.act(Act::Confirm);
            }
            tui::Event::Leave => self.leave(),
            tui::Event::Back => {
                if let Address::NewChat = self.root.pages().address()
                    && let Some(project) = self.root.pages().project()
                {
                    self.went(Address::Home { project });
                } else if self.state().place().is_some() {
                    self.change_place(None);
                } else if let Address::Chat { task } = *self.root.pages().address() {
                    self.back_to_chats(task);
                } else {
                    self.tell(Told::Cleared);
                }
            }
            tui::Event::Answer { words } => {
                self.act(Act::MessageWords { words });
                self.act(Act::Send);
                self.act(Act::MessageWords { words: Box::default() });
                self.tell(Told::Cleared);
            }
            tui::Event::ReplyAside { turn } => self.tell(Told::ReplyAside { turn }),
            tui::Event::Dismiss => self.dismiss(),
            tui::Event::BareWordAside => self.tell(Told::BareWordAside { aside: true }),
        }
    }

    fn open_change(&mut self, task: u64, known: bool) {
        if known {
            if self.state().walk().is_none() {
                self.pressed(tui::Own::Change.name());
            }
        } else {
            self.composer_words(Box::default());
        }
        self.step(Event::OpenTerminalChange { task, known });
    }

    fn close_change(&mut self) {
        if self.root.terminal_change().is_some() {
            self.step(Event::CloseTerminalChange);
        } else if let Some(project) = self.root.pages().project() {
            self.went(Address::Home { project });
        }
    }

    fn dismiss(&mut self) {
        if tui::change_page(&self.root).is_some() {
            self.composer_words(Box::default());
            return;
        }
        self.act(Act::Terminal(terminal::Act::Dismiss));
        self.clear_pick();
        self.tell(Told::Cleared);
    }

    fn choose_address(&mut self, address: Address) {
        if let Address::Home { .. } = address
            && self.words().starts_with(tui::PROJECT_INPUT)
        {
            self.composer_words(Box::default());
            // Taking a project clears the picker before the new Home enters.
            self.projects(false);
        }
        self.act(Act::Go { address });
    }

    fn open_tab(&mut self, tab: tui::Tab, pick_first: bool) {
        if self.state().tab() == tab {
            return;
        }
        self.tell(Told::Tab { tab });
        self.focus.scroll = 0;
        if pick_first {
            self.build_view();
            let row = self.view.first_row();
            self.tell(Told::Picked { row, in_list: row.is_some() });
        }
    }

    fn own(&mut self, command: tui::Own, duties: &mut Duties) {
        if tui::change_page(&self.root).is_none()
            && !matches!(command, tui::Own::Ask | tui::Own::Rename | tui::Own::Close | tui::Own::Change)
        {
            self.clear_pick();
        }
        match command {
            tui::Own::Ask => {
                self.pressed(command.name());
                self.change_place(Some(ComposerPlace::Ask));
            }
            tui::Own::Talk => {
                self.act(Act::Terminal(terminal::Act::Dismiss));
                self.tell(Told::Cleared);
                self.tell(Told::TalkList { open: true });
                self.focus.active = None;
            }
            tui::Own::Waiting => {
                if let Some(tui::Event::Waiting { pick: Some(pick) }) = tui::arrow(&self.view, tui::Arrow::EnterList) {
                    self.act(Act::Terminal(terminal::Act::Dismiss));
                    self.tell(Told::Cleared);
                    self.focus.caret = 0;
                    self.tell(Told::Waiting { pick: Some(pick) });
                }
            }
            tui::Own::Project => {
                self.act(Act::Terminal(terminal::Act::Dismiss));
                self.tell(Told::Cleared);
                self.composer_words(tui::PROJECT_INPUT.into());
                self.tell(Told::FocusBox);
                self.focus.active = None;
            }
            tui::Own::Theme => {
                self.act(Act::Terminal(terminal::Act::Dismiss));
                self.tell(Told::Cleared);
                self.tell(Told::ThemeList { open: true });
                self.focus.active = None;
            }
            tui::Own::SignIn => {
                if let Some(link) = self.state().live_link() {
                    duties.open = Some(link.expose().into());
                    self.opens.push(Opening::Link);
                    self.act(Act::Terminal(terminal::Act::Dismiss));
                    self.tell(Told::Cleared);
                }
            }
            tui::Own::Rename => self.rename(),
            tui::Own::Close => self.prepare_row_close(),
            tui::Own::Send => self.choose_send_file(),
            tui::Own::Files => self.choose_downloads(),
            tui::Own::Change => {
                if let Some(tui::Event::OpenChange { task, known }) =
                    tui::command_for_input(&self.root, self.state(), self.view.words(), command.name())
                {
                    self.open_change(task, known);
                }
            }
            tui::Own::Web => {
                if let Some(address) = tui::focus(&self.view) {
                    let address = address.into();
                    if tui::change_page(&self.root).is_some() {
                        self.composer_words(Box::default());
                    } else {
                        self.act(Act::Terminal(terminal::Act::Dismiss));
                        self.tell(Told::Cleared);
                    }
                    self.open(address, duties);
                }
            }
        }
    }

    fn open(&mut self, address: Box<[u8]>, duties: &mut Duties) {
        self.opens.push(Opening::Page { address: address.clone() });
        duties.open = Some(address);
    }

    fn act(&mut self, act: Act) {
        self.step(Event::Act { action: root::Action::Pages(act) });
    }

    fn words(&self) -> &[u8] {
        if tui::change_page(&self.root).is_some() {
            self.state().command_words()
        } else if let Some(chat) = self.root.pages().chat() {
            &chat.words
        } else if let Some(chats) = self.root.pages().chats() {
            &chats.words
        } else {
            self.state().command_words()
        }
    }

    fn composer_words(&mut self, words: Box<[u8]>) {
        self.state.as_mut().expect("started TUI").pastes_mut().retain(&words);
        self.write_composer_words(words);
    }

    fn write_composer_words(&mut self, words: Box<[u8]>) {
        if tui::change_page(&self.root).is_some() {
            self.tell(Told::CommandWords { value: words });
        } else if self.root.pages().chat().is_some() {
            self.act(Act::MessageWords { words });
        } else if self.root.pages().chats().is_some() {
            self.act(Act::ChatWords { words });
        } else {
            self.tell(Told::CommandWords { value: words });
        }
    }

    fn new_chat(&mut self) {
        let Some(project) = self.root.pages().project() else { return };
        let home = Address::Home { project };
        self.pressed(TuiCommand::New.name());
        if self.root.pages().address() != &home {
            self.went(home);
        }
        self.clear_pick();
        self.tell(Told::Aside { object: None });
        self.tell(Told::WantChat { task: None });
        self.tell(Told::Notice { notice: None });
        self.notice_end = None;
        self.change_place(Some(ComposerPlace::NewChat));
    }

    fn back_to_chats(&mut self, task: u64) {
        if let Some(project) = self.root.pages().project() {
            self.went(Address::Home { project });
            self.clear_pick();
            self.open_tab(tui::Tab::Chats, false);
            self.tell(Told::WantChat { task: Some(task) });
        }
    }

    fn pressed(&mut self, name: &[u8]) {
        if let Ok(words) = core::str::from_utf8(self.words()) {
            let words = words.trim_end().as_bytes();
            if words.starts_with(b"/") && name.starts_with(words) {
                self.composer_words(Box::default());
            }
        }
    }

    fn box_key(&self) -> Option<BoxKey> {
        if let Some(place) = self.state().place() {
            return Some(BoxKey::Place { place });
        }
        let pages = self.root.pages();
        match *pages.address() {
            Address::Chat { .. } => Some(BoxKey::Chat { task: pages.chat()?.task }),
            Address::Talk { .. } => Some(BoxKey::Talk { task: pages.chat()?.task }),
            Address::Home { .. } | Address::AllHome | Address::Inbox { .. } | Address::InboxDetail { .. } => {
                Some(BoxKey::Launchpad)
            }
            Address::Chats { .. }
            | Address::NewChat
            | Address::Accounts
            | Address::Forges
            | Address::ConnectForge { .. }
            | Address::ConnectModel { .. }
            | Address::Welcome { .. }
            | Address::Task { .. }
            | Address::Work { .. }
            | Address::Goals { .. }
            | Address::WorkOverview { .. }
            | Address::Changes { .. }
            | Address::Waits { .. }
            | Address::Tasks { .. }
            | Address::Settings { .. }
            | Address::Repositories { .. }
            | Address::Models { .. }
            | Address::Builders { .. }
            | Address::Role { .. }
            | Address::Rule { .. }
            | Address::Team { .. }
            | Address::Ask { .. }
            | Address::Tell { .. }
            | Address::Adopt { .. }
            | Address::Members
            | Address::Remembered
            | Address::Told
            | Address::Limits => None,
        }
    }

    fn leaving_box(&self) -> Option<(BoxKey, Box<[u8]>)> {
        let key = self.box_key()?;
        if key == (BoxKey::Place { place: ComposerPlace::NewChat }) {
            return None;
        }
        Some((key, self.words().into()))
    }

    fn enter_box(&mut self, left: Option<(BoxKey, Box<[u8]>)>, prefilled: bool) {
        let entering = self.box_key();
        let state = self.state.as_mut().expect("started TUI");
        // Take the returning box first, so it cannot be evicted by the one left.
        if let Some((key, _)) = &left
            && entering == Some(*key)
        {
            if prefilled {
                *state.pastes_mut() = tui::paste::Pastes::empty();
                return;
            }
            // The launchpad can change its root address without changing boxes.
            let (_, words) = left.expect("same box is leaving");
            state.pastes_mut().retain(&words);
            if self.words() != words.as_ref() {
                self.composer_words(words);
            }
            return;
        }
        let words = {
            let returning = entering.and_then(|key| state.take_words(key));
            let mut pastes = core::mem::replace(state.pastes_mut(), tui::paste::Pastes::empty());
            if let Some((key, words)) = left {
                pastes.retain(&words);
                state.keep_words(key, tui::Draft { words, pastes });
            }
            if let Some(draft) = returning.filter(|_| !prefilled) {
                *state.pastes_mut() = draft.pastes;
                draft.words
            } else {
                Box::default()
            }
        };
        if prefilled {
            return;
        }
        if self.words() != words.as_ref() {
            self.composer_words(words);
        }
    }

    fn change_place(&mut self, place: Option<ComposerPlace>) {
        if place.is_some() {
            self.keep_launchpad_pick();
            self.step(Event::Visibility { shown: false });
        }
        if place.is_some()
            && self.state().closing().is_some_and(|close| matches!(close.from, tui::CloseFrom::Row { .. }))
        {
            self.tell(Told::Closing { chat: None });
        }
        let left = self.leaving_box();
        let fresh = place == Some(ComposerPlace::NewChat);
        if fresh || self.state().place() == Some(ComposerPlace::NewChat) {
            self.act(Act::ResetLaunchpadComposer);
        }
        self.tell(Told::Cleared);
        self.tell(Told::Place { place });
        if place.is_none() {
            self.show_launchpad_pick();
            self.step(Event::Visibility { shown: true });
        }
        self.enter_box(left, fresh);
    }

    fn send(&mut self, duties: &mut Duties) {
        self.send_wait = None;
        if self.root.pages().chat_name().is_some() {
            self.rename_noticed = false;
            self.act(Act::ChatName(chat_name::Act::Save));
            return;
        }
        if tui::change_page(&self.root).is_none() && self.typed_file_command(duties) {
            return;
        }
        match self.expanded_words() {
            Ok(value) => self.send_words(value, duties),
            Err(over) if matches!(self.root.pages().address(), Address::Chat { .. }) => {
                self.send_chat(Err(over));
            }
            Err(_) if tui::landing(&self.root) => self.notice(tui::Notice::SigningIn),
            Err(over) => self.notice(tui::Notice::NotSent { over }),
        }
    }

    fn send_words(&mut self, value: Box<[u8]>, duties: &mut Duties) {
        if value.as_ref() == tui::EXIT && self.root.pages().chat().is_some_and(|chat| chat.talk().is_some()) {
            self.composer_words(Box::default());
            self.leave();
            return;
        }
        if self.state().front() && (value.as_ref() == b"/quit" || value.as_ref() == tui::EXIT) {
            self.tell(Told::Cleared);
            self.quit(duties);
            return;
        }
        let in_chat = matches!(self.root.pages().address(), Address::Chat { .. });
        if tui::landing(&self.root) && (!in_chat || self.root.client().link().state == Link::SignedOut) {
            if let Some(event) = tui::landing_command(&self.root, self.state(), self.view.words(), &value) {
                self.event(event, duties);
            } else {
                self.notice(tui::Notice::SigningIn);
            }
            return;
        }
        let on_launchpad = self.root.pages().chat().is_none() && self.root.pages().project().is_some();
        self.tell(Told::NotOpened { address: None });
        self.tell(Told::Send);
        if let Some(event) = tui::command_for_input(&self.root, self.state(), self.view.words(), &value) {
            if value.as_ref() != self.words() {
                self.composer_words(Box::default());
            }
            self.event(event, duties);
            return;
        }
        if tui::change_page(&self.root).is_some() {
            return;
        }
        if self.state().place() == Some(ComposerPlace::Ask) && !value.starts_with(b"/") {
            if core::str::from_utf8(&value).is_ok_and(|words| words.trim().is_empty()) {
                return;
            }
            let words = skein_lib::bytes::concat(&[tui::Own::Ask.name(), b" ", &value]);
            self.launchpad_words(&words);
            return;
        }
        if on_launchpad && self.launchpad_words(&value) {
            return;
        }
        let words = value.as_ref();
        if words.starts_with(b"/")
            && core::str::from_utf8(words).is_ok_and(|words| !words.chars().any(char::is_whitespace))
        {
            self.unknown(words);
            return;
        }
        if in_chat && self.root.pages().chat().is_some_and(|chat| !chat.attachments().is_empty()) {
            self.send_chat(Ok(value));
            return;
        }
        if let Some(object) = self.state().aside().filter(|_| self.state().walk().is_some()) {
            if !self.fits_message(words) {
                return;
            }
            self.act(Act::Needs(needs::Act::OpenReply { object }));
            self.act(Act::CardWords { object, words: value });
            self.act(Act::Needs(needs::Act::SendReply { object }));
            self.act(Act::ChatWords { words: Box::default() });
            self.tell(Told::Walked { target: shared::NeedTarget::Object(object) });
            return;
        }
        if let Some(event) = tui::reply_number(&self.view, &value) {
            if matches!(&event, tui::Event::ReplyAside { .. }) {
                self.act(Act::MessageWords { words: Box::default() });
                self.tell(Told::Cleared);
            }
            self.event(event, duties);
            return;
        }
        if let Some(object) = self.chat_reply() {
            self.send_chat_reply(object, value);
            return;
        }
        if in_chat {
            self.send_chat(Ok(value));
            return;
        }
        if !self.fits_message(&value) || self.root.pages().project().is_none() {
            return;
        }
        if self.root.pages().chat().is_some() {
            self.send_composer(value, Act::Send);
        } else if let Address::Home { .. } = self.root.pages().address() {
            self.send_composer(value, Act::StartCopyChat);
        } else {
            self.send_composer(value, Act::StartChat);
        }
        self.tell(Told::Cleared);
    }

    fn chat_reply(&self) -> Option<jig_client::contract::ObjectKey> {
        use jig_client::contract::ObjectKey;
        self.root.pages().chat()?;
        if let Some(object @ ObjectKey::PersonTask(_)) = self.state().aside() {
            let inbox = self.root.pages().inbox()?;
            for card in &self.root.pages().needs().open(inbox) {
                if card.object == object && needs::inline_card(&self.root, card) {
                    return Some(object);
                }
            }
            return None;
        }
        let question = shared::question(&self.root, self.view.words().view())?;
        if let ObjectKey::Question { .. } = question.object { Some(question.object) } else { None }
    }

    fn beyond(&self) -> u64 {
        let pages = self.root.pages();
        if let Some(chat) = pages.chat() { chat.beyond } else { pages.chats().map_or(0, |chats| chats.beyond) }
    }

    fn fits_message(&mut self, words: &[u8]) -> bool {
        let over = root::pages::composer::over(words, self.beyond(), self.message_bound());
        if over == 0 {
            return true;
        }
        self.notice(tui::Notice::NotSent { over });
        false
    }

    fn send_composer(&mut self, words: Box<[u8]>, act: Act) {
        if self.words() == words.as_ref() {
            self.act(act);
            return;
        }
        let shown = self.words().into();
        self.write_composer_words(words);
        self.act(act);
        // A refusal or a start waiting for its answer can leave the words in the box.
        if !self.words().is_empty() {
            self.composer_words(shown);
        }
    }

    fn launchpad_words(&mut self, words: &[u8]) -> bool {
        if let Some(choice) = tui::project_choice(&self.root, self.state(), words) {
            match choice {
                Ok(project) => self.choose_address(Address::Home { project }),
                Err(words) => self.notice(tui::Notice::NoProject { words }),
            }
        } else if let Some(words) = words.strip_prefix(b"/talk ").filter(|words| !words.is_empty()) {
            let words: Box<[u8]> = words.into();
            let project = self.root.pages().project().expect("launchpad project");
            let team = root::pages::team::shown_at(&self.root, project, self.env.wall);
            if let Some(role) = team
                .facts()
                .into_iter()
                .flat_map(|facts| facts.roles.iter())
                .find(|role| role.name.get(..words.len()).is_some_and(|prefix| prefix.eq_ignore_ascii_case(&words)))
            {
                let address = Address::Talk { project, task: role.task };
                self.composer_words(Box::default());
                self.choose_address(address);
            } else {
                let project = self
                    .root
                    .pages()
                    .me(self.root.client())
                    .and_then(|me| me.projects.iter().find(|row| row.project == project))
                    .map(|row| row.name.bytes().into())
                    .unwrap_or_default();
                self.notice(tui::Notice::NoRole { project, words });
            }
        } else if let Some(tail) = words.strip_prefix(b"/draft")
            && core::str::from_utf8(tail).is_ok_and(|text| text.chars().next().is_some_and(char::is_whitespace))
        {
            self.unknown(words);
        } else if let Some(words) = words.strip_prefix(b"/ask ").filter(|words| !words.is_empty()) {
            if !self.fits_message(words) {
                return true;
            }
            let words = words.into();
            let shown = self.words().into();
            if let Some(project) = self.root.pages().project()
                && self.root.pages().address() != &(Address::Home { project })
            {
                self.start_at(Address::Home { project });
            }
            self.act(Act::ChatWords { words });
            self.act(Act::StartChat);
            if !self.words().is_empty() {
                self.composer_words(shown);
            }
            self.tell(Told::Cleared);
        } else {
            return false;
        }
        true
    }

    fn change_dial(&mut self) {
        let Some(project) = self.shown_launchpad() else { return };
        let Some(choice) = how::dial_choice(&self.root, project) else { return };
        if choice.sending {
            return;
        }
        let position = match choice.position {
            ReachDial::HandsOn => ReachDial::AsSet,
            ReachDial::AsSet => ReachDial::HandsOff,
            ReachDial::HandsOff => ReachDial::HandsOn,
        };
        self.act(Act::SetDial { project, position });
    }

    fn dial_notice(&mut self) {
        let answer = self.root.take_dial_toast();
        if let Some(needs::Toasted::DialSaved { project, position }) = answer {
            let name = self.project_label(project);
            self.notice(tui::Notice::DialSaved { project: name, position });
        } else if let Some(needs::Toasted::DialUnchanged) = answer {
            self.notice(tui::Notice::DialUnchanged);
        }
    }

    fn change_status_agent(&mut self) {
        let Some(project) = self.shown_launchpad() else { return };
        let Some(choice) = status_agent::choice(&self.root, project) else { return };
        if !choice.sending {
            self.act(Act::SetStatusAgent { project, on: !choice.on });
        }
    }

    fn status_agent_notice(&mut self) {
        match self.root.take_status_agent_answer() {
            Some(status_agent::Answer::Saved { project, on }) => {
                self.notice(tui::Notice::StatusAgentSaved { project: self.project_label(project), on });
            }
            Some(status_agent::Answer::Unchanged) => self.notice(tui::Notice::StatusAgentUnchanged),
            None => {}
        }
    }

    fn change_run_confinement(&mut self) {
        let Some(project) = self.shown_launchpad() else { return };
        let Some(choice) = run_confinement::choice(&self.root, project) else { return };
        if !choice.sending {
            self.act(Act::SetRunConfinement { project, on: !choice.on });
        }
    }

    fn run_confinement_notice(&mut self) {
        match self.root.take_run_confinement_answer() {
            Some(run_confinement::Answer::Saved { project, on }) => {
                self.notice(tui::Notice::RunConfinementSaved { project: self.project_label(project), on });
            }
            Some(run_confinement::Answer::Unchanged) => self.notice(tui::Notice::RunConfinementUnchanged),
            None => {}
        }
    }

    fn project_label(&self, project: u32) -> Box<[u8]> {
        match self.root.pages().me(self.root.client()).and_then(|me| root::address::project_name(me, project)) {
            Some(name) => name.into(),
            None => self.view.words().view().say(SharedWord::Project, &[Hole::Number(u64::from(project))]),
        }
    }

    fn notice(&mut self, notice: tui::Notice) {
        self.tell(Told::Notice { notice: Some(notice) });
        self.notice_end = Some(self.env.now.saturating_add(tui::limits::NOTICE));
    }

    fn unknown(&mut self, words: &[u8]) {
        let words = words.into();
        self.act(Act::Terminal(terminal::Act::Dismiss));
        self.notice(tui::Notice::Unknown { words });
        self.tell(Told::Cleared);
    }

    fn rename(&mut self) {
        if self.root.pages().chat_name().is_some() {
            return;
        }
        let Some((project, chip)) = tui::rename_target(&self.root, self.state()) else { return };
        self.send_wait = None;
        let task = chip.task;
        let open = shared::open_chat_rename(project, chip);
        // Consume the command, not the underlying composer draft.
        self.pressed(tui::Own::Rename.name());
        self.act(Act::ChatName(open));
        let in_chat = self.root.pages().chat().is_some();
        if in_chat {
            self.tell(Told::ReplacedBox);
        } else {
            self.tell(Told::Picked { row: Some(tui::Row::Chat { task }), in_list: true });
            // The row field uses the same focus request counter as the box.
            self.tell(Told::FocusBox);
        }
        self.rename_noticed = false;
        self.focus.active = None;

        self.build_view();
        let field = if in_chat { self.view.box_node() } else { self.view.row_name_node() };
        if let Some(node) = field
            && let Some(request) = self.view.tree().find(node).and_then(|node| node.focus)
        {
            // Honour this opening's request before the renderer can put the caret at the end.
            self.focus.honoured = self.focus.honoured.max(request);
            self.focus.node = Some(node);
            self.focus.caret = 0;
        }
    }

    fn keep_row_rename(&mut self) {
        let pages = self.root.pages();
        if pages.chat_name().is_some() && pages.chat().is_none() {
            // A closed chat may still have a row, but it no longer has a name field.
            self.build_view();
            if self.view.row_name_node().is_none() {
                self.act(Act::ChatName(chat_name::Act::Cancel));
                self.clear_pick();
            }
        }
    }

    fn rename_outcome(&mut self, was_renaming_box: bool) {
        if let Some(name) = self.root.pages().chat_name() {
            if !self.rename_noticed
                && let Some(outcome) = name.refusal()
            {
                let notice = tui::Notice::RenameFailed { outcome: outcome.clone() };
                self.rename_noticed = true;
                self.notice(notice);
            }
        } else if was_renaming_box && !self.closed {
            self.tell(Told::ReplacedBox);
        }
    }

    fn prepare_row_close(&mut self) {
        let Some(row) = tui::picked_closable_chat(&self.root, self.state()) else { return };
        let (project, task) = (row.project, row.chip.task);
        if let Some((picked, false)) = self.state().picked() {
            self.act(Act::Terminal(terminal::Act::Dismiss));
            self.tell(Told::Cleared);
            self.tell(Told::Picked { row: Some(picked), in_list: false });
        }
        self.act(Act::CloseRow { project, task });
        if self.root.pages().row_close_prepared() {
            self.tell(Told::FocusBox);
            self.focus.active = None;
        }
    }

    fn confirm(&mut self) {
        let closing =
            if self.root.pages().row_close_prepared() { self.confirming_row() } else { self.confirming_chat() };
        self.act(Act::Confirm);
        if closing.is_some() && self.root.pages().confirmation().is_some_and(|open| open.sent.is_some()) {
            self.tell(Told::Closing { chat: closing });
        }
    }

    fn confirming_row(&self) -> Option<tui::Closing> {
        let pages = self.root.pages();
        let jig_client::contract::ObjectKey::Task(task) = pages.confirmation()?.object else { return None };
        let line = pages.live_chat(self.root.client(), task)?;
        let title = shared::row_title(line.chip.title.bytes());
        Some(tui::Closing {
            task,
            project: line.project,
            title: (!title.is_empty()).then_some(title),
            from: tui::CloseFrom::Row { next: self.view.adjacent_row(tui::Row::Chat { task }).flatten() },
        })
    }

    fn confirming_chat(&self) -> Option<tui::Closing> {
        self.root.pages().chat().and_then(|chat| {
            let open = self.root.pages().confirmation()?;
            if chat.restarting
                || chat.closing.is_none()
                || open.sent.is_some()
                || open.object != jig_client::contract::ObjectKey::Task(chat.task)
                || open.act != jig_client::contract::ActKind::Cancel
            {
                return None;
            }
            let task = chat.task(self.root.client())?;
            let title = shared::row_title(task.chip.title.bytes());
            Some(tui::Closing {
                task: chat.task,
                project: task.project,
                title: (!title.is_empty()).then_some(title),
                from: tui::CloseFrom::Chat,
            })
        })
    }

    fn closed_chat(&mut self) {
        let Some(closing) = self.state().closing() else { return };
        if let tui::CloseFrom::Row { next } = closing.from {
            self.closed_row(closing.clone(), next);
            return;
        }
        let Some(chat) = self.root.pages().chat().filter(|chat| chat.task == closing.task) else {
            self.tell(Told::Closing { chat: None });
            return;
        };
        if chat.outcome_kind != Some(root::pages::chat::Sending::Close) {
            return;
        }
        let Some(outcome) = &chat.outcome else { return };
        let done = matches!(
            outcome,
            jig_client::Outcome::Answered(jig_client::Answered::Jig(jig_client::contract::Answer::Done(_)))
        );
        let closing = closing.clone();
        self.tell(Told::Closing { chat: None });
        if done {
            self.tell(Told::Closed { task: closing.task });
            self.notice(tui::Notice::Closed { task: closing.task, title: closing.title });
            self.went(Address::Home { project: closing.project });
        }
    }

    fn closed_row(&mut self, closing: tui::Closing, next: Option<tui::Row>) {
        if !matches!(self.root.pages().address(), Address::Home { .. }) {
            self.tell(Told::Closing { chat: None });
            return;
        }
        let Some(outcome) = self.root.pages().row_close_outcome() else { return };
        let notice = if root::pages::seen_answered(outcome) {
            let next = self.view.adjacent_row(tui::Row::Chat { task: closing.task }).unwrap_or(next);
            self.tell(Told::Closed { task: closing.task });
            self.tell(Told::Picked { row: next, in_list: next.is_some() });
            tui::Notice::Closed { task: closing.task, title: closing.title }
        } else {
            tui::Notice::CloseFailed { outcome: outcome.clone() }
        };
        self.tell(Told::Closing { chat: None });
        self.notice(notice);
    }

    fn leave(&mut self) {
        let Some(talk) = self.root.pages().chat().and_then(|chat| chat.talk()) else { return };
        let project = talk.project;
        if let Some(open) = talk.open() {
            let name = talk.name().unwrap_or(b"").into();
            let minutes = self
                .env
                .wall
                .as_nanos()
                .saturating_sub(open.opened.as_nanos())
                .checked_div(60_000_000_000)
                .expect("minute is nonzero")
                .max(1);
            let cost = talk.cost();
            self.notice(tui::Notice::Left { name, minutes, cost });
        }
        self.went(Address::Home { project });
    }
    fn went(&mut self, address: Address) {
        self.went_from(address, self.leaving_box(), false);
    }

    fn went_from(&mut self, address: Address, left: Option<(BoxKey, Box<[u8]>)>, prefilled: bool) {
        let from_place = self.state().place().is_some();
        self.start_at(address);
        if from_place {
            self.tell(Told::Place { place: None });
            self.show_launchpad_pick();
            self.step(Event::Visibility { shown: true });
        }
        self.enter_box(left, prefilled);
    }

    /// A start may pass through `NewChat` or `Home` without ending the TUI place.
    fn start_at(&mut self, address: Address) {
        self.send_wait = None;
        self.keep_launchpad_pick();
        let start = address == (Address::Inbox { filter: Filter::ALL });
        self.step(Event::Went { place: Place::Address(address) });
        self.tell(Told::Went);
        if start {
            self.tell(Told::LaunchpadShown { project: None });
        } else {
            self.show_launchpad_pick();
        }
    }

    fn shown_launchpad(&self) -> Option<u32> {
        if self.state().place().is_none()
            && let Address::Home { project } = *self.root.pages().address()
        {
            Some(project)
        } else {
            None
        }
    }

    fn keep_launchpad_pick(&mut self) {
        if let Some(project) = self.shown_launchpad() {
            self.tell(Told::LaunchpadHidden { project });
        }
    }

    fn show_launchpad_pick(&mut self) {
        if let Some(project) = self.shown_launchpad() {
            self.tell(Told::LaunchpadShown { project: Some(project) });
        }
    }

    fn project_drawn(&self) -> Option<u32> {
        if !tui::page_drawn(&self.root, self.state()) {
            return None;
        }
        let pages = self.root.pages();
        let client = self.root.client();
        if let Address::Home { project } = pages.address() {
            if matches!(client.link().state, Link::SignedOut | Link::OutOfDate) {
                return None;
            }
            pages.me(client)?.projects.iter().any(|row| row.project == *project).then_some(*project)
        } else if let Address::Chat { .. } = pages.address() {
            Some(pages.chat()?.task(client)?.project)
        } else if let Address::Talk { project, .. } = pages.address() {
            Some(*project)
        } else {
            None
        }
    }

    fn launchpad(&mut self, project: Option<u32>) {
        if self.root.client().link().state == Link::Live
            && let Some(project) = project.or(self.root.pages().project())
            && let Some(me) = self.root.pages().me(self.root.client())
            && !me.projects.iter().any(|row| row.project == project)
        {
            self.went(Address::Inbox { filter: Filter::ALL });
            return;
        }
        if self.root.pages().address() == &(Address::Inbox { filter: Filter::ALL })
            && self.root.client().link().state == Link::Live
            && let Some(me) = self.root.pages().me(self.root.client())
            && let Some(first) = me.projects.get(0)
        {
            let project = self.project.filter(|project| me.projects.iter().any(|row| row.project == *project));
            let project = project.unwrap_or(first.project);
            // Reading `me` can open an empty root composer before we leave the start address.
            let words = self.state().command_words();
            let left = if self.state().place().is_none() && !words.is_empty() {
                Some((BoxKey::Launchpad, words.into()))
            } else {
                self.leaving_box()
            };
            self.went_from(Address::Home { project }, left, false);
        }
    }

    fn show(&mut self, address: Address) {
        if address == Address::NewChat
            && let Some(home) = self.root.launchpad_chat_prefill()
        {
            let mut left = self.leaving_box();
            // A typed choice number is not a draft to restore on return.
            if let Some((_, words)) = &mut left
                && words.as_ref() == b"1"
            {
                *words = Box::default();
            }
            self.went_from(home, left, true);
            self.clear_pick();
            return;
        }
        let project = match &address {
            Address::AllHome | Address::Home { .. } | Address::Chat { .. } | Address::Talk { .. } => {
                self.went(address);
                return;
            }
            Address::Inbox { filter } | Address::InboxDetail { filter, .. } if *filter == Filter::ALL => {
                self.went(address);
                return;
            }
            Address::Goals { project, .. }
            | Address::Waits { project, .. }
            | Address::Tasks { project, .. }
            | Address::WorkOverview { project }
            | Address::Changes { project }
            | Address::Settings { project }
            | Address::Repositories { project }
            | Address::Models { project }
            | Address::Builders { project }
            | Address::Team { project, .. }
            | Address::Role { project, .. }
            | Address::Rule { project, .. }
            | Address::Ask { project }
            | Address::Tell { project }
            | Address::Adopt { project } => Some(*project),
            Address::Inbox { filter } | Address::InboxDetail { filter, .. } => filter.project,
            Address::Chats { .. }
            | Address::NewChat
            | Address::Told
            | Address::Remembered
            | Address::Members
            | Address::Limits
            | Address::Accounts
            | Address::Forges
            | Address::ConnectForge { .. }
            | Address::ConnectModel { .. }
            | Address::Welcome { .. }
            | Address::Task { .. }
            | Address::Work { .. } => None,
        };
        if let Some(project) = project.or(self.root.pages().project()) {
            self.went(Address::Home { project });
        }
    }

    fn next_approval(&mut self) {
        self.approval_number = self.approval_number.checked_add(1).expect("approval number fits u64");
        self.asked_opening = Some(self.state().openings());
        self.browse = false;
    }

    fn ask(&mut self, duties: &mut Duties) {
        self.next_approval();
        if self.state().address().at_name() {
            self.listener = Listener::Opening { asked: self.root.asked() };
            self.tell(Told::Listener { opening: true });
            duties.listen = true;
        } else {
            self.browse = true;
            self.step(Event::AskApproval { port: None });
        }
    }

    fn listener_wanted(&self) -> bool {
        if self.closed || self.refused() || self.need.is_some() || self.root.client().link().state != Link::SignedOut {
            return false;
        }
        match self.listener {
            Listener::None => false,
            Listener::Opening { asked } => {
                self.asked_opening == Some(self.state().openings()) && self.root.asked() == asked
            }
            Listener::Open { port, asking } => {
                !tui::may_ask_again(self.state(), &self.root)
                    && match self.root.asked() {
                        // Once our ask was answered, Asking belongs to a replacement.
                        Some(root::asked::State::Asking) => asking,
                        Some(root::asked::State::Asked { port: asked, .. }) => asked == Some(port),
                        None | Some(root::asked::State::NotAsked(_)) => false,
                    }
            }
        }
    }

    fn unlisten(&mut self, duties: &mut Duties) {
        if !matches!(self.listener, Listener::None) {
            self.listener = Listener::None;
            self.browse = false;
            self.tell(Told::Listener { opening: false });
            duties.unlisten = true;
        }
    }

    fn listening(&mut self, port: Option<u16>, duties: &mut Duties) {
        if matches!(self.listener, Listener::Opening { .. }) && self.listener_wanted() {
            self.listener = port.map_or(Listener::None, |port| Listener::Open { port, asking: true });
            self.tell(Told::Listener { opening: false });
            self.browse = true;
            self.step(Event::AskApproval { port });
        } else {
            self.unlisten(duties);
            duties.unlisten |= port.is_some();
        }
    }

    fn returned(&mut self, returned: &crate::loopback::Returned) -> crate::loopback::Answer {
        if let Listener::Open { port, .. } = self.listener
            && self.listener_wanted()
            && let Some(root::asked::State::Asked { code, port: Some(asked), .. }) = self.root.asked()
            && asked == port
            && let Some(grant) = crate::loopback::grant(returned, port)
        {
            let to = tui::approval_address(self.state().address(), Some(code));
            self.step(Event::Granted { grant });
            return crate::loopback::Answer::Redirect { to };
        }
        crate::loopback::Answer::NotFound
    }

    fn approval(&mut self, duties: &mut Duties) {
        if !self.listener_wanted() {
            self.unlisten(duties);
        } else if let Listener::Open { asking, .. } = &mut self.listener
            && matches!(self.root.asked(), Some(root::asked::State::Asked { .. }))
        {
            *asking = false;
        }
        if self.closed || self.refused() || self.need.is_some() {
            return;
        }
        if self.root.client().link().state == Link::SignedOut && self.asked_opening != Some(self.state().openings()) {
            self.ask(duties);
            self.route(duties);
        }
        if self.browse {
            match self.root.asked() {
                Some(root::asked::State::Asked { code, port, .. }) => {
                    let code = if self.state().address().at_name() && port.is_none() { None } else { Some(code) };
                    duties.open = Some(tui::approval_address(self.state().address(), code));
                    self.opens.push(Opening::Approval { number: self.approval_number });
                    self.tell(Told::Browse);
                    self.browse = false;
                }
                Some(root::asked::State::NotAsked(_)) => self.browse = false,
                None | Some(root::asked::State::Asking) => {}
            }
        }
    }

    fn heard(&mut self, event: jig_client::Event) {
        if matches!(&event, jig_client::Event::Stored | jig_client::Event::NotStored)
            && self.root_writes.pop() != Some(true)
        {
            return;
        }
        let local = match &event {
            jig_client::Event::Reply { exchange, .. } | jig_client::Event::Lost { exchange } => self
                .need
                .as_ref()
                .is_some_and(|need| matches!(need.phase, Phase::Signing(Some(token)) if token == *exchange)),
            jig_client::Event::Start { .. }
            | jig_client::Event::StartUnlinked { .. }
            | jig_client::Event::SignIn { .. }
            | jig_client::Event::SignOut
            | jig_client::Event::Authorize { .. }
            | jig_client::Event::AskLink
            | jig_client::Event::AskApproval { .. }
            | jig_client::Event::ReadApproval { .. }
            | jig_client::Event::DecideApproval { .. }
            | jig_client::Event::ApprovalAnswer { .. }
            | jig_client::Event::SignOutLost
            | jig_client::Event::Watch { .. }
            | jig_client::Event::Unwatch { .. }
            | jig_client::Event::Read { .. }
            | jig_client::Event::Send { .. }
            | jig_client::Event::Carry { .. }
            | jig_client::Event::Part { .. }
            | jig_client::Event::Done { .. }
            | jig_client::Event::Up { .. }
            | jig_client::Event::Stored
            | jig_client::Event::NotStored
            | jig_client::Event::Streamed { .. }
            | jig_client::Event::StreamLetGo
            | jig_client::Event::StreamResume
            | jig_client::Event::StreamGone => false,
        };
        let answered = if let jig_client::Event::Reply { exchange, .. } = &event {
            self.signing.remove(exchange).then_some(false)
        } else if let jig_client::Event::Lost { exchange } = &event {
            self.signing.remove(exchange).then_some(true)
        } else {
            None
        };
        self.step(Event::Client { event });
        if self.refused() {
            return;
        }
        if local && self.root.client().link().state == Link::SignedOut {
            match self.root.client().link().not_signed_in {
                Some(jig_client::NotSignedIn::LinkUsed | jig_client::NotSignedIn::LinkExpired) => self.again_local(),
                Some(jig_client::NotSignedIn::NotReady | jig_client::NotSignedIn::Busy) if self.state().front() => {}
                None
                | Some(
                    jig_client::NotSignedIn::Approval(_)
                    | jig_client::NotSignedIn::LinkUnknown
                    | jig_client::NotSignedIn::NotReady
                    | jig_client::NotSignedIn::Busy
                    | jig_client::NotSignedIn::Full { .. },
                ) => self.end_local(),
            }
        }
        if let Some(lost) = answered {
            self.tell(Told::Answered { lost });
        }
    }

    fn route(&mut self, duties: &mut Duties) {
        while let Some(request) = self.out.pop() {
            match route::down(request) {
                Down::Shell(jig_client::Request::ServiceCredential { .. })
                | Down::Duty(Duty::SignOut | Duty::Fact(_))
                | Down::Notice(_)
                | Down::Unlinked(_) => {}
                Down::Shell(request) => {
                    if let jig_client::Request::Exchange { exchange, message: Message::SignInLink(_), .. } = &request {
                        if self.local_signing {
                            if let Some(need) = &mut self.need
                                && let Phase::Signing(token) = &mut need.phase
                            {
                                *token = Some(*exchange);
                            }
                        } else {
                            self.signing.insert(*exchange).expect("bounded sign-in exchanges");
                            self.tell(Told::Asked);
                        }
                    }
                    if matches!(&request, jig_client::Request::Exchange { message: Message::SignInApproval(_), .. }) {
                        self.local_signing = false;
                    }
                    if matches!(&request, jig_client::Request::Save { .. } | jig_client::Request::Erase { .. }) {
                        self.root_writes.push(true);
                    }
                    duties.asked.push(request);
                }
                Down::Duty(Duty::Copy { token }) => {
                    self.step(Event::Copied { token, written: root::copy::Written::Refused });
                }
                Down::Duty(Duty::Save { task, number, name, bytes }) => {
                    if self.download_directory {
                        assert!(duties.save.is_none(), "one download duty per report");
                        duties.save = Some(Save { task, number, name, bytes });
                    } else {
                        self.written(task, number, Err(b"no download directory is set".as_slice().into()));
                    }
                }
                Down::Duty(Duty::Show { address, .. }) => self.show(address),
            }
        }
    }

    fn written(&mut self, task: u64, number: u64, written: Result<Box<[u8]>, Box<[u8]>>) {
        let saving = written.is_ok()
            && self.root.pages().chat().is_some_and(|chat| {
                chat.task == task && chat.download_in_flight() == Some(DownloadProgress::Saving { number })
            });
        let saved = match written {
            Ok(path) => root::Saved::Written { path },
            Err(why) => root::Saved::Failed { why },
        };
        self.step(Event::Saved { task, number, saved });
        if saving
            && let Some(chat) = self.root.pages().chat()
            && chat.task == task
            && let Some(DownloadNotice::Saved { saved: root::Saved::Written { path }, .. }) = chat.download_notice()
        {
            self.notice(tui::Notice::DownloadSaved { path: path.clone() });
        }
    }

    fn keep_theme(&mut self, choice: ThemeChoice, duties: &mut Duties) {
        if self.handed {
            self.front_theme = Some(choice);
        }
        self.choice = choice;
        self.tell(Told::Theme { choice, terminal: self.terminal });
        let theme = match choice.scheme(self.terminal) {
            tui::Scheme::Dark => terminal::Theme::Dark,
            tui::Scheme::Light => terminal::Theme::Light,
        };
        self.step(Event::LookKept { look: Look { theme, ..self.root.pages().look() } });
        self.theme = tui::theme(choice.scheme(self.terminal), self.background);
        self.keep_preference(THEME_KEY, choice.print(), duties);
    }

    fn keep_preference(&mut self, key: &[u8], bytes: &[u8], duties: &mut Duties) {
        self.route(duties);
        let mut records = List::with_capacity(1);
        records.push(jig_client::Record { key: key.into(), bytes: bytes.into() }).expect("one preference record");
        duties.asked.push(jig_client::Request::Save { records });
        self.root_writes.push(false);
    }

    fn stage(&mut self, stage: tui::BoxStage, duties: &mut Duties) {
        let ended = matches!(stage, tui::BoxStage::Ended { .. });
        if !self.stopping || matches!(stage, tui::BoxStage::Ended { .. } | tui::BoxStage::Failed { .. }) {
            self.tell(Told::Stage { stage, at: self.env.wall });
        }
        if self.state().box_stage() == &tui::BoxStage::Stopping {
            self.stopping = true;
            self.need = None;
            self.tell(Told::Stay);
        }
        if ended && self.stopping {
            self.close(duties);
        }
    }

    fn stop(&mut self, duties: &mut Duties) {
        if !self.state().front() || matches!(self.state().box_stage(), tui::BoxStage::Ended { .. }) {
            self.close(duties);
        } else if self.stopping {
            duties.stop = Some(Stop::Second);
        } else {
            self.stopping = true;
            self.need = None;
            self.tell(Told::Stay);
            self.tell(Told::Stage { stage: tui::BoxStage::Stopping, at: self.env.wall });
            duties.stop = Some(Stop::First);
        }
    }

    fn quit(&mut self, duties: &mut Duties) {
        if !self.state().front() || matches!(self.state().box_stage(), tui::BoxStage::Ended { .. }) {
            self.close(duties);
        } else if self.stopping
            || self.state().quitting()
            || !matches!(self.state().box_stage(), tui::BoxStage::Running)
            || matches!(self.state().box_state(), tui::BoxState::GaveUp { .. })
            || !tui::work_runs(&self.root, self.state())
        {
            self.stop(duties);
        } else {
            self.tell(Told::Quitting);
        }
    }

    fn close(&mut self, duties: &mut Duties) {
        if self.root.pages().chat_name().is_some() {
            self.act(Act::ChatName(chat_name::Act::Cancel));
        }
        self.unlisten(duties);
        // The native shell closes its exchanges in the same step as this duty;
        // a new leave queued here would be dropped. Let that lease expire.
        self.attending = None;
        self.undo.clear();
        self.closed = true;
        duties.close = true;
    }

    // Fill a short body ahead of other reads. Once full, the lead yields to
    // the reads requested by the lines on screen (chat.md, 1, The lead).
    fn read_history(&mut self, duties: &mut Duties) {
        if self.closed || self.stopping || self.view.pane_mode() == Some(Mode::Draft) {
            return;
        }
        let Some(history) = self.history_body() else { return };
        if !self.root.pages().chat().is_some_and(|chat| chat.can_read_earlier(self.root.client(), true)) {
            return;
        }
        let (focus, measured) = self.layout_page(Some(history), false);
        // The earlier hint and the catch-up hint cannot fill the body by themselves.
        let hints = 1 + u32::from(self.view.catch_up_row_in_body());
        let padding = u32::from(self.state().history_padding());
        let short = measured.saturating_sub(hints + padding) < u32::from(focus.rows);
        if focus.rows != 0
            && (short || focus.scroll < u32::from(focus.rows) * HISTORY_LEAD_SCREENS)
            && self.root.pages().chat().is_some_and(|chat| chat.can_read_earlier(self.root.client(), short))
        {
            self.act(Act::Older);
            root::settle(&mut self.root, &self.env, &mut self.out);
            self.route(duties);
            self.build_view();
        }
    }

    fn history_body(&self) -> Option<HistoryBody> {
        if !self.view.conversation() {
            return None;
        }
        let chat = self.root.pages().chat()?;
        Some(HistoryBody {
            window: HistoryWindow { document: chat.document, version: chat.history_window() },
            earlier: if chat.opening_history() || chat.opening_history_failed() { None } else { Some(chat.earlier()) },
        })
    }

    fn conversation_focus(&self, conversation: Option<HistoryWindow>, draft: bool) -> Focus {
        let mut focus = self.focus;
        let changed = conversation != self.conversation;
        if changed {
            // End requests count from zero in each conversation.
            focus.ended = 0;
        }
        if changed || draft != self.draft_shown {
            focus.follow = conversation.is_some() && !draft;
            if changed || draft {
                focus.scroll = 0;
                focus.anchor = None;
            }
        }
        focus
    }

    pub fn frame(&mut self) -> &Frame {
        #[cfg(test)]
        self.laid_for.clear();
        if self.state.as_ref().is_some_and(|state| matches!(state.file_input(), Some(tui::FileInput::Downloads { .. })))
        {
            // The files pane never lays out the chat or the diff with its own focus.
            let mut focus = Focus::default();
            self.lay_frame(&mut focus);
        } else if tui::change_page(&self.root).is_some() {
            let (focus, _) = self.layout(self.focus);
            self.focus = focus;
        } else if self.state.is_some() {
            let draft = self.view.pane_mode() == Some(Mode::Draft);
            let history = self.history_body();
            let conversation = history.and_then(HistoryBody::transcript);
            let (focus, measured) = self.layout_page(history, draft);
            self.bottom_history = match history {
                Some(body)
                    if self.bottom_history == Some(body.window)
                        || (!draft
                            && body.earlier == Some(Earlier::More)
                            && focus.rows != 0
                            && measured <= u32::from(focus.rows)) =>
                {
                    Some(body.window)
                }
                _ => None,
            };
            let rows = u32::from(focus.rows);
            self.view.presented_body(
                conversation.is_some()
                    && !draft
                    && focus.rows != 0
                    && (measured == rows || (focus.follow && measured > rows && focus.scroll + rows >= measured)),
            );
            self.focus = focus;
            self.conversation = conversation;
            self.draft_shown = draft;
            if !self.view.keys_shown()
                && self.focus.rows.saturating_add(self.view.waiting_height()) != 0
                && let Some(first) = self.view.window_first()
            {
                self.tell(Told::Window { first });
            }
        } else {
            self.frame.clear(self.size, Cell::BLANK);
        }
        &self.frame
    }

    // Measure the body's own rows, then put just enough empty rows above them.
    // Use the same starting focus on both passes; only the padded frame is shown.
    fn layout_page(&mut self, history: Option<HistoryBody>, draft: bool) -> (Focus, u32) {
        let start = self.conversation_focus(history.and_then(HistoryBody::transcript), draft);
        let bottom = !draft && history.is_some_and(|body| body.bottom(self.bottom_history));
        if !bottom {
            self.history_padding(0);
            return self.layout(start);
        }
        let (focus, measured) = self.layout(start);
        let body = measured.saturating_sub(u32::from(self.state().history_padding()));
        let padding = focus.rows.saturating_sub(u16::try_from(body).unwrap_or(u16::MAX));
        if self.history_padding(padding) { self.layout(start) } else { (focus, measured) }
    }

    fn history_padding(&mut self, rows: u16) -> bool {
        if self.state().history_padding() == rows {
            return false;
        }
        self.tell(Told::HistoryPadding { rows });
        self.build_view();
        true
    }

    fn layout(&mut self, start: Focus) -> (Focus, u32) {
        let mut focus = start;
        let mut measured = self.lay_frame(&mut focus);
        // Measure without the waiting band if a resize let it take the whole body.
        if focus.rows == 0 && self.view.waiting_height() != 0 {
            self.tell(Told::Body { rows: 0 });
            self.build_view();
            focus = start;
            measured = self.lay_frame(&mut focus);
        }
        let rows = focus.rows.saturating_add(self.view.waiting_height());
        // Paging the keys does not reseat the list hidden behind them.
        if !self.view.keys_shown() && rows != self.state().body_rows() {
            self.tell(Told::Body { rows });
            self.build_view();
            // Only the frame shown can change the scroll or honour a focus request.
            focus = start;
            measured = self.lay_frame(&mut focus);
            assert_eq!(
                focus.rows.saturating_add(self.view.waiting_height()),
                rows,
                "the other bands determine the room for the conversation and waiting list"
            );
        }
        (focus, measured)
    }

    fn lay_frame(&mut self, focus: &mut Focus) -> u32 {
        #[cfg(test)]
        self.laid_for.push(self.built_for);
        let measured =
            skein_ui_screen::render_with_body(self.view.tree(), &self.theme, self.size, focus, &mut self.frame);
        if focus.follow != self.state().follows_end()
            && !self.view.keys_shown()
            && self.view.pane_mode() == Some(root::pages::chat::document::Mode::Chat)
            && let Some(chat) = self.root.pages().chat()
            && let root::pages::chat::Copy::Held(_) = chat.copy()
        {
            // Laying the body can reach its end. Only the copy's quiet-line words change.
            self.tell(Told::Following { end: focus.follow });
            self.build_view();
            skein_ui_screen::render_with_body(self.view.tree(), &self.theme, self.size, focus, &mut self.frame)
        } else {
            measured
        }
    }

    #[must_use]
    pub fn tree(&self) -> &skein_ui::Tree {
        self.view.tree()
    }

    fn page_pane(&mut self, key: &Key) {
        use root::pages::chat::document::Mode;
        let key = match self.view.pane_mode() {
            Some(Mode::Split) => key,
            Some(Mode::Draft) if *key == Key::AltPageUp => &Key::PageUp,
            Some(Mode::Draft) => &Key::PageDown,
            Some(Mode::Chat) | None => return,
        };
        let result = command(key, self.view.tree(), &mut self.focus, &mut self.deleted, &self.bounds);
        assert!(matches!(result, Command::Moved | Command::Nothing), "page keys only scroll");
        if result == Command::Moved && matches!(key, Key::PageUp | Key::PageDown) {
            self.view.release_catch_up_space();
        }
    }

    fn page_alias(&self, key: &Key) -> Option<Key> {
        if let Some(page @ (Key::PageUp | Key::PageDown | Key::AltPageUp | Key::AltPageDown)) =
            alias(key, self.view.tree(), &self.focus)
        {
            Some(page)
        } else {
            None
        }
    }

    #[must_use]
    pub fn event_of(&self, key: &Key) -> Option<tui::Event> {
        let state = self.state.as_ref()?;
        if self.refused() {
            return None;
        }
        let page = self.page_alias(key);
        let key = page.as_ref().unwrap_or(key);
        if matches!(key, Key::AltPageUp | Key::AltPageDown) {
            return None;
        }
        if state.file_input().is_some() {
            return self.file_key_event(key);
        }
        if let Some(event) = self.key_before_reader(key) {
            return Some(event);
        }
        if self.view.keys_shown() || self.view.waiting_focused() {
            return None;
        }
        if *key == Key::ControlUnderscore {
            return self.undo_event();
        }
        if let Some(edit) = self.paste_key(key) {
            return match edit {
                paste::EditKey::Input { event, .. } => Some(event),
                paste::EditKey::Refused(_) | paste::EditKey::Nothing => None,
            };
        }
        let mut focus = self.focus;
        let mut deleted = self.deleted.clone();
        match list_command(&self.view, key, &mut focus, &mut deleted, &self.bounds) {
            Command::Act { node, act } => tui::event(&self.view, node, act),
            Command::Nothing => self.key_without_act(key),
            Command::Moved | Command::Close => None,
        }
    }

    fn back(&self, key: &Key) -> Option<tui::Event> {
        let node = self.focus.node?;
        if *key == Key::Left {
            tui::back(&self.view, node, self.focus.caret)
        } else if *key == Key::Control(b'b') {
            self.view.ctrl_b_back(node)
        } else {
            None
        }
    }

    fn key_before_reader(&self, key: &Key) -> Option<tui::Event> {
        if *key == Key::Escape && tui::change_page(&self.root).is_some() {
            return tui::escape(&self.view);
        }
        if let Some(event) = self.file_menu_key(key) {
            return Some(event);
        }
        if self.view.waiting_focused() {
            if *key == Key::Escape {
                return tui::escape(&self.view);
            }
            return if *key == Key::Right { None } else { self.arrow(key) };
        }
        if *key == Key::Char('?') {
            return self.view.keys_key();
        }
        if self.view.keys_shown() {
            return if *key == Key::Escape { tui::escape(&self.view) } else { None };
        }
        if *key == Key::Control(b'o') {
            return tui::pane_key(&self.view);
        }
        if *key == Key::Control(b't') {
            return tui::calls_key(&self.view);
        }
        self.arrow(key).or_else(|| self.back(key)).or_else(|| self.row_shortcut(key))
    }

    fn arrow(&self, key: &Key) -> Option<tui::Event> {
        let aliased =
            if (self.view.list_focused() || self.view.waiting_focused()) && !matches!(key, Key::Control(b'p' | b'n')) {
                None // The box's editing aliases are not list keys.
            } else {
                alias(key, self.view.tree(), &self.focus)
            };
        let arrow = match aliased.as_ref().unwrap_or(key) {
            Key::Up => tui::Arrow::Up,
            Key::Down => tui::Arrow::Down,
            Key::Home => tui::Arrow::Home,
            Key::End => tui::Arrow::End,
            Key::PageUp => tui::Arrow::PageUp,
            Key::PageDown => tui::Arrow::PageDown,
            Key::Control(b'g') => tui::Arrow::EnterList,
            Key::Tab => tui::Arrow::Tab,
            Key::BackTab => tui::Arrow::BackTab,
            Key::Char(digit @ '1'..='5') => tui::Arrow::SelectTab(digit.to_digit(10).expect("tab digit")),
            Key::Char(' ') if self.view.tab() == Some(tui::Tab::Config) => tui::Arrow::Open,
            Key::Char('c') => tui::Arrow::ClosedChats,
            Key::Char('o') => tui::Arrow::Web,
            Key::Enter | Key::Right => tui::Arrow::Open,
            Key::Char(_)
            | Key::Paste(_)
            | Key::PasteTooLong
            | Key::Backspace
            | Key::AltBackspace
            | Key::Delete
            | Key::Left
            | Key::ControlLeft
            | Key::ControlRight
            | Key::AltLeft
            | Key::AltRight
            | Key::AltPageUp
            | Key::AltPageDown
            | Key::Escape
            | Key::Control(_)
            | Key::ControlAlt(_)
            | Key::ControlUnderscore
            | Key::Alt(_) => return None,
        };
        tui::arrow(&self.view, arrow)
    }

    fn row_shortcut(&self, key: &Key) -> Option<tui::Event> {
        if !self.view.list_focused() {
            return None;
        }
        if *key == Key::Char('n') && matches!(self.view.picked(), Some((tui::Row::Chat { .. }, true))) {
            return Some(tui::Event::Picked { row: None });
        }
        if *key == Key::Char('r') && self.view.open_chat_picked() {
            return Some(tui::Event::Own { command: tui::Own::Rename });
        }
        if matches!(key, Key::Char('d') | Key::Delete | Key::Backspace) && self.view.open_chat_picked() {
            return tui::picked_closable_chat(&self.root, self.state())
                .map(|_| tui::Event::Own { command: tui::Own::Close });
        }
        None
    }

    fn key_without_act(&self, key: &Key) -> Option<tui::Event> {
        if *key == Key::Escape {
            tui::escape(&self.view)
        } else if *key == Key::Char('/') && self.view.list_focused() {
            // Even when the box cannot hold another byte, return from the list.
            Some(tui::Event::Picked { row: None })
        } else {
            None
        }
    }

    #[must_use]
    pub fn deadline(&self) -> Option<Time> {
        if self.closed || self.refused() {
            return None;
        }
        let tick = self.view.tick().map(|tick| {
            let span = Duration::from_nanos(tick.as_nanos().saturating_sub(self.env.wall.as_nanos()));
            self.env.now.saturating_add(span)
        });
        let local = self.need.as_ref().and_then(|need| match need.phase {
            Phase::Again(at) => Some(at),
            Phase::Reading | Phase::Signing(_) => None,
        });
        let renew = self.attending.as_ref().map(|attending| attending.renew);
        skein_lib::earliest(
            skein_lib::earliest(skein_lib::earliest(root::next_deadline(&self.root), tick), local),
            skein_lib::earliest(self.notice_end, renew),
        )
    }
}

#[cfg(test)]
#[path = "tests.rs"]
pub(crate) mod tests;

fn list_command(
    view: &tui::View,
    key: &Key,
    focus: &mut Focus,
    deleted: &mut Box<[u8]>,
    bounds: &skein_ui::Limits,
) -> Command {
    if matches!(
        key,
        Key::Up | Key::Down | Key::Control(b'p' | b'n') | Key::Tab | Key::BackTab | Key::PageUp | Key::PageDown
    ) && view.row_name_node().is_some()
    {
        return Command::Nothing;
    }
    if view.list_focused() {
        if *key == Key::Char('/') {
            let Some(node) = view.box_node() else { return Command::Nothing };
            focus.node = Some(node);
            focus.caret = view
                .tree()
                .find(node)
                .and_then(|node| node.value.as_ref())
                .map_or(0, |value| u32::try_from(value.text.len()).expect("box text fits"));
        } else if *key != Key::Control(b'c') {
            return Command::Nothing;
        }
    }
    if *key == Key::Char('5') && view.ignores_fifth_tab_key() {
        return Command::Nothing;
    }
    if matches!(key, Key::Tab | Key::Enter)
        && tui::escape(view) == Some(tui::Event::BareWordAside)
        && let Some(completed) = complete_bare_word(view, focus, bounds)
    {
        return completed;
    }
    if *key == Key::Tab {
        if picker_active(view, focus) {
            return Command::Nothing;
        }
        if let Some(completed) = complete_project(view, focus, bounds) {
            return completed;
        }
    }
    if let Some(node) = paste::link_field(view, focus) {
        return command(key, view.tree(), focus, deleted, &paste::link_bounds(bounds, node));
    }
    command(key, view.tree(), focus, deleted, bounds)
}

// Picker labels describe choices, not words that can be completed in the composer.
fn picker_active(view: &tui::View, focus: &Focus) -> bool {
    use root::pages::choice;
    use skein_ui_screen::options;
    let tree = view.tree();
    let Some(menu) = options::menu(tree, focus.node) else { return false };
    let Some(active) = options::active(tree, menu.id, focus.active) else { return false };
    matches!(
        tui::event(view, active, skein_ui::Act::Press),
        Some(tui::Event::Act {
            act: Act::Terminal(terminal::Act::ChooseModel { .. })
                | Act::Choice(choice::Act::Effort { .. } | choice::Act::Speed { .. }),
        })
    )
}

// A bare word is a prefix only after the slash (temper/docs/design/client/tui/pages/launchpad.md, 7,
// *Commands from a bare word*). Enter and Tab both edit the box here, not run the command.
fn complete_bare_word(view: &tui::View, focus: &mut Focus, bounds: &skein_ui::Limits) -> Option<Command> {
    use skein_ui_screen::options;
    let tree = view.tree();
    let field = tree.find(focus.node?)?;
    let menu = options::menu(tree, focus.node)?;
    let active = options::active(tree, menu.id, focus.active)?;
    let tui::Event::Typed { value } = tui::event(view, active, skein_ui::Act::Press)? else { return None };
    complete_name(field, active, value, focus, bounds)
}

// Skein's Tab completes literal prefixes. The project picker also admits ASCII-case variants.
fn complete_project(view: &tui::View, focus: &mut Focus, bounds: &skein_ui::Limits) -> Option<Command> {
    use skein_ui_screen::options;
    let tree = view.tree();
    let field = tree.find(focus.node?)?;
    let value = field.value.as_ref()?.text.as_ref();
    let prefix = value.strip_prefix(tui::PROJECT_INPUT)?;
    let menu = options::menu(tree, focus.node)?;
    let active = options::active(tree, menu.id, focus.active)?;
    let name = tree.find(active)?.name.as_deref()?;
    let project = name.strip_prefix(tui::PROJECT_INPUT)?;
    let start = project.get(..prefix.len())?;
    if start == prefix || !start.eq_ignore_ascii_case(prefix) {
        return None;
    }
    complete_name(field, active, name.into(), focus, bounds)
}

fn complete_name(
    field: &skein_ui::Node,
    active: skein_ui::NodeId,
    value: Box<[u8]>,
    focus: &mut Focus,
    bounds: &skein_ui::Limits,
) -> Option<Command> {
    let other = skein_lib::usize_of(field.text_bytes()).saturating_sub(field.value.as_ref()?.text.len());
    if value.len().saturating_add(other) > skein_lib::usize_of(bounds.text_per_node) {
        return Some(Command::Nothing);
    }
    focus.active = Some(active);
    focus.caret = u32::try_from(value.len()).expect("item name fits node text bound");
    Some(Command::Act { node: field.id, act: skein_ui::Act::Input { value } })
}

fn same_origin(origin: &tui::Origin, authority: &[u8]) -> bool {
    match origin {
        tui::Origin::Http(_) => origin.authority().as_ref() == authority,
        tui::Origin::Https { .. } => false,
    }
}
