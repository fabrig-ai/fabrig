//! One real root and its children, driven by one person, one worker and
//! the existing ordered fake store. Requests become later input events.

use crate::journal_limits as journal;
use crate::protocol::{self, Protocol};
use crate::replay::{same_digest, same_text};
use crate::store::Store;
use crate::walking_referee::{CLOSE_REASON, FINAL_SPEND, QUESTION, REPORT, TURNS, WalkingReferee};
use jig_domain_accounts as accounts;
use jig_domain_authority as authority;
use jig_domain_core::engine::store as engine_store;
use jig_domain_fleet as fleet;
use jig_domain_host as host;
use jig_domain_link::{Hosting, Phase};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Duration, Env, Queue, ReplyTo, Time, Token, Wall};
use std::collections::{BTreeMap, VecDeque};
use temper_engine_domain as engine;
use temper_engine_domain::{Delivery, JournalLimits, Record, loads};

// Deliveries for the walking world's fleet burst and continuation.
const WALKING_DELIVERIES: u32 = 26;

/// Wire name of the walking fixture's one endpoint.
pub const ENDPOINT_NAME: &[u8] = b"scripted";

/// This world's funding span.
pub const PERIOD_SPAN: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// Tiny counted child limits plus the root's declared synchronous-route room.
#[must_use]
#[expect(clippy::too_many_lines, reason = "one explicit fixture lists the real child's tiny admission limits together")]
pub fn limits() -> engine::Limits {
    let retry = tasks::Retry { retries: 1, base: Duration::from_millis(10), max: Duration::from_secs(1) };
    let tasks = tasks::Limits {
        charter_parts: 8,
        tasks: 2,
        funders: 4,
        project_tasks: 2,
        project_goals: 2,
        grace: Duration::from_secs(5),
        tree_tasks: 2,
        depth: 1,
        delegates: 1,
        references: 2,
        subscriptions: 2,
        batch: 1,
        batch_bytes: 131_072,
        dependencies: 1,
        circle: 2,
        holdings: 2,
        hold_kinds: 2,
        placed_holds: 2,
        project_placed_holds: 2,
        party_placed_holds: 2,
        exemptions: 2,
        resource_reports: 64,
        pools: 2,
        hold_segments: 4,
        hold_bytes: 128,
        hold_waiters: 2,
        hold_wait: Duration::from_secs(10),
        inputs: 1,
        spec_bytes: 64,
        parameters: 1,
        result_bytes: 128,
        run_inbox: 4,
        inbox_messages: 4,
        inbox_bytes: 128,
        message_bytes: 64,
        person_stall: Duration::from_secs(3600),
        proposal_stall: Duration::from_millis(10),
        escalation_stall: Duration::from_secs(3600),
        saved_resources: 2,
        contract_choices: 1,
        charters: 1,
        charter_documents: 2,
        authority_grants: 1,
        authority_segments: 2,
        authority_bytes: 32,
        executor_kinds: 1,
        retries: tasks::Retries {
            transient: retry,
            permanent: retry,
            run: retry,
            agent: retry,
            lost: retry,
            invalid: retry,
            infrastructure: retry,
        },
        facts: 2,
        room_refusals: 2,
    };
    let people = people::Limits {
        act_grants: 0,
        batch: 4,
        operations: 2,
        people: 2,
        program_hosts: 2,
        program_host_name_bytes: 32,
        inbox_entries: 2,
        inbox_tasks: 4,
        inbox_recipients: 16,
        sign_ins: 2,
        projects: 2, // The configured project and the deployment roster.
        holdings: 2,
        initial_owners: 1,
        requests: 4,
        pending: 2,
        waiters: 2,
        identity_bytes: 32,
        words: 64,
        spec_bytes: 64,
        amendment_bytes: 512,
        sign_in_lifetime: Duration::from_secs(60),
        request_retention: Duration::from_secs(120),
        facts: 2,
        room_refusals: 2,
    };
    let fleet = fleet::Limits {
        reads: 1,
        configured_workers: 1,
        worker_name_bytes: 32,
        program_sources: 12,
        source_detail_bytes: 4096,
        workers: 1,
        needs_bytes: 65_536,
        engine_slots: 0,
        slots: 1,
        workstreams: 1,
        attempts: 2,
        grants: 2,
        calls: 1,
        call_name_bytes: 64,
        progress_bytes: 0,
        turns: 2,
        grace: Duration::from_secs(5),
        restart_wait: Duration::from_millis(1_200_000),
        facts: 2,
        history: 2,
    };
    let deliveries = WALKING_DELIVERIES;
    let client = temper_engine_forge_world::LIMITS.client;
    let jig = jig_protocol_config_fixtures::small();
    let journal = JournalLimits {
        commits: 3,
        held: deliveries * 3 + 16,
        writes: 0,
        deliveries,
        transcript_bytes: 8192,
        result_bytes: 384,
        run_bytes: 4096,
    };
    let mut limits = engine::Limits {
        streams: 1,
        routes: jig.routes,
        policy_bytes: jig.core.policy_bytes,
        call_answer_bytes: jig.core.call_answer_bytes,
        host_reply_bytes: None,
        assignment: engine::AssignmentLimits {
            charter_bytes: jig.hub.charter_bytes,
            message_bytes: skein_lib::usize_of(tasks.message_bytes),
            reply_bytes: jig.core.call_answer_bytes,
            forge_rows: client.rows,
            forge_answer_bytes: client.answer_bytes,
        },
        rerun_processes: 4,
        settings: jig_domain_core::settings::Limits {
            revisions: 4,
            versions: 8,
            history: 64,
            alternatives: 16,
            permissions: 32,
            proposals: 4,
        },
        templates: jig.core.templates,
        documents: jig_domain_core::documents::DocumentLimits {
            roles: jig.core.documents.roles,
            segments: 9,
            grants: authority_limits().grants.max(tasks.authority_grants),
            executors: authority_limits().executors.max(tasks.executor_kinds),
            implications: authority_limits().implications,
            rows: 4,
            card_bytes: 65_536,
            inbox_bytes: 1_048_576,
            text_bytes: 4_096,
            chips: 4,
            lines: 4,
            versions: jig_domain_core::documents::Versions { minimum: 1, maximum: 1 },
        },
        authority: authority_limits(),
        transcript_memory: u64::MAX,
        watermark: engine::default_watermark(&journal),
        public_watermark: (engine::default_watermark(&journal)).checked_div(2).expect("half the watermark"),
        public: jig_domain_core::PublicIndexLimits::OFF,
        retention: jig_domain_core::RetentionLimits {
            turns: Duration::from_secs(14 * 86_400),
            records: Duration::from_secs(30 * 86_400),
            summaries: Duration::from_secs(365 * 86_400),
        },
        waits: jig.core.waits,
        journal,
        loads: loads::Limits {
            read_bytes: 65_536,
            loads: 2,
            rows: 2,
            bytes: 16384,
            reply_bytes: 16384,
            transcript_bytes: 8192,
        },
        tasks,
        people,
        fleet,
        call_records: 2,
        brief: engine::BriefLimits {
            briefs: 2,
            sections: 3,
            parts: 2,
            read_bytes: 256,
            budgets: engine::BriefBudgets {
                document: 4096,
                task: 128,
                dependencies: 128,
                ci: 128,
                reviews: 128,
                pull: 128,
                attempts: 128,
                plan: 128,
                notes: 64,
                preferences: 64,
                now: 64,
                holdings: jig_domain_core::CoreBriefBudgets::HOLDINGS_BYTES,
            },
            brief_bytes: 384,
            gather: Duration::from_secs(1),
        },
        accounts: accounts::Limits {
            move_deadline: Duration::from_secs(60),
            accounts: 1,
            holder_accounts: 1,
            sources: 3,
            sign_ins: 1,
            credentials: 1,
            program_names: 3,
            program_hosts: 2,
            backoff_base: Duration::from_millis(10),
            backoff_max: Duration::from_secs(1),
            retry: Duration::from_millis(10),
            spent_attention: Duration::from_secs(1),
            facts: 2,
        },
        notes: jig_domain_notes::Limits {
            scopes: 4,
            entries_per_scope: 1,
            party_entries: 1,
            party_bytes: 64,
            pattern_bytes: 64,
            description_bytes: 64,
            body_bytes: 256,
            references: 1,
            load_rows: 1,
            lines: 1,
            recalled: 1,
        },
        forge: temper_engine_forge_world::LIMITS,
    };
    limits.journal.writes = journal::WALKING_WRITES;
    limits
}

fn authority_limits() -> authority::Limits {
    authority::Limits {
        projects: 1,
        roles: 1,
        requirements: 2,
        facts: 2,
        grants: 1,
        executors: 1,
        // The adopted `temper/` prefix needs eight segments in a work branch's authority name.
        segments: temper_engine_forge_world::LIMITS.authority_segments,
        segment_bytes: 32,
        implications: 0,
        batch: 1,
        accounts: 2,
        writes: 1,
    }
}

fn authority_value(spend: u64, kinds: Box<[authority::Executor]>) -> authority::Authority {
    authority::Authority {
        tools: authority::Tools(1023),
        models: authority::Models::ALL,
        grants: Box::new([]),
        delegation: authority::Delegation { kinds, tasks: 2, depth: 1 },
        budget: authority::Budget { spend, deadline: None },
        notes: authority::Scopes(0),
        note_resources: Box::new([]),
    }
}

fn authority_rules(ceiling: authority::Authority) -> authority::Rules {
    authority::Rules {
        ceiling,
        period_spend: 1000,
        minimum_run_spend: 1,
        maximum_run_spend: 100,
        implies: authority::Implies::new(Box::new([]), 0).expect("empty implication configuration"),
        requirements: Box::new([]),
    }
}

/// Real authority policy and an authenticated owner, rather than allow flags.
#[must_use]
#[expect(clippy::too_many_lines, reason = "the story constructs the whole engine configuration and worker settings")]
pub fn config(seed: u64) -> engine::Config {
    use engine::charter_fit::{Bindings, ContextRoutes, EndpointSize};

    let ceiling = authority_value(1000, Box::new([authority::Executor::Charter(1)]));
    let rules = authority_rules(ceiling.clone());
    // Check the same fixture bounds without allocating a discarded live policy table.
    assert!(authority::valid_rules(&rules, &authority_limits()), "valid authority configuration");
    let policy = authority::Policy {
        projections: ceiling.grants.clone(),
        escalation_role: Some(0),
        ceiling,
        period_spend: 1000,
        roles: Box::new([authority::Role {
            number: 0,
            authority: authority_value(500, Box::new([authority::Executor::Charter(1)])),
            period_spend: 500,
            requests: authority::Requests::ALL,
            decides: authority::Proposals::ALL,
        }]),
        requirements: Box::new([]),
    };
    engine::Config {
        charter_bindings: Bindings {
            endpoints: Box::new([EndpointSize {
                number: 1,
                dialect: 3,
                name_bytes: u32::try_from(ENDPOINT_NAME.len()).expect("fixture endpoint name"),
            }]),
            context_routes: ContextRoutes::NONE,
        },
        host_part: temper_engine_domain::room::HostPart {
            allowance: u64::MAX,
            ..temper_engine_domain::room::HostPart::EMPTY
        },
        kinds_stock: engine::landing_stock(&[], &skein_lib::Map::with_capacity(0), 1, 4),
        period_span: PERIOD_SPAN,
        core: jig_domain_core::Config {
            fixed_providers: Box::new([]),
            parts: Box::new([]),
            deployment: [31; 16],
            seed,
            // The worlds' workers run apart from the engine.
            build: "test-build".into(),
            workers_in_process: false,
            own_worker: None,
            jobs: Box::new([]),
            charter_capabilities: None,
            charter_room: None,
            charter_admission: None,
            budgets: jig_domain_core::settings::Budgets::On,
            kept_starts: Box::new([]),
            procedure_takes: Box::new([]),
            person_answers: false,
            answering_charters: Box::new([]),

            hub_turns: HUB_TURNS,
            owners: Box::new([people::InitialOwner {
                project: 1,
                identity: temper_engine_domain_forge::user_key(1, 7_u64),
            }]),
            grants: Box::new([]),
            kinds: Box::default(),
            defaults: jig_domain_core::settings::Defaults {
                brought: Box::new([]),
                limits: Box::default(),
                providers: Box::new([provider_setting()]),
                workers: Box::new([jig_domain_core::settings::WorkerSetting {
                    number: 1,
                    name: Box::from(b"worker".as_slice()),
                    places: 1,
                    digest: Some([7; 32]),
                    withdrawn: false,
                }]),
                models: Box::default(),
                rules,
                charters: Box::new([charter()]),
                templates: crate::fixtures::templates(),
                policies: skein_lib::Map::with_capacity(authority_limits().projects),
            },
            settings: jig_domain_core::Settings {
                agent_kind_marks: Box::new([]),
                agent_run_names: Box::new([]),
                endpoints: Box::new([jig_domain_core::EndpointFacts {
                    direct: Box::new([]),
                    providers: Box::new([]),
                    number: 1,
                    dialect: 3,
                    program: None,
                }]),
                key_bytes: 256,
                redirect_bytes: 256,
                deployment_provider: 1,
                resume_bytes: 256,
                tail_bytes: 128,
                private_tools: Box::new([]),
                tools: jig_domain_core::ToolFamilies::JIG,
                models: models(),
                llm_providers: accounts::Providers {
                    providers: Box::new([accounts::Provider {
                        list: None,
                        number: 1,
                        name: Box::from(b"Scripted".as_slice()),
                        signed_in_plan: false,
                        manage_usage: None,
                        offers: accounts::Offers { sign_in: true, key: true, programs: Box::new([]) },
                    }]),
                },
            },
            reserved: &[],
            seed_projects: Box::new([jig_domain_core::SeedProject {
                number: 1,
                name: "project-1".into(),
                policy: jig_domain_core::ConfiguredPolicy {
                    name: None,
                    policy,
                    permissions: permission_roles().remove(&1).expect("project permissions"),
                    templates: Box::new([]),
                },
            }]),
            // The forge is the deployment's one connector.
            connectors: Box::new([0]),
        },
        landing_held: false,
        forge: temper_engine_domain_forge::Config {
            push: None,
            namespace: Box::from(&b"root"[..]),
            writers: Box::new([skein_forge_client::Writer { forge: 1, author: 1 }]),
        },
        // The forge's git identity is application credential 1, which the
        // worlds name at start (D10).
        identities: Box::new([temper_engine_domain_forge::GitIdentity { forge: 1, credential: 1 }]),
        machine: None,
        forges: Box::new([configured_forge()]),
        under_box: false,
        playground: None,
    }
}

fn configured_forge() -> temper_engine_domain_forge::Configured {
    temper_engine_domain_forge::Configured {
        number: 1,
        kind: temper_engine_domain_forge::Kind::Forgejo,
        mode: temper_engine_domain_forge::Mode::Connected,
        admin_connect: false,
        bot: Box::new([]),
        owned: None,
        git: Box::new([]),
        web: None,
        read_only: false,
        asked: false,
    }
}

/// Retained turns per attempt in the workers' hub, as jig's smallest
/// profile sets them (`jig-protocol-config`'s `small.rs`, hub `turns`).
pub const HUB_TURNS: u32 = 8;

/// Project one's forge permissions mapped to its seeded roles.
fn permission_roles() -> skein_lib::Map<u32, Box<[people::PermissionRole]>> {
    let mut projects: skein_lib::Map<u32, Box<[people::PermissionRole]>> = skein_lib::Map::with_capacity(1);
    projects
        .insert(
            1,
            Box::new([
                people::PermissionRole { connector: 0, permission: 3, role: 1 },
                people::PermissionRole { connector: 0, permission: 2, role: 2 },
                people::PermissionRole { connector: 0, permission: 1, role: 3 },
            ]),
        )
        .expect("one configured permission policy");
    projects
}

/// The deployment's configured models: its one charter's.
#[must_use]
pub fn models() -> Box<[engine::Model]> {
    Box::new([charter().policy.model])
}

/// The deployment's one charter: the chats' and the forge's agent work's.
/// Its default spend holds its reserve floor.
#[must_use]
pub fn charter() -> engine::Charter {
    engine::Charter {
        name: None,
        parts: Box::new([]),
        rest: false,
        wake: jig_domain_tasks::WakePolicy::DEFAULT,
        documents: Box::new([]),
        number: 1,
        policy: engine::RunPolicy {
            instructions: b"Complete the task within its authority.".as_slice().into(),
            waiting: Duration::from_secs(1),
            resume: true,
            turns: 8,
            time: Duration::from_secs(60),
            reserve_turns: 1,
            reserve_time: Duration::from_secs(10),
            model: engine::Model {
                provider: 1,
                program: None,
                dialect: 3,
                endpoint: 1,
                name: b"scripted".as_slice().into(),
                cache_life_ms: 0,
                window: 1024,
                output: 1024,
                input_price: 1,
                cached_price: 1,
                cache_write_price: None,
                output_price: 1,
                price_unit: 1000,
                efforts: Box::new([]),
                effort: None,
                speeds: Box::default(),
                speed: None,
            },
            alternatives: Box::new([]),
            subagents: None,
            later: None,
            inspect: true,
            modify: true,
            shell: true,
            agents: true,
            call_timeout: Duration::from_secs(10),
            tools: engine::RunPolicy::EVERY_FAMILY,
        },
        hosts: fleet::Kinds::Workers,
        spend: 100,
    }
}

/// Store latency and a lost-completion cut are deterministic world inputs.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Settings {
    /// Deterministic child seed, replayed with the same external stimuli.
    pub seed: u64,
    /// Iterations a submitted commit waits before the fake store applies it.
    pub commit_delay: u32,
    /// Iterations a captured page waits before its load terminal arrives.
    pub page_delay: u32,
    /// Lose the first turn's commit completion and restart while the worker retains it.
    pub restart: bool,
    /// World script cuts after the final ended/financial transaction is applied
    /// before its completion or ACK/result release; mutually exclusive with
    /// `restart`. The retained worker answer recovers through the real root
    /// routes; reading the result after the cut is the core's.
    pub terminal_restart: bool,
    /// Drain observational child facts or leave their tiny queues saturated.
    pub facts: bool,
}

impl Settings {
    /// The required commit-cut restart story with tiny one-row pages.
    #[must_use]
    pub const fn calm(seed: u64) -> Settings {
        Settings { seed, commit_delay: 0, page_delay: 0, restart: true, terminal_restart: false, facts: true }
    }

    /// Script one final-commit process cut and one extra worker terminal resend;
    /// the fake checks unchanged durable rows after the cut.
    #[must_use]
    pub const fn terminal(seed: u64) -> Settings {
        Settings { seed, commit_delay: 0, page_delay: 0, restart: false, terminal_restart: true, facts: true }
    }
}

// The outside worker makes two recovery sends in order: its retained answer,
// then one explicit post-ACK resend. This transport sequence is independent
// of the person's one authenticated result request.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum TerminalRecovery {
    NotRequested,
    AwaitingRetainedAck,
    AwaitingReplayAck,
    Complete,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub(crate) enum Story {
    #[default]
    Report,
    Chat,
}

/// Complete frozen world state between iterations; only the store and scripts
/// outlive replacement of the root process.
#[derive(Hash, Debug)]
pub struct World {
    ends: crate::ends::Ends,
    settings: Settings,
    story: Story,
    domain: engine::Domain,
    environment: Env<engine::Limits>,
    out: Queue<engine::Request>,
    events: VecDeque<(u32, engine::Event)>,
    /// Durable ordered fake store shared with the journal/load worlds.
    pub store: Store,
    /// Independent expectations derived from person and worker inputs.
    pub referee: WalkingReferee,
    finding: Option<String>,
    checks: crate::checks::Checks,
    bound_steps: u32,
    /// Deterministic outside observations, excluding optional diagnostic facts.
    /// Keep each line at its final length for the counted walking world.
    pub trace: Vec<Box<str>>,
    /// Exact number of injected process restarts.
    pub restarts: u32,
    /// Real paged store loads made by the root, including restart restoration.
    pub pages: u32,
    iteration: u32,
    commit_wait: u32,
    person_sent: bool,
    session: Option<u64>,
    assignment: Option<engine::Assignment>,
    pending_turn: Option<u32>,
    pending_answer: bool,
    terminal_recovery: TerminalRecovery,
    recovery_clock_offset: u64,
    terminal_snapshot: Option<BTreeMap<temper_engine_domain::Key, Record>>,
    protocol: Protocol,
    period_sent: bool,
}

impl World {
    /// Construct the real children and schedule startup plus an empty worker hello.
    #[must_use]
    pub fn new(settings: Settings) -> World {
        Self::start(settings, Story::Report)
    }

    /// Run a Finite conversation: finish parks it and the person cancels it.
    #[must_use]
    pub fn conversation(settings: Settings) -> World {
        assert!(!settings.terminal_restart, "this cut crosses a Finite report's finish");
        Self::start(settings, Story::Chat)
    }

    fn start(settings: Settings, scenario: Story) -> World {
        assert!(!(settings.restart && settings.terminal_restart), "one chosen process cut per story");
        let limits = limits();
        let store = crate::fixtures::restored_store(config(settings.seed), &limits);
        Self::over(settings, store, scenario)
    }

    fn over(settings: Settings, store: Store, scenario: Story) -> World {
        let limits = limits();
        let config = config(settings.seed);
        let mut ends = crate::ends::Ends::new(settings.seed, crate::ends::OPENING);
        ends.restarted(Time::ZERO);
        let mut world = World {
            ends,
            domain: engine::Domain::new(config, &limits).expect("valid engine configuration"),
            environment: Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
            out: Queue::uncapped(),
            events: VecDeque::new(),
            store,
            referee: WalkingReferee::new(scenario),
            finding: None,
            checks: crate::checks::Checks::new(settings.seed),
            bound_steps: 0,
            trace: Vec::new(),
            restarts: 0,
            pages: 0,
            iteration: 0,
            commit_wait: 0,
            person_sent: false,
            session: None,
            assignment: None,
            pending_turn: None,
            pending_answer: false,
            terminal_recovery: TerminalRecovery::NotRequested,
            recovery_clock_offset: 0,
            terminal_snapshot: None,
            protocol: Protocol::default(),
            period_sent: false,
            settings,
            story: scenario,
        };
        world.queue(engine::Event::Restart { pending: world.store.pending_generation }, 0);
        world.hello();
        world
    }

    fn queue(&mut self, event: engine::Event, delay: u32) {
        self.events.push_back((self.iteration + delay + 1, event));
    }

    fn hello(&mut self) {
        let hosting: Box<[Hosting]> = match self.assignment.as_ref() {
            Some(assignment) => Box::new([protocol::hosting(
                assignment.task,
                assignment.attempt,
                if self.pending_answer { Phase::Answered } else { Phase::Active },
            )]),
            None => Box::new([]),
        };
        self.queue(protocol::hello(Token::new(7), hosting), 0);
    }

    fn turn(&mut self, number: u32) {
        let assignment = self.assignment.as_ref().expect("script has its real assignment");
        let (_, cumulative, transcript) = TURNS.iter().find(|(turn, _, _)| *turn == number).expect("scripted turn");
        let event =
            protocol::turn(Token::new(7), assignment.task, assignment.attempt, number, *cumulative, None, transcript);
        self.pending_turn = Some(number);
        self.queue(event, 0);
    }

    fn restart(&mut self, terminal: bool) {
        self.ends.restarted(self.environment.now);
        assert!(self.store.pending.is_empty(), "cut has no later submitted commit");
        self.domain = engine::Domain::new(config(self.settings.seed), &self.environment.limits)
            .expect("valid engine configuration");
        self.events.clear();
        self.restarts += 1;
        self.trace.push(
            if terminal {
                "restart after durable terminal/result, before completion"
            } else {
                "restart after durable turn, before completion"
            }
            .into(),
        );
        self.queue(engine::Event::Restart { pending: self.store.pending_generation }, 0);
        self.hello();
    }

    /// Drive one iteration and retain its first referee finding.
    pub fn iterate(&mut self) {
        self.iterate_inner();
        if self.ends.awaiting_open() && self.domain.ready() {
            self.ends.opened(self.environment.now);
        }
        if let Err(finding) = self.ends.step(self.environment.now, &self.store)
            && self.finding.is_none()
        {
            self.finding = Some(finding);
        }
    }

    /// Drive one up/ready/timer/reclaim iteration and independent fake effects.
    #[expect(clippy::too_many_lines, reason = "one scripted iteration includes each journal release pass")]
    fn iterate_inner(&mut self) {
        if self.finding.is_some() {
            return;
        }
        if self.events.is_empty()
            && self.out.is_empty()
            && self.store.idle()
            && self.domain.quiescent()
            && let Err(finding) = self.checks.quiet(&self.domain, self.environment.now, u64::from(self.iteration))
        {
            self.finding = Some(finding);
            return;
        }
        self.iteration += 1;
        let mut at = Time::from_nanos(u64::from(self.iteration) * 1_000_000 + self.recovery_clock_offset);
        if let Some(bound) = self.checks.next_bound().filter(|bound| *bound < at) {
            if self.environment.now >= bound
                && self.quiet()
                && let Err(finding) = self.checks.step(at, u64::from(self.iteration))
            {
                self.finding = Some(finding);
                return;
            }
            at = bound.max(self.environment.now);
            self.bound_steps += 1;
            if self.bound_steps > 600 {
                self.finding = Some(format!(
                    "seed {}: at {} ns, iteration {}: engine bound drain: immediate work did not drain in 600 steps",
                    self.settings.seed,
                    at.as_nanos(),
                    self.iteration
                ));
                return;
            }
        } else {
            self.bound_steps = 0;
        }
        self.environment.now = at;
        self.environment.wall = Wall::from_nanos(at.as_nanos());
        if let Err(finding) = self.checks.step(self.environment.now, u64::from(self.iteration)) {
            self.finding = Some(finding);
            return;
        }
        crate::poll(&mut self.domain, &self.environment, &mut self.out);
        self.observe();
        if self.finding.is_some() {
            return;
        }
        if self.events.front().is_some_and(|(due, _)| *due <= self.iteration) {
            let (_, event) = self.events.pop_front().expect("due input");
            if !crate::waits_for_start(&self.domain, &event) {
                self.trace.push(format!("input {event:?}").into_boxed_str());
            }
            if crate::waits_for_start(&self.domain, &event) {
                self.queue(event, 0);
            } else {
                let event = self.protocol.arrival(event, &self.domain, &self.environment.limits);
                engine::step(&mut self.domain, &self.environment, event);
            }
            engine::release(&mut self.domain, &self.environment, &mut self.out);
            self.observe();
            if self.finding.is_some() {
                return;
            }
        }
        engine::fire(&mut self.domain, &self.environment);
        engine::release(&mut self.domain, &self.environment, &mut self.out);
        self.observe();
        if self.finding.is_some() {
            return;
        }
        if self.settings.facts {
            self.domain.drain_facts();
        }
        self.domain.reclaim();
        if !self.store.pending.is_empty() {
            if self.commit_wait > 0 {
                self.commit_wait -= 1;
            } else {
                let first_turn = self.store.pending.front().expect("pending commit").1.iter().any(
                    |write| matches!(write, temper_engine_domain::Write::Save(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Turn(turn)))) if turn.turn == 1),
                );
                let terminal = self.store.pending.front().expect("pending commit").1.iter().any(|write| {
                    matches!(
                        write,
                        temper_engine_domain::Write::Save(Record::Core(jig_domain_core::Record::Tasks(
                            tasks::Stored::Ended(_)
                        )))
                    )
                });
                let number = self.store.apply();
                self.trace.push(format!("applied {number}").into_boxed_str());
                self.commit_wait = self.settings.commit_delay;
                if self.settings.restart && self.restarts == 0 && first_turn {
                    self.restart(false);
                } else if self.settings.terminal_restart && self.restarts == 0 && terminal {
                    self.referee.terminal_cut(&self.store.rows).expect("durable terminal before any ACK/result");
                    self.terminal_snapshot = Some(self.store.rows.clone());
                    self.restart(true);
                } else {
                    self.queue(engine::Event::Store(engine::StoreInput::Committed { number, fill: 0 }), 0);
                }
            }
        }
        if let Some(snapshot) = &self.terminal_snapshot {
            for (key, row) in snapshot {
                if !matches!(
                    key,
                    temper_engine_domain::Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Deployment))
                ) {
                    assert_eq!(
                        self.store.rows.get(key),
                        Some(row),
                        "terminal recovery preserves committed task and charge"
                    );
                }
            }
        }
        // The deployment's first period, at its first start
        // (`testing/jig-test-service/src/engine.rs`).
        if self.domain.ready() && !self.period_sent {
            self.period_sent = true;
            self.queue(
                engine::Event::Party(engine::PartyInput::Period { project: 1, period: 1, budget: 1000, next: None }),
                0,
            );
        }
        if self.domain.ready() && self.period_sent && !self.person_sent {
            self.person_sent = true;
            self.queue(
                engine::Event::Party(engine::PartyInput::SignedIn {
                    until: None,
                    held: None,
                    reply_to: ReplyTo::new(Token::new(101)),
                    identity: people::Identity {
                        key: temper_engine_domain_forge::user_key(1, 7_u64),
                        login: b"person".as_slice().into(),
                        name: b"Person".as_slice().into(),
                    },
                }),
                0,
            );
        }
        if self.restarts != 0
            && self.domain.ready()
            && self.pending_turn == Some(1)
            && !self.events.iter().any(|(_, event)| {
                matches!(
                    event,
                    engine::Event::Worker(engine::WorkerInput::Link {
                        link: engine::Link::Up { up: host::LinkUp::Turn { .. }, .. },
                        ..
                    })
                )
            })
        {
            self.turn(1);
        }
        if self.settings.terminal_restart
            && self.restarts == 1
            && self.domain.ready()
            && self.terminal_recovery == TerminalRecovery::NotRequested
        {
            self.terminal_recovery = TerminalRecovery::AwaitingRetainedAck;
            self.answer();
        }
        if self.terminal_recovery != TerminalRecovery::NotRequested
            && self.recovery_clock_offset == 0
            && !self.events.iter().any(|(_, event)| {
                matches!(
                    event,
                    engine::Event::Worker(engine::WorkerInput::Link {
                        link: engine::Link::Up { up: host::LinkUp::Answer { .. }, .. },
                        ..
                    })
                )
            })
        {
            // The retained answer has reached the loaded fleet. Advance the
            // external clock past its five-second grace, staying within the
            // person's sixty-second session and account validity.
            self.recovery_clock_offset = 6_000_000_000;
        }
        if self.events.is_empty()
            && self.out.is_empty()
            && self.store.idle()
            && self.domain.quiescent()
            && let Err(finding) = self.checks.quiet(&self.domain, self.environment.now, u64::from(self.iteration))
        {
            self.finding = Some(finding);
        }
    }

    fn answer(&mut self) {
        let assignment = self.assignment.as_ref().expect("worker retains terminal claim");
        let (task, attempt) = (assignment.task, assignment.attempt);
        self.pending_answer = true;
        let end = tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: REPORT.into() },
            cancel_delegates: false,
        };
        let event = self.protocol.answer(Token::new(7), task, attempt, FINAL_SPEND, end, engine::Parts::none());
        self.queue(event, 0);
    }

    fn close_chat(&mut self, task: u64) {
        self.queue(
            engine::Event::Party(engine::PartyInput::Act {
                act: Box::new(jig_domain_contract::ops::Act::one(
                    jig_domain_contract::ops::Actor::Party {
                        reply: ReplyTo::new(Token::new(103)),
                        sign_in: self.session.expect("requester signed in"),
                        key: [6; 16],
                    },
                    jig_domain_contract::requests::ApplicationScope::Project(1),
                    jig_domain_contract::ops::Op::Cancel { task, reason: CLOSE_REASON.into(), grace: None },
                )),
                carrying: None,
                models: Box::new([]),
                kinds: Box::new([]),
            }),
            0,
        );
    }

    #[expect(clippy::too_many_lines, reason = "one collection pass routes the world’s finite peers")]
    fn observe(&mut self) {
        while let Some(request) = self.out.pop() {
            self.trace.push(format!("output {request:?}").into_boxed_str());
            let request = match self.protocol.play(request) {
                Ok(events) => {
                    for event in events {
                        self.queue(event, 0);
                    }
                    continue;
                }
                Err(request) => *request,
            };
            match request {
                engine::Request::ToChild(released) => self.queue(engine::Event::Released(released), 0),
                engine::Request::Store(engine::StoreRequest::Catalogue { names }) => self.store.catalogue(names),
                engine::Request::Store(engine::StoreRequest::Switch) => {
                    let answer = self.store.switch();
                    self.queue(engine::Event::Store(answer), 0);
                }
                engine::Request::Store(engine::StoreRequest::Commit { number, writes }) => {
                    if self.terminal_snapshot.is_some() {
                        assert_eq!(writes.len(), 2, "terminal restart has only its start mark");
                        assert!(writes.contains(&engine::Write::Wires));
                        assert!(writes.iter().any(|write| matches!(
                            write,
                            engine::Write::Save(Record::Core(jig_domain_core::Record::Core(
                                jig_domain_core::CoreRecord::Deployment(_)
                            )))
                        )));
                    }
                    self.referee.commit(&writes).expect("independent transaction referee");
                    if self.store.pending.is_empty() {
                        self.commit_wait = self.settings.commit_delay;
                    }
                    self.store.pending.push_back((number, writes));
                }
                engine::Request::Store(engine::StoreRequest::PartRead { waiter, range }) => {
                    let result = self.store.read(range);
                    self.queue(engine::Event::Store(engine::StoreInput::PartLoaded { waiter, result }), 0);
                }
                engine::Request::Store(engine::StoreRequest::Engine(
                    engine_store::Out::Switch
                    | engine_store::Out::Load { range: engine_store::Range::Start { .. }, .. },
                )) => {
                    unreachable!("start requests use the bounded page and switch adapter");
                }
                engine::Request::Store(engine::StoreRequest::Engine(engine_store::Out::Load {
                    load,
                    range:
                        range @ (engine_store::Range::Read(_)
                        | engine_store::Range::Record(_)
                        | engine_store::Range::Proposal { .. }
                        | engine_store::Range::Output { .. }
                        | engine_store::Range::Notes(_)),
                })) => {
                    let result = self.store.load(range);
                    self.queue(
                        engine::Event::Store(engine::StoreInput::Engine(engine_store::In::Loaded { load, result })),
                        0,
                    );
                }
                engine::Request::Store(engine::StoreRequest::Engine(engine_store::Out::Load {
                    load,
                    range: engine_store::Range::Window { task, from },
                })) => {
                    let pages = self.store.window(load, task, from);
                    for answer in pages {
                        self.queue(engine::Event::Store(engine::StoreInput::Engine(answer)), self.settings.page_delay);
                    }
                }
                engine::Request::Store(engine::StoreRequest::Load { owner, range, after, most, .. }) => {
                    self.pages += 1;
                    let (rows, next) = self.store.page(&range, after.as_ref(), most);
                    for missing in self.store.take_missing(owner) {
                        self.queue(engine::Event::Store(missing), self.settings.page_delay);
                    }
                    self.queue(
                        engine::Event::Store(engine::StoreInput::Loaded { owner, rows, next }),
                        self.settings.page_delay,
                    );
                }
                engine::Request::Worker(engine::WorkerRequest::Deliver(delivery))
                | engine::Request::Party(engine::PartyRequest::Deliver(delivery)) => self.delivery(delivery),
                engine::Request::Worker(engine::WorkerRequest::Settings(_))
                | engine::Request::Start { .. }
                | engine::Request::StartRefused { .. } => {}
                engine::Request::Stop => panic!("walking story stopped: {:?}", self.trace),
                other @ (engine::Request::Worker(_)
                | engine::Request::Party(_)
                | engine::Request::Account(_)
                | engine::Request::LimitSettingsCommitted { .. }
                | engine::Request::ForgeKept(_)
                | engine::Request::ForgeGone { .. }
                | engine::Request::ChoosePlace { .. }
                | engine::Request::BoxGroup { .. }
                | engine::Request::PlaygroundActs { .. }
                | engine::Request::ResetAct { .. }
                | engine::Request::BoxRemove { .. }
                | engine::Request::Connect { .. }
                | engine::Request::Replace { .. }
                | engine::Request::Manifest { .. }
                | engine::Request::AdoptAccess { .. }
                | engine::Request::WelcomeRepository { .. }
                | engine::Request::Reachable { .. }
                | engine::Request::LinkStart { .. }
                | engine::Request::LinkFinish { .. }
                | engine::Request::Install { .. }
                | engine::Request::Accept { .. }
                | engine::Request::EraseCarried { .. }
                | engine::Request::MakingCopied { .. }
                | engine::Request::SetUp { .. }
                | engine::Request::Bound { .. }
                | engine::Request::Setup { .. }
                | engine::Request::Busy(_)
                | engine::Request::Unsettled(_)
                | engine::Request::Store(engine::StoreRequest::Checkpoint { .. })
                | engine::Request::Restarting { .. }
                | engine::Request::LayPlayground(_)
                | engine::Request::Drained
                | engine::Request::Forge { .. }) => panic!("unexpected walking output {other:?}"),
            }
            if self.finding.is_some() {
                return;
            }
        }
    }

    fn check_assignment(&self, channel: Token, assignment: &engine::Assignment) {
        assert_eq!(channel, Token::new(7));
        assert_eq!(assignment.run.placement, fleet::PlacementConstraint { channel, kind: fleet::HostKind::Worker });
        let Some(engine::Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::RunProof(proof)))) =
            self.store.rows.get(&engine::Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::RunProof(
                assignment.task,
            ))))
        else {
            panic!("assignment follows its durable proof")
        };
        assert_eq!(assignment.run.accounts, proof.accounts);
        assert_eq!(proof.placement, Some(channel));
        assert_eq!(assignment.run.sources.as_ref(), &[Some(assignment.grants[0].account)]);
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one exhaustive outside delivery adapter drives the finite authenticated script"
    )]
    fn delivery(&mut self, delivery: Delivery) {
        match delivery {
            Delivery::Push(_) => panic!("this story has no push devices"),
            Delivery::SourceSignedOut { .. } => panic!("this story issues no source sign-out"),
            Delivery::WebReply { reply: people::Reply::SignedIn { person, sign_in, .. }, .. } => {
                self.referee.signed_in(&self.store.rows, person, sign_in).expect("durable sign-in");
                self.session = Some(sign_in);
                self.queue(
                    engine::Event::Party(engine::PartyInput::Act {
                        act: Box::new({
                            let intent = walking_ask(self.story);
                            jig_domain_contract::ops::Act {
                                by: jig_domain_contract::ops::Actor::Party {
                                    reply: ReplyTo::new(Token::new(102)),
                                    sign_in,
                                    key: [5; 16],
                                },
                                scope: intent.scope,
                                ops: intent.ops,
                                compound: intent.compound,
                            }
                        }),
                        carrying: None,
                        models: Box::new([]),
                        kinds: Box::new([]),
                    }),
                    0,
                );
            }
            Delivery::WebReply {
                reply: people::Reply::Outcome(people::Outcome::Created { first: task, last, given }),
                ..
            } => {
                assert_eq!(task, last, "one template task");
                assert_eq!(given, Some(people::Given { task, amount: 500 }), "template funding receipt");
                self.referee.started(&self.store.rows, task).expect("atomic chat task and answer");
            }
            Delivery::WebReply { to, reply: people::Reply::Outcome(people::Outcome::Cancelled { task }) }
                if self.story == Story::Chat =>
            {
                assert_eq!(to, ReplyTo::new(Token::new(103)));
                self.referee.cancelled(&self.store.rows, task).expect("cancel reply follows durable close");
            }
            Delivery::Assigned { channel, assignment, fitted } => {
                self.check_assignment(channel, &assignment);
                self.referee
                    .assigned(&self.store.rows, &assignment, &fitted.charter)
                    .expect("committed claim and real brief");
                self.assignment = Some(*assignment);
                self.turn(1);
            }
            Delivery::Link { channel, down: host::LinkDown::TurnKept { run, attempt, turn } } => {
                assert_eq!(channel, Token::new(7));
                self.referee
                    .turn_ack(&self.store.rows, run.raw(), attempt.raw(), turn)
                    .expect("durable atomic turn ACK");
                if self.pending_turn != Some(turn) {
                    return;
                }
                self.pending_turn = None;
                if turn == 1 {
                    self.turn(2);
                } else {
                    self.answer();
                }
            }
            Delivery::Link { channel, down: host::LinkDown::Acknowledge { run, attempt } } => {
                assert_eq!(channel, Token::new(7));
                let (task, attempt) = (run.raw(), attempt.raw());
                self.pending_answer = false;
                match self.terminal_recovery {
                    TerminalRecovery::AwaitingReplayAck => {
                        self.referee
                            .replayed_answer_ack(&self.store.rows, task, attempt)
                            .expect("fenced duplicate answer receives ACK without another terminal");
                        self.terminal_recovery = TerminalRecovery::Complete;
                    }
                    TerminalRecovery::NotRequested | TerminalRecovery::AwaitingRetainedAck => {
                        self.referee
                            .answer_ack(&self.store.rows, task, attempt)
                            .expect("priced terminal durable before ACK");
                        if self.settings.terminal_restart {
                            self.terminal_recovery = TerminalRecovery::AwaitingReplayAck;
                            self.answer();
                        } else if self.story == Story::Chat {
                            self.close_chat(task);
                        }
                    }
                    TerminalRecovery::Complete => panic!("ACK after both scripted sends completed"),
                }
            }
            Delivery::Link { channel, down: host::LinkDown::Cancel { run, attempt } } => {
                let assignment = self.assignment.as_ref().expect("retained worker answer");
                assert_eq!(channel, Token::new(7));
                assert_eq!((run.raw(), attempt.raw()), (assignment.task, assignment.attempt));
                assert!(self.terminal_snapshot.is_some(), "only a committed terminal has no adopted claim");
            }
            Delivery::Providers(..)
            | Delivery::WorkerFigures { .. }
            | Delivery::Link { down: host::LinkDown::Grant { .. }, .. } => {}
            Delivery::PartBusy { .. } | Delivery::OutputBusy { .. } => {
                unreachable!("this caller sends no parts or output")
            }
            Delivery::TurnBusy { turn, .. } => self.turn(turn),
            Delivery::Result { person, task, words } => {
                if let Err(why) = self.referee.result(&self.store.rows, person, task, &words) {
                    self.finding.get_or_insert_with(|| format!("committed result reaches person once: {why:?}"));
                }
            }
            Delivery::PlaygroundNote { .. }
            | Delivery::Host(_)
            | Delivery::AssignedJob { .. }
            | Delivery::ModelGiven { .. }
            | Delivery::Link { .. }
            | Delivery::ForgeCall { .. }
            | Delivery::Bound { .. }
            | Delivery::Procedure { .. }
            | Delivery::Application { .. }
            | Delivery::Forges { .. }
            | Delivery::Bases { .. }
            | Delivery::ForgeDocument { .. }
            | Delivery::Trials { .. }
            | Delivery::Ways { .. }
            | Delivery::Approvals { .. }
            | Delivery::Panel { .. }
            | Delivery::WebReply { .. }
            | Delivery::CarriedUnused { .. }
            | Delivery::ForgeRead { .. }
            | Delivery::Read { .. }
            | Delivery::PartLoad { .. }
            | Delivery::EngineStore(_)
            | Delivery::Public { .. }
            | Delivery::Document { .. }
            | Delivery::WatchEnded { .. }
            | Delivery::Restarting { .. }
            | Delivery::LimitSettingsCommitted { .. }
            | Delivery::Drained
            | Delivery::Refuse { .. } => {
                panic!("unexpected walking delivery {delivery:?}")
            }
            Delivery::Resume(_)
            | Delivery::ProjectMade { .. }
            | Delivery::RoleActed { .. }
            | Delivery::ProjectReleased { .. }
            | Delivery::FindingsOwned { .. }
            | Delivery::ForgeCommitted { .. }
            | Delivery::MilestoneNext { .. }
            | Delivery::TakeForgeAdoption { .. }
            | Delivery::Hosting(_)
            | Delivery::Load { .. } => {
                panic!("internal handoff leaked to world")
            }
        }
    }

    /// Close this story through the shared cold restart oracle.
    pub fn close(&mut self) {
        self.run();
        self.ends.close(self.environment.now, &self.store).unwrap_or_else(|finding| panic!("{finding}"));
        crate::oracle::close_world(
            &mut self.domain,
            &self.environment,
            &mut self.store,
            &mut self.protocol,
            config(self.settings.seed),
        )
        .unwrap_or_else(|finding| panic!("{finding}"));
    }

    /// Settle every obligation within a deterministic iteration bound.
    pub fn run(&mut self) {
        self.try_run().unwrap_or_else(|finding| panic!("{finding}"));
    }

    /// Return the run's first result-delivery finding or failure to settle.
    pub fn try_run(&mut self) -> Result<(), String> {
        for _ in 0..600 {
            self.check_finding()?;
            if self.settled() {
                return self.ends.close(self.environment.now, &self.store);
            }
            self.iterate();
        }
        self.check_finding()?;
        Err(format!("walking story did not settle: {:?}", self.trace))
    }

    fn quiet(&self) -> bool {
        self.events.is_empty() && self.out.is_empty() && self.store.idle() && self.domain.quiescent()
    }

    fn check_finding(&self) -> Result<(), String> {
        if let Some(finding) = &self.finding {
            return Err(finding.clone());
        }
        Ok(())
    }

    fn settled(&self) -> bool {
        self.finding.is_none()
            && (if self.settings.terminal_restart { self.referee.done_after_cut() } else { self.referee.done() })
            && (!self.settings.terminal_restart
                || (self.terminal_recovery == TerminalRecovery::Complete && self.referee.terminal_replay_done()))
            && !self.pending_answer
            && self.events.is_empty()
            && self.store.pending.is_empty()
            && self.out.is_empty()
            && self.domain.quiescent()
    }
}

/// Replay every frozen root, child, store and pending script state in lockstep,
/// including diagnostic queues with identical observation settings
/// (domain/root.md, section 11; testing-strategy.md, section 6).
#[must_use]
pub fn run_replayed(settings: Settings) -> World {
    let mut first = World::new(settings);
    // Each world owns its store; only the common bootstrap is performed once.
    let mut replay = World::over(settings, first.store.fork(), first.story);
    for _ in 0..600 {
        if first.settled() {
            assert!(replay.settled());
            same_text(&first, &replay, &format_args!("settled walking: {settings:?}"));
            first.close();
            replay.close();
            return first;
        }
        first.iterate();
        first.check_finding().unwrap_or_else(|finding| panic!("{finding}"));
        replay.iterate();
        replay.check_finding().unwrap_or_else(|finding| panic!("{finding}"));
        // Compare the accumulated trace directly: formatting its strings anew
        // at every iteration only repeats an exact comparison of the same data.
        let first_trace = std::mem::take(&mut first.trace);
        let replay_trace = std::mem::take(&mut replay.trace);
        assert_eq!(first_trace, replay_trace, "trace at iteration {}", first.iteration);
        same_digest(&first, &replay, &format_args!("walking iteration {}: {settings:?}", first.iteration));
        first.trace = first_trace;
        replay.trace = replay_trace;
    }
    panic!("walking replay did not settle");
}

#[cfg(test)]
mod tests {
    use super::{Settings, World};
    use crate::walking_referee::REPORT;
    use skein_lib::Queue;
    use temper_engine_domain::{Delivery, PartyRequest, Request};

    #[test]
    fn a_queued_late_result_prevents_settlement_and_reaches_the_referee() {
        let mut world = World::new(Settings::calm(66));
        world.run();
        let person = world.referee.person().expect("story's person");
        let task = world.assignment.as_ref().expect("script retained assignment").task;
        world.out = Queue::uncapped();
        world.out.push(Request::Party(PartyRequest::Deliver(Delivery::Result { person, task, words: REPORT.into() })));
        assert!(!world.settled(), "queued outward work cannot be hidden by completed story counters");
        let finding = world.try_run().expect_err("late duplicate result reaches the referee");
        assert_eq!(finding, "committed result reaches person once: \"person received result twice\"");
        assert!(!world.settled(), "a refused result cannot settle the world");
        assert_eq!(world.try_run(), Err(finding), "the world keeps its first finding");
    }
}

mod creating;
pub use creating::{as_report, chat, configured_chat, goal, goal_from};

pub(crate) fn walking_ask(story: Story) -> people::PartyIntent {
    let ask = chat(1, QUESTION);
    // The report recovery stories exercise a Finite task outside a conversation.
    if story == Story::Chat { ask } else { as_report(ask) }
}

fn provider_setting() -> jig_domain_core::settings::ProviderSetting {
    use jig_domain_core::settings::{Endpoint, EndpointAddress, Provider, ProviderSetting, Transport};
    ProviderSetting {
        provider: Provider {
            number: 1,
            name: b"Scripted".as_slice().into(),
            endpoint: Some(ENDPOINT_NAME.into()),
            direct: None,
            list: None,
            signed_in_plan: false,
            manage_usage: None,
            sign_in: None,
            keys: false,
            programs: Box::new([]),
        },
        endpoints: Box::new([Endpoint {
            number: 1,
            name: ENDPOINT_NAME.into(),
            provider: b"Scripted".as_slice().into(),
            dialect: 3,
            program: None,
            address: EndpointAddress::Socket(::core::net::SocketAddr::from(([127, 0, 0, 1], 8080))),
            transport: Transport::Plaintext,
            headers: Box::new([]),
            connect: Duration::from_millis(10_000),
            handshake: Duration::from_millis(10_000),
        }]),
        withdrawn: false,
    }
}
