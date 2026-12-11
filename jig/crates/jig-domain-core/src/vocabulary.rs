//! The core's own decision vocabulary (`domain/engine/peers.md`, 7).

pub use jig_domain_core_vocabulary::vocabulary::*;

use crate::{
    CallKey,
    engine::{Class, Request, application, hosts::HostWork},
};
use alloc::boxed::Box;
use jig_domain_accounts as accounts;
use jig_domain_brief as brief;
use jig_domain_contract::ops;
use jig_domain_fleet as fleet;
use jig_domain_notes as notes;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_domain_views as views;
use skein_lib::{List, ReplyTo, Token};

/// Core-owned continuations drained within one decision (jig/docs/design/domain/engine/vocabulary.md, 1.3).
#[derive(Debug)]
#[expect(
    clippy::large_enum_variant,
    reason = "child events move through the decision queue without a separate allocation"
)]
pub(crate) enum Work {
    RunCallEnded {
        key: CallKey,
        identity: views::CallIdentity,
    },
    Answer {
        run: Token,
        attempt: Token,
        worker: Option<u32>,
        terminal: Box<jig_domain_fleet::Terminal>,
    },
    Tasks(tasks::Event),
    CloseForPerson {
        request: Token,
        task: u64,
        operations: List<tasks::Operation>,
        context: tasks::CompoundContext,
    },
    RecheckBudgetsOff,
    People(people::Event),
    Fleet(fleet::Event),
    Account(accounts::Event),
    Notes(notes::Event),
    /// A connector owns the decoded effect under this transient owner.
    EffectStart {
        owner: Token,
        connector: u16,
        origin: crate::EffectOrigin,
    },
    /// Give the ledger the next boundary, then report its changed period.
    ObserveFundingPeriod {
        project: u32,
        period: u64,
        next: Option<skein_lib::Wall>,
        before: Option<tasks::PeriodTimes>,
    },
    /// Transfer orphaned standing tasks after a roster save or an open period.
    MoveStanding {
        project: u32,
        preferred: Option<u64>,
        period: Option<u64>,
    },
    Connector(u16, jig_domain_contract::Up),
    Activate(Box<jig_domain_tasks::RunContext>),
    /// Resume a report-ready batch without resetting its first park's deadline.
    Resources(crate::effects::resources::Batch),
    /// A required preparation read or connector section could not be assembled.
    PreparationFailed {
        task: u64,
        failure: brief::GatherFailure,
    },
    /// Read the task's preparation facts after the tasks child has prepared it.
    PlanPreparation {
        task: u64,
        moved: bool,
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

/// One position in the batch selected by the core, before the hosts' port drains it.
#[derive(Hash, Debug)]
pub(crate) enum Output {
    Port(Request),
    Host(HostWork),
}

impl Output {
    pub(crate) fn is_now(&self) -> bool {
        match self {
            Self::Port(out) => match out {
                Request::Now(_) => true,
                Request::Ask(..)
                | Request::AskApplication(_)
                | Request::AskDecided(..)
                | Request::Write(_)
                | Request::Held(_) => false,
            },
            Self::Host(work) => work.is_now(),
        }
    }
}

/// One entrance to the core's routing, dispatched before any queued work.
#[derive(Hash, Debug)]
pub enum CoreEvent {
    Party(crate::engine::party::In),
    Hosting(crate::engine::host::Hosting),
    Application(application::In),
    /// Store reports and load answers reach routing, but start handshakes do not.
    StoreLoaded {
        load: Token,
        result: crate::engine::store::Answer,
    },
    StoreFill {
        bytes: u64,
    },
    StoreCensus(Box<crate::documents::StoreCensus>),
    /// A connector input already admitted by its port.
    Connector(u16, jig_domain_contract::Up),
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
    /// A best-effort report from the current host about a background command.
    RunBackground {
        channel: Token,
        run: Token,
        attempt: Token,
        change: jig_domain_link::BackgroundChange,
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

impl CoreEvent {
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
            Self::Notes(event) => notes_new_work(event),
            Self::Application(event) => event.class() == Class::New,
            Self::Read { .. } | Self::EffectStart { .. } => true,
            Self::Act { act, .. } => act_new_work(act),
            Self::Hosting(event) => event.class() == Class::New,
            Self::StoreLoaded { .. }
            | Self::StoreFill { .. }
            | Self::StoreCensus(_)
            | Self::Connector(..)
            | Self::PublicResume { .. }
            | Self::RunCall { .. }
            | Self::RunBackground { .. }
            | Self::RunInput { .. }
            | Self::RunText { .. } => false,
        }
    }
}

#[expect(clippy::too_many_lines, reason = "exhaustive task events declare their admission class")]
fn tasks_new_work(event: &tasks::Event) -> bool {
    match event {
        tasks::Event::Place { .. }
        | tasks::Event::Lift { .. }
        | tasks::Event::MoveToNewest { .. }
        | tasks::Event::Compound { .. }
        | tasks::Event::IdleBound { .. }
        | tasks::Event::CloseForPerson { .. }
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
        | tasks::Event::AmendStanding { .. }
        | tasks::Event::Move { .. }
        | tasks::Event::Subscribe { .. }
        | tasks::Event::SubscribeTopic { .. }
        | tasks::Event::Unsubscribe { .. }
        | tasks::Event::Notice { .. }
        | tasks::Event::Introduce { .. }
        | tasks::Event::Defer { .. }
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
        | tasks::Event::MakeCard(_)
        | tasks::Event::Hold { .. }
        | tasks::Event::HoldTask { .. }
        | tasks::Event::HoldFrom { .. } => true,
        tasks::Event::CloseProject { .. }
        | tasks::Event::Charters { .. }
        | tasks::Event::ModelsMoved { .. }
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
        | tasks::Event::Settle { .. }
        | tasks::Event::DeferHolding { .. }
        | tasks::Event::DeferSubject { .. }
        | tasks::Event::Settled { .. }
        | tasks::Event::PersonStallNotice { .. }
        | tasks::Event::RearmPersonStall { .. }
        | tasks::Event::MetNotice { .. }
        | tasks::Event::QuestionOwedNotice { .. }
        | tasks::Event::HoldingEntries { .. }
        | tasks::Event::RecheckStuck
        | tasks::Event::NothingAwaitedNotice { .. }
        | tasks::Event::QuestionEndedNotice { .. }
        | tasks::Event::CancelQuestion { .. }
        | tasks::Event::TakeWords { .. }
        | tasks::Event::PassQuestion { .. }
        | tasks::Event::RecheckQuestionLinks { .. }
        | tasks::Event::Restore { .. }
        | tasks::Event::Check
        | tasks::Event::ReleaseBudgetHolds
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
        | fleet::Event::Output { .. }
        | fleet::Event::OutputKept { .. }
        | fleet::Event::OutputBusy { .. }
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
        | people::Event::Renew { .. }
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
        | people::Event::BudgetsUnchanged { .. }
        | people::Event::Decided { .. }
        | people::Event::Restore { .. } => false,
    }
}

fn notes_new_work(event: &notes::Event) -> bool {
    match event {
        notes::Event::Index { .. }
        | notes::Event::Recall { .. }
        | notes::Event::Write { .. }
        | notes::Event::WriteLines { .. }
        | notes::Event::Edit { .. }
        | notes::Event::EraseCharter { .. } => true,
        notes::Event::DropProject { .. }
        | notes::Event::CharterMatched { .. }
        | notes::Event::LoadFailed { .. }
        | notes::Event::Loaded { .. } => false,
    }
}

#[cfg(test)]
mod admission_tests {
    use super::CoreEvent;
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
                    first_line: None,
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
            let event = CoreEvent::Notes(event);
            assert_eq!(event.new_work(), new, "{event:?}");
        }
    }

    #[test]
    fn completions_and_requests_have_distinct_admission() {
        let reply_to = ReplyTo::new(Token::new(1));
        for (event, new) in [
            (CoreEvent::Application(crate::engine::application::In::Stopping), false),
            (CoreEvent::Party(crate::engine::party::In::Unwatch { watcher: Token::new(1) }), false),
            (CoreEvent::Fleet(fleet::Event::Lost { channel: Token::new(1) }), false),
            (
                CoreEvent::Act {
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
                CoreEvent::Application(crate::engine::application::In::Period {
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
