//! Kept forge records and their setup (temper/docs/design/client/forge/deployment.md; temper/docs/design/client/pages/README.md).
use super::making::Making;
use super::{family, wire_limits};
use alloc::boxed::Box;
use jig_client::{Answered, Ask, Family, Watchable, contract as c};
use temper_client_protocol_wire::v1::Record;
use temper_client_protocol_wire::{self as wire, v1 as w};
/// The longest setup reason rendered with one replacement per invalid byte.
pub const FAILURE_BYTES: u32 = wire::SET_UP_WHY_BYTES.checked_mul(3).expect("reason text fits");
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailedStep {
    Fetch,
    Prepare,
    Run,
    Connect,
}

/// The wire bounds the session's forge rows.
pub use w::{FullKind, FullTable};
pub type Document = (Box<[Row]>, bool, Box<[FullTable]>, u32);
pub const ROWS: u32 = wire::FORGES;
pub const INSTALLATIONS: u32 = wire::INSTALLATIONS;
/// The client twin of the forge's restart state (domain/forge/catching-up.md, 5).
pub use w::CatchingUp;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Forgejo,
    GitHub,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Connected,
    Managed,
    Owned,
    Fake,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Fetch,
    Prepare,
    Run,
    Source,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binary {
    Forgejo,
    Runner,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fetched {
    pub binary: Binary,
    pub done: u64,
    pub total: Option<u64>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offer {
    NotOffered,
    NotUnderTheBox,
    Offered,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Connection {
    NotConnected,
    NotSetUp,
    SettingUp { step: Option<Step> },
    SetUpFailed { why: Box<[u8]>, at: Option<FailedStep> },
    Connecting,
    Connected { id: u64, login: Box<[u8]> },
    Stopped { reason: Box<[u8]> },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CreateStep {
    Admin,
    Org,
    Repository,
    File,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirstState {
    Making,
    Made { id: u64 },
    Failed { step: CreateStep },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupStage {
    Admin,
    Bot,
    Token,
    Org,
    Repository,
    File,
    App,
    Installation,
    State,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdminStop {
    NotAdmin,
    Refused { status: u16, stage: SetupStage },
    Unmarked,
    Other,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct First {
    pub playground: bool,
    pub sample: bool,
    pub org: Box<[u8]>,
    pub repository: Box<[u8]>,
    pub state: FirstState,
    pub label: Box<[u8]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub id: u64,
    pub login: Box<[u8]>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installation {
    pub id: u64,
    pub account: Option<Account>,
    pub suspended: bool,
    pub stray: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppWay {
    Manifest,
    Pasted,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Adoption {
    pub owner: Box<[u8]>,
    pub name: Box<[u8]>,
    pub project: u32,
    pub landing: Option<Box<[u8]>>,
}
/// Public owned-forge versions and first-password file path (client/forge/deployment.md).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Owned {
    pub forgejo: Box<[u8]>,
    pub runner: Option<Box<[u8]>>,
    pub password: Box<[u8]>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub catching_up: Option<CatchingUp>,
    pub makings: Box<[Making]>,
    pub read_only: bool,
    pub number: u16,
    /// The host in repository resource names, including an explicit port.
    pub host: Box<[u8]>,
    pub kind: Kind,
    pub mode: Mode,
    pub connection: Connection,
    /// Only at Fetch, with a positive total no smaller than done when known.
    pub fetched: Option<Fetched>,
    pub offer: Offer,
    pub first: Option<First>,
    pub starts_with: StartsWith,
    pub installations: Box<[Installation]>,
    pub installation_revision: u64,
    pub ended: Option<Box<[u8]>>,
    pub app: Option<AppWay>,
    pub web: Option<Box<[u8]>>,
    pub repositories: Box<[Adoption]>,
    pub owned: Option<Owned>,
    pub admin: bool,
    pub ended_stop: Option<AdminStop>,
}
/// What the forge starts with (temper/docs/design/protocol/setup/owned-repositories.md, 1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartsWith {
    Repository,
    Copies { addresses: Box<[Box<[u8]>]> },
    Nothing,
}
/// The setup request's first-repository choice (temper/docs/design/client/forge/records.md).
pub use wire::v1::SetUpFirst;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetUpOutcome {
    SettingUp,
    Refused(SetUpRefusal),
    Unknown,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetUpRefusal {
    NotOffered,
    NotUnderTheBox,
    Busy,
    Invalid,
    Full(ForgeFull),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ForgeFull {
    pub table: ForgeTable,
    pub figure: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForgeTable {
    Forges,
    SetupRuns,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SetUpAnswer {
    Outcome(SetUpOutcome),
    EntranceRefused(c::EntranceRefusal),
}
#[must_use]
pub fn watch(limits: &super::Limits) -> Option<Watchable> {
    let limits = wire_limits(limits)?;
    let watching = w::Watching { watch: w::Watch::Forges };
    Some(Watchable::Family {
        scope: c::Scope::Deployment,
        window: c::Window { rows: 0, after: None },
        record: Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes: watching.encode(&limits).ok()? },
    })
}
#[must_use]
pub fn ask(forge: u16, org: Box<[u8]>, repository: Box<[u8]>, playground: bool, limits: &super::Limits) -> Option<Ask> {
    let bounds = wire_limits(limits)?;
    let forge = w::Making::Kept(w::Kept { forge });
    ask_target(forge, empty(org, repository, playground, false, &bounds)?, &bounds)
}
fn empty(
    org: Box<[u8]>,
    repository: Box<[u8]>,
    playground: bool,
    sample: bool,
    bounds: &w::Limits,
) -> Option<SetUpFirst> {
    let first = w::FirstEmpty { org, repository, playground, sample };
    first.measure(bounds).ok()?;
    Some(SetUpFirst::Empty(first))
}
fn ask_target(forge: w::Making, first: SetUpFirst, bounds: &w::Limits) -> Option<Ask> {
    let value = w::SetUp { forge, first };
    request(w::Request::SetUp(value), bounds)
}
#[must_use]
pub fn answer(answer: &Answered, limits: &super::Limits) -> Option<SetUpAnswer> {
    match answer {
        Answered::Family(record) => Some(SetUpAnswer::Outcome(family::set_up_answer(record, &wire_limits(limits)?)?)),
        Answered::Jig(c::Answer::Refused { refusal, .. }) => {
            Some(SetUpAnswer::EntranceRefused(c::EntranceRefusal::new(refusal.clone()).ok()?))
        }
        Answered::Jig(c::Answer::Done(_)) => None,
    }
}
/// Invalid documents are refused by the watch's owner, which unwatches its handle.
#[must_use]
pub fn rows(record: &Family, limits: &super::Limits) -> Option<Box<[Row]>> {
    let (rows, _, _, _) = decoded(record, *limits)?;
    Some(rows)
}

#[must_use]
pub fn decoded(record: &Family, limits: super::Limits) -> Option<Document> {
    if record.family != wire::FORGE || record.version != wire::CLIENT_VERSION {
        return None;
    }
    family::forges_document(&record.bytes, &wire_limits(&limits)?)
}

/// The session keeps an ended watch until the next sign-in (client/forge/records.md).
#[derive(Debug)]
pub enum State {
    Unknown,
    Rows(Box<[Row]>),
    Ended,
}
/// What a repository sheet starts with (client/pages/welcome.md, 1; client/pages/home.md, 1).
/// The welcome offers the sample, copies or nothing; Home offers empty or copies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    Empty,
    Sample,
    Copies,
    Nothing,
}
/// The set up's editable fields (client/forge/deployment.md).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupField {
    Organization,
    Repository,
}
impl SetupField {
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Organization => 0,
            Self::Repository => 1,
        }
    }
}
#[derive(Debug)]
pub struct Draft {
    pub removal: Option<Removal>,
    pub making: Option<New>,
    pub fields: [Box<[u8]>; 2],
    pub written: [u64; 2],
    pub checked: bool,
    pub start: Start,
    pub copies: Box<[u8]>,
    pub copies_written: u64,
    pub copies_refused: Option<super::making::CopiesRefused>,
}
impl Draft {
    pub(crate) fn new() -> Self {
        Self {
            removal: None,
            making: None,
            fields: [Box::from(b"work".as_slice()), Box::from(b"hello".as_slice())],
            written: [0; 2],
            checked: false,
            start: Start::Sample,
            copies: Box::from(b"".as_slice()),
            copies_written: 0,
            copies_refused: None,
        }
    }
    #[must_use]
    pub fn required(&self, field: SetupField) -> bool {
        self.checked && self.text(field).is_empty()
    }
    #[must_use]
    pub fn text(&self, field: SetupField) -> &[u8] {
        self.fields.get(field.index()).expect("two setup fields")
    }
    #[must_use]
    pub fn written(&self, field: SetupField) -> u64 {
        *self.written.get(field.index()).expect("two setup fields")
    }
}
pub(crate) fn write(side: &mut super::Side, limits: super::Limits, field: SetupField, text: Box<[u8]>) {
    if text.len() > usize::try_from(limits.field_bytes).expect("field bytes fit") {
        return;
    }
    let draft = &mut side.setup_form;
    let index = field.index();
    *draft.fields.get_mut(index).expect("two setup fields") = text;
    let written = draft.written.get_mut(index).expect("two setup fields");
    *written = written.checked_add(1).expect("written count fits");
    draft.checked = false;
    if let Some(last) = &mut side.set_up {
        last.answer = None;
    }
    side.changed();
}
/// The sheet's addresses to copy, kept as typed: no copy is made yet.
pub(crate) fn write_copies(side: &mut super::Side, limits: super::Limits, text: Box<[u8]>) {
    if text.len() > usize::try_from(limits.field_bytes).expect("field bytes fit") {
        return;
    }
    let draft = &mut side.setup_form;
    draft.copies = text;
    draft.copies_refused = None;
    draft.copies_written = draft.copies_written.checked_add(1).expect("written count fits");
    side.changed();
}
/// New records are identified from the watch, after the entrance answers.
#[derive(Debug)]
pub struct New {
    pub kind: Kind,
    pub mode: Mode,
    pub seen: Box<[u16]>,
    pub accepted: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemovalEffect {
    OwnedDirectory,
    ManagedBotAndHooksStay,
    GitHubAppStays,
    Playground,
}
/// Where a removed unfinished forge returns (client/pages/README.md, The flows' paths).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StartOverEnd {
    Welcome,
    Forges,
}
#[derive(Debug)]
pub struct Removal {
    pub forge: u16,
    pub kind: Kind,
    pub mode: Mode,
    pub effect: RemovalEffect,
    pub request: Option<skein_lib::Token>,
    pub outcome: Option<jig_client::Outcome>,
    pub start_over: Option<StartOverEnd>,
}
/// Actions whose words and confirmation are rendered by the view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    SetUpOwned,
    Start(Start),
    RunOwned,
    GitHub,
    Managed { place: Managed },
    Connected { place: Managed },
    PlaceWrite { field: super::admin::PlaceField, text: Box<[u8]> },
    ConnectManaged,
    ConnectTokens,
    OpenReplace { forge: u16 },
    CloseReplace { forge: u16 },
    Replace { forge: u16 },
    Remove { forge: u16 },
    ConfirmRemove,
    CancelRemove,
    StartOver { forge: u16, end: StartOverEnd },
    GoOn { forge: u16 },
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Managed {
    pub host: Box<[u8]>,
    pub port: u16,
    pub tls: Option<Box<[u8]>>,
    pub git: Box<[u8]>,
    pub web: Option<Box<[u8]>>,
}
impl Managed {
    #[must_use]
    pub fn valid(&self) -> bool {
        !self.host.is_empty() && self.port != 0
    }
}
fn run_owned(side: &mut super::Side, limits: super::Limits, out: &mut skein_lib::Queue<super::Request>) {
    if !can_make(side) || !can_set_up(side) || side.playground_running() {
        return;
    }
    let Some(bounds) = wire_limits(&limits) else { return };
    let draft = &mut side.setup_form;
    draft.copies_refused = None;
    let first = match draft.start {
        Start::Empty => {
            let org = draft.text(SetupField::Organization).trim_ascii();
            let repository = draft.text(SetupField::Repository).trim_ascii();
            if org.is_empty() || repository.is_empty() {
                draft.checked = true;
                side.changed();
                return;
            }
            let Some(first) = empty(Box::from(org), Box::from(repository), false, false, &bounds) else { return };
            first
        }
        Start::Sample => {
            let Some(first) =
                empty(Box::from(b"work".as_slice()), Box::from(b"hello".as_slice()), false, true, &bounds)
            else {
                return;
            };
            first
        }
        Start::Copies => {
            let addresses = match super::making::parse_copies(&draft.copies) {
                Ok(addresses) => addresses,
                Err(why) => {
                    draft.copies_refused = Some(why);
                    side.changed();
                    return;
                }
            };
            let Ok(copies) = ({
                let value = w::CopyAddresses { addresses };
                match value.encode(&bounds) {
                    Ok(_) => Ok(value),
                    Err(problem) => Err(problem),
                }
            }) else {
                return;
            };
            SetUpFirst::Copies(copies)
        }
        Start::Nothing => SetUpFirst::Nothing,
    };
    new_record(side, Kind::Forgejo, Mode::Owned);
    send_setup(side, limits, 0, SetupValues { first }, out);
}
pub(crate) fn act(side: &mut super::Side, limits: super::Limits, act: Act, out: &mut skein_lib::Queue<super::Request>) {
    match act {
        Act::SetUpOwned => {
            if !can_make(side) || !can_set_up(side) || side.playground_running() {
                return;
            }
            new_record(side, Kind::Forgejo, Mode::Owned);
            set_up(side, limits, 0, out);
        }
        Act::Start(start) => {
            side.setup_form.start = start;
            side.setup_form.copies_refused = None;
            side.changed();
        }
        Act::RunOwned => run_owned(side, limits, out),

        Act::GitHub => {
            if !can_make(side)
                || side.party.is_none()
                || side.playground_running()
                || side.served == super::Served::OutOfDate
            {
                return;
            }
            if let Some(pending) = &side.app
                && pending.answer.is_none()
            {
                return;
            }
            new_record(side, Kind::GitHub, Mode::Connected);
            super::github::manifest(side, limits, 0, out);
        }
        Act::Managed { place } => super::admin::send_new(side, limits, place, out),
        Act::Connected { place } => super::tokens::send_new(side, limits, place, out),
        Act::PlaceWrite { field, text } => super::admin::place_write(side, limits, field, text),
        Act::ConnectManaged => super::admin::connect_managed(side, limits, out),
        Act::OpenReplace { forge } => super::replace::open(side, forge),
        Act::CloseReplace { forge } => super::replace::close(side, forge),
        Act::Replace { forge } => super::replace::send(side, limits, forge, out),
        Act::ConnectTokens => super::tokens::connect_new(side, limits, out),
        Act::Remove { forge } => remove(side, forge),
        Act::ConfirmRemove => confirm_remove(side, limits, out),
        Act::CancelRemove => {
            if let Some(removal) = &side.setup_form.removal
                && removal.request.is_some()
            {
                return;
            }
            side.setup_form.removal = None;
            side.changed();
        }
        Act::StartOver { forge, end } => start_over(side, limits, forge, end, out),
        Act::GoOn { forge } => {
            let Some(row) = super::connect::row(forge, &side.forges, super::connect::playground(side)) else { return };
            if row.kind != Kind::GitHub {
                return;
            }
            match row.app {
                Some(AppWay::Manifest) => super::github::manifest(side, limits, forge, out),
                Some(AppWay::Pasted) => super::github::send(side, limits, forge, true, out),
                None => {}
            }
        }
    }
}
pub(crate) fn can_make(side: &super::Side) -> bool {
    let Some(new) = &side.setup_form.making else { return true };
    if new.accepted {
        return false;
    }
    if let Some(last) = &side.set_up
        && last.forge.is_none()
        && last.progress.is_some()
    {
        return false;
    }
    if let Some(pending) = &side.admin
        && pending.forge == 0
        && pending.answer.is_none()
    {
        return false;
    }
    if let Some(pending) = &side.app
        && pending.forge == 0
        && pending.answer.is_none()
    {
        return false;
    }
    !super::tokens::busy(side)
}
pub(crate) fn new_record(side: &mut super::Side, kind: Kind, mode: Mode) {
    let mut seen = skein_lib::List::with_capacity(ROWS);
    if let State::Rows(rows) = &side.forges {
        for row in rows {
            seen.push(row.number).expect("bounded rows");
        }
    }
    side.setup_form.making = Some(New { kind, mode, seen: seen.into_boxed(), accepted: false });
}
pub(crate) fn bind_new(side: &mut super::Side, out: &mut skein_lib::Queue<super::Request>) {
    let Some(making) = &side.setup_form.making else { return };
    if !making.accepted {
        return;
    }
    let State::Rows(rows) = &side.forges else { return };
    for row in rows {
        if row.kind == making.kind && row.mode == making.mode && !making.seen.contains(&row.number) {
            if let Some(last) = &mut side.set_up
                && last.forge.is_none()
            {
                last.forge = Some(row.number);
            }
            if let Some(pending) = &mut side.admin
                && pending.forge == 0
                && making.kind == Kind::Forgejo
            {
                pending.forge = row.number;
            }
            if let Some(pending) = &mut side.tokens
                && pending.forge == 0
                && making.kind == Kind::Forgejo
                && making.mode == Mode::Connected
            {
                pending.forge = row.number;
            }
            if let Some(pending) = &mut side.app
                && pending.forge == 0
                && making.kind == Kind::GitHub
            {
                pending.forge = row.number;
            }
            side.setup_form.making = None;
            out.push(super::Request::ConnectForge { forge: row.number });
            return;
        }
    }
}
#[must_use]
pub(crate) fn making(side: &super::Side, forge: u16, _bounds: &w::Limits, place: Option<Managed>) -> Option<w::Making> {
    if forge == 0
        && let Some(new) = &side.setup_form.making
    {
        let ask = match (new.kind, new.mode) {
            (Kind::GitHub, Mode::Connected | Mode::Managed | Mode::Owned | Mode::Fake) => w::ForgeAsk::Github,
            (Kind::Forgejo, Mode::Owned) => w::ForgeAsk::Owned,
            (Kind::Forgejo, Mode::Connected) => {
                let Managed { host, port, tls, git, web } = place?;
                w::ForgeAsk::Connected(w::ManagedForge { host, port, tls, git, web, git_program: None })
            }
            (Kind::Forgejo, Mode::Managed | Mode::Fake) => return None,
        };
        return Some(w::Making::New(w::NewForge { forge: ask }));
    }
    Some(w::Making::Kept(w::Kept { forge }))
}
/// Collect the confirmation's facts without sending a request.
pub fn remove(side: &mut super::Side, forge: u16) {
    if side.party.is_none() || side.served == super::Served::OutOfDate {
        return;
    }
    if let Some(last) = &side.setup_form.removal
        && last.request.is_some()
        && last.outcome.is_none()
    {
        return;
    }
    let State::Rows(rows) = &side.forges else { return };
    for row in rows {
        if row.number != forge {
            continue;
        }
        let effect = match (row.kind, row.mode) {
            (Kind::GitHub, Mode::Connected | Mode::Managed | Mode::Owned | Mode::Fake) => RemovalEffect::GitHubAppStays,
            (Kind::Forgejo, Mode::Owned) => RemovalEffect::OwnedDirectory,
            (Kind::Forgejo, Mode::Connected | Mode::Managed) => RemovalEffect::ManagedBotAndHooksStay,
            (Kind::Forgejo, Mode::Fake) => RemovalEffect::Playground,
        };
        side.setup_form.removal = Some(Removal {
            forge,
            kind: row.kind,
            mode: row.mode,
            effect,
            request: None,
            outcome: None,
            start_over: None,
        });
        side.changed();
        return;
    }
}
pub fn start_over(
    side: &mut super::Side,
    limits: super::Limits,
    forge: u16,
    end: StartOverEnd,
    out: &mut skein_lib::Queue<super::Request>,
) {
    if super::connect::row(forge, &side.forges, super::connect::playground(side)).is_none() {
        return;
    }
    remove(side, forge);
    let Some(removal) = &mut side.setup_form.removal else { return };
    if removal.forge != forge || removal.request.is_some() {
        return;
    }
    removal.start_over = Some(end);
    confirm_remove(side, limits, out);
}
pub fn confirm_remove(side: &mut super::Side, limits: super::Limits, out: &mut skein_lib::Queue<super::Request>) {
    if side.party.is_none() || side.served == super::Served::OutOfDate {
        return;
    }
    let Some(removal) = &mut side.setup_form.removal else { return };
    if removal.request.is_some() {
        return;
    }
    let Some(bounds) = wire_limits(&limits) else { return };
    let Ok(value) = ({
        let value = w::RemoveForge { forge: removal.forge };
        match value.encode(&bounds) {
            Ok(_) => Ok(value),
            Err(problem) => Err(problem),
        }
    }) else {
        return;
    };
    let Some(ask) = request(w::Request::RemoveForge(value), &bounds) else { return };
    side.serial = side.serial.checked_add(1).expect("request serial fits");
    let token = skein_lib::Token::new(side.serial);
    removal.request = Some(token);
    out.push(super::Request::Send { request: token, name: None, ask });
    side.changed();
}
#[must_use]
pub(crate) fn request(request: w::Request, bounds: &w::Limits) -> Option<Ask> {
    let requesting = w::Requesting { request };
    Some(Ask::Family {
        scope: c::Scope::Deployment,
        record: Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes: requesting.encode(bounds).ok()? },
    })
}
fn removed(outcome: &jig_client::Outcome, limits: super::Limits) -> bool {
    let jig_client::Outcome::Answered(Answered::Family(record)) = outcome else { return false };
    if record.family != wire::FORGE || record.version != wire::CLIENT_VERSION {
        return false;
    }
    let Some(bounds) = wire_limits(&limits) else { return false };
    let mut reader = skein_lib::Reader::new(&record.bytes);
    let Ok(answer) = w::Answer::decode(&bounds, &mut reader) else { return false };
    reader.is_empty() && answer.outcome == w::Outcome::Removed
}
fn removal_told(
    side: &mut super::Side,
    value: &jig_client::Told,
    limits: super::Limits,
    out: &mut skein_lib::Queue<super::Request>,
) -> bool {
    let Some(removal) = &mut side.setup_form.removal else { return false };
    let Some(request) = removal.request else { return false };
    let key = jig_client::Key { asker: crate::owner::Owner::Forge.asker(), number: request.raw() };
    if let jig_client::Told::Answered { key: answered, outcome } = value
        && *answered == key
    {
        if removal.outcome.is_some() {
            return true;
        }
        removal.outcome = Some(outcome.clone());
        if removed(outcome, limits)
            && let Some(end) = removal.start_over
        {
            side.set_up = None;
            side.setup_form.making = None;
            side.app = None;
            side.admin = None;
            side.replacements.clear();
            side.tokens_form.clear();
            side.tokens = None;
            let to: &[u8] = match end {
                StartOverEnd::Welcome => b"/welcome?at=forge",
                StartOverEnd::Forges => b"/forges",
            };
            out.push(super::Request::Leave { to: Box::from(to) });
        }
        side.changed();
        return true;
    }
    false
}
/// The last set up sent by this client, retained across page changes.
#[derive(Debug)]
pub struct SetUp {
    pub first: SetUpFirst,
    pub forge: Option<u16>,
    pub request: skein_lib::Token,
    pub progress: Option<skein_lib::RequestProgress>,
    pub answer: Option<SetUpAnswer>,
}
#[must_use]
pub fn handle() -> jig_client::Handle {
    jig_client::Handle { asker: crate::owner::Owner::Forge.asker(), number: super::me::FORGES }
}
pub fn configure(side: &mut super::Side, limits: super::Limits, out: &mut skein_lib::Queue<super::Request>) {
    use jig_client::Link;
    if side.link == Link::SignedOut || side.link == Link::OutOfDate {
        if side.forges_open {
            side.forges_open = false;
            out.push(super::Request::Client { asked: jig_client::Event::Unwatch { handle: handle() } });
        }
        side.forges = State::Unknown;
        side.linked = None;
        side.full = Box::new([]);
        if side.link == Link::SignedOut {
            side.set_up = None;
            side.setup_form.making = None;
            side.setup_form.removal = None;
            side.admin_form = super::admin::Draft::new();
            side.admin = None;
            side.replacements.clear();
            side.tokens_form.clear();
            side.tokens = None;
            side.app_form.clear();
            side.app = None;
        }
        side.changed();
        return;
    }
    if side.link == Link::Live
        && !side.forges_open
        && let State::Unknown = side.forges
    {
        if let Some(subject) = watch(&limits) {
            side.forges_open = true;
            out.push(super::Request::Client { asked: jig_client::Event::Watch { handle: handle(), subject } });
        } else {
            side.forges = State::Ended;
        }
        side.changed();
    }
}
pub(crate) fn set_up(
    side: &mut super::Side,
    limits: super::Limits,
    forge: u16,
    out: &mut skein_lib::Queue<super::Request>,
) {
    if !can_set_up(side) {
        return;
    }
    let previous = retry_fields(side, forge, limits);
    let draft = &mut side.setup_form;
    draft.checked = true;
    let values = match previous {
        Some(fields) => fields,
        None => {
            if draft.fields[0].is_empty() || draft.fields[1].is_empty() {
                side.changed();
                return;
            }
            let Some(bounds) = wire_limits(&limits) else { return };
            let Some(first) = empty(draft.fields[0].clone(), draft.fields[1].clone(), false, false, &bounds) else {
                return;
            };
            SetupValues { first }
        }
    };
    send_setup(side, limits, forge, values, out);
}
/// The welcome's set up under the box sends these, none of them asked
/// (client/pages/README.md).
pub const AT_ONCE_ORG: &[u8] = b"work";
pub const AT_ONCE_REPOSITORY: &[u8] = b"hello";

pub(crate) fn set_up_at_once(
    side: &mut super::Side,
    limits: super::Limits,
    forge: u16,
    out: &mut skein_lib::Queue<super::Request>,
) {
    if !can_set_up(side) {
        return;
    }
    let Some(bounds) = wire_limits(&limits) else { return };
    let Some(first) = empty(Box::from(AT_ONCE_ORG), Box::from(AT_ONCE_REPOSITORY), false, false, &bounds) else {
        return;
    };
    send_setup(side, limits, forge, SetupValues { first }, out);
}
fn can_set_up(side: &super::Side) -> bool {
    if side.party.is_none() || side.served == super::Served::OutOfDate {
        return false;
    }
    if let Some(last) = &side.set_up
        && last.progress.is_some()
    {
        return false;
    }
    true
}
fn send_setup(
    side: &mut super::Side,
    limits: super::Limits,
    forge: u16,
    values: SetupValues,
    out: &mut skein_lib::Queue<super::Request>,
) {
    let Some(_party) = side.party else { return };
    let SetupValues { first } = values;
    let Some(bounds) = wire_limits(&limits) else { return };
    let Some(target) = making(side, forge, &bounds, None) else { return };
    let Some(ask) = ask_target(target, first.clone(), &bounds) else {
        return;
    };
    side.serial = side.serial.checked_add(1).expect("forge request serial fits");
    let request = skein_lib::Token::new(side.serial);
    side.set_up = Some(Box::new(SetUp {
        first,
        forge: if side.setup_form.making.is_some() { None } else { Some(forge) },
        request,
        progress: Some(skein_lib::RequestProgress::Parked),
        answer: None,
    }));
    out.push(super::Request::Send { request, name: None, ask });
    side.changed();
}
struct SetupValues {
    first: SetUpFirst,
}
fn retry_fields(side: &super::Side, forge: u16, limits: super::Limits) -> Option<SetupValues> {
    let State::Rows(rows) = &side.forges else { return None };
    for row in rows {
        if row.number != forge || !super::connect::failed(row) {
            continue;
        }
        if let Some(last) = &side.set_up
            && last.forge == Some(forge)
        {
            return Some(SetupValues { first: last.first.clone() });
        }
        let bounds = wire_limits(&limits)?;
        let first = match &row.starts_with {
            StartsWith::Repository => {
                let first = row.first.as_ref()?;
                empty(first.org.clone(), first.repository.clone(), first.playground, first.sample, &bounds)?
            }
            StartsWith::Copies { addresses } => {
                let mut list = skein_lib::List::with_capacity(wire::FIRST_COPIES);
                for address in addresses {
                    list.push(address.clone()).ok()?;
                }
                SetUpFirst::Copies(w::CopyAddresses { addresses: list })
            }
            StartsWith::Nothing => SetUpFirst::Nothing,
        };
        return Some(SetupValues { first });
    }
    None
}
pub fn told(
    side: &mut super::Side,
    client: &jig_client::Client,
    value: &jig_client::Told,
    limits: super::Limits,
    out: &mut skein_lib::Queue<super::Request>,
) -> bool {
    use jig_client::{Outcome, Progress, Told};
    if super::replace::told(side, client, value, limits) {
        return true;
    }
    if super::tokens::told(side, client, value, limits) {
        bind_new(side, out);
        return true;
    }
    if removal_told(side, value, limits, out) {
        return true;
    }
    match value {
        Told::Changed { handle: changed } if *changed == handle() => {
            delivered(side, client, *changed, limits, out);
        }
        Told::Ended { handle: ended, .. } if *ended == handle() => {
            side.forges = State::Ended;
            side.linked = None;
            side.full = Box::new([]);
            end(side, out);
        }
        Told::Pending { key } if setup_key(side, *key) => {
            let Some(last) = &mut side.set_up else { return true };
            let Some(pending) = client.pending(*key) else { return true };
            let progress = match pending.progress {
                Progress::InFlight => skein_lib::RequestProgress::InFlight,
                Progress::Retrying { .. } => skein_lib::RequestProgress::Retrying,
                Progress::NotServed | Progress::Parked => skein_lib::RequestProgress::Parked,
                Progress::Unknown => skein_lib::RequestProgress::Unknown,
            };
            if progress == skein_lib::RequestProgress::Unknown {
                last.progress = None;
                last.answer = Some(SetUpAnswer::Outcome(SetUpOutcome::Unknown));
            } else {
                last.progress = Some(if side.served == super::Served::OutOfDate {
                    skein_lib::RequestProgress::Parked
                } else {
                    progress
                });
            }
        }
        Told::Answered { key, outcome } if setup_key(side, *key) => {
            let Some(last) = &mut side.set_up else { return true };
            last.progress = None;
            last.answer = Some(match outcome {
                Outcome::Answered(answered) => {
                    answer(answered, &limits).unwrap_or(SetUpAnswer::Outcome(SetUpOutcome::Unknown))
                }
                Outcome::Unknown
                | Outcome::Limit
                | Outcome::Held
                | Outcome::NotKept
                | Outcome::Unsent
                | Outcome::Full { .. }
                | Outcome::Lost
                | Outcome::Unconfirmed => SetUpAnswer::Outcome(SetUpOutcome::Unknown),
            });
        }
        Told::Link { .. }
        | Told::Changed { .. }
        | Told::Ended { .. }
        | Told::Page { .. }
        | Told::Text { .. }
        | Told::Pending { .. }
        | Told::Answered { .. }
        | Told::Kept { .. }
        | Told::Dropped { .. } => return false,
    }
    if let Some(last) = &side.set_up
        && last.forge.is_none()
        && last.answer == Some(SetUpAnswer::Outcome(SetUpOutcome::SettingUp))
        && let Some(new) = &mut side.setup_form.making
    {
        new.accepted = true;
    }
    bind_new(side, out);
    if let Told::Changed { handle: changed } = value
        && *changed == handle()
    {
        super::github::watched(side, out);
    }
    super::admin::stopped(side);
    super::tokens::stopped(side);
    super::replace::stopped(side);
    side.changed();
    true
}
fn delivered(
    side: &mut super::Side,
    client: &jig_client::Client,
    handle: jig_client::Handle,
    limits: super::Limits,
    out: &mut skein_lib::Queue<super::Request>,
) {
    use jig_client::Latest;
    let before = fake_row(&side.forges);
    let mut revision_changed = false;
    side.linked = None;
    side.full = Box::new([]);
    side.forges = match client.document(handle) {
        Some(document) if document.state == jig_client::State::Ended => State::Ended,
        Some(document) => match document.latest {
            Some(Latest::Family(record)) => match decoded(record, limits) {
                Some((rows, linked, full, revision)) => {
                    revision_changed = side.playground.forges_revision != revision;
                    side.playground.forges_revision = revision;
                    side.full = full;
                    side.linked = Some(linked);
                    State::Rows(rows)
                }
                None => State::Ended,
            },
            Some(Latest::Jig(_)) => State::Ended,
            None => State::Unknown,
        },
        None => State::Unknown,
    };
    if let Some(after) = fake_row(&side.forges)
        && (revision_changed || before.unwrap_or(false) != after)
    {
        super::playground::invalidated(side, out);
    }
    if let State::Ended = side.forges {
        end(side, out);
    }
}
/// A first fake row also reveals a playground started since the live link's read (temper/docs/design/client/forge/family.md, 7).
fn fake_row(state: &State) -> Option<bool> {
    match state {
        State::Unknown | State::Ended => None,
        State::Rows(rows) => {
            for row in rows {
                if row.mode == Mode::Fake {
                    return Some(true);
                }
            }
            Some(false)
        }
    }
}
fn setup_key(side: &super::Side, key: jig_client::Key) -> bool {
    let Some(last) = &side.set_up else { return false };
    key.asker == crate::owner::Owner::Forge.asker() && key.number == last.request.raw()
}
fn end(side: &mut super::Side, out: &mut skein_lib::Queue<super::Request>) {
    if side.forges_open {
        side.forges_open = false;
        out.push(super::Request::Client { asked: jig_client::Event::Unwatch { handle: handle() } });
    }
}

/// Bundle a pasted App's PEM for jig's carried value (protocol/credentials.md, 2.2).
#[must_use]
pub fn pasted_app_key(pem: &[u8]) -> Option<skein_lib::Secret> {
    temper_protocol_records::encode_pasted(&[(11, pem)]).ok()
}

/// Restore only RSA armour separators stripped by a password input, then bundle it.
/// Body bytes stay untouched; Paste decides whether they form a key.
#[must_use]
pub fn restored_app_key(pem: &[u8]) -> Option<skein_lib::Secret> {
    const BEGIN: &[u8] = b"-----BEGIN RSA PRIVATE KEY-----";
    const END: &[u8] = b"-----END RSA PRIVATE KEY-----";
    let pem = trimmed_app_key(pem);
    let after_begin = pem.strip_prefix(BEGIN);
    let before_end = pem.strip_suffix(END);
    let begin_lf = match after_begin {
        Some(rest) => !rest.starts_with(b"\r") && !rest.starts_with(b"\n"),
        None => false,
    };
    let end_lf = match before_end {
        Some(rest) => !rest.ends_with(b"\n"),
        None => false,
    };
    let length = pem.len().checked_add(usize::from(begin_lf))?.checked_add(usize::from(end_lf))?;
    if length == 0 || length > PASTED_PAYLOAD {
        return None;
    }
    let mut out = skein_lib::Writer::new(length);
    let mut body = pem;
    if begin_lf {
        out.put(BEGIN).ok()?;
        out.put(b"\n").ok()?;
        body = body.strip_prefix(BEGIN)?;
    }
    if end_lf {
        out.put(body.strip_suffix(END)?).ok()?;
        out.put(b"\n").ok()?;
        out.put(END).ok()?;
    } else {
        out.put(body).ok()?;
    }
    pasted_app_key(&out.finish())
}
pub(crate) fn trimmed_app_key(mut pem: &[u8]) -> &[u8] {
    while let Some(b' ' | b'\t' | b'\r' | b'\n') = pem.first() {
        pem = pem.get(1..).expect("first byte exists");
    }
    while let Some(b' ' | b'\t' | b'\r' | b'\n') = pem.last() {
        pem = pem.get(..pem.len().checked_sub(1).expect("last byte exists")).expect("shorter slice");
    }
    pem
}

/// Stable names and words for forge connection refusals (client/forge/records.md).
#[must_use]
pub fn connect_refusal(why: &w::ForgeRefusal) -> (&'static [u8], Box<[u8]>) {
    use w::ForgeRefusal as F;
    let (name, words): (&[u8], &[u8]) = match why {
        F::Role => (b"role", b"not the deployment's owner"),
        F::NoSuchForge => (b"no_such_forge", b"no such forge"),
        F::NotTaken => (b"not_taken", b"not taken by this forge"),
        F::Connected => (b"connected", b"connected already: forge replace replaces its key or tokens"),
        F::NotConnected => (b"not_connected", b"not connected: connect it first"),
        F::Busy => (b"busy", b"busy"),
        F::NoKey => (b"no_key", b"no key"),
        F::FirstIsBot => (b"first_is_bot", b"the organization is the bot's login: name another organization"),
        F::Full(full) => return (b"full", super::words::forge_full(wire_full(full))),
    };
    (name, Box::from(words))
}

/// The two public refusal variants share their capacity record.
#[must_use]
pub fn wire_full(full: &w::ForgeFull) -> ForgeFull {
    crate::generated::client_wire::forge_full_to_domain(full.clone())
}

/// One accepted, usable installation makes repositories reachable.
#[must_use]
pub fn accepted(row: &Row) -> bool {
    for installation in &row.installations {
        if !installation.stray && !installation.suspended {
            return true;
        }
    }
    false
}
#[must_use]
pub fn slug(row: &Row) -> Option<&[u8]> {
    if row.kind != Kind::GitHub {
        return None;
    }
    let Connection::Connected { login, .. } = &row.connection else {
        return None;
    };
    Some(login.strip_suffix(b"[bot]").unwrap_or(login))
}

/// Payload space within the existing carried-value budget after schema framing.
pub use temper_protocol_records::{PASTED_PAYLOAD, decode_pasted};

/// Bundle a site admin's token with the same family as a pasted App key.
#[must_use]
pub fn pasted_admin_token(token: &[u8]) -> Option<skein_lib::Secret> {
    temper_protocol_records::encode_pasted(&[(1, token)]).ok()
}

/// A connected Forgejo's pasted tokens and hooks' secret, one bundle
/// (protocol/credentials.md, 2.2): `ApiToken`, `GitToken`, `WebhookSecret`, each when given.
#[must_use]
pub fn pasted_tokens(api: Option<&[u8]>, git: Option<&[u8]>, secret: Option<&[u8]>) -> Option<skein_lib::Secret> {
    let mut items = skein_lib::List::with_capacity(3);
    for (code, value) in [(2, api), (3, git), (5, secret)] {
        if let Some(value) = value
            && !value.is_empty()
        {
            items.push((code, value)).expect("at most three items");
        }
    }
    temper_protocol_records::encode_pasted(items.as_slice()).ok()
}

/// The census and log use the same age words (protocol/service-process.md, 1.3).
#[must_use]
pub fn full_line(full: &FullTable, now: skein_lib::Wall, view: bool) -> Box<[u8]> {
    let seconds = now.as_nanos().saturating_sub(full.since).div_euclid(1_000_000_000);
    let age = if seconds < 120 {
        skein_lib::bytes::concat(&[skein_lib::Decimal::of(seconds).as_bytes(), b" s"])
    } else {
        skein_lib::bytes::concat(&[skein_lib::Decimal::of(seconds.div_euclid(60)).as_bytes(), b" min"])
    };
    let table = match full.table {
        FullKind::Outbox => b"outbox".as_slice(),
        FullKind::ReadAdmission => b"read admission".as_slice(),
    };
    skein_lib::bytes::concat(&[
        if view { b"The forge's " } else { b"the forge's " },
        table,
        if view { b" is full for " } else { b" full for " },
        &age,
        b": ",
        &full.words,
    ])
}
