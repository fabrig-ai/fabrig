//! The forge connector and real component against the fake forge through bytes.
use crate::fixtures;
use skein_fake_forge_domain::{self as forge, api as raw};
use skein_fake_forge_forgejo::{Faults, Route, Tally};
use skein_forge_connection::Component;
use skein_forge_kit::joint::{self, Joint, REPO, Record};
use skein_lib::{Duration, Env, List, Map, Queue, ReplyTo, Time, Token, Wall};
use std::collections::{BTreeMap, BTreeSet};
use temper_engine_domain_forge as top;
use temper_engine_forge_world::{LIMITS, changes::branch_name, translate::commit};

const PROJECT: u32 = 5;
const LANDING_FILE: &[u8] = b".temper/landing.toml";
// The scripted procedures supply CI and update waits without a standing review gate.
const NEUTRAL_LANDING: &[u8] = b"\
[[rules]]\n\
pattern = { segments = ['branch'], last = 'exact', value = 'fixture-uncovered' }\n\
enforce = false\nci = false\nup_to_date = false\n";

/// A candidate base read (main tip or any Checks): send time, request, returned branch commit.
pub type BaseRead = (Wall, skein_forge::api::Read, Option<skein_forge::api::Commit>);

/// A top, transport, fake service and independently scripted people.
pub struct Protocol {
    top: top::Domain,
    env: Env<top::Limits>,
    joint: Joint,
    top_out: Queue<top::Request>,
    stored: Map<top::Key, top::Stored>,
    seen: List<top::Request>,
    pending: BTreeMap<u64, (u64, Token, bool, Option<usize>)>,
    base_reads: Vec<BaseRead>,
    answered: BTreeSet<u64>,
    serial: u64,
    generation: u64,
    seed: u64,
    fixture: fixtures::Fixture,
    writes: u32,
    calls: u32,
    costs: u64,
    /// Whether requests, answers and events are scanned for the API token as they pass.
    watching: bool,
    secrets_kept: bool,
    item_pages: Vec<u64>,
    item_start: u64,
    request_times: Vec<Wall>,
    observation_times: Vec<Wall>,
    hints_forwarded: usize,
    merge_cut: Option<usize>,
    cut_taken: bool,
    cut_call: Option<(u64, skein_forge::api::Repository, skein_forge::api::Write)>,
}
impl Protocol {
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self::cutting(seed, 0, Faults { reset: 0, drop: 0, server_error: 0 })
    }
    #[must_use]
    pub fn cutting(seed: u64, chance: u32, faults: Faults) -> Self {
        let mut config = fixtures::protocol_config();
        config.faults = faults;
        let checks = joint::checks(1000);
        let joint = Joint::with(
            seed,
            chance,
            config,
            fixtures::protocol_limits(),
            fixtures::writer_settings(),
            fixtures::protocol_shared(),
            checks.clone(),
        );
        Self::with_limits(seed, joint, fixtures::FORGEJO, &LIMITS, checks, false)
    }
    #[must_use]
    pub fn github(seed: u64) -> Self {
        Self::github_with_checks(seed, joint::checks(1000))
    }
    #[must_use]
    pub fn github_with_checks(seed: u64, checks: raw::Checks) -> Self {
        Self::github_with_limits(seed, checks, &LIMITS)
    }
    /// A GitHub content-cued repair with a 4 KiB job log in the fake's repository.
    #[must_use]
    pub fn github_with_check_log(seed: u64, checks: raw::Checks) -> Self {
        Self::github_fixture(seed, checks, &LIMITS, fixtures::protocol_limits(), Some(4_096), None)
    }
    /// The same GitHub world with a story's explicit domain limits.
    #[must_use]
    pub fn github_with_limits(seed: u64, checks: raw::Checks, limits: &top::Limits) -> Self {
        Self::github_fixture(seed, checks, limits, fixtures::protocol_limits(), None, None)
    }

    /// A GitHub story that waits an hour or more for its CI and reads none of the idle polls on the way:
    /// the client's timed reads and the delivery log are polled every `pace` instead of every five seconds,
    /// the story's other limits kept. The verdict is still found by the next poll, so `pace` must stay
    /// below the time the story allows after the verdict.
    #[must_use]
    pub fn github_idling(seed: u64, checks: raw::Checks, limits: &top::Limits, pace: Duration) -> Self {
        let mut limits = *limits;
        limits.client.poll = pace;
        limits.client.poll_max = pace;
        limits.client.slow = pace;
        let bounds = skein_forge_connection::Limits { log_poll: pace, ..fixtures::protocol_limits() };
        Self::github_fixture(seed, checks, &limits, bounds, None, None)
    }

    /// Hook the GitHub repository into the App's delivery log, with no listener.
    #[must_use]
    pub fn github_with_delivery_log(
        seed: u64,
        checks: raw::Checks,
        limits: &top::Limits,
        deliveries: skein_fake_forge_github::delivery::Config,
    ) -> Self {
        Self::github_fixture(seed, checks, limits, fixtures::protocol_limits(), None, Some(deliveries))
    }

    fn github_fixture(
        seed: u64,
        checks: raw::Checks,
        limits: &top::Limits,
        bounds: skein_forge_connection::Limits,
        content_bytes: Option<u32>,
        deliveries: Option<skein_fake_forge_github::delivery::Config>,
    ) -> Self {
        let hooked = deliveries.is_some();
        let settings = fixtures::github_protocol_settings();
        let shared = fixtures::protocol_shared();
        let fake_checks = content_bytes.map_or_else(|| checks.clone(), |_| joint::checks(1000));
        let mut joint = match deliveries {
            Some(deliveries) => {
                Joint::github_with_delivery_log(seed, 0, bounds, settings, shared, fake_checks, deliveries)
            }
            None => Joint::github(seed, 0, bounds, settings, shared, fake_checks),
        };
        if let Some(content_bytes) = content_bytes {
            joint.fake_env.limits.limits.content_bytes = content_bytes;
        }
        Self::with_limits(seed, joint, fixtures::GITHUB, limits, checks, hooked)
    }
    /// The Forgejo world with a story's explicit domain limits; the component's
    /// shared bounds follow their client limits.
    #[must_use]
    pub fn forgejo_with_limits(seed: u64, limits: &top::Limits) -> Self {
        let checks = joint::checks(1000);
        let joint = Joint::with(
            seed,
            0,
            fixtures::protocol_config(),
            fixtures::limits_for(&limits.client),
            fixtures::writer_settings(),
            fixtures::protocol_shared_for(&limits.client),
            checks.clone(),
        );
        Self::with_limits(seed, joint, fixtures::FORGEJO, limits, checks, false)
    }
    /// Long Actions CI, with optional signed webhook transport.
    #[must_use]
    pub fn forgejo_ci(seed: u64, limits: &top::Limits, hearing: bool, jobs: u32) -> Self {
        let mut config = fixtures::protocol_config();
        config.max_response_items = 32;
        let mut settings = fixtures::writer_settings();
        if hearing {
            let hooked = skein_forge_kit::fixtures::hook_settings();
            settings.webhooks = hooked.webhooks;
            settings
                .forges
                .get_mut(0)
                .expect("forge")
                .access
                .as_mut()
                .expect("access")
                .webhook_secret
                .clone_from(&hooked.forges.get(0).expect("forge").access.as_ref().expect("access").webhook_secret);
            config.hooks = skein_forge_kit::fixtures::hooked_protocol_config().hooks;
        }
        let mut checks = joint::checks(1000);
        checks.contexts = (0..jobs).map(|job| format!("job-{job}").into_bytes().into_boxed_slice()).collect();
        checks.latency_min = Duration::from_secs(600);
        checks.latency_max = Duration::from_secs(600);
        // The story supplies each end and its status separately, with no second
        // delivery of the same jobs from the fake's automatic CI timers.
        checks.silent = 1000;
        let mut component_limits = fixtures::limits_for(&limits.client);
        component_limits.inner = 64;
        let joint = Joint::with(
            seed,
            0,
            config,
            component_limits,
            settings,
            fixtures::protocol_shared_for(&limits.client),
            checks.clone(),
        );
        Self::with_limits(seed, joint, fixtures::FORGEJO, limits, checks, hearing)
    }
    /// One job's end, with its status independently scheduled by the story.
    pub fn job_end(&mut self, branch: &[u8], job: u32) {
        let commit = self.branch(branch);
        let context = format!("job-{job}");
        let reference = self.joint.domain.check_run(self.fixture.path, commit, context.as_bytes()).expect("job");
        self.joint.hook(forge::Request::Hook {
            head_moved: false,
            queue: None,
            repository: Box::from(self.fixture.path),
            change: raw::Change::Job,
            number: None,
            branch: None,
            commit: None,
            by: Some(1),
            body: None,
            ended: Some(raw::Ended { job: reference, commit, state: raw::Check::Passed, suite_completed: true }),
        });
    }
    pub fn job_status(&mut self, branch: &[u8], job: u32) {
        let context = format!("job-{job}").into_bytes().into_boxed_slice();
        let raw::Answer::Checks(rows) =
            self.external(raw::Op::Read(raw::Read::Checks { commit: self.branch(branch) }), self.fixture.writer)
        else {
            panic!("checks")
        };
        let link = rows.iter().find(|row| row.status.context == context).expect("job status").link.clone();
        self.external(
            raw::Op::Write(raw::Write::Status {
                commit: self.branch(branch),
                context,
                state: raw::Check::Passed,
                description: Box::new([]),
                link,
            }),
            self.fixture.writer,
        );
    }
    fn with_limits(
        seed: u64,
        mut joint: Joint,
        fixture: fixtures::Fixture,
        limits: &top::Limits,
        checks: raw::Checks,
        hooked: bool,
    ) -> Self {
        // The world reads the joint's facts, answers and observations, never its formatted events.
        joint.record = Record::Nothing;
        // Unlike a push, seeding the root tree neither starts CI nor moves its initial tip.
        let config = &mut joint.fake_env.limits;
        config.limits.content_bytes =
            config.limits.content_bytes.max(u32::try_from(NEUTRAL_LANDING.len()).expect("bounded fixture"));
        if hooked && fixture.kind == skein_forge_connection::settings::Kind::GitHub {
            // Room for main, the goal and its three changes, including their updated heads.
            config.limits.branches = 5;
            config.limits.statuses = 16;
            config.limits.files = 8;
            config.limits.content_bytes = config.limits.content_bytes.max(256);
        }
        joint.domain = forge::Domain::new(config, seed);
        forge::repository(
            &mut joint.domain,
            config,
            raw::Setup {
                id: REPO.repository,
                name: fixture.path.into(),
                default: b"main".as_slice().into(),
                tree: Box::new([raw::File { path: LANDING_FILE.into(), content: NEUTRAL_LANDING.into() }]),
                labels: Box::default(),
                workflows: Box::default(),
                checks,
                protection: None,
                hooked,
            },
        );
        forge::grant(&mut joint.domain, fixture.path, fixture.writer, raw::Permission::Admin);
        forge::grant(&mut joint.domain, fixture.path, 2, raw::Permission::Write);
        let mut world = Self {
            top: Self::top(seed, fixture.writer, limits),
            env: joint.env.with(*limits),
            joint,
            fixture,
            top_out: Queue::uncapped(),
            stored: Map::with_capacity(128),
            seen: List::with_capacity(256),
            pending: BTreeMap::new(),
            base_reads: Vec::new(),
            answered: BTreeSet::new(),
            serial: 0,
            generation: 1,
            seed,
            writes: 0,
            calls: 0,
            costs: 0,
            watching: true,
            secrets_kept: true,
            item_pages: Vec::new(),
            item_start: 0,
            request_times: Vec::new(),
            observation_times: Vec::new(),
            hints_forwarded: 0,
            merge_cut: None,
            cut_taken: false,
            cut_call: None,
        };
        world.accept_installations();
        world.event(top::Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        world.connected();
        world.watching = false;
        world
    }
    /// Scan everything that passes from now on for the API token, for `token_kept`.
    ///
    /// The scan formats each request, answer and event, so a world pays for it only when its
    /// story asks. The startup, which every world runs, is always scanned.
    pub fn watch_token(&mut self) {
        self.watching = true;
    }
    fn scan(&mut self, value: &impl core::fmt::Debug) {
        if self.watching {
            self.secrets_kept &= fixtures::token_absent(value);
        }
    }
    /// Routing reports the fake's access after each start (temper/docs/design/domain/forge/adoption-connection.md, 1).
    fn connected(&mut self) {
        self.event(top::Event::Connection {
            forge: REPO.forge,
            state: top::Connection::Connected { id: self.fixture.writer, login: b"bot".as_slice().into() },
        });
    }

    fn accept_installations(&mut self) {
        if self.fixture.kind == skein_forge_connection::settings::Kind::GitHub {
            self.joint
                .action(skein_forge_connection::Request::Installations { forge: REPO.forge, accepted: Box::from([1]) });
        }
    }
    fn top(seed: u64, author: u64, limits: &top::Limits) -> top::Domain {
        top::Domain::new(
            limits,
            seed,
            temper_engine_domain_forge::Config {
                push: None,
                namespace: Box::from(b"world".as_slice()),
                writers: Box::new([skein_forge_client::Writer { forge: REPO.forge, author }]),
            },
            &[top::GitIdentity { forge: REPO.forge, credential: 1 }],
            &[top::Configured {
                number: REPO.forge,
                kind: top::Kind::Forgejo,
                mode: top::Mode::Connected,
                admin_connect: false,
                bot: Box::new([]),
                owned: None,
                git: Box::new([]),
                web: None,
                read_only: false,
                asked: false,
            }],
            false,
        )
        .expect("configured connector")
    }
    pub fn event(&mut self, event: top::Event) {
        self.scan(&event);
        top::step(&mut self.top, &self.env, event, &mut self.top_out);
        self.take_top();
        self.top.reclaim();
    }

    pub fn adopt(&mut self) {
        self.adopt_as(top::Role::Owned);
    }

    pub fn adopt_as(&mut self, role: top::Role) {
        for attempt in 0..8 {
            self.event(top::Event::Application {
                role: None,
                carried: None,
                request: Token::new(100 + attempt),
                token: Token::new(100 + attempt),
                retention: Duration::from_secs(60),
                ask: top::Ask::Adopt(top::Adoption {
                    project: PROJECT,
                    home: role != top::Role::Context,
                    forge: REPO.forge,
                    host: Box::from(&b"forge.example"[..]),
                    owner: Box::from(self.fixture.owner),
                    name: Box::from(self.fixture.name),
                    prefix: Box::from(&b"temper/"[..]),
                    role,
                    landing: Box::from(&b"main"[..]),
                    ci: true,
                    checks: Box::new([]),
                }),
            });
            self.run_for(1);
            if !self.stored.contains_key(&top::Key::Repository(REPO)) {
                self.run_for(30);
            }
            if self.stored.contains_key(&top::Key::Repository(REPO)) {
                if role != top::Role::Context {
                    self.read_home_landing();
                }
                return;
            }
            self.run_for(60); // The person can retry after the durable refusal expires.
        }
        panic!("the person could not adopt the fixture repository");
    }

    fn read_home_landing(&mut self) {
        let head = commit(self.branch(b"main"));
        for _ in 0..30 {
            if self.top.file_landing_rules(PROJECT).is_some_and(|(_, read)| read == head) {
                return;
            }
            self.run_for(1);
        }
        panic!("the protocol fixture's home landing was not read: {:?}", self.top.temper_revision(PROJECT));
    }

    #[must_use]
    pub fn wall(&self) -> Wall {
        self.env.wall
    }
    #[must_use]
    pub fn observations(&self) -> &[forge::Observation] {
        &self.joint.observations
    }
    /// Observations at the wall time of the fake's turn, not the owner's next wake.
    pub fn timed_observations(&self) -> impl Iterator<Item = (Wall, &forge::Observation)> {
        self.observation_times.iter().copied().zip(self.observations())
    }

    #[must_use]
    pub fn seen(&self) -> &[top::Request] {
        self.seen.as_slice()
    }
    pub fn take_seen(&mut self) -> Box<[top::Request]> {
        let taken = core::mem::replace(&mut self.seen, List::with_capacity(256));
        taken.into_boxed()
    }
    #[must_use]
    pub fn writes(&self) -> u32 {
        self.writes
    }
    #[must_use]
    pub fn calls(&self) -> u32 {
        self.calls
    }
    #[must_use]
    pub fn stored(&self) -> &Map<top::Key, top::Stored> {
        &self.stored
    }
    pub fn slow_calls(&mut self, delay: Duration) {
        self.joint.fake_env.limits.latency_min = delay;
        self.joint.fake_env.limits.latency_max = delay;
    }
    /// Stop after the next applied merge, before delivering its answer to the caller
    /// (temper/docs/design/domain/forge/effects.md, 2).
    pub fn cut_after_next_merge(&mut self) {
        self.merge_cut = Some(self.joint.observations.len());
        self.cut_taken = false;
        self.cut_call = None;
    }
    /// Whether an armed cut stopped the run; cleared by `restart`.
    #[must_use]
    pub fn cut_taken(&self) -> bool {
        self.cut_taken
    }
    /// The cut's merge call still awaits delivery for this durable entry's effect.
    #[must_use]
    pub fn merge_pending(&self, entry: &skein_forge_client::Entry) -> bool {
        self.cut_call.as_ref().is_some_and(|(id, repository, write)| {
            self.pending.contains_key(id) && *repository == entry.repository && *write == entry.effect.write
        })
    }
    /// Script a worker's pushed branch through the independent fake git.
    pub fn permission(&mut self, permission: raw::Permission) {
        forge::grant(&mut self.joint.domain, self.fixture.path, self.fixture.writer, permission);
    }

    /// Write branch protection as the repository's admin, outside the component's requests
    /// (temper/docs/design/testing/fakes.md, 2).
    pub fn protect(&mut self, protection: raw::Protection) {
        self.external(raw::Op::Write(raw::Write::SetProtection { protection: Some(protection) }), self.fixture.writer);
    }

    pub fn produce(&mut self, branch: &[u8]) {
        self.produce_file(branch, b"file", b"change");
    }
    pub fn produce_file(&mut self, branch: &[u8], path: &[u8], content: &[u8]) {
        self.produce_from(b"main", branch, path, content);
    }
    pub fn produce_from(&mut self, base: &[u8], branch: &[u8], path: &[u8], content: &[u8]) {
        assert_eq!(
            self.external(raw::Op::Git(raw::Git::Create { branch: branch.into(), commit: self.branch(base) }), 2),
            raw::Answer::Branch(raw::Created::Created)
        );
        self.push_file(branch, path, content);
    }
    pub fn preload_history(&mut self, count: u32) {
        for number in 0..count {
            self.external(
                raw::Op::Write(raw::Write::CreateIssue {
                    title: Box::from(&b"old"[..]),
                    body: Box::from(number.to_be_bytes()),
                    labels: Box::new([]),
                }),
                2,
            );
        }
    }
    pub fn push(&mut self, branch: &[u8], content: &[u8]) {
        if self.joint.domain.branch(self.fixture.path, branch).is_none() {
            self.external(raw::Op::Git(raw::Git::Create { branch: Box::from(branch), commit: 1 }), 2);
        }
        self.push_file(branch, b"file", content);
    }
    pub fn push_file(&mut self, branch: &[u8], path: &[u8], content: &[u8]) {
        self.push_as(branch, path, content, self.fixture.writer);
    }
    pub fn push_as(&mut self, branch: &[u8], path: &[u8], content: &[u8], actor: u64) {
        let env = self.scripted_env(self.env.now);
        forge::advance(&mut self.joint.domain, &env, self.fixture.path, branch, path, content, actor)
            .expect("scripted push");
    }
    /// A scripted worker delivers to an existing branch, leased on its current head.
    pub fn push_attempt(&mut self, attempt: (u64, u64), branch: &[u8], path: &[u8], content: &[u8]) {
        let head = self.branch(branch);
        let delivery = self.delivery_commit(head, path, content);
        self.send_attempt_push(attempt, branch, Some(head), delivery);
    }

    /// A scripted producer delivers its first commit, leased on an absent branch.
    pub fn push_new_attempt(&mut self, attempt: (u64, u64), branch: &[u8]) {
        let delivery = self.delivery_commit(self.branch(b"main"), b"file", b"change");
        self.send_attempt_push(attempt, branch, None, delivery);
    }

    fn delivery_tree(&self, parent: u64, path: &[u8], content: &[u8]) -> Box<[raw::File]> {
        let mut files: Vec<_> = self
            .joint
            .domain
            .object(parent)
            .expect("delivery parent")
            .tree
            .iter()
            .filter(|(key, _)| key.as_ref() != path)
            .map(|(path, content)| raw::File { path: path.clone(), content: content.clone() })
            .collect();
        files.push(raw::File { path: path.into(), content: content.into() });
        files.into_boxed_slice()
    }

    fn delivery_commit(&mut self, parent: u64, path: &[u8], content: &[u8]) -> u64 {
        let files = self.delivery_tree(parent, path, content);
        forge::commit_tree(&mut self.joint.domain, &self.joint.fake_env.limits, Some(parent), None, files, b"delivery")
            .expect("scripted delivery commit")
    }

    fn send_attempt_push(&mut self, (task, attempt): (u64, u64), branch: &[u8], expected: Option<u64>, delivery: u64) {
        self.top
            .admit_push(
                &self.env,
                &branch_name(branch),
                expected.map(commit),
                commit(delivery),
                top::Sender::Attempt { task, attempt },
                &mut self.top_out,
            )
            .expect("scripted write admitted");
        self.take_top();
        let (push, answer) = match expected {
            Some(_) => (
                raw::Git::Push { branch: branch.into(), commit: delivery, expected },
                raw::Answer::Pushed(raw::Pushed::Pushed),
            ),
            None => {
                (raw::Git::PushNew { branch: branch.into(), commit: delivery }, raw::Answer::PushNew { existing: None })
            }
        };
        assert_eq!(self.external(raw::Op::Git(push), self.fixture.writer), answer);
    }

    pub fn status(&mut self, branch: &[u8], check: raw::Check) {
        self.external(
            raw::Op::Write(raw::Write::Status {
                commit: self.branch(branch),
                context: Box::from(&b"build"[..]),
                state: check,
                description: Box::new([]),
                link: Box::new([]),
            }),
            self.fixture.writer,
        );
    }
    pub fn open_pull(&mut self, head: &[u8], base: &[u8]) -> u64 {
        let raw::Answer::Created(number) = self.external(
            raw::Op::Write(raw::Write::OpenPull {
                opens_empty: false,
                title: Box::from(&b"Change"[..]),
                body: Box::from(&b"Description"[..]),
                head: Box::from(head),
                base: Box::from(base),
            }),
            2,
        ) else {
            panic!("fixture pull opened")
        };
        number
    }
    pub fn close(&mut self, number: u64) {
        self.external(raw::Op::Write(raw::Write::Close { number }), 2);
    }
    /// A scripted resolver delivers a two-parent merge through its attempt's lease.
    pub fn resolve(&mut self, attempt: (u64, u64), branch: &[u8], content: &[u8]) {
        let head = self.branch(branch);
        let base = self.branch(b"main");
        let files = self.delivery_tree(base, b"file", content);
        let merged = forge::merge_commit(
            &mut self.joint.domain,
            &self.joint.fake_env.limits,
            head,
            base,
            files,
            b"Resolve conflict",
        )
        .expect("fixture merge commit");
        self.send_attempt_push(attempt, branch, Some(head), merged);
    }
    #[must_use]
    pub fn branch(&self, branch: &[u8]) -> u64 {
        self.joint.domain.branch(self.fixture.path, branch).expect("fixture branch")
    }

    /// The fake forge's refs for the fixture repository, independent of the connector's cache.
    #[must_use]
    pub fn branches(&self) -> &Map<Box<[u8]>, u64> {
        self.joint.domain.branches(self.fixture.path)
    }

    /// File bytes at the observed commit in the independent fake forge.
    #[must_use]
    pub fn file(&self, commit: u64, path: &[u8]) -> Option<&[u8]> {
        self.joint.domain.object(commit)?.tree.get(path).map(AsRef::as_ref)
    }

    /// Old calls reach their accounting terminal without delivering an outcome to the new top.
    pub fn restart(&mut self) {
        self.finish();
        self.merge_cut = None;
        self.cut_taken = false;
        self.cut_call = None;
        let component =
            Component::new(self.fixture.settings(), &fixtures::protocol_limits(), &fixtures::protocol_shared())
                .expect("fresh component");
        self.joint.replace(component);
        self.accept_installations();
        self.top = Self::top(self.seed, self.fixture.writer, &self.env.limits);
        let records: Vec<_> = self.stored.iter().map(|(_, row)| row.clone()).collect();
        self.top.restore_begin(self.env.wall);
        for record in records {
            self.event(top::Event::Restore { record });
        }
        self.event(top::Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        self.connected();
    }
    pub fn issue(&mut self, title: &[u8], body: &[u8]) {
        self.external_at(
            raw::Op::Write(raw::Write::CreateIssue {
                title: Box::from(title),
                body: Box::from(body),
                labels: Box::from([]),
            }),
            2,
            self.env.now,
        );
    }
    /// Accounts the old process's abandoned calls at their deadlines, without delivering them to the top.
    pub fn finish(&mut self) {
        self.generation += 1;
        let mut terminal = self.joint.env.with(self.joint.env.limits);
        terminal.now = terminal.now.saturating_add(terminal.limits.deadline);
        self.joint.component.fire(&terminal, &mut self.joint.above, &mut self.joint.below);
        while let Some(event) = self.joint.above.pop() {
            if let skein_forge_connection::Event::Answered(answer) = event {
                assert!(self.joint.answers.insert(answer.call.raw(), answer).is_none(), "one terminal");
            }
        }
        self.take_answers();
        assert!(self.pending.is_empty(), "every submitted call ended");
        assert_eq!(u64::from(self.calls), self.answered.len() as u64, "each call has one terminal");
    }
    fn external(&mut self, op: raw::Op, user: u64) -> raw::Answer {
        self.external_at(op, user, self.env.now)
    }
    // GitHub fake time is wall-based; Forgejo fake time is monotonic.
    fn scripted_env(&self, now: Time) -> Env<forge::Config> {
        let mut config = self.joint.fake_env.limits.clone();
        config.latency_min = Duration::ZERO;
        config.latency_max = Duration::ZERO;
        let offset = self.joint.fake_env.now.as_nanos().saturating_sub(self.env.now.as_nanos());
        let now = Time::from_nanos(now.as_nanos().saturating_add(offset));
        let wall = if offset == 0 { self.joint.fake_env.wall } else { Wall::from_nanos(now.as_nanos()) };
        Env { now, wall, limits: config }
    }
    fn external_at(&mut self, op: raw::Op, user: u64, now: Time) -> raw::Answer {
        let env = self.scripted_env(now);
        let mut output = Queue::uncapped();
        forge::step(
            &mut self.joint.domain,
            &env,
            forge::Event::Call {
                reply_to: ReplyTo::new(Token::new(u64::MAX)),
                user,
                repository: Box::from(self.fixture.path),
                op,
            },
            &mut output,
        );
        let mut answer = None;
        for _ in 0..256 {
            if self.joint.domain.is_due(env.now) {
                forge::fire(&mut self.joint.domain, &env, &mut output);
            }
        }
        while let Some(request) = output.pop() {
            match request {
                forge::Request::Reply { result, .. } => answer = Some(result.expect("scripted operation")),
                hook @ forge::Request::Hook { .. } => self.joint.hook(hook),
            }
        }
        self.joint.domain.reclaim();
        answer.expect("scripted answer")
    }
    pub fn run_for(&mut self, seconds: u64) {
        if self.cut_taken {
            return;
        }
        let end = self.env.now.saturating_add(Duration::from_secs(seconds));
        self.run_to(end, false);
    }

    /// Advance to `until`, draining I/O and timers through that instant.
    pub fn run_until(&mut self, until: Wall) {
        self.run_to_wall(until, false);
    }

    /// Drain this instant, then advance through timers until an owner output or `until`.
    pub fn run_until_output(&mut self, until: Wall) {
        self.run_to_wall(until, true);
    }

    fn run_to_wall(&mut self, until: Wall, yield_output: bool) {
        if self.cut_taken {
            return;
        }
        let span = Duration::from_nanos(until.as_nanos().saturating_sub(self.env.wall.as_nanos()));
        self.run_to(self.env.now.saturating_add(span), yield_output);
    }

    fn run_to(&mut self, end: Time, yield_output: bool) {
        // Transport fragments do not change the top's readiness or timers.
        // Refresh its schedule only after an answer or a top step.
        let mut schedule = None;
        for _ in 0..200_000 {
            self.joint.tick();
            self.observation_times.resize(self.joint.observations.len(), self.joint.env.wall);
            if let Some(after) = self.merge_cut
                && self.joint.observations.iter().skip(after).any(|o| matches!(o, forge::Observation::Merged { .. }))
            {
                self.merge_cut = None;
                self.cut_taken = true;
                return;
            }
            // Only newly completed request lines: recording remains linear in requests.
            let complete = self.joint.request_lines()[self.request_times.len()..]
                .iter()
                .take_while(|line| line.ends_with(b"\r\n"))
                .count();
            self.request_times.resize(self.request_times.len() + complete, self.env.wall);
            if self.take_answers() {
                schedule = None;
            }
            let (ready, deadline) = *schedule.get_or_insert_with(|| (self.top.is_ready(), self.top.next_deadline()));
            if ready {
                top::resume(&mut self.top, &self.env, &mut self.top_out);
                self.take_top();
                schedule = None;
            } else if deadline.is_some_and(|at| at <= self.env.now) {
                top::fire(&mut self.top, &self.env, &mut self.top_out);
                self.take_top();
                schedule = None;
            } else if !self.joint.busy() {
                if self.env.now >= end || (yield_output && !self.seen.is_empty()) {
                    return;
                }
                let offset = self.joint.fake_env.now.as_nanos().saturating_sub(self.env.now.as_nanos());
                let fake =
                    self.joint.domain.next_deadline().map(|at| Time::from_nanos(at.as_nanos().saturating_sub(offset)));
                let next = deadline
                    .filter(|at| *at > self.env.now)
                    .unwrap_or(end)
                    .min(self.joint.component.next_deadline().filter(|at| *at > self.env.now).unwrap_or(end))
                    .min(fake.filter(|at| *at > self.env.now).unwrap_or(end))
                    .min(end)
                    .max(self.env.now.saturating_add(Duration::from_nanos(1)));
                self.joint.time(next);
                self.env.now = self.joint.env.now;
                self.env.wall = self.joint.env.wall;
            } else if self.joint.hooks_busy() {
                self.joint.time(self.env.now.saturating_add(Duration::from_nanos(100_000)));
                self.env.now = self.joint.env.now;
                self.env.wall = self.joint.env.wall;
            }
            self.top.reclaim();
        }
        panic!(
            "protocol world did not settle at {:?}, end {:?}, top {:?}, component {:?}, fake {:?}, busy {}",
            self.env.now,
            end,
            self.top.next_deadline(),
            self.joint.component.next_deadline(),
            self.joint.domain.next_deadline(),
            self.joint.busy()
        );
    }

    #[expect(clippy::too_many_lines, reason = "exhaustive routing of the forge outputs")]
    fn take_top(&mut self) {
        let mut calls = List::with_capacity(self.top_out.len());
        let mut restart = None;
        while let Some(request) = self.top_out.pop() {
            self.scan(&request);
            match request {
                top::Request::JudgeChange { task } => {
                    self.top.judge_change(
                        &self.env,
                        task,
                        jig_domain_contract::settings::Budgets::On,
                        &mut self.top_out,
                    );
                }
                top::Request::LandingReady { task } => {
                    self.top.decide_landing(&self.env, task, true, &mut self.top_out);
                }
                top::Request::ApplicationPart { request, .. } => {
                    top::step(&mut self.top, &self.env, top::Event::Adopt { request }, &mut self.top_out);
                }
                top::Request::MakingCopied { .. }
                | top::Request::MakingAct { .. }
                | top::Request::RecheckAcceptance { .. }
                | top::Request::ApplicationDone { .. }
                | top::Request::OfferAccepted { .. }
                | top::Request::CiRepairHead { .. }
                | top::Request::MarkedForges
                | top::Request::CopyJudgementErased { .. }
                | top::Request::PartMarked { .. }
                | top::Request::Waits { .. }
                | top::Request::Marked { .. } => {}
                top::Request::ApplicationAgain { .. } => panic!("application capacity available"),
                top::Request::FollowAnswer { .. } => panic!("only the root calls the follow tool"),
                top::Request::Adopted { reply_to, result } => {
                    let outcome = match &result {
                        Ok(adopted) => jig_domain_people::Outcome::Adopted { project: adopted.repository.project },
                        Err(_) => jig_domain_people::Outcome::refused(jig_domain_people::Refusal::Unknown),
                    };
                    top::step(
                        &mut self.top,
                        &self.env,
                        top::Event::ApplicationAnswered { request: reply_to, outcome },
                        &mut self.top_out,
                    );
                    if let Ok(adopted) = &result {
                        top::step(
                            &mut self.top,
                            &self.env,
                            top::Event::TakeAdoption { repository: adopted.repository.provider, request: reply_to },
                            &mut self.top_out,
                        );
                    }
                    self.seen.push(top::Request::Adopted { reply_to, result }).expect("world output capacity");
                }
                top::Request::BriefClient { event } => {
                    top::step(&mut self.top, &self.env, top::Event::Client(event), &mut self.top_out);
                }
                top::Request::ProjectionEffect { row, entry, .. } => {
                    let mut kept = Queue::uncapped();
                    top::step(&mut self.top, &self.env, top::Event::KeepProjection { row, entry }, &mut kept);
                    for _ in 0..kept.len() {
                        let top::Request::Save { record, .. } = kept.pop().expect("projection keep count") else {
                            panic!("admitted projection saves only")
                        };
                        self.stored.insert(key(&record), record).expect("world store capacity");
                    }
                }
                top::Request::Save { record, .. } => {
                    let key = key(&record);
                    self.stored.insert(key, record).expect("world store capacity");
                }
                top::Request::SaveTemperRevision { row, .. } => {
                    let record = top::Stored::DotTemperRevision(row);
                    self.stored.insert(key(&record), record).expect("world store capacity");
                }
                top::Request::Erase { key } => {
                    self.stored.remove(&key).expect("erased row exists");
                }
                top::Request::Call { call, repository, op } => {
                    calls.push((call, repository, op)).expect("bounded calls");
                }
                restored @ top::Request::Up(jig_domain_contract::Up::Lifecycle(
                    jig_domain_contract::lifecycle::Up::Done { stage: top::RestartStage::Restored },
                )) => {
                    restart = Some(top::Event::CatchUp);
                    self.seen.push(restored).expect("world output capacity");
                }
                other @ (top::Request::Settled { .. }
                | top::Request::LoadHistory { .. }
                | top::Request::HistoryPage { .. }
                | top::Request::Bound { .. }
                | top::Request::PlaygroundActs { .. }
                | top::Request::ResetAct { .. }
                | top::Request::LinkDisagreed { .. }
                | top::Request::ConversionAskDropped { .. }
                | top::Request::LandingUnmade { .. }
                | top::Request::LandingRead(_)
                | top::Request::StartupWarning { .. }
                | top::Request::HoldDropped { .. }
                | top::Request::LinkNoted { .. }
                | top::Request::PersonLinkNoted { .. }
                | top::Request::ForgeKept(_)
                | top::Request::ForgeGone { .. }
                | top::Request::BoxGroup { .. }
                | top::Request::BoxRemove { .. }
                | top::Request::Connect { .. }
                | top::Request::Replace { .. }
                | top::Request::Manifest { .. }
                | top::Request::AdoptAccess { .. }
                | top::Request::WelcomeRepository { .. }
                | top::Request::Reachable { .. }
                | top::Request::LinkStart { .. }
                | top::Request::LinkFinish { .. }
                | top::Request::Install { .. }
                | top::Request::Accept { .. }
                | top::Request::CarriedUnused { .. }
                | top::Request::EraseCarried { .. }
                | top::Request::SetUp { .. }
                | top::Request::ChoosePlace { .. }
                | top::Request::Resource { .. }
                | top::Request::Taken { .. }
                | top::Request::Refused { .. }
                | top::Request::ResourceRefused { .. }
                | top::Request::HeadRefused { .. }
                | top::Request::FullTableFact { .. }
                | top::Request::UnreadableAreas { .. }
                | top::Request::CatchUpLanding { .. }
                | top::Request::CatchUpMade { .. }
                | top::Request::LostReadFailed { .. }
                | top::Request::MakeFailed { .. }
                | top::Request::Outcome { .. }
                | top::Request::ContinueRelease { .. }
                | top::Request::ContinueGoalBranch { .. }
                | top::Request::Up(_)
                | top::Request::Retained { .. }
                | top::Request::ReleaseFailed { .. }
                | top::Request::StepDependents { .. }
                | top::Request::CloserChecked { .. }
                | top::Request::WakeProcedure { .. }
                | top::Request::ProjectAfter { .. }
                | top::Request::GoalUntopic { .. }
                | top::Request::ProjectionFailed { .. }
                | top::Request::LandingNews { .. }
                | top::Request::WorkLanded { .. }
                | top::Request::CopyChangeEnded { .. }
                | top::Request::AskDropped { .. }
                | top::Request::LandingDecision { .. }
                | top::Request::Decided { .. }
                | top::Request::StatusRun { .. }
                | top::Request::FollowRun { .. }
                | top::Request::CancelFollow { .. }
                | top::Request::FollowStalled { .. }
                | top::Request::TierRun { .. }
                | top::Request::WarmJob(_)
                | top::Request::MarkedBases
                | top::Request::TierDecision { .. }
                | top::Request::FileRedFinding { .. }
                | top::Request::FileVerdict { .. }
                | top::Request::ReturnFinding(_)
                | top::Request::AskFinding { .. }
                | top::Request::SettleFindingHolding { .. }
                | top::Request::HoldingBackstop { .. }
                | top::Request::FailRepair { .. }
                | top::Request::ChangeDecision { .. }
                | top::Request::ReplayJudgement { .. }
                | top::Request::ChangeRelayStalled { .. }
                | top::Request::RelayRefusal { .. }
                | top::Request::Reviewed { .. }
                | top::Request::OwnerApproval { .. }
                | top::Request::RuleApproval { .. }
                | top::Request::WithdrawOwnerAsk { .. }
                | top::Request::News { .. }
                | top::Request::Read { .. }
                | top::Request::BriefReady { .. }
                | top::Request::BriefReadRefused { .. }
                | top::Request::BriefSized { .. }
                | top::Request::BriefTaken { .. }
                | top::Request::Drift { .. }) => {
                    self.seen.push(other).expect("world output capacity");
                }
            }
        }
        for (call, repository, op) in calls.into_boxed() {
            self.submit(call, repository, op);
        }
        if let Some(event) = restart {
            self.event(event);
        }
    }

    fn submit(&mut self, call: Token, repository: skein_forge::api::Repository, op: skein_forge::api::Op) {
        self.calls += 1;
        if matches!(op, skein_forge::api::Op::Write(_)) {
            self.writes += 1;
        }
        self.serial += 1;
        if self.merge_cut.is_some()
            && let skein_forge::api::Op::Write(write @ skein_forge::api::Write::Merge { .. }) = &op
        {
            assert!(self.cut_call.replace((self.serial, repository, write.clone())).is_none(), "one cut merge");
        }
        let items = matches!(op, skein_forge::api::Op::Read(skein_forge::api::Read::Items { .. }));
        if matches!(op, skein_forge::api::Op::Read(skein_forge::api::Read::Items { page: 1, .. })) {
            self.item_start = self.tally().routes.get(&Route::Issues).copied().unwrap_or(0);
            self.item_pages.push(0);
        }
        let sample = if let skein_forge::api::Op::Read(read) = &op
            && (matches!(read, skein_forge::api::Read::Branch { branch } if branch.as_ref() == b"main")
                || matches!(read, skein_forge::api::Read::Checks { .. }))
        {
            self.base_reads.push((self.env.wall, read.clone(), None));
            Some(self.base_reads.len() - 1)
        } else {
            None
        };
        assert!(self.pending.insert(self.serial, (self.generation, call, items, sample)).is_none(), "unique call");
        self.joint.call(self.serial, repository, op);
    }
    fn take_answers(&mut self) -> bool {
        let changed = !self.joint.answers.is_empty() || self.hints_forwarded < self.joint.hints.len();
        let hints = self.joint.hints[self.hints_forwarded..].to_vec();
        self.hints_forwarded = self.joint.hints.len();
        for hinted in hints {
            self.event(top::Event::Hint { hint: hinted.hint });
        }
        for (id, answer) in core::mem::take(&mut self.joint.answers) {
            assert!(self.answered.insert(id), "call {id} answered once");
            let (generation, call, items, sample) = self.pending.remove(&id).expect("submitted call");
            if let Some(sample) = sample
                && let Ok(skein_forge::api::Answer::Commit(commit)) = &answer.result
            {
                self.base_reads[sample].2 = Some(*commit);
            }
            if items {
                let pages = self.tally().routes.get(&Route::Issues).copied().unwrap_or(0) - self.item_start;
                *self.item_pages.last_mut().expect("listing pass") = pages;
            }
            self.costs += u64::from(answer.cost);
            self.scan(&answer);
            if generation == self.generation {
                self.event(top::Event::Client(skein_forge_client::Event::Answered {
                    free: 0,
                    rate: None,
                    call,
                    cost: answer.cost,
                    result: answer.result,
                }));
            }
        }
        changed
    }
    /// The GitHub fake's log, including rows not visible yet.
    pub fn github_log_entries(&mut self) -> List<skein_fake_forge_github::delivery::LogEntry> {
        self.joint.github_service().log_entries()
    }

    /// Keeps the given event types out of subsequent GitHub log pages.
    pub fn omit_github_log_events(&mut self, events: &[&[u8]]) {
        self.joint.github_service().omit_log_events(events.iter().map(|event| Box::from(*event)).collect());
    }

    #[must_use]
    pub fn github_log_statuses(&self) -> &[u16] {
        self.joint.github_log_statuses()
    }

    #[must_use]
    pub fn forge_facts(&self) -> &[skein_forge_connection::Event] {
        &self.joint.facts
    }

    #[must_use]
    pub fn hints(&self) -> &[skein_forge_connection::hooks::Hinted] {
        &self.joint.hints
    }

    /// Completed HTTP request lines and their world-clock send times; no headers.
    pub fn requests(&self) -> impl Iterator<Item = (Wall, &[u8])> {
        self.request_times.iter().copied().zip(self.joint.request_lines().iter().map(Vec::as_slice))
    }
    #[must_use]
    pub fn delivery_hints(&self) -> usize {
        self.joint.hints.len()
    }
    #[must_use]
    pub fn listing_passes(&self) -> &[u64] {
        &self.item_pages
    }
    #[must_use]
    pub fn base_reads(&self) -> &[BaseRead] {
        &self.base_reads
    }
    #[must_use]
    pub fn costs(&self) -> u64 {
        self.costs
    }
    #[must_use]
    pub fn tally(&self) -> &Tally {
        self.joint.tally()
    }
    #[must_use]
    pub fn start_reads(&self) -> u64 {
        self.tally().routes.get(&Route::User).copied().unwrap_or(0)
            + self.tally().routes.get(&Route::ApiSettings).copied().unwrap_or(0)
    }
    #[must_use]
    pub fn issues_made(&self) -> u32 {
        u32::try_from(
            self.joint
                .observations
                .iter()
                .filter(|o| matches!(o, forge::Observation::Opened { kind: raw::Kind::Issue, by: 1, .. }))
                .count(),
        )
        .expect("bounded issues")
    }
    #[must_use]
    pub fn token_kept(&self) -> bool {
        assert!(self.watching, "token_kept needs watch_token before the story it judges");
        self.secrets_kept && fixtures::token_absent(&self.joint.observations)
    }
}
fn key(row: &top::Stored) -> top::Key {
    match row {
        top::Stored::HistoryProject(row) => top::Key::HistoryProject { project: row.project },
        top::Stored::HistoryEvent(row) => top::Key::HistoryEvent { project: row.project, number: row.number },
        top::Stored::HistoryChange(row) => {
            top::Key::HistoryChange { project: row.project, change: row.change, number: row.number }
        }
        top::Stored::HistoryLanding(row) => {
            top::Key::HistoryLanding { project: row.project, landing: row.landing, number: row.number }
        }
        top::Stored::HistoryLast(row) => {
            top::Key::HistoryLast { project: row.project, number: row.number, change: row.change }
        }
        top::Stored::Landing(row) => top::Key::Landing(row.landing.task),
        top::Stored::Receipt { key, .. } => top::Key::Receipt(key.clone()),
        top::Stored::Call { key, .. } => top::Key::Call(*key),
        top::Stored::Repository(row) => top::Key::Repository(row.provider),
        top::Stored::Hold(row) => top::Key::Hold(row.name.clone()),
        top::Stored::LimitHold(row) => top::Key::LimitHold(row.task),
        top::Stored::Copy(row) => top::Key::Copy(row.task),
        top::Stored::Names { task, .. } => top::Key::Names(*task),
        top::Stored::Subscription(row) => top::Key::Subscription { task: row.task, topic: row.topic.clone() },
        top::Stored::BranchHead(row) => top::Key::BranchHead(row.name.clone()),
        top::Stored::Writes(row) => top::Key::Writes(row.name.clone()),
        top::Stored::PullState(row) => top::Key::PullState(row.name.clone()),
        top::Stored::Ci(row) => top::Key::Ci { repository: row.repository, head: row.head },
        top::Stored::Landed { commit, .. } => top::Key::Landed(*commit),
        top::Stored::ProposedEffect(row) => top::Key::ProposedEffect(row.number),
        top::Stored::Entry { entry, .. } => top::Key::Entry(entry.number),
        top::Stored::Client(row) => top::Key::Client(match row {
            skein_forge_client::Stored::Live(row) => skein_forge_client::Key::Live(row.watch.resource.clone()),
            skein_forge_client::Stored::Repository(row) => skein_forge_client::Key::Repository(row.repository),
            skein_forge_client::Stored::Writer(_) => {
                unreachable!("the connector keeps the client's writer as Stored::Writer")
            }
        }),
        top::Stored::Closer(row) => top::Key::Closer(row.task),
        top::Stored::Change(row) => top::Key::Change(row.task),
        top::Stored::ChangeCold(row) => top::Key::ChangeCold(row.task),
        top::Stored::ChangeHot(row) => top::Key::ChangeHot(row.task),
        top::Stored::Issue(row) => top::Key::Issue(row.goal),
        top::Stored::RefusedSetting(key) => top::Key::Setting(*key),
        top::Stored::Setting(row) => top::Key::Setting(row.key),
        top::Stored::Making(row) => top::Key::Making(row.key.clone()),
        top::Stored::Binding { address, .. } => top::Key::Binding(address.clone()),
        top::Stored::Dismissed { party, what } => top::Key::Dismissed { party: *party, what: *what },
        top::Stored::Flight { task, entry } => top::Key::Flight { task: *task, entry: *entry },
        top::Stored::Release(row) => top::Key::Release(row.task),
        top::Stored::Application { token, .. } => top::Key::Application(*token),
        top::Stored::Writer(row) => top::Key::Writer(row.forge),
        top::Stored::Forge(row) => top::Key::Forge(row.number),
        top::Stored::PersonLink(row) => top::Key::PersonLink { forge: row.forge, person: row.person },
        top::Stored::WaitingFile(row) => top::Key::WaitingFile { task: row.task, number: row.number },
        top::Stored::WaitingPiece { task, number, index, .. } => {
            top::Key::WaitingPiece { task: *task, number: *number, index: *index }
        }
        top::Stored::HandedFile(row) => top::Key::HandedFile { task: row.task, number: row.number },
        top::Stored::HandedPiece { task, number, index, .. } => {
            top::Key::HandedPiece { task: *task, number: *number, index: *index }
        }
        top::Stored::ForgeNumber { .. } => top::Key::ForgeNumber,
        top::Stored::Red(row) => top::Key::Red { goal: row.goal, key: row.key.clone() },
        top::Stored::RedNumber { .. } => top::Key::RedNumber,
        top::Stored::RedPass(row) => top::Key::RedPass { change: row.change, key: row.key.clone() },
        top::Stored::Playground(_) => top::Key::Playground,
        top::Stored::Follow(row) => top::Key::Follow { project: row.project, follow: row.follow },
        top::Stored::Tier(row) => top::Key::Tier { repository: row.repository, tier: row.tier.clone() },
        top::Stored::PersonBrief(row) => top::Key::PersonBrief { party: row.party, project: row.project },
        top::Stored::ProjectFacts(row) => top::Key::ProjectFacts { project: row.project },
        top::Stored::DotTemperRevision(row) => top::Key::DotTemperRevision { project: row.project },
        top::Stored::RepositoryRevision(row) => {
            top::Key::RepositoryRevision { forge: row.repository.forge, repository: row.repository.repository }
        }
        top::Stored::KeptDocuments(row) => top::Key::KeptDocuments { work: row.work },
        top::Stored::Documents(row) => top::Key::Documents { work: row.work },
        top::Stored::PendingDocumentsChange(row) => {
            top::Key::PendingDocumentsChange { work: row.work, order: row.order }
        }
        top::Stored::PendingOfferDocuments(row) => {
            top::Key::PendingOfferDocuments { name: row.name.clone(), order: row.order }
        }
        top::Stored::Escalation(row) => top::Key::Escalation { task: row.task },
        top::Stored::Device(row) => top::Key::Device { party: row.party, number: row.number },
        top::Stored::LandedDraft(row) => top::Key::LandedDraft { repository: row.repository, path: row.path.clone() },
        top::Stored::Dial(row) => top::Key::Dial { party: row.party, project: row.project },
        top::Stored::Decided(row) => top::Key::Decided { project: row.project, number: row.number },
        top::Stored::ChatCard(row) => top::Key::ChatCard { chat: row.chat, card: row.card },
        top::Stored::Finding(row) => top::Key::Finding { project: row.project, number: row.number },
        top::Stored::Looked(row) => top::Key::Looked { party: row.party, project: row.project },
        top::Stored::LandingLog(row) => top::Key::LandingLog { repository: row.repository },
        top::Stored::Milestone(row) => top::Key::Milestone(row.task),
        top::Stored::Verification(row) => top::Key::Verification { repository: row.repository, commit: row.commit },
    }
}
