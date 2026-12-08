//! Home's facts, watches and looks (temper/docs/design/client/pages/home.md, 1.1;
//! temper/docs/design/client/pages/home-decisions.md, 1, On Home;
//! temper/docs/design/client/pages/home-status-agent.md, 1).
pub mod dashboard;
mod progress;
pub use progress::{
    PROGRESS_ROWS, Progress, ProgressPiece, ProgressPurpose, ProgressShares, PurposeState, PurposeTally, progress,
};

use super::{Request, launchpad::StatusTab, welcome};
use crate::pages::{Root, Routing};
use crate::{forge, owner::Owner};
use alloc::boxed::Box;
use forge::dismissed::{self, PersonFact};
use jig_client::{Client, Handle, Key, Latest, Told, contract as c};
use skein_lib::{Duration, Env, List, Queue, Time, Wall, bytes, earliest};
use temper_client_protocol_wire::v1::Record;
use temper_client_protocol_wire::{source, v1 as w};

/// The mode of a project's Home for this entry (temper/docs/design/client/pages/home.md, 1.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Brief,
    Dashboard,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Choose(Mode),
    Refresh,
}

const LOOK_INTERVAL: Duration = Duration::from_secs(10 * 60);

#[derive(Debug)]
#[expect(clippy::partial_pub_fields, reason = "settings is a public read; request state belongs to this page")]
pub struct Home {
    pub settings: Handle,
    project: u32,
    pub(super) launchpad: bool,
    pub(super) status_tab: Option<StatusTab>,
    pub(super) dial: Option<super::how::DialWatch>,
    pub(super) status_agent: super::status_agent::Read,
    status: StatusWatch,
    dashboard: Option<dashboard::Reads>,
    document: Option<Box<w::ProjectStatus>>,
    sitting: Option<Sitting>,
    selection: ModeSelection,
    read: Option<ReadMark>,
    refresh: Option<Refresh>,
    attention: List<Key>,
    pub(super) look: Look,
    look_at: Option<Time>,
    pub add: Option<AddSheet>,
    skip: Option<Key>,
    skipped: bool,
    skip_refused: bool,
    copies: List<Key>,
}
#[derive(Debug, PartialEq, Eq)]
enum StatusWatch {
    Waiting,
    Watching(Handle),
    Ended,
}
/// The sitting's counters at entry or Refresh.
#[derive(Debug)]
struct Sitting {
    previous: Option<u64>,
    seen: u64,
    seen_main: u64,
}
/// A Refresh takes a different sitting until an off delivery restores the first one.
#[derive(Debug)]
struct Refresh {
    sitting: Sitting,
    pending_from: Option<u64>,
}
/// A Dashboard link selects a mode for this entry even without a status document.
#[derive(Debug)]
enum ModeSelection {
    FromStatus(Mode),
    Explicit(Mode),
    /// A delivery switched this entry to Dashboard until one says the agent is on again.
    AgentOff,
}
#[derive(Clone, Copy, Debug)]
struct ReadMark {
    at: u64,
    main: u64,
}
#[derive(Debug)]
pub(super) enum Look {
    NotSent,
    ToBegin,
    Out(Key),
    Answered,
}
impl Home {
    pub(super) fn new(project: u32, launchpad: bool) -> Self {
        Self {
            add: None,
            settings: forge::ways::handle(),
            project,
            launchpad,
            status_tab: None,
            dial: None,
            status_agent: super::status_agent::Read::new(),
            status: StatusWatch::Waiting,
            dashboard: None,
            document: None,
            sitting: None,
            selection: ModeSelection::FromStatus(Mode::Brief),
            read: None,
            refresh: None,
            attention: List::uncapped(),
            look: Look::NotSent,
            look_at: None,
            skip: None,
            skipped: false,
            skip_refused: false,
            copies: List::uncapped(),
        }
    }
    pub(super) const fn pause_looks(&mut self) {
        self.look_at = None;
    }
    pub(super) fn hide_status_tab(&mut self) {
        if let Some(tab) = &mut self.status_tab {
            tab.shown = false;
        }
        self.pause_looks();
    }
    pub(super) fn configure(
        &mut self,
        client: &Client,
        next: &mut u64,
        env: &Env<crate::Limits>,
        out: &mut Queue<Request>,
    ) {
        let limits = &env.limits;
        if !self.launchpad || self.status_tab.is_some() {
            self.watch_status(next, limits.forge, out);
        }
        if let Some(tab) = &mut self.status_tab {
            tab.configure(self.project, client, next, env, out);
        }
        if !self.launchpad {
            self.watch_dashboard(next, out);
        }
    }
    pub(super) fn reset_status_reader(&mut self, keep_shown: bool, out: &mut Queue<Request>) {
        if let Some(tab) = self.status_tab.take() {
            self.pause_looks();
            let shown = tab.shown;
            tab.leave(out);
            if keep_shown && shown {
                self.status_tab = Some(StatusTab::new());
            }
        }
        if let StatusWatch::Watching(handle) = self.status {
            out.push(Request::Client(jig_client::Event::Unwatch { handle }));
        }
        self.status = StatusWatch::Waiting;
        self.document = None;
        self.sitting = None;
        self.read = None;
        self.refresh = None;
    }

    pub(super) fn watch_status(&mut self, next: &mut u64, limits: forge::Limits, out: &mut Queue<Request>) {
        if self.status != StatusWatch::Waiting {
            return;
        }
        self.status = if let Some(subject) = forge::status::watch(self.project, &limits) {
            let handle = Handle { asker: Owner::Pages.asker(), number: *next };
            *next = next.checked_add(1).expect("page handles fit");
            out.push(Request::Client(jig_client::Event::Watch { handle, subject }));
            StatusWatch::Watching(handle)
        } else {
            StatusWatch::Ended
        };
    }
    fn watch_dashboard(&mut self, next: &mut u64, out: &mut Queue<Request>) {
        if self.dashboard.is_none() {
            self.dashboard = Some(dashboard::Reads::open(self.project, next, out));
        }
    }
    pub(super) fn leave(&mut self, out: &mut Queue<Request>) {
        self.status_agent.leave(out);
        if let Some(tab) = self.status_tab.take() {
            tab.leave(out);
        }
        if let Some(dial) = self.dial.take() {
            dial.leave(out);
        }
        if let Some(reads) = &self.dashboard {
            reads.leave(out);
        }
        if let StatusWatch::Watching(handle) = self.status {
            out.push(Request::Client(jig_client::Event::Unwatch { handle }));
        }
    }
    pub(super) fn skip(&mut self, project: u32, limits: forge::Limits, serial: &mut u64, out: &mut Queue<Request>) {
        if self.skip.is_some() {
            return;
        }
        let Some(request) = dismissed::ask(PersonFact::ToBegin { project }, &limits) else { return };
        *serial = serial.checked_add(1).expect("page keys fit");
        let key = Key { asker: Owner::Pages.asker(), number: *serial };
        self.skip = Some(key);
        self.skip_refused = false;
        out.push(Request::Client(jig_client::Event::Send { key, name: None, request }));
    }
    pub(super) fn open_dashboard(&mut self) {
        match self.selection {
            ModeSelection::FromStatus(_) | ModeSelection::Explicit(_) => {
                self.selection = ModeSelection::Explicit(Mode::Dashboard);
            }
            ModeSelection::AgentOff => {}
        }
    }

    fn choose_mode(&mut self, mode: Mode) {
        match self.selection {
            ModeSelection::Explicit(_) => self.selection = ModeSelection::Explicit(mode),
            ModeSelection::FromStatus(_)
                if self.sitting.is_some() && (mode == Mode::Brief || self.document.is_some()) =>
            {
                self.selection = ModeSelection::FromStatus(mode);
            }
            ModeSelection::FromStatus(_) | ModeSelection::AgentOff => {}
        }
    }

    pub(super) fn act(&mut self, act: Act, env: &Env<crate::Limits>, serial: &mut u64, out: &mut Queue<Request>) {
        match self.selection {
            ModeSelection::AgentOff => return,
            ModeSelection::FromStatus(_) | ModeSelection::Explicit(_) => {}
        }
        let wire_act = match act {
            Act::Choose(Mode::Brief) => {
                self.choose_mode(Mode::Brief);
                return;
            }
            Act::Choose(Mode::Dashboard) => w::LookAct::Read,
            Act::Refresh => w::LookAct::Refresh,
        };
        let Some(request) = forge::status::ask_act(self.project, wire_act, &env.limits.forge) else { return };
        match act {
            Act::Choose(Mode::Dashboard) => {
                if let Some(document) = &self.document
                    && self.sitting.is_some()
                {
                    self.read = Some(ReadMark { at: env.wall.as_nanos(), main: document.main });
                }
                self.choose_mode(Mode::Dashboard);
            }
            Act::Choose(Mode::Brief) => return,
            Act::Refresh => {
                if self.refreshing_from().is_some() {
                    return;
                }
                let Status::Shown(document) = self.shown_status() else { return };
                let Some(read) = document.read else { return };
                let Some(brief) = fresh_brief(&document) else { return };
                if self.mode() != Mode::Brief || document.read <= document.previous || document.main <= brief.main {
                    return;
                }
                self.choose_mode(Mode::Brief);
                self.refresh = Some(Refresh {
                    sitting: Sitting { previous: Some(read), seen: document.seen, seen_main: document.read_main },
                    pending_from: Some(brief.at),
                });
            }
        }
        *serial = serial.checked_add(1).expect("page keys fit");
        let key = Key { asker: Owner::Pages.asker(), number: *serial };
        self.attention.push(key).expect("admitted Home acts fit");
        out.push(Request::Client(jig_client::Event::Send { key, name: None, request }));
    }

    pub(super) fn told(
        &mut self,
        told: &Told,
        client: &Client,
        limits: forge::Limits,
        now: Time,
        out: &mut Queue<Request>,
    ) -> bool {
        if self.status_agent.told(self.project, limits, told) {
            return true;
        }
        match told {
            Told::Answered { key, outcome } => {
                for index in 0..self.attention.len() {
                    if self.attention.get(index) == Some(key) {
                        self.attention.swap_remove(index).expect("held Home act key");
                        return true;
                    }
                }
                for index in 0..self.copies.len() {
                    if self.copies.get(index) == Some(key) {
                        self.copies.swap_remove(index).expect("held copy key");
                        if let Some(sheet) = &mut self.add
                            && sheet.out.is_some()
                        {
                            if let Err(refused) = add_answer(outcome, limits) {
                                sheet.refused = Some(refused);
                            }
                            if self.copies.is_empty() {
                                sheet.out = None;
                                if sheet.refused.is_none() {
                                    self.add = None;
                                }
                            }
                        }
                        return true;
                    }
                }
            }
            Told::Pending { key } => {
                if self.attention.as_slice().contains(key) {
                    return true;
                }
                for held in &self.copies {
                    if held == key {
                        return true;
                    }
                }
            }
            Told::Changed { .. }
            | Told::Ended { .. }
            | Told::Link { .. }
            | Told::Kept { .. }
            | Told::Dropped { .. }
            | Told::Text { .. }
            | Told::Page { .. } => {}
        }
        match told {
            Told::Changed { handle } if self.status_handle() == Some(*handle) => {
                self.receive_status(client.document(*handle), limits);
                true
            }
            Told::Ended { handle, .. } if self.status_handle() == Some(*handle) => {
                out.push(Request::Client(jig_client::Event::Unwatch { handle: *handle }));
                self.status = StatusWatch::Ended;
                self.document = None;
                true
            }
            Told::Pending { key } if self.looking(*key) => true,
            Told::Answered { key, outcome } if self.looking(*key) => {
                match forge::status::answer(outcome, limits) {
                    forge::status::Answer::Looked | forge::status::Answer::Unknown | forge::status::Answer::Refused => {
                        self.look = Look::Answered;
                    }
                }
                true
            }
            Told::Changed { handle } | Told::Ended { handle, .. } => {
                *handle == self.settings
                    || super::how::DialWatch::holds(self.dial.as_ref(), *handle)
                    || self.dashboard_told(told, client, now, out)
            }
            Told::Pending { key } if Some(*key) == self.skip => true,
            Told::Answered { key, outcome } if Some(*key) == self.skip => {
                self.skip = None;
                match dismissed::answer(outcome, limits) {
                    dismissed::Answer::Dismissed => self.skipped = true,
                    dismissed::Answer::Unknown => {}
                    dismissed::Answer::Refused => self.skip_refused = true,
                }
                true
            }
            Told::Link { .. }
            | Told::Pending { .. }
            | Told::Answered { .. }
            | Told::Kept { .. }
            | Told::Dropped { .. }
            | Told::Page { .. }
            | Told::Text { .. } => false,
        }
    }
    fn dashboard_told(&mut self, told: &Told, client: &Client, now: Time, out: &mut Queue<Request>) -> bool {
        match &mut self.dashboard {
            Some(reads) => reads.told(told, client, now, out),
            None => false,
        }
    }
    fn looking(&self, key: Key) -> bool {
        match self.look {
            Look::Out(ours) => ours == key,
            Look::NotSent | Look::ToBegin | Look::Answered => false,
        }
    }
    fn receive_status(&mut self, document: Option<jig_client::Document<'_>>, limits: forge::Limits) {
        self.document = match document {
            Some(document) if document.too_large.is_some() => return,
            Some(document) if document.state != jig_client::State::Ended => match document.latest {
                Some(Latest::Family(record)) => match forge::status::document(record, limits) {
                    Some(document) if document.project == self.project => Some(Box::new(document)),
                    Some(_) | None => None,
                },
                Some(Latest::Jig(_)) | None => None,
            },
            Some(_) | None => None,
        };
        self.status_delivered();
    }
    fn status_delivered(&mut self) {
        let Some(document) = &self.document else { return };
        let first = self.sitting.is_none();
        if first {
            self.sitting =
                Some(Sitting { previous: document.previous, seen: document.seen, seen_main: document.seen_main });
        }
        if document.status_agent {
            match self.selection {
                ModeSelection::AgentOff => self.selection = ModeSelection::FromStatus(Mode::Dashboard),
                ModeSelection::FromStatus(_) if first => {
                    self.selection = ModeSelection::FromStatus(entry_mode(document));
                }
                ModeSelection::FromStatus(_) | ModeSelection::Explicit(_) => {}
            }
        } else {
            self.selection = ModeSelection::AgentOff;
            self.refresh = None;
        }
        if let Some(read) = self.read
            && document.read >= Some(read.at)
        {
            self.read = None;
        }
        if let Some(refresh) = &mut self.refresh
            && let Some(at) = refresh.pending_from
            && let Some(brief) = &document.brief
            && brief.at > at
        {
            refresh.pending_from = None;
        }
    }

    fn refreshing_from(&self) -> Option<u64> {
        self.refresh.as_ref()?.pending_from
    }

    #[must_use]
    pub fn mode(&self) -> Mode {
        match self.selection {
            ModeSelection::AgentOff => Mode::Dashboard,
            ModeSelection::Explicit(mode) => mode,
            ModeSelection::FromStatus(mode) if self.document.is_some() && self.sitting.is_some() => mode,
            ModeSelection::FromStatus(_) => Mode::Brief,
        }
    }

    fn shown_status(&self) -> Status {
        let (Some(document), Some(sitting)) = (&self.document, &self.sitting) else { return Status::Unknown };
        let sitting = if let Some(refresh) = &self.refresh { &refresh.sitting } else { sitting };
        let mut shown = document.clone();
        shown.previous = sitting.previous;
        shown.seen = sitting.seen;
        shown.seen_main = sitting.seen_main;
        if let Some(read) = self.read {
            shown.read = Some(read.at);
            shown.read_main = read.main;
        }
        Status::Shown(shown)
    }
    /// Home on All projects counts the current document once the look is answered.
    pub(super) fn shown_after_look(&self) -> Status {
        match self.look {
            Look::Answered => match &self.document {
                Some(document) => Status::Shown(document.clone()),
                None => Status::Unknown,
            },
            Look::NotSent | Look::ToBegin | Look::Out(_) => Status::Unknown,
        }
    }
    const fn status_handle(&self) -> Option<Handle> {
        match self.status {
            StatusWatch::Watching(handle) => Some(handle),
            StatusWatch::Waiting | StatusWatch::Ended => None,
        }
    }
    pub(super) fn status_too_large(&self, client: &Client) -> Option<jig_client::TooLarge> {
        client.document(self.status_handle()?)?.too_large
    }
    pub(super) fn copying(&self) -> bool {
        !self.copies.is_empty()
    }
    pub(super) fn keep_copy(&mut self, key: Key) {
        self.copies.push(key).expect("internal copy keys");
    }
}

fn launchpad_configured(client: &Client, project: u32) -> bool {
    let Some(document) = client.document(forge::ways::handle()) else { return false };
    if document.state == jig_client::State::Ended {
        return false;
    }
    let Some(Latest::Jig(c::Delivery::Settings(settings))) = document.latest else { return false };
    for line in &settings.settings {
        let own = match line.setting {
            c::Setting::Application { kind, scope, .. } => scope == project && kind != super::status_agent::KIND,
            c::Setting::Charter(_)
            | c::Setting::Template(_)
            | c::Setting::Policy(_)
            | c::Setting::Provider(_)
            | c::Setting::Worker(_)
            | c::Setting::Model(_)
            | c::Setting::Rules
            | c::Setting::Limits
            | c::Setting::ProjectPolicy { .. } => false,
        };
        if own && line.follows == c::SettingFollows::Change {
            return true;
        }
    }
    false
}

/// The repository sheet belongs to this Home (client/pages/README.md).
#[derive(Debug, PartialEq, Eq)]
pub struct AddSheet {
    pub start: forge::forges::Start,
    pub org: Box<[u8]>,
    pub name: Box<[u8]>,
    pub addresses: Box<[u8]>,
    pub refused: Option<AddRefused>,
    pub out: Option<Key>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddField {
    Org,
    Name,
    Addresses,
}
#[derive(Debug, PartialEq, Eq)]
pub enum AddRefused {
    Blank,
    Copies(forge::making::CopiesRefused),
    Invalid(forge::making::Refused),
    Make(w::MakeRefusal),
    Unknown,
}
impl AddSheet {
    pub(super) fn new(start: forge::forges::Start) -> Self {
        Self {
            start,
            org: b"work".as_slice().into(),
            name: b"hello".as_slice().into(),
            addresses: Box::default(),
            refused: None,
            out: None,
        }
    }
    pub(super) fn write(&mut self, field: AddField, words: Box<[u8]>, limits: forge::Limits) {
        if self.out.is_some() || words.len() > usize::try_from(limits.field_bytes).expect("field bound fits") {
            return;
        }
        match field {
            AddField::Org => self.org = words,
            AddField::Name => self.name = words,
            AddField::Addresses => self.addresses = words,
        }
        self.refused = None;
    }
    pub(super) fn requests(&self, forge: u16, project: u32) -> Result<List<w::MakeRepository>, AddRefused> {
        use forge::{forges::Start, making};
        let mut requests = List::uncapped();
        match self.start {
            Start::Empty => {
                let org = self.org.trim_ascii();
                let name = self.name.trim_ascii();
                if org.is_empty() || name.is_empty() {
                    return Err(AddRefused::Blank);
                }
                let into = w::MakeInto { project, home: true };
                let request = match making::ask(forge, org, name, None, Some(into)) {
                    Ok(request) => request,
                    Err(why) => return Err(AddRefused::Invalid(why)),
                };
                requests.push(request).expect("one empty repository");
            }
            Start::Copies => {
                let addresses = match making::parse_copies(&self.addresses) {
                    Ok(addresses) => addresses,
                    Err(why) => return Err(AddRefused::Copies(why)),
                };
                for address in &addresses {
                    let Some((org, name)) = making::target(address) else { return Err(AddRefused::Unknown) };
                    let into = w::MakeInto { project, home: requests.is_empty() };
                    let request = match making::ask(forge, &org, &name, Some(address), Some(into)) {
                        Ok(request) => request,
                        Err(why) => return Err(AddRefused::Invalid(why)),
                    };
                    requests.push(request).expect("admitted copies");
                }
            }
            Start::Sample | Start::Nothing => return Err(AddRefused::Unknown),
        }
        Ok(requests)
    }
}
fn add_answer(outcome: &jig_client::Outcome, limits: forge::Limits) -> Result<(), AddRefused> {
    use temper_client_protocol_wire as wire;
    if let jig_client::Outcome::Answered(jig_client::Answered::Family(record)) = outcome
        && record.family == wire::FORGE
        && record.version == wire::CLIENT_VERSION
        && let Some(bounds) = forge::wire_limits(&limits)
    {
        let mut reader = skein_lib::Reader::new(&record.bytes);
        if let Ok(answer) = w::Answer::decode(&bounds, &mut reader)
            && reader.is_empty()
        {
            if answer.outcome == w::Outcome::MakeKept {
                return Ok(());
            }
            if let w::Outcome::MakeRefused(refused) = &answer.outcome {
                return Err(AddRefused::Make(refused.why.clone()));
            }
        }
    }
    Err(AddRefused::Unknown)
}

/// What needs the person in this project (temper/docs/design/client/pages/README.md, Home).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Needs {
    Unknown,
    /// Every open needs row, with approvals and owner notices; `cut` where the count is incomplete.
    Count {
        count: u32,
        cut: bool,
    },
}

/// What the person's skip says (temper/docs/design/client/pages/README.md, To begin).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skip {
    /// The dismissals aren't delivered, or their watch was refused or ended.
    Unknown,
    /// The dismissals name the project, or this page's request is out or answered.
    Skipped,
    NotSkipped,
}

/// The facts Home draws (temper/docs/design/client/pages/README.md, Home).
#[derive(Debug, PartialEq, Eq)]
pub struct Facts {
    pub chat: Option<bool>,
    pub ways: Option<bool>,
    pub offered: u32,
    pub repository: Repository,
    pub mode: Mode,
    pub refreshing_from: Option<u64>,
    pub delivered: bool,
    pub skip: Skip,
    pub skip_refused: bool,
    pub status: Status,
    pub landing_queue: Result<Option<dashboard::LandingQueue>, jig_client::TooLarge>,
    pub decided: Option<super::decided::Shown>,
}
/// The status document the page can draw, if any.
#[derive(Debug, PartialEq, Eq)]
pub enum Status {
    Unknown,
    Shown(Box<w::ProjectStatus>),
    TooLarge(jig_client::TooLarge),
}
#[derive(Debug, PartialEq, Eq)]
pub enum Repository {
    Unknown,
    /// Copies being made into this project, a line each (client/pages/README.md, Home).
    Copying {
        lines: Box<[CopyLine]>,
    },
    /// The rows' copies in: their names, in the order asked.
    CopiesIn {
        names: Box<[Box<[u8]>]>,
    },
    /// The rows' copies not all asked, after a restart.
    CopyOffer {
        forge: u16,
        addresses: Box<[Box<[u8]>]>,
    },
    In {
        owner: Box<[u8]>,
        name: Box<[u8]>,
    },
    Adopting(welcome::First),
    Offer {
        first: welcome::First,
        refused: Option<forge::Answer>,
    },
    FirstEnded {
        first: welcome::First,
        refused: Option<forge::Answer>,
        recovery: Recovery,
    },
    GitHub {
        account: Option<Box<[u8]>>,
    },
    Add {
        forge: u16,
    },
    None,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recovery {
    Checking,
    First,
    Form,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CopyLine {
    pub org: Box<[u8]>,
    pub name: Box<[u8]>,
    pub state: CopyState,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CopyState {
    Running { host: Box<[u8]> },
    Making,
    Waiting,
    Adopting,
    In,
    Failed { words: Box<[u8]> },
}
pub(super) fn landed_since(document: &w::ProjectStatus) -> u64 {
    document.main.saturating_sub(document.seen_main)
}

fn entry_mode(document: &w::ProjectStatus) -> Mode {
    if document.read > document.previous
        || (document.main == document.seen_main
            && fresh_brief(document).is_none()
            && !document.writing
            && !document.brief_deferred)
    {
        Mode::Dashboard
    } else {
        Mode::Brief
    }
}

pub(super) fn fresh_brief(document: &w::ProjectStatus) -> Option<&w::StatusBrief> {
    if !document.status_agent {
        return None;
    }
    let brief = document.brief.as_ref()?;
    let written_since = match document.previous {
        Some(previous) => brief.at > previous,
        None => false,
    };
    if !brief.points.is_empty() && (brief.main > document.seen_main || written_since) { Some(brief) } else { None }
}

impl Facts {
    #[must_use]
    pub fn parts_facts(&self) -> super::parts::HomeFacts {
        super::parts::HomeFacts {
            across: false,
            brief: self.brief().is_some(),
            status_agent: self.status_agent(),
            to_begin: self.to_begin(),
            ..super::parts::HomeFacts::default()
        }
    }

    #[must_use]
    pub const fn status_agent(&self) -> bool {
        match &self.status {
            Status::Shown(document) => document.status_agent,
            Status::Unknown | Status::TooLarge(_) => false,
        }
    }

    /// Pieces of work landed since the previous sitting, zero until status is shown.
    #[must_use]
    pub fn landed_since(&self) -> u64 {
        match &self.status {
            Status::Shown(document) => landed_since(document),
            Status::Unknown | Status::TooLarge(_) => 0,
        }
    }
    /// The brief that covers new landings or was written since the previous sitting.
    #[must_use]
    pub fn brief(&self) -> Option<&w::StatusBrief> {
        match &self.status {
            Status::Shown(document) if self.refreshing_from.is_none() => fresh_brief(document),
            Status::Shown(_) | Status::Unknown | Status::TooLarge(_) => None,
        }
    }

    /// A Refresh takes effect before the status delivery says its run.
    #[must_use]
    pub fn writing(&self) -> bool {
        match &self.status {
            Status::Shown(document) => document.status_agent && (self.refreshing_from.is_some() || document.writing),
            Status::Unknown | Status::TooLarge(_) => false,
        }
    }

    /// Whether the sitting has a brief deferred by cooldown.
    #[must_use]
    pub fn brief_deferred(&self) -> bool {
        match &self.status {
            Status::Shown(document) => document.status_agent && document.brief_deferred,
            Status::Unknown | Status::TooLarge(_) => false,
        }
    }

    /// Whether the person's last run found no account to pay (temper/docs/design/client/pages/home.md, 1).
    #[must_use]
    pub fn unpaid(&self) -> bool {
        match &self.status {
            Status::Shown(document) => document.status_agent && document.unpaid,
            Status::Unknown | Status::TooLarge(_) => false,
        }
    }

    /// The latest landing into main, when the project has landed work there.
    #[must_use]
    pub fn last_landed(&self) -> Option<Wall> {
        match &self.status {
            Status::Shown(document) if document.main > 0 => match &document.last_main {
                Some(at) => Some(Wall::from_nanos(*at)),
                None => None,
            },
            Status::Shown(_) | Status::Unknown | Status::TooLarge(_) => None,
        }
    }

    #[must_use]
    pub fn to_begin(&self) -> bool {
        self.delivered && self.skip == Skip::NotSkipped && self.left() > 0
    }

    /// The steps left: step 1 counts unless its repositories are in.
    #[must_use]
    pub fn left(&self) -> u8 {
        let repository = match self.repository {
            Repository::In { .. } | Repository::CopiesIn { .. } => false,
            Repository::Unknown
            | Repository::Copying { .. }
            | Repository::CopyOffer { .. }
            | Repository::Adopting(_)
            | Repository::Offer { .. }
            | Repository::FirstEnded { .. }
            | Repository::GitHub { .. }
            | Repository::Add { .. }
            | Repository::None => true,
        };
        u8::from(repository)
            .checked_add(u8::from(self.chat != Some(true)))
            .expect("two steps fit")
            .checked_add(u8::from(self.ways != Some(true)))
            .expect("three steps fit")
    }
}
pub(super) fn entry(address: &crate::Address) -> Option<u32> {
    if let crate::Address::Home { project } | crate::Address::Ask { project } = address { Some(*project) } else { None }
}

/// The two pages that can have To begin's short rail.
pub(super) fn entry_project(pages: &super::Pages) -> Option<u32> {
    entry(pages.address())
}

/// Whether To begin shows for the rail: on Home and on Ask temper's page alone
/// (temper/docs/design/client/view-navigation.md, 1, *While To begin shows*).
#[must_use]
pub fn beginning(root: &dyn Root, project: u32, _wall: Wall) -> bool {
    entry_project(root.pages()) == Some(project) && entry_facts(root, project).to_begin()
}
#[must_use]
pub fn facts(root: &dyn Root, project: u32, wall: Wall) -> Facts {
    let mut facts = entry_facts(root, project);
    let home = if root.pages().address() == &(crate::Address::Home { project }) { root.pages().home() } else { None };
    if !facts.to_begin()
        && let Some(home) = home
    {
        facts.status = match home.status_too_large(root.client()) {
            Some(refused) => Status::TooLarge(refused),
            None => home.shown_status(),
        };
        facts.landing_queue = dashboard::read_landing_queue(root, project);
        facts.mode = home.mode();
        if home.document.is_some() {
            facts.refreshing_from = home.refreshing_from();
        }
        facts.decided = root.pages().decided(Some(project), wall);
    }
    facts
}

fn entry_facts(root: &dyn Root, project: u32) -> Facts {
    let home = if root.pages().address() == &(crate::Address::Home { project }) { root.pages().home() } else { None };
    let me = root.pages().me(root.client());
    let chats = root.pages().chats();
    let (chat, ways, steps_known) = if root.pages().launchpad {
        // The interactive launchpad keeps its own readiness rules.
        let (asking, chats_known) = match chats {
            Some(chats) => (chats.chat_counts(root.client(), me, project), chats.delivered(root.client(), project)),
            None => (false, false),
        };
        let known =
            (forge::ways::ended(root.forge()) || delivered(root.client(), forge::ways::handle())) && chats_known;
        (Some(asking || launchpad_configured(root.client(), project)), Some(true), known)
    } else {
        let chat = match (me, chats) {
            (Some(me), Some(chats)) => chats.started(root.client(), me, project),
            (Some(_) | None, Some(_) | None) => None,
        };
        let ways = project_ways_step(root, project);
        (chat, ways, chat.is_some() && ways.is_some())
    };
    let offered = match root.pages().project_ways() {
        Some(ways) if ways.project() == project => u32::try_from(ways.offered().len()).expect("offered ways fit"),
        Some(_) | None => 0,
    };
    let repository = repository(root, project);
    let delivered = steps_known
        && repository != Repository::Unknown
        && match root.forges() {
            forge::forges::State::Unknown => false,
            forge::forges::State::Rows(_) | forge::forges::State::Ended => true,
        };
    let mut skip = match root.forge().dismissed(PersonFact::ToBegin { project }) {
        Some(true) => Skip::Skipped,
        Some(false) => Skip::NotSkipped,
        None => Skip::Unknown,
    };
    let mut skip_refused = false;
    if let Some(home) = home {
        if home.skip.is_some() || home.skipped {
            skip = Skip::Skipped;
        }
        skip_refused = home.skip_refused;
    }
    Facts {
        chat,
        ways,
        offered,
        repository,
        mode: Mode::Brief,
        refreshing_from: None,
        delivered,
        skip,
        skip_refused,
        status: Status::Unknown,
        landing_queue: Ok(None),
        decided: None,
    }
}

/// To begin's ways step, independent of whether Home is held or was skipped.
#[must_use]
pub fn project_ways_step(root: &dyn Root, project: u32) -> Option<bool> {
    let forge = root.forge();
    if forge.dismissed(PersonFact::Ways { project }) == Some(true) {
        return Some(true);
    }
    let kept = if forge.settled() || forge.dismissed_too_large(root.client()).is_some() { Some(false) } else { None };
    let ways = root.pages().project_ways()?;
    if ways.project() != project {
        return None;
    }
    if ways.too_large(root.client()).is_some() {
        return None;
    }
    ways_step(project, ways.state(), kept)
}

/// To begin's ways step: either source can say done; both must be settled to say left.
/// Pass `Some(false)` for `kept` if the dismissals watch was refused or ended.
#[must_use]
pub fn ways_step(project: u32, state: &super::project_ways::State, kept: Option<bool>) -> Option<bool> {
    use super::project_ways::State;
    if kept == Some(true) {
        return Some(true);
    }
    match state {
        State::Shown(panel) if panel.project == project && (panel.writing.is_some() || panel.own_ways) => Some(true),
        State::Shown(panel) if panel.project == project => kept,
        State::Loading | State::Ended | State::Shown(_) => None,
    }
}

/// Owner and name of the home named by the new chat's repository line
/// (temper/docs/design/client/pages/chat/README.md, 2).
pub type ChatRepository = (Box<[u8]>, Box<[u8]>);

#[must_use]
pub fn chat_repository(root: &dyn Root, project: u32) -> Option<ChatRepository> {
    match repository(root, project) {
        Repository::In { owner, name } => Some((owner, name)),
        Repository::Unknown
        | Repository::Copying { .. }
        | Repository::CopiesIn { .. }
        | Repository::CopyOffer { .. }
        | Repository::Adopting(_)
        | Repository::Offer { .. }
        | Repository::FirstEnded { .. }
        | Repository::GitHub { .. }
        | Repository::Add { .. }
        | Repository::None => None,
    }
}

#[must_use]
pub fn repository(root: &dyn Root, project: u32) -> Repository {
    use forge::listed::Held;
    let mut copies = copy_repository(root.forges(), forge::connect::playground(root.forge()), project);
    if root.pages().adopting(project).is_none()
        && let Some(repository) = copies.take()
    {
        return repository;
    }
    let held = forge::listed::held(root.forges(), root.forge().playground(), project);
    match held {
        Held::One { owner, name, .. } | Held::Several { owner, name, .. } => {
            return Repository::In { owner: owner.into(), name: name.into() };
        }
        Held::None | Held::Unknown => {}
    }
    if let Some(first) = first_home(root, project, held == Held::None) {
        return first;
    }
    if let Some(copies) = copies {
        return copies;
    }
    if held == Held::Unknown {
        return match root.forges() {
            forge::forges::State::Ended => Repository::None,
            forge::forges::State::Unknown | forge::forges::State::Rows(_) => Repository::Unknown,
        };
    }
    if let Some(first) = welcome::first(root.forges()) {
        return Repository::Offer { first, refused: None };
    }
    for row in &forge::listed::rows(root.forges(), forge::connect::playground(root.forge())) {
        if row.kind == forge::forges::Kind::GitHub
            && let forge::forges::Connection::Connected { .. } = row.connection
        {
            let mut account = None;
            for installation in &row.installations {
                if !installation.stray && !installation.suspended {
                    if let Some(accepted) = &installation.account {
                        account = Some(accepted.login.clone());
                    }
                    break;
                }
            }
            return Repository::GitHub { account };
        }
    }
    match add_forge(root.forges(), forge::connect::playground(root.forge())) {
        Some(forge) => Repository::Add { forge },
        None => Repository::None,
    }
}

fn first_home(root: &dyn Root, project: u32, empty: bool) -> Option<Repository> {
    let adopting = root.pages().adopting(project)?;
    let first = &adopting.first;
    if adopting.out.is_some() {
        return Some(Repository::Adopting(first.clone()));
    }
    let refused = match &adopting.ended {
        Some(welcome::AdoptionEnded::Adopted) => {
            return Some(Repository::In { owner: first.owner.clone(), name: first.name.clone() });
        }
        Some(welcome::AdoptionEnded::Refused(answer)) => Some(answer.clone()),
        Some(welcome::AdoptionEnded::Unknown) => None,
        None => return None,
    };
    let recovery = if !adopting.checking && empty && super::first_home::listing_current(root.client()) {
        if welcome::eligible(first, root.forges()) { Recovery::First } else { Recovery::Form }
    } else {
        Recovery::Checking
    };
    if refused.is_some() && recovery == Recovery::First {
        return Some(Repository::Offer { first: first.clone(), refused });
    }
    Some(Repository::FirstEnded { first: first.clone(), refused, recovery })
}

pub(super) fn can_add(state: &forge::forges::State, project: u32) -> bool {
    if forge::listed::held(state, None, project) != forge::listed::Held::None
        || welcome::first(state).is_some()
        || copy_repository(state, None, project).is_some()
    {
        return false;
    }
    for row in &forge::listed::rows(state, None) {
        if row.kind == forge::forges::Kind::GitHub
            && let forge::forges::Connection::Connected { .. } = row.connection
        {
            return false;
        }
    }
    add_forge(state, None).is_some()
}

pub(super) fn add_forge(state: &forge::forges::State, playground: Option<u16>) -> Option<u16> {
    use forge::forges::{Connection, Kind, Mode};
    let mut found = None;
    for row in &forge::listed::rows(state, playground) {
        if row.kind == Kind::Forgejo
            && (row.mode == Mode::Owned || row.mode == Mode::Managed)
            && let Connection::Connected { .. } = row.connection
            && match found {
                Some(number) => row.number < number,
                None => true,
            }
        {
            found = Some(row.number);
        }
    }
    found
}

/// The making rows take precedence over held repositories (client/pages/README.md, Home).
fn copy_repository(state: &forge::forges::State, playground: Option<u16>, project: u32) -> Option<Repository> {
    use forge::making;
    let copies = making::copies(state, playground);
    let rows = forge::listed::rows(state, playground);
    let mut lines = List::uncapped();
    let mut names = List::uncapped();
    let mut unasked = List::uncapped();
    let mut active = false;
    if let Some(copies) = &copies {
        for row in &rows {
            if row.number != copies.forge {
                continue;
            }
            for address in &copies.addresses {
                let Some((org, name)) = making::target(address) else { continue };
                let mut found = false;
                for making in &row.makings {
                    if making::is_target(making, address) {
                        found = true;
                        if let Some(into) = &making.into
                            && into.project == project
                        {
                            active = true;
                            lines.push(copy_line(making)).expect("admitted making rows");
                        }
                        break;
                    }
                }
                if found {
                    continue;
                }
                for repository in &row.repositories {
                    if repository.owner == org && repository.name == name {
                        found = true;
                        if repository.project == project {
                            names.push(bytes::concat(&[&org, b"/", &name])).expect("admitted copies");
                            lines
                                .push(CopyLine { org: org.clone(), name: name.clone(), state: CopyState::In })
                                .expect("admitted copies");
                        }
                        break;
                    }
                }
                if !found {
                    unasked.push(address.clone()).expect("admitted copy addresses");
                    lines.push(CopyLine { org, name, state: CopyState::Waiting }).expect("admitted copies");
                }
            }
        }
    }
    let mut held_are_copies = true;
    for row in &rows {
        for making in &row.makings {
            let Some(into) = &making.into else { continue };
            if into.project != project {
                continue;
            }
            let mut intended = false;
            if let Some(copies) = &copies
                && copies.forge == row.number
            {
                for address in &copies.addresses {
                    intended |= making::is_target(making, address);
                }
            }
            if !intended {
                active = true;
                lines.push(copy_line(making)).expect("admitted making rows");
            }
        }
        for repository in &row.repositories {
            if repository.project != project {
                continue;
            }
            let mut intended = false;
            if let Some(copies) = &copies
                && copies.forge == row.number
            {
                for address in &copies.addresses {
                    if let Some((org, name)) = making::target(address) {
                        intended |= repository.owner == org && repository.name == name;
                    }
                }
            }
            held_are_copies &= intended;
        }
    }
    if active {
        return Some(Repository::Copying { lines: lines.into_boxed() });
    }
    if !unasked.is_empty()
        && let Some(copies) = copies
    {
        return Some(Repository::CopyOffer { forge: copies.forge, addresses: unasked.into_boxed() });
    }
    if held_are_copies && !names.is_empty() {
        return Some(Repository::CopiesIn { names: names.into_boxed() });
    }
    None
}
fn copy_line(making: &forge::making::Making) -> CopyLine {
    let state = match &making.state {
        w::MakingState::Waiting => match making.from {
            w::MakeFrom::Empty => CopyState::Making,
            w::MakeFrom::Copy(_) => CopyState::Waiting,
        },
        w::MakingState::Making => {
            let host = match &making.from {
                w::MakeFrom::Copy(copy) => match source::parse(&copy.address) {
                    Ok(source) => source.host.into(),
                    Err(_) => b"?".as_slice().into(),
                },
                w::MakeFrom::Empty => {
                    return CopyLine { org: making.org.clone(), name: making.name.clone(), state: CopyState::Making };
                }
            };
            CopyState::Running { host }
        }
        w::MakingState::Made(_) | w::MakingState::Adopting(_) => CopyState::Adopting,
        w::MakingState::Failed(_) => CopyState::Failed { words: forge::making::phrase(making) },
    };
    CopyLine { org: making.org.clone(), name: making.name.clone(), state }
}

pub(super) fn delivered(client: &Client, handle: Handle) -> bool {
    match client.document(handle) {
        Some(document) => document.state == jig_client::State::Ended || document.latest.is_some(),
        None => false,
    }
}

/// Reconcile the current Home after its page or forge facts change, including the launchpad's visible Status tab.
pub fn look(root: &mut dyn Routing, env: &Env<crate::Limits>) {
    super::lone_delegates::configure_home(root, env);
    super::all_home::look(root, env);
    if let crate::Address::Home { project } = *root.pages().address()
        && !root.pages().work_rows.is_empty()
        && beginning(root, project, env.wall)
    {
        let mut requests = Queue::uncapped();
        super::work::expand::leave(root.pages_mut(), &mut requests);
        for _index in 0..requests.len() {
            root.request(env, requests.pop().expect("one request per queued release"));
        }
    }
    project_look(root, env);
}

/// The tab's visibility is independent of the page's entry and its kept sitting.
pub fn visibility(root: &mut dyn Routing, env: &Env<crate::Limits>, shown: bool) {
    let pages = root.pages_mut();
    let hidden = !shown;
    if pages.hidden == hidden {
        return;
    }
    pages.hidden = hidden;
    if shown {
        project_look(root, env);
    } else if let Some(home) = &mut pages.home {
        home.pause_looks();
    }
}

pub(super) fn next_deadline(pages: &super::Pages) -> Option<Time> {
    if let crate::Address::Home { .. } = pages.address {
        let home = pages.home.as_ref()?;
        let expiry = match &home.dashboard {
            Some(reads) => reads.next_deadline(),
            None => None,
        };
        earliest(home.look_at, expiry)
    } else {
        None
    }
}

/// Fire the open project's deadlines, not any of the across-project entry looks.
pub fn fire(root: &mut dyn Routing, env: &Env<crate::Limits>) {
    let pages = root.pages_mut();
    if let crate::Address::Home { .. } = pages.address
        && let Some(home) = &mut pages.home
    {
        if let Some(reads) = &mut home.dashboard
            && reads.fire(env.now)
        {
            pages.shown = pages.shown.checked_add(1).expect("pages shown fits");
        }
        if let Some(at) = home.look_at
            && at <= env.now
        {
            home.pause_looks();
            project_look(root, env);
        }
    }
}

/// A recurring look owns no drawing. Consume its notices before the page
/// dispatch treats a pending request as a change to the visible cards.
pub(super) fn quiet_look_told(pages: &mut super::Pages, told: &Told) -> bool {
    match told {
        Told::Pending { key } => pages.quiet_looks.contains(key),
        Told::Answered { key, .. } => pages.quiet_looks.remove(key),
        Told::Kept { .. }
        | Told::Dropped { .. }
        | Told::Link { .. }
        | Told::Changed { .. }
        | Told::Ended { .. }
        | Told::Text { .. }
        | Told::Page { .. } => false,
    }
}

fn project_look(root: &mut dyn Routing, env: &Env<crate::Limits>) {
    if root.pages().hidden {
        return;
    }
    match root.client().link().state {
        jig_client::Link::SignedOut | jig_client::Link::OutOfDate => return,
        jig_client::Link::Starting | jig_client::Link::Live | jig_client::Link::Offline => {}
    }
    let project = match root.pages().address() {
        crate::Address::Home { project } => *project,
        crate::Address::NewChat
        | crate::Address::AllHome
        | crate::Address::Inbox { .. }
        | crate::Address::InboxDetail { .. }
        | crate::Address::Chats { .. }
        | crate::Address::Told
        | crate::Address::Remembered
        | crate::Address::Members
        | crate::Address::Limits
        | crate::Address::Accounts
        | crate::Address::Forges
        | crate::Address::ConnectForge { .. }
        | crate::Address::ConnectModel { .. }
        | crate::Address::Welcome { .. }
        | crate::Address::Chat { .. }
        | crate::Address::Talk { .. }
        | crate::Address::Task { .. }
        | crate::Address::Work { .. }
        | crate::Address::WorkOverview { .. }
        | crate::Address::Changes { .. }
        | crate::Address::Team { .. }
        | crate::Address::Settings { .. }
        | crate::Address::Repositories { .. }
        | crate::Address::Models { .. }
        | crate::Address::Builders { .. }
        | crate::Address::Role { .. }
        | crate::Address::Rule { .. }
        | crate::Address::Goals { .. }
        | crate::Address::Waits { .. }
        | crate::Address::Tasks { .. }
        | crate::Address::Ask { .. }
        | crate::Address::Tell { .. }
        | crate::Address::Adopt { .. } => return,
    };
    let Some(home) = root.pages().home.as_ref() else { return };
    // Only the launchpad's drawn Status tab counts as a look, and only with delivered status.
    if home.look_at.is_some() {
        return;
    }
    if home.launchpad {
        let Some(tab) = &home.status_tab else { return };
        if !tab.shown || home.document.is_none() {
            return;
        }
    }
    let entry = match home.look {
        Look::NotSent | Look::ToBegin => true,
        Look::Out(_) | Look::Answered => false,
    };
    let facts = facts(&*root, project, env.wall);
    let to_begin = facts.to_begin();
    // Browser Home waits for its facts and dismissals; the Status tab has already shown its status.
    let ready = home.launchpad || (facts.delivered && root.forge().settled());
    let pages = root.pages_mut();
    let home = pages.home.as_mut().expect("Home is open");
    if entry {
        home.look = if to_begin { Look::ToBegin } else { Look::NotSent };
    }
    if !ready || to_begin {
        return;
    }
    let Some(request) = forge::status::ask(project, &env.limits.forge) else { return };
    pages.serial = pages.serial.checked_add(1).expect("page keys fit");
    let key = Key { asker: Owner::Pages.asker(), number: pages.serial };
    // Only the entry's answer belongs to page state; subsequent requests just keep the sitting.
    if entry {
        home.look = Look::Out(key);
    } else {
        pages.quiet_looks.insert(key).expect("look keys held by the client");
    }
    home.look_at = Some(env.now.saturating_add(LOOK_INTERVAL));
    root.request(env, Request::Client(jig_client::Event::Send { key, name: None, request }));
}
