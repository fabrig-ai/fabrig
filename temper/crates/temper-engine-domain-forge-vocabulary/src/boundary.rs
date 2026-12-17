//! Values crossing the connector top's parent boundary. Durable records are
//! whole rows: the parent saves them in the decision and only then sends
//! `Committed` for a new outbox entry (jig's domain/connectors-effects.md, 1.2).
use alloc::boxed::Box;
use jig_domain_contract::settings::Budgets;
use jig_domain_core_vocabulary::tasks::NewsClass;
use skein_lib::{List, Token};
use temper_engine_domain_forge_change as change;
use temper_engine_domain_forge_issues as issues;
use temper_engine_domain_forge_landing as landing;

fn recorded_reviews(
    way: Option<&crate::change_way::ChangeWay>,
    retained: &[change::CappedReview],
) -> Box<[change::CappedReview]> {
    let Some(way) = way else { return Box::new([]) };
    let mut reviews = List::with_capacity(u32::try_from(way.gates.len()).expect("way bounds its named gates"));
    for (index, gate) in way.gates.iter().enumerate() {
        let Some(max_verdicts) = gate.max_verdicts else { continue };
        let number = crate::change_way::way_gate_number(index);
        let mut progress =
            change::CappedReview { number, max_verdicts, spent: 0, evidence: change::ReviewEvidence::None };
        for saved in retained {
            if saved.number == number {
                progress.spent = saved.spent.min(max_verdicts);
                progress.evidence = saved.evidence;
                break;
            }
        }
        reviews.push(progress).expect("one progress entry per capped named gate");
    }
    reviews.into_boxed()
}

/// A pull request whose context the connector gathers for a run brief.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BriefItem {
    /// Its repository in the deployment's adopted set.
    pub repository: u32,
    /// Its provider number.
    pub number: u64,
}

/// A pinned head for one brief read.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BriefCommit(pub [u8; 32]);

/// A charter's document to gather (temper/docs/design/protocol/configuration/settings.md, 6).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct BriefDocument {
    pub host: Box<[u8]>,
    pub owner: Box<[u8]>,
    pub name: Box<[u8]>,
    /// The branch's segments joined by `/`.
    pub branch: Box<[u8]>,
    pub path: Box<[u8]>,
    pub heading: Option<Box<[u8]>>,
}

/// Which forge context the connector owns for a brief.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum BriefSource {
    /// A document at its branch head.
    Document,
    /// Failed checks and their logs on a pinned head.
    Ci { item: BriefItem, head: BriefCommit },
    /// A copy's landing failure, read only while the matching repair still waits.
    CopyLandingRepair { holder: u64, change: u64, ask: u32 },
    /// Reviews and remarks on a pinned head.
    Reviews { item: BriefItem, head: BriefCommit },
    /// A person's request at the reviewed head, pinned to the change's head (domain/forge/change/repairs.md).
    Request { item: BriefItem, head: BriefCommit, reviewed: BriefCommit },
    /// A pull request against its base at a pinned head.
    Pull { item: BriefItem, head: BriefCommit },
    /// A change or landing prefix read by commit (domain/forge/change/direct.md, 5).
    Change { task: u64, head: BriefCommit, base: Option<BriefCommit> },
    /// A direct repair's own gate remarks, with no forge reviews.
    ChangeReviews { task: u64, head: BriefCommit },
    /// A direct repair's retained landing failure, not a read of a pull request.
    ChangeLandingFailure { task: u64, head: BriefCommit },
    /// A goal's design delivery and plan, or why a task can only read its project's adopted home.
    Home { repository: skein_forge::api::Repository, design: bool, dot_goal: DotGoal, documents: Option<u64> },
    /// The documents appearing in this workspace.
    Documents { directory: u64, from: DocumentsBrief },
    /// A chat's documents and file directories in workspace order.
    ChatFiles { documents: Option<u64>, received: Box<[u8]>, to_hand: Box<[u8]>, hand: crate::workspace::HandBounds },
    /// The chat's exits from the project's newest good ways revision.
    Exits { project: u32, documents: Option<u64>, budgets: Budgets },
    /// A role's grant, applied to the project's newest good ways revision.
    Ways { project: u32, grant: BriefGrant },
    /// The delegate edges of this task's recipe in its work's record.
    Recipes { delegates: Box<[BriefRecipe]> },
    /// A snapshot of routed finding lines at plan time, with the total before cuts.
    Findings { lines: Box<[u8]>, count: u64 },
    /// The worded items of a decided table, with complete lines in order.
    DecidedItems { lines: Box<[u8]> },
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum BriefGrant {
    ProjectDefault,
    Named(Box<[Box<[u8]>]>),
    Fault(Box<[u8]>),
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct BriefRecipe {
    pub name: Box<[u8]>,
    pub subject: &'static [u8],
    pub at_most: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DocumentsBrief {
    Chat,
    Work,
    Goal(BriefCommit),
    Handed(HandedDocuments),
}

/// The immutable offer snapshot named by the change's bytes parameter.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct HandedDocuments {
    pub task: u64,
    pub commit: skein_forge::api::Commit,
}

/// The connector's bounded section, or a failed gather.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum BriefRead {
    /// The bytes the connector rendered, and bytes left out at its read bound.
    Got { bytes: Box<[u8]>, left: u64 },
    /// The pinned section could not be read.
    Failed(crate::BriefUnread),
}

/// A resource of one configured forge repository (domain/forge/README.md, section 2).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Name {
    pub forge: u16,
    pub repository: u32,
    pub what: What,
}
/// The kind and identity within a repository.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum What {
    /// The repository itself.
    Repository,
    /// A branch's path segments.
    Branch(Box<[Box<[u8]>]>),
    /// A numbered pull request.
    Pull(u64),
    /// A numbered issue.
    Issue(u64),
}
/// What the project may do on an adopted repository.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Role {
    /// Temper owns the repository.
    Owned,
    /// Temper may contribute and land in it.
    Adopted,
    /// Temper contributes through a fork.
    Fork,
    /// Temper reads but never writes.
    Context,
}
/// Capabilities observed when the repository was adopted, narrowed on refusal.
#[expect(clippy::struct_excessive_bools, reason = "the forge has independent effect kinds")]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Kinds {
    pub read: bool,
    pub push: bool,
    pub open: bool,
    pub land: bool,
    pub review: bool,
    pub status: bool,
    pub comment: bool,
    pub issue: bool,
    pub branch: bool,
}
/// Forge read grants (domain/forge/README.md, section 2).
pub const READ_KINDS: [u16; 1] = [1];

/// Forge grants needed by the change procedure (domain/forge/effects.md, section 1 and domain/forge/change/README.md).
pub const CHANGE_KINDS: [u16; 7] = [2, 3, 4, 10, 11, 12, 17];

/// One adopted repository, with provider name and project ownership.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Repository {
    pub project: u32,
    /// Other projects reading this repository (domain/forge/follows.md, 8).
    pub contexts: Box<[u32]>,
    /// This project's selected repository for goal issue projections and chats' saved work.
    pub home: bool,
    pub provider: skein_forge::api::Repository,
    pub host: Box<[u8]>,
    pub owner: Box<[u8]>,
    pub name: Box<[u8]>,
    pub prefix: Box<[u8]>,
    pub role: Role,
    /// Whether this repository runs CI; absence of a status never selects this policy.
    pub ci: bool,
    /// Blocking project check gates used when CI is absent.
    pub checks: Box<[u32]>,
    pub kinds: Kinds,
    pub protection: Protection,
    pub settings: skein_forge::api::Settings,
    /// The landing branch the adoption names, never empty (temper/docs/design/domain/forge/adoption.md, 12).
    pub landing: Box<[u8]>,
    /// CI workflow file names (temper/docs/design/domain/forge/adoption.md, 11).
    pub workflows: Box<[Box<[u8]>]>,
    pub refusals: Box<[TrainRefusal]>,
}

/// A train's forming episode (temper/docs/design/domain/landing-forming.md, 3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TrainRefusal {
    pub branch: Box<[u8]>,
    pub since: skein_lib::Wall,
    pub cause: FormingRefusal,
}

pub const FORMING_REASON_BYTES: u32 = 256;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum FormingRefusal {
    Landings,
    Jig { number: u64, why: Box<[u8]>, retry: skein_lib::Wall },
}

impl Repository {
    /// This project's adoption role (domain/forge/follows.md, 8).
    #[must_use]
    pub fn role_for(&self, project: u32) -> Option<Role> {
        if self.project == project {
            Some(self.role)
        } else if self.contexts.contains(&project) {
            Some(Role::Context)
        } else {
            None
        }
    }

    /// Project-scoped facts; context never carries a writer's home or effects.
    #[must_use]
    pub fn for_project(&self, project: u32) -> Option<Self> {
        let role = self.role_for(project)?;
        let mut row = self.clone();
        row.project = project;
        row.role = role;
        if role == Role::Context {
            row.home = false;
            row.kinds = Kinds {
                read: self.kinds.read,
                push: false,
                open: false,
                land: false,
                review: false,
                status: false,
                comment: false,
                issue: false,
                branch: false,
            };
        }
        Some(row)
    }
}
/// The git identity a forge's repositories are pushed and fetched with: an
/// application credential numbered by the deployment's configuration
/// (protocol/credentials.md, "each repository to a git identity").
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct GitIdentity {
    pub forge: u16,
    pub credential: u32,
}
/// Protection as observed by this writer at adoption.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Protection {
    /// The writer could not read protection.
    Unknown,
    /// No applicable rule exists.
    Absent,
    /// An applicable rule was read.
    Rule(skein_forge::api::Protection),
}
/// The caller's request to adopt an existing repository.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Adoption {
    pub project: u32,
    /// Select this repository as the project's home if it has none yet.
    pub home: bool,
    pub forge: u16,
    pub host: Box<[u8]>,
    pub owner: Box<[u8]>,
    pub name: Box<[u8]>,
    pub prefix: Box<[u8]>,
    pub role: Role,
    pub landing: Box<[u8]>,
    pub ci: bool,
    pub checks: Box<[u32]>,
}
/// The source of a guarded first-home adoption (domain/forge/adoption.md, 1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FirstSource {
    Made,
    Selected { installation: u64, repository: u64 },
}
/// A project-scoped first-home request. The service supplies the forge host.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct AdoptFirst {
    pub project: u32,
    pub forge: u16,
    pub host: Box<[u8]>,
    pub owner: Box<[u8]>,
    pub name: Box<[u8]>,
    pub source: FirstSource,
}
/// A FORGE request admitted by the core (client/engine.md).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Ask {
    DismissMaking {
        forge: u16,
        org: Box<[u8]>,
        name: Box<[u8]>,
        into: Option<u32>,
    },
    MakeRepository {
        forge: u16,
        org: Box<[u8]>,
        name: Box<[u8]>,
        from: crate::MakeFrom,
        into: Option<crate::MakeInto>,
    },
    Adopt(Adoption),
    AdoptFirst(AdoptFirst),
    SetUp {
        forge: Making,
        first: SetUpFirst,
    },
    RemoveForge {
        forge: u16,
    },
    StartPlayground,
    EndPlayground,
    SendFile(crate::SendFile),
    FilePiece(crate::FilePiece),
    Connect {
        forge: Making,
        how: How,
    },
    Install {
        forge: u16,
        back: Option<Box<[u8]>>,
    },
    LinkClient {
        forge: u16,
        client: Option<Box<[u8]>>,
    },
    Accept {
        forge: u16,
        installation: core::num::NonZeroU64,
    },
    Reachable {
        forge: u16,
        installation: Option<u64>,
        page: u32,
    },
    WelcomeRepository {
        forge: u16,
        installation: u64,
    },
    /// A GitHub App's new key or a connected Forgejo's new tokens, carried (client/forge/records.md).
    Replace {
        forge: u16,
    },
}
/// The first repository requested when connecting a Forgejo (client/engine.md).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FirstAsk {
    pub org: Box<[u8]>,
    pub repository: Box<[u8]>,
    pub label: Box<[u8]>,
}
/// The public connect's input; credentials remain carried handles.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum How {
    ForgejoAdmin {
        first: Option<FirstAsk>,
    },
    GitHubApp {
        app: core::num::NonZeroU64,
        read_only: bool,
    },
    GitHubManifest {
        back: Option<Box<[u8]>>,
    },
    /// A connected Forgejo's bot's tokens, carried (protocol/setup/README.md, section 4).
    ForgejoTokens,
}
/// The App records' provenance since this engine started (client/forge/records.md).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AppWay {
    Manifest,
    Pasted,
}
/// A retained application answer; adoption and making outcomes are durable.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Answered {
    Tier(Result<(), crate::TierRefusal>),
    Follow(Option<Box<[u8]>>),
    Make(MakeAnswer),
    Adopt(ApplicationOutcome),
    WaysRefused { faults: Box<[Box<[u8]>]>, past: u32 },
    Work(WorkOutcome),
    SetUp(SetUpAnswer),
    RemoveForge(RemoveAnswer),
    StartPlayground(StartAnswer),
    EndPlayground(EndAnswer),
    StartTour(crate::playground_story::TourStart),
    File(crate::FileAnswer),
    Connect(ConnectAnswer),
    Install(InstallAnswer),
    LinkAccount(LinkAccountAnswer),
    Accept(AcceptAnswer),
    Reachable(ReachableAnswer),
    Dismiss(crate::DismissAnswer),
    Attend(crate::AttendAnswer),
    Looked(crate::LookedAnswer),
    SetDial(crate::SetDialAnswer),
    Overturn(crate::OverturnAnswer),
    Device(crate::DeviceAnswer),
    FileFinding(crate::FileFindingAnswer),
    HandFinding(crate::HandFindingAnswer),
    AnswerFinding(crate::AnswerFindingAnswer),
    TriageFinding(crate::TriageFindingAnswer),
}
/// Making admission (temper/docs/design/domain/forge/adoption.md, 9).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MakeAnswer {
    Kept,
    Refused(crate::MakeRefusal),
}
/// Public forge admission refusals (client/engine.md).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ForgeRefusal {
    Role,
    NoSuchForge,
    NotTaken,
    Connected,
    NotConnected,
    Busy,
    NoKey,
    /// A first repository's organization named as the bot's login: Forgejo's users and organizations
    /// share names (protocol/setup/reconcile.md, 5).
    FirstIsBot,
    Full(ForgeFull),
}

/// The configured capacity of a forge admission table (temper/docs/design/client/forge/records-requests.md, 1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ForgeFull {
    pub table: ForgeTable,
    pub figure: u32,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ForgeTable {
    Forges,
    SetupRuns,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ConnectAnswer {
    Connecting,
    Link(Box<[u8]>),
    Refused(ForgeRefusal),
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum InstallAnswer {
    Link(Box<[u8]>),
    Connecting,
    Refused(ForgeRefusal),
}
/// A person's request to start or finish a link (adoption-person.md, 4).
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct LinkAccount {
    pub forge: u16,
    pub code: Option<Box<[u8]>>,
}
impl core::fmt::Debug for LinkAccount {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("LinkAccount").field("forge", &self.forge).field("finishing", &self.code.is_some()).finish()
    }
}

/// The connector's answer to configuring or making a person's link (adoption-person.md, 4).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum LinkAccountAnswer {
    ClientKept,
    Link(LinkStartAddress),
    Linked { forge: u16, user: u64, login: Box<[u8]>, host: Box<[u8]>, was: Option<u64>, from: Option<u64> },
    ForgeRefused(ForgeRefusal),
    Refused(LinkRefusal),
}

/// An authorization address can be handed to the caller but not logged.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct LinkStartAddress(pub Box<[u8]>);
impl core::fmt::Debug for LinkStartAddress {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("LinkStartAddress([redacted])")
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LinkRefusal {
    NotAPerson,
    NotOffered,
    InvalidClient,
    NoClient,
    NoWeb,
    Busy,
    UnknownCode,
    Writer,
    Full,
}

/// The service's answer to a person's Forgejo authorization start (adoption-person.md, 4).
#[derive(Clone, PartialEq, Eq, Hash)]
pub enum LinkStart {
    Address(Box<[u8]>),
    Busy,
    NoWeb,
}
impl core::fmt::Debug for LinkStart {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::Address(_) => "Address([redacted])",
            Self::Busy => "Busy",
            Self::NoWeb => "NoWeb",
        })
    }
}

/// The identity the service checked and handed to the person who started.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum LinkEvidence {
    User { person: u64, user: u64, login: Box<[u8]> },
    Unknown,
}

/// An existing installation, verified and retained by the setup host.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum AcceptAnswer {
    Accepted { installation: u64 },
    Refused(ForgeRefusal),
    ForgeRefused(AdoptionRefusal),
}
/// A picker answer lives beside the public links, never in the store.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ReachableAnswer {
    Page(Page),
    WelcomeRepository { forge: u16, installation: u64, row: Option<Reached> },
    Refused(ForgeRefusal),
    ForgeRefused(AdoptionRefusal),
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Page {
    pub rows: Box<[Reached]>,
    pub more: bool,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Reached {
    pub id: u64,
    pub owner_id: u64,
    pub owner: Box<[u8]>,
    pub name: Box<[u8]>,
    pub private: bool,
}
/// The start is answered *running* at the configured answer boundary, or
/// *start failed* if a preceding act refuses (protocol/setup/playground.md, 2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum StartAnswer {
    Running,
    NotOffered,
    Failed(StartFailure),
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum StartFailure {
    Group { why: Box<[u8]> },
    Account,
    Adoption,
    NotConnected,
}
/// The playground's scripted provider, story and start deadline (temper/docs/design/protocol/setup/playground.md).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct PlaygroundConfig {
    pub provider: u32,
    pub deadline: skein_lib::Duration,
    pub story: crate::playground_story::Story,
}
/// The reset's acts (temper/docs/design/protocol/setup/playground.md).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ResetAct {
    RemoveProject { project: u32 },
    RemoveAccount { account: u32 },
}
/// The setup request's one answer, independent of its later course.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SetUpAnswer {
    SettingUp,
    Refused(SetUpRefusal),
}
/// The configured forge provider (domain/forge/adoption-connection.md, 1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    Forgejo,
    GitHub,
}
/// How the deployment connects to its forge.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Mode {
    Connected,
    Managed,
    Owned,
    Fake,
}
/// Public owned-forge startup details (protocol/setup/owned.md, 5).
/// The password field is an absolute file path, never the password itself.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Owned {
    pub forgejo: Box<[u8]>,
    pub runner: Option<Box<[u8]>>,
    pub password: Box<[u8]>,
}
/// Public startup configuration, without credentials.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Configured {
    /// The records-only managed string form accepts an admin paste.
    pub admin_connect: bool,
    /// The setup entry's bot login; empty for a forge with no setup entry.
    pub bot: Box<[u8]>,
    pub owned: Option<Owned>,
    /// Pull-address base, empty when the configured git base cannot fit the address bound.
    pub git: Box<[u8]>,
    pub web: Option<Box<[u8]>>,
    pub read_only: bool,
    pub number: u16,
    pub kind: Kind,
    pub mode: Mode,
    /// The configuration's `start: asked`; false is the ordinary automatic start.
    pub asked: bool,
}
/// Where a forge's API is reached (temper/docs/design/protocol/forge/engine.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Address {
    pub host: Box<[u8]>,
    pub port: u16,
    pub tls: Option<Box<[u8]>>,
}
/// A forge's API, remote base and pages (temper/docs/design/protocol/forge/engine.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Place {
    pub api: Address,
    pub git: Box<[u8]>,
    pub web: Option<Box<[u8]>>,
}
/// The machine's places (temper/docs/design/protocol/configuration/engine.md).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Machine {
    pub github: Place,
    pub github_git_program: Option<Box<[u8]>>,
}
/// The bot's login and commit author (temper/docs/design/protocol/forge/engine.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Bot {
    pub login: Box<[u8]>,
    pub name: Box<[u8]>,
    pub email: Box<[u8]>,
}
/// The first repository's intent (temper/docs/design/protocol/forge/engine.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct EmptyIntent {
    pub playground: bool,
    pub sample: bool,
    pub org: Box<[u8]>,
    pub repository: Box<[u8]>,
    pub label: Box<[u8]>,
}
/// The set up's durable choice (temper/docs/design/protocol/setup/owned-repositories.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum FirstIntent {
    Empty(EmptyIntent),
    Copies { addresses: Box<[Box<[u8]>]> },
    Nothing,
}
/// The set up's admitted input (temper/docs/design/client/forge/records.md).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum SetUpFirst {
    Empty { org: Box<[u8]>, repository: Box<[u8]>, playground: bool, sample: bool },
    Copies { addresses: Box<[Box<[u8]>]> },
    Nothing,
}
/// The row's first-repository choice (temper/docs/design/protocol/setup/owned-repositories.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum StartsWith {
    Repository,
    Copies { addresses: Box<[Box<[u8]>]> },
    Nothing,
}
/// A forge's link to a box's one person: on this forge, that party is that user
/// (temper/docs/design/protocol/forge/engine.md, 1; temper/docs/design/domain/forge/adoption-person.md, 1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Link {
    /// The forge's user, never 0.
    pub user: u64,
    /// Jig's party, never 0.
    pub person: u64,
}

/// What setup read of the forge's person (temper/docs/design/domain/forge/adoption-person.md, 1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PersonAnswer {
    /// The person's user: a Forgejo `Reconcile`'s `Person` id or a manifest-made App's `User` account.
    Is(u64),
    /// The person's Forgejo account is gone: a `Reconcile`'s `Person` with no id.
    Gone,
    /// The App has no matching `AppMade` or its account is not a `User`.
    NotTheirs,
}

/// What happened to the forge's link (temper/docs/design/domain/forge/adoption-person.md, 1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LinkNote {
    StartUnclaimed,
    FinishUnclaimed,
    Gone,
    Writer,
    Replaced,
    Cleared,
}

/// A person's own link, kept independently of a box's link (temper/docs/design/protocol/store.md, 2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PersonLink {
    pub forge: u16,
    pub person: u64,
    pub user: u64,
    pub at: u64,
}

/// The result of a person's link decision (temper/docs/design/domain/forge/adoption-person.md, 2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Linking {
    Linked { was: Option<u64>, from: Option<u64> },
    Same,
    Writer,
    Full,
    Ended,
}

/// What a person's link decision notes (temper/docs/design/domain/forge/adoption-person.md, 2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PersonLinkNote {
    Linked { user: u64 },
    Replaced { was: u64, user: u64 },
    Taken { from: u64, user: u64 },
    Writer { user: u64 },
    Full { user: u64 },
}

/// A forge kept in the connector's store (temper/docs/design/protocol/forge/engine.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ForgeRecord {
    pub number: u16,
    pub kind: Kind,
    pub mode: Mode,
    pub state: ForgeState,
    pub place: Place,
    pub git_program: Option<Box<[u8]>>,
    pub read_only: bool,
    pub bot: Bot,
    /// The setup entry's `start: asked` (protocol/setup/init.md).
    pub asked: bool,
    pub first: Option<FirstIntent>,
    /// The forge's link to a box's person, or none (temper/docs/design/protocol/forge/engine.md, 1).
    pub person: Option<Link>,
    /// The forge's `OAuth2` application for people's own links, if configured.
    pub link_client: Option<Box<[u8]>>,
}
/// Kept, or ended with removal's answers (temper/docs/design/domain/forge/adoption-connection.md, 1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ForgeState {
    Kept,
    Ended { secrets_erased: bool, box_removed: bool },
}
/// A kept forge or a new one numbered next (temper/docs/design/protocol/forge/engine.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Making {
    Kept(u16),
    New(ForgeAsk),
}
/// A new forge's input, completed by the machine's places (temper/docs/design/protocol/configuration/engine.md).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ForgeAsk {
    GitHub,
    Owned,
    Managed {
        place: Place,
        git_program: Option<Box<[u8]>>,
    },
    /// A Forgejo of the person's connected with its bot's tokens (protocol/setup/README.md, section 4).
    Connected {
        place: Place,
        git_program: Option<Box<[u8]>>,
    },
}
/// The box group's kind (temper/docs/design/protocol/setup/box.md, 1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BoxKind {
    Owned,
    Fake,
}
/// The playground's row; no row is none (temper/docs/design/protocol/setup/playground.md).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Playground {
    pub state: PlaygroundState,
    pub forge: u16,
    pub project: Option<u32>,
    pub account: Option<u32>,
}
/// The playground's progress (temper/docs/design/protocol/setup/playground.md).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PlaygroundState {
    Starting,
    Running,
    Resetting(ResetStep),
    Laid,
}
/// The reset's ordered acts (temper/docs/design/protocol/setup/playground.md).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ResetStep {
    Project,
    Forge,
    Account,
}
/// Removal's answer (temper/docs/design/domain/forge/adoption-connection.md, 1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RemoveAnswer {
    Removed,
    Refused(ForgeRefusal),
}
/// Reset's answer (temper/docs/design/protocol/setup/playground.md).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum EndAnswer {
    Reset,
    NotOffered,
}

/// The row's setup offer, also used to admit `SetUp` (domain/forge/adoption-connection.md, 1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Offer {
    NotOffered,
    NotUnderTheBox,
    Offered,
}
#[derive(Clone, Copy, Hash, Debug, PartialEq, Eq)]
pub enum CreateStep {
    Admin,
    Org,
    Repository,
    File,
}
#[derive(Clone, Copy, Hash, Debug, PartialEq, Eq)]
pub enum FirstState {
    Making,
    Made { id: u64 },
    Failed { step: CreateStep },
}
#[derive(Clone, Copy, Hash, Debug, PartialEq, Eq)]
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
#[derive(Clone, Copy, Hash, Debug, PartialEq, Eq)]
pub enum AdminStop {
    NotAdmin,
    Refused { status: u16, stage: SetupStage },
    Unmarked,
    Other,
}
#[derive(Clone, Hash, Debug, PartialEq, Eq)]
pub struct First {
    pub playground: bool,
    pub sample: bool,
    pub org: Box<[u8]>,
    pub repository: Box<[u8]>,
    pub state: FirstState,
    pub label: Box<[u8]>,
}

/// A repository already adopted on this forge (client/forge/records.md).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct AdoptedRow {
    pub owner: Box<[u8]>,
    pub name: Box<[u8]>,
    pub project: u32,
    pub landing: Option<Box<[u8]>>,
}

/// What one forge still owes after a restart (domain/forge/catching-up.md, 5).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CatchingUp {
    pub fresh: u32,
    pub gathers: u32,
    pub ci: u32,
    pub goal_files: u32,
    pub lost_writers: u32,
    pub goal_branches: u32,
    pub uncertain: u32,
}

/// One configured forge, including its connection, offer and first repository.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Row {
    pub catching_up: Option<CatchingUp>,
    pub read_only: bool,
    pub number: u16,
    /// The host in repository resource names, including an explicit port.
    pub host: Box<[u8]>,
    pub kind: Kind,
    pub mode: Mode,
    pub connection: Connection,
    pub failed: Option<FailedStep>,
    pub fetched: Option<SetUpFetched>,
    pub offer: Offer,
    pub first: Option<First>,
    pub starts_with: StartsWith,
    pub installations: Box<[(u64, Installation)]>,
    pub installation_revision: u64,
    pub ended: Option<Box<[u8]>>,
    pub app: Option<AppWay>,
    pub web: Option<Box<[u8]>>,
    pub repositories: Box<[AdoptedRow]>,
    pub makings: Box<[crate::RepositoryMaking]>,
    pub owned: Option<Owned>,
    pub admin: bool,
    pub ended_stop: Option<AdminStop>,
}
/// The deployment's forges, ordered by number (domain/forge/adoption-connection.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Forges {
    pub rows: Box<[Row]>,
    pub full: Box<[FullTable]>,
}
/// Tables full past the report bound (protocol/service-process.md, 1.3).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FullKind {
    Outbox,
    ReadAdmission,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FullTable {
    pub table: FullKind,
    pub since: u64,
    pub words: Box<[u8]>,
}
/// The admitted repository and its observed collaborators.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Adopted {
    pub repository: Repository,
    pub collaborators: Box<[skein_forge::api::Collaborator]>,
}
/// The connector's outcome, kept under the people child's application token.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ApplicationOutcome {
    Follow(Option<Box<[u8]>>),
    Adopted(AdoptedRepository),
    CoreRefused(jig_domain_core_vocabulary::people::Refusal),
    ForgeRefused(AdoptionRefusal),
    MakeKept,
    MakeRefused(crate::MakeRefusal),
    Opened { task: u64 },
    OpenRefused(OpenRefusal),
    Work(WorkOutcome),
    File(crate::FileAnswer),
    OfferLanding { task: u64 },
    LandRefused { task: u64, offer: u32, reason: LandRefusal },
    OfferStarted { task: u64, after: Option<u64>, goals: Box<[u64]> },
    WaysPushed(WaysPushed),
    WaysWriting(Box<WaysWriting>),
    WaysWriteFailed(WaysWriteFailed),
}

/// Publication of a person's branch, not the admission of a task
/// (temper/docs/design/domain/forge/change/written.md, 4).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct WaysPushed {
    pub branch: Box<[u8]>,
    pub commit: [u8; 32],
}

/// The mechanical procedure owns the judged files in its task spec.
/// The application row joins it and the exact write to the person's key.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct WaysWriting {
    pub task: u64,
    pub files: [u8; 32],
    pub repository: skein_forge::api::Repository,
    pub base: Option<skein_forge::api::Commit>,
    pub target: Option<WaysTarget>,
    pub problem: Option<Box<[u8]>>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct WaysWriteFailed {
    pub words: Box<[u8]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct WaysTarget {
    pub branch: Box<[u8]>,
    pub job: Option<u64>,
    pub proposal: Option<WaysProposal>,
    pub settling: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct WaysProposal {
    pub attempt: u64,
    pub commit: [u8; 32],
}

/// A way request's retained answer. Replaying the key does not reread the way.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum WorkOutcome {
    Started { task: u64, way: Box<[u8]>, source: Box<[u8]>, ignored: Box<[Box<[u8]>]> },
    Refused { words: Box<[u8]> },
    Unread,
    Moved { revision: u64 },
}

/// A repository named by owner and name in a forge request.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DraftRepository {
    pub owner: Box<[u8]>,
    pub name: Box<[u8]>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum OpenBudget {
    Amount(u64),
    AsAllowed,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum OpenRefusal {
    Several(Box<[DraftRepository]>),
    NoRepository,
    NotARepository,
    UnderPrefix { owner: Box<[u8]>, name: Box<[u8]>, prefix: Box<[u8]> },
    NamePast { bound: u32 },
    CopyRef { branch: Box<[u8]> },
}
/// Accept a chat's offer (temper/docs/design/domain/copies/offers.md, 3).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AcceptOffer {
    pub project: u32,
    pub task: u64,
    pub offer: u32,
    pub budget: OpenBudget,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum LandRefusal {
    NoCopy,
    Ended,
    NotRequester { person: u64 },
    NoOffer,
    Superseded { newest: u32 },
    Retired,
    Landed,
    Busy { change: u64 },
    HeadMoved { change: u64 },
    WayNotExit { way: Box<[u8]>, exits: Box<[Box<[u8]>]>, again: Option<u32> },
    RecipeChanged { way: Box<[u8]>, offered_revision: u64, current_revision: u64, again: Option<u32> },
    DelegateNotAccepted,
    Started { task: u64 },
    Words { words: Box<[u8]> },
    Landing { task: u64 },
    NotLanded,
}

/// The repository facts shown by the adoption's terminal (client/forge/records.md).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct AdoptedRepository {
    pub repository: skein_forge::api::Repository,
    pub owner: Box<[u8]>,
    pub name: Box<[u8]>,
    pub landing: Box<[u8]>,
    pub role: Role,
    pub home: bool,
    pub kinds: Kinds,
    pub protection: Protection,
}
/// A forge refusal stated in the adoption form's vocabulary (client/engine.md).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AdoptionRefusal {
    NoSuchForge,
    NotFound,
    NoAccess,
    Refused,
    InFlight,
    TooLarge,
    Unreachable,
    NotInstalled,
    InvalidAnswer,
    AnotherProject,
    HomeHeld,
    PrefixOccupied,
}
/// Project a forge call's refusal into the adoption's terminal reason.
#[must_use]
pub const fn reason(error: skein_forge::api::Error) -> AdoptionRefusal {
    match error {
        skein_forge::api::Error::Missing => AdoptionRefusal::NotFound,
        skein_forge::api::Error::Forbidden => AdoptionRefusal::NoAccess,
        skein_forge::api::Error::Refused => AdoptionRefusal::Refused,
        skein_forge::api::Error::Busy => AdoptionRefusal::InFlight,
        skein_forge::api::Error::TooLarge(_) | skein_forge::api::Error::Full => AdoptionRefusal::TooLarge,
        skein_forge::api::Error::NotInstalled => AdoptionRefusal::NotInstalled,
        skein_forge::api::Error::NotConnected
        | skein_forge::api::Error::Unavailable
        | skein_forge::api::Error::Timeout
        | skein_forge::api::Error::RateLimited { .. } => AdoptionRefusal::Unreachable,
        skein_forge::api::Error::MissingJob
        | skein_forge::api::Error::Empty
        | skein_forge::api::Error::Exists
        | skein_forge::api::Error::NothingToMerge
        | skein_forge::api::Error::Closed
        | skein_forge::api::Error::Stale
        | skein_forge::api::Error::BaseMoved { .. }
        | skein_forge::api::Error::Conflict
        | skein_forge::api::Error::Protected
        | skein_forge::api::Error::InvalidAnswer => AdoptionRefusal::InvalidAnswer,
    }
}
/// Whose `.goal/` the branch holds (temper/docs/design/domain/forge/goal-plan.md, 2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum DotGoal {
    #[default]
    Unrecorded,
    Goal,
    Project,
    Documents,
}

/// Exclusive write hold and its current writer.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Hold {
    pub name: Name,
    pub task: u64,
    pub writer: Option<Writer>,
    /// Runs writing design beside the slot (domain/forge/branches.md, 3).
    pub design_writers: Box<[DesignWriter]>,
    /// A design head recorded beside another write, and that write waiting on ancestry.
    pub beside: Option<HeadBeside>,
    pub dot_goal: DotGoal,
    /// Last outside change requiring a person to release this hold.
    pub drift: Option<Drift>,
    /// The base commit read at making, or most recently tried by a catch-up by way.
    pub caught_up: Option<skein_forge::api::Commit>,
    /// A pushed source's head, kept before making this hold's branch.
    pub start_head: Option<skein_forge::api::Commit>,
}

/// Heads ordered by containment before a late write is recorded (domain/forge/branches.md, 3).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct HeadBeside {
    pub head: skein_forge::api::Commit,
    pub waiting: Option<skein_forge::api::Commit>,
}

/// An outside change and its observation time, retained with the affected hold.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Drift {
    pub at: skein_lib::Wall,
    pub change: DriftChange,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum DriftChange {
    Branch { expected: skein_forge::api::Commit, observed: Option<skein_forge::api::Commit> },
    PullClosed { number: u64 },
    Retargeted { number: u64, before: Box<[u8]>, after: Box<[u8]> },
}
/// Durable progress while a closing task releases its connector resources.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ReleaseRow {
    /// Its durable place in the outbox line (domain/forge/room.md, 3–4).
    pub room: Option<u64>,
    pub task: u64,
    pub root: u64,
    pub ending: ReleaseEnding,
    pub close_pull: Option<u64>,
    /// The cancel's reason, still to be posted on its pull before it closes.
    pub comment: Option<Box<[u8]>>,
    pub pending: Option<(u64, Option<Name>)>,
    pub failed: bool,
    /// All effects issued before cleanup have settled.
    pub effects_settled: bool,
    /// The task child has authorized cleanup after effect settlement.
    pub releasing: bool,
}
/// Terminal task class that determines forge cleanup.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ReleaseEnding {
    /// The task finished successfully.
    Done,
    /// The task failed and its branch remains until the root closes.
    Failed,
    /// The task was cancelled, so its pull closes before its branch is deleted.
    Cancelled,
}
/// The last head pushed in one repository by a hosted attempt.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Pushed {
    pub tag: u64,
    pub commit: skein_forge::api::Commit,
    pub checked: bool,
}
/// A goal's design-writing attempt, retained with its hold (domain/forge/branches.md, 3).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DesignWriter {
    pub task: u64,
    pub attempt: u64,
    /// Conversion only: the previous build ended this attempt and owed a read.
    pub rereading: bool,
}

/// A run or connector effect occupying one writer slot.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Writer {
    /// A worker attempt, fenced by the root's activation.
    Run { task: u64, attempt: u64 },
    /// An ended attempt whose fresh branch read must release its writer.
    Lost { task: u64, attempt: u64 },
    /// An outbox entry making a change to the resource.
    Entry(u64),
}
/// A subject published by the forge (domain/forge/topics.md, section 1).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Topic {
    /// A branch's tip moved.
    Landings {
        repository: skein_forge::api::Repository,
        branch: Box<[u8]>,
    },
    /// CI changed on one commit.
    Ci {
        repository: skein_forge::api::Repository,
        head: skein_forge::api::Commit,
    },
    /// A pull's state changed.
    Pull {
        repository: skein_forge::api::Repository,
        number: u64,
    },
    /// A participant wrote on an object.
    Participation {
        repository: skein_forge::api::Repository,
        number: u64,
    },
    Findings {
        project: u32,
    },
    /// News for one copy’s holder, with no forge resource to watch.
    Copy {
        holder: u64,
    },
    /// Corrections to a goal’s documents, with no forge resource to watch.
    Documents {
        goal: u64,
    },
}

impl Topic {
    /// Deliver each pull transition separately: successive transitions have the same generic words.
    pub const fn delivers_each(&self) -> bool {
        match self {
            Self::Pull { .. } => true,
            Self::Landings { .. }
            | Self::Ci { .. }
            | Self::Participation { .. }
            | Self::Findings { .. }
            | Self::Copy { .. }
            | Self::Documents { .. } => false,
        }
    }
}

/// A subscriber's classification of observed news.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Class {
    /// Start or resume this task when its inbox permits it.
    Wakes,
    /// Retain for the next run.
    Kept,
    /// The task has no need to hear this event.
    Dropped,
}

impl Class {
    /// Translate the forge classification to jig's task inbox classification.
    pub const fn news_class(self) -> NewsClass {
        match self {
            Self::Wakes => NewsClass::Wakes,
            Self::Kept => NewsClass::Kept,
            Self::Dropped => NewsClass::Dropped,
        }
    }
}

/// News delivered through a topic to task inboxes.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum News {
    /// A branch moved; overlap is decided from bounded file facts.
    Landing {
        before: skein_forge::api::Commit,
        after: skein_forge::api::Commit,
        files: Option<Box<[Box<[u8]>]>>,
    },
    /// The combined CI state changed at its head.
    Ci {
        head: skein_forge::api::Commit,
        status: skein_forge::api::Ci,
    },
    /// A pull or participating object's state changed.
    Changed {
        number: u64,
    },
    Red(crate::RedNews),
    Documents {
        before: skein_forge::api::Commit,
        after: skein_forge::api::Commit,
        change: Box<crate::DocumentsChange>,
    },
    Copy {
        words: Box<[u8]>,
        class: Class,
    },
    UnhandedFile {
        words: Box<[u8]>,
    },
}
/// A live subscription and its known paths for landing overlap.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Subscriber {
    pub task: u64,
    /// Root-issued task subscription, retained across restarts for news delivery.
    pub number: u64,
    pub topic: Topic,
    pub own_change: Option<u64>,
    /// Whole goal subtree for automatic topics; absent for an agent subscription.
    pub goal_tasks: Option<Box<[u64]>>,
    pub paths: Box<[Box<[u8]>]>,
    /// A standing role names this topic in its spec words.
    pub named: bool,
}
/// Last observed branch tip, used to publish each landing once.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct BranchHead {
    pub name: Name,
    pub commit: skein_forge::api::Commit,
    /// The store has confirmed this branch was left by our writer.
    pub owned: bool,
}
/// Last published pull state and CI verdict.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct PullState {
    pub name: Name,
    pub head: skein_forge::api::Commit,
    pub ci: skein_forge::api::Ci,
    pub state: skein_forge::api::State,
}
/// Last CI verdict published to subscribers of one commit.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CiState {
    pub repository: skein_forge::api::Repository,
    pub head: skein_forge::api::Commit,
    pub status: skein_forge::api::Ci,
}
/// A goal's issue projection, including an in-flight write and created issue.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct IssueRow {
    pub goal: u64,
    pub repository: skein_forge::api::Repository,
    pub state: issues::Projected,
    pub number: Option<u64>,
    pub pending: Option<u64>,
    pub before: Option<issues::Projected>,
    pub failed: bool,
    /// Latest root-authorized goal snapshot, including an ending while a write is pending.
    pub desired: Option<issues::GoalView>,
}
/// Maximum retained operation, target and outcome text.
pub const EFFECT_ACCOUNT_BYTES: u32 = 512;
/// A settled effect's explanation, retained after its outbox entry is retired.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct EffectAccount {
    pub entry: u64,
    pub words: Box<[u8]>,
}
/// A change's terminal account (temper/docs/design/domain/forge/branches-closer.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Ending {
    Landed,
    NoChange,
    Cancelled,
    Failed { line: Box<[u8]> },
}
/// The source landings a change follows (temper/docs/design/domain/forge/follows.md, 4).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ChangeFollows {
    pub follow: u32,
    pub commits: Box<[skein_forge::api::Commit]>,
}
/// The change's durable exact-head workflow progress (domain/forge/follows.md, 6).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FollowCheck {
    pub follow: u32,
    pub source: skein_forge::api::Commit,
    pub head: skein_forge::api::Commit,
    pub definition: Box<[u8]>,
    pub key: Option<[u8; 32]>,
    pub flight: Option<TierFlight>,
    pub page: u32,
    pub faults: u32,
    pub held: Option<Box<[u8]>>,
}
/// A task release consumed by its change (temper/docs/design/domain/forge/change/repairs.md, A release).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TaskRelease {
    pub revision: u64,
    pub at: skein_lib::Wall,
    pub measure: bool,
}

/// A pushed branch selected once (temper/docs/design/domain/forge/change/opened.md, 3.1 and 4).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ChangeSource {
    pub branch: Box<[u8]>,
    pub at: Option<skein_forge::api::Commit>,
    pub finish: Option<skein_forge::api::Commit>,
}

/// A change's previous-build landing link and handed-over ask, kept for conversion.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct PreviousLink {
    pub landing: Option<u64>,
    pub ask: Option<change::Ask>,
}

/// The first observation of a change landing into a held goal branch.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct GoalBranchLanding {
    pub goal: u64,
    pub at: skein_lib::Wall,
}

/// A finding named by a change (temper/docs/design/domain/finding-proofs.md, 3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ChangeClaim {
    pub finding: u32,
    pub test: Option<crate::findings::ClaimTest>,
}

/// How the exact head was checked (temper/docs/design/domain/forge/change/direct.md, 7).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct HeadChecks {
    pub head: skein_forge::api::Commit,
    pub finish: FinishCheck,
    pub base: Option<skein_forge::api::Commit>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FinishCheck {
    Passed,
    NoHook,
    NotRun,
}

/// A change task's parameters and progress (temper/docs/design/domain/forge/change/README.md, 1, and temper/docs/design/domain/forge/branches-closer.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
#[expect(clippy::struct_excessive_bools, reason = "the cohort mark is independent of the delegate and base flags")]
pub struct ChangeRow {
    /// Whether this change was made without a pull request.
    pub direct: bool,
    /// Taken at registration; old rows without it use their restored project's wait.
    pub landing_wait: Option<change::Wait>,
    pub work: Option<crate::WorkLanding>,
    /// A release into the train awaits its first change decision.
    pub settling: bool,
    pub behind_wait: Option<BehindWait>,
    pub room: Option<u64>,
    pub opened_source: Option<ChangeSource>,
    pub handed_documents: Option<HandedDocuments>,
    pub source: Option<Box<[u8]>>,
    pub source_head: Option<skein_forge::api::Commit>,
    pub prepared_base: Option<skein_forge::api::Commit>,
    pub goal_base_released: bool,
    pub goal_branch_landing: Option<GoalBranchLanding>,
    pub way_policy: Option<Box<crate::change_way::ChangeWay>>,
    /// A taken source commit or the starting commit of a written change’s own branch.
    pub kept: Option<skein_forge::api::Commit>,
    pub copy_update: Option<Box<crate::CopyUpdate>>,
    pub copy_landing_repair: Option<Box<crate::CopyLandingRepair>>,
    pub checks: Option<HeadChecks>,
    pub regate: Option<Regate>,
    pub ci_recheck: Option<CiRecheck>,
    pub task_release: Option<TaskRelease>,
    pub job: Option<crate::history::JobRecord>,
    pub signed: Box<[SignOff]>,
    /// The tracked goal served at admission.
    pub goal: Option<u64>,
    pub milestone: Option<u64>,
    pub person: Option<u64>,
    pub goal_title: Option<Box<[u8]>>,
    pub draft: Option<Box<[u8]>>,
    pub ending: Option<Ending>,
    /// Whole-life delegate account; a release resets retry counts alone.
    pub repair_tasks: Box<[u64]>,
    pub resolution_tasks: Box<[u64]>,
    pub child_recipes: Box<[ChildRecipe]>,
    pub raised: crate::RaisedLines,
    /// Bounded, durable observations for the landed result.
    pub result: crate::ChangeResult,
    pub task: u64,
    pub repository: skein_forge::api::Repository,
    pub branch: Box<[u8]>,
    pub base: Box<[u8]>,
    /// Explicit pull title; the production brief stays in the task spec.
    pub title: Box<[u8]>,
    /// Whole pull body, fitted only when the open effect is made.
    pub body: Box<[u8]>,
    pub claims: Box<[ChangeClaim]>,
    pub reverts: Box<[skein_forge::api::Commit]>,
    pub priority: i32,
    pub change: change::Change,
    pub asks: Box<[change::Handed]>,
    pub handed: u32,
    pub previous: Option<PreviousLink>,
    /// Last exact-head CI observation retained when the change lands or ends (domain/forge/change/panel.md, 1).
    pub ci: Option<change::Ci>,
    pub pull: Option<u64>,
    pub pending: Option<u64>,
    pub effect: change::EffectResult,
    /// The current child and its latest standing; a held close job stays named while live.
    pub delegate: Option<(u64, change::Delegate)>,
    pub delegate_status: change::Status,
    /// Root projection of the change task's `revisions.spec`; jig owns the revision.
    pub spec_revision: u64,
    /// Spec revision read by the step that asked the live review (gates.md, 1, Valid at a spec revision).
    pub gate_revision: u64,
    /// A flake terminal awaiting the branch read after its end.
    pub delegate_flake: bool,
    /// A no-test terminal awaiting the branch read after its end.
    pub delegate_no_test: bool,
    /// The branch head when asked; for a head job, the source represented by
    /// the still-accepted head while it is replaced.
    pub delegate_head: Option<skein_forge::api::Commit>,
    /// A successful CI or landing repair's account, awaiting classification at a fresh head.
    pub delegate_words: Option<crate::ResultText>,
    /// Bounded current verdict per gate, retained through clean updates.
    pub verdicts: Box<[change::GateReport]>,
    /// Bounded explanations of gate verdicts at their named heads.
    pub gate_remarks: Box<[GateRemark]>,
    pub drift: Option<change::Cause>,
    /// A deployment-owned repair of a landing branch, exempt from that branch's broken CI.
    pub base_repair: bool,
    /// The base repair started while this ordinary change owned the queue.
    pub queue_repair: Option<u64>,
    /// Repairs attempted for this landing queue while this change owned it.
    pub queue_repairs: u32,
    /// Charter numbers captured when the change is made (protocol/configuration/settings.md, 5).
    pub producing_charter: u32,
    pub review_charter: u32,
    /// The LLM choices by role it was made with (domain/forge/change/README.md, 1, and domain/forge/change/gates.md, 3).
    pub producing_llm: Option<jig_domain_core_vocabulary::tasks::LlmChoice>,
    pub review_llm: Option<jig_domain_core_vocabulary::tasks::LlmChoice>,
    pub effect_account: Option<EffectAccount>,
    /// Words of the hold its delegate's end made, within the hold account bound (domain/forge/change/repairs.md).
    pub producer_failure: Option<Box<[u8]>>,
    pub temper_dir_fault: Option<Box<[u8]>>,
    pub owner_ask: Option<OwnerAsk>,
    pub owner_signed: Option<SignOff>,
    pub owner_words: Option<Box<[u8]>>,
    pub direct_approvals: Option<Box<DirectApprovals>>,
    pub runner_ci: Option<RunnerCi>,
    pub close_at: Option<change::CloseAt>,
    pub close_failures: Option<CloseFailures>,
    pub close_refresh: Option<CloseRefresh>,
    /// Its producing task's last successful result words (domain/forge/change/README.md, 2 step 7)
    pub report: Box<[u8]>,
    /// Its agents' questions and their relay (domain/forge/change/questions.md, 1).
    pub questions: change::Questions,
    /// The red landing this change repairs (temper/docs/design/domain/agent/tools-change.md, 1).
    pub repairs: Option<skein_forge::api::Commit>,
    pub follows: Option<ChangeFollows>,
    pub follow_check: Option<FollowCheck>,
    /// The commit this catch-up merges (temper/docs/design/domain/forge/change/README.md, 2).
    pub catch_up: Option<skein_forge::api::Commit>,
    /// The close request (temper/docs/design/domain/forge/change/README.md, 1).
    pub close: Option<Box<[u8]>>,
    /// The last merge job's result, at most 512 bytes (temper/docs/design/domain/forge/change/repairs.md).
    pub merge_result: Option<Box<[u8]>>,
    pub land: Option<change::DirectLand>,
    /// Open intervals and the last event (landing-history.md, 3.2).
    pub history: Option<crate::history::ChangeHistory>,
}
/// A typed close refusal's whole-name prefix and omitted count (temper/docs/design/domain/forge/change/repairs-releases.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CloseFailures {
    pub names: Box<[Box<[u8]>]>,
    pub more: u64,
}

/// The current close attempt's presentation fence, independent of its stored judgement.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CloseRefresh {
    /// A confirmed move after job admission, before it produced a refusal.
    Moved,
    /// A refusal being repaired; its original hold still dates the repair.
    Preparing { since: skein_lib::Wall },
}
/// A change's runner hold and its renewed allowance (domain/forge/change/README.md, 2, step 3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum RunnerCi {
    Held {
        words: Box<[u8]>,
    },
    /// Read the head's check attempts afresh before spending this release's allowance.
    Released,
    Counting {
        attempts: Box<[skein_forge::api::JobAttempt]>,
    },
}
/// A failed receipt superseded by a repair that changed nothing (temper/docs/design/domain/landing-regate.md, 3–5).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Regate {
    pub receipt: ReceiptKey,
    pub run: u64,
    pub taken: Option<u64>,
}
/// The job an unchanged CI repair ran again, and its first completed measurement (temper/docs/design/domain/forge/change/repairs.md, 1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CiRecheck {
    pub job: skein_forge::api::JobAttempt,
    pub taken: Option<u32>,
    pub semantic: bool,
}
/// A change's cold store part (temper/docs/design/protocol/store.md, 2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ChangeCold {
    pub direct: bool,
    pub landing_wait: Option<change::Wait>,
    pub work: Option<crate::WorkLanding>,
    pub opened_source: Option<ChangeSource>,
    pub handed_documents: Option<HandedDocuments>,
    pub source: Option<Box<[u8]>>,
    pub way_policy: Option<Box<crate::change_way::ChangeWay>>,
    pub task: u64,
    pub repository: skein_forge::api::Repository,
    pub branch: Box<[u8]>,
    pub base: Box<[u8]>,
    pub goal: Option<u64>,
    pub milestone: Option<u64>,
    pub person: Option<u64>,
    pub goal_title: Option<Box<[u8]>>,
    pub draft: Option<Box<[u8]>>,
    pub base_repair: bool,
    pub producing_charter: u32,
    pub review_charter: u32,
    pub producing_llm: Option<jig_domain_core_vocabulary::tasks::LlmChoice>,
    pub review_llm: Option<jig_domain_core_vocabulary::tasks::LlmChoice>,
    pub repairs: Option<skein_forge::api::Commit>,
    pub catch_up: Option<skein_forge::api::Commit>,
    pub close: Option<Box<[u8]>>,
    pub title: Box<[u8]>,
    pub body: Box<[u8]>,
    pub claims: Box<[ChangeClaim]>,
    pub reverts: Box<[skein_forge::api::Commit]>,
    pub follows: Option<ChangeFollows>,
    pub report: Box<[u8]>,
}
/// A procedure child's display name and word, captured at admission
/// (temper/docs/design/domain/ways/doing.md, 4).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ChildRecipe {
    pub task: u64,
    pub name: Box<[u8]>,
    pub doing: Option<Box<[u8]>>,
}

/// The stock lifetime tree fits in the display account (the store's `ChangeHot.child_recipes`).
pub const CHILD_RECIPES: u32 = 2048;

impl ChildRecipe {
    #[must_use]
    #[expect(clippy::manual_find, reason = "step code scans the admission account without a closure")]
    pub fn for_task(children: &[Self], task: u64) -> Option<&Self> {
        for child in children {
            if child.task == task {
                return Some(child);
            }
        }
        None
    }
}

/// A change's hot store part (temper/docs/design/protocol/store.md, 2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
#[expect(clippy::struct_excessive_bools, reason = "the hot part keeps independent release, cohort and delegate facts")]
pub struct ChangeHot {
    pub source_head: Option<skein_forge::api::Commit>,
    pub prepared_base: Option<skein_forge::api::Commit>,
    pub goal_base_released: bool,
    pub goal_branch_landing: Option<GoalBranchLanding>,
    pub settling: bool,
    pub behind_wait: Option<BehindWait>,
    pub room: Option<u64>,
    pub kept: Option<skein_forge::api::Commit>,
    pub copy_update: Option<Box<crate::CopyUpdate>>,
    pub copy_landing_repair: Option<Box<crate::CopyLandingRepair>>,
    pub checks: Option<HeadChecks>,
    pub regate: Option<Regate>,
    pub ci_recheck: Option<CiRecheck>,
    pub task_release: Option<TaskRelease>,
    pub job: Option<crate::history::JobRecord>,
    pub signed: Box<[SignOff]>,
    pub ending: Option<Ending>,
    pub repair_tasks: Box<[u64]>,
    pub resolution_tasks: Box<[u64]>,
    pub child_recipes: Box<[ChildRecipe]>,
    pub raised: crate::RaisedLines,
    pub result: crate::ChangeResult,
    pub task: u64,
    pub priority: i32,
    pub change: change::Change,
    pub asks: Box<[change::Handed]>,
    pub handed: u32,
    pub previous: Option<PreviousLink>,
    pub ci: Option<change::Ci>,
    pub pull: Option<u64>,
    pub pending: Option<u64>,
    pub effect: change::EffectResult,
    pub delegate: Option<(u64, change::Delegate)>,
    pub delegate_status: change::Status,
    /// Root projection of the change task's `revisions.spec`; jig owns the revision.
    pub spec_revision: u64,
    /// Spec revision read by the step that asked the live review (gates.md, 1, Valid at a spec revision).
    pub gate_revision: u64,
    /// A flake terminal awaiting the branch read after its end.
    pub delegate_flake: bool,
    /// A no-test terminal awaiting the branch read after its end.
    pub delegate_no_test: bool,
    /// The branch head when this delegate was asked.
    pub delegate_head: Option<skein_forge::api::Commit>,
    /// A successful CI or landing repair's account, awaiting classification at a fresh head.
    pub delegate_words: Option<crate::ResultText>,
    pub verdicts: Box<[change::GateReport]>,
    pub gate_remarks: Box<[GateRemark]>,
    pub drift: Option<change::Cause>,
    pub queue_repair: Option<u64>,
    pub queue_repairs: u32,
    pub effect_account: Option<EffectAccount>,
    pub producer_failure: Option<Box<[u8]>>,
    pub temper_dir_fault: Option<Box<[u8]>>,
    pub owner_ask: Option<OwnerAsk>,
    pub owner_signed: Option<SignOff>,
    pub owner_words: Option<Box<[u8]>>,
    pub direct_approvals: Option<Box<DirectApprovals>>,
    pub runner_ci: Option<RunnerCi>,
    pub close_at: Option<change::CloseAt>,
    pub close_failures: Option<CloseFailures>,
    pub close_refresh: Option<CloseRefresh>,
    pub questions: change::Questions,
    pub follow_check: Option<FollowCheck>,
    pub merge_result: Option<Box<[u8]>>,
    pub land: Option<change::DirectLand>,
    pub history: Option<crate::history::ChangeHistory>,
}
impl ChangeRow {
    #[must_use]
    pub fn child_recipe(&self, task: u64) -> Option<&[u8]> {
        Some(&ChildRecipe::for_task(&self.child_recipes, task)?.name)
    }

    /// A handed change's opening way, kept with the policy through repairs and restarts.
    #[must_use]
    pub fn opening_way(&self) -> Option<&[u8]> {
        self.way_policy.as_ref()?.way.as_deref()
    }

    /// Repairs, resolutions and merge jobs write to the goal's branch for a prepared landing.
    #[must_use]
    pub fn writing_branch(&self) -> &[u8] {
        self.source.as_deref().unwrap_or(&self.branch)
    }

    /// Place every field in its store part.
    #[must_use]
    #[expect(clippy::too_many_lines, reason = "each field is moved explicitly into its cold or hot store part")]
    pub fn split(self) -> (ChangeCold, ChangeHot) {
        let Self {
            direct,
            landing_wait,
            work,
            settling,
            behind_wait,
            room,
            opened_source,
            handed_documents,
            source,
            source_head,
            prepared_base,
            goal_base_released,
            goal_branch_landing,
            way_policy,
            kept,
            copy_update,
            copy_landing_repair,
            checks,
            regate,
            ci_recheck,
            task_release,
            job,
            signed,
            goal,
            milestone,
            person,
            goal_title,
            draft,
            ending,
            repair_tasks,
            resolution_tasks,
            child_recipes,
            raised,
            result,
            task,
            repository,
            branch,
            base,
            title,
            body,
            claims,
            reverts,
            priority,
            change,
            asks,
            handed,
            previous,
            ci,
            pull,
            pending,
            effect,
            delegate,
            delegate_status,
            spec_revision,
            gate_revision,
            delegate_flake,
            delegate_no_test,
            delegate_head,
            delegate_words,
            verdicts,
            gate_remarks,
            drift,
            base_repair,
            queue_repair,
            queue_repairs,
            producing_charter,
            review_charter,
            producing_llm,
            review_llm,
            effect_account,
            producer_failure,
            temper_dir_fault,
            owner_ask,
            owner_signed,
            owner_words,
            direct_approvals,
            runner_ci,
            close_at,
            close_failures,
            close_refresh,
            report,
            questions,
            repairs,
            follows,
            follow_check,
            catch_up,
            close,
            merge_result,
            land,
            history,
        } = self;
        (
            ChangeCold {
                direct,
                landing_wait,
                work,
                opened_source,
                handed_documents,
                source,
                way_policy,
                task,
                repository,
                branch,
                base,
                goal,
                milestone,
                person,
                goal_title,
                draft,
                base_repair,
                producing_charter,
                review_charter,
                producing_llm,
                review_llm,
                repairs,
                catch_up,
                close,
                title,
                body,
                claims,
                reverts,
                follows,
                report,
            },
            ChangeHot {
                source_head,
                prepared_base,
                goal_base_released,
                goal_branch_landing,
                settling,
                behind_wait,
                room,
                kept,
                copy_update,
                copy_landing_repair,
                checks,
                regate,
                ci_recheck,
                task_release,
                job,
                signed,
                ending,
                repair_tasks,
                resolution_tasks,
                child_recipes,
                raised,
                result,
                task,
                priority,
                change,
                asks,
                handed,
                previous,
                ci,
                pull,
                pending,
                effect,
                delegate,
                delegate_status,
                spec_revision,
                gate_revision,
                delegate_flake,
                delegate_no_test,
                delegate_head,
                delegate_words,
                verdicts,
                gate_remarks,
                drift,
                queue_repair,
                queue_repairs,
                effect_account,
                producer_failure,
                temper_dir_fault,
                owner_ask,
                owner_signed,
                owner_words,
                direct_approvals,
                runner_ci,
                close_at,
                close_failures,
                close_refresh,
                questions,
                follow_check,
                merge_result,
                land,
                history,
            },
        )
    }
    /// Join parts belonging to the same task.
    #[must_use]
    #[expect(clippy::too_many_lines, reason = "each field is moved explicitly from its cold or hot store part")]
    pub fn join(cold: ChangeCold, hot: ChangeHot) -> Self {
        let ChangeCold {
            direct,
            landing_wait,
            work,
            opened_source,
            handed_documents,
            source,
            way_policy,
            task: cold_task,
            repository,
            branch,
            base,
            goal,
            milestone,
            person,
            goal_title,
            draft,
            base_repair,
            producing_charter,
            review_charter,
            producing_llm,
            review_llm,
            repairs,
            catch_up,
            close,
            title,
            body,
            claims,
            reverts,
            follows,
            report,
        } = cold;
        let ChangeHot {
            source_head,
            prepared_base,
            goal_base_released,
            goal_branch_landing,
            settling,
            behind_wait,
            room,
            kept,
            copy_update,
            copy_landing_repair,
            checks,
            regate,
            ci_recheck,
            task_release,
            job,
            signed,
            ending,
            repair_tasks,
            resolution_tasks,
            child_recipes,
            raised,
            result,
            task,
            priority,
            mut change,
            asks,
            handed,
            previous,
            ci,
            pull,
            pending,
            effect,
            delegate,
            delegate_status,
            spec_revision,
            gate_revision,
            delegate_flake,
            delegate_no_test,
            delegate_head,
            delegate_words,
            verdicts,
            gate_remarks,
            drift,
            queue_repair,
            queue_repairs,
            effect_account,
            producer_failure,
            temper_dir_fault,
            owner_ask,
            owner_signed,
            owner_words,
            direct_approvals,
            runner_ci,
            close_at,
            close_failures,
            close_refresh,
            questions,
            follow_check,
            merge_result,
            land,
            history,
        } = hot;
        assert_eq!(cold_task, task, "change parts name one task");
        change.capped_reviews = recorded_reviews(way_policy.as_deref(), &change.capped_reviews);
        Self {
            direct,
            landing_wait,
            work,
            settling,
            behind_wait,
            room,
            opened_source,
            handed_documents,
            source,
            source_head,
            prepared_base,
            goal_base_released,
            goal_branch_landing,
            way_policy,
            kept,
            copy_update,
            copy_landing_repair,
            checks,
            regate,
            ci_recheck,
            task_release,
            job,
            signed,
            goal,
            milestone,
            person,
            goal_title,
            draft,
            ending,
            repair_tasks,
            resolution_tasks,
            child_recipes,
            raised,
            result,
            task,
            repository,
            branch,
            base,
            title,
            body,
            claims,
            reverts,
            priority,
            change,
            asks,
            handed,
            previous,
            ci,
            pull,
            pending,
            effect,
            delegate,
            delegate_status,
            spec_revision,
            gate_revision,
            delegate_flake,
            delegate_no_test,
            delegate_head,
            delegate_words,
            verdicts,
            gate_remarks,
            drift,
            base_repair,
            queue_repair,
            queue_repairs,
            producing_charter,
            review_charter,
            producing_llm,
            review_llm,
            effect_account,
            producer_failure,
            temper_dir_fault,
            owner_ask,
            owner_signed,
            owner_words,
            direct_approvals,
            runner_ci,
            close_at,
            close_failures,
            close_refresh,
            report,
            questions,
            repairs,
            follows,
            follow_check,
            catch_up,
            close,
            merge_result,
            land,
            history,
        }
    }
}
impl ChangeRow {
    /// Use the immutable way's named identities, even if a step has not selected its gates yet.
    pub fn project_capped_reviews(&mut self) {
        self.change.capped_reviews = recorded_reviews(self.way_policy.as_deref(), &self.change.capped_reviews);
    }

    #[must_use]
    pub fn final_review_head(&self, number: u64) -> Option<skein_forge::api::Commit> {
        for review in &self.change.capped_reviews {
            if review.number == number {
                return review.repair_head(self.spec_revision);
            }
        }
        None
    }

    /// Its facts are frozen from the step that ends it (domain/forge/keeping-up.md, 3).
    #[must_use]
    pub fn frozen(&self) -> bool {
        self.ending.is_some() || self.terminal()
    }

    /// The pull a judgement delegate reads; every other state keeps the change's pull.
    #[must_use]
    pub fn review_target(&self) -> Option<(u64, &[u8], &[u8], skein_forge::api::Commit)> {
        if let change::State::Judging { target, .. } = &self.change.state {
            return Some((target.pull, &target.branch, &target.base, target.prefix));
        }
        Some((self.pull?, &self.branch, &self.base, self.change.last_head?))
    }

    /// A landed or ended change gathers no more brief or change facts.
    #[must_use]
    pub fn terminal(&self) -> bool {
        match self.change.state {
            change::State::Landed { .. }
            | change::State::Red { .. }
            | change::State::Cleared { .. }
            | change::State::Uncleared { .. }
            | change::State::NoChange { .. }
            | change::State::Ended => true,
            change::State::Taking { .. }
            | change::State::Producing { .. }
            | change::State::Opening { .. }
            | change::State::Recreating { .. }
            | change::State::Reopening { .. }
            | change::State::Checking { .. }
            | change::State::Judging { .. }
            | change::State::Gating { .. }
            | change::State::CancellingGates { .. }
            | change::State::Ready { .. }
            | change::State::Preparing { .. }
            | change::State::Queued { .. }
            | change::State::First { .. }
            | change::State::Updating { .. }
            | change::State::WaitingProducer { .. }
            | change::State::Resolving { .. }
            | change::State::Repairing { .. }
            | change::State::WaitingCopy { .. }
            | change::State::Landing { .. }
            | change::State::Held { .. } => false,
        }
    }
}
/// A project's test gates in configuration order (domain/landing.md, 13.1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct RepositoryGates {
    pub repository: skein_forge::api::Repository,
    pub gates: Box<[landing::Gate]>,
    pub tiers: Box<[Tier]>,
}
/// What a repository's CI file sets of kind 4's tries, by position.
/// `None` takes the project's setting (temper/docs/design/domain/landing-settings.md, 1.4).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Tries {
    /// One per gate of its `RepositoryGates`, in order.
    pub gates: Box<[GateTries]>,
    /// `tier_retries`, one per tier, in order.
    pub tiers: Box<[Option<u8>]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct GateTries {
    pub retries: Option<u8>,
    pub timeout_ms: Option<u64>,
}

/// A tier description's byte bound (temper/docs/design/protocol/configuration/engine.md).
pub const DESCRIPTION_BYTES: usize = 120;

/// A repository's tier and followed branch (temper/docs/design/domain/after-landing-runs.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Tier {
    pub name: Box<[u8]>,
    pub workflow: Box<[u8]>,
    pub ignored: Box<[Box<[u8]>]>,
    pub artifact: Box<[u8]>,
    pub format: temper_engine_domain_forge_tiers::Format,
    pub results: Option<Box<[u8]>>,
    pub follows: Follows,
    pub span: Option<skein_lib::Duration>,
    pub description: Box<[u8]>,
}
/// What a tier follows (temper/docs/design/domain/after-landing-runs.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Follows {
    /// The repository's landing branch, its adoption's default.
    Landing,
    /// One branch by its name on the forge.
    Branch(Box<[u8]>),
    /// The goals' own branches of the repository; judges no landing.
    Goals,
}
/// A project's verification settings (temper/docs/design/domain/after-landing.md, 11).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AfterLanding {
    pub wait: temper_engine_domain_forge_change::Wait,
    pub verdict: temper_engine_domain_forge_tiers::Settings,
    pub bound: skein_lib::Duration,
}
/// Why a landing cannot be made (domain/landing.md, 12).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LandingRefusal {
    Train,
    Landings,
    Members,
    Repository,
    Way,
}
/// Engine log for a run of fresh-read waits (domain/landing-waits.md, 4).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct LandingReadNote {
    pub task: u64,
    pub round: u16,
    pub reading: Box<[u8]>,
    pub kind: LandingReadNoteKind,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum LandingReadNoteKind {
    Started { why: Box<[u8]> },
    Read { elapsed: skein_lib::Duration },
    Held { elapsed: skein_lib::Duration, words: Box<[u8]> },
}
/// Test gates and their resolved tries as this landing formed (domain/landing-turn.md, 2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct LandingFormed {
    pub checks: Option<ChecksRevision>,
    pub gates: Box<[FormedGate]>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FormedGate {
    pub gate: landing::Gate,
    pub retries: u8,
    pub timeout_ms: u64,
}

/// Family 23, committed together with its task's decision (domain/landing.md, 12).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct LandingRow {
    pub direct: bool,
    pub push: Option<LandingPush>,
    pub formed: Option<LandingFormed>,
    pub read_hold: Option<Box<[u8]>>,
    /// The check's reason for a gate hold, independent of the followed run.
    pub gate_hold: Option<Box<[u8]>>,
    pub last_event: Option<skein_lib::Wall>,
    pub turn_since: Option<skein_lib::Wall>,
    pub step_since: Option<skein_lib::Wall>,
    pub waiting: Option<landing::Awaited>,
    pub room: Option<u64>,
    pub job: Option<crate::history::JobRecord>,
    pub landing: landing::Landing,
    pub previous_asks: Box<[Option<change::Ask>]>,
    pub entries: Box<[LandingEntry]>,
    /// Independent of the outbox; an absent list has no saved follows or marks.
    pub follows: Option<Box<[LandingFollow]>>,
    pub flake_reruns: Box<[FlakeRerun]>,
}
/// A gate run's durable follow, independent of the lifetime of its writes.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct LandingFollow {
    /// The latest write's position and observation mark, even after it settles.
    pub entry: LandingEntry,
    /// Absent once only the run's observation mark is needed.
    pub dispatch: Option<LandingDispatch>,
    pub start: Option<skein_lib::Time>,
    pub since: Option<skein_lib::Time>,
    pub wall: Option<skein_lib::Wall>,
    pub try_number: u16,
    pub failed: bool,
    pub reruns: Box<[skein_forge::api::JobAttempt]>,
    pub checks: Option<ChecksRevision>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct LandingDispatch {
    pub workflow: Box<[u8]>,
    pub branch: Box<[u8]>,
    pub inputs: Box<[skein_forge::api::Input]>,
}
impl LandingRow {
    #[must_use]
    pub fn follows(&self) -> &[LandingFollow] {
        self.follows.as_deref().unwrap_or(&[])
    }

    pub fn follows_mut(&mut self) -> &mut [LandingFollow] {
        self.follows.as_deref_mut().unwrap_or(&mut [])
    }

    pub fn keep_follows(&mut self, follows: Box<[LandingFollow]>) {
        self.follows = if follows.is_empty() { None } else { Some(follows) };
    }

    /// Observation metadata for a followed write; old rows may still keep it in `entries`.
    #[must_use]
    #[expect(clippy::manual_find, reason = "the strict subset has no closures")]
    pub fn run_entry(&self, number: u64) -> Option<&LandingEntry> {
        for follow in self.follows() {
            if follow.entry.entry == number {
                return Some(&follow.entry);
            }
        }
        for entry in &self.entries {
            if entry.entry == number {
                return Some(entry);
            }
        }
        None
    }

    #[expect(clippy::manual_find, reason = "the strict subset has no closures")]
    pub fn run_entry_mut(&mut self, number: u64) -> Option<&mut LandingEntry> {
        for follow in self.follows.as_deref_mut().unwrap_or(&mut []) {
            if follow.entry.entry == number {
                return Some(&mut follow.entry);
            }
        }
        for entry in &mut self.entries {
            if entry.entry == number {
                return Some(entry);
            }
        }
        None
    }
}
/// A spent key and its durable job cursor (domain/landing-regate.md, 2, 4, 5).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FlakeRerun {
    pub key: ReceiptKey,
    pub run: u64,
    pub findings: Box<[u32]>,
    pub pending: Box<[skein_forge::api::JobAttempt]>,
    pub redispatch: bool,
    pub ended: bool,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct LandingEntry {
    /// Exact round and base survive a cut while a dispatched run is followed.
    /// Absent on entries patched from a single-prefix landing.
    pub preparation: Option<u16>,
    pub base: Option<landing::Commit>,
    pub entry: u64,
    pub member: u16,
    pub gate: u16,
    pub operation: Operation,
    pub run: Option<LandingRun>,
}
/// Observation of a dispatch's current run (domain/landing-history.md, 3.2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct LandingRun {
    pub id: u64,
    pub attempt: u32,
    pub ended: bool,
    pub clock: Option<change::Clock>,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Operation {
    Dispatch,
    Rerun,
    Pending,
    Verdict,
    Merge,
    Open,
    Close,
    Delete,
    Record,
}
/// The stored push failure's word bound (domain/forge/change/direct.md, 4).
pub const LANDING_PUSH_WORDS: usize = 512;

/// A terminal land job answer, kept through the turn's forge readback (domain/forge/change/direct.md, 4).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum LandingPush {
    Landed,
    Stale,
    Lost(Box<[u8]>),
    Failed(Box<[u8]>),
}

/// The land job's hearing before the turn reads the train again.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum PushHearing {
    Absent,
    Running,
    Answer(LandingPush),
}

/// A step's hearing, with no preparation at start (temper/docs/design/domain/landing-preparing.md, 3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct LandingHeard {
    pub push: PushHearing,
    pub job: Option<crate::history::JobStep>,
    pub outcomes: Box<[crate::preparation::Prepared]>,
    pub dependencies: Box<[ChangeDependencies]>,
    pub held: Box<[HeldMember]>,
    /// Members whose task is closing, ended or not among jig's live tasks
    /// (landing-liveness.md, 4). The top reads each as `MemberFacts::cancelled`.
    pub ended: Box<[u64]>,
    pub failure: Box<[u8]>,
    pub preparation: Option<landing::Preparation>,
    /// Live landings waiting prepared on a member of another live landing.
    pub kept: Box<[u64]>,
    pub released: bool,
    pub cancelled: bool,
}
/// A held member and the party whose placed hold, if any, is on its change task.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct HeldMember {
    pub change: u64,
    pub party: Option<u64>,
}
/// Family 24, a result of a run dispatched by temper (domain/landing-proof.md, 1.2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Receipt {
    pub report: ReceiptReport,
    pub base: Option<skein_forge::api::Commit>,
    pub jobs: Box<[ReceiptJob]>,
    /// Failed workflow jobs, captured before this receipt is published (domain/landing-proof.md, 2.3).
    pub logs: Box<[u8]>,
    pub failures: Option<temper_engine_domain_forge_tiers::Failures>,
    pub passed: bool,
    pub run: ReceiptRun,
    pub candidate: skein_forge::api::Commit,
    pub ended: skein_lib::Wall,
}
/// Failed tests retained independently of a tier's failures (domain/landing-proof.md, 2.3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ReceiptReport {
    Unset,
    Unread,
    Many { bound: u32 },
    Tests(ReceiptTests),
}
/// A failed report's tests and the labels in use when it was read.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ReceiptTests {
    pub tests: Box<[ReceiptTest]>,
    pub matched: Option<Box<[u8]>>,
    pub rest: Option<Box<[u8]>>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ReceiptTest {
    pub key: Box<[u8]>,
    pub matched: bool,
}

/// A failed gate job, retained for `read_job` (domain/landing-proof.md, 1.2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ReceiptJob {
    pub job: u64,
    pub attempt: u32,
    pub name: Box<[u8]>,
}
/// The pinned failure used by a landing repair (domain/forge/change/repairs.md).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct LandingFailure {
    pub report: ReceiptReport,
    pub gate: Box<[u8]>,
    pub run: ReceiptRun,
    pub prefix: skein_forge::api::Commit,
    pub base: Option<skein_forge::api::Commit>,
    pub jobs: Box<[ReceiptJob]>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ReceiptRun {
    pub id: u64,
    pub number: u64,
    pub url: Box<[u8]>,
}
/// The forge execution of a tier part (temper/docs/design/domain/after-landing-storage.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TierExecution {
    pub run: ReceiptRun,
    pub commit: skein_forge::api::Commit,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TierAttemptPart {
    Whole,
    Rerun,
    Probe,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TierJobOutcome {
    Passed,
    Failed,
    Cancelled,
    Skipped,
    Unfinished,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TierAttempt {
    pub tier: Box<[u8]>,
    /// Number in the tier's sequence, not a forge id or run number.
    pub run: u64,
    pub part: TierAttemptPart,
    pub execution: TierExecution,
    pub job: ReceiptJob,
    pub outcome: TierJobOutcome,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TierObservedJob {
    pub job: ReceiptJob,
    pub outcome: TierJobOutcome,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TierAttemptKey {
    pub job: u64,
    pub attempt: u32,
}
/// The current part's most recent job read and the attempts already kept for this forge run.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TierJobReading {
    pub execution: TierExecution,
    pub jobs: Box<[TierObservedJob]>,
    pub kept: Box<[TierAttemptKey]>,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct ReceiptKey {
    pub project: u32,
    pub repository: skein_forge::api::Repository,
    pub check: Check,
    pub key: [u8; 32],
}
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Check {
    Gate(Box<[u8]>),
    Tier(Box<[u8]>),
}
/// One gate's explanation, retained with its verdict for a repair brief.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct GateRemark {
    pub number: u64,
    pub head: skein_forge::api::Commit,
    pub words: Box<[u8]>,
}
/// A step read these commits before the forge's view caught up.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BehindRead {
    Branch,
    Base,
    PullHead,
    /// Retained for stored waits; a pull's base commit is not judged.
    PullBase,
    PullState,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ReadBehind {
    pub read: BehindRead,
    pub expected: Option<skein_forge::api::Commit>,
    pub found: Option<skein_forge::api::Commit>,
}

/// A caller's stall on a view behind the write record (temper/docs/design/domain/forge/writes.md, 5).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BehindWait {
    pub since: skein_lib::Wall,
    pub until: skein_lib::Wall,
    pub evidence: ReadBehind,
}

/// The change's coverage by `ci.toml`, and its presence in the judged tree.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, Debug)]
pub struct CiEvidence {
    pub touched: bool,
    pub present: bool,
}

/// The landing check's evidence at the observed head and base.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TemperDirEvidence {
    pub check: TemperDirCheck,
    pub sign_off: bool,
}

impl TemperDirEvidence {
    pub const UNCOVERED: Self = Self { check: TemperDirCheck::Uncovered, sign_off: false };
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TemperDirCheck {
    Uncovered,
    Pending,
    Passed {
        tree: skein_forge::api::Commit,
        ci: CiEvidence,
    },
    /// A member or queue head passed the `.goal/` part and, if covered, the `.temper/` part.
    GoalPassed {
        head: skein_forge::api::Commit,
        base: skein_forge::api::Commit,
        tree: skein_forge::api::Commit,
        ci: CiEvidence,
        temper: bool,
    },
}

/// Coherent provider facts used by the root to check a change effect before
/// releasing its durable outbox entry.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ChangeEvidence {
    pub behind: Option<ReadBehind>,
    pub readback_owed: bool,
    pub nearest_write: Option<u64>,
    pub touched: crate::Touched,
    pub temper_dir: TemperDirEvidence,
    /// State to restore if the root does not authorize this effect.
    pub prior: change::Change,
    pub head: Option<skein_forge::api::Commit>,
    pub base_tip: skein_forge::api::Commit,
    pub contains_base: change::Status,
    pub ci: change::Status,
    pub gates: Box<[change::GateReport]>,
    pub reviews: Box<[skein_forge::api::Review]>,
    pub reviews_complete: bool,
    pub size: Option<skein_forge::api::Size>,
}
/// Coherent merge facts for a landing member, read in the landing's step.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct LandingEvidence {
    pub change: u64,
    pub facts: ChangeEvidence,
}
/// A landing member's head commit trailers, kept only for the prepare job.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct LandingHeadTrailers {
    pub member: u16,
    pub block: Box<[u8]>,
}
/// Identity supplied by the named-call owner, interpreted only for lookup.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct NamedCall {
    pub task: u64,
    pub attempt: u64,
    pub completion: u32,
    pub position: u32,
}

/// The connector's part of a named answer; core decisions remain outside it.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum CallPayload {
    Follow {
        follow: u32,
        refusal: Option<Box<[u8]>>,
    },
    Finding(Box<crate::FindingReply>),
    Decided {
        took: Option<Box<[u8]>>,
        reach: Option<temper_protocol_reaches::Reach>,
        feedback: Option<crate::DecidedFeedback>,
    },
    Effect {
        entry: u64,
        deadline: skein_lib::Wall,
        outcome: Option<skein_forge_client::Outcome>,
    },
    Refused(skein_forge::api::Error),
    Read(Box<Result<skein_forge::api::Answer, skein_forge::api::Error>>),
    Red(Box<crate::RedReply>),
}

/// A project's last good repository revision and latest observation
/// (temper/docs/design/domain/forge/temper-dir.md, 3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DotTemperRevision {
    pub project: u32,
    pub number: u64,
    pub home: skein_forge::api::Repository,
    pub commit: Option<skein_forge::api::Commit>,
    pub method: bool,
    pub delivery_hook: bool,
    pub files: Box<[DotTemperFile]>,
    pub observed: u64,
    pub refused: Option<DotTemperRefusal>,
    pub roles: Box<[DotTemperRole]>,
}

/// A role last applied from a file (temper/docs/design/domain/forge/role-files.md, 2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DotTemperRole {
    pub name: Box<[u8]>,
    pub task: u64,
    pub file: [u8; 32],
}

/// Why a project runs by temper's stock (temper/docs/design/domain/forge/temper-dir-stock.md, 2).
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct TemperStock {
    /// The commit whose tree isn't read.
    pub commit: skein_forge::api::Commit,
    /// The first fault and the count past it, as in the record's refusal.
    pub words: Box<[u8]>,
    /// When this engine began running the stock for the project.
    pub since: skein_lib::Wall,
}

/// What a project's readers take of its home `.temper/` (temper/docs/design/domain/forge/temper-dir-stock.md, 2).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InForce<'a> {
    Unread,
    Revision(&'a DotTemperRevision),
    Stock(&'a TemperStock),
}

impl DotTemperRevision {
    /// A landing file in the last good revision, if a good read has been taken.
    #[must_use]
    pub fn landing_file(&self) -> Option<&[u8]> {
        if self.number != 0 {
            for file in &self.files {
                if file.path.as_ref() == b".temper/landing.toml" {
                    return Some(&file.bytes);
                }
            }
        }
        None
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DotTemperFile {
    pub path: Box<[u8]>,
    pub bytes: Box<[u8]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DotTemperRefusal {
    pub commit: Option<skein_forge::api::Commit>,
    pub observed: u64,
    pub words: Box<[u8]>,
}

pub use temper_engine_domain_forge_tiers::ChecksRevision;

/// A writable repository's own revision (temper/docs/design/domain/forge/temper-dir.md, 3.1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct RepositoryRevision {
    pub repository: skein_forge::api::Repository,
    pub project: u32,
    pub number: u64,
    pub commit: Option<skein_forge::api::Commit>,
    pub files: Box<[DotTemperFile]>,
    pub observed: u64,
    pub refused: Option<DotTemperRefusal>,
}

impl RepositoryRevision {
    /// The bytes of `.temper/ci.toml` it holds, where it holds one.
    pub fn ci(&self) -> Option<&[u8]> {
        if self.number != 0 {
            for file in &self.files {
                if file.path.as_ref() == b".temper/ci.toml" {
                    return Some(&file.bytes);
                }
            }
        }
        None
    }
}

/// The last settled head and save of a work's documents (temper/docs/design/domain/documents/README.md, 2 and 4).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Documents {
    pub work: u64,
    pub repository: skein_forge::api::Repository,
    pub reference: Box<[u8]>,
    pub head: Option<skein_forge::api::Commit>,
    pub saved: Option<crate::CopySave>,
    /// The offering task until the work has a ref of its own.
    pub source: Option<u64>,
    pub unsaved_holding: Option<crate::CopyHolding>,
    pub ending: Option<DocumentsEnding>,
}

/// A final push settled before the run reports its documents save.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DocumentsEnding {
    pub attempt: u64,
    pub save: crate::CopySave,
}

/// The worker tells a push on either delivery or run end.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DocumentsSavePhase {
    Delivery,
    RunEnd,
}

/// The edits waiting on one admitted documents correction (temper/docs/design/domain/documents/README.md, 5).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct PendingDocumentsChange {
    pub work: u64,
    pub order: u64,
    pub change: crate::DocumentsChange,
}

/// The documents commit fixed at an offer's admission (temper/docs/design/domain/copies/offers.md, 2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct PendingOfferDocuments {
    pub name: Name,
    pub order: u64,
    pub commit: skein_forge::api::Commit,
}

/// The snapshot of a work's documents (temper/docs/design/domain/forge/goal-plan.md, 7).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct KeptDocuments {
    pub work: u64,
    pub repository: skein_forge::api::Repository,
    pub commit: skein_forge::api::Commit,
    pub state: KeptState,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum KeptState {
    Reading,
    Kept { files: Box<[DocumentFile]>, left: u64 },
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DocumentFile {
    pub name: Box<[u8]>,
    pub bytes: Box<[u8]>,
}

pub const GOAL_PLAN_FILES: u32 = 32;
pub const GOAL_PLAN_NAME_BYTES: u32 = 128;
pub const GOAL_PLAN_FILE_BYTES: u32 = 65_536;
pub const GOAL_PLAN_TOTAL_BYTES: u32 = 262_144;

/// The connector's durable records, wrapped by the root store.
#[expect(
    clippy::large_enum_variant,
    reason = "the durable tier row stays inline to cross the parent boundary without an extra allocation"
)]
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Stored {
    /// Identity only: a stored setting the codec refused, never its retired value.
    RefusedSetting(crate::settings::SettingKey),
    /// The connector part of a live named call.
    Call {
        key: NamedCall,
        answer: CallPayload,
    },
    /// Connector-owned payload retained under an explicit proposal's number.
    ProposedEffect(ProposedEffect),
    /// One adopted repository.
    Repository(Repository),
    /// A task held on a configured limit (protocol/configuration/limit-settings.md, 6).
    LimitHold(LimitHold),
    Copy(Box<crate::CopyRecord>),
    WaitingFile(crate::WaitingFileRecord),
    WaitingPiece {
        task: u64,
        number: u64,
        index: u32,
        piece: crate::ChatFilePiece,
    },
    HandedFile(crate::HandedFileRecord),
    HandedPiece {
        task: u64,
        number: u64,
        index: u32,
        piece: crate::ChatFilePiece,
    },
    /// One held resource.
    Hold(Hold),
    /// A live task's resources, or a kept task's repositories (temper/docs/design/domain/forge/adoption-connection.md, 1).
    Names {
        task: u64,
        resources: Box<[Name]>,
    },
    /// One topic subscription.
    Subscription(Subscriber),
    /// One branch's last observed tip.
    BranchHead(BranchHead),
    /// One pull's last published state.
    PullState(PullState),
    Ci(CiState),
    /// A merge made by this deployment, for own-change news classification.
    Landed {
        commit: skein_forge::api::Commit,
        task: u64,
    },
    /// An unsettled outbox entry. A held one is out of the client's outbox,
    /// keeping its room until a person makes it again or it is settled not
    /// made (domain/forge/effects.md, 1; jig's `domain/connectors-effects.md`, 1.3).
    Entry {
        entry: skein_forge_client::Entry,
        held: bool,
    },
    /// A client working-set row.
    Client(skein_forge_client::Stored),
    /// A goal closer's committed state.
    Closer(crate::CloserRow),
    /// A whole family-12 change, kept for the job at open.
    Change(Box<ChangeRow>),
    /// A goal issue's committed projection.
    Issue(IssueRow),
    Release(ReleaseRow),
    /// A keyed adoption outcome retained until its wall-clock end.
    Application {
        token: u64,
        until: skein_lib::Wall,
        outcome: ApplicationOutcome,
    },
    /// A forge's writer, kept before any restored effect (domain/forge/adoption-connection.md, 1).
    Writer(skein_forge_client::Writer),
    /// First Google subject for a member address (protocol/sign-in.md, 5).
    Binding {
        address: Box<[u8]>,
        subject: Box<[u8]>,
    },
    /// The forge's kinds (temper/docs/design/protocol/store.md, 2; temper/docs/design/domain/forge/change/gates.md, 3).
    Setting(crate::settings::SettingRow),
    /// A sent write not yet settled (domain/forge/effects.md, 1; protocol/store.md, 2).
    Flight {
        task: u64,
        entry: u64,
    },
    Landing(LandingRow),
    Receipt {
        key: ReceiptKey,
        receipt: Receipt,
    },
    /// A forge's durable setup and removal state (temper/docs/design/protocol/forge/engine.md, 1; temper/docs/design/domain/forge/adoption-connection.md, 1).
    Forge(ForgeRecord),
    /// The last forge number given (temper/docs/design/protocol/forge/engine.md, 1).
    PersonLink(PersonLink),
    ForgeNumber {
        last: u16,
    },
    /// The playground's durable progress (temper/docs/design/protocol/setup/playground.md).
    Playground(Playground),
    Follow(crate::FollowRow),
    Tier(TierRow),
    Verification(Verification),
    LandingLog(LandingLog),
    Milestone(crate::MilestoneRow),
    Making(crate::RepositoryMaking),
    /// A person's dismissals (temper/docs/design/domain/forge/attention.md, 1).
    Dismissed {
        party: u64,
        what: crate::PersonFact,
    },
    ProjectFacts(crate::ProjectFacts),
    DotTemperRevision(DotTemperRevision),
    RepositoryRevision(RepositoryRevision),
    KeptDocuments(KeptDocuments),
    Documents(Documents),
    PendingDocumentsChange(PendingDocumentsChange),
    PendingOfferDocuments(PendingOfferDocuments),
    PersonBrief(crate::PersonBrief),
    Looked(crate::Looked),
    Dial(crate::Dial),
    Decided(crate::Decided),
    ChatCard(crate::ChatCard),
    Device(crate::Device),
    Finding(crate::Finding),
    Escalation(crate::Escalation),
    LandedDraft(crate::LandedDraft),
    Red(crate::Red),
    RedPass(crate::RedPass),
    RedNumber {
        last: u64,
    },
    ChangeCold(Box<ChangeCold>),
    ChangeHot(Box<ChangeHot>),
    HistoryProject(crate::history::Project),
    HistoryEvent(crate::history::Event),
    HistoryChange(crate::history::ChangeIndex),
    HistoryLanding(crate::history::LandingIndex),
    HistoryLast(crate::history::Last),
    Writes(crate::writes::Writes),
}
/// One durable limit hold; `room` is the operation's additional occupancy
/// (temper/docs/design/protocol/configuration/limit-settings.md, 6).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct LimitHold {
    pub task: u64,
    pub member: Box<[u8]>,
    pub configured: u64,
    pub needed: u64,
    pub revision: u64,
    pub at: skein_lib::Wall,
    pub order: u64,
    pub room: u64,
    pub set: LimitSet,
}

/// The occupancy a refused operation would add to; a setting can bound several sets.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum LimitSet {
    Operation,
    Entries,
    Holds,
    Tasks,
    Changes,
    Steps,
    Subscriptions,
    Watches,
    Heads,
    Repositories,
    DesignWriters(Name),
}

/// A bounded connector payload awaiting an authority holder's decision.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ProposedEffect {
    pub number: u64,
    pub resource: What,
    pub entry: skein_forge_client::Entry,
}

/// Stable store key of a connector record.
/// The settings family is temper/docs/design/protocol/store.md, 2; temper/docs/design/domain/forge/change/gates.md, 3.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Key {
    Call(NamedCall),
    ProposedEffect(u64),
    Repository(skein_forge::api::Repository),
    Hold(Name),
    Names(u64),
    Subscription { task: u64, topic: Topic },
    BranchHead(Name),
    PullState(Name),
    Ci { repository: skein_forge::api::Repository, head: skein_forge::api::Commit },
    Landed(skein_forge::api::Commit),
    Entry(u64),
    Client(skein_forge_client::Key),
    Change(u64),
    Issue(u64),
    Release(u64),
    Application(u64),
    Writer(u16),
    Binding(Box<[u8]>),
    Setting(crate::settings::SettingKey),
    Flight { task: u64, entry: u64 },
    Landing(u64),
    Receipt(ReceiptKey),
    Forge(u16),
    ForgeNumber,
    Playground,
    Tier { repository: skein_forge::api::Repository, tier: Box<[u8]> },
    Verification { repository: skein_forge::api::Repository, commit: skein_forge::api::Commit },
    LandingLog { repository: skein_forge::api::Repository },
    Finding { project: u32, number: u32 },
    Dismissed { party: u64, what: crate::PersonFact },
    Making(crate::MakingKey),
    ProjectFacts { project: u32 },
    Looked { party: u64, project: u32 },
    Dial { party: u64, project: u32 },
    Decided { project: u32, number: u32 },
    Closer(u64),
    LandedDraft { repository: skein_forge::api::Repository, path: Box<[u8]> },
    Follow { project: u32, follow: u32 },
    Device { party: u64, number: u32 },
    Red { goal: u64, key: Box<[u8]> },
    RedNumber,
    RedPass { change: u64, key: Box<[u8]> },
    ChangeCold(u64),
    ChangeHot(u64),
    Milestone(u64),
    PersonBrief { party: u64, project: u32 },
    LimitHold(u64),
    Writes(Name),
    // Store family 53 follows Writes in the startup walk.
    DotTemperRevision { project: u32 },
    // Store family 54 follows DotTemperRevision in the startup walk.
    Copy(u64),
    KeptDocuments { work: u64 },
    Documents { work: u64 },
    PendingDocumentsChange { work: u64, order: u64 },
    PendingOfferDocuments { name: Name, order: u64 },
    Escalation { task: u64 },
    RepositoryRevision { forge: u16, repository: u32 },
    PersonLink { forge: u16, person: u64 },
    WaitingFile { task: u64, number: u64 },
    WaitingPiece { task: u64, number: u64, index: u32 },
    HandedFile { task: u64, number: u64 },
    // Store family 65 follows HandedFile in the startup walk.
    ChatCard { chat: u64, card: u64 },
    HistoryProject { project: u32 },
    HistoryEvent { project: u32, number: u64 },
    HistoryChange { project: u32, change: u64, number: u64 },
    HistoryLanding { project: u32, landing: u64, number: u64 },
    HistoryLast { project: u32, number: u64, change: u64 },
    HandedPiece { task: u64, number: u64, index: u32 },
}
pub use jig_domain_contract::lifecycle::RestartStage;
/// Volatile connection information, rebuilt from routing at every start (domain/forge/adoption-connection.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Connection {
    NotConnected,
    /// An owned forge the box starts when asked, its files absent (protocol/forge/README.md, 7.1).
    NotSetUp,
    /// The box runs the forge's group, at the step it last named (protocol/forge/engine.md, 8).
    SettingUp {
        step: Option<SetUpStep>,
    },
    /// The box's `failed`, or its pipe closed during the ask, with why (protocol/forge/engine.md, 8).
    SetUpFailed {
        why: Box<[u8]>,
    },
    Connecting,
    Connected {
        id: u64,
        login: Box<[u8]>,
    },
    Stopped {
        reason: Box<[u8]>,
    },
}
/// The box's word for the step it runs (protocol/setup/box.md, 1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SetUpStep {
    Fetch,
    Prepare,
    Run,
    Source,
}
/// The binary named by the box's fetch line (protocol/forge/engine.md, 8).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SetUpBinary {
    Forgejo,
    Runner,
}
/// The latest fetch line, kept in memory alone (protocol/forge/engine.md, 8).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SetUpFetched {
    pub binary: SetUpBinary,
    pub done: u64,
    pub total: Option<u64>,
}
/// The held connection's step when setup failed (domain/forge/adoption-connection.md, 1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FailedStep {
    Fetch,
    Prepare,
    Run,
    Connect,
}
/// Why a `SetUp` is refused (protocol/forge/engine.md, 8; domain/forge/adoption-connection.md, 1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SetUpRefusal {
    NotOffered,
    NotUnderTheBox,
    Busy,
    Invalid,
    Full(ForgeFull),
}
/// Installation information for the deployment's page (protocol/forge/engine.md, 4).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Installation {
    pub account: Option<(u64, Box<[u8]>)>,
    pub stray: bool,
    pub suspended: bool,
}
/// Pending task dependencies supplied by the root, never retained by the connector
/// (jig's domain/tasks/lifecycle-endings.md, 1; domain/landing.md, 4.1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ChangeDependencies {
    pub change: u64,
    pub pending: Box<[u64]>,
}

/// A held branch's making when it does not start at the landing branch's tip
/// (temper/docs/design/protocol/way-file.md, 4.2 and 4.4).
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum GoalBase {
    /// Start from this commit, with the repository's landing branch as the base.
    Offered(skein_forge::api::Commit),
    Parent(Name),
    Refused(Box<[u8]>),
    /// Read a pushed branch in the held branch's repository; keep its landing branch as the base.
    Source {
        project: u32,
        branch: Box<[u8]>,
        at: Option<skein_forge::api::Commit>,
    },
}

/// A parent or child input to the connector top.
#[derive(PartialEq, Eq, Hash, Debug)]
#[expect(clippy::large_enum_variant, reason = "change admission carries a full row across the root procedure boundary")]
pub enum Event {
    /// An ask from the engine's connector port.
    Ask(jig_domain_contract::Ask),
    /// An output whose commit has released it to the connector.
    Released(jig_domain_contract::Released),
    /// Take the checked, raised environment's at-once limits in every holder.
    LimitsRaised,
    /// Routing's chosen place, or busy after the bounded attempts (protocol/setup/place.md, 2).
    SetupPerson {
        forge: u16,
        login: Box<[u8]>,
    },
    PlaceChosen {
        request: Token,
        place: Option<Place>,
        git_program: Option<Box<[u8]>>,
    },
    HistoryLoaded {
        load: u64,
        rows: Box<[Stored]>,
        next: Option<Key>,
    },
    HistoryUnloaded {
        load: u64,
    },
    ReadHistory {
        read: u64,
        query: crate::history::Query,
    },
    /// Keep the merge judgement in the decision admitting its effect.
    Signed {
        task: u64,
        signed: Box<[SignOff]>,
    },
    /// The service's terminal for a push (domain/forge/being-told.md, 2).
    Pushed {
        party: u64,
        device: u32,
        endpoint: Box<[u8]>,
        answer: crate::PushAnswer,
    },
    SetDial {
        request: Token,
        token: Token,
        party: u64,
        project: u32,
        position: crate::DialPosition,
    },
    Overturn {
        request: Token,
        token: Token,
        party: u64,
        project: u32,
        number: u32,
    },
    Decided {
        to: skein_lib::ReplyTo,
        key: NamedCall,
        party: u64,
        project: u32,
        task: u64,
        always: bool,
        work_classes: Option<temper_protocol_reaches::Classes>,
        answering: Option<(crate::DecisionAnswer, Box<[u8]>)>,
        call: crate::DecidedCall,
    },
    MakingStarted {
        key: crate::MakingKey,
    },
    MakingCopying {
        key: crate::MakingKey,
    },
    MakingMade {
        key: crate::MakingKey,
        id: u64,
        branch: Box<[u8]>,
    },
    MakingStopped {
        key: crate::MakingKey,
        failed: crate::MakingFailed,
    },
    MakingAdopt {
        key: crate::MakingKey,
    },
    MakingAsked {
        request: Token,
        adoption: Adoption,
        repository: skein_forge::api::Repository,
    },
    MakingActed {
        key: crate::MakingKey,
        outcome: Option<crate::MakingFailed>,
    },
    MakingAgain {
        key: crate::MakingKey,
    },
    /// A due step saved these specification words on its own task.
    TierWords {
        task: u64,
        words: Box<[u8]>,
        /// The job lines this step considered, including whole lines it left out.
        jobs: Box<[u8]>,
    },
    StatusTask {
        project: u32,
        party: u64,
        task: u64,
    },
    StatusRefused {
        project: u32,
        party: u64,
    },
    StatusHeard {
        task: u64,
        report: Option<Box<[u8]>>,
    },
    FollowChangeAmended {
        task: u64,
        follows: ChangeFollows,
        words: Box<[u8]>,
    },
    TierAct {
        request: Token,
        token: Token,
        party: u64,
        call: crate::TierActRequest,
    },
    FollowAct {
        request: Token,
        token: Token,
        /// None for a tool call whose answer is returned inline and not stored here.
        retention: Option<skein_lib::Duration>,
        project: u32,
        follow: u32,
        act: crate::follows::FollowAct,
        authorized: bool,
    },
    WayCaughtUp {
        name: Name,
        task: u64,
        commit: skein_forge::api::Commit,
    },
    Follow {
        row: crate::FollowRow,
    },
    TierTask {
        repository: skein_forge::api::Repository,
        tier: Box<[u8]>,
        number: u64,
        task: u64,
    },
    TierRefused {
        repository: skein_forge::api::Repository,
        tier: Box<[u8]>,
        number: u64,
    },
    StepTier {
        task: u64,
        entry: u64,
        heard: TierHeard,
    },
    VetoTier {
        task: u64,
        entry: u64,
    },
    /// Removal completions (temper/docs/design/domain/forge/adoption-connection.md, 1).
    SecretsErased {
        forge: u16,
    },
    BoxRemoved {
        forge: u16,
    },
    OrderLanding {
        task: u64,
        changes: Box<[u64]>,
    },
    Landing {
        row: LandingRow,
    },
    /// Replace a train's refused cause, or clear its episode.
    TrainRefusal {
        repository: skein_forge::api::Repository,
        branch: Box<[u8]>,
        cause: Option<FormingRefusal>,
    },
    /// Hold each ready change a train refused below its goal would have taken, at once
    /// (temper/docs/design/domain/landing-forming.md, 3, *Refused below its goal*).
    HoldRefusedMembers {
        changes: Box<[u64]>,
        words: Box<[u8]>,
    },
    /// An uncommitted merge waits for authority: give up its number, not the turn.
    DeferLandingMerge {
        task: u64,
        entry: u64,
    },
    VetoLanding {
        task: u64,
        entry: u64,
    },
    StepLanding {
        task: u64,
        entry: u64,
        heard: LandingHeard,
    },
    /// The engine stops: finish sent entries without starting another write (domain/forge/effects.md, 1).
    Settle,
    /// A successful conversion kept its App records.
    AppRecorded {
        forge: u16,
        app: AppWay,
    },
    /// Bind the folded member address before minting a sign-in.
    Bind {
        request: Token,
        address: Box<[u8]>,
        subject: Box<[u8]>,
    },
    PlaygroundFailed {
        request: Token,
        why: StartFailure,
    },
    ResetActAnswered {
        key: [u8; 16],
        keep: bool,
    },
    /// The box ended its pipe (domain/forge/adoption-connection.md, 1).
    BoxClosed,
    /// The routing's answer to a core-admitted connect request.
    ConnectAnswered {
        forge: u16,
        request: Token,
        answer: ConnectAnswer,
    },
    AccessAnswered {
        forge: u16,
        request: Token,
        answer: Result<(), AdoptionRefusal>,
    },
    ReachableAnswered {
        forge: u16,
        request: Token,
        answer: ReachableAnswer,
    },
    AcceptAnswered {
        forge: u16,
        request: Token,
        answer: AcceptAnswer,
        stopped: Option<Box<[u8]>>,
    },
    InstallAnswered {
        forge: u16,
        request: Token,
        answer: InstallAnswer,
        stopped: Option<Box<[u8]>>,
    },
    LinkStarted {
        forge: u16,
        request: Token,
        answer: LinkStart,
    },
    LinkFinished {
        forge: u16,
        request: Token,
        answer: LinkEvidence,
    },
    /// The latest held GitHub way ended without an installation (client/forge/served.md, 1).
    WayEnded {
        forge: u16,
        why: Box<[u8]>,
    },
    ConnectEnded {
        stop: Option<AdminStop>,
        forge: u16,
        request: Token,
        connected: bool,
        why: Option<Box<[u8]>>,
    },
    /// The routing's answer to a core-admitted setup request.
    SetUpAnswered {
        forge: u16,
        request: Token,
        answer: SetUpAnswer,
    },
    FirstMade {
        forge: u16,
        id: u64,
    },
    FirstFailed {
        forge: u16,
        step: CreateStep,
    },
    Connection {
        forge: u16,
        state: Connection,
    },
    Fetched {
        forge: u16,
        fetched: SetUpFetched,
    },
    Installation {
        forge: u16,
        installation: u64,
        state: Option<Installation>,
    },
    /// Decide one core-admitted keyed adoption and keep its outcome.
    FileUpload {
        request: Token,
        token: Token,
        retention: skein_lib::Duration,
        person: Option<u64>,
        upload: crate::FileUpload,
        chat: Option<crate::FileChat>,
    },
    Application {
        request: Token,
        token: Token,
        retention: skein_lib::Duration,
        ask: Ask,
        role: Option<jig_domain_core_vocabulary::people::Role>,
        carried: Option<jig_domain_core_vocabulary::Carried>,
    },
    Looked {
        request: Token,
        token: Token,
        party: u64,
        project: u32,
        act: crate::LookAct,
    },
    /// A core-admitted dismissal (temper/docs/design/domain/forge/attention.md, 1).
    Dismiss {
        request: Token,
        token: Token,
        party: u64,
        what: crate::PersonFact,
    },
    /// A chat lease, after the root has checked its requester.
    Attend {
        request: Token,
        token: Token,
        party: u64,
        call: crate::Attend,
        authorized: bool,
    },
    /// The core's answer to the application's adoption part.
    ApplicationAnswered {
        request: Token,
        outcome: jig_domain_core_vocabulary::people::Outcome,
    },
    /// Drop a projection only after the core has settled its closing feed.
    ForgetProjection {
        goal: u64,
    },
    /// Plan a charter document as a connector-owned section.
    PlanDocument {
        section: Token,
        document: Box<BriefDocument>,
    },
    /// Keep a connector-owned section source while the core budgets its brief.
    PlanBrief {
        section: Token,
        source: BriefSource,
        partner: Option<Token>,
    },
    /// Gather a planned section with the core's allotted budget.
    GatherPlanned {
        section: Token,
        task: u64,
        parts: u32,
        bytes: u32,
        ci_budget: u32,
        deadline: skein_lib::Time,
    },
    /// Gather one pinned, connector-owned section for a run brief.
    GatherBrief {
        owner: Token,
        source: BriefSource,
        parts: u32,
        bytes: u32,
        max_job_bytes: u32,
    },
    /// Gather a section and retain its rendered bytes until the root takes or drops its token.
    GatherBriefHeld {
        section: Token,
        source: BriefSource,
        parts: u32,
        bytes: u32,
        max_job_bytes: u32,
    },
    /// Cut retained words to the brief's allotment; CI keeps whole check heads and log tails.
    CutBrief {
        section: Token,
        bytes: u32,
    },
    /// Transfer retained words to the root for a completed assignment.
    TakeBrief {
        section: Token,
    },
    /// Release a section, including one still gathering.
    DropBrief {
        section: Token,
    },
    /// Read current permissions, settings, protection and collaborators.
    Adopt {
        request: Token,
    },
    /// The root has committed the adoption and its role seed.
    TakeAdoption {
        repository: skein_forge::api::Repository,
        request: Token,
    },
    /// Withdraw a just-adopted repository when its parent cannot commit the role seed.
    ForgetAdoption {
        repository: skein_forge::api::Repository,
        restore: Option<Repository>,
    },
    /// Replace the resources this live task names.
    Names {
        task: u64,
        resources: Box<[Name]>,
    },
    /// Replace a live task's resources; a released task's kept row stays as it is.
    Rename {
        task: u64,
        resources: Box<[Name]>,
    },
    /// The task is erased: drop what the connector keeps of its names.
    Unnamed {
        task: u64,
    },
    /// Take a hold or hand one down from its current holder.
    Hold {
        entry: u64,
        task: u64,
        resource: Name,
        from: Option<u64>,
    },
    /// Start a hold's outbox effect after its taking has been recorded.
    ResourceHold {
        entry: u64,
        task: u64,
        resource: jig_domain_contract::resources::Name,
    },
    /// Take a goal branch with a resolved start commit or non-default base.
    HoldGoal {
        entry: u64,
        task: u64,
        resource: Name,
        base: GoalBase,
    },
    /// Claim writer slots for one task's attempt.
    Claim {
        task: u64,
        attempt: u64,
        writes: Box<[Name]>,
        designs: Box<[Name]>,
        holders: Box<[u64]>,
    },
    /// Keep the due start already selected for this assignment.
    CopyAssigned {
        task: u64,
        turn: crate::CopyTurn,
        files: Option<Box<[u64]>>,
    },
    /// A fenced answer from a copy's turn.
    CopyAnswered {
        task: u64,
        attempt: u64,
        work: Box<crate::CopyWork>,
    },
    /// Seed new work at the documents commit of an accepted offer.
    StartDocuments {
        task: u64,
        source: u64,
        commit: skein_forge::api::Commit,
    },
    /// The final save of a writable documents item, from its fenced attempt.
    DocumentsAnswered {
        name: Name,
        task: u64,
        attempt: u64,
        outcome: crate::CopyLanding,
    },
    /// Release slots and confirm each branch, head and checked-delivery flag.
    Answered {
        task: u64,
        attempt: u64,
        pushed: Box<[(Name, skein_forge::api::Commit, bool)]>,
    },
    /// Settle an attempt's admitted pushes, independent of its reported heads.
    Finished {
        task: u64,
        attempt: u64,
        lost: bool,
    },
    /// Read a lost writer's resource afresh before making its slot available.
    Lost {
        task: u64,
        attempt: u64,
    },
    /// Retain an explicitly proposed agent effect without making it.
    KeepProposedEffect {
        row: ProposedEffect,
    },
    /// Remove the payload of a terminal proposal.
    DropProposedEffect {
        number: u64,
    },
    /// Enqueue a checked effect in the same decision as its cause.
    Enqueue {
        entry: skein_forge_client::Entry,
    },
    /// Keep an admitted call's entry into its flight's reserved room.
    EnqueueCall {
        owner: Token,
        entry: skein_forge_client::Entry,
    },
    /// Keep a projection candidate after core admission.
    KeepProjection {
        row: IssueRow,
        entry: skein_forge_client::Entry,
    },
    /// Return a projection flight's room when it ends without an entry.
    DropProjection {
        entry: u64,
        goal: u64,
    },
    /// A milestone's identity and end from the tracked-task projection (domain/milestones.md, 8).
    Milestone {
        row: crate::MilestoneRow,
    },
    /// Describe the next write for a goal projection.
    Project {
        entry: u64,
        repository: skein_forge::api::Repository,
        view: issues::GoalView,
    },
    /// The root could not translate or authorize a goal projection.
    FailProjection {
        goal: u64,
        repository: skein_forge::api::Repository,
        closing: bool,
    },
    /// Continue the latest authorized snapshot after an outbox outcome or interval.
    ProjectDesired {
        entry: u64,
        goal: u64,
    },
    /// Give a full table an unpinned row's room, settled first (domain/forge/change/records.md, 1).
    DropChange {
        task: u64,
    },
    /// Drop an unpinned change with its task's record, full table or not (domain/forge/change/records.md, 1).
    DropErased {
        task: u64,
    },
    /// Register one activated change task with its held branch.
    Change {
        row: ChangeRow,
    },
    /// A change's goal's priority moved (domain/forge/queues.md).
    Priority {
        task: u64,
        priority: i32,
    },
    /// Commit the deployment repair identity beside the task creation decision.
    QueueRepairStarted {
        owner: u64,
        repair: u64,
    },
    /// A job attempt was claimed or its result consumed in the root decision.
    JobHistory {
        task: u64,
        job: crate::history::JobStep,
    },
    /// Forget a suspended attempt's pending read-back without recording a failure.
    JobSuspended {
        task: u64,
        child: u64,
        attempt: u32,
    },
    /// Remember a committed procedure child and its role in this change.
    Delegated {
        task: u64,
        child: u64,
        kind: change::Delegate,
        recipe: Option<crate::change_way::DelegateRecipe>,
        /// For a close job only, the goal and landing tips read by its decision, if both were read.
        close_at: Option<change::CloseAt>,
    },
    /// The whole procedure batch was refused before a child number was admitted.
    DelegateAdmissionRefused {
        task: u64,
        kind: change::Delegate,
    },
    /// Reconsider an unsent direct landing after its requirements wait or refuse.
    LandVeto {
        task: u64,
        refusal: Option<Box<[u8]>>,
    },
    /// A proposed child was refused by tasks before creation; keep a releasable state.
    DelegateRefused {
        task: u64,
        child: u64,
    },
    /// Keep the successful producer's title and report before its result wakes the change.
    ProducedTitle {
        task: u64,
        child: u64,
        title: Box<[u8]>,
        report: Box<[u8]>,
    },
    /// Save a producing child's raised lines as its successful terminal is written.
    ProducedRaised {
        task: u64,
        lines: Box<[u8]>,
        bound: u32,
    },
    /// Resolve the named child's terminal result or close job's failure hold before stepping again.
    DelegateResult {
        task: u64,
        child: u64,
        /// The recovered end's stall origin, floored by a later release.
        ended_at: Option<skein_lib::Wall>,
        status: change::Status,
        /// The gate child returned verdict 1 or 2, not another kind of terminal.
        review_verdict: bool,
        /// The child explicitly concluded that no change applies.
        no_change: bool,
        /// A repair concluded with the flake verdict.
        flake: bool,
        no_test: bool,
        /// The child failed to produce a result, rather than returning a negative verdict.
        failed: bool,
        lost: bool,
        /// The delegate was cancelled; it supplied no verdict and used no review retry.
        cancelled: bool,
        words: Box<[u8]>,
    },
    /// The last pending dependency ended done; refresh producing and end its unrequested stall hold.
    DependenciesMet {
        task: u64,
    },
    /// Save the relay admitted with a change's procedure step.
    Relayed {
        task: u64,
        questions: change::Questions,
    },
    /// A relay question refused by jig holds with its words and stays unasked.
    RelayRefused {
        task: u64,
        questions: change::Questions,
        words: Box<[u8]>,
    },
    /// The live producer's preparation could not merge a dependency head (domain/forge/change/questions.md, 1).
    StartConflicted {
        child: u64,
        tag: u64,
        head: skein_forge::api::Commit,
    },
    /// A counted person's request refused the change's merge (domain/forge/change/gates.md, 1).
    ReviewRequested {
        task: u64,
        head: skein_forge::api::Commit,
    },
    /// Jig made an owner ask, or the root found an unlinked live one.
    OwnerAskLinked {
        change: u64,
        ask: OwnerAsk,
    },
    /// Jig made an approval ask for a rule, or the root found an unlinked live one.
    RuleApprovalLinked {
        change: u64,
        key: ApprovalKey,
        ask: OwnerAsk,
    },
    /// The project has no person who can take this owner ask.
    OwnerAskUnavailable {
        task: u64,
        words: Box<[u8]>,
    },
    /// A linked owner ask ended (temper/docs/design/domain/forge/temper-dir.md, 5.3).
    OwnerAskEnded {
        change: u64,
        task: u64,
        end: OwnerAskEnd,
    },
    /// Re-derive the queue after the root keeps changed review facts (domain/forge/queues.md).
    ReviewsChanged {
        task: u64,
    },
    /// The root cannot step an asked waiter while its task is held.
    RoomUnavailable {
        task: u64,
    },
    /// Gather fresh forge facts and step one registered change.
    StepChange {
        /// The change's current authority delegates to the merge kind (domain/forge/change/repairs.md).
        merge_job: bool,
        task: u64,
        entry: u64,
        heard: change::Heard,
        gates: Box<[change::GateReport]>,
        queue_repair_active: bool,
        kept: bool,
        pending: Box<[change::Pending]>,
    },
    /// A goal closer's progress joins its procedure step.
    Closer {
        row: crate::CloserRow,
    },
    /// Commit the admitted relay without replacing concurrent step progress.
    CloserRelayed {
        task: u64,
        relay: temper_engine_domain_forge_closer::relay::Relay,
    },
    /// Park without a closer read.
    ParkCloser {
        task: u64,
        wait: crate::closer::CloserPark,
    },
    /// Read the next pending CI selection for the closer report.
    ReadCloserSelection {
        task: u64,
        repository: skein_forge::api::Repository,
    },
    /// Read fresh containment for the named closer step, optionally proving an unchanged repair.
    CheckCloser {
        task: u64,
        step: u64,
        repository: skein_forge::api::Repository,
        branch: Box<[u8]>,
        base: Box<[u8]>,
        repair: Option<skein_forge::api::Commit>,
    },
    /// A change's task ending before its resources finish releasing.
    ChangeEnding {
        task: u64,
        ending: Ending,
    },
    /// The close change keeps the failure, not the failed job, when it holds.
    RetireFailedChangeJob {
        task: u64,
        child: u64,
    },
    /// A requester or person released a held change.
    ReleaseChange {
        task: u64,
        release: Option<TaskRelease>,
    },
    /// A held goal is active again after its drift was released (domain/forge/branches.md, 3).
    GoalReleased {
        task: u64,
    },
    /// Wait for a closing task's prior effects before cleanup begins.
    SettleEffects {
        task: u64,
        root: u64,
        ending: ReleaseEnding,
    },
    /// A closing task's saved work: each branch becomes its hold before the
    /// release that follows (domain/forge/branches.md).
    SavedWork {
        task: u64,
        branches: Box<[Name]>,
    },
    /// Release a closing task's holds after prior effects settled.
    Release {
        task: u64,
        root: u64,
        ending: ReleaseEnding,
        reason: Option<Box<[u8]>>,
        entry: u64,
    },
    /// Continue a release after one of its outbox effects settles.
    ContinueRelease {
        task: u64,
        entry: u64,
    },
    /// Supply a fresh entry for a missing goal branch (domain/forge/branches.md, 1).
    ContinueGoalBranch {
        task: u64,
        entry: u64,
    },
    /// Read and make a goal's branch after its making hold is released.
    RetryGoalBranch {
        task: u64,
    },
    /// Lift a held projection after a person resolves its permanent failure.
    ReleaseProjection {
        goal: u64,
    },
    /// The root has durably committed this entry.
    Committed {
        entry: u64,
    },
    /// A person settled a held entry: make it again, or record it not made
    /// (domain/forge/effects.md, 1; jig's `domain/connectors-effects.md`, 1.3).
    Resolve {
        entry: u64,
        again: bool,
    },
    /// Withdraw an entry whose write has not gone out.
    Withdraw {
        entry: u64,
    },
    /// Root authority vetoed a new, unsent change effect in this decision.
    VetoChange {
        task: u64,
        entry: u64,
        prior: change::Change,
        /// Holds, refusals and pending dependencies end the turn; an approval wait does not.
        leaves_queue: bool,
    },
    /// Subscribe a live task to a topic.
    Subscribe {
        subscription: Subscriber,
    },
    /// Unsubscribe a task from a topic.
    Unsubscribe {
        task: u64,
        topic: Topic,
    },
    /// One provider hint passed from the protocol.
    Hint {
        hint: skein_forge::api::Hint,
    },
    /// A client event returned after an earlier connector request.
    Client(skein_forge_client::Event),
    /// Restore one durable connector record.
    Restore {
        record: Stored,
    },
    /// Finish restoration and reconcile loaded entries.
    Restored {
        clock: skein_forge_client::RecoveryClock,
    },
    /// Read afresh and settle the restored outbox while the engine serves.
    CatchUp,
    /// A wait report was not admitted; it did not decide a procedure step.
    WaitsRefused {
        task: u64,
        why: jig_domain_core_vocabulary::ReportRefusal,
    },
    /// A connected Forgejo's Check found the user its tokens answer as: the connector keeps its
    /// login as the record's bot (protocol/forge/engine.md, 2).
    BotLogin {
        forge: u16,
        login: Box<[u8]>,
    },
    /// The deployment's sole owner, handed by the root at each start (temper/docs/design/domain/root-restart.md, 1.1).
    Owner {
        party: Option<u64>,
    },
    /// What a setup run read of the forge's person (temper/docs/design/domain/forge/adoption-person.md, 1).
    PersonOf {
        forge: u16,
        answer: PersonAnswer,
    },
    AddDevice {
        request: Token,
        token: Token,
        party: u64,
        person: bool,
        call: crate::AddDevice,
    },
    LinkAccount {
        request: Token,
        token: Token,
        person: Option<u64>,
        call: LinkAccount,
    },
    RemoveDevice {
        request: Token,
        token: Token,
        party: u64,
        number: u32,
    },
}
/// The owner of the root's fresh read `serial`: bit 61 alone of the top five
/// bits, the serial below 2^59; `None` past that (temper/docs/design/domain/forge/keeping-up.md, 3).
#[must_use]
pub fn root_read(serial: u64) -> Option<Token> {
    if serial < 1_u64.checked_shl(59).expect("read serial bound fits u64") {
        Some(Token::new(serial | 1_u64.checked_shl(61).expect("root read bit fits u64")))
    } else {
        None
    }
}

/// Whether a client owner is in the root's read range: bits 63 to 59 are
/// 0, 0, 1, 0, 0 (temper/docs/design/domain/forge/keeping-up.md, 3).
#[must_use]
pub fn is_root_read(owner: Token) -> bool {
    owner.raw().checked_shr(59).expect("read range shift fits u64") == 0b0_0100
}

/// A warm job's selected worker, repository and landing tip
/// (temper/docs/design/domain/forge/warm-jobs.md, sections 2–4).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct WarmTarget {
    pub worker: u32,
    pub repository: skein_forge::api::Repository,
    pub project: u32,
    pub branch: Box<[u8]>,
    pub head: skein_forge::api::Commit,
}

/// The connector's output to the root, including child API calls.
/// Change decisions and stored records travel inline.
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum Request {
    /// An answer or fact for the engine's connector port.
    Up(jig_domain_contract::Up),
    /// A table report, words after `serve: ` (protocol/service-process.md, 1.3).
    FullTableFact {
        words: Box<[u8]>,
    },
    /// Choose a loopback port before making the record (protocol/setup/place.md, 2).
    ChoosePlace {
        request: Token,
        kind: BoxKind,
        login: Box<[u8]>,
    },
    LoadHistory {
        load: u64,
        range: crate::history::HistoryRange,
        after: Option<Key>,
        most: u32,
    },
    HistoryPage {
        read: u64,
        answer: crate::history::Reply,
    },
    Decided {
        to: skein_lib::ReplyTo,
        key: NamedCall,
        took: Option<Box<[u8]>>,
        reach: Option<temper_protocol_reaches::Reach>,
        question: Option<crate::QuestionDecision>,
    },
    MakingCopied {
        key: crate::MakingKey,
    },
    MakingAct {
        key: crate::MakingKey,
        act: [u8; 16],
        adoption: Adoption,
        repository: skein_forge::api::Repository,
    },
    /// Make Home's brief task (temper/docs/design/domain/forge/status-agent.md, 1).
    StatusRun {
        project: u32,
        party: u64,
        since: skein_lib::Wall,
        words: Box<[u8]>,
        findings: Box<[u8]>,
        signers: Box<[u64]>,
    },
    CatchUpLanding {
        repository: skein_forge::api::Repository,
        branch: Box<[u8]>,
    },
    CatchUpMade {
        name: Name,
    },
    /// Make the tier run's task; the root answers `TierTask` or `TierRefused`.
    FollowRun {
        project: u32,
        follow: u32,
    },
    CancelFollow {
        project: u32,
        task: u64,
        reason: Box<[u8]>,
    },
    TierRun {
        repository: skein_forge::api::Repository,
        tier: Box<[u8]>,
        number: u64,
        tip: skein_forge::api::Commit,
    },
    /// Make the warm task. The forge keeps the flight until the root reports its end.
    WarmJob(WarmTarget),
    /// The deployment's warm rows changed.
    MarkedBases,
    /// File a landing's red under `wait: cleared`, after its news (domain/red-findings.md, 2).
    FileRedFinding {
        task: u64,
        /// The lowest-numbered goal told, subject to the root's route admission.
        goal: Option<u64>,
        filing: crate::findings::VerdictFiling,
    },
    /// File a landing tier's verdict in the decision keeping it (domain/red-findings.md, 9).
    FileVerdict {
        task: u64,
        filing: crate::findings::VerdictFiling,
    },
    /// Return a judged finding through the root's holder and news path.
    ReturnFinding(crate::Finding),
    /// A finding write or landing touched a held closer's acceptance check.
    RecheckAcceptance {
        task: u64,
        project: u32,
        revision: u64,
    },
    /// Resolve the filer's project role in the decision integrating this claim.
    AskFinding {
        project: u32,
        number: u32,
        claim: u32,
    },
    /// A finding ceased to hold this generation in the forge's decision.
    SettleFindingHolding {
        project: u32,
        number: u32,
        task: u64,
        generation: u64,
    },
    /// One page of holdings due for the backstop, earliest first.
    HoldingBackstop {
        owners: Box<[crate::HoldingOwner]>,
    },
    /// A live repair passed its wall deadline; ask jig to fail it once per start.
    FailRepair {
        project: u32,
        task: u64,
        until: skein_lib::Wall,
    },
    TierDecision {
        task: u64,
        decision: TierDecision,
        /// Execution facts retained when a terminal decision clears the tier row.
        projection: Option<TierProjection>,
        entry: Option<u64>,
    },
    /// Make or refresh the runtime (temper/docs/design/protocol/forge/engine.md, 2).
    ForgeKept(ForgeRecord),
    /// Drop the runtime and erase secrets (temper/docs/design/protocol/forge/engine.md, 3).
    ForgeGone {
        forge: u16,
    },
    /// Start a box group by kind (temper/docs/design/protocol/setup/box.md, 1).
    BoxGroup {
        forge: u16,
        kind: BoxKind,
        request: Token,
    },
    /// Remove the box group (temper/docs/design/protocol/setup/box.md, 1).
    BoxRemove {
        forge: u16,
    },
    LandingNews {
        task: u64,
        member: u16,
        step: LandingNews,
    },
    /// A change newly logged into its repository's landing branch.
    WorkLanded {
        change: u64,
        merge: skein_forge::api::Commit,
    },
    /// A chat's linked change ended, with the choice of the offer it took last.
    CopyChangeEnded {
        chat: u64,
        change: u64,
        offer: u32,
        class: Class,
        merge: Option<skein_forge::api::Commit>,
    },
    AskDropped {
        change: u64,
        words: Box<[u8]>,
    },
    /// Facts are gathered; the root admits the decision in its due procedure step.
    LandingReady {
        task: u64,
    },
    LandingDecision {
        task: u64,
        decision: landing::Decision,
        entry: Option<u64>,
        evidence: Option<Box<[LandingEvidence]>>,
        /// Nonempty trailer blocks, only for Prepare.
        head_trailers: Box<[LandingHeadTrailers]>,
    },
    /// The client finished sent entries or reached its bound; those without an outcome.
    Settled {
        unfinished: Box<[Unfinished]>,
    },
    /// The root holds this answer behind the decision's durable commit.
    Bound {
        request: Token,
        answer: BindAnswer,
    },
    /// Make the playground's ordinary records (temper/docs/design/protocol/setup/playground.md).
    PlaygroundActs {
        request: Token,
        forge: u16,
    },
    /// Send the reset's kept act (temper/docs/design/protocol/setup/playground.md).
    ResetAct {
        key: [u8; 16],
        act: ResetAct,
    },
    /// Ask the box link to set up the forge (protocol/forge/engine.md, 8).
    SetUp {
        forge: u16,
        request: Token,
        first: SetUpFirst,
    },
    Connect {
        forge: u16,
        request: Token,
        how: How,
        carried: jig_domain_core_vocabulary::Carried,
    },
    Manifest {
        forge: u16,
        request: Token,
        back: Option<Box<[u8]>>,
    },
    Accept {
        forge: u16,
        request: Token,
        installation: core::num::NonZeroU64,
    },
    Install {
        forge: u16,
        request: Token,
        back: Option<Box<[u8]>>,
    },
    LinkStart {
        forge: u16,
        person: u64,
        request: Token,
        client: Box<[u8]>,
        place: Place,
    },
    LinkFinish {
        forge: u16,
        person: u64,
        request: Token,
        code: Box<[u8]>,
    },
    AdoptAccess {
        forge: u16,
        request: Token,
        owner: Box<[u8]>,
        name: Box<[u8]>,
        expected: Option<core::num::NonZeroU64>,
    },
    Reachable {
        forge: u16,
        request: Token,
        installation: Option<u64>,
        page: u32,
    },
    WelcomeRepository {
        forge: u16,
        request: Token,
        installation: u64,
        account: u64,
        login: Box<[u8]>,
    },
    CarriedUnused {
        number: u64,
    },
    EraseCarried {
        number: u64,
    },
    /// The deployment's forges document changed.
    MarkedForges,
    /// The chat named by an erased judgement of its work (domain/copies/following.md, 7).
    CopyJudgementErased {
        chat: u64,
    },
    /// A finding's blame marks its goals' and milestones' parts (domain/red-findings.md, 10).
    PartMarked {
        task: u64,
    },
    /// Replace a procedure's current waits in the core.
    Waits {
        task: u64,
        waits: List<jig_domain_core_vocabulary::Reported>,
    },
    /// The follow's source read exhausted its step figure.
    FollowStalled {
        task: u64,
        words: Box<[u8]>,
    },
    /// Changed panel subjects, bounded by `MARKED` (domain/root.md, 9).
    Marked {
        tasks: Box<[u64]>,
    },
    ApplicationPart {
        request: Token,
        adoption: Adoption,
        repository: skein_forge::api::Repository,
    },
    ApplicationDone {
        request: Token,
        token: Token,
    },
    ApplicationAgain {
        request: Token,
        why: jig_domain_core_vocabulary::people::Again,
    },
    /// A successful application accepted this exact offer. The token names its kept outcome.
    OfferAccepted {
        holder: u64,
        offer: u32,
        token: Token,
    },
    /// A successful CI repair supplied a new head for the change to check.
    CiRepairHead {
        task: u64,
        from: skein_forge::api::Commit,
        head: skein_forge::api::Commit,
    },
    FollowAnswer {
        request: Token,
        refusal: Option<Box<[u8]>>,
    },
    /// A pushed or first-read change head can enable its dependents (domain/forge/change/questions.md, 1).
    StepDependents {
        task: u64,
    },
    /// A closer's fresh containment read can resume its due step.
    CloserChecked {
        task: u64,
    },
    /// The connector has fresh news or a retry deadline for its procedure.
    WakeProcedure {
        task: u64,
    },
    /// Current role and hold admission for one named resource.
    Resource {
        project: u32,
        name: Name,
        role: crate::Access,
        hold: crate::resources::HoldKind,
    },

    /// Drop a goal's core CI subscription at restart (domain/forge/topics.md, 1.2).
    GoalUntopic {
        goal: u64,
        topic: Topic,
    },
    /// Feed the next bounded read of a forge section to this connector's client.
    BriefClient {
        event: skein_forge_client::Event,
    },
    /// One connector-owned section is ready for the root to route to the brief.
    BriefReady {
        owner: Token,
        read: BriefRead,
    },
    /// A held section has this rendered size, or its gather/cut failed.
    BriefSized {
        section: Token,
        size: Result<u32, crate::BriefUnread>,
    },
    /// A section read failed, whether or not its paired brief goes on (domain/forge/change/repairs.md).
    BriefReadRefused {
        section: Token,
        stage: &'static str,
        reason: &'static str,
        heads: Option<(skein_forge::api::Commit, skein_forge::api::Commit)>,
        error: Option<skein_forge::api::Error>,
    },
    /// A held section transferred its rendered bytes to the root.
    BriefTaken {
        section: Token,
        bytes: Option<Box<[u8]>>,
    },
    /// Terminal result of a repository adoption, for the root's person route.
    Adopted {
        reply_to: Token,
        result: Result<Adopted, skein_forge::api::Error>,
    },
    /// Save one record atomically with the current decision, carrying the
    /// owner's post-commit entry and read-afresh handoffs without inspecting it.
    Save {
        record: Stored,
        release: Option<u64>,
        read_afresh: Option<Name>,
    },
    /// Save the whole repository revision and say whether the read moved the ways in force.
    SaveTemperRevision {
        row: DotTemperRevision,
        moved: bool,
        ways_moved: bool,
        old_areas: Option<Box<[crate::AreaInForce]>>,
    },
    /// A retained home file does not read under this build.
    UnreadableAreas {
        project: u32,
        commit: skein_forge::api::Commit,
    },
    /// Erase one record atomically with the current decision.
    Erase {
        key: Key,
    },
    /// A resource is held or a writer slot is taken.
    Taken {
        task: u64,
        resource: Name,
        by: u64,
    },
    /// A request cannot proceed for a cause without its own typed refusal.
    Refused {
        task: u64,
    },
    /// A named operation failed with its resource and admission or backend cause.
    ResourceRefused {
        task: u64,
        operation: &'static [u8],
        resource: Option<Name>,
        cause: crate::RefusalCause,
    },
    /// A new head did not fit (temper/docs/design/domain/forge/keeping-up.md, 1).
    HeadRefused {
        task: Option<u64>,
        resource: Name,
        configured: u64,
        needed: u64,
    },
    /// A goal's own branch could not be made (domain/forge/branches.md, 1).
    MakeFailed {
        task: u64,
        resource: Name,
        reason: Box<[u8]>,
    },
    /// A run ended, but its branch could not be read afresh.
    LostReadFailed {
        task: u64,
        attempt: u64,
        resource: Name,
        reason: Box<[u8]>,
    },
    /// An entry settled or remains uncertain; root routes the task's news.
    Outcome {
        entry: u64,
        task: u64,
        /// The connector's account survives retirement of its outbox entry.
        account: Option<Box<[u8]>>,
        outcome: skein_forge_client::Outcome,
    },
    /// A prior effect or release write settled; advance the closing task.
    ContinueRelease {
        task: u64,
    },
    /// A missing goal branch needs a fresh outbox number (domain/forge/branches.md, 1).
    ContinueGoalBranch {
        task: u64,
    },
    /// A failed task's resource remains held by its tree root until that root closes.
    Retained {
        task: u64,
        root: u64,
        resource: Name,
    },
    /// Cleanup failed and the closing task needs a person's decision.
    ReleaseFailed {
        task: u64,
        entry: Option<u64>,
        words: Box<[u8]>,
    },
    /// A connector-described projection candidate, awaiting core admission.
    ProjectionEffect {
        row: IssueRow,
        entry: skein_forge_client::Entry,
        description: crate::ProjectionEffect,
    },
    /// A projection has to wait until its interval or prior effect settles.
    ProjectAfter {
        goal: u64,
        when: Option<skein_lib::Wall>,
    },
    /// A projection could not continue under current facts or limits.
    ProjectionFailed {
        goal: u64,
    },
    /// A ready change's fresh review evidence for the root to judge (domain/forge/change/gates.md, 2).
    Reviewed {
        task: u64,
        evidence: ChangeEvidence,
        /// The pending step, when it needs the root’s mapped owner reviews.
        temper_dir: Option<Token>,
    },
    /// This step waits for an owner to approve landing the change at its own head.
    OwnerApproval {
        task: u64,
        head: skein_forge::api::Commit,
        what: Box<[u8]>,
        until: skein_lib::Wall,
    },
    /// This step waits for a rule's approval in temper at the change's own head.
    RuleApproval {
        task: u64,
        head: skein_forge::api::Commit,
        key: ApprovalKey,
        people: u32,
    },
    /// Cancel an ask as its change clears the link.
    WithdrawOwnerAsk {
        change: u64,
        task: u64,
        reason: Box<[u8]>,
    },
    /// Fresh observations are ready to be judged under the deployment’s current budget enforcement.
    JudgeChange {
        task: u64,
    },
    /// A change policy step and its checked effect entry, when any.
    ChangeDecision {
        task: u64,
        decision: change::Decision,
        entry: Option<u64>,
        evidence: Option<ChangeEvidence>,
        /// For a decision to delegate a close job only, the goal and landing tips, if both were read.
        close_at: Option<change::CloseAt>,
        /// For a fresh close refusal only, the larger account to send to the goal once.
        close_refusal: Option<Box<[u8]>>,
    },
    /// A fresh read confirmed the same judgement. Only rejection needs its previous hold's account.
    ReplayJudgement {
        task: u64,
        replay: change::Replay,
        prior_rejection: Box<[u8]>,
    },
    /// The relay already held the task; the change's row keeps the refusal evidence.
    RelayRefusal {
        task: u64,
    },
    /// A relay's message-room figure ran out. Hold without admitting another relay step.
    ChangeRelayStalled {
        task: u64,
    },
    /// Task-specific news with a connector classification.
    News {
        task: u64,
        subscription: u64,
        topic: Topic,
        news: News,
        class: Class,
    },
    /// Drift holds this task until a person releases it.
    Drift {
        task: u64,
        resource: Name,
    },
    /// A bounded provider call, released after preceding progress commits.
    Call {
        call: Token,
        repository: skein_forge::api::Repository,
        op: skein_forge::api::Op,
    },
    /// One bounded fresh connector read for a root worker tool.
    Read {
        owner: Token,
        result: Result<skein_forge::api::Answer, skein_forge::api::Error>,
    },
    /// Run a Replace: Check on a connected Forgejo, Paste with the kept App id on GitHub
    /// (protocol/forge/engine.md, 2).
    Replace {
        forge: u16,
        request: Token,
        carried: jig_domain_core_vocabulary::Carried,
    },
    LandingRead(LandingReadNote),
    StartupWarning {
        line: Box<[u8]>,
    },
    /// A stored link disagreed with the rows, or an old ask could not fit (domain/landing-members.md, 4.2).
    LinkDisagreed {
        change: u64,
        named: u64,
        landing: Option<u64>,
    },
    ConversionAskDropped {
        change: u64,
        landing: u64,
        kind: &'static str,
    },
    /// A taskless landing ended at start (temper/docs/design/domain/landing-liveness.md, 6.2).
    LandingUnmade {
        task: u64,
        repository: skein_forge::api::Repository,
        branch: Box<[u8]>,
        changes: Box<[u64]>,
        settled_entries: Box<[u64]>,
        readback: bool,
        landed: Box<[u64]>,
        unrecorded: Box<[u64]>,
    },
    /// A taskless hold with no live writer dropped in Link.
    HoldDropped {
        name: Name,
        task: u64,
    },
    /// A forge's link changed or was refused (temper/docs/design/domain/forge/adoption-person.md, 1).
    LinkNoted {
        forge: u16,
        note: LinkNote,
    },
    /// A person's own link changed or was refused (temper/docs/design/domain/forge/adoption-person.md, 2).
    PersonLinkNoted {
        forge: u16,
        person: u64,
        note: PersonLinkNote,
    },
}

/// Whether this member address belongs to the presented Google subject.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BindAnswer {
    Bound,
    Another,
    /// Every binding row is taken: rows outlive their members (protocol/sign-in.md, 5).
    Full,
}

/// A sent entry still without its outcome when the client’s stop bound passed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Unfinished {
    pub entry: u64,
    pub task: u64,
}

/// Execution facts for the tier task's specification (temper/docs/design/domain/after-landing-storage.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TierProjection {
    pub parts: Box<[u8]>,
    pub jobs: Box<[u8]>,
    pub landing_tip: Option<skein_forge::api::Commit>,
}

/// A tier task's step (temper/docs/design/domain/after-landing-storage.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum TierDecision {
    Wait { until: Option<skein_lib::Wall> },
    Held { words: Box<[u8]> },
    Done { words: Box<[u8]> },
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TierHeard {
    pub released: bool,
    /// The root's `tasks.message_bytes`, for the red finding's news body.
    pub message_bytes: u32,
}
/// A goal branch a tier following goal branches follows (temper/docs/design/domain/after-landing-runs.md, 2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TierGoal {
    /// The goal task holding the branch.
    pub goal: u64,
    /// `temper/<root>/g<goal>`, as the hold names it.
    pub branch: Box<[u8]>,
    /// The branch's newest tip seen since the goal's hold made it.
    pub tip: Option<skein_forge::api::Commit>,
    /// The tip its last run tested.
    pub ran: Option<skein_forge::api::Commit>,
    /// What its last run failed again after its rerun; empty when green.
    pub failing: temper_engine_domain_forge_tiers::Failures,
    /// When its last run started.
    pub started: Option<skein_lib::Time>,
}
/// Why a tier's run is held (temper/docs/design/domain/after-landing-runs.md, section 2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum TierHeld {
    /// Past the project's `tier_retries`: the last runner fault's kind.
    Faults(landing::Fault),
    /// Waiting or blocked for a runner past `forge.change_policy.runner_wait_ms`.
    RunnerWait,
    /// A step or room wait held without changing the run or its fault budget.
    Stalled(Box<[u8]>),
}
/// Family 28's policy and task (temper/docs/design/domain/after-landing-storage.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TierRow {
    /// Forge id of the whole workflow run, not the rerun or probe.
    pub whole_run: Option<u64>,
    pub whole: Option<TierExecution>,
    pub job_reading: Option<TierJobReading>,
    /// Job attempt lines awaiting acknowledgement of the task projection.
    pub job_observations: Box<[u8]>,
    /// The judged run's whole report's names, retained until the next run starts.
    pub many: Option<temper_engine_domain_forge_tiers::ManyTests>,
    /// Observed execution identities awaiting or replaying the task projection across restart.
    pub observations: Box<[u8]>,
    pub waiting: Box<[crate::findings::VerdictFiling]>,
    pub unkept: u32,
    pub repository: skein_forge::api::Repository,
    pub tier: Box<[u8]>,
    pub record: temper_engine_domain_forge_tiers::Record,
    pub task: Option<u64>,
    pub requested: bool,
    pub cancelled: bool,
    pub purpose: Option<crate::purpose::EffectPurpose>,
    pub pending: Box<[TierLanding]>,
    pub baseline: Option<TierLanding>,
    pub branch: TierBranch,
    /// The current or completed probe, retained until its branch is released.
    pub probe: Option<TierProbeBranch>,
    pub flight: Option<TierFlight>,
    pub held: Option<TierHeld>,
    pub hold: Option<TierHold>,
    /// The final part observation or cached receipt awaiting release and judgement.
    pub result: Option<Receipt>,
    pub posting: Option<Box<TierPosting>>,
    pub received: bool,
    pub goals: Box<[TierGoal]>,
    pub goal: Option<u64>,
    pub started: Option<skein_lib::Time>,
}
/// Kept verdict projections (temper/docs/design/domain/after-landing.md, section 9, and temper/docs/design/domain/after-landing-storage.md, section 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TierPosting {
    pub number: u64,
    pub tip: skein_forge::api::Commit,
    pub link: Box<[u8]>,
    pub check: skein_forge::api::Check,
    pub description: Box<[u8]>,
    pub landings: Box<[TierPostedLanding]>,
    pub comments: Box<[TierComment]>,
    /// Status is 0; comment i is i + 1.
    pub next: u32,
    pub entry: Option<u64>,
    /// Zero for a verdict, a distinct positive status part at each run hold.
    pub part: u16,
    /// Retains the rendering bound across restart and settings changes.
    pub op_bytes: u32,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TierPostedLanding {
    pub commit: skein_forge::api::Commit,
    pub blame: temper_engine_domain_forge_tiers::Blame,
    /// The report's retained change read, composed before verification can be released.
    pub change: Option<u64>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TierComment {
    pub pull: u64,
    pub landing: skein_forge::api::Commit,
    pub kind: TierCommentKind,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TierCommentKind {
    Verdict { at: u16 },
    Repaired { by: Option<u64> },
}
/// A person's independent hold of a tier (domain/after-landing-runs.md, section 2, and domain/after-landing-storage.md, section 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TierHold {
    pub party: u64,
    pub at: skein_lib::Wall,
    /// At most 1024 bytes.
    pub reason: Box<[u8]>,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TierLanding {
    pub commit: skein_forge::api::Commit,
    pub key: Option<[u8; 32]>,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TierBranch {
    Absent,
    Pending { entry: u64 },
    Made,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TierProbeBranch {
    pub landing: u32,
    pub branch: TierBranch,
}
/// Durable follower progress; trees and workflow details are read again after restart.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TierFlight {
    pub clock: Option<change::Clock>,
    pub entry: u64,
    pub start: Option<skein_lib::Time>,
    pub since: Option<skein_lib::Time>,
    pub waiting: bool,
    pub next: Option<skein_lib::Time>,
    pub run: Option<u64>,
    pub pending: Box<[skein_forge::api::JobAttempt]>,
    pub fault: Option<landing::Fault>,
    /// A failed part awaiting its artifact, read again after restart.
    pub report: Option<ReceiptRun>,
}
/// Family 29's landing verdicts (temper/docs/design/domain/after-landing-storage.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Verification {
    pub repository: skein_forge::api::Repository,
    pub commit: skein_forge::api::Commit,
    pub changes: Box<[u64]>,
    pub tiers: Box<[TierVerification]>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TierVerification {
    pub tier: Box<[u8]>,
    pub verdict: Option<TierVerdict>,
    pub repaired: Option<TierRepair>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TierVerdict {
    pub run: u64,
    pub blame: temper_engine_domain_forge_tiers::Blame,
}

/// The run that passed a landing's blamed failures (client/forge/README.md, 2.1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TierRepair {
    pub run: u64,
    pub tip: skein_forge::api::Commit,
    pub by: Option<skein_forge::api::Commit>,
}

/// Family 30's ring, oldest first (temper/docs/design/domain/after-landing-storage.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct LandingLog {
    pub repository: skein_forge::api::Repository,
    pub landings: Box<[LoggedLanding]>,
    pub recent_main: Option<RecentMain>,
    pub attempts: Box<[TierAttempt]>,
}

/// The adopted landing branch's display history, independent of tier judging.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct RecentMain {
    pub branch: Box<[u8]>,
    pub changes: Box<[RecentLanding]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct RecentLanding {
    pub work: Option<crate::WorkLanding>,
    pub at: skein_lib::Wall,
    pub commit: skein_forge::api::Commit,
    pub task: u64,
    pub title: Box<[u8]>,
    pub signed: Box<[SignOff]>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct LoggedLanding {
    pub commit: skein_forge::api::Commit,
    pub branch: Box<[u8]>,
    pub at: skein_lib::Wall,
    pub changes: Box<[LoggedChange]>,
    pub tiers: Box<[LoggedTier]>,
    pub checks: Option<ChecksRevision>,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct LoggedTier {
    pub tier: Box<[u8]>,
    pub verdict: LoggedVerdict,
}
/// Maximum ids kept by one red log entry, matching the store's list ceiling.
pub const LOGGED_TESTS: u32 = 64;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum LoggedVerdict {
    Verifying,
    Cleared {
        run: u64,
        whole: Option<TierExecution>,
    },
    Red {
        run: u64,
        whole: Option<TierExecution>,
        failing: Option<u32>,
        /// Sorted distinct ids blamed on this landing, empty for many failures.
        tests: Box<[temper_engine_domain_forge_tiers::TestId]>,
        /// The judged run's report names for many failures.
        many: Option<temper_engine_domain_forge_tiers::ManyTests>,
    },
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct LoggedChange {
    pub work: Option<crate::WorkLanding>,
    /// Sorted distinct finding numbers claimed by the change, at most eight.
    pub fixes: Box<[u32]>,
    pub signed: Box<[SignOff]>,
    pub task: u64,
    pub pull: Option<u64>,
    pub title: Box<[u8]>,
    pub goal: Option<u64>,
    pub milestone: Option<u64>,
    pub person: Option<u64>,
    pub goal_title: Option<Box<[u8]>>,
    pub draft: Option<Box<[u8]>>,
}

/// The landing transitions reported to its member's goal (domain/landing.md, 4.2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LandingNews {
    Probing,
    Joined,
    Proving,
    Landed,
    Left,
    Held,
    WholeAgain,
    Cancelled(landing::Stuck),
}
/// Approval evidence retained at admission (temper/docs/design/domain/forge/change/gates.md, 2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SignOff {
    pub person: u64,
    pub head: skein_forge::api::Commit,
    pub at: skein_lib::Wall,
}

/// The change's linked owner approval task (temper/docs/design/domain/forge/temper-dir.md, 5.1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct OwnerAsk {
    pub task: u64,
    pub revision: u64,
    pub head: skein_forge::api::Commit,
    pub since: skein_lib::Wall,
}

/// One enforcing rule's approval (temper/docs/design/domain/forge/change/direct.md, 5).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ApprovalKey {
    pub scope: u32,
    pub rule: u32,
    pub role: u32,
}

/// The link to the current person task for one rule approval.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct RuleApprovalAsk {
    pub key: ApprovalKey,
    pub ask: OwnerAsk,
}

/// A person's sign-off for one rule approval, not for the owners' guard.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct RuleSignOff {
    pub key: ApprovalKey,
    pub signed: SignOff,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ApprovalDecline {
    pub key: ApprovalKey,
    pub words: Box<[u8]>,
}

/// Direct rule approvals, kept on the change, at its own head.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct DirectApprovals {
    pub head: skein_forge::api::Commit,
    pub asks: Box<[RuleApprovalAsk]>,
    pub signed: Box<[RuleSignOff]>,
    pub decline: Option<ApprovalDecline>,
}

impl DirectApprovals {
    #[must_use]
    pub fn refused(&self, key: ApprovalKey, head: Option<skein_forge::api::Commit>) -> bool {
        if let Some(decline) = &self.decline { decline.key == key && head == Some(self.head) } else { false }
    }

    #[must_use]
    pub fn asking(&self, key: ApprovalKey) -> bool {
        for entry in &self.asks {
            if entry.key == key {
                return true;
            }
        }
        false
    }

    #[must_use]
    pub fn asked(&self, task: u64) -> Option<RuleApprovalAsk> {
        for entry in &self.asks {
            if entry.ask.task == task {
                return Some(*entry);
            }
        }
        None
    }

    #[must_use]
    pub fn approved(&self, key: ApprovalKey, head: skein_forge::api::Commit, person: u64) -> bool {
        for entry in &self.signed {
            if entry.key == key && entry.signed.head == head && entry.signed.person == person {
                return true;
            }
        }
        false
    }
}

/// A linked ask's ending as admitted by jig (temper/docs/design/domain/forge/temper-dir.md, 5.3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum OwnerAskEnd {
    Approved { by: u64, at: skein_lib::Wall },
    Declined { words: Box<[u8]> },
    Cancelled,
}

/// The byte bound for an owner's request for changes in temper.
pub const OWNER_WORDS: usize = 4096;

/// Keep the owner's words without splitting a UTF-8 character.
#[must_use]
pub fn owner_words(words: &[u8]) -> Box<[u8]> {
    crate::text::fit(words, OWNER_WORDS, b"")
}

/// Maximum distinct people retained with one change.
pub const SIGN_OFFS: usize = 8;
