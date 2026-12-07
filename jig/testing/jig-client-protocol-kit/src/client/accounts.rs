//! Inputs and commit pacing for LLM account sign-in protocol stories.
use super::{Duration, Story, client, fixtures};
use jig_domain_accounts as accounts;
use jig_domain_link::{Form, Scheme};
use jig_test_domain::test_support as domain_test;

impl Story {
    #[must_use]
    pub fn account_sign_in(seed: u64, offered: bool) -> Self {
        Self::account_sign_in_with_owner(seed, offered, 7, false)
    }
    /// A second offered provider, 4, so that two sign-ins of one party replace neither.
    #[must_use]
    pub fn account_sign_in_two_providers(seed: u64) -> Self {
        Self::account_sign_in_with_owner(seed, true, 7, true)
    }
    #[must_use]
    pub fn ordinary_account_party(seed: u64) -> Self {
        // The printed link authenticates subject 7; this deployment’s first owner is 8.
        const OTHER_FIRST_OWNER: u64 = 8;
        Self::account_sign_in_with_owner(seed, true, OTHER_FIRST_OWNER, false)
    }
    fn account_sign_in_with_owner(seed: u64, offered: bool, owner: u64, second: bool) -> Self {
        let mut config = jig_test_profile::config(seed);
        for initial in &mut config.core.owners {
            initial.identity.subject = owner.to_be_bytes().into();
        }
        let provider = |number| accounts::Provider {
            list: None,
            name: if number == 3 { b"Fake".as_slice().into() } else { b"Other".as_slice().into() },
            signed_in_plan: true,
            manage_usage: Some(b"https://usage.example/".as_slice().into()),
            number,
            offers: accounts::Offers { sign_in: offered, key: false, programs: Box::new([]) },
        };
        let providers: Box<[accounts::Provider]> =
            if second { Box::new([provider(3), provider(4)]) } else { Box::new([provider(3)]) };
        config.core.settings.models[0].provider = 3;
        for charter in &mut config.core.defaults.charters {
            charter.policy.model.provider = 3;
        }
        config.core.settings.llm_providers = accounts::Providers { providers };
        config.core.defaults.providers = jig_test_profile::fixtures::provider_references(&config.core.settings);
        let mut limits = fixtures::owner_limits();
        limits.engine.accounts.accounts = 2;
        limits.engine.people.sign_ins = 3;
        let mut story = Self::configured(seed, &limits, config);
        story.sign_in();
        assert!(story.run_until(|s| s.client.link().state == client::Link::Live, Duration::from_secs(1)));
        story
    }
    /// The fake accounts component supplies the newly signed-in source's first grant.
    pub fn grant_account_sign_in(&mut self, source: u32) {
        self.engine.driver.world.send(jig_test_domain::Event::Engine(jig_domain_core::Event::Account(
            accounts::Event::Component(accounts::FromComponent::Granted {
                form: Form::Credential(Scheme::Bearer),
                account: source,
                generation: 1,
                valid: Duration::from_secs(60),
            }),
        )));
    }
    /// Account key inputs observed after the fake secrets store kept their values.
    #[must_use]
    pub fn account_key_inputs(&self) -> &[jig_domain_core::Carried] {
        &self.engine.account_keys
    }
    #[must_use]
    pub fn malformed_requests(&self) -> u32 {
        self.engine.not_records
    }
    #[must_use]
    pub fn erased_carried(&self) -> &[u64] {
        &self.engine.erasures
    }
    /// Queue complete client account sign-in inputs as one burst into the existing core world.
    pub fn hold_account_sign_in_burst(&mut self) {
        self.engine.account_sign_in_burst = Some(Vec::new());
    }
    #[must_use]
    pub fn account_sign_in_burst_len(&self) -> usize {
        self.engine.account_sign_in_burst.as_ref().map_or(0, Vec::len)
    }
    pub fn release_account_sign_in_burst(&mut self) {
        let events = self.engine.account_sign_in_burst.take().expect("held account sign-in burst");
        self.engine.driver.world.send_all(events);
    }
}

impl Story {
    /// Room for the deployment's account and two client-created own key accounts.
    #[must_use]
    pub fn named_accounts(seed: u64) -> Self {
        let mut limits = fixtures::owner_limits();
        limits.engine.accounts.accounts = 3;
        limits.engine.accounts.holder_accounts = 2;
        limits.engine.people.sign_ins = 3;
        // Two keys, Create, SetUses, Stop, Move, Stop and Release, retained together.
        limits.engine.people.requests = 8;
        limits.engine.people.projects = 2;
        limits.engine.tasks.batch = 2;
        // The two public Create members and the later project-funded copy.
        limits.engine.tasks.project_tasks = 3;
        limits.engine.tasks.tasks = 3;
        limits.engine.authority.batch = 2;
        let mut config = fixtures::batch_config(seed);
        let mut policy = config.core.seed_projects[0].policy.policy.clone();
        // Leave 100 in the project's period for the Move story's directly funded task.
        policy.roles[0].period_spend = policy.period_spend - 100;
        config.core.seed_projects[0].policy.policy = policy;
        let mut story = Self::configured(seed, &limits, config);
        story.sign_in();
        assert!(story.run_until(|s| s.client.link().state == client::Link::Live, Duration::from_secs(1)));
        story.grant_deployment_role();
        story
    }
    /// Script the lower account input; public Resume still crosses the real client path.
    pub fn limit_account_source(&mut self, source: u32) {
        self.engine.driver.world.send(jig_test_domain::Event::Engine(jig_domain_core::Event::Account(
            accounts::Event::Limited { account: source, reset: None },
        )));
    }
    /// An application's project-funded task, copied from a client's ordinary bounded spec.
    pub fn project_paid_copy(&mut self, task: u64, number: u64) {
        use jig_domain_tasks as tasks;
        let row = self.task_record(task).expect("source task").clone();
        let counters = &mut domain_test::core_mut(&mut self.engine.driver.world.domain).counters;
        for _ in counters.deployment().tasks..number {
            jig_domain_core::fresh(counters, jig_domain_core::Family::Task).expect("fixture task number");
        }
        let period = match row.funder {
            tasks::Funder::Pool { period, .. } | tasks::Funder::Period { period, .. } => period,
            tasks::Funder::Task(_) | tasks::Funder::Recurring { .. } => panic!("direct source task"),
        };
        let executor = row.executor();
        let mut authority = row.authority;
        authority.budget.spend = 20;
        self.engine.driver.world.send(jig_test_domain::Event::connector_up(
            jig_core_kit::fixtures::CONNECTOR,
            jig_domain_contract::Up::Procedures(jig_domain_contract::procedures::Up::Make {
                reads_project: false,
                maker: None,
                places: Box::new([]),
                reply: Some(skein_lib::ReplyTo::new(skein_lib::Token::new(u64::MAX - 3))),
                creator: tasks::Party::Deployment { project: row.project },
                batch: Box::new([tasks::New {
                    wake_mark: false,
                    recipe: None,
                    recipes: None,
                    symbols: Box::new([]),
                    charter: None,
                    cadence: None,
                    charter_scope: tasks::CharterScope::Project,
                    deadline: tasks::Deadline::Named,
                    number,
                    project: row.project,
                    executor,
                    llm: None,
                    spec: row.spec,
                    contract: row.contract,
                    authority,
                    numbers: tasks::Numbers { budget: 20, spent: 0, spent_below: 0, reserved: 0 },
                    funder: tasks::Funder::Period { project: row.project, period },
                    dependencies: Box::new([]),
                    holdings: Box::new([]),
                    wake: row.wake,
                    recurring: None,
                    tracked: None,
                    label: row.label,
                    flags: row.flags,
                }]),
            }),
        ));
    }
}

impl Story {
    /// Public program requests have no secret-bearing component below accounts.
    #[must_use]
    pub fn program_sources(seed: u64) -> Self {
        let mut config = jig_test_profile::config(seed);
        config.core.settings.models[0].provider = 3;
        for charter in &mut config.core.defaults.charters {
            charter.policy.model.provider = 3;
        }
        config.core.defaults.workers = [Box::<[u8]>::from(b"unavailable".as_slice())]
            .into_iter()
            .enumerate()
            .map(|(index, name)| jig_domain_core::settings::WorkerSetting {
                number: u32::try_from(index + 1).expect("fixture worker count"),
                name,
                places: 4,
                digest: Some([7; 32]),
                withdrawn: false,
            })
            .collect();
        config.core.settings.llm_providers = accounts::Providers {
            providers: Box::new([accounts::Provider {
                list: None,
                number: 3,
                name: b"Fake".as_slice().into(),
                signed_in_plan: false,
                manage_usage: Some(b"https://usage.example/".as_slice().into()),
                offers: accounts::Offers {
                    sign_in: false,
                    key: false,
                    programs: Box::new([b"claude_code".as_slice().into()]),
                },
            }]),
        };
        config.core.defaults.providers = jig_test_profile::fixtures::provider_references(&config.core.settings);
        let mut limits = fixtures::owner_limits();
        limits.engine.people.sign_ins = 3;
        limits.engine.accounts.accounts = 2;
        limits.engine.accounts.holder_accounts = 2;
        limits.engine.people.requests = 8;
        let mut story = Self::configured_peers(
            seed,
            &limits,
            config,
            jig_core_kit::peers::Peers::new(Vec::new(), Vec::new()),
            fixtures::domain_limits(),
        );
        story.sign_in();
        assert!(story.run_until(|s| s.client.link().state == client::Link::Live, Duration::from_secs(1)));
        story
    }
}
