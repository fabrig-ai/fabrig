//! In-process work crossing the engine root's typed routing port.
use crate::{Call, ForgeRead};
use alloc::boxed::Box;
use jig_domain_contract::{Connector, Up, procedures, requests};
use jig_domain_core::{engine::store as engine_store, tasks};
use skein_lib::{Queue, ReplyTo, Token};
use temper_engine_domain_forge as forge;
use temper_engine_domain_store::CallKey;
#[derive(Hash, Debug)]
#[expect(clippy::large_enum_variant, reason = "events stay inline in the bounded route queue priced at startup")]
pub enum Work {
    PartsFailed {
        waiter: Token,
        why: jig_domain_core::PartFailure,
    },
    WorkerAsk {
        asking: crate::wire::Asking,
        decoded: Option<Box<crate::wire::Ask>>,
    },
    EngineResume(jig_domain_core::engine::Resume),
    Engine(jig_domain_core::Event),
    ReconcileRoles {
        project: u32,
        retry: bool,
    },
    JudgedAct {
        input: Box<jig_domain_core::Event>,
        kinds: Box<[crate::KindValue]>,
    },
    JigCall {
        channel: Token,
        call: Box<jig_domain_core::engine::host::Call>,
        from: u32,
    },
    Decoded {
        to: ReplyTo,
        body: Call,
    },
    ForgeRead {
        reply: ReplyTo,
        sign_in: u64,
        scope: jig_domain_core::people::ApplicationScope,
        query: ForgeRead,
    },
    Connector(Connector, Up),
    EngineStore(engine_store::In),
    /// An opaque fixture slot, consumed only by the root unit-test harness.
    FixtureTask(Token),
    RepairFindings {
        writes: Box<[forge::FindingWrite]>,
        answered: Option<u64>,
    },
    EscalateFindings(forge::Escalation),
    RecordFindingDecision(forge::Decided),
    RecheckAcceptance {
        task: u64,
        project: u32,
        revision: u64,
    },
    Forge(forge::Event),
    LandingAdmission {
        row: forge::LandingRow,
        names: Box<[forge::Name]>,
    },
    ForgeSettings(Queue<forge::Request>),
    ForgeLimitHold {
        row: forge::LimitHold,
        words: Box<[u8]>,
    },
    ForgeLimitRelease {
        task: u64,
        revision: u64,
    },
    ProjectGoal {
        feed: Box<jig_domain_core::ProjectionFeed>,
        context: Option<Box<jig_domain_contract::projections::ProjectionGoalContext>>,
    },
    GoalSubscribe(forge::Subscriber),
    /// Reconcile a standing role's named topics at the handoff of its run.
    RoleTopics {
        task: u64,
        attempt: u64,
    },
    /// Let `GoalSubscribe` queue its forge subscription before the terminal.
    DocumentsAnswered(Box<forge::Event>),
    AgreedGoal(Box<GoalWords>),
    CloserReportReady {
        task: u64,
    },
}

#[derive(Hash, Debug)]
pub struct GoalWords {
    pub to: Token,
    pub key: CallKey,
    pub words: Box<[u8]>,
    pub recipe: Option<Box<[u8]>>,
    pub person: u64,
    pub position: u64,
    pub person_words: Box<[u8]>,
    pub facts: GoalFacts,
}

#[derive(Debug, Hash)]
pub struct GoalFacts {
    pub task: Box<tasks::RunContext>,
    pub delegation: tasks::DelegationContext,
    pub read: jig_domain_core::authority::Tools,
}

impl GoalFacts {
    #[must_use]
    pub fn of(caller: &requests::Caller) -> Self {
        Self { task: caller.context.clone(), delegation: caller.delegation.clone(), read: caller.tool_families.read }
    }
}

#[must_use]
pub fn procedure_step(connector: u16, task: u64, step: u64, code: u32, decision: procedures::ProcedureStep) -> Work {
    Work::Connector(Connector(connector), Up::Procedures(procedures::Up::Step { task, step, code, decision }))
}

pub fn route_procedure(work: &mut Queue<Work>, connector: u16, up: procedures::Up) {
    work.push(Work::Connector(Connector(connector), Up::Procedures(up)));
}

/// Root-owned supply of reply-part names; each read takes one at its handoff.
#[derive(Hash, Debug)]
pub struct PartNames {
    next: u64,
}
impl Default for PartNames {
    fn default() -> Self {
        Self { next: 1 }
    }
}
impl PartNames {
    pub fn fresh(&mut self) -> Token {
        let token = Token::new(self.next);
        self.next = self.next.checked_add(1).expect("root part token room");
        token
    }
}
