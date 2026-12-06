//! The admitted step and ordered journal release (jig's domain/root.md, 3).

use crate::boundary::{Event, Fact, Read, Released, Request, Work};
use crate::limits::{Limits, backlog, core_limits, environment_core, run_policy_bound, valid};
use crate::route::{forge_route, policy_translate, route_engine_requests, route_into, step_routed};
use crate::store_route::request_load;
use crate::translate::{Config, RootConfig, environment_forge, forge_declaration};
use crate::{CallKey, Decision, Delivery, Journal, JournalOutput as Output, Range, Write, loads};
use alloc::boxed::Box;
use jig_domain_contract::{StartProblem, Up, requests};
use jig_domain_core::Timer;
use jig_domain_core::engine::{self, Admit, Engine, application::FundingPeriod};
use jig_domain_core::settings::{CatalogueModel, Setting, catalogue};
use jig_domain_core::start::{Failure, Linked};
use jig_domain_core_vocabulary::authority;
use jig_domain_core_vocabulary::people;
use jig_domain_core_vocabulary::tasks;
use skein_forge::api::{Commit, Repository};
use skein_lib::{Duration, Env, List, Lru, Map, Queue, ReplyTo, Slab, Time, Token, Wall};
use temper_engine_domain_calendar as calendar;
use temper_engine_domain_forge as forge;
use temper_engine_domain_procedures::worker_link::RunDiagnostics;
use temper_engine_domain_reporting::briefs::planning::BriefConnector;
use temper_engine_domain_views::copy_changes::{KEPT_WALKS, Walked};

/// Time for a copy chat to judge before its person sees the question (domain/copies/following.md, 5).
const CHAT_QUESTION_HOLD: Duration = Duration::from_secs(10 * 60);

/// Why a start stopped before decisions opened (temper/docs/design/domain/root-restart.md, 1.1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum StartStop {
    /// jig's start refused a fit at this phase (jig/docs/design/domain/engine/restart.md).
    Core { phase: Option<jig_domain_core::start::Phase>, failure: Failure },
    /// A restored charter does not fit (temper/docs/design/domain/agent/room.md, 4.1).
    Room(crate::room::Refusal),
    /// A startup page could not be read.
    Load(loads::RestoreFailure),
    /// A stored change is missing one part.
    ForgeRow(forge::Key),
    /// The forge's restored records do not fit its limits.
    ForgeFit { phase: Option<jig_domain_core::start::Phase>, failure: forge::RestoreFit },
    /// Converting the branch would drop unsettled entries.
    BranchWrites(forge::Name, usize),
    /// A restored forge record links to a target the start does not hold.
    ForgeLink { phase: Option<jig_domain_core::start::Phase>, link: forge::MissingLink },
    /// The deployment's namespace binding was refused.
    Binding,
    /// A current stored setting names a retired value or number.
    Setting(forge::settings::SettingKey),
}

/// Core, forge, journal and bounded child-requested continuation bindings.
/// The core owns policy and current proofs; the forge owns connector payloads
/// and timer decisions. Every outbound envelope passes through the journal
/// (jig's domain/root.md, sections 2–4).
#[derive(PartialEq, Eq, Hash, Debug)]
pub(crate) struct AdoptionRestore {
    pub request: Token,
    pub previous: Option<forge::Repository>,
    pub permission_roles: Box<[jig_domain_contract::ops::party::PermissionRole]>,
}

#[derive(Hash, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the journal door, header, pending switch and opened milestone are independent"
)]
pub struct Domain {
    /// Keep the measured table out of line so moving the root carries only its handle.
    pub(crate) host_part: Box<crate::room::HostPart>,
    pub(crate) stock_model_limits: crate::room::ModelLimits,
    revision: u64,
    held_bytes: u64,
    status: crate::engine::Status,
    pub(crate) settings_head: u32,
    pub(crate) settings_brought: jig_domain_core_vocabulary::settings::Brought,
    pub(crate) area_tasks: Map<u64, u32>,
    pub(crate) work_settings: crate::route::work_settings::WorkSettings,
    pub(crate) limit_revision: Option<u32>,
    pub(crate) settings_kept: Box<[Setting]>,
    pub(crate) settings_unnamed: Box<[Setting]>,
    pub(crate) caught_up: skein_lib::Set<u16>,
    pub(crate) catalogue: Box<[CatalogueModel]>,
    pub(crate) models: Box<[jig_domain_core::Model]>,
    pub(crate) funding_periods: Map<u32, FundingPeriod>,
    pub(crate) period_spend: Map<u32, u64>,
    /// Retired M1 reset marker; readiness never reads it. Keeping the marker
    /// needs no clock pair beside the retained restore failure.
    pub(crate) settled: Option<()>,
    pub(crate) settling: crate::settling::Phase,
    // The engine stays in settling mode after the forge finishes its settle.
    pub(crate) engine_settling: bool,
    pub(crate) stopping: bool,
    #[cfg(test)]
    pub(crate) empty_resumes: u32,
    #[cfg(test)]
    pub(crate) start_phases: Queue<jig_domain_core::start::Phase>,
    pub(crate) limits: Limits,
    /// Step/fire scratch, empty between calls.
    scratch: Queue<Request>,
    pub(crate) config: RootConfig,
    /// Keep the core's state out of line when the root moves.
    pub(crate) engine: Box<Engine>,
    pub(crate) calendar: calendar::Calendar,
    pub(crate) trials: temper_engine_domain_trials::Trials,
    pub(crate) trial_waits: Map<u64, jig_domain_core::documents::TaskRunWait>,
    pub(crate) parts: temper_engine_domain_views::parts::Memory,
    pub(crate) page_tasks: crate::route::page_reads::Tasks,
    pub(crate) journal: Journal,
    pub(crate) journal_stop: Option<crate::JournalStop>,
    /// Store credit: sent and cumulatively answered commit numbers.
    pub(crate) sent_commit: u64,
    pub(crate) durable_commit: u64,
    pub(crate) stop_pending: bool,
    pub(crate) door_pass: bool,
    pub(crate) catalogue_pending: bool,
    pending_now: u32,
    pub(crate) door_count: u32,
    pub(crate) startup_range: Option<Range>,
    pub(crate) start_page: Option<loads::Kind>,
    pub(crate) start_walk: loads::start::Walk,
    pub(crate) start_load: Option<Token>,
    pub(crate) start_missing: Queue<(jig_domain_core::Key, jig_domain_core::Key)>,
    pub(crate) start_phase: Option<jig_domain_core::start::Phase>,
    pub(crate) start_wall: Option<Wall>,
    pub(crate) start_report: Option<forge::Report>,
    pub(crate) start_stop: Option<StartStop>,
    pub(crate) opened: bool,
    pub(crate) start_pending: bool,
    pub(crate) convert_branch_writes: bool,
    pub(crate) restore_live: Option<skein_lib::Set<u64>>,
    pub(crate) sole_owner: Option<u64>,
    pub(crate) rehearsal: Option<bool>,
    pub(crate) core_header_loaded: bool,
    pub(crate) restored_commits: Option<u64>,
    pub(crate) brief_connectors: Map<Token, BriefConnector>,
    pub(crate) brief_document_titles: Map<u64, Box<[Box<[u8]>]>>,
    pub(crate) run_workspaces: Map<(u64, Token), forge_route::WorkspacePlan>,
    pub(crate) waiting_workspaces: Map<u64, Box<jig_domain_contract::parts::Preparation>>,
    pub(crate) worker_admissions: Map<Token, crate::link::Worker>,
    pub(crate) claimed_runs: Map<u64, crate::link::Run>,
    pub(crate) reported_checks: Map<(u64, u64), Map<u64, u64>>,
    pub(crate) job_workspaces: Map<u64, crate::boundary::JobWorkspace>,
    pub(crate) push_claims: temper_engine_domain_procedures::workspace_claims::Claims,
    pub(crate) forge: forge::Domain,
    pub(crate) forge_limit_holds: temper_engine_domain_procedures::limit_holds::Holds,
    pub(crate) landing: temper_engine_domain_procedures::landing::Flights,
    pub(crate) application: Option<(Token, crate::Application)>,
    pub(crate) handed_made: Map<u64, crate::route::land_offer::Handed>,
    pub(crate) moving_work: Option<(u64, Token)>,
    pub(crate) kinds: Box<[crate::KindValue]>,
    pub(crate) settings_parts: Map<u64, crate::route::settings_parts::Held>,
    pub(crate) settings_restarted: skein_lib::Set<(u64, u64)>,
    pub(crate) kinds_stock: Option<Box<[forge::settings::Stock]>>,
    pub(crate) milestone_caller: Option<crate::route::land_offer::milestone::Caller>,
    pub(crate) milestone_restores: Queue<(u64, u32)>,
    pub(crate) milestone_replies: skein_lib::Set<Token>,
    pub(crate) application_carried: Option<jig_domain_core::Carried>,
    pub(crate) application_playground: Option<crate::route::playground::Context>,
    pub(crate) tours: crate::route::playground::tours::Tours,
    pub(crate) playground_history: Option<crate::route::playground::History>,
    pub(crate) playground_arrival_read: Option<crate::route::playground::arrival::Flight>,
    pub(crate) playground_calls: temper_engine_domain_settings::playground::Calls,
    pub(crate) history_reads: Map<u64, (ReplyTo, u64, forge::history::Query)>,
    pub(crate) next_history_read: u64,
    pub(crate) revision_reads: Map<Token, (Token, crate::ForgeRead)>,
    pub(crate) public_setting_revision: Option<u32>,
    pub(crate) decided_reads: Map<Token, crate::decided::Pending>,
    pub(crate) file_uploads: Map<Token, crate::route::sent_files::Pending>,
    pub(crate) copy_reads: Map<Token, crate::route::copy_read::Pending>,
    pub(crate) task_forge_admitting: Map<Token, crate::route::documents_read::Admission>,
    pub(crate) publishing: crate::route::publication::Flights,
    pub(crate) task_forge_reading: Map<Token, crate::route::documents_read::Reading>,
    pub(crate) copy_walks: Lru<(Repository, Commit, Commit), Walked>,
    pub(crate) copy_ways_waiting: crate::route::ways::copy_ways::Waiting,
    pub(crate) approval_signers: Map<u32, List<u64>>,
    pub(crate) ways_drawn: skein_lib::Set<u32>,
    pub(crate) view_reads: temper_engine_domain_reporting::way_pages::Views,
    pub(crate) playground_chat_grace: Option<Duration>,
    pub(crate) playground_policy: Option<u32>,
    pub(crate) next_application_owner: u64,
    pub(crate) follow_tool_calls: u64,
    pub(crate) checkpoints: crate::route::checkpoints::State,
    pub(crate) try_answers: Map<Token, (crate::TryAnswer, Time, Wall)>,
    pub(crate) adoption_restore: Map<Token, AdoptionRestore>,
    pub(crate) making_replies: Map<Token, forge::MakingKey>,
    pub(crate) forge_subscribing: Map<Token, forge::Subscriber>,
    next_subscription_request: u64,
    pub(crate) forge_reading: Map<Token, (ReplyTo, CallKey, Repository, Option<Commit>)>,
    pub(crate) catch_up: temper_engine_domain_procedures::catch_up::Flights,
    pub(crate) flake_trials: crate::route::flake_trials::Flights,
    pub(crate) status_reading: temper_engine_domain_procedures::status::Reads,
    pub(crate) forge_left: Map<(u64, u64), Box<[forge::Pushed]>>,
    pub(crate) forge_effects: temper_engine_domain_procedures::effects::Flights,
    pub(crate) next_effect_request: u64,
    pub(crate) next_effect_owner: u64,
    pub(crate) next_entry_request: u64,
    pub(crate) entry_review_owed: bool,
    pub(crate) follow_steps: temper_engine_domain_procedures::follow::Flights,
    pub(crate) closer_reports: temper_engine_domain_procedures::goal_report::Reports,
    pub(crate) closer_steps: temper_engine_domain_procedures::closer::Flights,
    pub(crate) forge_delegating: Map<(u64, u64), forge_route::ChangeStep>,
    pub(crate) loads: loads::Loads,
    pub(crate) parts_names: temper_engine_domain_boundary::routing::PartNames,
    next_seed_request: u64,
    pub(crate) assignment_parts: Map<u64, crate::boundary::AssignmentParts>,
    pub(crate) answer_parts: Map<Token, crate::link::AnswerPart>,
    /// Loads of durable rows outside the working set: a run's preparation
    /// (transcript, dependencies, inputs) and historical queries.
    pub(crate) archive_reads: Slab<Option<Read>>,
    /// Ended tasks wait for archive and load room, in the core's read-flight bound (domain/root.md, 7).
    /// Read loads' answers that waited for journal room (jig's `domain/root.md`, 3).
    pub(crate) store_answers: Queue<Event>,
    pub(crate) host_calls: temper_engine_domain_reporting::calls::Calls,
    pub(crate) work: Queue<Work>,
    #[cfg(test)]
    pub(crate) fixture_tasks: Slab<Option<jig_domain_tasks::Event>>,
    pub(crate) openings: Queue<crate::WorkerOpening>,
    pub(crate) facts: Queue<Fact>,
    pub(crate) startup_warnings: Queue<Box<[u8]>>,
    pub(crate) run_diagnostics: RunDiagnostics,
    pub(crate) facts_lost: u64,
}

impl Domain {
    /// Supply the shell's start fact before the first input (domain/landing-settings.md, 1.3).
    pub fn hold_landings(&mut self, held: bool) {
        self.forge.hold_landings(held);
    }
    /// Whether this child's contract pushes for its change (testing/engine-checks.md, 2.2).
    #[must_use]
    pub fn inspection_pushing_child(&self, child: u64) -> bool {
        temper_engine_domain_procedures::delegates::change_pushing_child(
            &self.forge,
            self.config.forge_connector,
            child,
        )
    }

    #[must_use]
    pub fn landing_way(&self, project: u32) -> temper_engine_domain_forge_change::Way {
        self.forge.landing_way(project)
    }

    /// The gates taken at the start, for the forge world's referee.
    #[must_use]
    pub fn inspection_repository_gates(&self, project: u32, repository: Repository) -> Option<&forge::RepositoryGates> {
        self.forge.repository_gates(project, repository)
    }

    /// The phase the start is in, none before the start and once decisions open.
    #[must_use]
    pub fn start_phase(&self) -> Option<jig_domain_core::start::Phase> {
        self.start_phase
    }

    /// First unmade core run-proof link before startup can open.
    #[must_use]
    #[expect(clippy::wildcard_enum_match_arm, reason = "only a run-proof refusal is reported here")]
    pub fn core_missing_proof_link(&self) -> Option<(jig_domain_core::Key, jig_domain_core::Key)> {
        match self.start_stop.as_ref()? {
            StartStop::Core {
                failure:
                    Failure::Link {
                        record,
                        linked:
                            Linked::Record(linked @ jig_domain_core::Key::Core(jig_domain_core::CoreKey::RunProof(_))),
                    },
                ..
            } => Some((record.clone(), linked.clone())),
            _ => None,
        }
    }

    /// First task's charter absent from its held settings at startup.
    #[must_use]
    #[expect(clippy::wildcard_enum_match_arm, reason = "only a charter-link refusal is reported here")]
    pub fn core_missing_charter_link(&self) -> Option<(jig_domain_core::Key, u32, u32)> {
        match self.start_stop.as_ref()? {
            StartStop::Core {
                failure: Failure::Link { record, linked: Linked::Charter { charter, revision } },
                ..
            } => Some((record.clone(), *charter, *revision)),
            _ => None,
        }
    }

    /// The start's stop, kept until the service reports it.
    #[must_use]
    pub fn start_stop(&self) -> Option<StartStop> {
        self.start_stop.clone()
    }

    /// Transcript and turn bytes at the root's decision boundary (domain/root.md, 4.1).
    /// The root adds its live charge to the engine's last status, which includes
    /// the allowance for preparations awaiting store answers.
    #[must_use]
    pub fn held_bytes(&self) -> u64 {
        self.held_with(self.status.transcript_bytes)
    }

    pub(crate) fn refresh_status(&mut self, env: &Env<Limits>) {
        self.status = crate::engine::status(&mut self.engine, env);
    }

    pub(crate) fn held_with(&self, transcript_bytes: u64) -> u64 {
        self.held_bytes.checked_add(transcript_bytes).expect("held transcript and turn bytes fit u64")
    }

    pub(crate) fn subscription_request(&mut self) -> Token {
        let request = Token::new(self.next_subscription_request);
        self.next_subscription_request =
            self.next_subscription_request.checked_add(1).expect("subscription request room");
        request
    }

    pub(crate) fn fresh_part(&mut self) -> Token {
        self.parts_names.fresh()
    }

    pub(crate) fn fresh_seed_request(&mut self) -> Token {
        let request = Token::new(self.next_seed_request);
        self.next_seed_request = self.next_seed_request.checked_add(1).expect("root seed request token room");
        request
    }

    pub(crate) fn hold_bytes(&mut self, bytes: u64) {
        self.held_bytes = self.held_bytes.checked_add(bytes).expect("root transcript and turn bytes fit u64");
    }

    pub(crate) fn release_bytes(&mut self, bytes: u64, released: &str) {
        self.held_bytes = self.held_bytes.checked_sub(bytes).expect(released);
    }

    /// Deployment models in the order settings authority and model choices use.
    #[must_use]
    pub fn models(&self) -> &[jig_domain_core::Model] {
        &self.models
    }

    /// The task project's readable repositories, as its inventory names them;
    /// empty for a task with no project (temper/docs/design/domain/agent/agents.md, 1, and temper/docs/design/domain/agent/ask-temper.md, 2).
    #[must_use]
    pub fn repository_identities(&self, task: u64, attempt: u64) -> Box<[crate::RepositoryIdentity]> {
        let Some(run) = self.claimed_run(task, attempt) else { return Box::new([]) };
        temper_engine_domain_see::forge::repositories(&self.forge, run.project)
    }

    pub(crate) fn claimed_run(&self, task: u64, attempt: u64) -> Option<&crate::link::Run> {
        let facts = self.claimed_runs.get(&task)?;
        if facts.attempt == attempt { Some(facts) } else { None }
    }

    /// Whole current model settings (jig/docs/design/domain/engine/settings-catalogue.md, 1).
    #[must_use]
    pub fn catalogue(&self) -> Box<[CatalogueModel]> {
        self.catalogue.clone()
    }

    /// The reply bound of the agent running `key`'s attempt
    /// (temper/docs/design/domain/routing.md, 2): the one its worker's hello
    /// names, else the local agent's; `None` where neither names one.
    #[must_use]
    pub fn reply_bound(&self, key: CallKey) -> Option<u32> {
        if let Some(flight) = self.host_calls.rendering_for(key) {
            return flight.reply_bound;
        }
        if let Some(run) = self.claimed_run(key.task, key.attempt)
            && let Some(channel) = run.channel
        {
            return self.attempt_reply_bound(channel);
        }
        self.limits.host_reply_bytes
    }

    /// The receiving agent's configured reply bound, available before decoding its call.
    #[must_use]
    pub fn attempt_reply_bound(&self, channel: Token) -> Option<u32> {
        let reply_bound = match self.worker_admissions.get(&channel) {
            Some(worker) => worker.reply_bound,
            None => None,
        };
        reply_bound.or(self.limits.host_reply_bytes)
    }

    /// The bound taken with this exact reply's render flight.
    #[must_use]
    pub fn render_reply_bound(&self, right: Token) -> Option<u32> {
        self.host_calls.render(&right)?.reply_bound
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub const fn forge(&self) -> &temper_engine_domain_forge::Domain {
        &self.forge
    }

    /// The engine for worlds using Jig's test-only access between iterations.
    #[doc(hidden)]
    #[must_use]
    pub const fn test_engine(&self) -> &Engine {
        &self.engine
    }

    /// The arrival observer's ready-to-observe bindings, exposed to the domain world's assertions.
    #[doc(hidden)]
    #[must_use]
    pub fn test_playground_receipt(&self, name: &[u8]) -> Option<u64> {
        crate::route::playground::arriving(self)?.task(name)
    }

    /// The typed chat receipt which claimed this tour in a domain world.
    #[doc(hidden)]
    #[must_use]
    pub fn test_playground_tour_chat(&self, name: &[u8]) -> Option<u64> {
        self.tours.kept.bound_chat(&self.forge, name)
    }

    /// Deliver the observer's ready receipt in a domain world without an observer.
    #[doc(hidden)]
    pub fn test_playground_arrived(&mut self, request: Token) {
        crate::route::playground::arrived(self, request);
    }

    /// The batch's composed tree for the worlds' checks, without starting a write.
    #[doc(hidden)]
    /// # Errors
    /// The project has no home or the home's tree is unread.
    pub fn test_compose_ways_batch(
        &mut self,
        env: &Env<Limits>,
        batch: crate::WaysBatchRead,
    ) -> Result<temper_engine_domain_reporting::way_pages::batch::Composed, crate::WaysBatchAnswer> {
        crate::route::ways::batch::compose(self, env, batch)
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub fn inspection_forge_call_attempt(&self, owner: Token, task: u64) -> Option<u64> {
        match self.forge_effects.get(&owner)? {
            forge_route::EffectFlight::Call { key, .. } if key.task == task => Some(key.attempt),
            forge_route::EffectFlight::Call { .. }
            | forge_route::EffectFlight::Projection { .. }
            | forge_route::EffectFlight::Landing { .. }
            | forge_route::EffectFlight::Tier { .. }
            | forge_route::EffectFlight::Procedure { .. } => None,
        }
    }

    /// The run channel admitted at this worker's configured position.
    #[must_use]
    pub fn worker_channel(&self, position: u32) -> Option<Token> {
        for (&channel, worker) in &self.worker_admissions {
            if worker.position == position {
                return Some(channel);
            }
        }
        None
    }

    /// Tasks whose prepared assignment has not yet been handed to a worker.
    #[must_use]
    pub fn pending_assignments(&self) -> List<u64> {
        let mut tasks = List::with_capacity(self.assignment_parts.len());
        for (task, _) in &self.assignment_parts {
            tasks.push(*task).expect("one task per assignment");
        }
        tasks
    }

    /// Last store commit confirmed durable, restored with the deployment.
    #[must_use]
    pub const fn commit_position(&self) -> u64 {
        self.durable_commit
    }

    /// Retained live conversation source, without copying provisional text or calls.
    /// A new attempt and every retained source change have distinct positions.
    #[must_use]
    pub fn live_text_revision(&mut self, env: &Env<Limits>, party: u64, task: u64) -> Option<(u64, u64)> {
        use jig_domain_core::engine::{Peer, application::Out, party::In};
        use jig_domain_core::reads::{Answer, Read, Reader};
        if !self.ready() {
            return None;
        }
        let token = Token::new(0);
        let reader = Reader::Application { reply: ReplyTo::new(token), party };
        let input = jig_domain_core::Event::Party(In::Read { reader, read: Read::RunText { task } });
        let mut out = crate::engine::step(&mut self.engine, env, input);
        let Some(engine::Request::Held(Peer::Application(Out::Read { reply, answer, .. }))) = out.pop() else {
            unreachable!("live text positions read no store and do not advance work")
        };
        assert!(reply == ReplyTo::new(token) && out.is_empty(), "one terminal for the in-process read");
        if let Answer::RunText(position) = *answer { position } else { None }
    }

    /// Conservative mutation revision, including refused inputs, empty probes,
    /// observation drains and reclamation. Nested public calls may bump twice.
    /// Owners checkpoint it only after their release and reclaim pass settles.
    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    pub(crate) fn changed(&mut self) {
        self.revision = self.revision.checked_add(1).expect("root revision space");
    }

    /// Wake deployment-row subscribers after volatile routing diagnostics change.
    pub fn mark_forges(&mut self) {
        self.changed();
        let mut subjects = List::with_capacity(1);
        subjects.push(Token::new(0)).expect("one forges subject");
        crate::route::forge_up(self, Up::Requests(requests::Up::Marked { subjects }));
    }

    /// Routing capacities are fixed before the first input and priced by the service.
    pub fn connection_limits(&mut self, forges: u32, installations: u32) {
        self.changed();
        self.settled = None;
        self.forge.connection_limits(forges, installations);
    }
    /// The routing's latest connection information; no connection state is restored.
    #[must_use]
    pub fn forge_connection(&self, forge: u16) -> forge::Connection {
        self.forge.connection(forge)
    }
    /// The kept forge's public addresses and setup choice, whatever its state.
    #[must_use]
    pub fn forge_record(&self, forge: u16) -> Option<&forge::ForgeRecord> {
        self.forge.record(forge)
    }
    /// The current deployment document, including volatile setup progress.
    #[must_use]
    pub fn forges(&self) -> forge::Forges {
        self.forge.forges()
    }

    /// The connector's current home for a project.
    #[must_use]
    pub fn project_home(&self, project: u32) -> Option<&forge::Repository> {
        self.forge.home(project)
    }

    /// The connector's retained method revision for a project.
    #[must_use]
    pub fn project_temper_revision(&self, project: u32) -> Option<&forge::DotTemperRevision> {
        self.forge.temper_revision(project)
    }
    /// The restored settings head; service admission keeps this revision with its lists.
    #[must_use]
    pub fn settings_revision(&self) -> u32 {
        self.settings_head
    }

    /// The deployment's current welcome (protocol/configuration/settings-kinds.md, 1).
    #[must_use]
    pub fn welcome(&self) -> bool {
        self.forge.welcome()
    }
    /// The playground row as the service reads it (temper/docs/design/protocol/setup/playground.md).
    #[must_use]
    pub fn playground(&self) -> Option<&forge::Playground> {
        self.forge.playground()
    }
    /// The playground invalidation carried on Forges (client/forge/family.md, 7.1).
    #[must_use]
    pub const fn playground_revision(&self) -> u32 {
        self.tours.kept.revision()
    }
    /// The composition's typed playground settings (protocol/setup/playground.md, 2).
    #[must_use]
    pub fn playground_config(&self) -> Option<&forge::PlaygroundConfig> {
        self.forge.playground_config()
    }
    /// Whether the connector has ended the forge at removal's decision.
    #[must_use]
    pub fn forge_ended(&self, forge: u16) -> bool {
        self.forge.forge_ended(forge)
    }
    /// The connector's kept repository-making row.
    #[must_use]
    pub fn making(&self, key: &forge::MakingKey) -> Option<&forge::RepositoryMaking> {
        self.forge.making(key)
    }
    /// The oldest waiting repository-making row on the forge.
    #[must_use]
    pub fn next_making(&self, forge: u16) -> Option<&forge::RepositoryMaking> {
        self.forge.next_making(forge)
    }
    /// A made repository whose adoption has no act in flight.
    #[must_use]
    pub fn making_due(&self, forge: u16) -> Option<forge::MakingKey> {
        self.forge.making_due(forge)
    }
    /// Restored provider ids for the setup host's start-time reconcile.
    #[must_use]
    pub fn adopted_ids(&self, forge: u16) -> Box<[u64]> {
        self.forge.adopted_ids(forge)
    }
    #[must_use]
    pub fn forge_installation(&self, forge: u16, installation: u64) -> Option<&forge::Installation> {
        self.forge.installation(forge, installation)
    }

    /// This start upgrades a store from before branch write records (domain/forge/writes.md, 7).
    pub fn convert_branch_writes_at_link(&mut self) {
        assert!(self.start_wall.is_none(), "branch write conversion set before restart");
        self.convert_branch_writes = true;
    }

    /// Restore as at a start, ending at the opening (domain/root-restart.md, 1.1).
    pub fn rehearse(&mut self) {
        assert!(self.start_wall.is_none(), "rehearsal set before restart");
        self.rehearsal = Some(false);
    }
    /// The rehearsal opened, with the connector's catching up begun.
    #[must_use]
    pub fn rehearsed(&self) -> bool {
        self.rehearsal == Some(true)
    }

    /// Allocate the root and fixed child room from shell-supplied configuration and validated
    /// cross-child limits. Checks bounded authority/bootstrap configuration; issues no request.
    /// Startup pages/account setup begin only on `Event::Restart`.
    /// # Errors
    /// The engine refuses its worker membership or connector declarations.
    #[expect(clippy::too_many_lines, reason = "the root allocates every child and bounded handoff table together")]
    pub fn new(mut config: Config, limits: &Limits) -> Result<Domain, StartProblem> {
        assert!(valid(limits), "root limits are valid");
        assert!(
            config.core.settings.deployment_provider != 0,
            "deployment service provider differs from forge sign-in provider 0"
        );
        assert!(config.core.connectors.len() == 1, "the forge is the deployment's one connector");
        let forge_connector = *config.core.connectors.first().expect("one connector");
        for charter in &config.core.defaults.charters {
            assert!(
                match run_policy_bound(&charter.policy, limits) {
                    Some(bytes) => bytes <= u64::from(limits.journal.run_bytes),
                    None => false,
                },
                "each charter's run policy fits the assignment bound: charter {} needs {:?}, bound {}",
                charter.number,
                run_policy_bound(&charter.policy, limits),
                limits.journal.run_bytes
            );
        }
        assert!(
            config.core.settings.resume_bytes > 0
                && config.core.settings.resume_bytes <= limits.journal.transcript_bytes,
            "configured task transcript bound fits the root's owned-byte limit"
        );
        assert!(
            limits.forge.judge_projects >= limits.authority.projects
                && limits.forge.judge_criteria >= limits.authority.requirements,
            "forge judge table covers authority policy bounds"
        );
        assert!(
            config.core.seed_projects.len() <= usize::try_from(limits.authority.projects).expect("project bound"),
            "permission policy project bound"
        );
        for project in &config.core.seed_projects {
            let mappings = &project.policy.permissions;
            let count = skein_lib::len_u64(mappings.len());
            let unit = u64::try_from(size_of::<people::PermissionRole>()).expect("type size fits u64");
            assert!(
                match count.checked_mul(unit) {
                    Some(bytes) => bytes <= u64::from(limits.journal.transcript_bytes),
                    None => false,
                },
                "permission policy bound"
            );
        }
        for owner in &config.core.owners {
            if owner.project == people::DEPLOYMENT {
                continue;
            }
            assert!(
                seed_policy(&config.core.seed_projects, owner.project).is_some(),
                "bootstrap owner names configured policy"
            );
            assert!(
                match seed_policy(&config.core.seed_projects, owner.project).expect("known policy").escalation_role {
                    Some(role) => role <= 3,
                    None => false,
                },
                "current root requires final escalation role"
            );
        }
        let mut forge_config = core::mem::replace(
            &mut config.forge,
            temper_engine_domain_forge::Config { push: None, namespace: Box::new([]), writers: Box::new([]) },
        );
        forge_config.namespace = Box::from(config.core.deployment);
        let mut forge = forge::Domain::new(
            &crate::translate::forge_limits(limits),
            config.core.seed,
            forge_config,
            &config.identities,
            &config.forges,
            config.under_box,
        )
        .expect("valid forge configuration");
        if let Some(machine) = config.machine.take() {
            forge.set_machine(machine);
        }
        let playground_policy = match config.core.defaults.policies.first() {
            Some((number, _)) => Some(*number),
            None => None,
        };
        forge.configure_playground(config.playground.take());
        assert!(
            add_configured_requirements(
                &mut config.core.defaults.rules,
                &policy_translate::standing_requirements(forge_connector),
                &limits.authority,
            ),
            "standing landing requirements fit authority configuration"
        );
        forge.hold_landings(config.landing_held);
        let mut declares_forge_kinds = false;
        for kind in &config.core.kinds {
            declares_forge_kinds |= kind.connector == forge_connector;
        }
        let stock = config.kinds_stock;
        let kinds_stock = if declares_forge_kinds {
            Some(stock)
        } else {
            forge.give_settings_defaults(stock);
            None
        };
        let mut prepare_kind = None;
        let mut merge_kind = None;
        let mut close_kind = None;
        let mut head_kind = None;
        let mut write_kind = None;
        let mut publish_kind = None;
        let mut finish_kind = None;
        let mut trial_kind = None;
        for bound in &config.core.jobs {
            if bound.kind.0 == forge::PREPARE_KIND {
                prepare_kind = Some(*bound);
            }
            if bound.kind.0 == forge::CLOSE_KIND {
                close_kind = Some(jig_domain_link::JobBound {
                    result: temper_protocol_worker_wire::CLOSE_RESULT_BYTES,
                    ..*bound
                });
            }
            if bound.kind.0 == forge::TRIAL_KIND {
                trial_kind = Some(*bound);
            }
            if bound.kind.0 == forge::FINISH_KIND {
                finish_kind = Some(*bound);
            }
            if bound.kind.0 == forge::HEAD_KIND {
                head_kind = Some(*bound);
            }
            if bound.kind.0 == forge::PUBLISH_WAYS_KIND {
                publish_kind = Some(*bound);
            }
            if bound.kind.0 == forge::WRITE_KIND {
                write_kind = Some(*bound);
            }
            if bound.kind.0 == forge::MERGE_KIND {
                merge_kind = Some(*bound);
            }
        }
        if let Some(bound) = merge_kind {
            forge.merge_kind(bound.spec, bound.result);
        }
        if let Some(bound) = close_kind {
            forge.close_kind(bound.spec, bound.result);
        }
        let root_config = RootConfig {
            prepare_capacity: (limits.tasks.spec_bytes, limits.tasks.result_bytes),
            turn_capacity: turn_capacity(limits),
            prepare_kind,
            merge_kind,
            close_kind,
            finish_kind,
            trial_kind,
            head_kind,
            write_kind,
            publish_kind,
            forge_connector,
            deployment_id: config.core.deployment,
            tool_families: config.core.settings.tools,
        };
        config.core.kept_starts = Box::new([
            tasks::KeptStart { connector: forge_connector, code: forge_route::CHANGE_CODE },
            tasks::KeptStart { connector: forge_connector, code: forge_route::GOAL_CLOSER_CODE },
        ]);
        let chat = crate::room::COPY_CHAT_CHARTER;
        for charter in &config.core.defaults.charters {
            if charter.number == chat && charter.name.as_deref() == Some(b"chat") {
                config.core.charter_capabilities =
                    Some(jig_domain_core::settings::CharterCapabilities { target: chat, source: 2 });
                config.core.question_holds =
                    Box::new([jig_domain_core_vocabulary::QuestionHold { charter: chat, bound: CHAT_QUESTION_HOLD }]);
                break;
            }
        }
        let declarations = [forge_declaration(forge_connector, limits.forge.tasks)];
        // temper/docs/design/domain/agent/agents.md, 2: the person answers in their inbox.
        config.core.person_answers = true;
        config.core.budgets = jig_domain_core::settings::Budgets::Off;
        config.core.charter_admission = Some(crate::room::engine_terms(&config.host_part));
        let model_catalogue = if config.core.defaults.models.is_empty() {
            catalogue::defaults(&config.core.settings)
        } else {
            ordered_catalogue(&config.core.defaults.models)
        };
        let models = catalogue::rows(&model_catalogue);
        let connectors = u32::try_from(config.core.connectors.len()).expect("bounded connectors");
        let work_settings = crate::route::work_settings::WorkSettings::new(&config.core.defaults);
        let configured = jig_domain_core_vocabulary::settings::preview::PreviewValues::configured_charters(
            &config.core.defaults.charters,
            &model_catalogue,
            config.core.charter_capabilities,
        );
        let mut engine = Engine::new(config.core, &declarations, &core_limits(limits))?;
        let status = crate::engine::status(&mut engine, &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: *limits });
        forge.give_deployment_charters(crate::deployment_charters::snapshot_preview(
            configured.preview(),
            forge.charters().review,
            &core_limits(limits),
            &config.host_part,
            &[],
        ));
        Ok(Domain {
            rehearsal: None,
            host_part: Box::new(config.host_part),
            stock_model_limits: crate::room::ModelLimits {
                alternatives: limits.settings.alternatives,
                run_bytes: limits.journal.run_bytes,
            },
            revision: 0,
            held_bytes: 0,
            status,
            settings_head: 0,
            settings_brought: jig_domain_core_vocabulary::settings::Brought::default(),
            area_tasks: Map::uncapped(),
            work_settings,
            limit_revision: None,
            settings_kept: Box::default(),
            settings_unnamed: Box::default(),
            caught_up: skein_lib::Set::with_capacity(connectors),
            catalogue: model_catalogue,
            models,
            funding_periods: Map::with_capacity(limits.people.projects),
            period_spend: Map::with_capacity(limits.people.projects),
            calendar: calendar::Calendar::new(
                &calendar::Limits { projects: limits.authority.projects },
                config.period_span,
            ),
            scratch: Queue::uncapped(),
            settled: None,
            settling: crate::settling::Phase::Running,
            engine_settling: false,
            stopping: false,
            #[cfg(test)]
            empty_resumes: 0,
            #[cfg(test)]
            start_phases: Queue::uncapped(),
            journal: Journal::uncapped(1, 0),
            journal_stop: None,
            sent_commit: 0,
            durable_commit: 0,
            stop_pending: false,
            door_pass: false,
            catalogue_pending: false,
            pending_now: 0,
            openings: Queue::uncapped(),
            door_count: 0,
            startup_range: None,
            start_page: None,
            start_walk: loads::start::Walk::empty(),
            start_load: None,
            start_missing: Queue::with_capacity(limits.loads.rows),
            start_phase: None,
            start_wall: None,
            start_report: None,
            start_stop: None,
            opened: false,
            start_pending: false,
            convert_branch_writes: false,
            restore_live: None,
            sole_owner: None,
            core_header_loaded: false,
            restored_commits: None,
            engine: Box::new(engine),
            brief_connectors: Map::uncapped(),
            brief_document_titles: Map::with_capacity(limits.tasks.tasks),
            run_workspaces: Map::with_capacity(limits.tasks.tasks),
            waiting_workspaces: Map::with_capacity(limits.tasks.tasks),
            worker_admissions: Map::with_capacity(limits.fleet.workers),
            claimed_runs: Map::with_capacity(limits.tasks.tasks),
            reported_checks: Map::with_capacity(limits.tasks.tasks),
            job_workspaces: Map::with_capacity(limits.tasks.tasks),
            push_claims: temper_engine_domain_procedures::workspace_claims::Claims::new(limits.tasks.tasks),
            forge,
            application: None,
            handed_made: Map::uncapped(),
            moving_work: None,
            kinds: Box::default(),
            settings_parts: Map::with_capacity(limits.tasks.tasks),
            settings_restarted: skein_lib::Set::with_capacity(limits.tasks.tasks),
            kinds_stock,
            milestone_caller: None,
            milestone_restores: Queue::uncapped(),
            milestone_replies: skein_lib::Set::with_capacity(limits.forge.adoptions),
            application_carried: None,
            application_playground: None,
            tours: crate::route::playground::tours::Tours::new(limits.loads.loads),
            playground_history: None,
            playground_arrival_read: None,
            playground_calls: temper_engine_domain_settings::playground::Calls::new(limits.forge.applications),
            history_reads: Map::with_capacity(limits.fleet.calls),
            next_history_read: 0,
            public_setting_revision: None,
            revision_reads: Map::with_capacity(limits.loads.loads),
            decided_reads: Map::with_capacity(limits.loads.loads),
            file_uploads: Map::with_capacity(limits.loads.loads),
            copy_reads: Map::with_capacity(limits.loads.loads),
            task_forge_admitting: Map::with_capacity(limits.loads.loads),
            task_forge_reading: Map::with_capacity(limits.fleet.calls),
            copy_walks: Lru::with_capacity(KEPT_WALKS),
            copy_ways_waiting: crate::route::ways::copy_ways::Waiting::new(limits.loads.loads),
            publishing: crate::route::publication::Flights::new(limits.forge.applications),
            approval_signers: Map::with_capacity(limits.people.projects),
            ways_drawn: skein_lib::Set::with_capacity(limits.people.projects),
            view_reads: temper_engine_domain_reporting::way_pages::Views::new(limits.loads.loads),
            playground_chat_grace: None,
            playground_policy,
            next_application_owner: 1,
            follow_tool_calls: 0,
            checkpoints: crate::route::checkpoints::State::new(limits.people.requests),
            try_answers: Map::with_capacity(limits.people.requests),
            trials: temper_engine_domain_trials::Trials::new(&crate::limits::trial_limits(limits)),
            trial_waits: Map::with_capacity(crate::limits::trial_limits(limits).rows),
            parts: temper_engine_domain_views::parts::Memory::new(),
            page_tasks: crate::route::page_reads::Tasks::new(limits.loads.loads),
            adoption_restore: Map::with_capacity(limits.forge.adoptions),
            making_replies: Map::with_capacity(limits.forge.makings),
            forge_subscribing: Map::with_capacity(limits.fleet.calls),
            next_subscription_request: 1,
            forge_reading: Map::with_capacity(limits.fleet.calls),
            catch_up: temper_engine_domain_procedures::catch_up::Flights::default(),
            flake_trials: crate::route::flake_trials::Flights::default(),
            status_reading: temper_engine_domain_procedures::status::Reads::default(),
            forge_limit_holds: temper_engine_domain_procedures::limit_holds::Holds::new(limits.tasks.tasks),
            landing: temper_engine_domain_procedures::landing::Flights::new(limits.tasks.tasks),
            forge_left: Map::with_capacity(limits.tasks.tasks),
            forge_effects: temper_engine_domain_procedures::effects::Flights::new(
                limits.call_records.checked_add(limits.tasks.tasks).expect("effect handoff capacity"),
                limits.fleet.calls,
            ),
            next_effect_request: 1,
            next_effect_owner: 1,
            next_entry_request: 1,
            entry_review_owed: false,
            follow_steps: temper_engine_domain_procedures::follow::Flights::new(
                limits.forge.judge_projects.checked_mul(limits.forge.follows).expect("follow capacity"),
            ),
            forge_delegating: Map::with_capacity(limits.forge.changes),
            closer_reports: temper_engine_domain_procedures::goal_report::Reports::default(),
            closer_steps: temper_engine_domain_procedures::closer::Flights::new(limits.tasks.tasks),
            loads: loads::Loads::new(&limits.loads),
            parts_names: temper_engine_domain_boundary::routing::PartNames::default(),
            next_seed_request: 1,
            assignment_parts: Map::with_capacity(limits.tasks.tasks),
            answer_parts: Map::uncapped(),
            archive_reads: Slab::with_capacity(limits.loads.loads),
            store_answers: Queue::with_capacity(limits.loads.loads.saturating_mul(3).saturating_add(2)),
            host_calls: temper_engine_domain_reporting::calls::Calls::new(limits.fleet.calls),
            work: Queue::uncapped(),
            #[cfg(test)]
            fixture_tasks: Slab::with_capacity(limits.tasks.tasks),
            facts: Queue::with_capacity(crate::limits::FACTS),
            // At most one warning per restored repository, taken once by the service.
            startup_warnings: Queue::uncapped(),
            run_diagnostics: RunDiagnostics::default(),
            facts_lost: 0,
            config: root_config,
            limits: *limits,
        })
    }

    /// First connector-owned configured-fit refusal during startup.
    #[must_use]
    pub fn forge_fit_failure(&self) -> Option<&forge::RestoreFit> {
        match &self.start_stop {
            Some(StartStop::ForgeFit { failure, .. }) => Some(failure),
            _ => None,
        }
    }
    /// First unmade connector link before startup reconciliation.
    #[must_use]
    pub fn forge_missing_link(&self) -> Option<forge::MissingLink> {
        match &self.start_stop {
            Some(StartStop::ForgeLink { link, .. }) => Some(link.clone()),
            _ => None,
        }
    }
    /// Why the journal stopped, when the root stopped it or refused an answer;
    /// a failed commit is the store's own stop (domain/root.md, section 4).
    #[must_use]
    pub const fn journal_stop(&self) -> Option<crate::JournalStop> {
        self.journal_stop
    }

    /// Sent commits still awaiting the store's cumulative answer (domain/root.md, section 4).
    #[must_use]
    pub fn commits_in_flight(&self) -> u64 {
        self.sent_commit.checked_sub(self.durable_commit).expect("store answers only sent commits")
    }

    /// The oldest sent commit awaiting durability (domain/root.md, section 4).
    #[must_use]
    pub fn oldest_commit_in_flight(&self) -> Option<u64> {
        if self.commits_in_flight() == 0 {
            None
        } else {
            Some(self.durable_commit.checked_add(1).expect("an outstanding commit follows durable"))
        }
    }

    /// Admitted work held at the root's watermark (domain/root.md, section 4).
    #[must_use]
    pub fn backlog(&self) -> u64 {
        backlog(self)
    }

    /// Whether an immediate output still needs a release pass, not a store answer.
    #[must_use]
    pub fn immediate_outputs_pending(&self) -> bool {
        self.pending_now > 0 && !self.journal.stopped() && self.start_stop().is_none()
    }

    /// Own values kept at stock numbers after start (jig/docs/design/domain/engine/settings-store.md, 1).
    #[must_use]
    pub fn settings_kept(&self) -> Box<[Setting]> {
        self.settings_kept.clone()
    }

    /// Delegation gains and omissions from the completed start.
    #[must_use]
    pub fn settings_brought(&self) -> &jig_domain_core::settings::Brought {
        &self.settings_brought
    }

    #[must_use]
    pub fn settings_unnamed(&self) -> &[Setting] {
        &self.settings_unnamed
    }

    /// Decisions open and the journal is not stopped (temper/docs/design/domain/root-restart.md, 1.1).
    #[must_use]
    pub fn ready(&self) -> bool {
        self.opened && self.start_stop().is_none() && !self.journal.stopped()
    }

    /// Both halves of this connector's catching up have reported to the core.
    #[must_use]
    pub fn caught_up(&self, connector: u16) -> bool {
        self.caught_up.contains(&connector)
    }

    /// Whether the durable Wires continuation has entered runtime.
    #[must_use]
    pub fn start_runtime(&self) -> bool {
        use jig_domain_core::start::Phase;
        match self.start_phase() {
            Some(
                Phase::LoadCore
                | Phase::LoadInbox
                | Phase::RestoreConnector { .. }
                | Phase::Link
                | Phase::Sweep
                | Phase::Switch
                | Phase::Wires,
            ) => false,
            Some(Phase::AdoptRuns | Phase::Open) => true,
            None => self.opened,
        }
    }

    /// Keep the configured bases of the two model resolution limits, so a change
    /// dropping an override can be checked at the figure the next start will use.
    pub fn set_stock_model_limits(&mut self, alternatives: u32, run_bytes: u32) {
        self.stock_model_limits = crate::room::ModelLimits { alternatives, run_bytes };
    }

    pub(crate) fn stop_start(&mut self, stop: StartStop) {
        if self.start_stop.is_none() {
            self.start_stop = Some(stop);
            self.stop_pending = true;
        }
    }

    /// Pure shell idle query: no immediate internal handoff or issued store operation
    /// remains unfinished. Call after the iteration's reclaim; sessions, idle
    /// workers, assigned workers awaiting external answers and future task/account
    /// timers are permitted. Story completion also requires the shell's independent
    /// final result condition. This query never cancels work.
    #[must_use]
    pub fn quiescent(&self) -> bool {
        self.ready()
            && self.journal.idle()
            && engine::idle(&self.engine)
            && self.loads.quiescent()
            && self.work.is_empty()
            && self.openings.is_empty()
            && self.assignment_parts.is_empty()
            && self.job_workspaces_offered()
            && self.answer_parts.is_empty()
            && self.archive_reads.is_empty()
            && self.revision_reads.is_empty()
            && self.task_forge_admitting.is_empty()
            && self.task_forge_reading.is_empty()
            && self.copy_ways_waiting.is_empty()
            && self.history_reads.is_empty()
            && self.view_reads.is_empty()
            && self.store_answers.is_empty()
            && self.adoption_restore.is_empty()
            && self.making_replies.is_empty()
            && self.forge_subscribing.is_empty()
            && self.forge_reading.is_empty()
            && self.catch_up.is_empty()
            && self.status_reading.is_empty()
            && self.playground_arrival_read.is_none()
            && self.tours.idle()
            && self.forge.briefs_idle()
            && self.host_calls.renders_empty()
            && self.host_calls.jig_empty()
            && self.forge_effects.quiescent()
            && self.brief_connectors.is_empty()
            && self.brief_document_titles.is_empty()
            && !self.forge_work_ready()
    }

    /// Every kept job item has been offered: a job awaiting a worker's answer
    /// keeps its items for a busy refusal's next offer.
    pub(crate) fn job_workspaces_offered(&self) -> bool {
        for (_, kept) in &self.job_workspaces {
            if !kept.offered {
                return false;
            }
        }
        true
    }

    /// Whether the forge has immediate internal work ready for the next routing
    /// turn. Test shells may drain it before a restart snapshot; this query
    /// never cancels work or advances a timer.
    #[must_use]
    pub fn forge_work_ready(&self) -> bool {
        self.forge.is_ready() || self.has_milestone_restore()
    }

    pub(crate) fn has_milestone_restore(&self) -> bool {
        !self.milestone_restores.is_empty()
            && self.ready()
            && !self.settling.active()
            && !self.stopping
            && self.milestone_replies.len() < self.milestone_replies.capacity()
    }

    /// Pure snapshot query for the latest allocated deployment counters; these may run ahead of
    /// store durability. Exposes neither children nor owned handoff bodies and emits no effect.
    #[must_use]
    pub fn deployment(&self) -> crate::Deployment {
        self.status.deployment
    }

    /// Retired IO/body/child slots are reclaimed at iteration end, after every event and ready
    /// pass. Bounded child/slab bookkeeping releases only retired entries; issued loads still
    /// awaiting a terminal remain owned. Waiting ended reads reserve freed slots for their next
    /// held-output pass. The parts maker records when a refused pool has room;
    /// its notification stays in the internal routing queue.
    pub fn reclaim(&mut self) {
        self.changed();
        self.settled = None;
        engine::reclaim(&mut self.engine);
        self.forge.reclaim();
        self.archive_reads.reclaim();
        loads::reclaim(&mut self.loads);
        crate::route::parts::reclaimed(self);
    }

    /// Discard queued child observations in a test world, without emitting an effect or terminal.
    #[doc(hidden)]
    pub fn drain_facts(&mut self) {
        self.changed();
        engine::drain_facts(&mut self.engine, &core_limits(&self.limits));
    }

    /// Take the oldest accepted failed answer's operator evidence, once.
    /// Both socket and in-process worker answers pass through this queue (temper/docs/design/domain/worker/hosted-runs.md, 1.3).
    pub fn pop_run_diagnostic(&mut self) -> Option<crate::RunDiagnostic> {
        self.changed();
        self.run_diagnostics.failed.pop()
    }

    /// Take the oldest accepted refusal's operator evidence, once.
    /// Both socket and in-process worker answers pass through this queue (temper/docs/design/domain/worker/hosted-runs.md, 1.3).
    pub fn pop_run_refusal(&mut self) -> Option<crate::RunRefusalDiagnostic> {
        self.changed();
        self.run_diagnostics.refused.pop()
    }

    /// Take an accepted job's operator evidence once (temper/docs/design/domain/worker/jobs.md).
    pub fn pop_job_diagnostic(&mut self) -> Option<crate::JobDiagnostic> {
        self.changed();
        self.run_diagnostics.jobs.pop()
    }

    /// Take one warning from restoring the deployment's kept configuration.
    pub fn pop_startup_warning(&mut self) -> Option<Box<[u8]>> {
        self.changed();
        self.startup_warnings.pop()
    }

    /// The oldest of the root's own facts not drained yet.
    pub fn pop_fact(&mut self) -> Option<Fact> {
        self.changed();
        self.facts.pop()
    }

    #[cfg(test)]
    /// Live pieces dropped for an unkept kind or an offset beyond the views' u32
    /// (jig's `domain/hosts/hub.md`, 5; `jig/docs/design/domain/engine/views.md`).
    #[must_use]
    pub const fn pieces_dropped(&self) -> u64 {
        engine::host_pieces_dropped(&self.engine)
    }

    /// How many of the root's own facts were dropped for want of room.
    #[must_use]
    pub const fn facts_lost(&self) -> u64 {
        self.facts_lost
    }
}

fn ordered_catalogue(given: &[CatalogueModel]) -> Box<[CatalogueModel]> {
    let mut rows = List::with_capacity(tasks::MODELS);
    for number in 1..=tasks::MODELS {
        for row in given {
            if row.number == number {
                rows.push(row.clone()).expect("catalogue bound");
                break;
            }
        }
    }
    rows.into_boxed()
}

pub(crate) fn internal(number: u64) -> ReplyTo {
    ReplyTo::new(Token::new(number))
}

pub(crate) fn emit(decision: &mut Decision, limits: &Limits, delivery: Delivery) {
    crate::decision::carry_delivery(decision, &limits.journal, delivery);
}

/// Return replaced turn bytes to their root owner. A refused write means an
/// overrun stops the root, which never activates again; its total is then moot.
pub(crate) fn save(decision: &mut Decision, limits: &Limits, write: Write) -> u64 {
    crate::decision::carry_write(decision, &limits.journal, write).unwrap_or_default()
}

/// Route one admitted input and all synchronous child callbacks in one decision; store terminals
/// are accepted even under pressure. The shell supplies
/// unchanged configured limits with injected time. Refused web/worker calls get terminal/busy
/// notices before child mutation; admitted effects may wait in the journal until store durability.
/// Account operations keep their own secret-free terminal contract.
pub fn step(domain: &mut Domain, env: &Env<Limits>, event: Event) {
    domain.changed();
    domain.forge.begin_step();
    let mut out = core::mem::replace(&mut domain.scratch, Queue::with_capacity(0));
    step_routed(domain, env, event, &mut out);
    crate::start_wait::report(domain, env);
    stage_now(domain, &mut out);
    assert!(out.is_empty(), "step stages every immediate output");
    domain.scratch = out;
}

/// New engine work waits at both the queue watermark and the transcript budget
/// (domain/root.md, 4.1). Neither fence holds back finishing timers.
pub(crate) fn timer_admit(domain: &Domain, limits: &Limits) -> Admit {
    if admits(domain, limits) && domain.held_bytes() < limits.transcript_memory { Admit::All } else { Admit::Finishing }
}

pub(crate) fn admits(domain: &Domain, limits: &Limits) -> bool {
    backlog(domain) < u64::from(limits.watermark)
        && domain.status.deployment.messages
            <= u64::MAX.checked_sub(u64::from(limits.tasks.tasks)).expect("task count fits u64")
        && domain.work.is_empty()
}

// Whether this close was empty, including the automatic deployment header.
pub(crate) fn close(domain: &mut Domain, env: &Env<Limits>, decision: Decision, out: &mut Queue<Request>) -> bool {
    finish_close(domain, env, decision, out, false)
}

fn finish_close(
    domain: &mut Domain,
    env: &Env<Limits>,
    mut decision: Decision,
    out: &mut Queue<Request>,
    finishing_only: bool,
) -> bool {
    if domain.start_stop().is_some() {
        domain.kinds = Box::default();
        out.push(Request::Stop);
        return false;
    }
    route_into(domain, env, &mut decision);
    let mut finished = true;
    while domain.start_runtime() && domain.start_stop.is_none() {
        let mut outputs = Queue::uncapped();
        engine::finish(&mut domain.engine, &environment_core(env), &mut outputs);
        if outputs.is_empty() {
            break;
        }
        finished = false;
        route_engine_requests(domain, env, &mut decision, outputs);
        route_into(domain, env, &mut decision);
        if domain.stopping {
            break;
        }
    }
    if domain.start_stop.is_some() {
        domain.kinds = Box::default();
        out.push(Request::Stop);
        return false;
    }
    domain.kinds = Box::default();
    domain.refresh_status(env);
    if finishing_only && !decision.overrun() {
        assert!(decision.write_free() && !domain.status.header_pending, "stopping finishing makes no commit");
    }
    let header = seal_header(domain, &decision, domain.core_header_loaded);
    let empty = finished
        && decision.empty()
        && header == Ok(None)
        && domain.work.is_empty()
        && domain.store_answers.is_empty()
        && out.is_empty();
    let journal_stop = header.err();
    crate::decision::accept_routed(&mut domain.journal, &env.limits.journal, decision, header)
        .expect("root decision uses its configured store edge");
    if let Some(commits) = domain.restored_commits.take() {
        domain.journal.restore_numbering(commits);
        domain.sent_commit = commits;
        domain.durable_commit = commits;
    }
    if domain.journal.stopped() {
        domain.journal_stop = journal_stop;
        // Immediate outputs assembled alongside this failed cohort must not
        // reach the journal's door either.
        for _ in 0..out.len() {
            let _discarded = out.pop();
        }
        out.push(Request::Stop);
        return false;
    }
    empty
}

/// Preflight the reserved header slot and commit number before `seal` numbers the decision.
/// Read-only load terminals do not persist dirty numbers on their own.
pub(crate) fn seal_header(
    domain: &mut Domain,
    decision: &Decision,
    persist_header: bool,
) -> Result<Option<crate::Deployment>, crate::JournalStop> {
    let wrote = !decision.write_free();
    let writing = wrote || (persist_header && domain.status.header_pending);
    if let Some(stop) = decision.stop_reason(writing, domain.status.deployment.commits) {
        return Err(stop);
    }
    if !writing {
        return Ok(None);
    }
    let mut outputs = Queue::with_capacity(1);
    engine::seal(&mut domain.engine, wrote, &mut outputs);
    let Some(engine::Request::Write(engine::store::Write::Save(jig_domain_core::Record::Core(
        jig_domain_core::CoreRecord::Deployment(header),
    )))) = outputs.pop()
    else {
        unreachable!("seal saves the deployment for a writing decision");
    };
    assert!(outputs.is_empty(), "one deployment header per writing decision");
    domain.status.deployment = header;
    domain.status.header_pending = false;
    Ok(Some(header))
}

pub(crate) fn invalidate_input(domain: &mut Domain, event: &Event) {
    match event {
        Event::Resume => {}
        Event::LimitsRaised
        | Event::Setup { .. }
        | Event::Released(_)
        | Event::Forge(_)
        | Event::Stop
        | Event::Credential { .. }
        | Event::Account(_)
        | Event::Party(_)
        | Event::Store(_)
        | Event::Restart { .. }
        | Event::Worker(_) => domain.settled = None,
    }
}

pub(crate) fn journal_outputs(journal_out: &mut Queue<Output>, out: &mut Queue<Request>) {
    for _ in 0..journal_out.len() {
        match journal_out.pop().expect("journal output count") {
            Output::Now(request) => out.push(request),
            Output::Commit { number, writes } => {
                out.push(Request::Store(crate::StoreRequest::Commit { number, writes }));
            }
            Output::Stop => out.push(Request::Stop),
            Output::Deliver(delivery) => out.push(crate::boundary::delivery_output(delivery)),
        }
    }
}

/// The only admission call for outputs that have no durability dependency.
pub(crate) fn now(domain: &mut Domain, request: Request) -> bool {
    if domain.journal.now(request).is_err() {
        return false;
    }
    domain.pending_now = domain.pending_now.checked_add(1).expect("bounded immediate outputs");
    true
}

/// Admit immediate requests through the journal's door. The caller takes
/// them on a later release pass; no step returns an outbound queue.
pub(crate) fn stage_now(domain: &mut Domain, out: &mut Queue<Request>) {
    domain.door_pass = true;
    for _ in 0..out.len() {
        let request = out.pop().expect("original output count");
        match request {
            Request::Stop => domain.stop_pending = true,
            request @ (Request::Worker(_)
            | Request::Party(_)
            | Request::Connect { .. }
            | Request::Replace { .. }
            | Request::Manifest { .. }
            | Request::AdoptAccess { .. }
            | Request::Reachable { .. }
            | Request::LinkStart { .. }
            | Request::LinkFinish { .. }
            | Request::Install { .. }
            | Request::Accept { .. }
            | Request::EraseCarried { .. }
            | Request::Setup { .. }
            | Request::ForgeKept(_)
            | Request::ForgeGone { .. }
            | Request::ChoosePlace { .. }
            | Request::BoxGroup { .. }
            | Request::PlaygroundActs { .. }
            | Request::ResetAct { .. }
            | Request::BoxRemove { .. }
            | Request::MakingCopied { .. }
            | Request::SetUp { .. }
            | Request::Bound { .. }
            | Request::Forge { .. }
            | Request::Store(
                crate::StoreRequest::Checkpoint { .. }
                | crate::StoreRequest::Catalogue { .. }
                | crate::StoreRequest::Switch
                | crate::StoreRequest::Load { .. }
                | crate::StoreRequest::Engine(_)
                | crate::StoreRequest::PartRead { .. },
            )
            | Request::Start { .. }
            | Request::StartRefused { .. }
            | Request::ToChild(_)
            | Request::Busy(_)
            | Request::Unsettled(_)
            | Request::Restarting { .. }
            | Request::LimitSettingsCommitted { .. }
            | Request::Drained
            | Request::Account(_)) => {
                assert!(now(domain, request), "root door reserves one route's immediate outputs");
                domain.door_count = domain.door_count.checked_add(1).expect("bounded immediate route");
            }
            Request::Store(crate::StoreRequest::Commit { .. }) => {
                unreachable!("release takes commits from the journal")
            }
        }
    }
}

/// Drain the journal only; child continuations enter through `Event::Released`
/// and owner progress through `Event::Resume`, each with its own admission.
pub fn release(domain: &mut Domain, _env: &Env<Limits>, out: &mut Queue<Request>) {
    domain.changed();
    domain.forge.begin_step();
    if domain.stop_pending {
        domain.stop_pending = false;
        domain.door_pass = false;
        domain.door_count = 0;
        if let Some(StartStop::Core { phase: Some(phase), failure }) = domain.start_stop() {
            out.push(Request::StartRefused { phase, failure });
        }
        out.push(Request::Stop);
        return;
    }
    if domain.start_stop().is_some() {
        return;
    }
    if domain.catalogue_pending {
        domain.catalogue_pending = false;
        for _ in 0..domain.pending_now {
            assert_eq!(release_one(domain, out), skein_lib::Released::Some, "catalogue leaves before its commit");
        }
        domain.door_count = 0;
    }
    if domain.door_pass {
        domain.door_pass = false;
        send_commit(domain, out);
        for _ in 0..domain.door_count {
            assert_eq!(release_one(domain, out), skein_lib::Released::Some, "one admitted immediate output");
        }
        domain.door_count = 0;
        return;
    }
    // The journal's release limit is one held output before the next commit.
    let _status: skein_lib::Released = release_one(domain, out);
    send_commit(domain, out);
}

// Moving an assignment into a held delivery changes no ownership. Only the
// journal's released request leaves the root, on either release pass.
fn release_one(domain: &mut Domain, out: &mut Queue<Request>) -> skein_lib::Released {
    let before = usize::try_from(out.len()).expect("output count fits usize");
    let status = domain.journal.release(out);
    if status == skein_lib::Released::Some && domain.pending_now > 0 {
        domain.pending_now = domain.pending_now.checked_sub(1).expect("one immediate output released");
    }
    let mut bytes = 0_u64;
    for request in out.iter().skip(before) {
        if let Request::Worker(crate::WorkerRequest::Deliver(Delivery::Assigned { assignment, .. })) = request {
            bytes = bytes
                .checked_add(crate::budget::assignment_bytes(assignment))
                .expect("released assignment bytes fit u64");
        }
    }
    domain.release_bytes(bytes, "released assignment turns and sections were held");
    status
}

pub(crate) fn send_commit(domain: &mut Domain, out: &mut Queue<Request>) {
    // Unsent decisions stay in the journal until a store answer frees credit.
    if domain.journal.stopped() || domain.commits_in_flight() >= u64::from(domain.limits.journal.commits) {
        return;
    }
    match crate::commit(&mut domain.journal, &domain.limits.journal) {
        Some(Output::Commit { number, writes }) => {
            for write in &writes {
                domain.release_bytes(crate::budget::turn_bytes(write), "issued commit's turn body was held");
            }
            domain.sent_commit = number;
            out.push(Request::Store(crate::StoreRequest::Commit { number, writes }));
        }
        Some(Output::Now(_) | Output::Deliver(_) | Output::Stop) => unreachable!("journal commit has writes only"),
        None => {}
    }
}

pub(crate) fn resume_routed(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    if domain.journal.stopped() || domain.start_stop().is_some() {
        return;
    }
    if (domain.start_wall.is_some() || domain.opened) && !domain.store_answers.is_empty() && domain.work.is_empty() {
        let event = domain.store_answers.pop().expect("queued store answer");
        step_routed(domain, env, event, out);
        return;
    }
    if !domain.work.is_empty() {
        let decision = route(domain, env);
        close(domain, env, decision, out);
        return;
    }
    // Wires' continuation only enters runtime after its commit is durable.
    // One queued opening makes one decision, never joined to another opening or start.
    if domain.start_runtime()
        && !domain.stopping
        && let Some(opening) = domain.openings.pop()
    {
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        save(&mut decision, &env.limits, Write::Opening(opening));
        close(domain, env, decision, out);
        return;
    }
    if backlog(domain) >= u64::from(env.limits.watermark) {
        return;
    }
    // From the stop on, nothing that would make a commit is taken: connector
    // work stays with the connector and no run is placed (jig's
    // `domain/engine/restart.md`, 5).
    if domain.stopping {
        if !engine::idle(&domain.engine) {
            domain.settled = None;
            let decision = Decision::decide(&mut domain.journal, &env.limits.journal);
            finish_close(domain, env, decision, out, true);
        }
        return;
    }
    if domain.ready() {
        if domain.has_milestone_restore() {
            let (holder, offer) = domain.milestone_restores.pop().expect("a restored accept is ready");
            crate::route::land_offer::milestone::restore(domain, env, holder, offer);
            let decision = route(domain, env);
            close(domain, env, decision, out);
            return;
        }
        if domain.forge.is_ready() {
            domain.settled = None;
            let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
            let mut child = Queue::uncapped();
            forge::resume(&mut domain.forge, &environment_forge(env), &mut child);
            forge_route::outputs(domain, env, &mut decision, &mut child);
            route_into(domain, env, &mut decision);
            close(domain, env, decision, out);
            return;
        }
        let timer = engine::due(&domain.engine, env.now, env.wall, timer_admit(domain, &env.limits));
        if !domain.settling.active() && timer == Some(Timer::Activate) {
            fire_activation(domain, env, out);
            return;
        }
        // At a running engine, `None` already means it found no owed work.
        let advance = match timer {
            None => false,
            Some(Timer::Advance) => true,
            Some(_) => !engine::idle(&domain.engine),
        };
        if !(advance || timer.is_some() && domain.start_runtime()) {
            let Some(deadline) = domain.deadline(env, false) else { return };
            if deadline > env.now {
                return;
            }
        }
        domain.settled = None;
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        let mut fleet_empty = true;
        if advance {
            // Resume owns ready work even if a child timer is due in the fire pass.
            let outputs = crate::engine::fire(&mut domain.engine, env, Timer::Advance);
            fleet_empty = outputs.is_empty();
            route_engine_requests(domain, env, &mut decision, outputs);
        }
        route_into(domain, env, &mut decision);
        if close(domain, env, decision, out) && fleet_empty {
            #[cfg(test)]
            {
                domain.empty_resumes = domain.empty_resumes.checked_add(1).expect("test decision count");
            }
        }
    }
}

// An activation takes one decision of its own, including its synchronous
// hand-offs to the connector (jig's domain/engine/preparation.md, 2).
fn fire_activation(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    domain.settled = None;
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    let routed = crate::engine::fire(&mut domain.engine, env, Timer::Activate);
    route_engine_requests(domain, env, &mut decision, routed);
    route_into(domain, env, &mut decision);
    close(domain, env, decision, out);
}

/// Fire participating child timers through the same barrier; store durability and inputs run before
/// this pass. The shell supplies injected monotonic/wall time. Account
/// timers may emit bounded protocol actions independently; root routes that mutate tasks/fleet wait
/// for whole-decision admission. Their store and account outcomes enter later through `step`.
pub fn fire(domain: &mut Domain, env: &Env<Limits>) {
    domain.changed();
    domain.forge.begin_step();
    let mut out = core::mem::replace(&mut domain.scratch, Queue::with_capacity(0));
    fire_routed(domain, env, &mut out);
    stage_now(domain, &mut out);
    assert!(out.is_empty(), "fire stages every immediate output");
    domain.scratch = out;
}

pub(crate) fn fire_routed(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    domain.settled = None;
    if domain.journal.stopped() || domain.start_stop().is_some() {
        return;
    }
    crate::start_wait::report(domain, env);
    if !domain.start_runtime() {
        return;
    }
    // A timer that cannot be admitted stays due and fires again next pass.
    if !admits(domain, &env.limits) {
        return;
    }
    // Activation and Advance are admitted in Resume, after released outputs and forge work.
    let timer = engine::due(&domain.engine, env.now, env.wall, timer_admit(domain, &env.limits));
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    if let Some(timer) = timer
        && timer != Timer::Activate
        && timer != Timer::Advance
    {
        let routed = crate::engine::fire(&mut domain.engine, env, timer);
        route_engine_requests(domain, env, &mut decision, routed);
    }
    if (domain.ready() || domain.settling.active()) && !domain.stopping {
        let mut forge_out = Queue::uncapped();
        forge::fire(&mut domain.forge, &environment_forge(env), &mut forge_out);
        forge_route::outputs(domain, env, &mut decision, &mut forge_out);
    }
    route_into(domain, env, &mut decision);
    if domain.ready() {
        if !domain.stopping
            && !domain.engine_settling
            && let Some(next) = domain.trials.next_due()
            && next <= env.wall
        {
            crate::route::trials::route(domain, env, temper_engine_domain_trials::Event::Due);
            route_into(domain, env, &mut decision);
        }
        if !domain.stopping
            && !domain.engine_settling
            && let Some(next) = domain.calendar.next_start()
            && next <= env.wall
        {
            crate::route::calendar::route(domain, env, calendar::Event::Due, None);
            route_into(domain, env, &mut decision);
        }
    }
    close(domain, env, decision, out);
}

pub(crate) fn route(domain: &mut Domain, env: &Env<Limits>) -> Decision {
    domain.settled = None;
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    route_into(domain, env, &mut decision);
    decision
}

pub(crate) fn forge_release_ending(ending: tasks::Ending) -> forge::ReleaseEnding {
    match ending {
        tasks::Ending::Done(_) => forge::ReleaseEnding::Done,
        tasks::Ending::Failed { .. } => forge::ReleaseEnding::Failed,
        tasks::Ending::Cancelled { .. } => forge::ReleaseEnding::Cancelled,
    }
}
/// A released continuation advances admitted work and is always taken.
pub(crate) fn step_released(domain: &mut Domain, env: &Env<Limits>, released: Released, out: &mut Queue<Request>) {
    // Retire the notification while stopping. The entry stays durable for
    // the next start's outbox settlement; returning it would retry forever.
    if let Delivery::ForgeCommitted { .. } = temper_engine_domain_boundary::released_delivery(&released)
        && (domain.stopping || domain.settling.active())
    {
        return;
    }
    domain.settled = None;
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    released_into(domain, env, &mut decision, released, out);
    route_into(domain, env, &mut decision);
    close(domain, env, decision, out);
}

fn released_into(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    released: Released,
    out: &mut Queue<Request>,
) {
    match temper_engine_domain_boundary::take_released(released) {
        Delivery::ProjectReleased { connector, project } => {
            domain.work.push(Work::Connector(
                jig_domain_contract::Connector(connector),
                Up::Lifecycle(jig_domain_contract::lifecycle::Up::Released { project }),
            ));
        }
        Delivery::FindingsOwned { project, task, words } => {
            crate::route::findings::tell_owner(domain, env, decision, project, task, words);
        }
        Delivery::ProjectMade { project } => {
            // Start the calendar only after the project-making decision is durable.
            if let Some(period) = domain.funding_periods.get(&project).copied()
                && period.number == 1
            {
                crate::route::calendar::route(
                    domain,
                    env,
                    calendar::Event::Began { project, period: period.number, began: period.began },
                    None,
                );
            }
        }
        Delivery::TakeForgeAdoption { repository, request } => {
            domain.work.push(Work::Forge(forge::Event::TakeAdoption { repository, request }));
        }
        Delivery::MilestoneNext { request, place } => {
            crate::route::land_offer::milestone::next(domain, env, decision, request, place);
        }
        Delivery::ForgeCommitted { entry } => {
            domain.work.push(Work::Forge(forge::Event::Released(jig_domain_contract::Released::Make { entry })));
        }
        Delivery::Resume(resume) => match resume {
            crate::StartResume::Core(resume) => domain.work.push(Work::EngineResume(resume)),
            crate::StartResume::ProjectCharters(project) => {
                forge_route::project_charters::restore(domain, env, decision, project);
            }
        },
        Delivery::EngineStore(request) => crate::store_route::released(domain, request, out),
        Delivery::Hosting(hosting) => domain.work.push(Work::Engine(engine::Event::Hosting(*hosting))),
        Delivery::Load { waiter, range, after } => {
            request_load(domain, waiter, range, after, out);
        }
        delivery @ (Delivery::Push(_)
        | Delivery::Providers(..)
        | Delivery::WorkerFigures { .. }
        | Delivery::PlaygroundNote { .. }
        | Delivery::Host(_)
        | Delivery::AssignedJob { .. }
        | Delivery::Link { .. }
        | Delivery::ModelGiven { .. }
        | Delivery::ForgeCall { .. }
        | Delivery::Bound { .. }
        | Delivery::Procedure { .. }
        | Delivery::Assigned { .. }
        | Delivery::Forges { .. }
        | Delivery::ForgeDocument { .. }
        | Delivery::Trials { .. }
        | Delivery::Ways { .. }
        | Delivery::Approvals { .. }
        | Delivery::Panel { .. }
        | Delivery::Application { .. }
        | Delivery::Public { .. }
        | Delivery::WebReply { .. }
        | Delivery::CarriedUnused { .. }
        | Delivery::ForgeRead { .. }
        | Delivery::Read { .. }
        | Delivery::PartLoad { .. }
        | Delivery::Document { .. }
        | Delivery::WatchEnded { .. }
        | Delivery::Restarting { .. }
        | Delivery::LimitSettingsCommitted { .. }
        | Delivery::Drained
        | Delivery::Refuse { .. }
        | Delivery::PartBusy { .. }
        | Delivery::OutputBusy { .. }
        | Delivery::TurnBusy { .. }
        | Delivery::SourceSignedOut { .. }
        | Delivery::Result { .. }) => out.push(crate::boundary::delivery_output(delivery)),
    }
}

/// Configuration `Domain::new` asserts against (or, for `Workers`, returns),
/// refused at start before the root is made (domain/root-translation.md, 1), each naming
/// the part that breaks it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// Configured worker membership exceeds its priced count or name bound.
    Workers(StartProblem),
    /// The charter at this index: its run policy's bytes, `None` past `u64`,
    /// beyond `journal.run_bytes`.
    Run { charter: usize, bytes: Option<u64> },
    /// The configured `core.resume_bytes` is 0 or beyond `journal.transcript_bytes`.
    Resume { bytes: u32 },
    /// The forge's judges hold fewer projects than the authority's policies.
    JudgeProjects,
    /// The forge's judges hold fewer criteria than the authority's requirements.
    JudgeCriteria,
    /// A seeded owner's project names no escalation role from 0 to 3.
    Escalation { project: u32 },
    /// The deployment's landing rules (`None`) or a project's: beyond
    /// document bridge's byte, rule or gate bounds.
    Landing { project: Option<u32> },
    /// A project's permission mappings, `None` past `u64`, beyond
    /// `journal.transcript_bytes`.
    Permissions { project: u32, bytes: Option<u64> },
    /// The full seed policy, `None` past
    /// accounting bounds, beyond `policy_bytes`.
    Policy { project: u32, bytes: Option<u64> },
    /// The forges' writers or git identities beyond the forge's repositories,
    /// or the namespace and writers beyond the forge client's `op_bytes`.
    Forges,
}

/// Hold the configuration to the root's limits as `Domain::new` does, and
/// return each part it would assert on; empty, the root can be made.
#[must_use]
#[expect(clippy::too_many_lines, reason = "one pass mirrors the root's construction step by step")]
pub fn refused(mut config: Config, limits: &Limits) -> Box<[Refused]> {
    let room = u32::try_from(config.core.defaults.charters.len().saturating_add(config.core.owners.len()))
        .expect("bounded configuration")
        .saturating_add(u32::try_from(config.core.seed_projects.len()).expect("bounded projects").saturating_mul(2))
        .saturating_add(7);
    let mut refused = List::with_capacity(room);
    if let Err(problem) = jig_domain_core::worker_membership(&config.core.defaults.workers, &core_limits(limits)) {
        refused.push(Refused::Workers(StartProblem::Membership(problem))).expect("counted refusals");
    }
    for (charter, configured) in config.core.defaults.charters.iter().enumerate() {
        let bytes = run_policy_bound(&configured.policy, limits);
        let fits = match bytes {
            Some(bytes) => bytes <= u64::from(limits.journal.run_bytes),
            None => false,
        };
        if !fits {
            refused.push(Refused::Run { charter, bytes }).expect("counted refusals");
        }
    }
    let resume = config.core.settings.resume_bytes;
    if resume == 0 || resume > limits.journal.transcript_bytes {
        refused.push(Refused::Resume { bytes: resume }).expect("counted refusals");
    }
    if limits.forge.judge_projects < limits.authority.projects {
        refused.push(Refused::JudgeProjects).expect("counted refusals");
    }
    if limits.forge.judge_criteria < limits.authority.requirements {
        refused.push(Refused::JudgeCriteria).expect("counted refusals");
    }
    for seed in &config.core.seed_projects {
        let project = seed.number;
        let mappings = &seed.policy.permissions;
        let bytes = skein_lib::len_u64(mappings.len())
            .checked_mul(u64::try_from(size_of::<people::PermissionRole>()).expect("type size fits u64"));
        let fits = match bytes {
            Some(bytes) => bytes <= u64::from(limits.journal.transcript_bytes),
            None => false,
        };
        if !fits {
            refused.push(Refused::Permissions { project, bytes }).expect("counted refusals");
        }
    }
    for (index, owner) in config.core.owners.iter().enumerate() {
        if owner.project == people::DEPLOYMENT {
            continue;
        }
        let mut named = false;
        for earlier in config.core.owners.iter().take(index) {
            named |= earlier.project == owner.project;
        }
        let escalates = match seed_policy(&config.core.seed_projects, owner.project) {
            Some(policy) => match policy.escalation_role {
                Some(role) => role <= 3,
                None => false,
            },
            None => false,
        };
        if !named && !escalates {
            refused.push(Refused::Escalation { project: owner.project }).expect("counted refusals");
        }
    }
    let Some(&connector) = config.core.connectors.first() else {
        return refused.into_boxed();
    };
    let mut forge_config = core::mem::replace(
        &mut config.forge,
        temper_engine_domain_forge::Config { push: None, namespace: Box::new([]), writers: Box::new([]) },
    );
    forge_config.namespace = Box::from(config.core.deployment);
    let Ok(_forge) = forge::Domain::new(
        &crate::translate::forge_limits(limits),
        config.core.seed,
        forge_config,
        &config.identities,
        &config.forges,
        config.under_box,
    ) else {
        refused.push(Refused::Forges).expect("counted refusals");
        return refused.into_boxed();
    };
    if !add_configured_requirements(
        &mut config.core.defaults.rules,
        &policy_translate::standing_requirements(connector),
        &limits.authority,
    ) {
        refused.push(Refused::Landing { project: None }).expect("counted refusals");
    }
    for seed in &config.core.seed_projects {
        let bytes = match jig_domain_core::policy_snapshot(
            &seed.policy.policy,
            &seed.policy.permissions,
            &seed.policy.templates,
        ) {
            Some(snapshot) => people::policy_bytes(&snapshot),
            None => None,
        };
        let fits = match bytes {
            Some(bytes) => bytes <= limits.policy_bytes,
            None => false,
        };
        if !fits {
            refused.push(Refused::Policy { project: seed.number, bytes }).expect("counted refusals");
        }
    }
    refused.into_boxed()
}

fn seed_policy(seeds: &[jig_domain_core::SeedProject], project: u32) -> Option<&authority::Policy> {
    for seed in seeds {
        if seed.number == project {
            return Some(&seed.policy.policy);
        }
    }
    None
}

// Augment the binary's defaults before jig constructs authority from Current.
fn add_configured_requirements(
    rules: &mut authority::Rules,
    additions: &[authority::Requirement],
    limits: &authority::Limits,
) -> bool {
    let Some(combined) = policy_translate::combine_requirements(&rules.requirements, additions, limits.requirements)
    else {
        return false;
    };
    rules.requirements = combined;
    authority::valid_rules(rules, limits)
}

// A turn needs its carriers and resource slots before it may be selected by settings.
fn turn_capacity(limits: &Limits) -> Option<&'static [u8]> {
    let members = limits.forge.landing_members;
    if limits.authority.writes < members {
        Some(b"batch: forge.landing_members passes authority.writes")
    } else if limits.forge.resources_per_task <= members {
        Some(b"batch: forge.resources_per_task must hold forge.landing_members + 1")
    } else if limits.forge.holds < limits.forge.landings.saturating_mul(members) {
        Some(b"batch: forge.holds must hold forge.landings * forge.landing_members")
    } else if limits.tasks.holdings < members {
        Some(b"batch: forge.landing_members passes tasks.holdings")
    } else {
        None
    }
}
