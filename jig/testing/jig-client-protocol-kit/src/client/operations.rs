//! External peer messages and durable task phases used by operation stories.
use super::Story;
use jig_client::{Key, contract};
use jig_domain_tasks as tasks;
use skein_lib::Duration;
const RUNNING_WAIT: Duration = Duration::from_secs(1);
impl Story {
    #[must_use]
    pub fn task_ended_by(&self, task: u64) -> Option<tasks::EndedBy> {
        Some(self.task_record(task)?.flags.ended_by)
    }

    pub fn running_task(&mut self) -> u64 {
        let task = self.start_task();
        assert!(self.run_until(|s| s.phase(task) == Some(contract::Phase::Running), RUNNING_WAIT));
        task
    }
    #[must_use]
    pub fn heard_asked_to_finish(&self, task: u64) -> bool {
        let Some(message) = self.task_record(task).and_then(|r| r.grace.as_ref()).map(|g| g.message) else {
            return false;
        };
        self.engine
            .driver
            .world
            .peers
            .as_ref()
            .expect("scripted workers")
            .workers
            .iter()
            .any(|worker| worker.messages.iter().any(|(number, _, word, _)| *number == task && *word == message))
    }
    #[must_use]
    pub fn phase(&self, task: u64) -> Option<contract::Phase> {
        Some(match &self.task_record(task)?.phase {
            tasks::Phase::Waiting => contract::Phase::Waiting,
            tasks::Phase::Active(value) => match value {
                tasks::Active::Idle => contract::Phase::Idle,
                tasks::Active::Due => contract::Phase::Due,
                tasks::Active::Preparing => contract::Phase::Preparing,
                tasks::Active::Claimed { .. } => contract::Phase::Claimed,
                tasks::Active::Running { .. } => contract::Phase::Running,
                tasks::Active::BackingOff { .. } => contract::Phase::BackingOff,
            },
            tasks::Phase::Closing(_) => contract::Phase::Closing,
            tasks::Phase::Held { .. } => contract::Phase::Held,
            tasks::Phase::Ended(tasks::Ending::Done(_)) => contract::Phase::Done,
            tasks::Phase::Ended(tasks::Ending::Failed { .. }) => contract::Phase::Failed,
            tasks::Phase::Ended(tasks::Ending::Cancelled { .. }) => contract::Phase::Cancelled,
        })
    }
    #[must_use]
    pub fn elapsed_since_answer(&self, key: Key) -> Duration {
        Duration::from_nanos(self.now.as_nanos().saturating_sub(self.front.told_at(key).as_nanos()))
    }
    pub(super) fn task_record(&self, task: u64) -> Option<&tasks::TaskRecord> {
        self.engine.driver.world.store.rows.values().find_map(|row| match row {
            jig_test_domain::Record::Core(jig_domain_core::Record::Tasks(
                tasks::Stored::Live(value) | tasks::Stored::Ended(value),
            )) if value.number == task => Some(value.as_ref()),
            jig_test_domain::Record::Core(_) | jig_test_domain::Record::Connector { .. } => None,
        })
    }
}

impl Story {
    #[must_use]
    pub fn hold_revision(&self, task: u64) -> contract::Revision {
        contract::Revision { value: self.task_record(task).expect("live task").revisions.hold }
    }
    #[must_use]
    pub fn activity_message(&self, task: u64, message: u64) -> Option<Vec<u8>> {
        self.engine.driver.world.store.rows.values().find_map(|record| match record {
            jig_test_domain::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Activity(line)))
                if line.task == task =>
            {
                match &line.line {
                    tasks::Line::Words { message: number, words, .. } if *number == message => Some(words.to_vec()),
                    tasks::Line::Heard(word) if word.number == message => Some(word.words.to_vec()),
                    tasks::Line::Words { .. }
                    | tasks::Line::Heard(_)
                    | tasks::Line::Notified { .. }
                    | tasks::Line::RunBegan { .. }
                    | tasks::Line::RunEnded { .. }
                    | tasks::Line::Turn { .. }
                    | tasks::Line::Decided { .. }
                    | tasks::Line::NowWritten { .. }
                    | tasks::Line::Stood { .. }
                    | tasks::Line::TalkOpened { .. }
                    | tasks::Line::TalkEnded { .. }
                    | tasks::Line::SessionEnded { .. }
                    | tasks::Line::Kept { .. }
                    | tasks::Line::Milestone { .. } => None,
                }
            }
            jig_test_domain::Record::Core(_) | jig_test_domain::Record::Connector { .. } => None,
        })
    }
}

impl Story {
    #[must_use]
    pub fn worker_started_with(&self, task: u64, message: u64) -> bool {
        self.engine.driver.world.peers.as_ref().expect("workers").workers.iter().any(|worker| {
            worker.seen.iter().any(|assignment| {
                assignment.task == task && assignment.messages.iter().any(|word| word.name == message)
            })
        })
    }
}

impl Story {
    /// The core fixture admits two roots, optionally with no escalation policy.
    #[must_use]
    pub fn live_batch(seed: u64, holder: bool) -> Self {
        Self::live_batch_with(seed, holder, |_, _| {})
    }
    /// The two-root world with a test's deployment configuration edit.
    #[must_use]
    pub fn live_batch_with(
        seed: u64,
        holder: bool,
        edit: impl FnOnce(&mut jig_test_domain::Config, &mut jig_test_domain::Limits),
    ) -> Self {
        Self::live_batch_with_client(seed, holder, crate::fixtures::domain_limits(), edit)
    }

    /// The two-root world with a receiving profile supplied by the story.
    #[must_use]
    pub fn live_batch_with_client(
        seed: u64,
        holder: bool,
        client: jig_client_domain::Limits,
        edit: impl FnOnce(&mut jig_test_domain::Config, &mut jig_test_domain::Limits),
    ) -> Self {
        let mut story = Self::batch_serving(seed, holder, client, edit);
        story.sign_in_ready();
        story
    }

    fn batch_serving(
        seed: u64,
        holder: bool,
        client: jig_client_domain::Limits,
        edit: impl FnOnce(&mut jig_test_domain::Config, &mut jig_test_domain::Limits),
    ) -> Self {
        let mut limits = crate::fixtures::owner_limits();
        limits.engine.people.sign_ins = 3;
        limits.engine.tasks.batch = 2;
        limits.engine.authority.batch = 2;
        let mut config = crate::fixtures::batch_config(seed);
        edit(&mut config, &mut limits);
        if !holder {
            use jig_domain_authority as a;
            let mut policy = config.core.seed_projects[0].policy.policy.clone();
            policy.escalation_role = None;
            policy.roles[0].decides = a::Proposals(0);
            config.core.seed_projects[0].policy.policy = policy;
        }
        Self::configured_peers(seed, &limits, config, crate::fixtures::peers(), client)
    }

    pub(super) fn sign_in_ready(&mut self) {
        self.sign_in();
        assert!(
            self.run_until(|s| s.client.link().state == jig_client::Link::Live, RUNNING_WAIT),
            "link {:?}, start {:?}",
            self.client.link().state,
            self.engine.driver.world.domain.start_failure(),
        );
    }

    /// A two-root world whose test connector hands its part asks to the story.
    #[must_use]
    pub fn live_batch_parts(seed: u64) -> Self {
        Self::live_batch_parts_with(seed, |_| {})
    }

    /// The batch parts fixture with a story's engine limits.
    #[must_use]
    pub fn live_batch_parts_with(seed: u64, edit: impl FnOnce(&mut jig_test_domain::Limits)) -> Self {
        Self::batch_parts(seed, crate::fixtures::engine_limits().exchanges_per_client, edit)
    }

    /// The batch parts fixture with a configured exchange limit per sign-in.
    #[must_use]
    pub fn live_batch_parts_with_sign_in_room(seed: u64, exchanges_per_client: u32) -> Self {
        Self::batch_parts(seed, exchanges_per_client, |_| {})
    }

    fn batch_parts(seed: u64, exchanges_per_client: u32, edit: impl FnOnce(&mut jig_test_domain::Limits)) -> Self {
        let mut story = Self::parts(seed, crate::fixtures::batch_config(seed), exchanges_per_client, edit);
        story.sign_in_ready();
        story
    }

    /// The parts fixture also admits person tasks in the project's inbox.
    #[must_use]
    pub fn live_person_parts(seed: u64) -> Self {
        let mut story = Self::person_parts(seed, |_| {});
        story.sign_in_ready();
        story
    }

    /// The person-parts fixture before sign-in, so a referee can see the first stream open.
    #[must_use]
    pub fn person_parts(seed: u64, edit: impl FnOnce(&mut jig_test_domain::Limits)) -> Self {
        Self::parts(
            seed,
            crate::fixtures::person_batch_config(seed),
            crate::fixtures::engine_limits().exchanges_per_client,
            |limits| {
                jig_test_profile::admit_person_reports(limits, 0);
                edit(limits);
            },
        )
    }

    fn parts(
        seed: u64,
        mut config: jig_test_domain::Config,
        exchanges_per_client: u32,
        edit: impl FnOnce(&mut jig_test_domain::Limits),
    ) -> Self {
        config.core.parts = jig_test_domain::parts::kinds();
        let mut story = Self::batch_serving(seed, true, crate::fixtures::domain_limits(), |current, limits| {
            *current = config;
            edit(limits);
        });
        let owner = jig_protocol_engine_clients::Served { family: Some(7), version: 12, layout: [7; 32] };
        story.engine.env.limits.families = 3;
        story.engine.env.limits.exchanges_per_client = exchanges_per_client;
        let mut settings = crate::fixtures::settings(story.engine.limits.engine.documents.rows);
        settings.served.raise(3);
        settings.served.push(owner).expect("extra owner fits the test deployment");
        story.engine.component =
            jig_protocol_engine_clients::Component::new(settings, &story.engine.env, &mut story.engine.out)
                .expect("test deployment serves the part owner");
        story.engine.driver.world.domain.script_parts();
        story
    }

    pub fn mark_parts(&mut self, connector: u16, task: u64) {
        self.engine.driver.world.send(jig_test_domain::Event::connector_up(
            connector,
            jig_domain_contract::Up::Parts(jig_domain_contract::parts::Up::Marked {
                tasks: skein_lib::List::from_boxed(Box::new([task])),
            }),
        ));
    }

    pub fn free_parts(&mut self, connector: u16) {
        self.engine.driver.world.send(jig_test_domain::Event::connector_up(
            connector,
            jig_domain_contract::Up::Parts(jig_domain_contract::parts::Up::Freed),
        ));
    }

    pub fn part_ask(&mut self, within: Duration) -> Option<(u16, jig_domain_core::PartsAsk)> {
        self.part_ask_until(within, |_| false)
    }

    /// Drive to a part ask, a story's stopping condition, or its deadline.
    pub fn part_ask_until(
        &mut self,
        within: Duration,
        done: impl Fn(&Self) -> bool,
    ) -> Option<(u16, jig_domain_core::PartsAsk)> {
        let mut ask = None;
        self.run_until_step(
            |story| {
                ask = story.engine.driver.world.domain.take_parts();
                ask.is_some() || done(story)
            },
            within,
        );
        ask
    }

    pub fn answer_parts(
        &mut self,
        connector: u16,
        token: skein_lib::Token,
        parts: skein_lib::List<jig_domain_core::MadePart>,
    ) {
        self.engine.driver.world.send(jig_test_domain::Event::connector_up(
            connector,
            jig_domain_contract::Up::Parts(jig_domain_contract::parts::Up::Lines { token, parts }),
        ));
    }

    /// A signed-in member may propose a widening that the owner's larger per-task budget covers.
    #[must_use]
    pub fn live_amendment_proposal(seed: u64) -> Self {
        use jig_domain_authority as a;
        let mut limits = crate::fixtures::owner_limits();
        limits.engine.people.sign_ins = 3;
        limits.engine.authority.roles = 2;
        let mut config = crate::fixtures::batch_config(seed);
        let mut policy = config.core.seed_projects[0].policy.policy.clone();
        let mut member = policy.roles[0].clone();
        member.number = jig_domain_people::Role::Member.number();
        member.decides = a::Proposals(0);
        policy.roles[0].authority.budget.spend = 200;
        policy.roles = Box::new([policy.roles[0].clone(), member]);
        let mut authority = a::Domain::new(config.core.defaults.rules.clone(), limits.engine.authority)
            .expect("two-role amendment policy");
        let mut out = skein_lib::Queue::uncapped();
        a::step(&mut authority, a::Event::Policy { project: 1, policy }, &mut out);
        assert_eq!(out.pop(), Some(a::PolicyFact::Added { project: 1 }));
        config.core.seed_projects[0].policy.policy = authority.policy(1).expect("checked policy").clone();
        config.core.defaults.rules = authority.rules().clone();
        let mut story = Self::configured(seed, &limits, config);
        story.sign_in();
        assert!(story.run_until(|s| s.client.link().state == jig_client::Link::Live, RUNNING_WAIT));
        story.sign_in_as(crate::fixtures::identity(2));
        let member = story.client.link().party.expect("member signed in");
        story.set_roles(
            1,
            Box::new([
                jig_domain_people::Holding {
                    person: crate::fixtures::FIRST_OWNER,
                    role: jig_domain_people::Role::Owner,
                },
                jig_domain_people::Holding { person: member, role: jig_domain_people::Role::Member },
            ]),
        );
        story
    }
    #[must_use]
    pub fn task_budget(&self, task: u64) -> Option<u64> {
        self.task_record(task).map(|v| v.numbers.budget)
    }
    /// Deadline actually stored by the real task child.
    #[must_use]
    pub fn task_deadline(&self, task: u64) -> Option<skein_lib::Wall> {
        self.task_record(task)?.authority.budget.deadline
    }

    #[must_use]
    pub fn worker_budget(&self, task: u64) -> Option<u64> {
        self.engine
            .driver
            .world
            .peers
            .as_ref()
            .expect("workers")
            .workers
            .iter()
            .flat_map(|w| &w.seen)
            .find(|v| v.task == task)
            .map(|v| v.budget)
    }
}

impl Story {
    /// Whether the named request still has a durable client record.
    #[must_use]
    pub fn named_record_kept(&self, name: skein_lib::RequestKey) -> bool {
        self.front.store.contains_key(name.as_slice())
    }
    #[must_use]
    pub fn party_proposal(&self, number: u64) -> Option<&tasks::PersonProposal> {
        self.engine.driver.world.store.rows.values().find_map(|row| stored_party_proposal(row, number))
    }
}

fn stored_party_proposal(row: &jig_test_domain::Record, number: u64) -> Option<&tasks::PersonProposal> {
    match row {
        jig_test_domain::Record::Core(jig_domain_core::Record::Tasks(
            tasks::Stored::PersonProposal(value) | tasks::Stored::DecidedProposal(value),
        )) if value.number == number => Some(value.as_ref()),
        jig_test_domain::Record::Core(_) | jig_test_domain::Record::Connector { .. } => None,
    }
}

impl Story {
    /// A batch fixture whose owner may create a person task at their held role.
    #[must_use]
    pub fn live_person_batch(seed: u64) -> Self {
        let mut limits = crate::fixtures::query_limits();
        jig_test_profile::admit_person_reports(&mut limits, 0);
        let mut story = Self::configured(seed, &limits, crate::fixtures::person_batch_config(seed));
        story.sign_in();
        assert!(story.run_until(|s| s.client.link().state == jig_client::Link::Live, RUNNING_WAIT));
        story
    }
}

impl Story {
    /// A party may create the reserved gathering procedure as ordinary procedure delegation.
    #[must_use]
    pub fn live_gathering(seed: u64) -> Self {
        use jig_domain_authority as a;
        let mut config = crate::fixtures::batch_config(seed);
        let kinds: Box<[a::Executor]> =
            Box::new([a::Executor::Charter(1), a::Executor::Procedure(jig_domain_core::GATHERING)]);
        config.core.defaults.rules.ceiling.delegation.kinds.clone_from(&kinds);
        let policy = &mut config.core.seed_projects[0].policy.policy;
        policy.ceiling.delegation.kinds.clone_from(&kinds);
        for role in &mut policy.roles {
            role.authority.delegation.kinds.clone_from(&kinds);
        }
        let mut authority =
            a::Domain::new(config.core.defaults.rules.clone(), crate::fixtures::owner_limits().engine.authority)
                .expect("gathering rules");
        let mut out = skein_lib::Queue::uncapped();
        a::step(&mut authority, a::Event::Policy { project: 1, policy: policy.clone() }, &mut out);
        assert_eq!(out.pop(), Some(a::PolicyFact::Added { project: 1 }));
        config.core.seed_projects[0].policy.policy = authority.policy(1).expect("checked policy").clone();
        config.core.defaults.rules =
            a::Domain::new(authority.rules().clone(), *authority.limits()).expect("checked rules").rules().clone();
        let mut story = Self::configured(seed, &crate::fixtures::query_limits(), config);
        story.sign_in();
        assert!(story.run_until(|s| s.client.link().state == jig_client::Link::Live, RUNNING_WAIT));
        story
    }
}
