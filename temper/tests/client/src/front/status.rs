//! Home's looks through the joined roots (temper/docs/design/testing/tiers.md, 1.1).
use super::{HostAnswer, Joint, LandingMode, client, engine, engine_limits, fixtures, walking};
use jig_client_kit::harness::ClientId;
use skein_lib::Duration;
use temper_engine_domain::{Parts, Record};
use temper_engine_domain_world::store::Store;

const SESSION: Duration = Duration::from_secs(2 * 60 * 60);
const REPOSITORY: u32 = 7; // The shop in fixtures::REPOSITORIES.

impl Joint {
    /// The person's session spans two sittings of Home's fake clock.
    #[must_use]
    pub fn with_status_people(seed: u64, limits: client::Limits, status_agent_on: bool) -> Self {
        let mut bounds = engine_limits();
        bounds.people.sign_in_lifetime = SESSION;
        let configs = std::array::from_fn(|_| {
            let mut config = walking::config(seed);
            config.core.connectors = Box::new([fixtures::FORGE]);
            fixtures::declare_status_agent(&mut config, &bounds);
            // As in dismissed.rs, reserve watches for the people's facts rather than goals.
            config.core.defaults.templates = config
                .core
                .defaults
                .templates
                .into_vec()
                .into_iter()
                .filter(|template| template.number != jig_client::shapes::GOAL)
                .collect();
            config
        });
        let mut front = Self::with_engine(seed, &limits, Store::new(), configs, &bounds, 1);
        if status_agent_on {
            fixtures::enable_status_agent(&mut front, &[1]);
        }
        front
    }

    /// Home and a pushed change share the forge's real CI, review and landing path.
    #[must_use]
    pub fn with_status_landing(seed: u64, limits: client::Limits) -> Self {
        Self::status_landing(seed, &limits, LandingMode::Change)
    }

    /// Home and both landings of one goal share the real engine.
    #[must_use]
    pub fn with_status_goal_landing(seed: u64, limits: client::Limits) -> Self {
        Self::status_landing(seed, &limits, LandingMode::Goal)
    }

    fn status_landing(seed: u64, limits: &client::Limits, mode: LandingMode) -> Self {
        let mut front = Self::change_landing(seed, limits, Some(SESSION), mode, false, None, None);
        if matches!(mode, LandingMode::Goal) {
            fixtures::adopt_status_goal_way(&mut front);
        } else {
            fixtures::adopt_copy_ways(&mut front, &[b"build"]);
        }
        fixtures::enable_status_agent(&mut front, &[1]);
        front
    }

    /// Reopen the store with the declarations used to set the switch.
    pub fn restart_status_people(&mut self, offline: Duration) {
        let configs = std::array::from_fn(|_| self.engine.restart_configuration());
        self.restart_people(offline, configs);
    }

    /// Hand an already pushed branch to the real change procedure.
    pub fn begin_status_landing(&mut self) -> u64 {
        const BRANCH: &[u8] = b"temper/status";
        self.engine.forge.as_mut().expect("fake forge").push_branch(REPOSITORY, BRANCH);
        fixtures::goal_with_pushed_change(self, BRANCH)
    }

    /// Start a tracked goal holding its own branch (temper/docs/design/domain/forge/branches.md, 1).
    pub fn begin_status_goal(&mut self) -> u64 {
        let goal = fixtures::start_report_work(self, 1, 92, b"Land one piece of work", None);
        assert!(
            self.engine.delivered.iter().any(|delivery| {
                matches!(delivery, engine::Delivery::Assigned { assignment, .. } if assignment.task == goal)
            }),
            "assigned goal: {:?}",
            self.engine.task(goal)
        );
        goal
    }

    /// The goal delegates a change into its own branch.
    pub fn status_goal_change(&mut self, goal: u64) -> u64 {
        let mut call = engine::ChangeCall::words(b"Land the work".as_slice().into(), None);
        call.recipe = Some(b"update".as_slice().into());
        let answer = self.host_tool(
            goal,
            1,
            engine::Tool::Start {
                batch: Box::new([engine::StartCall { wake_mark: false, call, advisor: None, agree: None }]),
            },
        );
        let HostAnswer::Tool(engine::CallAnswer::Delegated(made)) = answer else { panic!("goal change: {answer:?}") };
        made[0].task
    }

    /// Publish CI for the new head in the goal's branch, not the producer's head.
    pub fn check_status_branch(&mut self, branch: &[u8]) {
        use skein_forge::api::{Answer, Check, Op, Read, Repository, Write};
        let repository = Repository { forge: 1, repository: REPOSITORY };
        let stand = self.engine.forge.as_mut().expect("goal branch's forge");
        let Answer::Commit(commit) = stand.read(repository, Read::Branch { branch: branch.into() }) else {
            panic!("the goal holds a merged branch");
        };
        stand.call(
            skein_lib::Token::new(8703),
            repository,
            Op::Write(Write::Status {
                commit,
                context: b"build".as_slice().into(),
                check: Check::Passed,
                description: Box::new([]),
                link: Box::new([]),
            }),
            &self.engine.env.limits.forge.client,
        );
        assert_eq!(stand.replies().len(), 1);
    }

    /// When its report is ready the engine lands the goal's branch whole.
    pub fn close_status_goal(&mut self, goal: u64) -> u64 {
        use jig_domain_tasks as tasks;
        let task = self.engine.task(goal).expect("goal waiting for its change");
        let attempt = task.attempt;
        let spent = task.run_spent();
        let read = task.inbox.last().map(|message| message.number);
        let turns = task.turn() + 1;
        let words = b"Landed one piece of work";
        self.engine.send(temper_engine_domain_world::protocol::turn(
            fixtures::QUESTION_WORKER,
            goal,
            attempt,
            turns,
            spent,
            read,
            words,
        ));
        let mut end = self.engine.answer_event(
            fixtures::QUESTION_WORKER,
            goal,
            attempt,
            spent,
            tasks::End::Finished {
                result: tasks::TaskResult::Report { raised: Box::new([]), words: words.as_slice().into() },
                cancel_delegates: false,
            },
            Parts::none(),
        );
        let engine::Event::Worker(engine::WorkerInput::Link {
            link: engine::Link::Up { up: jig_domain_host::LinkUp::Answer { answer, .. }, .. },
            ..
        }) = &mut end
        else {
            unreachable!("worker answer")
        };
        answer.turns = turns;
        answer.read = read.map(skein_lib::Token::new);
        self.engine.send(end);
        self.settle();
        self.engine
            .store
            .rows
            .values()
            .find_map(|record| match record {
                Record::Forge { row } if let temper_engine_domain_forge::Stored::ChangeHot(row) = row.as_ref() => self
                    .engine
                    .store
                    .change(row.task)
                    .filter(|change| change.goal == Some(goal) && change.base.as_ref() == b"main")
                    .map(|change| change.task),
                _ => None,
            })
            .unwrap_or_else(|| {
                panic!(
                    "whole goal landing: {:?}; goal row: {:?}",
                    self.engine
                        .store
                        .rows
                        .values()
                        .filter_map(|record| match record {
                            Record::Forge { row }
                                if let temper_engine_domain_forge::Stored::ChangeHot(row) = row.as_ref() =>
                                Some((row.task, row.change.state.clone())),
                            _ => None,
                        })
                        .collect::<Vec<_>>(),
                    self.engine.task(goal).map(|row| (&row.phase, row.closer, row.parked_result(), &row.inbox))
                )
            })
    }

    /// Supply the child producer's output to its real change procedure.
    pub fn push_status_child(&mut self, child: u64) {
        use jig_domain_tasks as tasks;
        let change = self.engine.store.change(child).expect("child change");
        let producer = self
            .assignments
            .iter()
            .rev()
            .find(|run| self.engine.task(run.task).is_some_and(|row| row.requester == tasks::Party::Task(child)))
            .expect("child producer assignment");
        let run = self.engine.task(producer.task).expect("child producer");
        let tasks::Contract::Change { connector, kind, .. } = run.contract else { panic!("change contract") };
        let item = &producer.workspace.repositories[0];
        let stand = self.engine.forge.as_mut().expect("fake forge");
        let (expected, head) = stand.prepare_checked_push(change.repository.repository, &change.branch, true);
        stand.push_prepared(change.repository.repository, &change.branch, expected, head, true);
        self.engine.answer(
            fixtures::QUESTION_WORKER,
            producer.task,
            producer.attempt,
            5,
            tasks::End::Finished {
                result: tasks::TaskResult::Change {
                    raised: Box::new([]),
                    title: tasks::ChangeTitle::new(b"Small fix".as_slice().into()),
                    connector,
                    kind,
                    resource: item.tag,
                    words: b"pushed".as_slice().into(),
                },
                cancel_delegates: false,
            },
            Parts::none(),
        );
        self.settle();
    }

    /// Answer the blocking gate once the worker has received its assignment.
    pub fn approve_status_landing(&mut self, goal: u64) {
        use jig_domain_tasks as tasks;
        let gate = self.engine.store.rows.values().find_map(|record| {
            if let Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row))) = record
                && row.root == goal
                && row.number != goal
                && self.hosted_attempt(row.number) == Some(row.attempt)
                && matches!(row.contract, tasks::Contract::Verdict { .. })
            {
                Some((row.number, row.attempt, row.requester))
            } else {
                None
            }
        });
        if let Some((task, attempt, requester)) = gate {
            self.engine.answer(
                fixtures::QUESTION_WORKER,
                task,
                attempt,
                0,
                tasks::End::Finished {
                    result: tasks::TaskResult::Verdict {
                        raised: Box::new([]),
                        code: 1,
                        fields: Box::new([]),
                        words: b"approved".as_slice().into(),
                    },
                    cancel_delegates: false,
                },
                Parts::none(),
            );
            // The stand has published the merged goal head's CI. Reproduce the provider hint
            // so the closer's whole change can read it without relying on the next poll.
            if let tasks::Party::Task(change) = requester
                && let Some(row) = self.engine.store.change(change)
                && row.branch.as_ref() == format!("temper/{goal}/g{goal}").as_bytes()
                && let temper_engine_domain_forge_change::State::Gating { head, .. } = row.change.state
            {
                self.engine.send(engine::Event::Forge(Box::new(temper_engine_domain_forge::Event::Hint {
                    hint: skein_forge::api::Hint {
                        repository: row.repository,
                        change: skein_forge::api::Change::Commit(head),
                        key: None,
                    },
                })));
            }
            self.engine.settle();
        }
    }

    /// Wire sends of project 1's entry look, including duplicate attempts.
    #[must_use]
    pub fn status_looks(&self, who: ClientId) -> usize {
        self.status_looks.get(&who).copied().unwrap_or(0)
    }

    pub(super) fn count_status_look(&mut self, who: ClientId, request: &client::Request) {
        if let client::Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: jig_client::Down::Send { request, .. } },
        } = request
            && Some(request) == client::forge::status::ask(1, &self.limits.forge).as_ref()
        {
            *self.status_looks.entry(who).or_default() += 1;
        }
    }
}

impl Joint {
    /// Stock funding and delegation beside the landing stand; the person adds their plan by sign-in
    /// (temper/docs/design/domain/forge/status-agent.md, 1; temper/docs/design/protocol/configuration/stock.md).
    #[must_use]
    pub fn with_plan_status(seed: u64, limits: client::Limits) -> Self {
        let mut bounds = temper_engine_domain_world::forge_routes::box_limits();
        bounds.people.sign_in_lifetime = SESSION;
        bounds.tasks.run_inbox = temper_engine_domain_world::protocol::bounds().inbox;
        let configs = std::array::from_fn(|_| {
            let mut config = walking::config(seed);
            let models = config
                .core
                .settings
                .models
                .iter()
                .enumerate()
                .map(|(at, model)| jig_domain_core::settings::CatalogueModel {
                    first_read: None,
                    number: u32::try_from(at).expect("fixture model number") + 1,
                    model: model.clone(),
                    shown: None,
                    description: None,
                    picker: true,
                    withdrawn: false,
                    source: jig_domain_core::settings::ModelSource::Stock,
                    estimated: false,
                })
                .collect();
            let mut defaults = temper_engine_service_stock::stock::with_models(models, bounds.tasks.result_bytes);
            // Scripted workers need the world's small run bounds, with stock policy and delegation.
            for charter in &mut defaults.charters {
                let number = charter.number;
                *charter = walking::charter();
                charter.number = number;
            }
            config.core.seed_projects[0].policy = defaults.policies.get(&1).expect("stock policy 1").clone();
            defaults.workers.clone_from(&config.core.defaults.workers);
            defaults.providers.clone_from(&config.core.defaults.providers);
            config.core.defaults = defaults;
            config.core.connectors = Box::new([fixtures::FORGE]);
            let provider = &mut config.core.settings.llm_providers.providers[0];
            provider.name = b"openai".as_slice().into();
            provider.signed_in_plan = true;
            let landing = temper_engine_domain::LandingRule {
                sets: Box::new([]),
                connector: fixtures::FORGE,
                kind: 4,
                enforce: true,
                pattern: jig_domain_authority::Pattern {
                    segments: [b"forge".as_slice(), fixtures::FORGE_HOST, b"acme", b"shop", b"branch"]
                        .map(Box::from)
                        .into(),
                    last: jig_domain_authority::Last::Exact(b"main".as_slice().into()),
                },
                ci: true,
                up_to_date: true,
                pull_request: true,
                gates: Box::new([temper_engine_domain::Gate {
                    number: 1,
                    blocking: true,
                    freshness: temper_engine_domain::Freshness::Exact,
                }]),
                approvals: Box::new([]),
            };
            let scripted = config.core.defaults.charters[0].number;
            config.kinds_stock =
                temper_engine_domain::landing_stock(&[landing], &skein_lib::Map::with_capacity(0), scripted, 4);
            fixtures::declare_status_agent(&mut config, &bounds);
            fixtures::configure_copy_work(&mut config, &mut bounds);
            config.core.defaults.charters.iter_mut().find(|row| row.number == 4).expect("reviewer").name =
                Some(b"reviewer".as_slice().into());
            config
        });
        let bootstrap = temper_engine_domain_world::oracle::config::copy(&configs[0]);
        // Start with production's durable rows and no deployment account sources.
        let mut driver =
            temper_engine_domain_world::direct::Driver::cold(Store::with_limits(&bounds), bootstrap, &bounds);
        driver.period_sent = true;
        driver.settle();
        driver.send(temper_engine_domain::Event::Party(temper_engine_domain::PartyInput::Period {
            project: 1,
            period: 1,
            budget: configs[1].core.defaults.rules.period_spend,
            next: None,
        }));
        driver.settle();
        let mut store = driver.take_store();
        store.seed(plan_status_forge(&configs[1].forges[0]), Box::new([]));
        let mut front = Self::with_engine(seed, &limits, store, configs, &bounds, 1);
        // The story answers assigned workers while their run deadlines remain armed.
        front.settles_with_a_deadline_armed = true;
        let files = fixtures::landing_way_files();
        let mut stand = temper_engine_domain_world::forge_stand::ForgeStand::with_checks_and_files(
            fixtures::REPOSITORIES,
            &[b"build"],
            &files,
        );
        stand.grant(b"acme/shop", 2, skein_fake_forge_domain::api::Permission::None);
        front.engine.forge = Some(stand);
        fixtures::adopt_change_repository(&mut front);
        fixtures::enable_status_agent(&mut front, &[1]);
        front
    }
}

fn plan_status_forge(configured: &temper_engine_domain_forge::Configured) -> Box<[Record]> {
    use temper_engine_domain_forge::{Address, Bot, ForgeRecord, ForgeState, Place, Stored};
    Box::new([
        Record::Forge {
            row: Box::new(Stored::Forge(ForgeRecord {
                person: None,
                git_program: None,
                link_client: None,
                number: configured.number,
                kind: configured.kind,
                mode: configured.mode,
                state: ForgeState::Kept,
                place: Place {
                    api: Address { host: fixtures::FORGE_HOST.into(), port: 443, tls: None },
                    git: configured.git.clone(),
                    web: configured.web.clone(),
                },
                read_only: configured.read_only,
                bot: Bot { login: configured.bot.clone(), name: Box::new([]), email: Box::new([]) },
                asked: configured.asked,
                first: None,
            })),
        },
        Record::Forge { row: Box::new(Stored::ForgeNumber { last: configured.number }) },
    ])
}
