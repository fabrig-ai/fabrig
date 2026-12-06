//! Away and a goal's host call share the roots (temper/docs/design/testing/checks.md, 3).
use super::{Joint, client, engine_limits, fixtures, walking};
use jig_client_kit::harness::ClientId;
use jig_domain_people as people;
use skein_lib::{Duration, Token, Wall};
use temper_client_protocol_wire::v1 as w;
use temper_engine_domain as engine;
use temper_engine_domain_forge::DialPosition;
use temper_engine_domain_world::store::Store;

impl Joint {
    /// Change the signed-in person’s engine row without going through a page.
    pub fn set_dial(&mut self, client: ClientId, project: u32, position: &w::ReachDial, key: u8) {
        let sign_in = self.transport.sign_in(client).expect("signed-in fixture client");
        let reply = Token::new(u64::from(key));
        let position = match position {
            w::ReachDial::HandsOn => DialPosition::HandsOn,
            w::ReachDial::AsSet => DialPosition::AsSet,
            w::ReachDial::HandsOff => DialPosition::HandsOff,
        };
        fixtures::work_ways::send_application(
            &mut self.engine,
            project,
            sign_in,
            reply,
            [key; 16],
            [key; 32],
            engine::Application::SetDial { project, position },
        );
        for _ in 0..200 {
            self.engine.advance(true);
            if let Some(answer) = fixtures::work_ways::application_answer(&self.engine, reply) {
                assert!(
                    matches!(
                        answer,
                        engine::ApplicationAnswer::SetDial(temper_engine_domain_forge::SetDialAnswer::Dial)
                    ),
                    "SetDial answer: {answer:?}"
                );
                return;
            }
        }
        panic!("SetDial did not answer");
    }

    /// The people and role acts run alongside a goal's judgement.
    #[must_use]
    pub fn with_away_people(seed: u64, limits: client::Limits) -> Self {
        let mut bounds = engine_limits();
        bounds.people.sign_in_lifetime = Duration::from_secs(24 * 60 * 60);
        // The goal, membership, two Home entries and setting requests retain distinct replies.
        bounds.people.requests = 17;
        bounds.authority.roles = 2;
        bounds.documents.executors = 2;
        let configs = std::array::from_fn(|_| {
            let mut config = walking::config(seed);
            config.core.connectors = Box::new([fixtures::FORGE]);
            let policy = &mut config.core.seed_projects[0].policy.policy;
            let owner = policy.roles[0].clone();
            let mut member = owner.clone();
            member.number = people::Role::Member.number();
            member.decides = jig_domain_authority::Proposals(0);
            policy.roles = Box::new([owner, member]);
            fixtures::configure_work_ways(&mut config, &mut bounds);
            config
        });
        Self::with_engine(seed, &limits, Store::new(), configs, &bounds, 1)
    }

    /// A tracked goal requested by the signed-in person, with the control tools.
    pub fn begin_away_goal(&mut self) -> u64 {
        self.answer_runs = false;
        fixtures::adopt_away_goal_way(self);
        let task = fixtures::start_report_work(self, 1, 83, b"Make a small fix", None);
        self.drain();
        assert_eq!(self.assignments.last().expect("goal assigned").task, task);
        assert!(self.engine.task(task).expect("live goal").tracked.is_some());
        task
    }
}

impl Joint {
    /// Away's Home sequence uses the stock ways setting and a goal's report.
    #[must_use]
    pub fn with_away_sequence(seed: u64, limits: client::Limits, budgets_on: bool) -> Self {
        Self::away_sequence(seed, &limits, false, Box::new([]), true, budgets_on)
    }

    /// The same goal sequence with a fake push service and restored subscriptions.
    #[must_use]
    pub fn with_away_push_sequence(
        seed: u64,
        limits: client::Limits,
        push: bool,
        devices: Box<[temper_engine_domain_forge::Device]>,
    ) -> Self {
        Self::away_sequence(seed, &limits, push, devices, false, false)
    }

    fn away_sequence(
        seed: u64,
        limits: &client::Limits,
        push: bool,
        devices: Box<[temper_engine_domain_forge::Device]>,
        previous_look: bool,
        budgets_on: bool,
    ) -> Self {
        use temper_engine_domain_world::{direct::Driver, kinds};
        let mut bounds = engine_limits();
        bounds.people.requests = 16;
        bounds.documents.executors = 2;
        bounds.tasks.charters = kinds::limits().tasks.charters;
        bounds.people.amendment_bytes = kinds::limits().people.amendment_bytes;
        bounds.tasks.depth = 3;
        bounds.tasks.tree_tasks = 3;
        bounds.fleet.slots = 2;
        // The goal's decision, note and question calls coexist.
        bounds.call_records = 8;
        // Retained goal news, the overturn and the next question's answer credit coexist until its turn commits.
        bounds.tasks.inbox_bytes =
            bounds.tasks.message_bytes.checked_mul(4).expect("offer notice, news, message and answer fit");
        // The chat retains both questions and their answer notices beside its goal's result credit.
        bounds.tasks.inbox_messages = 8;
        bounds.people.inbox_recipients = 2 * bounds.tasks.inbox_messages + bounds.authority.roles + 4;
        let [bootstrap, config, restart] = std::array::from_fn(|_| {
            let mut config = walking::config(seed);
            if push {
                config.forge.push = Some(Box::new([b"http://push.test:4000".as_slice().into()]));
            }
            config.core.connectors = Box::new([fixtures::FORGE]);
            let kinds = kinds::configuration(&bounds);
            config.core.kinds = temper_engine_service_stock::stock::kinds(&bounds, fixtures::FORGE);
            config.core.defaults.charters = kinds.core.defaults.charters;
            config.kinds_stock = kinds.kinds_stock;
            config.core.defaults.rules.ceiling.notes = jig_domain_authority::Scopes::GOAL;
            config.core.defaults.rules.ceiling.delegation.depth = 3;
            config.core.defaults.rules.ceiling.delegation.tasks = 3;
            let policy = &mut config.core.seed_projects[0].policy.policy;
            policy.ceiling.notes = jig_domain_authority::Scopes::GOAL;
            policy.roles[0].authority.notes = jig_domain_authority::Scopes::GOAL;
            policy.ceiling.delegation.depth = 3;
            policy.roles[0].authority.delegation.depth = 3;
            policy.ceiling.delegation.tasks = 3;
            policy.roles[0].authority.delegation.tasks = 3;
            config.core.defaults.templates[0].contract = jig_domain_tasks::Contract::Report { words: 128 };
            fixtures::configure_copy_work(&mut config, &mut bounds);
            config
        });
        let forges = super::restored_forges(Store::new(), walking::config(seed), &config, &bounds);
        let mut records =
            temper_engine_domain_world::fixtures::account_rows(&config.core.settings.llm_providers).into_vec();
        records.extend(forges.rows.into_values().filter(|row| matches!(row, engine::Record::Forge { .. })));
        for device in devices {
            records.push(engine::Record::Forge { row: Box::new(temper_engine_domain_forge::Stored::Device(device)) });
        }
        if previous_look {
            use temper_engine_domain_forge::{Looked, Stored};
            records.push(engine::Record::Forge {
                row: Box::new(Stored::Looked(Looked {
                    party: fixtures::PARTY,
                    project: 1,
                    previous: Some(Wall::EPOCH),
                    latest: Wall::EPOCH,
                    seen: 0,
                    next_seen: 0,
                    seen_main: 0,
                    next_seen_main: 0,
                    read: None,
                    read_main: 0,
                    brief_deferred: Some(false),
                })),
            });
        }
        let mut driver = Driver::cold(Store::with_limits(&bounds), bootstrap, &bounds);
        driver.settle();
        let mut store = driver.take_store();
        store.seed(records.into_boxed_slice(), Box::new([]));
        let make = if budgets_on { Self::with_engine_budgets_on } else { Self::with_engine };
        let mut front = make(seed, limits, store, [config, restart], &bounds, 2);
        front.engine.sign_in();
        front.engine.settle();
        let ways = temper_engine_domain_forge::settings::Value::Questions(temper_engine_domain_forge_change::Route::Up);
        front.engine.send(kinds::change(
            front.engine.session(),
            kinds::revision(&front.engine.store.rows),
            82,
            Box::new([kinds::item(6, 1, 1, &ways)]),
        ));
        front.engine.settle();
        assert_eq!(kinds::revision(&front.engine.store.rows), 2, "Away's project ways accepted");
        fixtures::adopt_away_goal_exit(&mut front);
        front
    }
}
