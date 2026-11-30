//! The core's own decision vocabulary (`domain/engine/peers.md`, 7).

pub use jig_domain_core_vocabulary::vocabulary::*;

use crate::{
    CallKey,
    engine::{Class, application},
};
use alloc::boxed::Box;
use jig_domain_accounts as accounts;
use jig_domain_brief as brief;
use jig_domain_contract::ops;
use jig_domain_fleet as fleet;
use jig_domain_link::SourceName;
use jig_domain_notes as notes;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_domain_views as views;
use skein_lib::{List, ReplyTo, Token};

/// Queue a native connector ask under the core's synchronous hand-off mark.
pub(crate) fn connector_ask(connector: u16, ask: jig_domain_contract::Ask) -> Request {
    Request::Ask { connector, ask: Ask::Connector(ask) }
}

/// Core-owned continuations drained within one decision (jig/docs/design/domain/engine/vocabulary.md, 1.3).
#[derive(Debug)]
#[expect(
    clippy::large_enum_variant,
    reason = "public entrances move through the decision queue without a separate allocation"
)]
pub(crate) enum Work {
    Answer {
        run: Token,
        attempt: Token,
        worker: Option<u32>,
        terminal: Box<jig_domain_fleet::Terminal>,
    },
    Event(Event),
    Store(crate::engine::store::In),
    Connector(u16, jig_domain_contract::Up),
    Activate(Box<jig_domain_tasks::RunContext>),
    /// Resume a report-ready batch without resetting its first park's deadline.
    Resources(crate::effects::resources::Batch),
    /// A required preparation read or connector section could not be assembled.
    PreparationFailed {
        task: u64,
        failure: brief::GatherFailure,
    },
    /// Begin core-owned brief planning for one preparing task.
    StartBrief {
        task: u64,
    },
    /// A completed brief or job plan can proceed to admission.
    WorkspaceReady {
        task: u64,
    },
    /// Forget a fully read ended task and its read marker in one decision.
    Forget {
        owner: crate::reads::forget::Owner,
    },
    /// The notes child supplied the brief's bounded index before connector gathering.
    BriefNotes {
        task: u64,
        lines: List<notes::Line>,
        more: u32,
    },
}

/// An output of the core. Its variant fixes the commit relationship
/// before the engine converts it to a port output.
#[derive(Hash, Debug)]
pub enum Request {
    /// Store mutation in the current decision.
    Write(Write),
    /// Synchronous connector handoff within this decision.
    Ask { connector: u16, ask: Ask },
    /// Output held until this decision is durable.
    Held(Box<Held>),
    /// Read answer or refusal that decided nothing.
    Now(Box<Now>),
}

/// A question or retained-section command for a numbered connector.
#[derive(Hash, Debug)]
pub enum Ask {
    /// Connector port output; the engine forwards it without translation.
    Connector(jig_domain_contract::Ask),
}

/// Core output that must follow the decision's commit.
#[derive(Hash, Debug)]
pub enum Held {
    Party(crate::engine::party::Out),
    Resume(crate::engine::Resume),
    Hosting(crate::engine::host::Assemble),
    /// A contract release held until this decision is durable.
    Connector(jig_domain_contract::Connector, jig_domain_contract::Released),
    Application(application::Out),
    /// Load a store range only after every preceding commit is durable.
    Store(crate::engine::store::Out),

    /// A claimed host receives the parent's conversation references.
    Assign {
        channel: Token,
        run: Token,
        attempt: Token,
        activation: u64,
        assignment: fleet::Assignment,
    },
    /// Read an account's list on this channel (jig/docs/design/protocol/channel/records.md, 2).
    ReadUsage {
        channel: Token,
        read: u64,
        source: SourceName,
    },
    ReadList {
        channel: Token,
        read: u64,
        endpoint: u32,
        grant: jig_domain_link::Grant,
    },
    /// Replace the connected worker's whole program-source list after commit.
    Sources {
        channel: Token,
        sources: Box<[SourceName]>,
    },
    /// Request a fresh observation of one named program source on this channel.
    CheckSource {
        channel: Token,
        name: SourceName,
    },
    PauseWorker {
        channel: Token,
        mode: jig_domain_link::PauseMode,
    },
    /// Ask this channel to sign out one source, without retrying after loss.
    SignOutSource {
        channel: Token,
        name: SourceName,
    },
    /// A grant follows every prior commit and its attempt's assignment (domain/engine/decisions.md, 1.2).
    Grant {
        channel: Token,
        run: Token,
        attempt: Token,
        grant: jig_domain_link::Grant,
    },
    /// The host receives the same named label and words the root supplied.
    Inbound {
        channel: Token,
        run: Token,
        attempt: Token,
        message: fleet::Message,
    },
    /// A saved word relayed to its fenced live attempt after commit.
    Relay {
        task: u64,
        attempt: u64,
        previous: Option<u64>,
        word: tasks::Word,
    },
    /// A host may forget its terminal only after the task decision commits.
    Acknowledge {
        channel: Token,
        run: Token,
        attempt: Token,
    },
    /// The fleet may forget an accepted task terminal after its decision commits.
    TaskTerminalAcknowledged {
        task: u64,
        attempt: u64,
    },
    /// The fleet may forget a part after its write commits.
    TaskPartKept {
        key: crate::PartKey,
    },
    AcknowledgePart {
        channel: Token,
        run: Token,
        attempt: Token,
        part: u32,
    },
    PartBusy {
        channel: Token,
        run: Token,
        attempt: Token,
        part: u32,
    },
    /// The fleet may forget one accepted turn after its decision commits.
    TaskTurnKept {
        task: u64,
        attempt: u64,
        turn: u32,
    },
    /// A host may forget its turn only after that turn commits.
    AcknowledgeTurn {
        channel: Token,
        run: Token,
        attempt: Token,
        turn: u32,
    },
    /// Fence and cancel one hosted attempt after the decision commits.
    Cancel {
        channel: Token,
        run: Token,
        attempt: Token,
    },
    /// Refuse one host request after the decision commits.
    Refuse {
        channel: Token,
        hello: Option<fleet::HelloRefused>,
    },
    /// Ask the host to retain and retry a turn that did not enter a decision.
    TurnBusy {
        channel: Token,
        run: Token,
        attempt: Token,
        turn: u32,
    },
    /// Cancel the current fenced run after its task decision commits.
    StopRun {
        task: u64,
        attempt: u64,
    },
}

/// Core output that follows no mutation.
#[derive(Hash, Debug)]
pub enum Now {
    Party(crate::engine::party::Out),
    Hosting(crate::engine::host::Assemble),
    Application(application::Out),
    /// Immediate work consumed within the engine, never by a root.
    Host(crate::host_work::HostWork),
    PartBusy {
        key: crate::PartKey,
    },
    /// Secret-free account protocol output with no store decision.
    Account(accounts::Request),
}

/// One event routed to a child of the core.
#[derive(Hash, Debug)]
pub enum Event {
    Party(crate::engine::party::In),
    Hosting(crate::engine::host::Hosting),
    Application(application::In),
    /// Commit a restored release before opening; `room` is the settings restore's write budget.
    SettingsCommit {
        room: u32,
    },
    /// An act made outside a port (domain/operations.md, 1 and 6).
    Act {
        act: Box<ops::Act>,
        carrying: Option<Carrying>,
        models: Box<[Box<[u8]>]>,
    },
    /// An unkeyed one-shot read on the supplied live sign-in.
    Read {
        reader: crate::reads::Reader,
        read: crate::reads::Read,
    },
    /// A connector owns the decoded effect under this transient owner.
    EffectStart {
        owner: Token,
        connector: u16,
        origin: crate::EffectOrigin,
    },
    /// A content call with its opaque source identity, independent of text.
    RunCall {
        run: Token,
        attempt: Token,
        call: views::Call,
    },
    /// A main completion's current tool input, before its turn commits.
    RunInput {
        run: Token,
        attempt: Token,
        turn: u32,
        retry: u32,
        offset: u32,
        id: Box<[u8]>,
        tool: Box<[u8]>,
        input: Box<[u8]>,
    },
    /// A live host's text or no-text start, named by its activation turn and supplied retry.
    RunText {
        run: Token,
        attempt: Token,
        turn: u32,
        retry: u32,
        offset: u32,
        text: Box<[u8]>,
        call: Option<views::Call>,
    },
    /// Task lifecycle or hub work.
    Tasks(tasks::Event),
    /// Party identity or request.
    People(people::Event),
    /// Host, run or attempt.
    Fleet(fleet::Event),
    /// An account refresh or grant.
    Account(accounts::Event),
    /// A live view.
    View(views::Event),
    /// A scoped note.
    Notes(notes::Event),
    /// Recheck a public read after its engine continuation is released.
    PublicResume {
        read: Token,
    },
}
pub(crate) fn run_act(call: CallKey, reply: ReplyTo, project: u32, op: ops::Op) -> ops::Act {
    ops::Act::one(
        ops::Actor::Run { call, reply },
        jig_domain_contract::requests::ApplicationScope::Project(project),
        op,
    )
}

impl Event {
    /// Make one run operation in the project of its task.
    #[must_use]
    pub fn run_act(call: CallKey, reply: ReplyTo, project: u32, op: ops::Op, carrying: Option<Carrying>) -> Self {
        Self::Act { act: Box::new(run_act(call, reply, project, op)), carrying, models: Box::new([]) }
    }

    /// Whether this event brings new work, which waits at a root's
    /// watermark (programming-model.md, 7.1). Other events finish or
    /// advance admitted work and are taken at any backlog.
    #[must_use]
    pub fn new_work(&self) -> bool {
        match self {
            Self::Party(input) => input.class() != Class::Taken,
            Self::Tasks(event) => tasks_new_work(event),
            Self::People(event) => people_new_work(event),
            Self::Fleet(event) => fleet_new_work(event),
            Self::Account(event) => account_new_work(event),
            Self::View(event) => view_new_work(event),
            Self::Notes(event) => notes_new_work(event),
            Self::Application(event) => event.class() == Class::New,
            Self::Read { .. } | Self::EffectStart { .. } => true,
            Self::Act { act, .. } => act_new_work(act),
            Self::Hosting(event) => event.class() == Class::New,
            Self::SettingsCommit { .. }
            | Self::PublicResume { .. }
            | Self::RunCall { .. }
            | Self::RunInput { .. }
            | Self::RunText { .. } => false,
        }
    }
}

fn tasks_new_work(event: &tasks::Event) -> bool {
    match event {
        tasks::Event::Place { .. }
        | tasks::Event::Lift { .. }
        | tasks::Event::MoveToNewest { .. }
        | tasks::Event::Compound { .. }
        | tasks::Event::CloseConversation { .. }
        | tasks::Event::Resource { .. }
        | tasks::Event::ResourceAccess { .. }
        | tasks::Event::Kinds { .. }
        | tasks::Event::Slots { .. }
        | tasks::Event::AllocationGone { .. }
        | tasks::Event::ProposePerson { .. }
        | tasks::Event::WithdrawPersonProposal { .. }
        | tasks::Event::DecidePersonProposal { .. }
        | tasks::Event::TickRecurring { .. }
        | tasks::Event::RenewStanding { .. }
        | tasks::Event::TakePerson { .. }
        | tasks::Event::HandBackPerson { .. }
        | tasks::Event::AnswerPerson { .. }
        | tasks::Event::Propose { .. }
        | tasks::Event::DecideProposal { .. }
        | tasks::Event::WithdrawProposal { .. }
        | tasks::Event::Conclude { .. }
        | tasks::Event::Cancel { .. }
        | tasks::Event::Fail { .. }
        | tasks::Event::Release { .. }
        | tasks::Event::Measure { .. }
        | tasks::Event::Amend { .. }
        | tasks::Event::Move { .. }
        | tasks::Event::Subscribe { .. }
        | tasks::Event::SubscribeTopic { .. }
        | tasks::Event::Unsubscribe { .. }
        | tasks::Event::Notice { .. }
        | tasks::Event::Introduce { .. }
        | tasks::Event::Message { .. }
        | tasks::Event::PersonQuestion { .. }
        | tasks::Event::PersonQuestionAnswer { .. }
        | tasks::Event::ApplicationQuestionAnswer { .. }
        | tasks::Event::AnswerOfferedQuestion { .. }
        | tasks::Event::Talk { .. }
        | tasks::Event::Leave { .. }
        | tasks::Event::AuthorizedMessage { .. }
        | tasks::Event::PeriodNext { .. }
        | tasks::Event::OpenPeriod { .. }
        | tasks::Event::CarvePool { .. }
        | tasks::Event::ResizePool { .. }
        | tasks::Event::ResizePeriod { .. }
        | tasks::Event::Make { .. }
        | tasks::Event::MakeApplicationDelegate { .. }
        | tasks::Event::Hold { .. }
        | tasks::Event::HoldFrom { .. } => true,
        tasks::Event::CloseProject { .. }
        | tasks::Event::Charters { .. }
        | tasks::Event::WakeProcedure { .. }
        | tasks::Event::CloserBatch { .. }
        | tasks::Event::RecurringBatch { .. }
        | tasks::Event::Procedure { .. }
        | tasks::Event::DecideSettingsProposal { .. }
        | tasks::Event::StalledProposal { .. }
        | tasks::Event::DelegateResult { .. }
        | tasks::Event::RememberStub { .. }
        | tasks::Event::InspectEscalations { .. }
        | tasks::Event::ReadingLost { .. }
        | tasks::Event::RecheckEscalations { .. }
        | tasks::Event::RoutedEscalation { .. }
        | tasks::Event::DecideEscalation { .. }
        | tasks::Event::ChargeEffect { .. }
        | tasks::Event::RecordWords { .. }
        | tasks::Event::Turn { .. }
        | tasks::Event::NowWritten { .. }
        | tasks::Event::Refusals { .. }
        | tasks::Event::MakeResultFollowups { .. }
        | tasks::Event::Prepare { .. }
        | tasks::Event::Claim { .. }
        | tasks::Event::ReadAfresh { .. }
        | tasks::Event::EffectInFlight { .. }
        | tasks::Event::EffectSettled { .. }
        | tasks::Event::Started { .. }
        | tasks::Event::RunGuides { .. }
        | tasks::Event::Activation { .. }
        | tasks::Event::PreparationWaiting { .. }
        | tasks::Event::PreparationPaused { .. }
        | tasks::Event::PreparationCounted { .. }
        | tasks::Event::EffectsSettled { .. }
        | tasks::Event::Retained { .. }
        | tasks::Event::Settled { .. }
        | tasks::Event::PersonStallNotice { .. }
        | tasks::Event::RearmPersonStall { .. }
        | tasks::Event::MetNotice { .. }
        | tasks::Event::QuestionOwedNotice { .. }
        | tasks::Event::QuestionParked { .. }
        | tasks::Event::RecheckStuck
        | tasks::Event::NothingAwaitedNotice { .. }
        | tasks::Event::QuestionEndedNotice { .. }
        | tasks::Event::CancelQuestion { .. }
        | tasks::Event::PassQuestion { .. }
        | tasks::Event::Restore { .. }
        | tasks::Event::Check
        | tasks::Event::Restored => false,
    }
}

fn fleet_new_work(event: &fleet::Event) -> bool {
    match event {
        fleet::Event::Needs(..)
        | fleet::Event::CleanupPrograms { .. }
        | fleet::Event::CheckProgram { .. }
        | fleet::Event::SignOutProgram { .. }
        | fleet::Event::ReadUsage { .. }
        | fleet::Event::ReadList { .. }
        | fleet::Event::Sources { .. }
        | fleet::Event::Check { .. }
        | fleet::Event::SignOut { .. } => true,
        fleet::Event::CancelUsage { .. }
        | fleet::Event::ListRead { .. }
        | fleet::Event::Untooled { .. }
        | fleet::Event::Mismatch { .. }
        | fleet::Event::Draining { .. }
        | fleet::Event::Logins { .. }
        | fleet::Event::SignedOut { .. }
        | fleet::Event::StartJob { .. }
        | fleet::Event::Start { .. }
        | fleet::Event::Inbound { .. }
        | fleet::Event::Adopt { .. }
        | fleet::Event::Cross { .. }
        | fleet::Event::Cancel { .. }
        | fleet::Event::Interrupt { .. }
        | fleet::Event::Asked { .. }
        | fleet::Event::Acknowledge { .. }
        | fleet::Event::Restarting { .. }
        | fleet::Event::Loaded
        | fleet::Event::Grant { .. }
        | fleet::Event::Unauthorized { .. }
        | fleet::Event::Usage { .. }
        | fleet::Event::UsageRead { .. }
        | fleet::Event::Limited { .. }
        | fleet::Event::AccountRefused { .. }
        | fleet::Event::Hello { .. }
        | fleet::Event::Lost { .. }
        | fleet::Event::Answer { .. }
        | fleet::Event::Part { .. }
        | fleet::Event::PartKept { .. }
        | fleet::Event::PartBusy { .. }
        | fleet::Event::Turn { .. }
        | fleet::Event::TurnKept { .. }
        | fleet::Event::TurnBusy { .. }
        | fleet::Event::PauseWorker { .. }
        | fleet::Event::Paused { .. }
        | fleet::Event::Observe { .. } => false,
    }
}

fn people_new_work(event: &people::Event) -> bool {
    match event {
        people::Event::Act { .. }
        | people::Event::Seed { .. }
        | people::Event::SignedIn { .. }
        | people::Event::Whose { .. }
        | people::Event::SignOut { .. }
        | people::Event::Roles { .. } => true,
        people::Event::Deleting { .. }
        | people::Event::CloseProject { .. }
        | people::Event::ForgetProject { .. }
        | people::Event::MoveChat { .. }
        | people::Event::ChatState { .. }
        | people::Event::ConversationSeen { .. }
        | people::Event::Forget { .. }
        | people::Event::MakeService { .. }
        | people::Event::ReissueService { .. }
        | people::Event::Waiting { .. }
        | people::Event::ApplyRoles { .. }
        | people::Event::Decided { .. }
        | people::Event::Restore { .. } => false,
    }
}

fn view_new_work(event: &views::Event) -> bool {
    match event {
        views::Event::Watch { .. } => true,
        views::Event::EndWatch { .. }
        | views::Event::Changed { .. }
        | views::Event::WatchChanged { .. }
        | views::Event::Made { .. }
        | views::Event::Delivered { .. }
        | views::Event::StreamDelivered { .. }
        | views::Event::Text { .. }
        | views::Event::Input { .. }
        | views::Event::Called { .. }
        | views::Event::TurnCommitted { .. }
        | views::Event::RunEnded { .. }
        | views::Event::Gone { .. } => false,
    }
}

fn notes_new_work(event: &notes::Event) -> bool {
    match event {
        notes::Event::Index { .. }
        | notes::Event::Recall { .. }
        | notes::Event::Write { .. }
        | notes::Event::WriteLines { .. }
        | notes::Event::Edit { .. } => true,
        notes::Event::DropProject { .. } | notes::Event::LoadFailed { .. } | notes::Event::Loaded { .. } => false,
    }
}

#[cfg(test)]
mod admission_tests {
    use super::Event;
    use jig_domain_fleet as fleet;
    use jig_domain_notes as notes;
    use jig_domain_people as people;
    use skein_lib::{ReplyTo, Token};

    #[test]
    fn notes_events_keep_their_watermark_admission() {
        use skein_lib::List;

        const PROJECT: u32 = 1;
        const PARTY: u64 = 2;
        const NOTE: u64 = 3;
        const REVISION: u32 = 1;
        const EMPTY: u32 = 0; // No references or returned records.
        const INDEX_LIMIT: u32 = 1; // Cap the index at one line.
        const FIRST_PAGE: u32 = 0; // Recall pages are zero-based.
        const FIRST_LINE: u32 = 1; // Line ranges are one-based.
        const REPLACED_LINES: u32 = 1; // The body has one line.

        let owner = Token::new(1);
        let scope = notes::Scope::Project { project: PROJECT };
        let scopes = List::from_boxed(Box::new([scope.clone()]));
        let entry = notes::New {
            name: NOTE,
            scope: scope.clone(),
            description: Box::from(&b"summary"[..]),
            body: Box::from(&b"one line"[..]),
            references: List::with_capacity(EMPTY),
            author: notes::Author::Party { party: PARTY },
        };
        for (event, new) in [
            (notes::Event::Index { owner, scopes, most: INDEX_LIMIT }, true),
            (notes::Event::Recall { owner, by: notes::Recall::Name { name: NOTE }, page: FIRST_PAGE }, true),
            (notes::Event::Write { owner, entry: entry.clone(), recalled: None }, true),
            (
                notes::Event::WriteLines {
                    owner,
                    entry,
                    recalled: REVISION,
                    range: notes::LineRange { first: FIRST_LINE, remove: REPLACED_LINES, join: false },
                },
                true,
            ),
            (
                notes::Event::Edit {
                    owner,
                    party: PARTY,
                    name: NOTE,
                    scope,
                    change: notes::Change::Delete { recalled: REVISION },
                },
                true,
            ),
            (notes::Event::DropProject { owner, project: PROJECT }, false),
            (notes::Event::LoadFailed { owner }, false),
            (
                notes::Event::Loaded { owner, rows: notes::Rows { records: List::with_capacity(EMPTY) }, more: false },
                false,
            ),
        ] {
            let event = Event::Notes(event);
            assert_eq!(event.new_work(), new, "{event:?}");
        }
    }

    #[test]
    fn completions_and_requests_have_distinct_admission() {
        let reply_to = ReplyTo::new(Token::new(1));
        for (event, new) in [
            (Event::Application(crate::engine::application::In::Stopping), false),
            (Event::Party(crate::engine::party::In::Unwatch { watcher: Token::new(1) }), false),
            (Event::Fleet(fleet::Event::Lost { channel: Token::new(1) }), false),
            (
                Event::Act {
                    act: Box::new(jig_domain_contract::ops::Act::one(
                        jig_domain_contract::ops::Actor::Party { reply: reply_to, sign_in: 1, key: [1; 16] },
                        jig_domain_contract::requests::ApplicationScope::Own,
                        jig_domain_contract::ops::Op::Seen { seen: people::Seen::Results { through: 0 } },
                    )),
                    carrying: None,
                    models: Box::new([]),
                },
                true,
            ),
            (
                Event::Application(crate::engine::application::In::Period {
                    project: 1,
                    period: 1,
                    budget: 0,
                    next: None,
                }),
                true,
            ),
        ] {
            assert_eq!(event.new_work(), new, "the variant fixes its admission");
        }
    }
}
