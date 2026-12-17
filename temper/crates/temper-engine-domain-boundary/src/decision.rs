//! The root's ordered commit seam (domain/root.md, section 4).
//! [`Decision`] keeps a bounded unique-key write set and owned deliveries;
//! skein-lib's [`Journal`] keeps cumulative durability and deliveries held behind
//! their prerequisite commits; [`Counters`], jig's core's, keeps the deployment's
//! numbers. Neither knows child policy, worker placement, store encoding or IO;
//! the walking root routes internal deliveries.
//!
//! Open a decision before child mutation, then call [`accept_routed`] once
//! synchronous routes finish. The store answers issued commits through [`committed`] or
//! [`uncommitted`]; [`resume`] releases at most one ready delivery. Refused
//! admission returns ownership, successful admission may emit one commit, and
//! failed storage emits one stop notice. No helper waits for its own effect.
use crate::{Key, Record, Write};
use JournalOutput as Output;
use alloc::boxed::Box;
use core::mem::size_of;
use jig_domain_core::people;
pub use jig_domain_core::{Counters, fresh};
use jig_domain_link::{SignOutResult, SourceName};
use skein_lib::{Decision as SkeinDecision, Journal as SkeinJournal, List, Map, Queue, ReplyTo, Token};

pub use temper_engine_domain_limits::{JournalLimits as Limits, journal_valid as valid};

/// The core's own start step or a backfill step owned by the root.
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum StartResume {
    Core(jig_domain_core::engine::Resume),
    /// Backfill one restored project's set, or report that forge restore is complete.
    ProjectCharters(Option<u32>),
}

/// One warm entry of the deployment's worker bases (temper/docs/design/domain/forge/warm-jobs.md, 7).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct BaseRow {
    pub worker: u32,
    /// The repository as it was adopted, `OWNER/NAME`.
    pub repository: Box<[u8]>,
    pub head: Option<[u8; 32]>,
    pub failure: Option<temper_engine_domain_forge::WarmFailure>,
}

/// Owned root effects held after the decision they follow (domain/root.md, section 4). External notices have no acknowledgement of their own; web
/// replies consume one reply destination. Internal fleet/load deliveries are
/// resumed by the root and never passed to the protocol as child events.
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum Delivery {
    /// A role act's durable answer, taken in the next root decision.
    RoleActed {
        reply: Token,
        outcome: Box<people::Outcome>,
    },
    /// Both lists are captured in the settings decision and released after its commit.
    LimitSettingsCommitted {
        revision: u32,
        jig: Box<[jig_domain_core::settings::Override]>,
        temper: Box<[jig_domain_core::settings::Override]>,
    },
    /// Current providers kept by the shell after the settings decision commits.
    Providers(Box<[jig_domain_core::settings::ProviderSetting]>),
    /// The stored agents setting, released only after its decision commits
    /// (temper/docs/design/protocol/configuration/figures.md, 2).
    WorkerFigures {
        agents: Box<temper_engine_domain_forge::settings::AgentFigures>,
        revision: u32,
    },
    /// A need's push, held behind its decision's commit (domain/forge/being-told.md, 2).
    Push(crate::Push),
    /// The project's ways (temper/docs/design/domain/forge/change/branch-path.md).
    Ways {
        watcher: Token,
        document: Box<temper_engine_domain_ways::WaysDocument>,
    },
    /// A job and its typed forge workspace, held behind the assignment's commit.
    AssignedJob {
        channel: Token,
        job: jig_domain_host::JobAssignment,
        workspace: Option<crate::ForgeWorkspace>,
    },

    /// Adoption release reaches the core after its erasures commit
    /// (jig/docs/design/domain/people/acts.md, 2; temper/docs/design/domain/forge/adoption-connection.md, 1).
    ProjectReleased {
        connector: u16,
        project: u32,
    },
    /// Resumes the start only after this decision is durable.
    Resume(StartResume),
    /// Tell a new finding holder only after the areas/triager save commits (domain/areas.md, 5).
    FindingsOwned {
        project: u32,
        task: u64,
        words: Box<[u8]>,
    },
    /// The root hears a project made only after its decision commits.
    ProjectMade {
        project: u32,
    },
    /// Sign-in binding answer held behind the row's commit (protocol/sign-in.md, 5).
    Bound {
        request: Token,
        answer: temper_engine_domain_forge::BindAnswer,
    },
    /// A secret-free diagnostic, at most 256 bytes (protocol/setup/playground.md).
    PlaygroundNote {
        line: Box<[u8]>,
    },
    /// The person's trials, newest first (temper/docs/design/domain/trial.md, 6).
    Trials {
        watcher: Token,
        rows: Box<[crate::TrialRow]>,
    },
    /// The watcher's changes waiting on a person's approval (domain/forge/change/questions.md, 2).
    Approvals {
        watcher: Token,
        document: Box<crate::Approvals>,
    },
    /// Whole forge panel, held with the decision that requested it (domain/routing.md, 1).
    Panel {
        watcher: Token,
        panel: Box<temper_engine_domain_forge::Panel>,
    },
    /// A landing document held by its asking decision (domain/landing.md, 14).
    ForgeDocument {
        watcher: Token,
        document: Box<temper_engine_domain_forge::Document>,
    },
    /// The deployment's connection document (domain/routing.md, 1).
    Forges {
        watcher: Token,
        forges: temper_engine_domain_forge::Forges,
        playground_revision: u32,
    },
    /// The deployment's worker bases (temper/docs/design/domain/forge/warm-jobs.md, 7).
    Bases {
        watcher: Token,
        /// Each warm entry shown, by worker, then by repository.
        rows: Box<[BaseRow]>,
    },
    SourceSignedOut {
        to: ReplyTo,
        channel: Token,
        name: SourceName,
        result: Option<SignOutResult>,
    },
    Application {
        to: ReplyTo,
        outcome: Option<crate::ApplicationAnswer>,
    },
    /// Host protocol handoffs follow their prerequisite commits.
    Host(Box<crate::HostDelivery>),
    /// One model read, to encode as a record of the hub's link.
    ModelGiven {
        channel: Token,
        given: Box<jig_domain_core::engine::host::GivenModel>,
    },
    /// One record of the hub's link to a worker channel (jig's `domain/hosts/README.md`, 2).
    Link {
        channel: Token,
        down: jig_domain_host::LinkDown,
    },
    /// Release a committed connector entry to its client.
    ForgeCommitted {
        entry: u64,
    },
    /// Continue the accept only after the preceding act and its place commit.
    MilestoneNext {
        request: Token,
        place: u8,
    },
    /// Let the forge read an adoption only once its role seed is committed.
    TakeForgeAdoption {
        repository: skein_forge::api::Repository,
        request: Token,
    },
    /// One bounded connector call after all preceding progress commits.
    ForgeCall {
        call: Token,
        repository: skein_forge::api::Repository,
        op: skein_forge::api::Op,
    },
    /// Committed request to the connector that owns a procedure task. The owner steps against
    /// current facts and returns the fenced decision through the root.
    Procedure {
        task: u64,
        step: u64,
        connector: u16,
        code: u32,
    },
    /// Pass an assembled claim or settled reply to the engine after durability.
    Hosting(Box<jig_domain_core::engine::host::Hosting>),
    /// A milestone part uses the store's ended-query joins, after preceding commits.
    PartLoad {
        waiter: Token,
        range: Box<jig_domain_core::reads::Range>,
    },
    /// Root to worker: complete bounded assignment after its claim commit.
    Assigned {
        /// Worker protocol destination, bounded by fleet worker room.
        channel: Token,
        /// Complete claim/brief/grant, boxed so small deliveries do not reserve assignment space.
        /// Section slots and owned bytes are validated at journal admission.
        assignment: Box<crate::Assignment>,
    },
    /// Root to web: one terminal people reply, after the decision it names.
    WebReply {
        to: ReplyTo,
        reply: people::Reply,
    },
    /// Root to the clients' component: a request's carried value the core
    /// left unused, erased there before the request's answer (jig's
    /// `protocol/store/secrets.md`).
    CarriedUnused {
        number: u64,
    },
    /// One authenticated read's answer, after every preceding commit.
    Read {
        reply: ReplyTo,
        answer: jig_domain_core::reads::Answer,
    },
    /// A forge settings answer, held behind every preceding commit (client/forge/served.md).
    ForgeRead {
        reply: ReplyTo,
        answer: crate::ForgeReadAnswer,
    },
    /// A held engine load, released after preceding commits.
    EngineStore(jig_domain_core::engine::store::Out),
    /// A watched subject's whole current document.
    Document {
        watcher: Token,
        document: Box<jig_domain_core::documents::Document>,
    },
    /// A watch ended after every outstanding terminal.
    WatchEnded {
        watcher: Token,
        why: jig_domain_core::views::End,
    },
    /// The durable stop asks workers to keep their runs (domain/root-restart.md, 1.2).
    Restarting {
        wait: skein_lib::Duration,
    },
    /// Every commit before the drain is durable.
    Drained,
    /// Root to worker: refuse its hello because of startup, shape or fleet admission; no attempt is
    /// assigned and no terminal is owed for this notice.
    Refuse {
        /// Fixed-size worker protocol destination echoed from its refused hello; no worker slot is
        /// admitted.
        channel: Token,
        /// The fleet's hello reason and figures; absent for malformed records or a stopping core.
        hello: Option<jig_domain_core::fleet::HelloRefused>,
    },
    /// Root to worker: retry a numbered output record after backoff.
    OutputBusy {
        channel: Token,
        task: u64,
        attempt: u64,
        output: u32,
    },
    /// Root to worker: fleet lacked turn admission room; keep the body and retry after a backoff,
    /// without charging.
    PartBusy {
        channel: Token,
        task: u64,
        attempt: u64,
        part: u32,
    },
    TurnBusy {
        /// Current worker protocol channel.
        channel: Token,
        /// Durable task/claim identity.
        task: u64,
        /// Activation fence checked by fleet.
        attempt: u64,
        /// Positive turn retained by the sender for retry.
        turn: u32,
    },
    /// Root to store after its prerequisite commits, resumed internally.
    Load {
        /// Root-owned load waiter identity; internal routing consumes this notice once.
        waiter: Token,
        /// Closed key range, validated by the root load child.
        range: crate::Range,
        /// Exclusive validated page continuation, or range beginning.
        after: Option<Key>,
    },
    /// Root to the task requester: live notice of its durable ending, with no reply right.
    Result {
        /// Durable person requester, checked by the task route.
        person: u64,
        task: u64,
        /// Owned result text, at most journal `result_bytes`.
        words: Box<[u8]>,
    },
    /// Complete a public read after its barrier (jig/docs/design/domain/people/public-reading.md, 10).
    /// Keep the public document's envelope out of other delivery slots.
    Public {
        reply: ReplyTo,
        answer: Box<jig_domain_core::PublicAnswer>,
    },
}

/// Journal to its root caller: at most one value per entry point; the caller
/// translates it to store IO or an outward/internal delivery (domain/root.md, 4).
#[derive(PartialEq, Eq, Debug)]
pub enum JournalOutput {
    /// Output that decides nothing, admitted through the journal's door.
    Now(crate::boundary::Request),
    /// Ordered atomic store transaction, ended by `committed` or `uncommitted` using the issued
    /// number.
    Commit {
        /// Positive monotonically allocated commit identity.
        number: u64,
        /// Owned unique-key writes including the header, at most `Limits::writes`.
        writes: Box<[Write]>,
    },
    /// One effect whose prerequisite commit is durable.
    Deliver(/** Owned bounded effect, consumed once by the root. */ Delivery),
    /// Storage failed; the caller stops the process without releasing later work. This notice has
    /// no terminal event.
    Stop,
}

/// One root route's bounded transient writes and uncapped deliveries; it owns their
/// payloads until accepted or returned on refusal (domain/root.md, 4).
/// This value knows no durability and emits nothing on drop.
#[derive(Debug)]
pub struct Decision {
    limits: Limits,
    writes: List<Write>,
    positions: Option<Box<Map<Key, u32>>>,
    deliveries: Queue<Delivery>,
    /// Only a write overrun: jig's store refuses commits past `journal.writes`
    /// (jig-protocol-store's `commits::operations`), including the header's slot.
    overrun: bool,
    batch: SkeinDecision<Write, crate::Output>,
}

fn replace_write(previous: &mut Write, write: Write) -> u64 {
    let bytes = crate::budget::turn_bytes(previous);
    *previous = write;
    bytes
}

// Short decisions avoid allocating an index. Larger cohorts look up a key
// without walking their owner's writes or changing their submission order.
const SCAN_WRITES: u32 = 4;

/// skein-lib's commit barrier, over the root's wrapped writes and outputs.
pub type Journal = SkeinJournal<Write, crate::Output>;

impl Decision {
    /// Preflight a decision before the engine numbers and supplies its header.
    #[must_use]
    pub fn stop_reason(&self, writing: bool, commits: u64) -> Option<crate::JournalStop> {
        if self.overrun {
            Some(crate::JournalStop::PastEdge { writes: self.limits.writes })
        } else if writing && commits == u64::MAX {
            Some(crate::JournalStop::Counter)
        } else {
            None
        }
    }

    #[must_use]
    pub fn overrun(&self) -> bool {
        self.overrun
    }

    /// End facts still belong to this decision after jig retires its live task.
    #[must_use]
    pub fn ended_task(&self, number: u64) -> Option<&jig_domain_core::tasks::TaskRecord> {
        for write in &self.writes {
            if let Write::Save(Record::Core(jig_domain_core::Record::Tasks(jig_domain_core::tasks::Stored::Ended(row)))) =
                write
                && row.number == number
            {
                return Some(row);
            }
        }
        None
    }

    #[must_use]
    pub fn write_free(&self) -> bool {
        !self.overrun && self.writes.is_empty()
    }

    #[must_use]
    pub fn empty(&self) -> bool {
        !self.overrun && self.writes.is_empty() && self.deliveries.is_empty()
    }

    /// Open the root's uncapped journal before routing an atomic child cohort.
    /// The write buffer retains the store's per-commit write edge; outputs are uncapped.
    #[must_use]
    pub fn decide(journal: &mut Journal, limits: &Limits) -> Decision {
        assert!(valid(limits), "valid root journal limits");
        Decision {
            limits: *limits,
            writes: List::with_capacity(limits.writes.checked_sub(1).expect("header slot reserved")),
            positions: None,
            deliveries: Queue::uncapped(),
            overrun: false,
            batch: journal.decide(),
        }
    }

    /// A replacement at the same key keeps its original position. All child callbacks finish before
    /// submission, so only the final value is saved. The root supplies the write; successful
    /// admission emits no event. Bounds or capacity refusal returns it unchanged. Deployment writes
    /// are reserved for `accept_routed`, not callers.
    #[expect(clippy::result_large_err, reason = "journal refusal returns the caller's owned bounded row")]
    pub fn write(&mut self, limits: &Limits, write: Write) -> Result<(), Write> {
        assert!(*limits == self.limits, "decision uses its configured limits");
        let within = match &write {
            Write::CopySettingsRevision(number) => *number != 0,
            Write::Save(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Deployment(_))))
            | Write::Erase(
                Key::Opening(_)
                | Key::Wires
                | Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Deployment)),
            ) => false,
            Write::Save(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Turn(row)))) => {
                row.task != 0
                    && row.attempt != 0
                    && row.turn != 0
                    && row.transcript.len() <= skein_lib::usize_of(limits.transcript_bytes)
            }
            Write::Save(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Part(row)))) => {
                row.key.task != 0
                    && row.key.attempt != 0
                    && row.key.number != 0
                    && row.turn != 0
                    && row.body.len() <= skein_lib::usize_of(limits.transcript_bytes)
            }
            Write::Save(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Call(row)))) => {
                row.key.task != 0 && row.key.attempt != 0 && row.key.completion != 0
            }
            Write::Output { .. }
            | Write::DropHistory { .. }
            | Write::DropTranscript { .. }
            | Write::Wires
            | Write::Opening(_)
            | Write::Erase(
                Key::Core(
                    jig_domain_core::Key::Core(
                        jig_domain_core::CoreKey::EscalationDecision { .. }
                        | jig_domain_core::CoreKey::ProposalDecision { .. }
                        | jig_domain_core::CoreKey::Settings(_)
                        | jig_domain_core::CoreKey::Part(_)
                        | jig_domain_core::CoreKey::Call(_)
                        | jig_domain_core::CoreKey::Turn { .. }
                        | jig_domain_core::CoreKey::RunProof(..)
                        | jig_domain_core::CoreKey::Terminal { .. }
                        | jig_domain_core::CoreKey::Projection(_),
                    )
                    | jig_domain_core::Key::Tasks(_)
                    | jig_domain_core::Key::People(_)
                    | jig_domain_core::Key::Accounts(_),
                )
                | Key::Forge(_),
            ) => true,
            Write::Save(Record::Core(jig_domain_core::Record::Core(
                jig_domain_core::CoreRecord::EscalationDecision(row),
            ))) => {
                row.task != 0
                    && row.revision != 0
                    && row.by != 0
                    && row.requester != 0
                    && match &row.decision {
                        people::EscalationDecision::Release | people::EscalationDecision::Pass => true,
                        people::EscalationDecision::Reject { reason } => {
                            reason.len() <= skein_lib::usize_of(limits.result_bytes.min(limits.transcript_bytes))
                        }
                    }
            }
            Write::Save(Record::Core(jig_domain_core::Record::Core(
                jig_domain_core::CoreRecord::ProposalDecision(row),
            ))) => row.project != 0 && row.proposal != 0 && row.by != 0,
            Write::Erase(Key::Core(jig_domain_core::Key::Notes(_)))
            | Write::Save(
                Record::Core(
                    jig_domain_core::Record::Tasks(_)
                    | jig_domain_core::Record::Core(
                        jig_domain_core::CoreRecord::Settings(_)
                        | jig_domain_core::CoreRecord::Projection(_)
                        | jig_domain_core::CoreRecord::RunProof(_)
                        | jig_domain_core::CoreRecord::Terminal(_),
                    )
                    | jig_domain_core::Record::People(_)
                    | jig_domain_core::Record::Notes(_)
                    | jig_domain_core::Record::Accounts(_),
                )
                | Record::Forge { .. },
            ) => match crate::store::owned_bytes(&write) {
                Some(bytes) => bytes <= u64::from(limits.transcript_bytes),
                None => false,
            },
        };
        if !within {
            return Err(write);
        }
        match self.carry_write(limits, write) {
            Ok(_) => Ok(()),
            Err(write) => Err(write),
        }
    }

    /// Carry the owner's wrapped write, returning the replaced turn body bytes.
    #[expect(clippy::result_large_err, reason = "a refused write returns ownership")]
    fn carry_write(&mut self, limits: &Limits, write: Write) -> Result<u64, Write> {
        assert!(*limits == self.limits, "decision uses configured limits");
        let key = write.replacement_key();
        if let Some(key) = &key {
            match &self.positions {
                Some(positions) => {
                    if let Some(at) = positions.get(key) {
                        let previous = self.writes.get_mut(*at).expect("indexed decision write");
                        return Ok(replace_write(previous, write));
                    }
                }
                None => {
                    for previous in self.writes.iter_mut() {
                        if previous.replacement_key().as_ref() == Some(key) {
                            return Ok(replace_write(previous, write));
                        }
                    }
                }
            }
        }
        let at = self.writes.len();
        if let Err(write) = self.writes.push(write) {
            self.overrun = true;
            return Err(write);
        }
        match &mut self.positions {
            Some(positions) => {
                if let Some(key) = key {
                    positions.insert(key, at).expect("one index entry per keyed write");
                }
            }
            None if at == SCAN_WRITES => {
                let mut positions = Map::with_capacity(self.writes.capacity());
                for (index, prior) in self.writes.iter().enumerate() {
                    if let Some(key) = prior.replacement_key() {
                        let index = u32::try_from(index).expect("bounded write index");
                        positions.insert(key, index).expect("one index entry per keyed write");
                    }
                }
                self.positions = Some(Box::new(positions));
            }
            None => {}
        }
        Ok(0)
    }

    /// Retain one root effect for the decision, without releasing or issuing it. Per-delivery
    /// bounds refusal returns ownership; successful admission ends through journal release after
    /// durability.
    #[expect(clippy::result_large_err, reason = "bounded assignment ownership is returned intact on admission refusal")]
    #[expect(clippy::too_many_lines, reason = "delivery admission meters each closed delivery variant")]
    pub fn deliver(&mut self, limits: &Limits, delivery: Delivery) -> Result<(), Delivery> {
        assert!(*limits == self.limits, "decision uses its configured limits");
        let within = match &delivery {
            Delivery::Push(push) => push.payload.len() <= skein_push::PAYLOAD_BYTES,
            Delivery::Result { words, .. } => words.len() <= skein_lib::usize_of(limits.result_bytes),
            Delivery::FindingsOwned { words, .. } => words.len() <= skein_lib::usize_of(limits.transcript_bytes),
            Delivery::Trials { rows, .. } => {
                rows.len().saturating_mul(size_of::<crate::TrialRow>())
                    <= skein_lib::usize_of(limits.result_bytes.max(limits.transcript_bytes))
            }
            Delivery::Approvals { document, .. } => {
                document.owned_bytes() <= skein_lib::usize_of(limits.result_bytes.max(limits.transcript_bytes))
            }
            Delivery::ForgeDocument { document, .. } => {
                document.owned_bytes() <= skein_lib::usize_of(limits.result_bytes.max(limits.transcript_bytes))
            }
            Delivery::Panel { panel, .. } => {
                let mut owned = panel
                    .owner
                    .len()
                    .saturating_add(size_of::<temper_engine_domain_forge::Panel>())
                    .saturating_add(panel.name.len())
                    .saturating_add(panel.branch.len())
                    .saturating_add(panel.landing.len())
                    .saturating_add(panel.approval_bytes())
                    .saturating_add(panel.compare_bytes())
                    .saturating_add(size_of_val(panel.gates.as_ref()));
                if let Some(source) = &panel.source {
                    owned = owned.saturating_add(source.branch.len());
                }
                if let temper_engine_domain_forge::PanelStep::Queued { ahead, .. } = &panel.step {
                    owned = owned.saturating_add(ahead.len().saturating_mul(size_of::<u64>()));
                }
                panel.within() && owned <= skein_lib::usize_of(limits.result_bytes.max(limits.transcript_bytes))
            }
            Delivery::Forges { forges, .. } => {
                let mut owned = forges.rows.len().saturating_mul(size_of::<temper_engine_domain_forge::Row>());
                for table in &forges.full {
                    owned = owned
                        .saturating_add(size_of::<temper_engine_domain_forge::FullTable>())
                        .saturating_add(table.words.len());
                }
                for row in &forges.rows {
                    use temper_engine_domain_forge::Connection;
                    owned = owned.saturating_add(
                        row.installations
                            .len()
                            .saturating_mul(size_of::<(u64, temper_engine_domain_forge::Installation)>()),
                    );
                    for (_, installation) in &row.installations {
                        if let Some((_, login)) = &installation.account {
                            owned = owned.saturating_add(login.len());
                        }
                    }
                    if let Some(why) = &row.ended {
                        owned = owned.saturating_add(why.len());
                    }
                    owned = owned.saturating_add(match &row.connection {
                        Connection::Connected { login, .. } => login.len(),
                        Connection::SetUpFailed { why } => why.len(),
                        Connection::Stopped { reason } => reason.len(),
                        Connection::NotConnected
                        | Connection::NotSetUp
                        | Connection::SettingUp { .. }
                        | Connection::Connecting => 0,
                    });
                }
                owned <= skein_lib::usize_of(limits.result_bytes.max(limits.transcript_bytes))
            }
            Delivery::PlaygroundNote { line } => line.len() <= 256,
            Delivery::Assigned { assignment, .. } => assignment_within(assignment, limits),
            Delivery::Host(host) => host_within(host, limits),
            Delivery::Hosting(_)
            | Delivery::LimitSettingsCommitted { .. }
            | Delivery::Providers(..)
            | Delivery::WorkerFigures { .. }
            | Delivery::SourceSignedOut { .. }
            | Delivery::Ways { .. }
            | Delivery::Bases { .. }
            | Delivery::AssignedJob { .. }
            | Delivery::Link { .. }
            | Delivery::ModelGiven { .. }
            | Delivery::ProjectMade { .. }
            | Delivery::RoleActed { .. }
            | Delivery::ProjectReleased { .. }
            | Delivery::ForgeCommitted { .. }
            | Delivery::MilestoneNext { .. }
            | Delivery::TakeForgeAdoption { .. }
            | Delivery::ForgeCall { .. }
            | Delivery::Bound { .. }
            | Delivery::Procedure { .. }
            | Delivery::Application { .. }
            | Delivery::Public { .. }
            | Delivery::WebReply { .. }
            | Delivery::CarriedUnused { .. }
            | Delivery::ForgeRead { .. }
            | Delivery::Read { .. }
            | Delivery::PartLoad { .. }
            | Delivery::EngineStore(_)
            | Delivery::Document { .. }
            | Delivery::WatchEnded { .. }
            | Delivery::Restarting { .. }
            | Delivery::Drained
            | Delivery::Refuse { .. }
            | Delivery::PartBusy { .. }
            | Delivery::OutputBusy { .. }
            | Delivery::TurnBusy { .. }
            | Delivery::Resume(_)
            | Delivery::Load { .. } => true,
        };
        if !within {
            return Err(delivery);
        }
        self.carry_delivery(limits, delivery);
        Ok(())
    }

    /// Carry the owner's assembled output without inspecting its value.
    fn carry_delivery(&mut self, limits: &Limits, delivery: Delivery) {
        assert!(*limits == self.limits, "decision uses configured limits");
        self.deliveries.push(delivery);
    }
}

/// Stage a write that was already admitted by an owner in the engine root.
#[expect(clippy::result_large_err, reason = "journal refusal returns the owner's admitted row")]
pub fn carry_write(decision: &mut Decision, limits: &Limits, write: Write) -> Result<u64, Write> {
    decision.carry_write(limits, write)
}

/// Stage a delivery that was already admitted by an owner in the engine root.
pub fn carry_delivery(decision: &mut Decision, limits: &Limits, delivery: Delivery) {
    decision.carry_delivery(limits, delivery);
}

/// Accept an opened decision after synchronous routing. Its sealed header leads
/// the atomic write batch; a decision with no header makes no commit. Every
/// retained delivery follows the latest allocated commit. A preflight stop
/// discards the whole decision, releasing neither its commit nor its deliveries.
#[cfg_attr(
    not(target_arch = "wasm32"),
    expect(clippy::result_large_err, reason = "refused root decisions return all owned writes and outputs")
)]
pub fn accept_routed(
    journal: &mut Journal,
    limits: &Limits,
    mut decision: Decision,
    header: Result<Option<crate::Deployment>, crate::JournalStop>,
) -> Result<(), Decision> {
    // Only writes must fit the store's commit edge: jig-protocol-store's
    // commits::operations refuses more than journal.writes, including the
    // header. Outputs are uncapped. Fail before accepting any prefix;
    // Journal::stop is a root stopping of its own: a decision past the store's
    // write edge, or the commit counter at its end. Accepting the empty
    // batch then closes its open decision without emitting anything, including older outputs.
    let Ok(header) = header else {
        // A stopped root activates nothing again, so drops of charged writes
        // and assignments here (and in the stopped journal) need no byte adjustment.
        journal.stop();
        journal.accept(decision.batch);
        return Ok(());
    };
    if decision.limits != *limits || decision.writes.len() >= limits.writes {
        return Err(decision);
    }
    assert!(!decision.overrun && (header.is_some() || decision.writes.is_empty()), "accepted decisions are sealed");
    // The index is only for coalescing. Release it before growing the commit batch.
    drop(decision.positions);
    let mut batch = decision.batch;
    if let Some(header) = header {
        decision.writes.raise(limits.writes);
        batch.write_batch(
            Write::Save(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Deployment(header)))),
            decision.writes,
        );
    }
    for _ in 0..decision.deliveries.len() {
        let delivery = decision.deliveries.pop().expect("admitted delivery count");
        batch.push_held(crate::delivery_output(delivery));
    }
    journal.accept(batch);
    Ok(())
}

/// Take the next numbered journal commit for the store.
pub fn commit(journal: &mut Journal, limits: &Limits) -> Option<Output> {
    let commit = journal.commit()?;
    assert!(commit.writes.len() <= limits.writes, "commit writes bounded by journal limits");
    Some(Output::Commit { number: commit.number, writes: commit.writes.into_boxed() })
}

/// A cumulative store answer only makes outputs ready. The ready pass releases one per call; it
/// never drains all of them inside the store step. The store echoes an issued `u64` commit number.
/// An answer at or below durable, or beyond sent, is an owner error and stops the journal.
pub fn committed(journal: &mut Journal, number: u64) {
    journal.committed(number);
}

/// Root ready pass: reserve one output and release at most one durable held effect in FIFO order;
/// stopped or unready journals emit nothing. A delivery is consumed by its root route, not answered
/// to this seam.
pub fn resume(journal: &mut Journal, out: &mut Queue<Output>) {
    assert!(out.room() >= 1, "one root ready output reserved");
    let mut released = Queue::with_capacity(1);
    let _released: skein_lib::Released = journal.release(&mut released);
    if let Some(request) = released.pop() {
        match request {
            crate::Output::Worker(crate::WorkerRequest::Deliver(delivery))
            | crate::Output::Party(crate::PartyRequest::Deliver(delivery)) => out.push(Output::Deliver(delivery)),
            crate::Output::ToChild(released) => out.push(Output::Deliver(crate::take_released(released))),
            crate::Output::Bound { request, answer } => {
                out.push(Output::Deliver(Delivery::Bound { request, answer }));
            }
            crate::Output::Forge { call, repository, op } => {
                out.push(Output::Deliver(Delivery::ForgeCall { call, repository, op }));
            }
            request @ (crate::Output::Worker(crate::WorkerRequest::Settings(_) | crate::WorkerRequest::Host(_))
            | crate::Output::Party(
                crate::PartyRequest::Catalogue { .. }
                | crate::PartyRequest::SignInRefused { .. }
                | crate::PartyRequest::WatchRefused { .. }
                | crate::PartyRequest::RunText { .. },
            )
            | crate::Output::Store(_)
            | crate::Output::PlaygroundActs { .. }
            | crate::Output::ResetAct { .. }
            | crate::Output::Setup { .. }
            | crate::Output::ForgeKept(_)
            | crate::Output::ForgeGone { .. }
            | crate::Output::ChoosePlace { .. }
            | crate::Output::BoxGroup { .. }
            | crate::Output::BoxRemove { .. }
            | crate::Output::MakingCopied { .. }
            | crate::Output::SetUp { .. }
            | crate::Output::Account(_)
            | crate::Output::Busy(_)
            | crate::Output::Restarting { .. }
            | crate::Output::LimitSettingsCommitted { .. }
            | crate::Output::Start { .. }
            | crate::Output::StartRefused { .. }
            | crate::Output::Drained
            | crate::Output::Connect { .. }
            | crate::Output::Replace { .. }
            | crate::Output::Manifest { .. }
            | crate::Output::AdoptAccess { .. }
            | crate::Output::WelcomeRepository { .. }
            | crate::Output::Reachable { .. }
            | crate::Output::Install { .. }
            | crate::Output::LinkStart { .. }
            | crate::Output::LinkFinish { .. }
            | crate::Output::Accept { .. }
            | crate::Output::EraseCarried { .. }
            | crate::Output::Unsettled(_)
            | crate::Output::LayPlayground(_)
            | crate::Output::Stop) => out.push(Output::Now(request)),
        }
    }
}

/// Store to journal: an issued commit failed. Reserve one output; the first failure beyond durable
/// progress emits `Stop` and retains all held effects. Older or repeated failure notices are inert.
pub fn uncommitted(journal: &mut Journal, number: u64, out: &mut Queue<Output>) {
    assert!(out.room() >= 1, "one root stop output reserved");
    if journal.stopped() {
        return;
    }
    journal.failed(number);
    out.push(Output::Stop);
}

fn assignment_within(assignment: &crate::Assignment, limits: &Limits) -> bool {
    let charter_within = match temper_engine_domain_limits::run_charter_bytes(&assignment.run) {
        Some(bytes) => bytes <= u64::from(limits.run_bytes),
        None => false,
    };
    if !charter_within {
        return false;
    }
    if assignment.task == 0
        || assignment.attempt == 0
        || assignment.sections.len() > skein_lib::usize_of(limits.deliveries)
        || assignment.saved.len() > skein_lib::usize_of(limits.deliveries)
    {
        return false;
    }
    let mut previous_saved = 0;
    for tag in &assignment.saved {
        if *tag <= previous_saved {
            return false;
        }
        previous_saved = *tag;
    }
    let mut owned = 0_u64;
    let mut last = 0_u64;
    for word in &assignment.messages {
        if word.number == 0 || word.number <= last || word.words.is_empty() {
            return false;
        }
        last = word.number;
        let Some(total) = owned.checked_add(skein_lib::len_u64(word.words.len())) else {
            return false;
        };
        owned = total;
    }
    if owned > u64::from(limits.transcript_bytes) {
        return false;
    }
    let inbox_bytes = owned;
    owned = 0;
    for section in &assignment.sections {
        let bytes = match &section.body {
            crate::BriefBody::Text(bytes) => skein_lib::len_u64(bytes.len()),
            crate::BriefBody::Missing(_) => 0,
        };
        let Some(total) = owned.checked_add(bytes) else {
            return false;
        };
        owned = total;
    }
    let mut transcript = 0_u64;
    for turn in &assignment.transcript {
        let Some(total) = transcript.checked_add(skein_lib::len_u64(turn.len())) else {
            return false;
        };
        transcript = total;
    }
    if !answered_within(assignment, limits) {
        return false;
    }
    let answered_bytes = skein_lib::len_u64(assignment.answered.len())
        .checked_mul(u64::try_from(size_of::<crate::CallRecord>()).expect("usize fits u64"));
    let total = match (transcript.checked_add(inbox_bytes), answered_bytes) {
        (Some(transcript), Some(answered)) => transcript.checked_add(answered),
        (None, _) | (_, None) => None,
    };
    let within = match total {
        Some(all) => all <= u64::from(limits.transcript_bytes),
        None => false,
    };
    owned <= u64::from(limits.result_bytes) && within
}

fn host_within(host: &crate::HostDelivery, limits: &Limits) -> bool {
    match host {
        crate::HostDelivery::Asked { answer, .. } => match answer {
            crate::wire::Answer::Admitted | crate::wire::Answer::PublicationAdmitted | crate::wire::Answer::Kept => {
                true
            }
            crate::wire::Answer::Offered { way, .. } => match way {
                Some(way) => way.len() <= 32,
                None => true,
            },
            crate::wire::Answer::Unadmitted { words } => {
                words.len() <= skein_lib::usize_of(temper_engine_domain_forge::EFFECT_ACCOUNT_BYTES)
            }
            crate::wire::Answer::Landed
            | crate::wire::Answer::Unlanded
            | crate::wire::Answer::Reds { .. }
            | crate::wire::Answer::Piece { .. }
            | crate::wire::Answer::Handed { .. }
            | crate::wire::Answer::NotWaiting => false,
        },
        // The core admits these with the same document bounds as Delivery::Read.
        // Their held-output payload is priced by core reads::answer_bound.
        crate::HostDelivery::Settings { .. }
        | crate::HostDelivery::Message { .. }
        | crate::HostDelivery::FileAskRefused { .. } => true,
        crate::HostDelivery::See { answer, .. } => match answer.as_ref() {
            crate::SeeAnswer::Call { answer, .. } => {
                bytes_within(crate::store::call_answer_bytes(answer), limits.transcript_bytes)
            }
            crate::SeeAnswer::Ways(_)
            | crate::SeeAnswer::Settings(_)
            | crate::SeeAnswer::Person(_)
            | crate::SeeAnswer::NotRead(_)
            | crate::SeeAnswer::Page { .. }
            | crate::SeeAnswer::Search { .. }
            | crate::SeeAnswer::Landing(_)
            | crate::SeeAnswer::LandingRule { .. }
            | crate::SeeAnswer::Gates(_)
            | crate::SeeAnswer::Areas(_)
            | crate::SeeAnswer::Proposal(_)
            | crate::SeeAnswer::Unknown => true,
        },
        crate::HostDelivery::Ways { answer, .. } => match answer {
            // Stock files are bounded by the gallery and charter file format;
            // only the rendered page, not the whole answer, goes to the run.
            crate::WaysAnswer::Ways(_) | crate::WaysAnswer::Copy { .. } | crate::WaysAnswer::Take(_) => true,
            crate::WaysAnswer::Refused(words) => length_within(Some(words.len()), limits.transcript_bytes),
        },
        crate::HostDelivery::Render { name, tool, answer, .. } => {
            !name.is_empty()
                && length_within(name.len().checked_add(tool.len()), limits.transcript_bytes)
                && bytes_within(crate::store::call_answer_bytes(answer), limits.transcript_bytes)
        }
        crate::HostDelivery::Answer { name, call, .. } => {
            !name.is_empty()
                && bytes_within(
                    match call.owned_bytes() {
                        Some(bytes) => bytes.checked_add(skein_lib::len_u64(name.len())),
                        None => None,
                    },
                    limits.transcript_bytes,
                )
        }
    }
}

#[must_use]
pub fn length_within(bytes: Option<usize>, limit: u32) -> bool {
    match bytes {
        Some(bytes) => bytes <= skein_lib::usize_of(limit),
        None => false,
    }
}

fn bytes_within(bytes: Option<u64>, limit: u32) -> bool {
    match bytes {
        Some(bytes) => bytes <= u64::from(limit),
        None => false,
    }
}

fn answered_within(assignment: &crate::Assignment, limits: &Limits) -> bool {
    let mut previous = None;
    for row in &assignment.answered {
        let key = row.key;
        if key.task != assignment.task
            || key.attempt == 0
            || key.attempt >= assignment.attempt
            || key.completion == 0
            || match previous {
                Some(old) => key <= old,
                None => false,
            }
        {
            return false;
        }
        previous = Some(key);
    }
    let mut serial = 0;
    for jig_domain_core::Settled { key, call } in &assignment.settled {
        if key.task != assignment.task
            || key.attempt == 0
            || key.attempt >= assignment.attempt
            || key.completion == 0
            || call.serial <= serial
            || call.tool.is_empty()
            || !bytes_within(call.owned_bytes(), limits.transcript_bytes)
        {
            return false;
        }
        serial = call.serial;
    }
    for row in &assignment.answered {
        if !bytes_within(crate::store::call_answer_bytes(&row.answer), limits.transcript_bytes)
            || match &row.settled {
                Some(call) => !bytes_within(call.owned_bytes(), limits.transcript_bytes),
                None => false,
            }
        {
            return false;
        }
    }
    true
}
