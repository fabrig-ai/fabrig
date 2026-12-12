//! Staged, keyed and rendering host calls (temper/docs/design/domain/root.md, 2 and 9).
use alloc::boxed::Box;
use jig_domain_contract::{ops, settings::Roster};
use jig_domain_core::{reads::Read, settings::Setting};
use jig_domain_core_vocabulary::tasks::Tools;
use skein_lib::{List, Map, Token};
use temper_engine_domain_boundary::{AskHow, Call, RememberAction, SeePage, wire};
use temper_engine_domain_see::person::Gathered;
use temper_engine_domain_store::{
    CallAnswer, CallKey, Changed, DocumentAction, DocumentOutcome, DocumentRefusal, Documented, NoteFamily,
    RememberDid, RememberRefusal, Remembered,
};
mod named_tests;
pub use named_tests::NamedTestsFlight;
mod remember;
pub use remember::RememberFlight;
/// The call's work membership and the work tools its contract offers.
#[derive(Clone, Copy, Hash, Debug, PartialEq, Eq)]
pub enum WorkView {
    Plain,
    LegacyMember,
    StandingStart,
    RecipeStart,
}

impl WorkView {
    #[must_use]
    pub const fn starts(self) -> bool {
        match self {
            Self::StandingStart | Self::RecipeStart => true,
            Self::Plain | Self::LegacyMember => false,
        }
    }

    #[must_use]
    pub const fn member(self) -> bool {
        match self {
            Self::LegacyMember | Self::RecipeStart => true,
            Self::Plain | Self::StandingStart => false,
        }
    }
}

#[derive(Hash, Debug)]
pub struct Flight {
    pub task: u64,
    pub attempt: u64,
    pub project: Option<u32>,
    pub project_open: bool,
    pub deadline: Option<skein_lib::Wall>,
    pub requester: Option<ops::Party>,
    pub read_payer: Option<u64>,
    pub see_access: Access,
    pub reply_bound: Option<u32>,
    pub how: AskHow,
    pub work: WorkView,
    pub kept: Option<Box<KeptAnswer>>,
    pub key: Option<CallKey>,
    pub note_decoding: bool,
    pub settings_caller: Option<Box<SettingsCaller>>,
    pub render: FlightRender,
    pub name: Box<[u8]>,
    pub tool: Box<[u8]>,
    pub job: Option<skein_forge::api::JobAttempt>,
    pub page: Option<(u32, u32)>,
}

impl Flight {
    /// Answer room after accounting for the tool name kept in the transcript.
    #[must_use]
    pub fn read_room(&self, limits: &temper_engine_domain_limits::Limits) -> u32 {
        limits
            .call_answer_bytes
            .min(limits.journal.transcript_bytes)
            .saturating_sub(u32::try_from(self.tool.len()).expect("admitted tool name"))
            .min(self.reply_bound.unwrap_or(u32::MAX))
    }

    #[must_use]
    pub fn new(key: CallKey, name: Box<[u8]>, tool: Box<[u8]>, render: FlightRender) -> Self {
        Self {
            task: key.task,
            attempt: key.attempt,
            project: None,
            project_open: false,
            deadline: None,
            requester: None,
            read_payer: None,
            see_access: Access::General,
            reply_bound: None,
            how: AskHow::None,
            work: WorkView::Plain,
            kept: None,
            key: Some(key),
            note_decoding: false,
            settings_caller: None,
            render,
            name,
            tool,
            job: None,
            page: None,
        }
    }
}

/// The retained part's measurement and any unpersisted delegation refusal names.
#[derive(Hash, Debug)]
pub struct KeptAnswer {
    pub bytes: Option<u64>,
    pub executors: Box<[jig_domain_core_vocabulary::authority::ExecutorFinding]>,
}

/// Only one tool's rendering context is kept per flight. Boxing the change
/// keeps the slot the same size as the existing amendment context.
#[derive(Hash, Debug)]
pub enum FlightRender {
    Plain,
    RunRead,
    ProjectRead,
    ForgeRead(Box<skein_forge::api::Read>),
    /// The branch phase of a file read (domain/agent/tools.md, The engine's shape).
    BranchFile {
        repository: skein_forge::api::Repository,
        branch: Box<[u8]>,
        path: Box<[u8]>,
        max_bytes: u32,
    },
    NamedTests(Box<NamedTestsFlight>),
    Settings {
        see: Option<Box<SeeFlight>>,
        from: u32,
        requested: Option<u64>,
        asked: Option<(Setting, u32)>,
    },
    Amended(Changed),
    Change(Box<ChangeChoice>),
    PersonRoles(Box<[u32]>),
    Document(Box<DocumentFlight>),
    Remember(Box<RememberFlight>),
}

impl FlightRender {
    #[must_use]
    pub fn read(&self) -> Option<Box<skein_forge::api::Read>> {
        match self {
            Self::ForgeRead(read) => Some(read.clone()),
            Self::BranchFile { branch, .. } => {
                Some(Box::new(skein_forge::api::Read::Branch { branch: branch.clone() }))
            }
            Self::Plain
            | Self::RunRead
            | Self::ProjectRead
            | Self::Settings { .. }
            | Self::Amended(_)
            | Self::Change(_)
            | Self::PersonRoles(_)
            | Self::Document(_)
            | Self::NamedTests(_)
            | Self::Remember(_) => None,
        }
    }

    #[must_use]
    pub fn is_core_read(&self) -> bool {
        match self {
            Self::RunRead | Self::ProjectRead | Self::Settings { .. } => true,
            Self::Plain
            | Self::ForgeRead(_)
            | Self::BranchFile { .. }
            | Self::Amended(_)
            | Self::Change(_)
            | Self::PersonRoles(_)
            | Self::Document(_)
            | Self::NamedTests(_)
            | Self::Remember(_) => false,
        }
    }
}

/// The call's words join the note family's durable result (domain/agent/ask-temper.md, 3).
#[derive(Hash, Debug)]
pub struct DocumentFlight {
    pub action: DocumentAction,
    pub heading: Box<[u8]>,
    pub checked: Option<NoteFamily>,
}

impl DocumentFlight {
    #[must_use]
    pub fn join(&self, answer: CallAnswer) -> CallAnswer {
        use {DocumentOutcome, DocumentRefusal};
        let outcome = match answer {
            CallAnswer::NoteWritten { name, revision, lines, added, removed, first, .. } => {
                DocumentOutcome::Written { name, revision, lines, added, removed, first }
            }
            CallAnswer::NoteRefused(why) => DocumentOutcome::Refused(match why {
                jig_domain_core_vocabulary::notes::Refusal::Moved { .. }
                | jig_domain_core_vocabulary::notes::Refusal::Missing => DocumentRefusal::Moved,
                jig_domain_core_vocabulary::notes::Refusal::Busy => DocumentRefusal::Busy,
                jig_domain_core_vocabulary::notes::Refusal::PastBound { bytes, bound } => {
                    DocumentRefusal::PastBound { bytes, bound }
                }
                jig_domain_core_vocabulary::notes::Refusal::Oversized
                | jig_domain_core_vocabulary::notes::Refusal::Full
                | jig_domain_core_vocabulary::notes::Refusal::Exists
                | jig_domain_core_vocabulary::notes::Refusal::RevisionExhausted
                | jig_domain_core_vocabulary::notes::Refusal::PastEnd { .. }
                | jig_domain_core_vocabulary::notes::Refusal::Headline => DocumentRefusal::Note(why),
            }),
            CallAnswer::ToolDenied { answer, findings } => match self.checked {
                Some(family) => DocumentOutcome::Refused(DocumentRefusal::Denied { family, answer, findings }),
                None => return CallAnswer::ToolDenied { answer, findings },
            },
            answer @ (CallAnswer::Follow(_)
            | CallAnswer::Finding(_)
            | CallAnswer::Red(_)
            | CallAnswer::Decided { .. }
            | CallAnswer::TaskRead(..)
            | CallAnswer::ModelRead(_)
            | CallAnswer::SettingsRefused(_)
            | CallAnswer::HoldOwner { .. }
            | CallAnswer::Again { .. }
            | CallAnswer::PassedUp { .. }
            | CallAnswer::Revised { .. }
            | CallAnswer::Amended { .. }
            | CallAnswer::Moved { .. }
            | CallAnswer::ForgeEffect { .. }
            | CallAnswer::ForgeEffectRefused(_)
            | CallAnswer::ForgeEffectDenied { .. }
            | CallAnswer::ForgeRead(_)
            | CallAnswer::EscalationDecided { .. }
            | CallAnswer::EscalationRefused(_)
            | CallAnswer::Proposed { .. }
            | CallAnswer::ProposalDecided { .. }
            | CallAnswer::ProposalRefused(_)
            | CallAnswer::Controlled
            | CallAnswer::ControlRefused(_)
            | CallAnswer::EffectRefused(_)
            | CallAnswer::ControlDenied { .. }
            | CallAnswer::WordsRecorded { .. }
            | CallAnswer::Sent { .. }
            | CallAnswer::Introduced
            | CallAnswer::MessageRefused(_)
            | CallAnswer::Subscribed { .. }
            | CallAnswer::Unsubscribed
            | CallAnswer::SubscriptionRefused(_)
            | CallAnswer::ForgeSubscriptionRefused { .. }
            | CallAnswer::Delegated(_)
            | CallAnswer::DelegationDenied { .. }
            | CallAnswer::DelegationRefused(_)
            | CallAnswer::ReadRepositoryRefused { .. }
            | CallAnswer::ReadNamedTests { .. }
            | CallAnswer::SubscriptionRepositoryRefused { .. }
            | CallAnswer::ChangeRefused { .. }
            | CallAnswer::NoteDeleted { .. }
            | CallAnswer::NoteRecalled { .. }
            | CallAnswer::Document(_)
            | CallAnswer::Remember(_)
            | CallAnswer::Parts(_)
            | CallAnswer::OutboxFull { .. }
            | CallAnswer::Unavailable) => return answer,
        };
        CallAnswer::Document(Box::new(Documented { action: self.action, heading: self.heading.clone(), outcome }))
    }
}

#[derive(Hash, Debug)]
pub struct ChangeChoice {
    pub named: Option<Box<[u8]>>,
    pub project: u32,
    pub producers: Box<[u32]>,
    pub ignored: Box<[Box<[u8]>]>,
}

impl ChangeChoice {
    #[must_use]
    pub fn new(named: Option<Box<[u8]>>, project: u32, producers: Box<[u32]>, questions_ignored: bool) -> Self {
        let ignored: Box<[Box<[u8]>]> = if questions_ignored {
            Box::new([b"Ignored questions: questions always go up.".as_slice().into()])
        } else {
            Box::new([])
        };
        Self { named, project, producers, ignored }
    }

    /// Keep the call's compatibility notice ahead of the plan's ignored choices.
    pub fn append_ignored(&mut self, ignored: Box<[Box<[u8]>]>) {
        if ignored.is_empty() {
            return;
        }
        if self.ignored.is_empty() {
            self.ignored = ignored;
        } else {
            let mut notices = List::from_boxed(core::mem::replace(&mut self.ignored, Box::new([])));
            let count = u32::try_from(ignored.len()).expect("bounded change choice notices");
            notices.raise(notices.len().saturating_add(count));
            for line in ignored {
                notices.push(line).expect("room for every ignored choice");
            }
            self.ignored = notices.into_boxed();
        }
    }
}

#[derive(Hash, Debug)]
pub struct Staged {
    pub task: u64,
    pub attempt: u64,
    pub name: Box<[u8]>,
    pub tool: Box<[u8]>,
    pub body: Call,
    pub reply_bound: Option<u32>,
    pub first_read_check: u32,
    pub start_contract: bool,
}

/// Render context for replies that jig routes, by their call key rather than a staged part.
#[derive(Hash, Debug)]
pub struct JigCall {
    pub name: Box<[u8]>,
    pub tool: Box<[u8]>,
    pub render: JigRender,
    pub pending: u32,
    pub reply_bound: Option<u32>,
}

#[derive(Clone, Copy, Hash, Debug)]
pub enum JigRender {
    Plain,
    RunRead,
    Settings { from: u32, requested: Option<u64>, asked: Option<(Setting, u32)> },
}

impl JigRender {
    #[must_use]
    pub fn at_arrival(read: &Read, from: u32) -> Self {
        if let Read::Setting { setting, revision, .. } = read {
            Self::Settings { from, requested: None, asked: Some((*setting, *revision)) }
        } else if let Read::Revision { number } = read {
            Self::Settings { from, requested: Some(u64::from(*number)), asked: None }
        } else if let Read::Settings | Read::Revisions { .. } = read {
            Self::Settings { from, requested: None, asked: None }
        } else if let Read::RelatedTaskText { .. } | Read::Models { .. } = read {
            Self::RunRead
        } else {
            Self::Plain
        }
    }

    #[must_use]
    pub fn flight(self) -> FlightRender {
        match self {
            Self::Plain => FlightRender::Plain,
            Self::RunRead => FlightRender::RunRead,
            Self::Settings { from, requested, asked } => FlightRender::Settings { see: None, from, requested, asked },
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Access {
    General,
    ProjectTasks,
}

/// A `see` read in flight (domain/agent/ask-temper.md, 1).
#[derive(Hash, Debug)]
pub struct SeeFlight {
    pub line: Box<[u8]>,
    pub page: Option<SeePage>,
    pub reading: SeeReading,
}

#[derive(Hash, Debug)]
pub enum SeeReading {
    Settings,
    Head,
    File,
    Proposal,
    Person(Box<PersonFlight>),
}

#[derive(Hash, Debug)]
pub struct PersonFlight {
    pub gathered: Gathered,
    pub naming: Option<Token>,
}

/// The caller facts needed by this tool, including a note-backed proposal's continuation.
#[derive(Hash, Debug)]
pub struct SettingsCaller {
    pub tools: Tools,
    pub roster: Roster,
}

pub fn kept(
    calls: &mut Calls,
    right: Token,
    answer: &CallAnswer,
    executors: Box<[jig_domain_core_vocabulary::authority::ExecutorFinding]>,
) {
    if !executors.is_empty() {
        let CallAnswer::DelegationDenied { .. } = answer else { unreachable!("executor findings name a denial") };
    }
    if let Some(flight) = calls.renders.get_mut(&right) {
        flight.kept =
            Some(Box::new(KeptAnswer { bytes: temper_engine_domain_store::call_answer_bytes(answer), executors }));
    }
}

#[derive(Hash, Debug)]
pub struct Calls {
    staged: Map<Token, Staged>,
    asks: Map<Token, Box<wire::Ask>>,
    renders: Map<Token, Flight>,
    jig: Map<CallKey, JigCall>,
}
impl Calls {
    #[must_use]
    pub fn new(limit: u32) -> Self {
        Self {
            staged: Map::uncapped(),
            asks: Map::uncapped(),
            renders: Map::with_capacity(limit),
            jig: Map::with_capacity(limit),
        }
    }

    pub fn bind_jig(&mut self, right: Token, key: CallKey) -> Option<Flight> {
        if self.renders.contains_key(&right) {
            return None;
        }
        let kept = self.jig.get_mut(&key)?;
        let context = if kept.pending == 1 {
            self.jig.remove(&key).expect("kept reply context")
        } else {
            kept.pending = kept.pending.checked_sub(1).expect("a pending reply is bound once");
            JigCall {
                name: kept.name.clone(),
                tool: kept.tool.clone(),
                render: kept.render,
                pending: 1,
                reply_bound: kept.reply_bound,
            }
        };
        let mut flight = Flight::new(key, context.name, context.tool, context.render.flight());
        flight.reply_bound = context.reply_bound;
        Some(flight)
    }

    #[must_use]
    #[expect(clippy::manual_find, reason = "step code scans in token order without a closure")]
    pub fn rendering_for(&self, key: CallKey) -> Option<&Flight> {
        for (_, flight) in &self.renders {
            if flight.key == Some(key) {
                return Some(flight);
            }
        }
        None
    }

    #[must_use]
    pub fn work_member(&self, parent: u64) -> bool {
        for (_, flight) in &self.renders {
            if flight.task == parent && flight.work.member() {
                return true;
            }
        }
        false
    }

    #[must_use]
    pub fn person_name_reply(&self, token: Token) -> Option<Token> {
        for (reply, flight) in &self.renders {
            if let FlightRender::Settings { see: Some(see), .. } = &flight.render
                && let SeeReading::Person(person) = &see.reading
                && person.naming == Some(token)
            {
                return Some(*reply);
            }
        }
        None
    }

    #[must_use]
    pub fn staged(&self, key: &Token) -> Option<&Staged> {
        self.staged.get(key)
    }

    #[expect(clippy::result_large_err, reason = "the bounded flight returns the original value intact")]
    pub fn stage(&mut self, key: Token, value: Staged) -> Result<Option<Staged>, (Token, Staged)> {
        self.staged.insert(key, value)
    }

    pub fn take_staged(&mut self, key: &Token) -> Option<Staged> {
        self.staged.remove(key)
    }

    #[must_use]
    pub fn has_staged(&self, key: &Token) -> bool {
        self.staged.contains_key(key)
    }

    #[must_use]
    pub fn staged_empty(&self) -> bool {
        self.staged.is_empty()
    }

    pub fn stage_ask(
        &mut self,
        key: Token,
        value: Box<wire::Ask>,
    ) -> Result<Option<Box<wire::Ask>>, (Token, Box<wire::Ask>)> {
        self.asks.insert(key, value)
    }

    pub fn take_ask(&mut self, key: &Token) -> Option<Box<wire::Ask>> {
        self.asks.remove(key)
    }

    #[must_use]
    pub fn asks_empty(&self) -> bool {
        self.asks.is_empty()
    }

    #[must_use]
    pub fn render(&self, key: &Token) -> Option<&Flight> {
        self.renders.get(key)
    }

    pub fn render_mut(&mut self, key: &Token) -> Option<&mut Flight> {
        self.renders.get_mut(key)
    }

    #[expect(clippy::result_large_err, reason = "the bounded flight returns the original value intact")]
    pub fn begin_render(&mut self, key: Token, value: Flight) -> Result<Option<Flight>, (Token, Flight)> {
        self.renders.insert(key, value)
    }

    pub fn take_render(&mut self, key: &Token) -> Option<Flight> {
        self.renders.remove(key)
    }

    #[must_use]
    pub fn has_render(&self, key: &Token) -> bool {
        self.renders.contains_key(key)
    }

    #[must_use]
    pub fn renders_empty(&self) -> bool {
        self.renders.is_empty()
    }

    #[must_use]
    pub fn renders_len(&self) -> u32 {
        self.renders.len()
    }

    pub fn jig_call_mut(&mut self, key: &CallKey) -> Option<&mut JigCall> {
        self.jig.get_mut(key)
    }

    pub fn begin_jig(&mut self, key: CallKey, value: JigCall) -> Result<Option<JigCall>, (CallKey, JigCall)> {
        self.jig.insert(key, value)
    }

    pub fn take_jig(&mut self, key: &CallKey) -> Option<JigCall> {
        self.jig.remove(key)
    }

    #[must_use]
    pub fn jig_empty(&self) -> bool {
        self.jig.is_empty()
    }
}
