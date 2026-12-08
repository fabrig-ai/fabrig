//! temper's addresses and the pages' filters (client/pages/README.md), and their paths (client/web/addresses.md, 1).
use alloc::boxed::Box;
use jig_client::contract::{Me, WaitKind};
use jig_domain_contract::ops::party::{NAME_BYTES, name_rule};
use skein_lib::{Decimal, Writer, bytes::concat};

mod inbox;
mod tasks;
pub use inbox::{InboxDetail, NeedKey, TaskNeed};
pub use tasks::{TASKS_STATES, TasksView, tasks_kind_cmp, tasks_kind_key, tasks_state_name};
/// Jig's raw authorization query ceiling, shared with its wire codec.
pub const QUERY_BYTES: u32 = jig_client_protocol_wire::CEILINGS.authorize_query;
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Address {
    Inbox { filter: Filter },
    InboxDetail { filter: Filter, detail: InboxDetail },
    Chats { filter: ChatsFilter },
    NewChat,
    Accounts,
    Forges,
    ConnectForge { forge: Option<Choice> },
    ConnectModel { way: Option<ModelWay> },
    Welcome { step: Step },
    Chat { task: u64 },
    Talk { project: u32, task: u64 },
    Task { task: u64 },
    Work { task: u64 },
    Tasks { project: u32, task: Option<u64>, view: TasksView, raw: bool },
    Home { project: u32 },
    WorkOverview { project: u32 },
    AllHome,
    Goals { project: u32, filter: GoalsFilter },
    Changes { project: u32 },
    Waits { project: u32, filter: WaitsFilter },
    Settings { project: u32 },
    Repositories { project: u32 },
    Models { project: u32 },
    Builders { project: u32 },
    Role { project: u32, charter: u32 },
    Rule { project: u32, kind: u32, number: u32 },
    Team { project: u32, role: Option<u64> },
    Ask { project: u32 },
    Tell { project: u32 },
    Adopt { project: u32 },
    Members,
    Remembered,
    Told,
    Limits,
}
impl Address {
    /// The Needs you list's filter, also kept by each detail.
    #[must_use]
    pub const fn inbox_filter(&self) -> Option<Filter> {
        if let Self::Inbox { filter } | Self::InboxDetail { filter, .. } = self { Some(*filter) } else { None }
    }

    /// A page scoped to a project, not a deployment page that merely filters by project.
    #[must_use]
    pub const fn project(&self) -> Option<u32> {
        match self {
            Self::Home { project }
            | Self::WorkOverview { project }
            | Self::Tasks { project, .. }
            | Self::Goals { project, .. }
            | Self::Waits { project, .. }
            | Self::Team { project, .. }
            | Self::Talk { project, .. }
            | Self::Changes { project }
            | Self::Settings { project }
            | Self::Repositories { project }
            | Self::Models { project }
            | Self::Builders { project }
            | Self::Role { project, .. }
            | Self::Rule { project, .. }
            | Self::Ask { project }
            | Self::Tell { project }
            | Self::Adopt { project } => Some(*project),
            Self::Inbox { .. }
            | Self::InboxDetail { .. }
            | Self::Chats { .. }
            | Self::NewChat
            | Self::Accounts
            | Self::Forges
            | Self::ConnectForge { .. }
            | Self::ConnectModel { .. }
            | Self::Welcome { .. }
            | Self::Chat { .. }
            | Self::Task { .. }
            | Self::Work { .. }
            | Self::AllHome
            | Self::Members
            | Self::Remembered
            | Self::Told
            | Self::Limits => None,
        }
    }
}

/// The parsed tail of a named project path, before its project number is known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProjectPage {
    Home,
    /// A link's entry hint, not a separate page address.
    Dashboard,
    Work,
    Inbox {
        kind: Option<Kind>,
        goal: Option<u64>,
        detail: Option<InboxDetail>,
    },
    Tasks {
        task: Option<u64>,
        view: TasksView,
        raw: bool,
    },
    Goals {
        filter: GoalsFilter,
    },
    Waits {
        filter: WaitsFilter,
    },
    Team {
        role: Option<u64>,
    },
    Talk {
        task: u64,
    },
    Changes,
    Settings,
    Repositories,
    Models,
    Builders,
    Role {
        charter: u32,
    },
    Rule {
        kind: u32,
        number: u32,
    },
    Ask,
    Tell,
    Adopt,
}
impl ProjectPage {
    /// Resolve the parsed page, rejecting a decision identity that conflicts with the named project.
    #[must_use]
    pub fn at(self, project: u32) -> Option<Address> {
        Some(match self {
            Self::Home | Self::Dashboard => Address::Home { project },
            Self::Work => Address::WorkOverview { project },
            Self::Inbox { kind, goal, detail } => {
                let filter = Filter { project: Some(project), kind, goal };
                match detail {
                    None => Address::Inbox { filter },
                    Some(detail) => Address::InboxDetail { filter, detail: detail.within(filter.project)? },
                }
            }
            Self::Tasks { task, view, raw } => Address::Tasks { project, task, view, raw },
            Self::Goals { filter } => Address::Goals { project, filter },
            Self::Waits { filter } => Address::Waits { project, filter },
            Self::Team { role } => Address::Team { project, role },
            Self::Talk { task } => Address::Talk { project, task },
            Self::Changes => Address::Changes { project },
            Self::Settings => Address::Settings { project },
            Self::Repositories => Address::Repositories { project },
            Self::Models => Address::Models { project },
            Self::Builders => Address::Builders { project },
            Self::Role { charter } => Address::Role { project, charter },
            Self::Rule { kind, number } => Address::Rule { project, kind, number },
            Self::Ask => Address::Ask { project },
            Self::Tell => Address::Tell { project },
            Self::Adopt => Address::Adopt { project },
        })
    }

    /// A named inbox's return path before sign-in supplies its project number.
    #[must_use]
    pub fn pending_inbox_path(&self, name: &[u8]) -> Option<Box<[u8]>> {
        let Self::Inbox { kind, goal, detail } = *self else { return None };
        Some(inbox::print(Some(name), Filter { project: None, kind, goal }, detail))
    }
}

/// The welcome's query names its step (client/web/addresses.md, 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// `/welcome`: decides by the store's state (client/pages/README.md).
    Welcome,
    /// `/welcome?at=welcome`: the same step, asked for by its link.
    WelcomeAsked,
    Forge {
        forge: Option<Choice>,
    },
    Model {
        way: Option<ModelWay>,
    },
    Ready,
}
/// A forge kind to make, a kept record, or the Forgejo instructions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    GitHub,
    Owned,
    Managed,
    Forge(u16),
    Elsewhere,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModelWay {
    pub source: Option<u32>,
    pub provider: u32,
    pub kind: WayKind,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WayKind {
    SignIn,
    Program,
    Key,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatsFilter {
    All,
    Live,
    Closed,
}
/// The project goals' filter is its query (temper/docs/design/client/web/addresses.md, 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoalsFilter {
    All,
    Needs,
    Live,
    Ended,
}
/// A project's live waits (temper/docs/design/client/pages/waits.md, 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaitsFilter {
    pub kind: Option<WaitKind>,
    pub mine: bool,
    pub due: Option<u32>,
}
impl WaitsFilter {
    pub const ALL: Self = Self { kind: None, mine: false, due: None };
}
const WAIT_DUE_MAX: u32 = 2_592_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Filter {
    pub project: Option<u32>,
    pub kind: Option<Kind>,
    pub goal: Option<u64>,
}
impl Filter {
    pub const ALL: Self = Self { project: None, kind: None, goal: None };
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Proposal,
    Question,
    Held,
    PersonTask,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// The root whose query sets no inbox filter field; Home by the person's projects (client/web/addresses.md, 1).
    Root,
    Address(Address),
    Named {
        name: Box<[u8]>,
        page: ProjectPage,
    },
    /// The approval page (client/pages/README.md, The approval page): a code, or none to type one.
    Approve {
        code: Option<jig_client::ApprovalCode>,
    },
    /// Raw authorization query; never canonicalized or printed.
    Authorize {
        query: Box<[u8]>,
    },
    /// An authorization query beyond jig's bound.
    AuthorizeMalformed,
    Missing,
    Public(Public),
}

/// The page's path (client/web/addresses.md, 1). Needs you can keep a numeric scope until `me` names it.
#[must_use]
pub fn print(address: &Address, me: Option<&Me>) -> Option<Box<[u8]>> {
    let name = match address.project() {
        Some(project) => project_name(me?, project)?,
        None => b"",
    };
    Some(match address {
        Address::Inbox { filter } => inbox::print(inbox_name(me, *filter), *filter, None),
        Address::InboxDetail { filter, detail } => inbox::print(inbox_name(me, *filter), *filter, Some(*detail)),
        Address::AllHome => b"/home".as_slice().into(),
        Address::Welcome { step } => match step {
            Step::Welcome => b"/welcome".as_slice().into(),
            Step::WelcomeAsked => b"/welcome?at=welcome".as_slice().into(),
            Step::Forge { forge } => print_choice(b"/welcome?at=forge", *forge, b"&forge="),
            Step::Model { way } => print_way(b"/welcome?at=model", *way, b"&"),
            Step::Ready => b"/welcome?at=ready".as_slice().into(),
        },
        Address::ConnectForge { forge } => print_choice(b"/forges/connect", *forge, b"?forge="),
        Address::Forges => b"/forges".as_slice().into(),
        Address::ConnectModel { way } => print_way(b"/accounts/connect", *way, b"?"),
        Address::Accounts => b"/accounts".as_slice().into(),
        Address::Told => b"/told".as_slice().into(),
        Address::Remembered => b"/remembered".as_slice().into(),
        Address::Members => b"/deployment/members".as_slice().into(),
        Address::Limits => b"/deployment/limits".as_slice().into(),
        Address::Chats { filter } => match filter {
            ChatsFilter::All => b"/chats".as_slice().into(),
            ChatsFilter::Live => b"/chats?state=live".as_slice().into(),
            ChatsFilter::Closed => b"/chats?state=closed".as_slice().into(),
        },
        Address::NewChat => b"/chats/new".as_slice().into(),
        Address::Chat { task } => concat(&[b"/chats/", Decimal::of(*task).as_bytes()]),
        Address::Task { task } => concat(&[b"/tasks/", Decimal::of(*task).as_bytes()]),
        Address::Work { task } => concat(&[b"/work/", Decimal::of(*task).as_bytes()]),
        Address::Talk { task, .. } => concat(&[b"/", name, b"/talk/", Decimal::of(*task).as_bytes()]),
        Address::Home { .. } => concat(&[b"/", name]),
        Address::Tasks { task, view, raw, .. } => tasks::print(name, *task, view, *raw),
        Address::Goals { filter, .. } => {
            let query = match filter {
                GoalsFilter::All => b"".as_slice(),
                GoalsFilter::Needs => b"?state=needs".as_slice(),
                GoalsFilter::Live => b"?state=live".as_slice(),
                GoalsFilter::Ended => b"?state=ended".as_slice(),
            };
            concat(&[b"/", name, b"/goals", query])
        }
        Address::Team { role: Some(role), .. } => concat(&[b"/", name, b"/team?role=", Decimal::of(*role).as_bytes()]),
        Address::Team { role: None, .. } => concat(&[b"/", name, b"/team"]),
        Address::Waits { filter, .. } => print_waits(name, *filter),
        Address::WorkOverview { .. } => concat(&[b"/", name, b"/work"]),
        Address::Changes { .. } => concat(&[b"/", name, b"/changes"]),
        Address::Settings { .. } => concat(&[b"/", name, b"/settings"]),
        Address::Models { .. } => concat(&[b"/", name, b"/settings/models"]),
        Address::Builders { .. } => concat(&[b"/", name, b"/settings/builders"]),
        Address::Role { charter, .. } => {
            concat(&[b"/", name, b"/settings/roles/", Decimal::of(u64::from(*charter)).as_bytes()])
        }
        Address::Rule { kind, number, .. } => concat(&[
            b"/",
            name,
            b"/settings/rules/",
            Decimal::of(u64::from(*kind)).as_bytes(),
            b"/",
            Decimal::of(u64::from(*number)).as_bytes(),
        ]),
        Address::Repositories { .. } => concat(&[b"/", name, b"/settings/repositories"]),
        Address::Ask { .. } => concat(&[b"/", name, b"/ask"]),
        Address::Tell { .. } => concat(&[b"/", name, b"/tell"]),
        Address::Adopt { .. } => concat(&[b"/", name, b"/adopt"]),
    })
}

fn inbox_name(me: Option<&Me>, filter: Filter) -> Option<&[u8]> {
    project_name(me?, filter.project?)
}

#[expect(
    clippy::disallowed_methods,
    reason = "the path codec validates a bounded untrusted name before applying jig’s rule"
)]
fn name_in_shape(name: &[u8]) -> bool {
    if name.len() > NAME_BYTES {
        return false;
    }
    match core::str::from_utf8(name) {
        Ok(name) => name_rule(name, &[]).is_none(),
        Err(_) => false,
    }
}

const DASHBOARD_FIELD: &[u8] = b"view=dashboard";

/// The link that opens Home on Dashboard (client/web/addresses.md, 1).
#[must_use]
pub fn print_dashboard(project: u32, me: Option<&Me>) -> Option<Box<[u8]>> {
    let name = project_name(me?, project)?;
    Some(concat(&[b"/", name, b"?", DASHBOARD_FIELD]))
}

const PREVIEW_CHAT: &[u8] = b"/chats/";
const PREVIEW_FILES: &[u8] = b"/files/";
const PREVIEW_END: &[u8] = b"/preview";
const DECIMAL_BYTES: usize = 20;
const PREVIEW_PATH_BYTES: usize =
    PREVIEW_CHAT.len() + DECIMAL_BYTES + PREVIEW_FILES.len() + DECIMAL_BYTES + PREVIEW_END.len() + 1; // optional trailing slash

/// The standalone reader for one numbered handed file (client/web/addresses.md, 1).
#[must_use]
pub fn print_handed_preview(task: u64, number: u64) -> Box<[u8]> {
    concat(&[PREVIEW_CHAT, Decimal::of(task).as_bytes(), PREVIEW_FILES, Decimal::of(number).as_bytes(), PREVIEW_END])
}

/// The chat and file numbers named by a standalone reader path, not an ordinary navigation address.
#[must_use]
pub fn parse_handed_preview(path: &[u8]) -> Option<(u64, u64)> {
    // Look no farther than the first possible query separator after the longest path.
    let prefix = path.get(..=PREVIEW_PATH_BYTES).unwrap_or(path);
    let end = skein_lib::bytes::find(prefix, b"?").unwrap_or(path.len());
    if end > PREVIEW_PATH_BYTES {
        return None;
    }
    let path = path.get(..end)?;
    let path = path.strip_suffix(b"/").unwrap_or(path);
    let path = path.strip_prefix(PREVIEW_CHAT)?.strip_suffix(PREVIEW_END)?;
    let split = skein_lib::bytes::find(path, PREVIEW_FILES)?;
    let task = decimal(path.get(..split)?)?;
    let number = decimal(path.get(split..)?.strip_prefix(PREVIEW_FILES)?)?;
    Some((task, number))
}

/// The whole project name to print for this number, if `me` lists it.
#[must_use]
pub fn project_name(me: &Me, project: u32) -> Option<&[u8]> {
    for row in &me.projects {
        if row.project == project && !row.name.cut && name_in_shape(row.name.bytes()) {
            return Some(row.name.bytes());
        }
    }
    None
}

/// Look up a parsed name as jig compares names (jig/docs/design/domain/model.md, 6.1).
#[must_use]
pub fn project_named(me: &Me, name: &[u8]) -> Option<u32> {
    for row in &me.projects {
        if !row.name.cut && row.name.bytes().eq_ignore_ascii_case(name) {
            return Some(row.project);
        }
    }
    None
}

/// The page a path names, reading the page's query and ignoring other queries and one trailing slash.
/// Unreadable query fields are dropped; any other path is `Place::Missing`.
#[must_use]
pub fn parse(path: &[u8]) -> Place {
    if path == b"/public" || path.starts_with(b"/public/") || path.starts_with(b"/public?") {
        return Place::Public(parse_public(path).unwrap_or(Public::Projects));
    }
    let query = skein_lib::bytes::find(path, b"?").unwrap_or(path.len());
    let fields = path.get(query..).expect("query in path").strip_prefix(b"?").unwrap_or(b"");
    let route = path.get(..query).expect("query in path");
    if route == b"/oauth/authorize" {
        return if fields.len() <= usize::try_from(QUERY_BYTES).expect("jig query ceiling fits usize") {
            Place::Authorize { query: fields.into() }
        } else {
            Place::AuthorizeMalformed
        };
    }
    let path = route;
    let path = path.strip_suffix(b"/").unwrap_or(path);
    if path.is_empty() {
        let filter = parse_filter(fields);
        return if filter == Filter::ALL { Place::Root } else { Place::Address(Address::Inbox { filter }) };
    }
    let Some(path) = path.strip_prefix(b"/") else {
        return Place::Missing;
    };
    if path.ends_with(b"/") {
        return Place::Missing;
    }
    let (name, rest) = segment(path);
    let (number, tail) = segment(rest);
    let address = match (name, number, tail) {
        (b"needs", b"", b"") => Address::Inbox { filter: parse_filter(fields) },
        (b"needs", _, _) => return inbox::parse(number, tail, fields),
        (b"terminal", b"", b"") => return Place::Approve { code: approve_code(fields) },
        (b"forges", b"", b"") => Address::Forges,
        (b"forges", b"connect", b"") => Address::ConnectForge { forge: forge_choice(fields) },
        (b"accounts", b"", b"") => Address::Accounts,
        (b"home", b"", b"") => Address::AllHome,
        (b"deployment", b"members", b"") => Address::Members,
        (b"told", b"", b"") => Address::Told,
        (b"remembered", b"", b"") => Address::Remembered,
        (b"deployment", b"limits", b"") => Address::Limits,
        (b"accounts", b"connect", b"") => Address::ConnectModel { way: parse_way(fields) },
        (b"welcome", b"", b"") => Address::Welcome { step: welcome_step(fields) },
        (b"chats", b"", b"") => Address::Chats { filter: parse_chats(fields) },
        (b"chats", b"new", b"") => Address::NewChat,
        (b"chats", _, b"") => {
            let Some(task) = decimal(number) else {
                return Place::Missing;
            };
            Address::Chat { task }
        }
        (b"tasks" | b"work", _, b"") => {
            let Some(task) = decimal(number) else {
                return Place::Missing;
            };
            if name == b"work" { Address::Work { task } } else { Address::Task { task } }
        }
        _ if name.eq_ignore_ascii_case(b"work") => return Place::Missing,
        (
            b"terminal" | b"forges" | b"accounts" | b"home" | b"deployment" | b"told" | b"remembered" | b"welcome"
            | b"chats" | b"tasks" | b"oauth",
            _,
            _,
        ) => return Place::Missing,
        _ => {
            return if name_in_shape(name)
                && let Some(page) = parse_project(rest, fields)
            {
                Place::Named { name: name.into(), page }
            } else {
                Place::Missing
            };
        }
    };
    Place::Address(address)
}

fn parse_project(tail: &[u8], fields: &[u8]) -> Option<ProjectPage> {
    Some(match tail {
        b"" if has_dashboard_field(fields) => ProjectPage::Dashboard,
        b"" => ProjectPage::Home,
        b"work" => ProjectPage::Work,
        b"needs" => inbox::parse_named(b"", fields)?,
        tail if tail.starts_with(b"needs/") => inbox::parse_named(tail.strip_prefix(b"needs/")?, fields)?,
        b"tasks" => tasks::parse(number_field(fields, b"task="), fields),
        tail if tail.starts_with(b"tasks/") => tasks::parse(Some(decimal(tail.strip_prefix(b"tasks/")?)?), fields),
        b"goals" => ProjectPage::Goals { filter: parse_goals(fields) },
        tail if tail.starts_with(b"talk/") => ProjectPage::Talk { task: decimal(tail.strip_prefix(b"talk/")?)? },
        b"team" => ProjectPage::Team { role: number_field(fields, b"role=") },
        b"waits" => ProjectPage::Waits { filter: parse_waits(fields) },
        b"changes" => ProjectPage::Changes,
        b"settings" => ProjectPage::Settings,
        b"settings/models" => ProjectPage::Models,
        b"settings/builders" => ProjectPage::Builders,
        tail if tail.starts_with(b"settings/roles/") => {
            ProjectPage::Role { charter: natural(tail.strip_prefix(b"settings/roles/")?)? }
        }
        tail if tail.starts_with(b"settings/rules/") => {
            let (kind, number) = segment(tail.strip_prefix(b"settings/rules/")?);
            let kind = natural(kind)?;
            if kind != 1 && kind != 2 {
                return None;
            }
            ProjectPage::Rule { kind, number: natural(number)? }
        }
        b"settings/repositories" => ProjectPage::Repositories,
        b"ask" => ProjectPage::Ask,
        b"tell" => ProjectPage::Tell,
        b"adopt" => ProjectPage::Adopt,
        _ => return None,
    })
}

fn has_dashboard_field(query: &[u8]) -> bool {
    let mut rest = query;
    for _ in 0..query.len() {
        let end = skein_lib::bytes::find(rest, b"&").unwrap_or(rest.len());
        let (field, next) = rest.split_at_checked(end).expect("separator in query");
        if field == DASHBOARD_FIELD {
            return true;
        }
        let Some(next) = next.strip_prefix(b"&") else { return false };
        rest = next;
    }
    false
}

fn parse_chats(query: &[u8]) -> ChatsFilter {
    let mut filter = ChatsFilter::All;
    let mut rest = query;
    for _ in 0..query.len() {
        if rest.is_empty() {
            break;
        }
        let end = skein_lib::bytes::find(rest, b"&").unwrap_or(rest.len());
        let field = rest.get(..end).expect("separator in query");
        rest = rest.get(end..).expect("separator in query").strip_prefix(b"&").unwrap_or(b"");
        if filter == ChatsFilter::All {
            filter = match field {
                b"state=live" => ChatsFilter::Live,
                b"state=closed" => ChatsFilter::Closed,
                _ => ChatsFilter::All,
            };
        }
    }
    filter
}

const WAIT_KINDS: [(WaitKind, &[u8]); 12] = [
    (WaitKind::Party, b"party"),
    (WaitKind::Question, b"question"),
    (WaitKind::Dependency, b"dependency"),
    (WaitKind::Resource, b"resource"),
    (WaitKind::Account, b"account"),
    (WaitKind::Host, b"host"),
    (WaitKind::Delegate, b"delegate"),
    (WaitKind::News, b"news"),
    (WaitKind::Step, b"step"),
    (WaitKind::Room, b"room"),
    (WaitKind::Turn, b"turn"),
    (WaitKind::SignOff, b"sign-off"),
];

fn print_waits(name: &[u8], filter: WaitsFilter) -> Box<[u8]> {
    let mut kind = b"".as_slice();
    for (value, name) in WAIT_KINDS {
        if filter.kind == Some(value) {
            kind = name;
            break;
        }
    }
    let due = Decimal::of(u64::from(filter.due.unwrap_or(0)));
    concat(&[
        b"/",
        name,
        b"/waits",
        if kind.is_empty() { b"" } else { b"?kind=" },
        kind,
        if !filter.mine {
            b""
        } else if kind.is_empty() {
            b"?mine=1"
        } else {
            b"&mine=1"
        },
        if filter.due.is_none() {
            b""
        } else if kind.is_empty() && !filter.mine {
            b"?due="
        } else {
            b"&due="
        },
        if filter.due.is_some() { due.as_bytes() } else { b"" },
    ])
}

fn parse_waits(query: &[u8]) -> WaitsFilter {
    let mut filter = WaitsFilter::ALL;
    let mut rest = query;
    for _ in 0..query.len() {
        if rest.is_empty() {
            break;
        }
        let end = skein_lib::bytes::find(rest, b"&").unwrap_or(rest.len());
        let field = rest.get(..end).expect("separator in query");
        rest = rest.get(end..).expect("separator in query").strip_prefix(b"&").unwrap_or(b"");
        if field == b"mine=1" {
            filter.mine = true;
        } else if filter.kind.is_none()
            && let Some(name) = field.strip_prefix(b"kind=")
        {
            for (kind, key) in WAIT_KINDS {
                if name == key {
                    filter.kind = Some(kind);
                    break;
                }
            }
        } else if filter.due.is_none()
            && let Some(value) = field.strip_prefix(b"due=")
            && let Some(seconds) = natural(value)
            && seconds <= WAIT_DUE_MAX
        {
            filter.due = Some(seconds);
        }
    }
    filter
}

fn number_field(query: &[u8], prefix: &[u8]) -> Option<u64> {
    let mut rest = query;
    for _ in 0..query.len() {
        if rest.is_empty() {
            break;
        }
        let end = skein_lib::bytes::find(rest, b"&").unwrap_or(rest.len());
        let field = rest.get(..end).expect("separator in query");
        rest = rest.get(end..).expect("separator in query").strip_prefix(b"&").unwrap_or(b"");
        if let Some(value) = field.strip_prefix(prefix)
            && let Some(number) = decimal(value)
        {
            return Some(number);
        }
    }
    None
}

fn parse_goals(query: &[u8]) -> GoalsFilter {
    let mut rest = query;
    for _ in 0..query.len() {
        if rest.is_empty() {
            break;
        }
        let end = skein_lib::bytes::find(rest, b"&").unwrap_or(rest.len());
        let field = rest.get(..end).expect("separator in query");
        rest = rest.get(end..).expect("separator in query").strip_prefix(b"&").unwrap_or(b"");
        if field == b"state=needs" {
            return GoalsFilter::Needs;
        }
        if field == b"state=live" {
            return GoalsFilter::Live;
        }
        if field == b"state=ended" {
            return GoalsFilter::Ended;
        }
    }
    GoalsFilter::All
}

fn print_filter(base: &[u8], filter: Filter, extra: &[u8], value: &[u8]) -> Box<[u8]> {
    let project = Decimal::of(u64::from(filter.project.unwrap_or(0)));
    let goal = Decimal::of(filter.goal.unwrap_or(0));
    let kind = match filter.kind {
        Some(Kind::Proposal) => b"proposal".as_slice(),
        Some(Kind::Question) => b"question".as_slice(),
        Some(Kind::Held) => b"held".as_slice(),
        Some(Kind::PersonTask) => b"person-task".as_slice(),
        None => b"".as_slice(),
    };
    let fields = [
        (b"project=".as_slice(), project.as_bytes(), filter.project.is_some()),
        (b"kind=".as_slice(), kind, filter.kind.is_some()),
        (b"goal=".as_slice(), goal.as_bytes(), filter.goal.is_some()),
        (extra, value, !extra.is_empty()),
    ];
    let mut size = base.len();
    for (name, value, set) in fields {
        if set {
            size = size.checked_add(1).expect("query fits usize");
            size = size.checked_add(name.len()).expect("query fits usize");
            size = size.checked_add(value.len()).expect("query fits usize");
        }
    }
    let mut path = Writer::new(size);
    path.put(base).expect("inbox path fits");
    let mut separator = b"?";
    for (name, value, set) in fields {
        if set {
            path.put(separator).expect("separator fits");
            path.put(name).expect("field name fits");
            path.put(value).expect("field value fits");
            separator = b"&";
        }
    }
    path.finish()
}

fn parse_filter(query: &[u8]) -> Filter {
    let mut filter = Filter::ALL;
    let mut rest = query;
    for _ in 0..query.len() {
        if rest.is_empty() {
            break;
        }
        let end = skein_lib::bytes::find(rest, b"&").unwrap_or(rest.len());
        let field = rest.get(..end).expect("separator in query");
        rest = rest.get(end..).expect("separator in query").strip_prefix(b"&").unwrap_or(b"");
        let Some(split) = skein_lib::bytes::find(field, b"=") else {
            continue;
        };
        let name = field.get(..split).expect("separator in field");
        let value = field.get(split..).expect("separator in field").strip_prefix(b"=").expect("field separator");
        match name {
            b"project" if filter.project.is_none() => filter.project = project_decimal(value),
            b"goal" if filter.goal.is_none() => filter.goal = decimal(value),
            b"kind" if filter.kind.is_none() => {
                filter.kind = match value {
                    b"proposal" => Some(Kind::Proposal),
                    b"question" => Some(Kind::Question),
                    b"held" => Some(Kind::Held),
                    b"person-task" => Some(Kind::PersonTask),
                    _ => None,
                };
            }
            _ => {}
        }
    }
    filter
}

fn segment(path: &[u8]) -> (&[u8], &[u8]) {
    let split = skein_lib::bytes::find(path, b"/").unwrap_or(path.len());
    let first = path.get(..split).expect("separator in path");
    let rest = path.get(split..).expect("separator in path").strip_prefix(b"/").unwrap_or(b"");
    (first, rest)
}

fn decimal(bytes: &[u8]) -> Option<u64> {
    if bytes.is_empty() || bytes.len() > DECIMAL_BYTES || (bytes.len() > 1 && bytes.starts_with(b"0")) {
        return None;
    }
    let mut value = 0_u64;
    for byte in bytes {
        if !byte.is_ascii_digit() {
            return None;
        }
        value = value.checked_mul(10)?.checked_add(u64::from(byte.checked_sub(b'0')?))?;
    }
    Some(value)
}

fn natural(bytes: &[u8]) -> Option<u32> {
    let number = project_decimal(bytes)?;
    if number == 0 { None } else { Some(number) }
}

fn project_decimal(bytes: &[u8]) -> Option<u32> {
    let number = decimal(bytes)?;
    u32::try_from(number).ok()
}

fn welcome_step(query: &[u8]) -> Step {
    let mut step = Step::Welcome;
    let mut seen = false;
    let mut rest = query;
    for _ in 0..query.len() {
        if rest.is_empty() {
            break;
        }
        let end = skein_lib::bytes::find(rest, b"&").unwrap_or(rest.len());
        let field = rest.get(..end).expect("separator in query");
        rest = rest.get(end..).expect("separator in query").strip_prefix(b"&").unwrap_or(b"");
        if let Some(value) = field.strip_prefix(b"at=") {
            if seen {
                continue;
            }
            (step, seen) = match value {
                b"welcome" => (Step::WelcomeAsked, true),
                b"forge" => (Step::Forge { forge: forge_choice(query) }, true),
                b"model" => (Step::Model { way: parse_way(query) }, true),
                b"ready" => (Step::Ready, true),
                _ => (Step::Welcome, false),
            };
        }
    }
    step
}

fn print_choice(base: &[u8], choice: Option<Choice>, separator: &[u8]) -> Box<[u8]> {
    let Some(choice) = choice else { return base.into() };
    let digits;
    let value = match choice {
        Choice::Forge(number) => {
            digits = Decimal::of(u64::from(number));
            digits.as_bytes()
        }
        Choice::GitHub => b"github",
        Choice::Owned => b"owned",
        Choice::Managed => b"managed",
        Choice::Elsewhere => b"elsewhere",
    };
    let size = base
        .len()
        .checked_add(separator.len())
        .expect("choice path fits")
        .checked_add(value.len())
        .expect("choice path fits");
    let mut out = Writer::new(size);
    for part in [base, separator, value] {
        out.put(part).expect("measured choice path");
    }
    out.finish()
}
fn forge_choice(query: &[u8]) -> Option<Choice> {
    let mut rest = query;
    let mut choice = None;
    for _ in 0..query.len() {
        if rest.is_empty() {
            break;
        }
        let end = skein_lib::bytes::find(rest, b"&").unwrap_or(rest.len());
        let field = rest.get(..end).expect("separator in query");
        rest = rest.get(end..).expect("separator in query").strip_prefix(b"&").unwrap_or(b"");
        if let Some(value) = field.strip_prefix(b"forge=") {
            if choice.is_some() {
                continue;
            }
            // A value that doesn't read is dropped, so a repeat after it is the first that reads (client/web/addresses.md, 1).
            choice = if value == b"github" {
                Some(Choice::GitHub)
            } else if value == b"owned" {
                Some(Choice::Owned)
            } else if value == b"managed" {
                Some(Choice::Managed)
            } else if value == b"elsewhere" {
                Some(Choice::Elsewhere)
            } else {
                match decimal(value) {
                    Some(value) => match u16::try_from(value) {
                        Ok(value) => Some(Choice::Forge(value)),
                        Err(_) => None,
                    },
                    None => None,
                }
            };
        }
    }
    choice
}

fn print_way(base: &[u8], way: Option<ModelWay>, separator: &[u8]) -> Box<[u8]> {
    let Some(way) = way else { return skein_lib::bytes::copy_of(base) };
    let provider = Decimal::of(u64::from(way.provider));
    let kind = match way.kind {
        WayKind::SignIn => b"sign-in".as_slice(),
        WayKind::Program => b"program",
        WayKind::Key => b"key",
    };
    let source = match (way.kind, way.source) {
        (WayKind::SignIn, Some(source)) => Some(Decimal::of(u64::from(source))),
        _ => None,
    };
    let (source_name, source_value) = match &source {
        Some(source) => (b"&source=".as_slice(), source.as_bytes()),
        None => (b"".as_slice(), b"".as_slice()),
    };
    let parts = [base, separator, b"provider=", provider.as_bytes(), b"&way=", kind, source_name, source_value];
    let mut size = 0_usize;
    for part in parts {
        size = size.checked_add(part.len()).expect("way address fits");
    }
    let mut path = Writer::new(size);
    for part in parts {
        path.put(part).expect("measured way fits");
    }
    path.finish()
}
fn parse_way(query: &[u8]) -> Option<ModelWay> {
    let mut provider = None;
    let mut kind = None;
    let mut source = None;
    let mut rest = query;
    for _ in 0..query.len() {
        if rest.is_empty() {
            break;
        }
        let end = skein_lib::bytes::find(rest, b"&").unwrap_or(rest.len());
        let field = rest.get(..end).expect("separator in query");
        rest = rest.get(end..).expect("separator in query").strip_prefix(b"&").unwrap_or(b"");
        if let Some(value) = field.strip_prefix(b"provider=") {
            if provider.is_none() {
                provider = project_decimal(value);
            }
        } else if let Some(value) = field.strip_prefix(b"source=") {
            if source.is_none() {
                source = project_decimal(value);
            }
        } else if let Some(value) = field.strip_prefix(b"way=")
            && kind.is_none()
        {
            kind = match value {
                b"sign-in" => Some(WayKind::SignIn),
                b"program" => Some(WayKind::Program),
                b"key" => Some(WayKind::Key),
                _ => None,
            };
        }
    }
    let kind = kind?;
    Some(ModelWay { provider: provider?, kind, source: if kind == WayKind::SignIn { source } else { None } })
}

/// A public page, its identifiers public ones (jig/docs/design/domain/people/public-reading.md, 8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Public {
    Projects,
    Board { project: u64 },
    Task { project: u64, task: u64 },
    Landings { project: u64 },
    Landing { project: u64, task: u64 },
}

/// A public page's canonical path (temper/docs/design/client/web/public.md, 1).
#[must_use]
pub fn print_public(page: &Public) -> Box<[u8]> {
    let (project, tail, task) = match *page {
        Public::Projects => return b"/public".as_slice().into(),
        Public::Board { project } => (project, b"".as_slice(), None),
        Public::Task { project, task } => (project, b"/tasks/".as_slice(), Some(task)),
        Public::Landings { project } => (project, b"/landings".as_slice(), None),
        Public::Landing { project, task } => (project, b"/landings/".as_slice(), Some(task)),
    };
    let project = public_digits(project);
    let task_digits = public_digits(task.unwrap_or(0));
    let task = if task.is_some() { task_digits.as_slice() } else { b"" };
    let parts = [b"/public/projects/".as_slice(), project.as_slice(), tail, task];
    let mut size = 0_usize;
    for part in parts {
        size = size.checked_add(part.len()).expect("public path fits");
    }
    let mut path = Writer::new(size);
    for part in parts {
        path.put(part).expect("measured public path");
    }
    path.finish()
}

fn parse_public(path: &[u8]) -> Option<Public> {
    if path == b"/public" {
        return Some(Public::Projects);
    }
    let rest = path.strip_prefix(b"/public/projects/")?;
    let (project, rest) = segment(rest);
    let project = public_id(project)?;
    let page = if rest.is_empty() {
        Public::Board { project }
    } else {
        let (kind, rest) = segment(rest);
        match (kind, rest) {
            (b"landings", b"") => Public::Landings { project },
            (b"landings", task) => Public::Landing { project, task: public_id(task)? },
            (b"tasks", task) => Public::Task { project, task: public_id(task)? },
            _ => return None,
        }
    };
    if print_public(&page).as_ref() == path { Some(page) } else { None }
}
fn public_id(bytes: &[u8]) -> Option<u64> {
    if bytes.len() != 16 {
        return None;
    }
    let mut id = 0_u64;
    for byte in bytes {
        let digit = match byte {
            b'0'..=b'9' => byte.checked_sub(b'0')?,
            b'a'..=b'f' => byte.checked_sub(b'a')?.checked_add(10)?,
            _ => return None,
        };
        id = id.checked_mul(16)?.checked_add(u64::from(digit))?;
    }
    Some(id)
}

fn public_digits(id: u64) -> [u8; 16] {
    const HEX: &[u8] = b"0123456789abcdef";
    let mut digits = [0; 16];
    for (byte, pair) in id.to_be_bytes().iter().zip(digits.as_chunks_mut::<2>().0.iter_mut()) {
        for (digit, nibble) in pair.iter_mut().zip([byte >> 4_u8, byte & 15_u8]) {
            *digit = *HEX.get(usize::from(nibble)).expect("nibble in hex alphabet");
        }
    }
    digits
}

/// The approval page's code as shown (client/web/addresses.md, 1).
#[must_use]
pub fn print_approve(code: Option<jig_client::ApprovalCode>) -> Box<[u8]> {
    let Some(code) = code else { return b"/terminal".as_slice().into() };
    let base = b"/terminal?code=";
    let shown = code.shown();
    let size = base.len().checked_add(shown.len()).expect("approval path fits");
    let mut out = Writer::new(size);
    out.put(base).expect("measured approval path");
    out.put(&shown).expect("measured approval code");
    out.finish()
}
fn approve_code(query: &[u8]) -> Option<jig_client::ApprovalCode> {
    let mut rest = query;
    for _ in 0..query.len() {
        if rest.is_empty() {
            break;
        }
        let end = skein_lib::bytes::find(rest, b"&").unwrap_or(rest.len());
        let field = rest.get(..end).expect("separator in query");
        rest = rest.get(end..).expect("separator in query").strip_prefix(b"&").unwrap_or(b"");
        if let Some(value) = field.strip_prefix(b"code=")
            && let Some(code) = jig_client::ApprovalCode::parse(value)
        {
            return Some(code);
        }
    }
    None
}
