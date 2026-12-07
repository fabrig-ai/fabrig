//! temper's pages own their handles and navigation (client/root.md, 1.1).
//! Home keeps its drawing when resumed without changes (temper/docs/design/client/pages/work.md, 1, Shown again).
use crate::ChatsFilter;
use crate::{Address, Limits, address::ProjectPage, owner::Owner};
use alloc::boxed::Box;
use jig_client::{
    Client, Handle, Latest, Link, Readable, Told, Watchable,
    contract::{Delivery, Me, Read, Subject},
};
use skein_lib::{Env, List, Queue, Time};
use temper_client_protocol_wire::v1::Record;
mod root;
pub use root::{Parts, Root, Routing};
pub mod accounts;
mod activity;
pub mod builders;
pub mod calls;
pub mod changes;
pub mod chat;
pub use chat::files::{Given, Saved};
pub mod chat_name;
mod ended;
pub mod members;
pub mod remembered;
pub mod roles;
pub mod told;
/// Whether this is an Ask temper chat (client/pages/chat/document.md, 1).
#[must_use]
pub fn chat_offers_draft(root: &dyn Root, task: &jig_client::contract::Task) -> bool {
    if let Some(chat) = root.pages().chat()
        && chat.task == task.chip.task
        && chat.talk().is_some()
    {
        return false;
    }
    chat::asking(root.client(), task)
}
pub mod all_home;
pub mod attention;
pub mod chats;
pub mod choice;
pub mod composer;
pub mod connect_model;
pub mod decided;
pub use crate::delegation;
pub mod delete_project;
pub mod findings;
pub mod goal;
pub mod goals;
pub mod home;
pub mod how;
pub mod inbox;
mod kept;
pub use kept::read_ahead;
pub mod launchpad;
pub mod limit_settings;
mod live_tasks;
mod lone_delegates;
pub mod milestone;
pub mod milestones;
pub mod models;
pub mod needs;
pub mod only_you;
pub mod parts;
pub mod project_ways;
pub mod rail;
pub mod report;
mod signing;
pub mod status_agent;
pub mod switcher;
pub mod task;
pub mod task_detail;
pub mod task_output;
pub mod tasks;
pub mod team;
pub mod tell;
pub mod terminal;
pub mod waits;
pub mod welcome;
pub mod work;

fn project_name_bytes() -> u32 {
    u32::try_from(jig_domain_contract::ops::party::NAME_BYTES).expect("jig's project name bound fits u32")
}

/// A page's cold-open ceiling (temper/docs/design/client/pages/work.md, 1, Its budget).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    pub waves: u32,
    pub requests: u32,
}
// The rail waits for me to offer Ask temper.
#[derive(Clone, Copy, Debug)]
enum RailHandles {
    None,
    Pending,
}
#[derive(Debug)]
#[expect(clippy::struct_excessive_bools, reason = "independent session and page-open flags")]
#[expect(clippy::partial_pub_fields, reason = "Home is public page state; navigation bookkeeping stays private")]
pub struct Pages {
    look: terminal::Look,
    listing: Option<terminal::OpenList>,
    notes: List<terminal::Note>,
    needs: needs::Session,
    limit_settings: Box<limit_settings::State>,
    hand_area: Option<team::hand::Open>,
    decided: decided::Store,
    overturns: decided::Overturns,
    dial_writes: how::DialWrites,
    status_agent_writes: status_agent::Writes,
    reaches_focus_count: u64,
    reaches_focus_for: Option<u32>,
    address: Address,
    landing: Option<Landing>,
    project: Option<u32>,
    watching: bool,
    accounts_watching: bool,
    live_me_digest: Option<[u8; 32]>,
    hidden: bool,
    shown: u64,
    pub inbox: Option<inbox::Inbox>,
    pub home: Option<home::Home>,
    chat_sheet: Option<u32>,
    quiet_looks: skein_lib::Set<jig_client::Key>,
    all_home: Option<all_home::AllHome>,
    launchpad: bool,
    chat_thinking: bool,
    kept_launchpad: Option<Box<launchpad::Kept>>,
    kept_chats: kept::Store,
    projects: launchpad::Projects,
    row_close: Option<launchpad::RowClose>,
    needs_decided: Option<all_home::AllHome>,
    ask_line: Box<[u8]>,
    chat_prefill: Option<ChatPrefill>,
    changes: Option<changes::Changes>,
    waits: Option<waits::Waits>,
    tasks: Option<tasks::Tasks>,
    task_detail: Option<Box<task_detail::TaskDetail>>,
    project_ways: Option<project_ways::ProjectWays>,
    how: Option<how::Open>,
    chats: Option<chats::Chats>,
    lone_delegates: Option<lone_delegates::LoneDelegates>,
    rail_handles: RailHandles,
    goals: Option<goals::Goals>,
    milestones: Option<milestones::Milestones>,
    has_goals: goals::HasGoals,
    work_roots: Option<work::roots::Roots>,
    work_rows: skein_lib::Map<u64, work::DirectTasks>,
    chat: Option<chat::Chat>,
    chat_name: Option<Box<chat_name::ChatName>>,
    task: Option<task::Task>,
    piece: Option<Box<work::piece::Piece>>,
    accounts: accounts::Accounts,
    builders: builders::Builders,
    members: Option<members::Members>,
    remembered: Option<remembered::Remembered>,
    told: told::Told,
    told_open: bool,
    pub push: Option<[u8; 65]>,
    roles: roles::Roles,
    team: team::Team,
    tell: tell::Store,
    was_on: Option<tell::Context>,
    tell_words: Box<[u8]>,
    tell_said: u64,
    models: models::Models,
    switcher: switcher::Switcher,
    pub connect_model: Option<Box<connect_model::ConnectModel>>,
    pub playground_provider: Option<u32>,
    pub playground_model: bool,
    pub choice: choice::Draft,
    forges_opened: Option<u16>,
    accounts_open: bool,
    builders_open: bool,
    roles_open: bool,
    team_open: bool,
    welcome: Option<welcome::Welcome>,
    default_project: welcome::DefaultProject,
    adopting: Option<welcome::Adopting>,
    pub welcome_first: Option<welcome::First>,
    pub welcome_copies: Option<crate::forge::making::Copies>,
    pub welcome_ready: bool,
    party: Option<u64>,
    next: u64,
    pub serial: u64,
    seen: u64,
    seeing: Option<(u64, jig_client::Key)>,
    pub(crate) confirm: Option<crate::acts::Confirm>,
    pub(crate) deleting: Option<delete_project::Open>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    AskLine {
        words: Box<[u8]>,
    },
    AskWith {
        words: Box<[u8]>,
    },
    ChatWith {
        project: u32,
        words: Box<[u8]>,
    },
    Terminal(terminal::Act),
    /// Ready's Create, or its name field's Enter.
    MakeDefault,
    /// Home adopts the first repository again.
    AdoptFirst,
    /// Ask a failed copy again into its kept project.
    CopyAgain {
        org: Box<[u8]>,
        name: Box<[u8]>,
    },
    /// Ask the welcome intent’s copies left unasked after a restart.
    CopyOffered,
    AddOpen {
        start: crate::forge::forges::Start,
    },
    AddChoose {
        start: crate::forge::forges::Start,
    },
    AddWrite {
        field: home::AddField,
        words: Box<[u8]>,
    },
    AddClose,
    AddSubmit,
    Home(home::Act),
    /// Enter Home on Dashboard without marking the brief read.
    OpenDashboard {
        project: u32,
    },
    /// Skip this project's To begin (client/pages/README.md).
    SkipToBegin,
    OpenNewChatSheet {
        project: u32,
    },
    CloseNewChatSheet,
    /// Ready's name field.
    DefaultName {
        words: Box<[u8]>,
    },
    OpenProject {
        project: u32,
    },
    Project {
        project: u32,
    },
    Choice(choice::Act),
    Needs(needs::Act),
    TellWords {
        words: Box<[u8]>,
    },
    Tell {
        project: u32,
        words: Box<[u8]>,
        about: Option<tell::About>,
    },
    LimitSettings(limit_settings::Act),
    HandArea(team::hand::Act),
    Decided(decided::Act),
    SetDial {
        project: u32,
        position: how::ReachDial,
    },
    SetStatusAgent {
        project: u32,
        on: bool,
    },
    Models(models::Act),
    Builders(builders::Act),
    Remembered(remembered::Act),
    Told(told::Act),
    Switcher(switcher::Act),
    ChatName(chat_name::Act),
    SignOut,
    Playground,
    RetryPlayground,
    Accounts(accounts::Act),
    ConnectModel(connect_model::Act),
    ChatWords {
        words: Box<[u8]>,
    },
    StartChat,
    StartCopyChat,
    AcceptOffer {
        offer: u32,
    },
    Attend {
        chat: u64,
        leave: bool,
    },
    /// Start Ask temper with a suggested question, leaving the composer alone.
    AskQuestion(chats::Question),
    WaysEdit {
        project: u32,
        act: project_ways::Act,
    },
    Suggest {
        cue: u8,
    },
    ChangeProposal {
        proposal: jig_client::contract::ProposalKey,
    },
    Attach,
    Detach {
        name: Box<[u8]>,
    },
    Download {
        number: u64,
    },
    MessageWords {
        words: Box<[u8]>,
    },
    Mode {
        mode: chat::document::Mode,
    },
    ShowSection {
        line: u32,
    },
    AddDraft,
    Send,
    /// Upload the attachments without submitting the words the person is editing.
    UploadFiles,
    /// Open the task page's amendment editor (client/pages/task.md, 4).
    Amend,
    /// Edit the amendment's specification (client/pages/task.md, 4).
    AmendWords {
        words: Box<[u8]>,
    },
    /// Toggle the goal's tracking (client/pages/task.md, 4).
    AmendTracked,
    /// Edit the goal's priority (client/pages/task.md, 4).
    AmendPriority {
        priority: u32,
    },
    /// Drop the open amendment (client/pages/task.md, 4).
    DiscardAmendment,
    /// Send the drafted amendment (client/pages/task.md, 4).
    SendAmendment,
    /// Reread the task after a moved refusal (client/pages/task.md, 4).
    AmendAgain,
    /// Leave the reader's open standing-role talk at once (client/pages/task.md, 4).
    LeaveTalk,
    Pause,
    Resume,
    Stop,
    /// Close the page's task: a chat's close, or a task page's cancel (client/pages/task.md, 4).
    Close,
    CloseRow {
        project: u32,
        task: u64,
    },
    /// Close this Ask temper chat and return to a fresh Ask temper page (client/pages/README.md).
    StartOver,
    DelegateFate {
        task: u64,
        fate: jig_client::shapes::Fate,
    },
    Older,
    Newer,
    Latest,
    /// Choose a job's process (temper/docs/design/client/pages/task-output.md, 3).
    ShowProcess {
        attempt: u64,
        process: u32,
    },
    ClosedChats,
    MoreGoals,
    /// Reveal the next window of the open piece's public timeline.
    ShowEarlierWork {
        task: u64,
    },
    MoreEndedWork {
        project: u32,
    },
    MoreWaits,
    RefreshWaits,
    TasksEarlier,
    TasksRaw,
    GoalsFilter {
        filter: crate::GoalsFilter,
    },
    ChatFilter {
        filter: ChatsFilter,
    },
    Filter {
        filter: crate::address::Filter,
    },
    OpenResult {
        task: u64,
        through: u64,
    },
    Decide {
        object: jig_client::contract::ObjectKey,
        revision: Option<jig_client::contract::Revision>,
        act: jig_client::contract::ActKind,
    },
    CardWords {
        object: jig_client::contract::ObjectKey,
        words: Box<[u8]>,
    },
    Again {
        again: bool,
    },
    DeleteProject {
        project: u32,
    },
    Confirm,
    Cancel,
    ToggleWorkRow {
        project: u32,
        task: u64,
    },
    StepNeed {
        key: crate::address::NeedKey,
    },
    Go {
        address: Address,
    },
}
#[derive(Debug)]
enum Landing {
    Home,
    Named { name: Box<[u8]>, page: ProjectPage, returning: bool },
}

#[derive(Debug)]
pub enum Event {
    Push(told::Report),
    Files { files: List<Given>, more: u32 },
    Saved { task: u64, number: u64, saved: Saved },
    Started,
    Root,
    Named { name: Box<[u8]>, page: ProjectPage, returning: bool },
    Left,
    AccountKey { value: skein_lib::Secret },
    SignInAddress { value: skein_lib::Secret },
    SignInKept { source: u32, address: Box<[u8]>, refused: bool },
    Went { address: Address },
    Returned { address: Address },
    Act { act: Act },
    Told { told: Told },
    Link { link: Link },
}
#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    Push(told::Duty),
    Pick { files: u32, bytes: u32 },
    Save { task: u64, number: u64, name: Box<[u8]>, bytes: Box<[u8]> },
    Screen { on: bool },
    KeepLook { look: terminal::Look },
    OpenTab { provider: u32 },
    Client(jig_client::Event),
    Show { address: Address },
    Replace { address: Address },
}
impl Default for Pages {
    fn default() -> Self {
        Self::new()
    }
}
impl Pages {
    /// Select display summaries for future chat and talk reads.
    pub fn enable_chat_thinking(&mut self) {
        self.chat_thinking = true;
    }

    pub fn enable_launchpad(&mut self, out: &mut Queue<Request>) {
        self.launchpad = true;
        if let Some(reads) = &mut self.all_home {
            reads.stop_follows(out);
        }
    }
    /// Whether this root is hosted by the native launchpad.
    #[must_use]
    pub const fn launchpad_enabled(&self) -> bool {
        self.launchpad
    }

    pub(super) fn on_launchpad(&self) -> bool {
        match &self.home {
            Some(home) => home.launchpad,
            None => false,
        }
    }
    /// The Status tab's reads, once opened on the foreground launchpad.
    #[must_use]
    pub fn launchpad_status_tab(&self) -> Option<&launchpad::StatusTab> {
        self.home.as_ref()?.status_tab.as_ref()
    }
    /// Take the dial's toast so the terminal can give it as a notice once.
    #[must_use]
    pub fn take_dial_toast(&mut self) -> Option<needs::Toasted> {
        self.needs.take_dial_toast()
    }
    /// Take the Config switch's answer for the terminal's notice.
    #[must_use]
    pub fn take_status_agent_answer(&mut self) -> Option<status_agent::Answer> {
        self.status_agent_writes.answers.pop()
    }
    /// The look a person chose (client/pages/README.md, A chat's terminal).
    #[must_use]
    pub const fn look(&self) -> terminal::Look {
        self.look
    }
    #[must_use]
    pub fn new() -> Self {
        Self {
            look: terminal::Look::default(),
            listing: None,
            notes: List::with_capacity(8),
            needs: needs::Session::default(),
            limit_settings: Box::new(limit_settings::State::new()),
            hand_area: None,
            overturns: decided::Overturns::new(),
            dial_writes: how::DialWrites::new(),
            status_agent_writes: status_agent::Writes::new(),
            reaches_focus_count: 0,
            reaches_focus_for: None,
            address: Address::Inbox { filter: crate::address::Filter::ALL },
            landing: None,
            project: None,
            watching: false,
            accounts_watching: false,
            live_me_digest: None,
            hidden: false,
            shown: 0,
            inbox: None,
            home: None,
            chat_sheet: None,
            quiet_looks: skein_lib::Set::with_capacity(u32::MAX),
            decided: decided::Store::new(),
            all_home: None,
            launchpad: false,
            chat_thinking: false,
            kept_launchpad: None,
            kept_chats: kept::Store::new(),
            projects: launchpad::Projects::new(),
            row_close: None,
            needs_decided: None,
            ask_line: Box::default(),
            chat_prefill: None,
            changes: None,
            waits: None,
            tasks: None,
            task_detail: None,
            project_ways: None,
            how: None,
            chats: None,
            lone_delegates: None,
            rail_handles: RailHandles::None,
            goals: None,
            milestones: None,
            has_goals: goals::HasGoals::new(),
            work_roots: None,
            work_rows: skein_lib::Map::uncapped(),
            chat: None,
            chat_name: None,
            task: None,
            piece: None,
            accounts: accounts::Accounts::default(),
            builders: builders::Builders::default(),
            members: None,
            remembered: None,
            told: told::Told::new(),
            told_open: false,
            push: None,
            roles: roles::Roles::default(),
            team: team::Team::default(),
            tell: tell::Store::new(),
            was_on: None,
            tell_words: Box::default(),
            tell_said: 0,
            models: models::Models::new(),
            switcher: switcher::Switcher::default(),
            connect_model: None,
            playground_provider: None,
            playground_model: false,
            choice: choice::Draft::default(),
            forges_opened: None,
            accounts_open: false,
            builders_open: false,
            roles_open: false,
            team_open: false,
            welcome: None,
            default_project: welcome::DefaultProject::new(),
            adopting: None,
            welcome_first: None,
            welcome_copies: None,
            welcome_ready: false,
            party: None,
            next: 1,
            serial: 0,
            seen: 0,
            seeing: None,
            confirm: None,
            deleting: None,
        }
    }
    #[must_use]
    pub const fn switcher(&self) -> &switcher::Switcher {
        &self.switcher
    }
    #[must_use]
    pub fn choice(&self) -> &choice::Draft {
        &self.choice
    }
    #[must_use]
    pub const fn was_on(&self) -> Option<&tell::About> {
        match &self.was_on {
            Some(context) => Some(context.about()),
            None => None,
        }
    }
    #[must_use]
    pub fn tell_context(&self, project: u32) -> Option<&tell::Context> {
        self.was_on.as_ref()?.for_project(project)
    }
    #[must_use]
    pub fn tell_about(&self, project: u32) -> Option<&tell::About> {
        Some(self.tell_context(project)?.about())
    }
    #[must_use]
    pub fn tell_words(&self) -> &[u8] {
        &self.tell_words
    }
    #[must_use]
    pub fn tell(&self) -> Option<&tell::Tell> {
        self.tell.last()
    }

    #[must_use]
    pub fn told(&self) -> Option<&told::Told> {
        if self.told_open { Some(&self.told) } else { None }
    }
    #[must_use]
    pub fn remembered(&self) -> Option<&remembered::Remembered> {
        self.remembered.as_ref()
    }
    #[must_use]
    pub fn members(&self) -> Option<&members::Members> {
        self.members.as_ref()
    }

    #[must_use]
    pub fn roles(&self) -> Option<&roles::Roles> {
        if self.roles_open { Some(&self.roles) } else { None }
    }

    #[must_use]
    pub fn builders(&self) -> Option<&builders::Builders> {
        if self.builders_open { Some(&self.builders) } else { None }
    }
    #[must_use]
    pub fn accounts(&self) -> Option<&accounts::Accounts> {
        if self.accounts_open && self.party.is_some() { Some(&self.accounts) } else { None }
    }
    #[must_use]
    pub const fn forges_opened(&self) -> Option<u16> {
        self.forges_opened
    }
    #[must_use]
    pub fn connect_model(&self) -> Option<&connect_model::ConnectModel> {
        if self.party.is_some() { self.connect_model.as_deref() } else { None }
    }
    #[must_use]
    pub fn sign_in_key(&self) -> Option<jig_client::Key> {
        let request = if let Some(page) = self.connect_model() { &page.request } else { &self.accounts()?.request };
        Some(request.pending.as_ref()?.key)
    }
    #[must_use]
    pub const fn welcome(&self) -> Option<&welcome::Welcome> {
        self.welcome.as_ref()
    }
    #[must_use]
    pub const fn default_project(&self) -> &welcome::DefaultProject {
        &self.default_project
    }
    #[must_use]
    pub const fn welcome_first(&self) -> Option<&welcome::First> {
        self.welcome_first.as_ref()
    }
    #[must_use]
    pub const fn welcome_copies(&self) -> Option<&crate::forge::making::Copies> {
        self.welcome_copies.as_ref()
    }
    #[must_use]
    pub const fn adopting(&self) -> Option<&welcome::Adopting> {
        self.adopting.as_ref()
    }
    pub fn decide_welcome(&mut self) {
        if let Some(welcome) = &mut self.welcome {
            welcome.decided = true;
            self.shown = self.shown.checked_add(1).expect("pages shown fits");
        }
    }
    #[must_use]
    pub fn account_name(&self) -> skein_lib::RequestKey {
        let request = match &self.connect_model {
            Some(page) => &page.request,
            None => &self.accounts.request,
        };
        if let Some(pending) = &request.pending
            && let None
            | Some(jig_client::Outcome::Unsent | jig_client::Outcome::Lost | jig_client::Outcome::Full { .. }) =
                &pending.outcome
            && let Some(name) = pending.name
        {
            return name;
        }
        account_request_name(self.serial)
    }

    #[must_use]
    pub fn accounts_document<'a>(&self, client: &'a Client) -> Option<&'a jig_client::contract::Accounts> {
        if !self.watching || self.party != Some(accounts::current_me(client)?.party.number) {
            return None;
        }
        accounts::document(client)
    }
    #[must_use]
    pub fn availability(&self, client: &Client) -> Option<bool> {
        Some(self.accounts_document(client)?.usable)
    }
    #[must_use]
    pub const fn deleting_project(&self) -> Option<&delete_project::Open> {
        self.deleting.as_ref()
    }
    #[must_use]
    pub const fn confirmation(&self) -> Option<&crate::acts::Confirm> {
        self.confirm.as_ref()
    }
    #[must_use]
    pub const fn needs(&self) -> &needs::Session {
        &self.needs
    }
    #[must_use]
    pub const fn inbox(&self) -> Option<&inbox::Inbox> {
        self.inbox.as_ref()
    }
    #[must_use]
    pub const fn home(&self) -> Option<&home::Home> {
        self.home.as_ref()
    }
    #[must_use]
    pub const fn new_chat_sheet(&self) -> Option<u32> {
        self.chat_sheet
    }
    #[must_use]
    pub const fn project_ways(&self) -> Option<&project_ways::ProjectWays> {
        self.project_ways.as_ref()
    }
    #[must_use]
    pub const fn changes(&self) -> Option<&changes::Changes> {
        self.changes.as_ref()
    }
    #[must_use]
    pub const fn waits(&self) -> Option<&waits::Waits> {
        self.waits.as_ref()
    }
    /// The authorized reader for `/projects/P/tasks/N`, separate from `task()` at `/tasks/N`.
    #[must_use]
    pub fn task_detail(&self) -> Option<&task_detail::TaskDetail> {
        self.task_detail.as_deref()
    }

    #[must_use]
    pub const fn tasks(&self) -> Option<&tasks::Tasks> {
        self.tasks.as_ref()
    }

    #[must_use]
    pub fn wait_members(&self, project: u32) -> &[jig_client::contract::ProjectMember] {
        match self.team.document(project) {
            Some(document) => document.members.as_slice(),
            None => &[],
        }
    }
    #[must_use]
    pub const fn chats(&self) -> Option<&chats::Chats> {
        self.chats.as_ref()
    }
    #[must_use]
    pub const fn goals(&self) -> Option<&goals::Goals> {
        self.goals.as_ref()
    }
    #[must_use]
    pub const fn milestones(&self) -> Option<&milestones::Milestones> {
        self.milestones.as_ref()
    }
    #[must_use]
    pub fn has_goals(&self, client: &Client, project: u32) -> bool {
        self.project == Some(project) && self.has_goals.has(client, project)
    }
    #[must_use]
    pub fn chat_name(&self) -> Option<&chat_name::ChatName> {
        self.chat_name.as_deref()
    }
    #[must_use]
    pub const fn chat(&self) -> Option<&chat::Chat> {
        self.chat.as_ref()
    }
    #[must_use]
    pub const fn task(&self) -> Option<&task::Task> {
        self.task.as_ref()
    }
    pub fn task_mut(&mut self) -> Option<&mut task::Task> {
        self.task.as_mut()
    }
    #[must_use]
    pub fn piece(&self) -> Option<&work::piece::Piece> {
        self.piece.as_deref()
    }
    #[must_use]
    pub fn cards(&self) -> Option<&List<inbox::Card>> {
        if let Some(task) = &self.task {
            if task.shape == task::Shape::Tracked || task.shape == task::Shape::Milestone {
                return Some(&self.inbox.as_ref()?.cards);
            }
            return Some(&task.cards);
        }
        if let Some(chat) = &self.chat { Some(&chat.cards) } else { Some(&self.inbox.as_ref()?.cards) }
    }
    pub fn cards_mut(&mut self) -> Option<&mut List<inbox::Card>> {
        if let Some(task) = &mut self.task {
            if task.shape == task::Shape::Tracked || task.shape == task::Shape::Milestone {
                return Some(&mut self.inbox.as_mut()?.cards);
            }
            return Some(&mut task.cards);
        }
        if let Some(chat) = &mut self.chat { Some(&mut chat.cards) } else { Some(&mut self.inbox.as_mut()?.cards) }
    }
    pub fn suggest(&mut self, env: &Env<Limits>, client: &Client, words: &[u8], out: &mut Queue<Request>) {
        if self.address != Address::NewChat {
            return;
        }
        let (Some(me), Some(project)) = (self.me(client), self.project) else { return };
        if let Some(chats) = &mut self.chats {
            chats.suggest(
                &env.limits,
                me,
                project,
                words,
                &self.choice,
                accounts::document(client),
                &mut self.serial,
                out,
            );
            self.shown = self.shown.checked_add(1).expect("pages shown fits");
        }
    }
    /// The terminal answers a `NewChat` show with its launchpad, which owns its new-chat box.
    #[must_use]
    pub fn launchpad_chat_prefill(&mut self) -> Option<Address> {
        let held = self.chat_prefill.as_mut()?;
        if !self.launchpad || held.address != Address::NewChat {
            return None;
        }
        let address = Address::Home { project: held.project };
        held.address = address.clone();
        Some(address)
    }

    /// Start a copy with the tour's words and the project's default chat model, not the page's draft.
    #[must_use]
    pub fn start_tour_chat(
        &mut self,
        env: &Env<Limits>,
        client: &Client,
        words: &[u8],
        out: &mut Queue<Request>,
    ) -> Option<jig_client::Key> {
        let me = self.me(client)?;
        let project = self.project?;
        if let Some(chats) = &self.chats
            && (chats.start.is_some() || chats.opening.is_some())
        {
            return None;
        }
        chats::copy_start::send(
            &env.limits,
            me,
            project,
            words,
            &choice::Draft::default(),
            accounts::document(client),
            &mut self.serial,
            out,
        )
    }

    /// Check only the named copy and offer, using the ordinary chat watches once they are live.
    #[must_use]
    pub fn accept_tour_offer(
        &mut self,
        env: &Env<Limits>,
        client: &Client,
        project: u32,
        task: u64,
        offer: u32,
        out: &mut Queue<Request>,
    ) -> TourOffer {
        if self.address != (Address::Chat { task }) || self.project != Some(project) {
            return TourOffer::Stale;
        }
        let Some(chat) = &mut self.chat else { return TourOffer::Stale };
        if chat.task != task {
            return TourOffer::Stale;
        }
        match chat.tour_offer_ready(client, project, offer) {
            None => TourOffer::Reading,
            Some(false) => TourOffer::Stale,
            Some(true) => match chat.accept_offer(offer, client, env.limits.forge, &mut self.serial, out) {
                Some(key) => TourOffer::Sent(key),
                None => TourOffer::Stale,
            },
        }
    }

    /// Keep a person's unsent `NewChat` words across a tour's own navigation.
    #[must_use]
    #[expect(clippy::mem_replace_with_default, reason = "the step subset moves bytes with mem::replace")]
    pub fn take_new_chat_words(&mut self) -> Option<(Box<[u8]>, u64)> {
        if self.address != Address::NewChat {
            return None;
        }
        let chats = self.chats.as_mut()?;
        if chats.start.is_some() || chats.opening.is_some() || (chats.words.is_empty() && chats.beyond == 0) {
            return None;
        }
        let words = core::mem::replace(&mut chats.words, Box::default());
        let beyond = core::mem::replace(&mut chats.beyond, 0);
        Some((words, beyond))
    }

    pub fn restore_new_chat_words(&mut self, words: Box<[u8]>, beyond: u64) {
        if self.address == Address::NewChat
            && let Some(chats) = &mut self.chats
            && chats.words.is_empty()
            && chats.beyond == 0
        {
            chats.words = words;
            chats.beyond = beyond;
            self.shown = self.shown.checked_add(1).expect("pages shown fits");
        }
    }

    #[must_use]
    pub fn seeded(seed: u64) -> Self {
        Self { serial: skein_lib::Rng::new(seed).next_u64(), ..Self::new() }
    }
    #[must_use]
    pub fn ask_line(&self) -> &[u8] {
        &self.ask_line
    }
    #[must_use]
    pub fn work_row_open(&self, task: u64) -> bool {
        self.work_rows.contains_key(&task)
    }
    #[must_use]
    pub fn work_direct_tasks(&self, task: u64) -> Option<&work::DirectTasks> {
        self.work_rows.get(&task)
    }
    #[must_use]
    pub const fn project(&self) -> Option<u32> {
        self.project
    }
    #[must_use]
    pub const fn root_pending(&self) -> bool {
        self.landing.is_some()
    }
    #[must_use]
    pub fn pending_inbox_path(&self) -> Option<Box<[u8]>> {
        let Some(Landing::Named { name, page, .. }) = &self.landing else { return None };
        page.pending_inbox_path(name)
    }
    #[must_use]
    pub const fn address(&self) -> &Address {
        &self.address
    }
    #[must_use]
    pub fn me<'a>(&self, client: &'a Client) -> Option<&'a Me> {
        match client.document(me_handle())?.latest? {
            Latest::Jig(Delivery::Me(me)) => Some(me),
            Latest::Jig(_) | Latest::Family(_) => None,
        }
    }
}
#[derive(Debug)]
pub enum TourOffer {
    Reading,
    Stale,
    Sent(jig_client::Key),
}

#[must_use]
pub fn me_handle() -> Handle {
    Handle { asker: Owner::Pages.asker(), number: 0 }
}
/// Any act on the accounts page dismisses its transient confirmation (client/pages/README.md).
pub fn acted(pages: &mut Pages) {
    if pages.accounts.added.take().is_some() {
        pages.accounts.added_from_connect = false;
        pages.shown = pages.shown.checked_add(1).expect("pages shown fits");
    }
}
pub fn step(pages: &mut Pages, env: &Env<Limits>, client: &Client, event: Event, out: &mut Queue<Request>) {
    step_inner(pages, env, client, &crate::forge::approvals::Approvals::default(), false, event, out);
}
/// Route page acts with the project facts they need.
pub fn routed_step(root: &mut dyn Routing, env: &Env<Limits>, event: Event, out: &mut Queue<Request>) {
    if let Event::Act { act: Act::Needs(act) } = event {
        let parts = root.parts();
        needs::act(parts.pages, env, parts.client, parts.forge.approvals(), act, out);
        root.pages_mut().shown = root.pages().shown.checked_add(1).expect("pages shown count fits");
        return;
    }
    if let Event::Act { act: Act::SetStatusAgent { project, on } } = event {
        let parts = root.parts();
        let against = parts.forge.settings_newest().unwrap_or(0);
        status_agent::set(parts.pages, parts.client, &env.limits, project, on, against, out);
        parts.pages.shown = parts.pages.shown.checked_add(1).expect("pages shown count fits");
        return;
    }
    if let Event::Act { act: Act::OpenNewChatSheet { project } } = &event
        && !home::beginning(root, *project, env.wall)
    {
        return;
    }
    if let Event::Act { act: Act::ToggleWorkRow { project, .. } } = &event
        && root.pages().address() == &(Address::Home { project: *project })
        && home::beginning(root, *project, env.wall)
    {
        return;
    }
    let mut chat_repository = false;
    if let Event::Act { act: Act::ChatWith { project, .. } } = &event {
        chat_repository = home::chat_repository(root, *project).is_some();
        if !chat_repository {
            return;
        }
    }
    if let Event::Act { act: Act::WaysEdit { project, act } } = &event {
        use project_ways::Act as WaysAct;
        match act {
            WaysAct::Keep | WaysAct::Later => {
                if root.pages().address() != &(Address::Settings { project: *project })
                    || home::project_ways_step(root, *project) != Some(false)
                {
                    return;
                }
                let parts = root.parts();
                if *act == WaysAct::Later {
                    if let Some(ways) = &mut parts.pages.project_ways {
                        ways.leave_settings(out);
                    }
                    out.push(Request::Show { address: Address::Home { project: *project } });
                    return;
                }
                if let Some(ways) = &mut parts.pages.project_ways {
                    ways.keep(parts.client, &mut parts.pages.serial, env.limits.forge, out);
                }
                parts.pages.shown = parts.pages.shown.checked_add(1).expect("pages shown count fits");
                return;
            }
            WaysAct::Describe { .. } | WaysAct::Change { .. } => {
                chat_repository = home::chat_repository(root, *project).is_some();
            }
            WaysAct::Select { .. }
            | WaysAct::Examples { .. }
            | WaysAct::Add { .. }
            | WaysAct::Remove { .. }
            | WaysAct::Restore { .. }
            | WaysAct::MoveEarlier { .. }
            | WaysAct::Save { .. } => {}
        }
    }
    let parts = root.parts();
    step_inner(parts.pages, env, parts.client, parts.forge.approvals(), chat_repository, event, out);
    chats::refresh(root, out);
    let parts = root.parts();
    if let Some(chat) = &mut parts.pages.chat {
        chat.goal_watch(parts.client, parts.forge, out);
    }
}

fn foreground_chat(pages: &mut Pages) -> Option<&mut chat::Chat> {
    let Address::Chat { task } = pages.address else { return None };
    let chat = pages.chat.as_mut()?;
    if chat.task == task { Some(chat) } else { None }
}

#[expect(clippy::too_many_lines, reason = "one ordered dispatch routes page events and refreshes shared facts")]
fn step_inner(
    pages: &mut Pages,
    env: &Env<Limits>,
    client: &Client,
    approvals: &crate::forge::approvals::Approvals,
    chat_repository: bool,
    event: Event,
    out: &mut Queue<Request>,
) {
    if let Event::Told { told } = &event
        && home::quiet_look_told(pages, told)
    {
        return;
    }
    let event = terminal::prepare(pages, env, client, event, out);
    chat_inbox(pages, env, client, out);
    let Some(event) = event else { return };
    if let Event::AccountKey { .. } | Event::SignInAddress { .. } = &event {
        pages.accounts.added = None;
        pages.accounts.added_from_connect = false;
    }
    let mut link = client.link().state;
    let mut redraw = true;
    let returning = match &event {
        Event::Returned { .. } => true,
        Event::Push(_)
        | Event::Started
        | Event::Files { .. }
        | Event::Saved { .. }
        | Event::Root
        | Event::Named { .. }
        | Event::Left
        | Event::AccountKey { .. }
        | Event::SignInAddress { .. }
        | Event::SignInKept { .. }
        | Event::Went { .. }
        | Event::Act { .. }
        | Event::Told { .. }
        | Event::Link { .. } => false,
    };
    let resolve_need = resolves_need(&event);
    match event {
        Event::Files { files, more } => {
            if let Some(chat) = foreground_chat(pages) {
                if !chat.given_files(client, files, more) {
                    return;
                }
            } else {
                return;
            }
        }
        Event::Saved { task, number, saved } => {
            let Some(chat) = foreground_chat(pages) else { return };
            if chat.task != task || !chat.file_saved(number, saved) {
                return;
            }
        }
        Event::Act { act: Act::StepNeed { key } } => needs::step_need(pages, approvals, key, out),
        Event::Act { act: Act::Decided(_) | Act::SetStatusAgent { .. } } => {}
        Event::Act { act: Act::SetDial { project, position } } => how::set_dial(pages, client, project, position, out),
        Event::Push(report) => pages.told.report(report, &mut pages.serial, env.limits.forge, out),
        Event::Started => started(pages, out),
        Event::Root => wait_to_land(pages, env, client, Landing::Home, out),
        Event::Named { name, page, returning } => {
            let landing = Landing::Named { name, page, returning };
            if accounts::current_me(client).is_some() {
                pages.landing = Some(landing);
            } else {
                wait_to_land(pages, env, client, landing, out);
            }
        }
        Event::Went { address } | Event::Returned { address } => {
            if let Some(home) = unlisted_home(client, &address) {
                open(pages, env, client, home.clone(), returning, out);
                out.push(Request::Replace { address: home });
            } else {
                open(pages, env, client, address, returning, out);
            }
        }
        Event::SignInKept { source, address, refused } => {
            if let Some(page) = &mut pages.connect_model {
                page.request.keep_sign_in(source, address, refused);
            }
        }
        Event::SignInAddress { value } => {
            if let Some(me) = accounts::current_me(client) {
                if let Some(page) = &mut pages.connect_model {
                    page.request.paste_value(value, me.redirect_bytes);
                } else if pages.accounts_open {
                    pages.accounts.request.paste_value(value, me.redirect_bytes);
                }
            }
        }
        Event::AccountKey { value } => {
            if let Some(page) = &mut pages.connect_model {
                page.request.key(value);
            } else if pages.accounts_open
                && accounts::current_me(client).is_some()
                && pages.accounts.key_for.is_some()
                && !pages.accounts.request.busy(client)
            {
                pages.accounts.request.key(value);
            }
        }
        Event::Act { act: Act::ConnectModel(act) } => {
            let chosen = connect_model::way(pages, client);
            if pages.address == (Address::Welcome { step: crate::Step::Ready })
                && let connect_model::Act::SignIn { .. } = &act
            {
                if let Some(mut page) = pages.connect_model.take() {
                    page.leave();
                }
                pages.connect_model = Some(Box::new(connect_model::ConnectModel::default()));
            }
            if let Some(page) = &mut pages.connect_model {
                page.playground |= pages.playground_model;
                page.act(client, &pages.address, chosen, pages.playground_provider, act, &mut pages.serial, out);
            }
        }
        Event::Act { act: Act::HandArea(_) } => {
            unreachable!("these sheet acts resolve at the root")
        }
        Event::Act { act: Act::Terminal(_) } => unreachable!("terminal acts resolved before page dispatch"),
        Event::Act { act: Act::Told(act) } => {
            if pages.told_open {
                pages.told.act(act, pages.push, &mut pages.serial, env.limits.forge, out);
            }
        }
        Event::Act { act: Act::Remembered(act) } => {
            if let Some(page) = &mut pages.remembered {
                page.act(act, &mut pages.serial, out);
            }
        }
        Event::Act { act: Act::Builders(act) } => {
            if let Address::Builders { .. } = pages.address
                && pages.builders.act(client, act, &mut pages.next, out)
            {
                pages.shown = pages.shown.checked_add(1).expect("pages shown fits");
            }
        }
        Event::Act { act: Act::Models(act) } => {
            if pages.models.act(client, &pages.address, act, pages.playground_provider, &mut pages.serial, out) {
                pages.shown = pages.shown.checked_add(1).expect("pages shown fits");
            }
        }
        Event::Act {
            act: Act::Accounts(act @ accounts::Act::Submit { operation: accounts::Operation::CheckProgram { .. }, .. }),
        } => pages.accounts.act(client, act, &mut pages.serial, out),
        Event::Act { act: Act::Accounts(act) } => {
            if pages.accounts_open {
                pages.accounts.act(client, act, &mut pages.serial, out);
            }
        }
        Event::Left => {
            leave(pages, client, false, env.limits.kept, out);
        }
        Event::Act { act: Act::Switcher(act) } => {
            let me = pages.me(client);
            pages.switcher.act(me, pages.project, act, &mut pages.serial, out);
        }
        Event::Act { act: Act::ChatName(act) } => chat_name::act(pages, act, out),
        Event::Act { act: Act::TellWords { words } } => pages.tell_words = words,
        Event::Act { act: Act::Tell { project, words, about } } => {
            tell::act(pages, env, client, project, &words, about, out);
        }
        Event::Act { act: Act::LimitSettings(act) } => limit_settings::act(pages, client, &env.limits, act, out),
        Event::Act { act: Act::Needs(act) } => needs::act(pages, env, client, approvals, act, out),
        Event::Act { act: Act::Choice(act) } => choice::act(pages, client, act, out),
        Event::Act { act: Act::AskLine { words } } => {
            pages.ask_line = composer::held(words, env.limits.client.domain.long_text).0;
        }
        Event::Act { act: Act::AskWith { words } } => {
            if !words.is_empty() {
                let project = match pages.address {
                    Address::Home { project } | Address::Team { project, .. } | Address::Tell { project } => {
                        Some(project)
                    }
                    Address::Inbox { filter } | Address::InboxDetail { filter, .. } => filter.project,
                    Address::AllHome => match pages.project {
                        Some(project) => Some(project),
                        None => match pages.me(client) {
                            Some(me) => match me.projects.get(0) {
                                Some(row) => Some(row.project),
                                None => None,
                            },
                            None => None,
                        },
                    },
                    Address::Ask { .. }
                    | Address::NewChat
                    | Address::Chats { .. }
                    | Address::Told
                    | Address::Remembered
                    | Address::Members
                    | Address::Limits
                    | Address::Accounts
                    | Address::Forges
                    | Address::ConnectForge { .. }
                    | Address::ConnectModel { .. }
                    | Address::Welcome { .. }
                    | Address::Chat { .. }
                    | Address::Talk { .. }
                    | Address::Task { .. }
                    | Address::Work { .. }
                    | Address::WorkOverview { .. }
                    | Address::Changes { .. }
                    | Address::Settings { .. }
                    | Address::Role { .. }
                    | Address::Rule { .. }
                    | Address::Repositories { .. }
                    | Address::Models { .. }
                    | Address::Builders { .. }
                    | Address::Goals { .. }
                    | Address::Waits { .. }
                    | Address::Tasks { .. }
                    | Address::Adopt { .. } => None,
                };
                if let Some(project) = project {
                    hold_chat_words(pages, &env.limits, Address::Ask { project }, project, words, out);
                }
            }
        }
        Event::Act { act: Act::ChatWith { project, words } } => {
            if chat_repository {
                hold_chat_words(pages, &env.limits, Address::NewChat, project, words, out);
            }
        }
        Event::Act { act: Act::ChatWords { words } } => {
            if let Some(chats) = &mut pages.chats {
                chats.write(words, &env.limits);
            }
        }
        Event::Act { act: Act::StartChat } => start_chat(pages, env, client, out),
        Event::Act { act: Act::StartCopyChat } => start_copy_chat(pages, env, client, out),
        Event::Act { act: Act::AcceptOffer { offer } } => {
            if let Address::Chat { task } = pages.address
                && let Some(chat) = &mut pages.chat
                && chat.task == task
            {
                let _sent = chat.accept_offer(offer, client, env.limits.forge, &mut pages.serial, out);
            }
        }
        Event::Act { act: act @ (Act::Attach | Act::Detach { .. } | Act::Download { .. }) } => {
            if let Address::Chat { task } = pages.address
                && let Some(chat) = &mut pages.chat
                && chat.task == task
            {
                chat.next = chat.next.max(pages.next);
                if let Some(inbox) = &pages.inbox {
                    chat.next = chat.next.max(inbox.next);
                }
                chat.act(env, client, act, &mut pages.serial, out);
            }
        }
        Event::Act { act: Act::Attend { chat, leave } } => {
            if pages.launchpad {
                chat::attend(chat, leave, env.limits.forge, &mut pages.serial, out);
            }
        }
        Event::Act { act: Act::AskQuestion(question) } => ask_question(pages, client, question, out),
        Event::Act { act: Act::WaysEdit { project, act } } => {
            if pages.address == (Address::Settings { project }) {
                use project_ways::Act as WaysAct;
                match act {
                    WaysAct::Describe { words } if chat_repository => {
                        hold_chat_words(pages, &env.limits, Address::NewChat, project, words, out);
                    }
                    WaysAct::Change { name, words } if chat_repository => {
                        if let Some(page) = &pages.project_ways
                            && page.change_allowed(client, &name)
                        {
                            hold_chat_words(pages, &env.limits, Address::NewChat, project, words, out);
                        }
                    }
                    WaysAct::Describe { .. } | WaysAct::Change { .. } => {}
                    act @ (WaysAct::Select { .. }
                    | WaysAct::Examples { .. }
                    | WaysAct::Add { .. }
                    | WaysAct::Remove { .. }
                    | WaysAct::Restore { .. }
                    | WaysAct::Keep
                    | WaysAct::Later
                    | WaysAct::MoveEarlier { .. }
                    | WaysAct::Save { .. }) => {
                        if let Some(page) = &mut pages.project_ways {
                            page.act(act, client, &mut pages.next, &mut pages.serial, env.limits.forge, out);
                        }
                    }
                }
            }
        }
        Event::Act { act: Act::Suggest { .. } | Act::Playground | Act::RetryPlayground } => {
            unreachable!("suggestions are resolved by the root")
        }
        Event::Act { act: Act::TasksRaw } => {
            if let Address::Tasks { project, task: Some(task), view, raw } = &pages.address {
                let address = Address::Tasks { project: *project, task: Some(*task), view: view.clone(), raw: !raw };
                out.push(Request::Replace { address });
            }
        }
        Event::Act { act: Act::TasksEarlier } => {
            if let Some(page) = &mut pages.task_detail {
                page.earlier(out);
            }
        }
        Event::Act { act: Act::RefreshWaits } => {
            if let Some(page) = &mut pages.waits {
                page.reset(out);
            }
        }
        Event::Act { act: Act::MoreWaits } => {
            if client.link().state == Link::Live
                && let Some(page) = &mut pages.waits
            {
                page.more(&mut pages.next, out);
            }
        }
        Event::Act { act: Act::ShowEarlierWork { task } } => {
            if let Some(piece) = &mut pages.piece
                && piece.number() == task
            {
                piece.show_earlier(&mut pages.next, out);
            }
        }
        Event::Act { act: Act::MoreGoals } => {
            if let Some(goals) = &mut pages.goals {
                goals.older(out);
            }
        }
        Event::Act { act: Act::MoreEndedWork { project } } => {
            if pages.project == Some(project) && client.link().state == Link::Live {
                if pages.address == (Address::WorkOverview { project })
                    && let Some(roots) = &mut pages.work_roots
                {
                    roots.more_ended(project, out);
                } else if pages.on_launchpad() && pages.address == (Address::Home { project }) {
                    launchpad::more_ended(pages, project, out);
                }
            }
        }
        Event::Act { act: Act::GoalsFilter { filter } } => {
            if let Address::Goals { project, .. } = pages.address {
                out.push(Request::Show { address: Address::Goals { project, filter } });
            }
        }
        Event::Act { act: Act::ClosedChats } => closed_chats(pages, out),
        Event::Act { act: Act::ChatFilter { filter } } => chat_filter(pages, filter, out),
        Event::Act { act: Act::Filter { filter } } => out.push(Request::Show { address: Address::Inbox { filter } }),
        Event::Act { act: Act::Mode { mode } } => {
            if let Some(chat) = &mut pages.chat {
                chat.act(env, client, Act::Mode { mode }, &mut pages.serial, out);
            }
        }
        Event::Act { act: act @ (Act::ShowSection { .. } | Act::AddDraft | Act::UploadFiles) } => {
            if let Some(chat) = &mut pages.chat {
                chat.act(env, client, act, &mut pages.serial, out);
            }
        }
        Event::Act { act: act @ (Act::Older | Act::Newer | Act::Latest | Act::ShowProcess { .. }) }
            if pages.task_detail.is_some() =>
        {
            if let Some(page) = &mut pages.task_detail {
                page.navigate(&act, out);
            }
        }
        Event::Act { act: act @ Act::ShowProcess { .. } } => {
            if let Some(task) = &mut pages.task {
                task.act(env, client, act, &mut pages.serial, out);
            }
        }
        Event::Act {
            act:
                act @ (Act::ChangeProposal { .. }
                | Act::MessageWords { .. }
                | Act::Send
                | Act::Older
                | Act::Newer
                | Act::Latest),
        } => {
            if let Some(chat) = &mut pages.chat {
                chat.act(env, client, act, &mut pages.serial, out);
            } else if let Some(task) = &mut pages.task {
                task.act(env, client, act, &mut pages.serial, out);
            } else if let Some(piece) = &mut pages.piece {
                if let Act::MessageWords { words } = act {
                    piece.write(words, &env.limits);
                } else if act == Act::Send {
                    piece.send(task::Sending::Message, client, &env.limits, &mut pages.serial, out);
                }
            }
        }
        Event::Act {
            act:
                act @ (Act::Amend
                | Act::AmendWords { .. }
                | Act::AmendTracked
                | Act::AmendPriority { .. }
                | Act::DiscardAmendment
                | Act::SendAmendment
                | Act::AmendAgain),
        } => {
            if pages.confirm.is_none()
                && let Some(task) = &mut pages.task
            {
                task.amend(env, client, act, &mut pages.serial, out);
            }
        }
        Event::Act { act: Act::LeaveTalk } => {
            if pages.confirm.is_none()
                && let Some(page) = &mut pages.task
            {
                page.send(env, client, task::Sending::Leave, &mut pages.serial, out);
            }
        }
        Event::Act { act: Act::Resume } if pages.chat.is_some() => {
            pages.chat.as_mut().expect("open chat").act(env, client, Act::Resume, &mut pages.serial, out);
        }
        Event::Act { act: act @ (Act::Pause | Act::Resume) } => {
            if let Address::Team { .. } = pages.address {
                pages.team.send(
                    client,
                    if act == Act::Pause { task::Sending::Stop } else { task::Sending::Resume },
                    &mut pages.serial,
                    out,
                );
                return;
            }
            if act == Act::Resume
                && let Some(inbox) = &pages.inbox
            {
                for card in &pages.needs.open(inbox) {
                    if card.group != jig_client::contract::InboxGroup::Questions || card.page.is_some() {
                        return;
                    }
                }
            }
            if pages.confirm.is_none()
                && let Some(piece) = &mut pages.piece
            {
                let kind = if act == Act::Pause { task::Sending::Stop } else { task::Sending::Resume };
                piece.send(kind, client, &env.limits, &mut pages.serial, out);
            } else if pages.confirm.is_none()
                && let Some(page) = &mut pages.task
                && (page.shape == task::Shape::Tracked
                    || page.shape == task::Shape::Agent
                    || page.shape == task::Shape::Milestone)
            {
                let kind = if act == Act::Pause { task::Sending::Stop } else { task::Sending::Resume };
                page.send(env, client, kind, &mut pages.serial, out);
            }
        }
        Event::Act { act: Act::CloseRow { project, task } } => launchpad::prepare_close(pages, client, project, task),
        Event::Act { act: Act::OpenResult { task, through } } => {
            open_result(pages, task, through, out);
        }
        Event::Act {
            act:
                act @ (Act::DeleteProject { .. }
                | Act::Close
                | Act::StartOver
                | Act::Stop
                | Act::DelegateFate { .. }
                | Act::Decide { .. }
                | Act::CardWords { .. }
                | Act::Again { .. }
                | Act::Confirm
                | Act::Cancel),
        } => confirmation(pages, env, client, act, out),
        Event::Act { act: Act::MakeDefault } => make_default(pages, out),
        Event::Act { act: Act::OpenDashboard { project } } => {
            let address = Address::Home { project };
            if unlisted_home(client, &address).is_none() {
                let moving = pages.address != address;
                open_dashboard(pages, env, client, project, false, out);
                if moving {
                    out.push(Request::Show { address });
                }
            }
        }
        Event::Act { act: Act::Home(act) } => {
            if let Some(home) = &mut pages.home {
                home.act(act, env, &mut pages.serial, out);
            }
        }
        Event::Act { act: Act::SkipToBegin } => {
            if let Address::Home { project } = pages.address
                && let Some(home) = &mut pages.home
            {
                home.skip(project, env.limits.forge, &mut pages.serial, out);
            }
        }
        Event::Act { act: Act::OpenNewChatSheet { project } } => {
            if home::entry_project(pages) == Some(project)
                && !pages.launchpad
                && match &pages.home {
                    Some(home) => home.add.is_none(),
                    None => true,
                }
            {
                pages.chat_sheet = Some(project);
            }
        }
        Event::Act { act: Act::CloseNewChatSheet } => pages.chat_sheet = None,
        Event::Act { act: Act::AdoptFirst } => {
            if let Address::Home { project } = pages.address {
                adopt(pages, env, project, out);
            }
        }
        Event::Act { act: Act::AddOpen { start } } => {
            if pages.chat_sheet.is_none()
                && start != crate::forge::forges::Start::Sample
                && start != crate::forge::forges::Start::Nothing
                && let Address::Home { project } = pages.address
            {
                let rows = copy_rows(env, client);
                if home::can_add(&rows, project)
                    && let Some(home) = &mut pages.home
                    && home.add.is_none()
                    && !home.copying()
                {
                    home.add = Some(home::AddSheet::new(start));
                }
            }
        }
        Event::Act { act: Act::AddChoose { start } } => {
            if start != crate::forge::forges::Start::Sample
                && start != crate::forge::forges::Start::Nothing
                && let Some(home) = &mut pages.home
                && let Some(sheet) = &mut home.add
                && sheet.out.is_none()
            {
                sheet.start = start;
                sheet.refused = None;
            }
        }
        Event::Act { act: Act::AddWrite { field, words } } => {
            if let Some(home) = &mut pages.home
                && let Some(sheet) = &mut home.add
            {
                sheet.write(field, words, env.limits.forge);
            }
        }
        Event::Act { act: Act::AddClose } => {
            if let Some(home) = &mut pages.home
                && let Some(sheet) = &home.add
                && sheet.out.is_none()
            {
                home.add = None;
            }
        }
        Event::Act { act: Act::AddSubmit } => add_submit(pages, env, client, out),
        Event::Act { act: Act::CopyAgain { org, name } } => copy_again(pages, env, client, &org, &name, out),
        Event::Act { act: Act::CopyOffered } => {
            if let Address::Home { project } = pages.address
                && let Some(home) = &pages.home
                && !home.copying()
            {
                let rows = copy_rows(env, client);
                if let Some(copies) = crate::forge::making::copies(&rows, None) {
                    copy_all(pages, env, client, project, &copies, out);
                }
            }
        }
        Event::Act { act: Act::DefaultName { words } } => {
            let state = &mut pages.default_project;
            if state.making.is_none()
                && let Ok(words) = jig_client::contract::Text::new(words, project_name_bytes())
            {
                state.written = Some(words.into_bytes());
                state.unnamed = false;
            }
        }
        Event::Act { act: Act::OpenProject { project } } => {
            pages.switcher.supersede();
            choose_project(pages, client, project);
            out.push(Request::Show { address: Address::Chats { filter: ChatsFilter::All } });
        }
        Event::Act { act: Act::Project { project } } => {
            pages.switcher.supersede();
            choose_project(pages, client, project);
            #[expect(clippy::match_same_arms, reason = "AllHome's project choice shows Home, as Home's does")]
            match &pages.address {
                Address::Waits { filter, .. } => {
                    out.push(Request::Show { address: Address::Waits { project, filter: *filter } });
                }
                Address::Tasks { project: current, .. } => {
                    let address = if *current == project {
                        pages.address.clone()
                    } else {
                        Address::Tasks { project, task: None, view: crate::address::TasksView::all(), raw: false }
                    };
                    out.push(Request::Show { address });
                }
                Address::Goals { .. } => {
                    out.push(Request::Show { address: Address::Goals { project, filter: crate::GoalsFilter::All } });
                }
                Address::Home { .. } => out.push(Request::Show { address: Address::Home { project } }),
                Address::Team { .. } => out.push(Request::Show { address: Address::Team { project, role: None } }),
                Address::WorkOverview { .. } => out.push(Request::Show { address: Address::WorkOverview { project } }),
                Address::Changes { .. } => out.push(Request::Show { address: Address::Changes { project } }),
                Address::Settings { .. } | Address::Role { .. } | Address::Rule { .. } => {
                    out.push(Request::Show { address: Address::Settings { project } });
                }
                Address::Models { .. } => out.push(Request::Show { address: Address::Models { project } }),
                Address::Builders { .. } => out.push(Request::Show { address: Address::Builders { project } }),
                Address::Repositories { .. } => out.push(Request::Show { address: Address::Repositories { project } }),
                Address::Ask { .. } => out.push(Request::Show { address: Address::Ask { project } }),
                Address::Tell { .. } => out.push(Request::Show { address: Address::Tell { project } }),
                Address::AllHome => out.push(Request::Show { address: Address::Home { project } }),
                Address::Inbox { filter } | Address::InboxDetail { filter, .. } => {
                    let goal = if filter.project == Some(project) { filter.goal } else { None };
                    out.push(Request::Show {
                        address: Address::Inbox {
                            filter: crate::address::Filter { project: Some(project), kind: filter.kind, goal },
                        },
                    });
                }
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
                | Address::Chat { .. }
                | Address::Talk { .. }
                | Address::Task { .. }
                | Address::Work { .. }
                | Address::Adopt { .. } => {}
            }
        }
        Event::Act { act: Act::ToggleWorkRow { project, task } } => {
            if !work::expand::toggle(pages, client, project, task, env.limits.client.domain.rows, out) {
                return;
            }
        }
        Event::Act { act: Act::SignOut } => out.push(Request::Client(jig_client::Event::SignOut)),
        Event::Act { act: Act::Go { address } } => {
            if address != pages.address {
                pages.chat_sheet = None;
                pages.switcher.supersede();
            }
            out.push(Request::Show { address });
        }
        Event::Told { told: Told::Changed { handle } } if handle == me_handle() => {
            redraw = me_needs_redraw(pages, client);
            me_changed(pages, client, out);
            if let Some(home) = unlisted_home(client, &pages.address) {
                open(pages, env, client, home.clone(), false, out);
                out.push(Request::Replace { address: home });
            }
            pages.team.me_changed(&pages.address, client);
            if let Some(chat) = &mut pages.chat {
                chat.me_changed(client, out);
                chat.see(client, &mut pages.serial, out);
            }
        }
        Event::Link { link: changed } => {
            link = changed;
            if let Some(task) = &mut pages.task {
                // Successful sign-in can tell SignedOut then Starting in one step.
                // The installed credential, rather than that intermediate tell,
                // decides whether a cancelled read may be asked again.
                task.link(client.link().state);
            }
            link_changed(pages, &env.limits, link, out);
        }
        Event::Told { told: Told::Page { handle, page } } if kept::owns(handle) => {
            kept::answered(pages, client, page, env.limits.kept);
            return;
        }
        Event::Told { told: event } => {
            if let Told::Changed { handle } | Told::Ended { handle, .. } = &event
                && *handle == crate::forge::ways::handle()
            {
                limit_settings::configure(pages, client, env.now, &env.limits, out);
            }
            if !told(pages, env, client, event, out) {
                return;
            }
        }
    }
    if let Some(me) = accounts::current_me(client)
        && let Some(landing) = pages.landing.take()
    {
        match landing {
            Landing::Home => out.push(Request::Replace { address: rail::root_home(Some(me)) }),
            Landing::Named { name, page, returning } => {
                open_named(pages, env, client, me, &name, page, returning, out);
            }
        }
    }
    if pages.watching && !pages.accounts_watching && link == Link::Live {
        pages.accounts_watching = true;
        out.push(Request::Client(jig_client::Event::Watch {
            handle: accounts::handle(),
            subject: Watchable::Jig(Subject::Accounts),
        }));
    }
    if let Some(page) = &mut pages.connect_model {
        page.read_environment(&pages.address, link, &mut pages.next, out);
        page.refresh_login(client, &mut pages.serial, out);
    }
    default_chosen(pages, client, out);
    switcher_chosen(pages, client, out);
    returned(pages, client, out);
    if let Address::ConnectModel { .. } = pages.address
        && let Some(added) = connect_model::added(pages, client)
    {
        went(pages, env, client, Address::Accounts, false, out);
        pages.accounts.added = Some(added);
        pages.accounts.added_from_connect = true;
        out.push(Request::Replace { address: Address::Accounts });
    } else if pages.accounts_open
        && pages.accounts.request_row.is_some()
        && let Some(pending) = &pages.accounts.request.pending
        && pages.accounts.announced != Some(pending.key)
        && let Some(added) = accounts::signed_in(&pages.accounts.request, client, None)
    {
        pages.accounts.announced = Some(pending.key);
        pages.accounts.added = Some(added);
        pages.accounts.added_from_connect = false;
    }
    let owner = pages.accounts_open
        && match accounts::current_me(client) {
            Some(me) => me.deployment_role == Some(jig_client::contract::HeldRole::Owner),
            None => false,
        };
    pages.accounts.configure(owner, &mut pages.next, out);
    pages.accounts.configure_members(pages.accounts_open, client, &mut pages.next, out);
    let role = pages.builders_open
        && match accounts::current_me(client) {
            Some(me) => me.deployment_role.is_some(),
            None => false,
        };
    pages.builders.configure(role, &mut pages.next, out);
    pages.told.configure(pages.told_open, pages.party, link, &mut pages.next, env.limits.forge, out);
    if let Some(page) = &mut pages.remembered {
        page.configure(accounts::current_me(client), &mut pages.next, out);
    }
    if let Some(members) = &mut pages.members {
        members.configure(accounts::current_me(client), &mut pages.next, out);
    }
    if pages.roles_open && client.link().state != Link::SignedOut && client.link().state != Link::OutOfDate {
        pages.roles.configure(&pages.address, client, env.limits.forge, &mut pages.next, out);
    } else {
        pages.roles.leave(out);
    }
    collect_page_handles(pages);
    configure_piece(pages, client, out);
    if let Some(chats) = &pages.chats {
        pages.next = pages.next.max(chats.goals.number.checked_add(1).expect("chat handles fit"));
    }
    limit_settings::configure(pages, client, env.now, &env.limits, out);
    if !pages.team_open || client.link().state == Link::SignedOut || client.link().state == Link::OutOfDate {
        pages.team.leave(out);
    } else if client.link().state == Link::Live {
        let you = match pages.me(client) {
            Some(me) => me.party.number,
            None => 0,
        };
        pages.team.configure(&pages.address, pages.launchpad, you, env, client, &mut pages.next, out);
    }
    if let Some(page) = &mut pages.waits
        && client.link().state == Link::Live
        && let Some(reader) = client.link().party
    {
        page.configure(reader, &mut pages.next, out);
    }
    if let Some(page) = &mut pages.tasks {
        page.configure(env, client, &mut pages.next, out);
    }
    if link == Link::Live
        && pages.task_detail.is_none()
        && let Address::Tasks { project, task: Some(number), .. } = pages.address
    {
        select_task(pages, env, project, number, out);
    }
    share_page_handles(pages);
    let showing = pages.watching
        && pages.project.is_some()
        && match pages.address {
            Address::Welcome { .. } => false,
            Address::Home { .. }
            | Address::Goals { .. }
            | Address::Waits { .. }
            | Address::Tasks { .. }
            | Address::WorkOverview { .. }
            | Address::Changes { .. }
            | Address::Team { .. }
            | Address::AllHome
            | Address::Inbox { .. }
            | Address::InboxDetail { .. }
            | Address::Chats { .. }
            | Address::NewChat
            | Address::Chat { .. }
            | Address::Talk { .. }
            | Address::Task { .. }
            | Address::Work { .. }
            | Address::Told
            | Address::Remembered
            | Address::Members
            | Address::Limits
            | Address::Accounts
            | Address::Forges
            | Address::ConnectForge { .. }
            | Address::ConnectModel { .. }
            | Address::Models { .. }
            | Address::Builders { .. }
            | Address::Role { .. }
            | Address::Rule { .. }
            | Address::Repositories { .. }
            | Address::Settings { .. }
            | Address::Ask { .. }
            | Address::Tell { .. }
            | Address::Adopt { .. } => true,
        };
    pages.needs.configure(showing, &env.limits, out);
    // AllHome is also the address held while a named path waits for the hello.
    // Open its reads only if it is the resolved destination.
    if pages.address == Address::AllHome
        && pages.landing.is_none()
        && pages.all_home.is_some()
        && pages.inbox.is_none()
        && accounts::current_me(client).is_some()
    {
        pages.inbox = Some(inbox::Inbox::new(crate::address::Filter::ALL, pages.next, &env.limits, out));
    }
    configure_across(pages, env, client, out);
    prepare_rail_chats(pages, client);
    if let Some(held) = &pages.chat_prefill
        && held.matches(&pages.address, pages.project)
        && let Some(chats) = &mut pages.chats
    {
        let held = pages.chat_prefill.take().expect("held composer words");
        chats.write(held.words, &env.limits);
    }
    let me = pages.me(client);
    let work_me = match link {
        Link::SignedOut | Link::OutOfDate => None,
        Link::Starting | Link::Live | Link::Offline => me,
    };
    let project = conversation_project(pages);
    let chats_offered = !rail_chats(&pages.address)
        || match (me, project) {
            (Some(me), Some(project)) => jig_client::shapes::template(me, project, chats::ASKING_TEMPLATE).is_some(),
            (Some(_), None) | (None, Some(_) | None) => false,
        };
    if let Address::Goals { project, .. } | Address::Home { project } = pages.address
        && let Some(goals) = &mut pages.goals
    {
        goals.configure(work_me, project, client, &env.limits, out);
    }
    let signed_in = work_me.is_some();
    // Wait for me so the ways watch joins the opening batch, even with kept requests on reload.
    if signed_in && let Some(project) = ways_project(&pages.address, pages.on_launchpad()) {
        watch_project_ways(pages, project, env, out);
    }
    configure_work_roots(pages, env, client, signed_in, out);
    // Home's project watches join the opening batch after the hello, beside the lists.
    if signed_in && let Some(home) = &mut pages.home {
        home.configure(client, &mut pages.next, env, out);
    }
    launchpad::configure_projects(pages, env, client, out);
    launchpad::Kept::configure(pages, env, client, out);
    configure_project_needs(pages, env, client, signed_in, out);
    if let Some(project) = work_lists_project(&pages.address, pages.on_launchpad()) {
        if pages.milestones.is_none() {
            pages.milestones = Some(milestones::Milestones::new(&mut pages.next));
        }
        if let Some(reads) = &mut pages.milestones {
            reads.configure(work_me, project, client, &env.limits, env.wall, out);
        }
    }
    let checking_chat = !pages.launchpad && home::entry_project(pages).is_some();
    let chats_changed = if let Some(chats) = &mut pages.chats {
        chats.configure(if chats_offered { work_me } else { None }, project, &env.limits, out);
        chats.check_start(checking_chat, work_me, &mut pages.next, out);
        if let Address::Home { project } = pages.address {
            kept::published(&mut pages.kept_chats, chats, project, client);
        }
        chats.reconcile(client)
    } else {
        false
    };
    if me.is_some()
        && client.link().state == Link::Live
        && let Some(changes) = &mut pages.changes
    {
        changes.configure(&mut pages.next, env.limits.forge, out);
    }
    pages.has_goals.configure(
        if let Address::Changes { .. } = pages.address { None } else { me },
        pages.project,
        pages.goals.as_ref(),
        pages.milestones.as_ref(),
        client,
        &mut pages.next,
        out,
    );
    if let Some(inbox) = &mut pages.inbox {
        inbox.next = inbox.next.max(pages.next);
        inbox.configure(client, &env.limits, out);
        pages.next = pages.next.max(inbox.next);
    }
    lone_delegates::configure_lists(pages, env, client, signed_in, chats_changed, out);
    if let Some(roots) = &mut pages.work_roots {
        roots.retain_parts();
    }
    work::expand::reconcile(pages, client, out);
    needs::read_at(pages, out);
    if resolve_need {
        needs::reconcile_address(pages, client, approvals, out);
    }
    fire_live_lists(pages, env, client, link, out);
    share_page_handles(pages);
    if let Some(chat) = &mut pages.chat {
        chat.refresh_talk(client, out);
    }
    configure_waiting(pages, env, client, out);
    chat_inbox(pages, env, client, out);
    choice::refresh(pages, client);
    redirect_chat(pages, client, out);
    if redraw {
        pages.shown = pages.shown.checked_add(1).expect("pages shown count fits");
    }
}
fn configure_waiting(pages: &mut Pages, env: &Env<Limits>, client: &Client, out: &mut Queue<Request>) {
    if !pages.launchpad {
        return;
    }
    let Some(chat) = &mut pages.chat else { return };
    // A chat's address has no project; the task supplies the query's scope.
    let project = match pages.address.project() {
        Some(project) => project,
        None => {
            let Some(task) = chat.task(client) else { return };
            task.project
        }
    };
    chat.watch_ended(project, env.limits.client.domain.rows, out);
    pages.next = pages.next.max(chat.next);
    watch_project_ways(pages, project, env, out);
}

fn watch_project_ways(pages: &mut Pages, project: u32, env: &Env<Limits>, out: &mut Queue<Request>) {
    if pages.project_ways.is_none() {
        let ways = if let Address::Talk { .. } = pages.address {
            project_ways::ProjectWays::for_talk(project, &mut pages.next, env, out)
        } else {
            project_ways::ProjectWays::new(project, &mut pages.next, env, out)
        };
        pages.project_ways = Some(ways);
    }
}

fn configure_work_roots(
    pages: &mut Pages,
    env: &Env<Limits>,
    client: &Client,
    signed_in: bool,
    out: &mut Queue<Request>,
) {
    let Some(project) = piece_project(&pages.address, pages.on_launchpad()) else { return };
    if !signed_in || pages.project != Some(project) {
        leave_work_roots(pages, out);
        return;
    }
    if pages.work_roots.is_none() {
        pages.work_roots = Some(work::roots::Roots::open(project, &env.limits, &mut pages.next, out));
    }
    if pages.address == (Address::WorkOverview { project })
        && let Some(roots) = &mut pages.work_roots
    {
        roots.open_history(client, &mut pages.next, out);
    }
}

fn leave_work_roots(pages: &mut Pages, out: &mut Queue<Request>) {
    if let Some(roots) = pages.work_roots.take() {
        roots.leave(out);
    }
}

fn leave_project_needs(pages: &mut Pages, out: &mut Queue<Request>) {
    if let Some(project) = pages.needs.project.take() {
        project.leave(out);
    }
}

fn configure_project_needs(
    pages: &mut Pages,
    env: &Env<Limits>,
    client: &Client,
    signed_in: bool,
    out: &mut Queue<Request>,
) {
    let next = if pages.home.is_some() || pages.goals.is_some() || pages.work_roots.is_some() {
        milestones_project(&pages.address)
    } else {
        None
    };
    if let Some(project) = &pages.needs.project
        && next != Some(project.number)
    {
        leave_project_needs(pages, out);
    }
    if signed_in
        && pages.needs.project.is_none()
        && let Some(number) = next
    {
        pages.needs.project = Some(needs::Project::open(number, &env.limits, &mut pages.next, out));
    }
    if let Some(project) = &pages.needs.project {
        let latest = project.latest(client);
        if let Some(goals) = &mut pages.goals {
            let refused = pages.needs.project_too_large(client, project.number).is_some();
            goals.project_needs(project.ended, refused, latest);
        }
        if pages.on_launchpad() {
            launchpad::configure_inbox(&mut pages.inbox, project, &mut pages.next, env, client, out);
        }
    } else if let Some(goals) = &mut pages.goals {
        goals.project_needs(false, false, None);
    }
}

fn receive_project_needs(
    project: &mut Option<needs::Project>,
    inbox: &mut Option<inbox::Inbox>,
    next: &mut u64,
    client: &Client,
    told: &Told,
    out: &mut Queue<Request>,
) -> bool {
    let Some(project) = project else { return false };
    if let Told::Changed { handle } = told
        && *handle == project.handle
    {
        if let Some(jig_client::Document { state: jig_client::State::Live, .. }) = client.document(*handle)
            && let Some(latest) = project.latest(client)
        {
            project.receive(latest);
            if let Some(inbox) = inbox
                && inbox.entries == *handle
            {
                inbox.next = inbox.next.max(*next);
                inbox.show_launchpad(project, latest, out);
                *next = inbox.next;
            }
        }
        return true;
    }
    if let Told::Ended { handle, .. } = told
        && *handle == project.handle
    {
        // A local admission refusal may have no client document.
        project.ended = true;
        return true;
    }
    false
}

#[expect(
    clippy::too_many_lines,
    reason = "routes project deletion and launchpad replies beside their page watches without changing their order"
)]
fn told(pages: &mut Pages, env: &Env<Limits>, client: &Client, told: Told, out: &mut Queue<Request>) -> bool {
    if let Some(home) = &mut pages.home
        && let Some(tab) = &mut home.status_tab
        && tab.told(&told, client, env, &mut pages.next, out)
    {
        return true;
    }
    if let Some(roots) = &mut pages.work_roots
        && roots.told(client, &told, out)
    {
        return true;
    }
    if work::expand::told(pages, client, &told, out) {
        return true;
    }
    if limit_settings::told(pages, &told, env.now, &env.limits) {
        return true;
    }
    if delete_project::told(pages, &told) {
        pages.shown = pages.shown.checked_add(1).expect("pages shown fits");
        return false;
    }
    if launchpad::close_answer(pages, &told, env.limits.kept) {
        return true;
    }
    if let Told::Answered { key, outcome } = &told
        && let Some(open) = &mut pages.confirm
        && open.sent == Some(*key)
    {
        open.sent = None;
        if seen_answered(outcome) {
            pages.confirm = None;
            if let Some(chat) = &mut pages.chat {
                chat.closing = None;
            }
        } else {
            open.failed = Some(outcome.clone());
        }
    }
    if let Some(piece) = &mut pages.piece
        && piece.told(client, env, &told, &mut pages.next, out)
    {
        return true;
    }
    if let Some(chats) = &mut pages.chats
        && chats.copy_told(&told, &pages.address, &env.limits, out)
    {
        return true;
    }
    if pages.tell.told(&told, client, env.limits.forge) {
        tell::outcome(pages, env.now);
        return true;
    }
    if pages.needs.told(&told, client, env.now, env.limits.forge) {
        return true;
    }
    if lone_delegates::told(pages, &told) || pages.projects.told(&told, client, env.limits.forge, out) {
        return true;
    }
    if pages.decided.told(&told, client, env.limits.forge, out) {
        return true;
    }
    if how::dial_told(pages, client, &told, env)
        || status_agent::told(pages, &env.limits, &told, out)
        || decided::overturn_told(pages, env, client, &told, out)
    {
        return true;
    }
    if let Some(members) = &mut pages.members
        && members.told(&told)
    {
        return true;
    }
    if let Some(members) = &mut pages.accounts.members
        && members.told(&told)
    {
        return true;
    }
    if let Some(page) = &mut pages.remembered
        && page.told(env.now, client, &told, out)
    {
        return true;
    }
    if pages.told.told(client, &told, env.limits.forge, out) {
        return true;
    }
    if let Some(page) = &mut pages.waits
        && page.told(&told)
    {
        return true;
    }
    if let Some(page) = &mut pages.tasks
        && page.told(&told, env, client, &mut pages.next, out)
    {
        return true;
    }
    for list in
        live_lists(pages.goals.as_mut(), pages.chats.as_mut(), pages.milestones.as_mut(), pages.work_roots.as_mut())
            .into_iter()
            .flatten()
    {
        if list.page(&told, env, &mut pages.next, out) {
            return true;
        }
    }
    if let Some(reads) = &mut pages.milestones
        && reads.told(&told, client, out)
    {
        return true;
    }
    if pages.has_goals.told(&told, client, out) {
        return true;
    }
    if let Some(page) = &pages.how
        && page.told(&told)
    {
        return true;
    }
    if let Some(page) = &mut pages.project_ways
        && page.told(&told, client, env, out)
    {
        return true;
    }
    if let Some(changes) = &mut pages.changes
        && changes.told(&told, client, env.limits.forge, out)
    {
        return true;
    }
    if let Some(home) = &mut pages.home
        && home.told(&told, client, env.limits.forge, env.now, out)
    {
        return true;
    }
    if let Some(reads) = &mut pages.all_home
        && reads.told(&told, client, env.limits.forge, env.now, out)
    {
        return true;
    }
    if let Some(reads) = &mut pages.needs_decided
        && reads.told(&told, client, env.limits.forge, env.now, out)
    {
        return true;
    }
    if default_told(pages, env, client, &told, out) || adoption_told(pages, env, client, &told) {
        pages.shown = pages.shown.checked_add(1).expect("pages shown fits");
        return false;
    }
    if let Told::Answered { key, outcome } = &told
        && let Some((through, pending)) = pages.seeing
        && *key == pending
    {
        if seen_answered(outcome) {
            pages.seen = through;
        }
        pages.seeing = None;
        return false;
    }
    if pages.switcher.told(&told) {
        switcher_chosen(pages, client, out);
        pages.shown = pages.shown.checked_add(1).expect("pages shown fits");
        return false;
    }
    if chat_name::told(pages, &told) {
        return true;
    }
    if receive_project_needs(&mut pages.needs.project, &mut pages.inbox, &mut pages.next, client, &told, out)
        || launchpad::Kept::told(pages, env, client, &told, out)
    {
        return true;
    }
    if pages.builders.told(client, &told, &mut pages.serial, out)
        || pages.models.told(client, &told)
        || pages.choice.told(&told)
        || crate::acts::told(pages, &told)
    {
        if let Some(inbox) = &mut pages.inbox {
            inbox.discard_withdrawn(out);
        }
        pages.shown = pages.shown.checked_add(1).expect("pages shown fits");
        return false;
    }
    if let Some(chat) = &mut pages.chat
        && (chat.files_told(env, client, &told, &mut pages.serial, out) || chat.copy_told(client, &told, env, out))
    {
        return true;
    }
    if let Told::Changed { handle } | Told::Ended { handle, .. } | Told::Page { handle, .. } = &told
        && let Some(page) = &mut pages.task_detail
        && page.owns(*handle)
    {
        let document = page.is_document(*handle);
        let had_task = page.task().is_some();
        let changed = page.told(tasks::RowClock::new(env.wall, env.now), env.now, client, told, &mut pages.next, out);
        if changed
            && (document || (had_task && page.task().is_none()))
            && let Some(census) = &mut pages.tasks
        {
            census.select(page.task(), &mut pages.next, out);
        }
        return changed;
    }
    page_told(pages, env, client, told, out)
}

fn handle(next: &mut u64) -> Handle {
    let handle = Handle { asker: Owner::Pages.asker(), number: *next };
    *next = next.checked_add(1).expect("page handles fit");
    handle
}

fn read(read: Read, next: &mut u64, out: &mut Queue<Request>) -> Handle {
    let handle = handle(next);
    out.push(Request::Client(jig_client::Event::Read { handle, read: Readable::Jig(read) }));
    handle
}

fn unwatch(handle: Handle, out: &mut Queue<Request>) {
    out.push(Request::Client(jig_client::Event::Unwatch { handle }));
}

fn select_task(pages: &mut Pages, env: &Env<Limits>, project: u32, number: u64, out: &mut Queue<Request>) {
    pages.task_detail =
        Some(Box::new(task_detail::TaskDetail::open(project, number, &mut pages.next, &env.limits, out)));
}

/// Close foreground readers and discard local page state for a held playground restart.
/// The renderer, not this page, holds what was last drawn (client/forge/family.md, 7).
pub fn park_playground(pages: &mut Pages, client: &Client, limits: &Limits, out: &mut Queue<Request>) {
    if let Some(chat) = &mut pages.chat {
        chat.discard_on_leave();
    }
    leave(pages, client, true, limits.kept, out);
    pages.needs.configure(false, limits, out);
    pages.has_goals.leave(out);
    let findings_next = findings::leave(&pages.needs.findings, out);
    decided::leave(&pages.decided, out);

    let mut fresh = Pages::new();
    fresh.needs.findings = findings::Store::starting_at(findings_next);
    fresh.look = pages.look;
    fresh.hidden = pages.hidden;
    fresh.next = pages.next;
    fresh.serial = pages.serial;
    fresh.shown = pages.shown.checked_add(1).expect("pages shown fits");
    fresh.watching = pages.watching;
    fresh.accounts_watching = pages.accounts_watching;
    fresh.party = pages.party;
    fresh.chat_thinking = pages.chat_thinking;
    *pages = fresh;
}

fn leave(pages: &mut Pages, client: &Client, park: bool, kept: crate::limits::KeptChats, out: &mut Queue<Request>) {
    lone_delegates::leave(pages, out);
    let row = if park { None } else { kept::leaving(pages, client, kept) };
    pages.reaches_focus_for = None;
    work::expand::leave(pages, out);
    leave_work_roots(pages, out);
    launchpad::Kept::discard(pages, out);
    pages.landing = None;
    if let Some(mut reads) = pages.milestones.take() {
        reads.leave(out);
    }
    if !park && let Some(chat) = &pages.chat {
        chat.leave_talk(client, &mut pages.serial, out);
    }
    needs::select(pages, None);
    team::hand::leave(pages, out);
    pages.rail_handles = RailHandles::None;
    pages.switcher.close();
    pages.chat_name = None;
    pages.chat_sheet = None;
    leave_project_needs(pages, out);
    if let Some(inbox) = pages.inbox.take() {
        pages.next = pages.next.max(inbox.leave(out));
    }
    if let Some(page) = pages.how.take() {
        page.leave(out);
    }
    if let Some(mut page) = pages.project_ways.take() {
        page.leave(out);
    }
    if let Some(changes) = pages.changes.take() {
        changes.leave(out);
    }
    if let Some(mut home) = pages.home.take() {
        home.leave(out);
    }
    leave_across(pages, out);
    pages.ask_line = Box::default();
    pages.chat_prefill = None;
    if let Some(mut chats) = pages.chats.take() {
        pages.next = pages.next.max(chats.leave(out));
    }
    if let Some(mut goals) = pages.goals.take() {
        pages.next = pages.next.max(goals.leave(out));
    }
    leave_conversations(pages, client, row, kept, out);
    pages.accounts.leave(out);
    pages.builders.leave(out);
    if let Some(mut page) = pages.waits.take() {
        page.reset(out);
    }
    leave_tasks(pages, out);
    pages.members = None;
    pages.remembered = None;
    pages.told_open = false;
    pages.told.close(out);
    pages.roles.leave(out);
    pages.team.leave(out);
    if let Some(mut page) = pages.connect_model.take() {
        page.leave();
    }
    pages.welcome = None;
    pages.accounts_open = false;
    pages.builders_open = false;
    pages.roles_open = false;
    pages.team_open = false;
}

fn leave_task_detail(pages: &mut Pages, out: &mut Queue<Request>) {
    if let Some(page) = pages.task_detail.take() {
        page.leave(out);
    }
}

fn leave_tasks(pages: &mut Pages, out: &mut Queue<Request>) {
    leave_task_detail(pages, out);
    if let Some(mut page) = pages.tasks.take() {
        page.leave(out);
    }
}

fn started(pages: &mut Pages, out: &mut Queue<Request>) {
    work::expand::leave(pages, out);
    leave_work_roots(pages, out);
    launchpad::Kept::discard(pages, out);
    leave_tasks(pages, out);
    if let Some(mut page) = pages.waits.take() {
        page.reset(out);
    }
    pages.landing = None;
    if let Some(page) = pages.how.take() {
        page.leave(out);
    }
    pages.accounts.leave(out);
    pages.builders.leave(out);
    pages.members = None;
    pages.remembered = None;
    pages.told_open = false;
    pages.told.close(out);
    pages.roles.leave(out);
    pages.team.leave(out);
    if let Some(mut page) = pages.connect_model.take() {
        page.leave();
    }
    pages.accounts_open = false;
    pages.builders_open = false;
    pages.roles_open = false;
    pages.team_open = false;
    pages.welcome = None;
    pages.address = Address::Inbox { filter: crate::address::Filter::ALL };
    pages.project = None;
    pages.switcher = switcher::Switcher::default();
    pages.chat_name = None;
    if !pages.watching {
        pages.watching = true;
        out.push(Request::Client(jig_client::Event::Watch {
            handle: me_handle(),
            subject: Watchable::Jig(Subject::Me),
        }));
    }
}
fn live_lists<'a>(
    goals: Option<&'a mut goals::Goals>,
    chats: Option<&'a mut chats::Chats>,
    milestones: Option<&'a mut milestones::Milestones>,
    roots: Option<&'a mut work::roots::Roots>,
) -> [Option<&'a mut live_tasks::LiveList>; 4] {
    [
        match goals {
            Some(page) => Some(&mut page.live_list),
            None => None,
        },
        match chats {
            Some(page) => Some(&mut page.live_list),
            None => None,
        },
        match milestones {
            Some(page) => Some(&mut page.live_list),
            None => None,
        },
        match roots {
            Some(roots) => Some(&mut roots.list),
            None => None,
        },
    ]
}

// Cross-page reads allocate beyond every standing page's growing handle range.
fn collect_page_handles(pages: &mut Pages) {
    if let Some(chat) = &pages.chat {
        pages.next = pages.next.max(chat.next);
    }
    if let Some(task) = &pages.task {
        pages.next = pages.next.max(task.next);
    }
    if let Some(inbox) = &pages.inbox {
        pages.next = pages.next.max(inbox.next);
    }
}

// A later page watch or read must not replace a cross-page read still out.
fn share_page_handles(pages: &mut Pages) {
    if let Some(chat) = &mut pages.chat {
        chat.next = chat.next.max(pages.next);
    }
    if let Some(task) = &mut pages.task {
        task.next = task.next.max(pages.next);
    }
    if let Some(inbox) = &mut pages.inbox {
        inbox.next = inbox.next.max(pages.next);
    }
}

fn fire_live_lists(pages: &mut Pages, env: &Env<Limits>, client: &Client, link: Link, out: &mut Queue<Request>) {
    if let Some(home) = &mut pages.home
        && let Some(tab) = &mut home.status_tab
    {
        tab.fire(env, client, link, &mut pages.next, out);
    }
    if let Some(kept) = &mut pages.kept_launchpad {
        kept.fire_status_tab(env, client, link, &mut pages.next, out);
    }
    for list in
        live_lists(pages.goals.as_mut(), pages.chats.as_mut(), pages.milestones.as_mut(), pages.work_roots.as_mut())
            .into_iter()
            .flatten()
    {
        list.fire(env.now, link, &mut pages.next, out);
    }
}

pub fn fire(pages: &mut Pages, env: &Env<Limits>, client: &Client, out: &mut Queue<Request>) {
    collect_page_handles(pages);
    decided::fire(pages, client, env.wall, out);
    fire_live_lists(pages, env, client, client.link().state, out);
    if let Some(ways) = &mut pages.project_ways {
        ways.fire(client, &mut pages.next, env, out);
    }
    if let Some(at) = pages.limit_settings.next_deadline()
        && at <= env.now
    {
        limit_settings::configure(pages, client, env.now, &env.limits, out);
    }
    pages.team.fire(env.now, out);
    if let Some(kept) = &mut pages.kept_launchpad {
        kept.fire(env.now, client.link().state, &mut pages.next, out);
    }
    if let Some(page) = &mut pages.tasks {
        page.fire(env.now, &mut pages.next, out);
        if page.advance_ages(env.now) {
            pages.shown = pages.shown.checked_add(1).expect("pages shown fits");
        }
    }
    if let Some(page) = &mut pages.task_detail
        && page.fire(env.now, out)
    {
        pages.shown = pages.shown.checked_add(1).expect("pages shown fits");
    }
    if let Some(inbox) = &mut pages.inbox {
        inbox.fire(env.now, out);
    }
    if needs::fire(pages, env, out) {
        pages.shown = pages.shown.checked_add(1).expect("pages shown fits");
    }
    if let Some(page) = &mut pages.remembered {
        page.fire(env.now, out);
    }
    if let Some(chat) = &mut pages.chat
        && chat.fire(env.now, out)
    {
        pages.shown = pages.shown.checked_add(1).expect("pages shown fits");
    }
    if let Some(task) = &mut pages.task {
        task.fire(env.now, out);
    }
    if let Some(piece) = &mut pages.piece {
        piece.fire(env, client, &mut pages.next, out);
    }
    share_page_handles(pages);
}
#[must_use]
pub fn next_deadline(pages: &Pages) -> Option<Time> {
    let piece = match &pages.piece {
        Some(piece) => piece.next_deadline(),
        None => None,
    };
    let task = match &pages.task {
        Some(task) => task.next_deadline(),
        None => None,
    };
    let chat = match &pages.chat {
        Some(chat) => chat.next_deadline(),
        None => None,
    };
    let inbox = match &pages.inbox {
        Some(inbox) => inbox.next_deadline(),
        None => None,
    };
    let remembered = match &pages.remembered {
        Some(page) => page.next_deadline(),
        None => None,
    };
    let detail = match pages.task_detail() {
        Some(page) => page.next_deadline(),
        None => None,
    };
    let live_lists = [
        match &pages.goals {
            Some(page) => page.live_list.next_deadline(),
            None => None,
        },
        match &pages.chats {
            Some(page) => page.live_list.next_deadline(),
            None => None,
        },
        match &pages.milestones {
            Some(page) => page.live_list.next_deadline(),
            None => None,
        },
        match &pages.work_roots {
            Some(roots) => roots.list.next_deadline(),
            None => None,
        },
        match pages.project_ways() {
            Some(ways) => ways.next_deadline(),
            None => None,
        },
        match pages.launchpad_status_tab() {
            Some(tab) => tab.next_deadline(),
            None => None,
        },
    ]
    .into_iter()
    .flatten()
    .min();
    activity::earliest(
        activity::earliest(
            activity::earliest(
                activity::earliest(activity::earliest(activity::earliest(remembered, inbox), detail), live_lists),
                activity::earliest(
                    pages.team.next_deadline(),
                    match &pages.kept_launchpad {
                        Some(kept) => kept.next_deadline(),
                        None => None,
                    },
                ),
            ),
            pages.limit_settings.next_deadline(),
        ),
        activity::earliest(
            activity::earliest(activity::earliest(task, chat), piece),
            activity::earliest(
                activity::earliest(pages.needs.next_deadline(), home::next_deadline(pages)),
                match &pages.tasks {
                    Some(page) => activity::earliest(page.next_deadline(), page.next_age()),
                    None => None,
                },
            ),
        ),
    )
}
#[must_use]
pub const fn shown(pages: &Pages) -> u64 {
    pages.shown
}

fn closed_chats(pages: &mut Pages, out: &mut Queue<Request>) {
    if let Some(chats) = &mut pages.chats {
        chats.older(out);
    }
}
fn chat_filter(pages: &Pages, filter: ChatsFilter, out: &mut Queue<Request>) {
    if pages.chats.is_some() {
        out.push(Request::Show { address: Address::Chats { filter } });
    }
}

#[derive(Debug)]
struct ChatPrefill {
    address: Address,
    project: u32,
    words: Box<[u8]>,
}

impl ChatPrefill {
    fn matches(&self, address: &Address, project: Option<u32>) -> bool {
        &self.address == address && address.project().or(project) == Some(self.project)
    }
}

fn hold_chat_words(
    pages: &mut Pages,
    limits: &Limits,
    address: Address,
    project: u32,
    words: Box<[u8]>,
    out: &mut Queue<Request>,
) {
    if !words.is_empty() {
        let words = composer::held(words, limits.client.domain.long_text).0;
        pages.chat_prefill = Some(ChatPrefill { address: address.clone(), project, words });
        out.push(Request::Show { address });
    }
}

fn conversation_project(pages: &Pages) -> Option<u32> {
    address_project(&pages.address).or(pages.project)
}

// The rail waits for Ask's offer and keeps the page's existing handles.
fn prepare_rail_chats(pages: &mut Pages, client: &Client) {
    match pages.rail_handles {
        RailHandles::None => return,
        RailHandles::Pending => {}
    }
    if pages.chats.is_some() {
        return;
    }
    let (Some(me), Some(project)) = (pages.me(client), conversation_project(pages)) else { return };
    if jig_client::shapes::template(me, project, chats::ASKING_TEMPLATE).is_none() {
        return;
    }
    collect_page_handles(pages);
    if let Some(goals) = &pages.goals {
        pages.next = pages.next.max(goals.ended.number.checked_add(1).expect("goal handles fit"));
    }
    pages.chats = Some(chats::Chats::new(pages.next));
    pages.next = pages.next.checked_add(3).expect("rail chat handles fit");
    share_page_handles(pages);
    pages.rail_handles = RailHandles::None;
}

fn rail_chats(address: &Address) -> bool {
    match address {
        Address::Home { .. }
        | Address::Settings { .. }
        | Address::Ask { .. }
        | Address::Tell { .. }
        | Address::NewChat
        | Address::Chats { .. }
        | Address::Goals { .. }
        | Address::Waits { .. }
        | Address::Tasks { .. }
        | Address::WorkOverview { .. }
        | Address::Changes { .. }
        | Address::Welcome { .. } => false,
        Address::AllHome
        | Address::Inbox { .. }
        | Address::InboxDetail { .. }
        | Address::Told
        | Address::Remembered
        | Address::Members
        | Address::Limits
        | Address::Accounts
        | Address::Forges
        | Address::ConnectForge { .. }
        | Address::ConnectModel { .. }
        | Address::Chat { .. }
        | Address::Talk { .. }
        | Address::Task { .. }
        | Address::Work { .. }
        | Address::Team { .. }
        | Address::Models { .. }
        | Address::Builders { .. }
        | Address::Role { .. }
        | Address::Rule { .. }
        | Address::Repositories { .. }
        | Address::Adopt { .. } => true,
    }
}

fn contains(me: &Me, project: Option<u32>) -> bool {
    for row in &me.projects {
        if Some(row.project) == project {
            return true;
        }
    }
    false
}

/// A name not listed opens the root's Home, without the named project's entry hint.
#[expect(clippy::too_many_arguments, reason = "named navigation uses the current identity and shared page transition")]
fn open_named(
    pages: &mut Pages,
    env: &Env<Limits>,
    client: &Client,
    me: &Me,
    name: &[u8],
    page: ProjectPage,
    returning: bool,
    out: &mut Queue<Request>,
) {
    if page == ProjectPage::Dashboard
        && let Some(project) = crate::address::project_named(me, name)
    {
        open_dashboard(pages, env, client, project, returning, out);
        out.push(Request::Replace { address: Address::Home { project } });
        return;
    }
    let address = resolve_name(me, name, page);
    if is_inbox_detail(&address) {
        // A missing detail can replace this entry with its list while opening.
        out.push(Request::Replace { address: address.clone() });
        open(pages, env, client, address, returning, out);
    } else {
        open(pages, env, client, address.clone(), returning, out);
        out.push(Request::Replace { address });
    }
}

/// Resolve a parsed project page against the current identity; a missing page opens the root's Home.
#[must_use]
pub fn resolve_name(me: &Me, name: &[u8], page: ProjectPage) -> Address {
    if let Some(project) = crate::address::project_named(me, name)
        && let Some(address) = page.at(project)
    {
        address
    } else {
        rail::root_home(Some(me))
    }
}

fn open_dashboard(
    pages: &mut Pages,
    env: &Env<Limits>,
    client: &Client,
    project: u32,
    returning: bool,
    out: &mut Queue<Request>,
) {
    let address = Address::Home { project };
    if returning || pages.address != address || pages.home.is_none() {
        open(pages, env, client, address, returning, out);
    }
    pages.home.as_mut().expect("an open Home has its entry state").open_dashboard();
}

fn unlisted_home(client: &Client, address: &Address) -> Option<Address> {
    let project = address.project()?;
    let me = accounts::current_me(client)?;
    if contains(me, Some(project)) { None } else { Some(rail::root_home(Some(me))) }
}

fn wait_to_land(pages: &mut Pages, env: &Env<Limits>, client: &Client, landing: Landing, out: &mut Queue<Request>) {
    launchpad::Kept::discard(pages, out);
    if pages.launchpad {
        launchpad::Kept::depart(pages, &Address::Inbox { filter: crate::address::Filter::ALL }, out);
    }
    open(pages, env, client, Address::AllHome, false, out);
    pages.landing = Some(landing);
}

fn open(
    pages: &mut Pages,
    env: &Env<Limits>,
    client: &Client,
    address: Address,
    returning: bool,
    out: &mut Queue<Request>,
) {
    team::hand::leave(pages, out);
    if (returning || pages.address != address)
        && let Some(chat) = &pages.chat
    {
        chat.leave_talk(client, &mut pages.serial, out);
    }
    // NewChat has no project in its address; a hand-off supplies the destination project.
    if !returning
        && address == Address::NewChat
        && let Some(held) = &pages.chat_prefill
        && held.address == address
    {
        choose_project(pages, client, held.project);
    }
    went(pages, env, client, address, returning, out);
    if let Some(project) = address_project(&pages.address) {
        choose_project(pages, client, project);
    }
}

#[expect(clippy::match_like_matches_macro, reason = "the step subset does not use matches!")]
fn is_inbox_detail(address: &Address) -> bool {
    if let Address::InboxDetail { .. } = address { true } else { false }
}

#[expect(clippy::match_like_matches_macro, reason = "the step subset does not use matches!")]
fn resolves_need(event: &Event) -> bool {
    if let Event::Went { .. } | Event::Returned { .. } | Event::Named { .. } | Event::Told { .. } = event {
        true
    } else {
        false
    }
}

#[expect(clippy::too_many_lines, reason = "one navigation transition releases page reads and opens its destination")]
fn went(
    pages: &mut Pages,
    env: &Env<Limits>,
    client: &Client,
    address: Address,
    returned: bool,
    out: &mut Queue<Request>,
) {
    pages.landing = None;
    // Opting in changes the next Home entry, not the Home being left.
    let was_launchpad = pages.on_launchpad();
    let launchpad = if !returned && address == pages.address { was_launchpad } else { pages.launchpad };
    let changing = returned || pages.address != address;
    lone_delegates::went(pages, &address, returned, out);
    if changing
        && let Some(held) = &pages.chat_prefill
        && (returned || !held.matches(&address, pages.project))
    {
        pages.chat_prefill = None;
    }
    if let Some(project) = pages.reaches_focus_for
        && (returned || address != (Address::Settings { project }))
    {
        pages.reaches_focus_for = None;
    }
    if changing {
        work::expand::leave(pages, out);
        if let Some(roots) = &mut pages.work_roots {
            roots.close_history(out);
        }
        pages.chat_sheet = None;
    }
    if returned || piece_project(&address, launchpad) != piece_project(&pages.address, was_launchpad) {
        leave_work_roots(pages, out);
    }
    if (returned
        || work_lists_project(&address, launchpad).is_none()
        || work_lists_project(&address, launchpad) != work_lists_project(&pages.address, was_launchpad))
        && let Some(mut reads) = pages.milestones.take()
    {
        reads.leave(out);
    }
    if let Address::Tasks { project, task, .. } = address {
        if let Some(page) = &pages.tasks
            && page.project() == project
        {
            if let Address::Tasks { task: selected, .. } = pages.address
                && selected != task
            {
                leave_task_detail(pages, out);
                if let Some(census) = &mut pages.tasks {
                    census.select(None, &mut pages.next, out);
                }
            }
            pages.needs.went(&pages.address, &address, returned);
            pages.switcher.went(&address);
            pages.address = address;
            return;
        }
        leave_tasks(pages, out);
        pages.tasks = Some(tasks::Tasks::new(project));
    } else {
        leave_tasks(pages, out);
    }
    let lists = work_lists_project(&address, launchpad);
    let keep_work_lists = !returned && lists.is_some() && lists == work_lists_project(&pages.address, was_launchpad);
    let changes_project = piece_project(&address, launchpad).or(lists);
    let keep_changes = !returned
        && match &pages.changes {
            Some(changes) => changes_project == Some(changes.project),
            None => false,
        };
    if let Some(mut page) = pages.waits.take() {
        page.reset(out);
    }
    if let Address::Waits { project, filter } = address {
        pages.waits = Some(waits::Waits::new(project, filter));
    }
    if changing {
        pages.chat_name = None;
        pages.switcher.supersede();
        tell::remember(pages, client);
        if returned || !tell::showing(&address) {
            pages.tell_words = Box::default();
        }
    }
    if changing {
        pages.notes.clear();
        pages.listing = None;
    }
    if address == Address::Members {
        if returned || pages.members.is_none() {
            pages.members = Some(members::Members::new());
        }
    } else {
        pages.members = None;
    }
    if address == Address::Remembered {
        if returned || pages.remembered.is_none() {
            pages.remembered = Some(remembered::Remembered::new());
        }
    } else {
        pages.remembered = None;
    }
    pages.told_open = address == Address::Told;
    if returned || !pages.told_open {
        pages.told.close(out);
    }
    let mut started = false;
    if let Some(chats) = &pages.chats
        && let Some(task) = chats.opening
        && address == (Address::Chat { task })
    {
        started = true;
    }
    if changing {
        pages.forges_opened = None;
    }
    pages.needs.went(&pages.address, &address, returned);
    pages.switcher.went(&address);
    if let Some(filter) = address.inbox_filter()
        && pages.address.inbox_filter() == Some(filter)
        && let Some(inbox) = &mut pages.inbox
        && inbox.filter == filter
        && (inbox.detail.is_some() || is_inbox_detail(&address))
    {
        if changing {
            inbox.detail_at(&address, out);
            pages.choice = choice::Draft::default();
            pages.confirm = None;
            pages.row_close = None;
            pages.deleting = None;
        }
        pages.address = address;
        return;
    }
    if !returned
        && let (Address::Chats { .. } | Address::NewChat, Address::Chats { .. } | Address::NewChat, Some(page)) =
            (&pages.address, &address, &mut pages.chats)
    {
        if let Address::Chats { filter } = address {
            page.filter = filter;
        }
        if let Address::NewChat = address {
            page.close_goals(out);
        }
        pages.address = address;
        return;
    }
    if !returned
        && let (Address::Task { task: current }, Address::Task { task }, Some(_)) =
            (&pages.address, &address, &pages.task)
        && current == task
    {
        pages.address = address;
        return;
    }
    if !returned && pages.address == address && pages.piece.is_some() {
        return;
    }
    if (!pages.accounts_open
        && !pages.builders_open
        && !pages.roles_open
        && !pages.team_open
        && pages.changes.is_none()
        && pages.project_ways.is_none()
        && pages.home.is_none()
        && pages.all_home.is_none()
        && pages.needs_decided.is_none()
        && pages.inbox.is_none()
        && pages.chats.is_none()
        && pages.goals.is_none()
        && pages.chat.is_none()
        && pages.task.is_none()
        && pages.piece.is_none()
        && pages.welcome.is_none())
        || changing
    {
        if let Some(page) = &mut pages.connect_model {
            if returned {
                page.leave();
            } else {
                page.changing_way(&pages.address, &address);
            }
        }
        let row = kept::leaving(pages, client, env.limits.kept);
        pages.accounts.leave(out);
        launchpad::Kept::depart(pages, &address, out);
        if returned {
            pages.team.leave(out);
            pages.switcher.close();
        }
        pages.builders.leave(out);
        pages.roles.leave(out);
        pages.team_open = address_project(&address).is_some() || tell::showing(&address);
        pages.accounts_open = address == Address::Accounts;
        pages.builders_open = match &address {
            Address::Builders { .. } | Address::Limits => true,
            Address::AllHome
            | Address::Role { .. }
            | Address::Rule { .. }
            | Address::Inbox { .. }
            | Address::InboxDetail { .. }
            | Address::Chats { .. }
            | Address::NewChat
            | Address::Told
            | Address::Remembered
            | Address::Members
            | Address::Accounts
            | Address::Forges
            | Address::ConnectForge { .. }
            | Address::ConnectModel { .. }
            | Address::Welcome { .. }
            | Address::Chat { .. }
            | Address::Talk { .. }
            | Address::Task { .. }
            | Address::Work { .. }
            | Address::Goals { .. }
            | Address::Waits { .. }
            | Address::Tasks { .. }
            | Address::Home { .. }
            | Address::WorkOverview { .. }
            | Address::Changes { .. }
            | Address::Team { .. }
            | Address::Settings { .. }
            | Address::Models { .. }
            | Address::Repositories { .. }
            | Address::Ask { .. }
            | Address::Tell { .. }
            | Address::Adopt { .. } => false,
        };
        pages.roles_open = match &address {
            Address::Settings { .. } | Address::Role { .. } | Address::Rule { .. } => true,
            Address::AllHome
            | Address::Inbox { .. }
            | Address::InboxDetail { .. }
            | Address::Chats { .. }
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
            | Address::Chat { .. }
            | Address::Talk { .. }
            | Address::Task { .. }
            | Address::Work { .. }
            | Address::Home { .. }
            | Address::Goals { .. }
            | Address::Waits { .. }
            | Address::Tasks { .. }
            | Address::WorkOverview { .. }
            | Address::Changes { .. }
            | Address::Team { .. }
            | Address::Repositories { .. }
            | Address::Models { .. }
            | Address::Builders { .. }
            | Address::Ask { .. }
            | Address::Tell { .. }
            | Address::Adopt { .. } => false,
        };
        let checking_ready = if let Some(page) = &pages.connect_model {
            address == (Address::Welcome { step: crate::Step::Ready })
                && page.check != connect_model::ProgramCheck::Idle
        } else {
            false
        };
        if connect_model::open(&address) || checking_ready {
            if pages.connect_model.is_none() {
                pages.connect_model = Some(Box::new(connect_model::ConnectModel::default()));
            }
            if let Address::Welcome { .. } = address {
                let page = pages.connect_model.as_mut().expect("open flow has state");
                if page.holder != jig_client::contract::AskAccountHolder::Own {
                    page.leave();
                    **page = connect_model::ConnectModel::default();
                }
            }
        } else if let Some(mut page) = pages.connect_model.take() {
            page.leave();
        }
        if let Some(page) = pages.how.take() {
            page.leave(out);
        }
        let keep_ways = !(returned || pages.launchpad && pages.chat.is_some())
            && match &pages.project_ways {
                Some(ways) => {
                    let project = ways.project();
                    let entering_settings = address == (Address::Settings { project });
                    ways_project(&address, launchpad) == Some(project)
                        && (!entering_settings || pages.address != (Address::Home { project }))
                }
                None => false,
            };
        if keep_ways {
            if let Some(page) = &mut pages.project_ways {
                page.leave_settings(out);
            }
        } else if let Some(mut page) = pages.project_ways.take() {
            page.leave(out);
        }
        pages.welcome = None;
        if let Address::Welcome { .. } = address {
            pages.welcome = Some(welcome::Welcome::new());
        }
        if !keep_changes && let Some(changes) = pages.changes.take() {
            changes.leave(out);
        }
        if let Some(mut home) = pages.home.take() {
            home.leave(out);
        }
        leave_across(pages, out);
        pages.ask_line = Box::default();
        if let Some(inbox) = pages.inbox.take() {
            pages.next = pages.next.max(inbox.leave(out));
        }
        if !keep_work_lists {
            if let Some(mut chats) = pages.chats.take() {
                pages.next = pages.next.max(chats.leave(out));
            }
            if let Some(mut goals) = pages.goals.take() {
                pages.next = pages.next.max(goals.leave(out));
            }
        }
        leave_conversations(pages, client, row, env.limits.kept, out);
        pages.rail_handles = if rail_chats(&address) { RailHandles::Pending } else { RailHandles::None };
        if lists.is_some() {
            // The filter pages and Home Progress share their legacy lists.
            if pages.goals.is_none() {
                pages.goals = Some(goals::Goals::new(pages.next));
                pages.next = pages.next.checked_add(2).expect("goal handles fit");
            }
            if let Address::Goals { filter, .. } = address
                && let Some(goals) = &mut pages.goals
            {
                goals.filter = filter;
            }
            if pages.chats.is_none() {
                pages.chats = Some(chats::Chats::new(pages.next));
                pages.next = pages.next.checked_add(3).expect("rail chat handles fit");
            }
        }
        if let Some(project) = changes_project
            && pages.changes.is_none()
        {
            pages.changes = Some(changes::Changes::new(project));
        }
        if let Address::Task { task } = address {
            pages.task = Some(task::Task::new(task, pages.next, &env.limits, out));
        }
        if let Address::Chat { task } | Address::Talk { task, .. } = address {
            let window = if let Address::Chat { .. } = address { pages.kept_chats.open(task) } else { None };
            let mut chat = chat::Chat::conversation(task, pages.next, &env.limits, pages.chat_thinking, window, out);
            if let Address::Talk { project, .. } = address {
                chat.in_talk(project, client, out);
            } else {
                chat.watch_copy(pages.launchpad.then_some(env.limits.forge), out);
            }
            if started {
                chat.composer_focus = 1;
            }
            pages.chat = Some(chat);
        }
        if let Address::Settings { project } = address
            && pages.project_ways.is_none()
        {
            pages.project_ways = Some(project_ways::ProjectWays::new(project, &mut pages.next, env, out));
        }
        if let Address::Settings { project } = address {
            pages.how = Some(how::Open::new(project, &mut pages.next, &env.limits, out));
        }
        if let Address::Home { project } = address {
            launchpad::Kept::enter(pages, project, out);
        }
        if let Address::Settings { .. } | Address::Ask { .. } | Address::Tell { .. } | Address::NewChat = address {
            pages.chats = Some(chats::Chats::new(pages.next));
        }
        if let Address::Settings { .. } = address {
            // How work runs' view read follows the rail's chat handles.
            pages.next = pages.next.checked_add(3).expect("rail chat handles fit");
        }
        if let Address::Chats { filter, .. } = address {
            let mut page = chats::Chats::new(pages.next);
            page.filter = filter;
            pages.chats = Some(page);
        }
        if address == Address::AllHome {
            pages.all_home = Some(all_home::AllHome::new(true, None, env.limits.forge));
        }
        if let Some(filter) = address.inbox_filter() {
            pages.needs_decided = Some(all_home::AllHome::new(false, filter.project, env.limits.forge));
            let mut inbox = inbox::Inbox::new(filter, pages.next, &env.limits, out);
            inbox.detail_at(&address, out);
            pages.inbox = Some(inbox);
        }
        pages.choice = choice::Draft::default();
        pages.confirm = None;
        pages.row_close = None;
        pages.deleting = None;
    }
    if let Some(page) = &mut pages.connect_model {
        let source = match &address {
            Address::ConnectModel { way: Some(way) }
            | Address::Welcome { step: crate::Step::Model { way: Some(way) } }
                if way.kind == crate::WayKind::SignIn =>
            {
                way.source
            }
            Address::AllHome
            | Address::Inbox { .. }
            | Address::InboxDetail { .. }
            | Address::Chats { .. }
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
            | Address::Chat { .. }
            | Address::Talk { .. }
            | Address::Task { .. }
            | Address::Work { .. }
            | Address::Goals { .. }
            | Address::Waits { .. }
            | Address::Tasks { .. }
            | Address::Home { .. }
            | Address::WorkOverview { .. }
            | Address::Changes { .. }
            | Address::Team { .. }
            | Address::Settings { .. }
            | Address::Models { .. }
            | Address::Builders { .. }
            | Address::Role { .. }
            | Address::Rule { .. }
            | Address::Repositories { .. }
            | Address::Ask { .. }
            | Address::Tell { .. }
            | Address::Adopt { .. } => None,
        };
        page.request.return_from(source);
    }
    pages.address = address;
}

#[must_use]
pub fn seen_answered(outcome: &jig_client::Outcome) -> bool {
    match outcome {
        jig_client::Outcome::Answered(jig_client::Answered::Jig(jig_client::contract::Answer::Done(_))) => true,
        jig_client::Outcome::Answered(
            jig_client::Answered::Jig(jig_client::contract::Answer::Refused { .. }) | jig_client::Answered::Family(_),
        )
        | jig_client::Outcome::NotKept
        | jig_client::Outcome::Unknown
        | jig_client::Outcome::Limit
        | jig_client::Outcome::Unconfirmed
        | jig_client::Outcome::Held
        | jig_client::Outcome::Unsent
        | jig_client::Outcome::Full { .. }
        | jig_client::Outcome::Lost => false,
    }
}

fn open_result(pages: &mut Pages, task: u64, through: u64, out: &mut Queue<Request>) {
    if let Address::Inbox { .. } = pages.address
        && pages.inbox.is_some()
        && through > pages.seen
        && pages.seeing.is_none()
    {
        pages.serial = pages.serial.checked_add(1).expect("pages keys fit");
        let key = jig_client::Key { asker: Owner::Pages.asker(), number: pages.serial };
        pages.seeing = Some((through, key));
        out.push(Request::Client(jig_client::Event::Send {
            key,
            name: None,
            request: jig_client::Ask::Jig(Box::new(jig_client::contract::Ask::Seen {
                through: jig_client::contract::SeenThrough::Results { through },
            })),
        }));
    }
    out.push(Request::Show { address: Address::Task { task } });
}

pub(crate) fn account_request_name(serial: u64) -> skein_lib::RequestKey {
    let mut name = [0; 16];
    for (slot, byte) in name.iter_mut().zip(*b"accounts") {
        *slot = byte;
    }
    for (slot, byte) in name
        .get_mut(8..)
        .expect("name number fits")
        .iter_mut()
        .zip(serial.checked_add(1).expect("page keys fit").to_be_bytes())
    {
        *slot = byte;
    }

    name
}

#[expect(clippy::too_many_lines, reason = "one dispatch keeps page replies beside their request owners")]
fn page_told(pages: &mut Pages, env: &Env<Limits>, client: &Client, told: Told, out: &mut Queue<Request>) -> bool {
    if let Some(toasted) = pages.team.toasted(&told) {
        pages.needs.say(toasted, env.now);
        return true;
    }
    if pages.team.told(env, client, &told, out) {
        return true;
    }
    if pages.roles.told(&told, env.limits.forge) {
        return true;
    }
    if let Told::Changed { handle } = &told
        && *handle == crate::forge::ways::handle()
        && let Some(chat) = &mut pages.chat
    {
        return chat.told(env.now, client, told, out);
    }
    if let Some(page) = &mut pages.connect_model {
        if page.environment_told(&told) {
            return true;
        }
        if let Told::Kept { key, request: jig_client::Ask::Jig(ask) } = &told
            && let jig_client::contract::Ask::AccountChange {
                change: jig_client::contract::AccountChange::FinishSignIn { .. },
                ..
            } = ask.as_ref()
            && !pages.accounts.request.paste.has_pending(*key)
        {
            return page.request.told(client, &told);
        }
        let claim = match &told {
            Told::Kept { key, request: jig_client::Ask::Jig(ask) } => {
                let row_request = match &pages.accounts.request.pending {
                    Some(pending) => pending.key == *key,
                    None => false,
                };
                !row_request && connect_model::creation(ask)
            }
            Told::Kept { .. } => false,
            Told::Answered { .. }
            | Told::Pending { .. }
            | Told::Changed { .. }
            | Told::Link { .. }
            | Told::Dropped { .. }
            | Told::Text { .. }
            | Told::Ended { .. }
            | Told::Page { .. } => true,
        };
        if claim && page.told(client, &told, &mut pages.serial, out) {
            // Both requests observe watch changes, but answers belong to their own key.
            if let Told::Changed { .. } = told {
                pages.accounts.request.refresh(client);
            }
            return true;
        }
    }
    if pages.accounts.request.told(client, &told) {
        return true;
    }
    if let Told::Changed { handle } | Told::Ended { handle, .. } = &told
        && (*handle == needs::handle()
            || *handle == accounts::handle()
            || *handle == me_handle()
            || Some(*handle) == pages.accounts.deployment
            || pages.builders.watches(*handle))
    {
        return true;
    }
    let me = pages.me(client);
    if let Some(chats) = &mut pages.chats
        && (chats.start_told(&told, me, &mut pages.next, out) || chats.told(told.clone(), client, &pages.address, out))
    {
        return true;
    }
    if let Some(task) = &mut pages.task {
        let sheet = match &pages.confirm {
            Some(open) => open.object == jig_client::contract::ObjectKey::Task(task.number),
            None => false,
        };
        if !sheet && let Some(toasted) = task.toasted(&told) {
            pages.needs.say(toasted, env.now);
        }
        return task_told(task, &mut pages.inbox, env, client, told, out);
    }
    if let Some(chat) = &mut pages.chat {
        let check_seen = match &told {
            Told::Answered { key, .. } => chat.pending.as_slice().contains(&(*key, chat::Sending::Seen)),
            Told::Changed { handle } => *handle == chat.document,
            Told::Page { handle, .. } => *handle == chat.document || *handle == chat.activity,
            Told::Link { .. }
            | Told::Pending { .. }
            | Told::Kept { .. }
            | Told::Dropped { .. }
            | Told::Text { .. }
            | Told::Ended { .. } => false,
        };
        if let Some(inbox) = &pages.inbox {
            chat.next = chat.next.max(inbox.next);
        }
        if !chat.told(env.now, client, told.clone(), out) {
            return match &mut pages.inbox {
                Some(inbox) => {
                    inbox.next = inbox.next.max(chat.next);
                    let handled = inbox.told(client, env.now, told, &env.limits, out);
                    chat.next = chat.next.max(inbox.next);
                    handled
                }
                None => false,
            };
        }
        if chat.restarting
            && chat.outcome_kind == Some(chat::Sending::Close)
            && let Some(outcome) = &chat.outcome
            && seen_answered(outcome)
        {
            if let Some(outcome) = &chat.outcome
                && seen_answered(outcome)
                && let Some(task) = chat.task(client)
            {
                out.push(Request::Show { address: Address::Ask { project: task.project } });
            }
            chat.restarting = false;
        }
        // Pages owns the shared key sequence, including automatic conversation reads.
        if check_seen {
            chat.see(client, &mut pages.serial, out);
        }
        return true;
    }
    if let Some(goals) = &mut pages.goals
        && goals.told(told.clone(), client, out)
    {
        return true;
    }
    match &mut pages.inbox {
        Some(inbox) => inbox.told(client, env.now, told, &env.limits, out),
        None => false,
    }
}

/// A copy chat reads its cards in either shell; a terminal also reads ordinary questions.
fn chat_inbox(pages: &mut Pages, env: &Env<Limits>, client: &Client, out: &mut Queue<Request>) {
    let filter = chat_needs_filter(pages, client);
    let Some(chat) = &mut pages.chat else { return };
    if let Some(inbox) = &pages.inbox {
        chat.next = chat.next.max(inbox.next);
    }
    if let Some(inbox) = &pages.inbox
        && Some(inbox.filter) != filter
    {
        chat.next = chat.next.max(pages.inbox.take().expect("chat inbox").leave(out));
    }
    if let Some(filter) = filter {
        if pages.inbox.is_none() {
            pages.inbox = Some(inbox::Inbox::new(filter, chat.next, &env.limits, out));
        }
        let inbox = pages.inbox.as_mut().expect("waiting chat inbox");
        inbox.next = inbox.next.max(chat.next);
        chat.next = chat.next.max(inbox.next);
    }
}

fn chat_needs_filter(pages: &Pages, client: &Client) -> Option<crate::address::Filter> {
    use crate::address::{Filter, Kind};
    use jig_client::facts::ChatStatus;
    let chat = pages.chat.as_ref()?;
    let me = pages.me(client)?;
    let task = chat.task(client)?;
    let cards = if let chat::Copy::Held(copy) = chat.copy() { copy_cards(copy, task) } else { false };
    let questions = pages.look.terminal
        && match jig_client::facts::chat_status(&task.chip, &task.waits_on, task.run_wait.as_ref(), task.project, me) {
            ChatStatus::WaitingForYou { .. } => true,
            ChatStatus::Starting
            | ChatStatus::RunWaiting(_)
            | ChatStatus::HostRefused(_)
            | ChatStatus::Writing
            | ChatStatus::Tool { .. }
            | ChatStatus::Working { .. }
            | ChatStatus::WaitingFor(_)
            | ChatStatus::Parked
            | ChatStatus::Retrying { .. }
            | ChatStatus::Held(_)
            | ChatStatus::Closing
            | ChatStatus::Ended { .. } => false,
        };
    let kind = match (cards, questions) {
        (true, false) => Some(Kind::PersonTask),
        (true, true) => None,
        (false, true) => Some(Kind::Question),
        (false, false) => return None,
    };
    Some(Filter { project: Some(task.project), kind, goal: Some(chat.task) })
}

fn copy_cards(copy: &temper_client_protocol_wire::v1::CopyAnswer, task: &jig_client::contract::Task) -> bool {
    for work in &copy.started {
        for question in &work.questions {
            if question.card.is_some() {
                return true;
            }
        }
    }
    for delegate in &task.delegates {
        if temper_client_domain_forge::parts::copy_person_delegate(delegate) {
            return true;
        }
    }
    false
}

fn task_told(
    task: &mut task::Task,
    inbox: &mut Option<inbox::Inbox>,
    env: &Env<Limits>,
    client: &Client,
    told: Told,
    out: &mut Queue<Request>,
) -> bool {
    // Share a monotone sequence: either child advances past the other's allocations before it runs.
    if let Some(inbox) = &*inbox {
        task.next = task.next.max(inbox.next);
    }
    let handled = task.told(env.now, client, told.clone(), out);
    let filter = if task.shape == task::Shape::Tracked || task.shape == task::Shape::Milestone {
        match task.document(client) {
            Some(document) => {
                Some(crate::address::Filter { project: Some(document.project), kind: None, goal: Some(task.number) })
            }
            None => None,
        }
    } else {
        None
    };
    if let Some(open) = &*inbox
        && Some(open.filter) != filter
    {
        task.next = task.next.max(inbox.take().expect("open inbox").leave(out));
    }
    if let Some(filter) = filter {
        if inbox.is_none() {
            *inbox = Some(inbox::Inbox::new(filter, task.next, &env.limits, out));
        }
        let inbox = inbox.as_mut().expect("tracked page inbox");
        inbox.next = inbox.next.max(task.next);
        let handled_inbox = if handled { false } else { inbox.told(client, env.now, told, &env.limits, out) };
        task.next = task.next.max(inbox.next);
        return handled || handled_inbox;
    }
    handled
}

#[expect(
    clippy::too_many_lines,
    reason = "confirmation dispatch lists every page act, including start goal and Home's repository sheet"
)]
fn confirmation(pages: &mut Pages, env: &Env<Limits>, client: &Client, act: Act, out: &mut Queue<Request>) {
    if act == Act::Confirm && pages.deleting.is_some() {
        delete_project::confirm(pages, client, out);
        return;
    }
    if let Act::Confirm = act
        && let Some(piece) = &mut pages.piece
        && let Some(open) = &mut pages.confirm
        && open.object == jig_client::contract::ObjectKey::Task(piece.number())
        && open.act == jig_client::contract::ActKind::Cancel
    {
        if open.sent.is_none() {
            open.failed = None;
            open.sent = piece.send(task::Sending::Cancel, client, &env.limits, &mut pages.serial, out);
            if open.sent.is_none() {
                pages.confirm = None;
            }
        }
        return;
    }
    if let Act::Confirm = act
        && let Some(page) = &mut pages.task
        && let Some(open) = &pages.confirm
        && open.object == jig_client::contract::ObjectKey::Task(page.number)
        && open.act == jig_client::contract::ActKind::Cancel
    {
        if open.sent.is_some() {
            return;
        }
        let open = pages.confirm.as_mut().expect("open sheet");
        open.failed = None;
        open.sent = page.send(env, client, task::Sending::Cancel, &mut pages.serial, out);
        if open.sent.is_none() {
            pages.confirm = None;
        }
        return;
    }
    let closing = match &pages.confirm {
        Some(open) => open.act == jig_client::contract::ActKind::Cancel,
        None => false,
    };
    match act {
        Act::DeleteProject { project } => delete_project::open(pages, client, project),
        Act::Stop if pages.chat.is_some() => {
            pages.chat.as_mut().expect("open chat").act(env, client, Act::Stop, &mut pages.serial, out);
        }
        Act::Stop => {}
        Act::Close | Act::StartOver => {
            pages.deleting = None;
            let restarting = act == Act::StartOver;
            if let Some(chat) = &mut pages.chat {
                if restarting {
                    let Some(task) = chat.task(client) else { return };
                    let Some(document) = client.document(me_handle()) else { return };
                    let Some(me) = document.latest else { return };
                    let Latest::Jig(Delivery::Me(me)) = me else { return };
                    if !chats::asking(me, task.project, &task.chip.executor) {
                        return;
                    }
                }
                chat.prepare_close(client);
                if chat.closing.is_some() {
                    chat.restarting = restarting;
                    pages.confirm = Some(crate::acts::Confirm {
                        object: jig_client::contract::ObjectKey::Task(chat.task),
                        revision: None,
                        act: jig_client::contract::ActKind::Cancel,
                        again: None,
                        sent: None,
                        failed: None,
                    });
                }
            } else if !restarting {
                task_confirmation(pages, client, jig_client::contract::ActKind::Cancel);
            }
        }
        Act::DelegateFate { task, fate } => {
            if closing && let Some(chat) = &mut pages.chat {
                chat.delegate_fate(task, fate);
            }
        }
        Act::Confirm if pages.row_close_prepared() => launchpad::send_close(pages, client, out),
        Act::Confirm if closing => {
            if let Some(open) = &mut pages.confirm {
                if open.sent.is_some() {
                    return;
                }
                open.failed = None;
                open.sent = match &mut pages.chat {
                    Some(chat) => chat.close(&mut pages.serial, out),
                    None => None,
                };
                if open.sent.is_none() {
                    pages.confirm = None;
                }
            }
        }
        Act::Cancel => {
            if pages.row_close_prepared() {
                pages.row_close = None;
            }
            pages.deleting = None;
            pages.confirm = None;
            if let Some(chat) = &mut pages.chat {
                chat.closing = None;
                chat.restarting = false;
            }
        }
        act @ Act::Decide { .. } => {
            pages.deleting = None;
            crate::acts::step(pages, env, act, out);
        }
        act @ (Act::CardWords { .. } | Act::Again { .. } | Act::Confirm) => {
            crate::acts::step(pages, env, act, out);
        }
        Act::LeaveTalk
        | Act::CloseRow { .. }
        | Act::Pause
        | Act::Resume
        | Act::Amend
        | Act::AmendWords { .. }
        | Act::AmendTracked
        | Act::AmendPriority { .. }
        | Act::DiscardAmendment
        | Act::SendAmendment
        | Act::AmendAgain
        | Act::Switcher(_)
        | Act::ChatName(_)
        | Act::Decided(_)
        | Act::SetDial { .. }
        | Act::SetStatusAgent { .. }
        | Act::Terminal(_)
        | Act::Told(_)
        | Act::Remembered(_)
        | Act::Builders(_)
        | Act::Models(_)
        | Act::HandArea(_)
        | Act::LimitSettings(_)
        | Act::Needs(_)
        | Act::Tell { .. }
        | Act::TellWords { .. }
        | Act::Choice(_)
        | Act::MakeDefault
        | Act::AdoptFirst
        | Act::CopyAgain { .. }
        | Act::CopyOffered
        | Act::AddOpen { .. }
        | Act::AddChoose { .. }
        | Act::AddWrite { .. }
        | Act::AddClose
        | Act::AddSubmit
        | Act::DefaultName { .. }
        | Act::OpenProject { .. }
        | Act::OpenDashboard { .. }
        | Act::Project { .. }
        | Act::Accounts(_)
        | Act::ConnectModel(_)
        | Act::SignOut
        | Act::AskLine { .. }
        | Act::AskWith { .. }
        | Act::ChatWith { .. }
        | Act::ChatWords { .. }
        | Act::AskQuestion(_)
        | Act::StartChat
        | Act::StartCopyChat
        | Act::AcceptOffer { .. }
        | Act::Attach
        | Act::Detach { .. }
        | Act::Download { .. }
        | Act::Attend { .. }
        | Act::WaysEdit { .. }
        | Act::Home(_)
        | Act::SkipToBegin
        | Act::OpenNewChatSheet { .. }
        | Act::CloseNewChatSheet
        | Act::Playground
        | Act::RetryPlayground
        | Act::Suggest { .. }
        | Act::Mode { .. }
        | Act::ShowSection { .. }
        | Act::ChangeProposal { .. }
        | Act::MessageWords { .. }
        | Act::AddDraft
        | Act::UploadFiles
        | Act::Send
        | Act::Older
        | Act::Newer
        | Act::Latest
        | Act::ShowProcess { .. }
        | Act::GoalsFilter { .. }
        | Act::MoreGoals
        | Act::ShowEarlierWork { .. }
        | Act::MoreEndedWork { .. }
        | Act::MoreWaits
        | Act::RefreshWaits
        | Act::TasksEarlier
        | Act::TasksRaw
        | Act::ChatFilter { .. }
        | Act::ClosedChats
        | Act::StepNeed { .. }
        | Act::Filter { .. }
        | Act::OpenResult { .. }
        | Act::ToggleWorkRow { .. }
        | Act::Go { .. } => unreachable!("only deciding acts routed here"),
    }
}

fn task_confirmation(pages: &mut Pages, client: &Client, act: jig_client::contract::ActKind) {
    let task = if let Some(piece) = &pages.piece {
        if !piece.offers(accounts::current_me(client)).close {
            return;
        }
        piece.document()
    } else if let Some(page) = &pages.task {
        page.document(client)
    } else {
        None
    };
    if let Some(task) = task
        && chat::allowed(task, act)
    {
        pages.confirm = Some(crate::acts::Confirm {
            object: jig_client::contract::ObjectKey::Task(task.chip.task),
            revision: None,
            act,
            again: None,
            sent: None,
            failed: None,
        });
    }
}

// The separate filters and browser Home Progress still use goal, milestone and chat facts.
fn work_lists_project(address: &Address, launchpad: bool) -> Option<u32> {
    if let Address::Goals { project, .. } = address {
        Some(*project)
    } else if let Address::Home { project } = address
        && !launchpad
    {
        Some(*project)
    } else {
        None
    }
}

fn piece_project(address: &Address, launchpad: bool) -> Option<u32> {
    if let Address::WorkOverview { project } | Address::Changes { project } = address {
        Some(*project)
    } else if let Address::Home { project } = address
        && !launchpad
    {
        Some(*project)
    } else {
        None
    }
}

fn ways_project(address: &Address, launchpad: bool) -> Option<u32> {
    if let Address::Ask { project } | Address::Settings { project } = address {
        Some(*project)
    } else {
        piece_project(address, launchpad)
    }
}

fn leave_project_ways(pages: &mut Pages, out: &mut Queue<Request>) {
    if let Some(mut page) = pages.project_ways.take() {
        page.leave(out);
    }
}

fn milestones_project(address: &Address) -> Option<u32> {
    if let Address::Home { project } | Address::WorkOverview { project } | Address::Goals { project, .. } = address {
        Some(*project)
    } else {
        None
    }
}

fn address_project(address: &Address) -> Option<u32> {
    if let Address::Adopt { .. } = address { None } else { address.project() }
}

fn choose_project(pages: &mut Pages, client: &Client, project: u32) {
    if let Some(me) = pages.me(client) {
        for row in &me.projects {
            if row.project == project {
                if pages.project != Some(project) {
                    pages.switcher.close();
                }
                pages.project = Some(project);
                break;
            }
        }
    }
}

/// Select the running playground only once its membership has arrived (temper/docs/design/client/forge/family.md, 7).
#[must_use]
pub fn select_playground(pages: &mut Pages, client: &Client, project: u32) -> bool {
    let Some(me) = accounts::current_me(client) else { return false };
    if !contains(me, Some(project)) {
        return false;
    }
    choose_project(pages, client, project);
    true
}

fn switcher_chosen(pages: &mut Pages, client: &Client, out: &mut Queue<Request>) {
    if let Some(project) = pages.switcher.opening {
        choose_project(pages, client, project);
        if pages.project == Some(project) {
            pages.switcher.supersede();
            out.push(Request::Show { address: Address::Home { project } });
        }
    }
}

fn redirect_chat(pages: &Pages, client: &Client, out: &mut Queue<Request>) {
    if let Some(task) = &pages.task
        && let Some(address) = task.chat(client, pages.me(client))
    {
        out.push(Request::Show { address });
    }
}

// The resumed hello confirms me again; only a change to the live document needs a redraw on Home.
fn me_needs_redraw(pages: &mut Pages, client: &Client) -> bool {
    let Some(jig_client::Document {
        state: jig_client::State::Live, latest: Some(Latest::Jig(Delivery::Me(me))), ..
    }) = client.document(me_handle())
    else {
        pages.live_me_digest = None;
        return true;
    };
    let digest = Some(skein_lib::state_digest(me.as_ref()));
    let previous = core::mem::replace(&mut pages.live_me_digest, digest);
    if let Address::Home { .. } = pages.address { digest != previous } else { true }
}

fn me_changed(pages: &mut Pages, client: &Client, out: &mut Queue<Request>) {
    if let Some(me) = accounts::current_me(client) {
        let parked = if let Some(pending) = &pages.accounts.request.pending
            && let Some(held) = client.pending(pending.key)
        {
            held.party != me.party.number
        } else {
            false
        };
        if (pages.party.is_some() && pages.party != Some(me.party.number)) || parked {
            pages.accounts.leave(out);
            pages.builders.leave(out);
            pages.members = None;
            pages.remembered = None;
            pages.told_open = false;
            pages.told.close(out);
            pages.roles.leave(out);
            pages.team.leave(out);
            if let Some(mut page) = pages.connect_model.take() {
                page.leave();
            }
            pages.accounts = accounts::Accounts::default();
            pages.accounts_watching = true;
            out.push(Request::Client(jig_client::Event::Unwatch { handle: accounts::handle() }));
            out.push(Request::Client(jig_client::Event::Watch {
                handle: accounts::handle(),
                subject: Watchable::Jig(Subject::Accounts),
            }));
        }
        if pages.party.is_some() && pages.party != Some(me.party.number) {
            leave_piece(pages, out);
            work::expand::leave(pages, out);
            leave_work_roots(pages, out);
            leave_project_ways(pages, out);
            launchpad::Kept::reset_status_reader(pages, out);
            if let Some(home) = &mut pages.home {
                home.reset_status_reader(true, out);
            }
        }
        if pages.party != Some(me.party.number) {
            pages.seen = 0;
            pages.seeing = None;
            pages.choice = choice::Draft::default();
            pages.switcher = switcher::Switcher::default();
            pages.chat_name = None;
            pages.models = models::Models::new();
        }
        pages.party = Some(me.party.number);
        if connect_model::open(&pages.address) {
            if pages.connect_model.is_none() {
                pages.connect_model = Some(Box::new(connect_model::ConnectModel::default()));
            }
            let page = pages.connect_model.as_mut().expect("open flow has state");
            if page.holder == jig_client::contract::AskAccountHolder::Deployment
                && me.deployment_role != Some(jig_client::contract::HeldRole::Owner)
            {
                page.request.clear_key();
                page.holder = jig_client::contract::AskAccountHolder::Own;
            }
        }
    }
    project_changed(pages, client);
}

pub fn project_changed(pages: &mut Pages, client: &Client) {
    if let Some(me) = pages.me(client)
        && !contains(me, pages.project)
    {
        pages.switcher.close();
        pages.project = match me.projects.get(0) {
            Some(row) => Some(row.project),
            None => None,
        };
    }
    if let Some(project) = address_project(&pages.address) {
        choose_project(pages, client, project);
    }
}
// jig ends every pending read at a credential boundary and replays none
// (jig's `client/domain/client/README.md`, 6): a page that has read nothing yet asks
// once more when a successful sign-in has ended its first read.
fn awaits_first_read(thread: &jig_client::thread::Thread) -> bool {
    thread.loaded == 0
        && thread.lines.rows.is_empty()
        && match &thread.reading {
            Some(jig_client::thread::Reading::Latest { known }) => *known == 0,
            Some(jig_client::thread::Reading::Older | jig_client::thread::Reading::Newer) | None => false,
        }
}

fn link_changed(pages: &mut Pages, limits: &Limits, link: Link, out: &mut Queue<Request>) {
    if let Some(page) = &mut pages.task_detail {
        page.link(link, out);
    }
    match link {
        Link::SignedOut | Link::OutOfDate => {
            lone_delegates::leave(pages, out);
            pages.kept_chats.clear();
            if let Some(chat) = &mut pages.chat {
                chat.discard_on_leave();
            }
            pages.chat_sheet = None;
            leave_piece(pages, out);
            work::expand::leave(pages, out);
            leave_work_roots(pages, out);
            leave_project_ways(pages, out);
            launchpad::Kept::discard(pages, out);
            leave_task_detail(pages, out);
            if let Some(home) = &mut pages.home {
                home.pause_looks();
                home.reset_status_reader(false, out);
            }
            pages.live_me_digest = None;
            if let Some(page) = &mut pages.waits {
                page.reset(out);
            }
            if let Some(page) = &mut pages.tasks {
                page.reset(out);
            }
            pages.listing = None;
            pages.notes.clear();
            pages.has_goals.leave(out);
            if pages.watching {
                out.push(Request::Client(jig_client::Event::Unwatch { handle: me_handle() }));
                pages.watching = false;
            }
            if pages.accounts_watching {
                pages.accounts_watching = false;
                out.push(Request::Client(jig_client::Event::Unwatch { handle: accounts::handle() }));
            }
            pages.accounts.leave(out);
            pages.builders.leave(out);
            pages.members = None;
            pages.remembered = None;
            pages.told_open = false;
            pages.told.close(out);
            pages.roles.leave(out);
            pages.team.leave(out);
            if let Some(mut page) = pages.connect_model.take() {
                page.leave();
            }
            pages.accounts = accounts::Accounts::default();
            leave_project_needs(pages, out);
            if pages.on_launchpad()
                && let Some(inbox) = pages.inbox.take()
            {
                pages.next = pages.next.max(inbox.leave(out));
            }
            pages.needs.configure(false, limits, out);
            pages.needs = needs::Session::default();
            pages.was_on = None;
            pages.tell_words = Box::default();
            pages.tell = tell::Store::new();
            pages.tell_said = 0;
            team::hand::leave(pages, out);
            pages.overturns = decided::Overturns::new();
            pages.dial_writes = how::DialWrites::new();
            pages.status_agent_writes = status_agent::Writes::new();
            if let Some(home) = &mut pages.home {
                home.status_agent.leave(out);
            }
            pages.choice = choice::Draft::default();
            pages.switcher = switcher::Switcher::default();
            pages.chat_name = None;
            pages.models = models::Models::new();
            pages.party = None;
            pages.project = None;
            pages.seen = 0;
            pages.seeing = None;
        }
        Link::Starting | Link::Live | Link::Offline => {
            if !pages.watching {
                pages.watching = true;
                out.push(Request::Client(jig_client::Event::Watch {
                    handle: me_handle(),
                    subject: Watchable::Jig(Subject::Me),
                }));
            }
        }
    }
}

fn start_chat(pages: &mut Pages, env: &Env<Limits>, client: &Client, out: &mut Queue<Request>) {
    let me = pages.me(client);
    if let Some(chats) = &mut pages.chats {
        if let Address::Ask { project } | Address::Home { project } = pages.address {
            chats.ask_chat(me, project, None, &pages.choice, accounts::document(client), &mut pages.serial, out);
        } else if pages.address == Address::NewChat
            && let (Some(me), Some(project)) = (me, pages.project)
        {
            chats.start_copy(
                &env.limits,
                me,
                project,
                &pages.choice,
                accounts::document(client),
                &mut pages.serial,
                out,
            );
        }
    }
}

fn start_copy_chat(pages: &mut Pages, env: &Env<Limits>, client: &Client, out: &mut Queue<Request>) {
    let Address::Home { project } = pages.address else { return };
    if !pages.launchpad {
        return;
    }
    let Some(me) = pages.me(client) else { return };
    if let Some(chats) = &mut pages.chats {
        chats.start_copy(&env.limits, me, project, &pages.choice, accounts::document(client), &mut pages.serial, out);
    }
}

fn ask_question(pages: &mut Pages, client: &Client, question: chats::Question, out: &mut Queue<Request>) {
    let Address::Ask { project } = pages.address else { return };
    let me = pages.me(client);
    if let Some(chats) = &mut pages.chats {
        chats.ask_chat(me, project, Some(question), &pages.choice, accounts::document(client), &mut pages.serial, out);
    }
}

fn returned(pages: &mut Pages, client: &Client, out: &mut Queue<Request>) {
    let Some(page) = &mut pages.connect_model else { return };
    if !page.request.returned()
        || accounts::document(client).is_none()
        || page.request.sign_in_state(client) != accounts::SignInState::Unknown
    {
        return;
    }
    match &mut pages.address {
        Address::ConnectModel { way: Some(way) } | Address::Welcome { step: crate::Step::Model { way: Some(way) } } => {
            way.source = None;
        }
        Address::AllHome
        | Address::Inbox { .. }
        | Address::InboxDetail { .. }
        | Address::Chats { .. }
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
        | Address::Chat { .. }
        | Address::Talk { .. }
        | Address::Task { .. }
        | Address::Work { .. }
        | Address::Goals { .. }
        | Address::Waits { .. }
        | Address::Tasks { .. }
        | Address::Home { .. }
        | Address::WorkOverview { .. }
        | Address::Changes { .. }
        | Address::Team { .. }
        | Address::Settings { .. }
        | Address::Models { .. }
        | Address::Builders { .. }
        | Address::Role { .. }
        | Address::Rule { .. }
        | Address::Repositories { .. }
        | Address::Ask { .. }
        | Address::Tell { .. }
        | Address::Adopt { .. } => return,
    }
    page.request.return_from(None);
    pages.shown = pages.shown.checked_add(1).expect("pages shown fits");
    out.push(Request::Replace { address: pages.address.clone() });
}

fn configure_piece(pages: &mut Pages, client: &Client, out: &mut Queue<Request>) {
    let Address::Work { task } = pages.address else { return };
    if client.link().state == Link::SignedOut || client.link().state == Link::OutOfDate {
        return;
    }
    if pages.piece.is_none() {
        pages.piece = Some(Box::new(work::piece::Piece::open(task, &mut pages.next, out)));
    }
    if let Some(piece) = pages.piece()
        && let Some(document) = piece.document()
    {
        choose_project(pages, client, document.project);
    }
}

fn leave_piece(pages: &mut Pages, out: &mut Queue<Request>) {
    if let Some(piece) = pages.piece.take() {
        piece.leave(out);
        pages.confirm = None;
    }
}

fn leave_conversations(
    pages: &mut Pages,
    client: &Client,
    row: Option<kept::Row>,
    limits: crate::limits::KeptChats,
    out: &mut Queue<Request>,
) {
    leave_piece(pages, out);
    if let Some(chat) = pages.chat.take() {
        pages.next = pages.next.max(chat.leave(out));
        if let Some(row) = row {
            let mut window = chat.thread.keep();
            window.cut(limits.leaving);
            pages.kept_chats.insert(chat.task, window, row, limits);
        } else if limits.ahead != 0
            && chat.closed_here()
            && let Some(task) = chat.task(client)
        {
            pages.kept_chats.closed(chat.task, task.project);
        }
    }
    if let Some(task) = pages.task.take() {
        pages.next = pages.next.max(task.leave(out));
    }
}

fn make_default(pages: &mut Pages, out: &mut Queue<Request>) {
    if pages.address != (Address::Welcome { step: crate::Step::Ready })
        || pages.default_project.making.is_some()
        || pages.default_project.project.is_some()
    {
        return;
    }
    if !pages.welcome_ready {
        return;
    }
    let offered = welcome::offered(pages.welcome_first(), pages.welcome_copies());
    let Ok(asked) = jig_client::contract::Text::new(pages.default_project.asked(&offered).into(), project_name_bytes())
    else {
        return;
    };
    if asked.bytes().is_empty() {
        pages.default_project.unnamed = true;
        return;
    }
    pages.serial = pages.serial.checked_add(1).expect("pages keys fit");
    let key = jig_client::Key { asker: Owner::Pages.asker(), number: pages.serial };
    let state = &mut pages.default_project;
    state.unnamed = false;
    state.attempt = state.attempt.checked_add(1).expect("welcome attempts fit");
    state.making = Some(key);
    state.ended = None;
    state.project = None;
    let number = skein_lib::Decimal::of(state.attempt);
    let mut name = skein_lib::Writer::new(16_usize.checked_add(number.as_bytes().len()).expect("welcome name fits"));
    name.put(b"welcome-default-").expect("measured welcome name");
    name.put(number.as_bytes()).expect("measured welcome number");
    let name = name.finish();
    out.push(Request::Client(jig_client::Event::Send {
        key,
        name: Some(crate::key::named(crate::key::TOOLS, &crate::key::Name::new(&name).expect("welcome name fits"))),
        request: jig_client::Ask::Jig(Box::new(jig_client::contract::Ask::MakeProject { name: asked, policy: 1 })),
    }));
}
fn default_told(pages: &mut Pages, env: &Env<Limits>, client: &Client, told: &Told, out: &mut Queue<Request>) -> bool {
    let Some(key) = pages.default_project.making else { return false };
    let outcome = match told {
        Told::Answered { key: answered, outcome } if *answered == key => outcome,
        Told::Pending { key: pending } if *pending == key => {
            match client.pending(key) {
                Some(pending) if pending.progress == jig_client::Progress::Unknown => {}
                Some(_) | None => return true,
            }
            &jig_client::Outcome::Unknown
        }
        Told::Link { .. }
        | Told::Pending { .. }
        | Told::Answered { .. }
        | Told::Kept { .. }
        | Told::Dropped { .. }
        | Told::Changed { .. }
        | Told::Text { .. }
        | Told::Ended { .. }
        | Told::Page { .. } => return false,
    };
    let offered = welcome::offered(pages.welcome_first(), pages.welcome_copies());
    pages.default_project.making = None;
    match outcome {
        jig_client::Outcome::Answered(jig_client::Answered::Jig(jig_client::contract::Answer::Done(
            jig_client::contract::Outcome::Document(jig_client::contract::DocumentOutcome::ProjectMade { project }),
        ))) => pages.default_project.project = Some(*project),
        jig_client::Outcome::Answered(jig_client::Answered::Jig(jig_client::contract::Answer::Refused {
            refusal,
            ..
        })) => {
            if *refusal == jig_client::contract::Refusal::NameTaken
                && let Some(me) = pages.me(client)
            {
                for row in &me.projects {
                    if row.name.bytes().eq_ignore_ascii_case(pages.default_project.asked(&offered)) {
                        pages.default_project.project = Some(row.project);
                        break;
                    }
                }
            }
            if pages.default_project.project.is_none() {
                pages.default_project.ended = Some(welcome::Ended::Refused(refusal.clone()));
            }
        }
        jig_client::Outcome::Answered(
            jig_client::Answered::Family(_) | jig_client::Answered::Jig(jig_client::contract::Answer::Done(_)),
        )
        | jig_client::Outcome::NotKept
        | jig_client::Outcome::Unknown
        | jig_client::Outcome::Limit
        | jig_client::Outcome::Unconfirmed
        | jig_client::Outcome::Held
        | jig_client::Outcome::Unsent
        | jig_client::Outcome::Full { .. }
        | jig_client::Outcome::Lost => pages.default_project.ended = Some(welcome::Ended::Unknown),
    }
    if let Some(project) = pages.default_project.project {
        default_chosen(pages, client, out);
        adopt(pages, env, project, out);
        if let Some(copies) = pages.welcome_copies.clone() {
            copy_all(pages, env, client, project, &copies, out);
        }
    }
    true
}
fn default_chosen(pages: &mut Pages, client: &Client, out: &mut Queue<Request>) {
    if let Some(project) = pages.default_project.project {
        choose_project(pages, client, project);
        if pages.project == Some(project) {
            pages.default_project.project = None;
            out.push(Request::Show { address: Address::Home { project } });
        }
    }
}

/// The shared forges watch supplies Ready and Home (client/pages/README.md).
/// Copy actions use the held rows; `forges_too_large` reports refusals to the parts that draw them.
fn copy_rows(env: &Env<Limits>, client: &Client) -> crate::forge::forges::State {
    use crate::forge::forges;
    match client.document(forges::handle()) {
        Some(document) if document.state != jig_client::State::Ended => match document.latest {
            Some(Latest::Family(record)) => match forges::rows(record, &env.limits.forge) {
                Some(rows) => forges::State::Rows(rows),
                None => forges::State::Ended,
            },
            Some(Latest::Jig(_)) | None => forges::State::Unknown,
        },
        Some(_) | None => forges::State::Unknown,
    }
}
/// Home makes repositories into the project under its own keys (client/pages/README.md).
fn add_submit(pages: &mut Pages, env: &Env<Limits>, client: &Client, out: &mut Queue<Request>) {
    use crate::forge;
    let Address::Home { project } = pages.address else { return };
    let Some(forge) = home::add_forge(&copy_rows(env, client), None) else { return };
    let Some(home) = &mut pages.home else { return };
    let Some(sheet) = &mut home.add else { return };
    if sheet.out.is_some() {
        return;
    }
    let requests = match sheet.requests(forge, project) {
        Ok(requests) => requests,
        Err(refused) => {
            sheet.refused = Some(refused);
            return;
        }
    };
    sheet.refused = None;
    for ask in &requests {
        let Some(request) = forge::make_repository(ask, &env.limits.forge) else { return };
        pages.serial = pages.serial.checked_add(1).expect("pages keys fit");
        let key = jig_client::Key { asker: Owner::Pages.asker(), number: pages.serial };
        let number = skein_lib::Decimal::of(pages.serial);
        let label = skein_lib::bytes::concat(&[b"home-add-", number.as_bytes()]);
        let name = crate::key::named(crate::key::TOOLS, &crate::key::Name::new(&label).expect("home add key fits"));
        home.add.as_mut().expect("sheet is open").out = Some(key);
        home.keep_copy(key);
        out.push(Request::Client(jig_client::Event::Send { key, name: Some(name), request }));
    }
}

/// Ready and Home ask copies under the same keys (client/pages/README.md).
fn copy_all(
    pages: &mut Pages,
    env: &Env<Limits>,
    client: &Client,
    project: u32,
    copies: &crate::forge::making::Copies,
    out: &mut Queue<Request>,
) {
    use crate::forge::{self, listed, making};
    use temper_client_protocol_wire::v1 as w;
    let rows = copy_rows(env, client);
    let home = match listed::held(&rows, None, project) {
        listed::Held::None => true,
        listed::Held::Unknown | listed::Held::One { .. } | listed::Held::Several { .. } => false,
    };
    let mut number = 0_u64;
    for address in &copies.addresses {
        number = number.checked_add(1).expect("copy places fit");
        let mut asked = false;
        for row in &listed::rows(&rows, None) {
            if row.number == copies.forge {
                asked = making::asked(row, address);
            }
        }
        if asked {
            continue;
        }
        let Some((org, name)) = making::target(address) else { continue };
        let Ok(into) = ({
            let value = w::MakeInto { project, home: home && number == 1 };
            match value.encode(&w::CEILINGS) {
                Ok(_) => Ok(value),
                Err(problem) => Err(problem),
            }
        }) else {
            continue;
        };
        let Ok(ask) = making::ask(copies.forge, &org, &name, Some(address), Some(into)) else { continue };
        let Some(request) = forge::make_repository(&ask, &env.limits.forge) else { continue };
        pages.serial = pages.serial.checked_add(1).expect("pages keys fit");
        let key = jig_client::Key { asker: Owner::Pages.asker(), number: pages.serial };
        if let Some(home) = &mut pages.home {
            home.keep_copy(key);
        }
        out.push(Request::Client(jig_client::Event::Send { key, name: Some(forge::copy_key(number)), request }));
    }
}

/// A failed row keeps the source and adoption the person asked (client/pages/README.md, Home).
fn copy_again(
    pages: &mut Pages,
    env: &Env<Limits>,
    client: &Client,
    org: &[u8],
    name: &[u8],
    out: &mut Queue<Request>,
) {
    use crate::forge::{self, making};
    use temper_client_protocol_wire::v1 as w;
    let Address::Home { project } = pages.address else { return };
    let Some(home) = &pages.home else { return };
    if home.copying() {
        return;
    }
    for row in &forge::listed::rows(&copy_rows(env, client), None) {
        for making in &row.makings {
            if making.org.as_ref() != org || making.name.as_ref() != name {
                continue;
            }
            let Some(into) = &making.into else { continue };
            if into.project != project {
                continue;
            }
            match &making.state {
                w::MakingState::Failed(_) => {}
                w::MakingState::Waiting
                | w::MakingState::Making
                | w::MakingState::Made(_)
                | w::MakingState::Adopting(_) => continue,
            }
            let from = match &making.from {
                w::MakeFrom::Copy(copy) => Some(copy.address.as_ref()),
                w::MakeFrom::Empty => None,
            };
            let Ok(ask) = making::ask(row.number, org, name, from, Some(into.clone())) else { return };
            let Some(request) = forge::make_repository(&ask, &env.limits.forge) else { return };
            pages.serial = pages.serial.checked_add(1).expect("pages keys fit");
            let key = jig_client::Key { asker: Owner::Pages.asker(), number: pages.serial };
            let number = skein_lib::Decimal::of(pages.serial);
            let label = skein_lib::bytes::concat(&[b"home-copy-again-", number.as_bytes()]);
            let name = crate::key::named(crate::key::TOOLS, &crate::key::Name::new(&label).expect("copy key fits"));
            pages.home.as_mut().expect("Home is open").keep_copy(key);
            out.push(Request::Client(jig_client::Event::Send { key, name: Some(name), request }));
            return;
        }
    }
}

/// Ready and Home share the ctl adoption (temper/docs/design/client/pages/README.md).
fn adopt(pages: &mut Pages, env: &Env<Limits>, project: u32, out: &mut Queue<Request>) {
    use crate::forge;
    let Some(first) = pages.welcome_first.clone() else { return };
    let attempt = if let Some(previous) = &pages.adopting {
        if previous.out.is_some() {
            return;
        }
        match &previous.ended {
            Some(welcome::AdoptionEnded::Refused(_)) => previous.attempt.checked_add(1).expect("adoption attempts fit"),
            Some(welcome::AdoptionEnded::Unknown) | None => previous.attempt,
        }
    } else {
        0
    };
    let adoption = forge::Adoption {
        project,
        forge: first.forge,
        owner: first.org.clone(),
        name: first.name.clone(),
        prefix: b"temper/".as_slice().into(),
        role: forge::Role::Owned,
        home: true,
        landing: b"main".as_slice().into(),
        ci: true,
        checks: Box::default(),
    };
    let Some(request) = forge::ask(&adoption, &env.limits.forge) else { return };
    pages.serial = pages.serial.checked_add(1).expect("pages keys fit");
    let key = jig_client::Key { asker: Owner::Pages.asker(), number: pages.serial };
    let name = if attempt == 0 {
        forge::first_repository_key(first.forge, false)
    } else {
        forge::first_repository_again_key(first.forge, attempt)
    };
    out.push(Request::Client(jig_client::Event::Send { key, name: Some(name), request }));
    pages.adopting = Some(welcome::Adopting { project, first, out: Some(key), attempt, ended: None });
}
fn adoption_told(pages: &mut Pages, env: &Env<Limits>, client: &Client, told: &Told) -> bool {
    use crate::forge;
    let Some(adopting) = &mut pages.adopting else { return false };
    let Some(key) = adopting.out else { return false };
    let outcome = match told {
        Told::Answered { key: answered, outcome } if *answered == key => outcome,
        Told::Pending { key: pending } if *pending == key => {
            match client.pending(key) {
                Some(pending) if pending.progress == jig_client::Progress::Unknown => {}
                Some(_) | None => return true,
            }
            &jig_client::Outcome::Unknown
        }
        Told::Link { .. }
        | Told::Pending { .. }
        | Told::Answered { .. }
        | Told::Kept { .. }
        | Told::Dropped { .. }
        | Told::Changed { .. }
        | Told::Text { .. }
        | Told::Ended { .. }
        | Told::Page { .. } => return false,
    };
    let answer = match outcome {
        jig_client::Outcome::Answered(answered) => {
            forge::answer(&env.limits, answered).unwrap_or(forge::Answer::Unknown)
        }
        jig_client::Outcome::Unknown
        | jig_client::Outcome::Limit
        | jig_client::Outcome::Held
        | jig_client::Outcome::NotKept
        | jig_client::Outcome::Unsent
        | jig_client::Outcome::Full { .. }
        | jig_client::Outcome::Lost
        | jig_client::Outcome::Unconfirmed => forge::Answer::Unknown,
    };
    adopting.out = None;
    adopting.ended = match answer {
        forge::Answer::Adopted(_) => None,
        forge::Answer::Unknown => Some(welcome::AdoptionEnded::Unknown),
        refused @ (forge::Answer::CoreRefused(_)
        | forge::Answer::ForgeRefused(_)
        | forge::Answer::EntranceRefused(_)) => Some(welcome::AdoptionEnded::Refused(refused)),
    };
    true
}

/// Settings replaces its connection page with the live row; welcome owns its steps.
pub fn forge_progress(root: &mut dyn Routing, env: &Env<Limits>) {
    let Address::ConnectForge { forge } = root.pages().address() else { return };
    let Some(number) = crate::forge::connect::following(*forge, root.forge()) else { return };
    forge_ended(root, env, number);
}

/// A GitHub way's watch replaces a connection page even when the way stopped.
pub fn forge_ended(root: &mut dyn Routing, env: &Env<Limits>, number: u16) {
    let Address::ConnectForge { .. } = root.pages().address() else { return };
    root.event(env, Event::Went { address: Address::Forges });
    root.pages_mut().forges_opened = Some(number);
    root.request(env, Request::Replace { address: Address::Forges });
}

fn leave_across(pages: &mut Pages, out: &mut Queue<Request>) {
    pages.projects.leave(out);
    if let Some(mut reads) = pages.all_home.take() {
        reads.leave(out);
    }
    if let Some(mut reads) = pages.needs_decided.take() {
        reads.leave(out);
    }
}
fn configure_across(pages: &mut Pages, env: &Env<Limits>, client: &Client, out: &mut Queue<Request>) {
    let reads = match pages.all_home.take() {
        Some(reads) => Some(reads),
        None => pages.needs_decided.take(),
    };
    let Some(mut reads) = reads else { return };
    if let Some(inbox) = &pages.inbox {
        pages.next = pages.next.max(inbox.next);
    }
    let mut next = pages.next;
    let own = if let Address::Home { project } = pages.address { Some(project) } else { None };
    reads.configure(
        pages.me(client),
        own,
        pages.address == Address::AllHome && !pages.launchpad,
        &mut next,
        env.limits.forge,
        out,
    );
    pages.next = next;
    if let Some(inbox) = &mut pages.inbox {
        inbox.next = pages.next;
    }
    if pages.address == Address::AllHome || pages.home.is_some() {
        pages.all_home = Some(reads);
    } else {
        pages.needs_decided = Some(reads);
    }
}
