//! Fixture for exercising the root's role-file decisions over its typed store.
#[macro_export]
macro_rules! role_file_fixture {
    ($root:path) => {
        mod step_role_file_fixture {
            use super::{
                step_project_fixture::World,
                step_start_fixture::{self, StartStore},
            };
            use $root as engine;
            use engine::{
                Config, Delivery, Domain, Event, Limits, PartyInput, PartyRequest, Record, Request, RoleAct, StoreInput,
                StoreRequest, Write,
            };
            use jig_domain_contract::{
                ops::{Act, Actor, Cadence, Op as PartyOp},
                requests::ApplicationScope,
            };
            use jig_domain_core::{self as core, engine::store as core_store, test_access};
            use jig_domain_people as people;
            use jig_domain_tasks as tasks;
            use skein_fake_forge_domain as fake;
            use skein_forge::api::{Error, Op};
            use skein_lib::{Duration, Env, List, Queue, ReplyTo, Time, Token, Wall};
            use temper_engine_domain_forge as forge;
            use temper_engine_step_kit::project_charters::{HOME, MAIN, PROJECT, REPOSITORY, owned_repository};

            pub(crate) const OWNER: u64 = 1;
            pub(crate) const SECOND_OWNER: u64 = 2;
            pub const OWNER_SIGN_IN: u64 = 1;
            pub const FINDINGS_WATCH: Token = Token::new(415);
            pub const CHARTER: &[u8] = b".temper/charters/triager.md";
            pub(crate) const ROLE: &[u8] = b".temper/roles/triager.toml";
            pub const SORTER: &[u8] = b".temper/roles/sorter.toml";
            pub const WORDS: &[u8] = b"+++\nsettings = 'standing-role'\n+++\nLabel questions.\n";
            pub const WORDS_B: &[u8] = b"+++\nsettings = 'standing-role'\n+++\nLabel proposals.\n";
            pub const A: &[u8] =
                b"charter = 'triager'\nbrief = 'Sort the project notes.'\nbudget = '0.60'\ncadence = '2026-12-07T06:00Z/24h'\n";
            pub const B: &[u8] =
                b"charter = 'triager'\nbrief = 'Sort the project findings.'\nbudget = '0.70'\ncadence = '2026-12-07T06:00Z/48h'\n";

            pub fn configuration() -> (Config, Limits) {
                let mut limits = step_start_fixture::limits();
                limits.tasks.charters = 5;
                limits.people.act_grants = 1;
                limits.people.requests = 32;
                limits.authority.executors = 4;
                limits.tasks.executor_kinds = 4;
                limits.documents.executors = limits.tasks.executor_kinds;
                limits.tasks.inbox_bytes = 512;
                let mut config = step_start_fixture::config(7);
                let first = &config.core.defaults.charters[0];
                let mut charters = List::with_capacity(4);
                charters.push(first.clone()).unwrap();
                for (number, name) in [(13, b"standing-role".as_slice()), (14, b"triager"), (15, b"unmanaged")] {
                    let mut charter = first.clone();
                    charter.number = number;
                    charter.name = Some(name.into());
                    charter.policy.resume = true;
                    charters.push(charter).unwrap();
                }
                config.core.defaults.charters = charters.into_boxed();
                let kinds = [1, 13, 14, 15].map(jig_domain_authority::Executor::Charter);
                config.core.defaults.rules.ceiling.delegation.kinds = kinds.into();
                let policy = &mut config.core.seed_projects[0].policy.policy;
                policy.ceiling.delegation.kinds = kinds.into();
                policy.roles[0].authority.delegation.kinds = kinds.into();
                config.core.grants = Box::new([people::ActGrant {
                    connector: 0,
                    may: Box::new([people::ActKind::MakeStanding, people::ActKind::AmendStanding, people::ActKind::Close]),
                }]);
                config.core.defaults.templates = Box::new([core::Template {
                    number: 7,
                    name: Some(b"standing-role".as_slice().into()),
                    shown: b"Standing role".as_slice().into(),
                    executor: people::TemplateExecutor::Charter(13),
                    contract: tasks::Contract::Report { words: limits.tasks.result_bytes },
                    shallower: 1,
                    budget: jig_domain_contract::recipes::TemplateBudget::Given,
                    deadline: jig_domain_contract::recipes::TemplateDeadline::None,
                    tracked: None,
                    flags: tasks::Flags { ended_by: tasks::EndedBy::Standing, listed: true, ..tasks::Flags::PLAIN },
                    grace: None,
                    llm: None,
                    resources: Box::new([]),
                    label: 3,
                    cadence: Some(Cadence { anchor: Wall::EPOCH, period: Duration::from_secs(86_400) }),
                }]);
                (config, limits)
            }


            pub fn started(store: &mut StartStore, pending: bool) -> (Domain, Env<Limits>) {
                started_with(store, pending, configuration())
            }


            pub fn started_with(store: &mut StartStore, pending: bool, (config, limits): (Config, Limits)) -> (Domain, Env<Limits>) {
                let mut root = Domain::new(config, &limits).unwrap();
                let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
                engine::step(&mut root, &env, Event::Restart { pending });
                store.run(&mut root, &env, false);
                (root, env)
            }


            pub fn world() -> World {
                world_with_refusal(None)
            }


            pub fn world_with_refusal(refusal: Option<RoleAct>) -> World {
                let mut store = StartStore::new();
                started(&mut store, false);
                for row in store.rows.values_mut() {
                    if let Record::Core(core::Record::Core(core::CoreRecord::Deployment(header))) = row {
                        header.budgets = jig_domain_contract::settings::Budgets::On;
                    }
                }
                let mut repository = owned_repository(HOME.forge);
                repository.project = PROJECT;
                repository.owner = b"acme".as_slice().into();
                repository.name = b"shop".as_slice().into();
                repository.home = true;
                store.keep(Record::Forge { row: Box::new(forge::Stored::Repository(repository)) });
                store.keep(Record::Core(core::Record::People(people::Stored::Person {
                    number: SECOND_OWNER,
                    identity: people::Identity {
                        key: people::IdentityKey { provider: 0, subject: b"second owner".as_slice().into() },
                        login: Box::new([]),
                        name: Box::new([]),
                    },
                })));
                store.keep(Record::Core(core::Record::People(people::Stored::SignIn {
                    number: OWNER_SIGN_IN,
                    person: OWNER,
                    expires: Wall::from_nanos(u64::MAX),
                })));
                for project in [0, PROJECT] {
                    store.keep(Record::Core(core::Record::People(people::Stored::Roles {
                        project,
                        holdings: Box::new([
                            people::Holding { person: OWNER, role: people::Role::Owner },
                            people::Holding { person: SECOND_OWNER, role: people::Role::Owner },
                        ]),
                    })));
                }
                let (mut config, limits) = configuration();
                match refusal {
                    Some(RoleAct::End) => {
                        config.core.grants[0].may = Box::new([people::ActKind::MakeStanding, people::ActKind::AmendStanding]);
                    }
                    Some(RoleAct::Change) => {
                        config.core.grants[0].may = Box::new([people::ActKind::MakeStanding, people::ActKind::Close]);
                    }
                    Some(RoleAct::Start) | None => {}
                }
                let (root, env) = started_with(&mut store, true, (config, limits));
                let mut world = World::with_engine(&[(CHARTER, WORDS)], root, env, store);
                world.revision_commit();
                world
            }


            pub fn settle(world: &mut World, cut: bool, fail_read: bool) -> Option<people::ActKey> {
                settle_watching(world, cut, fail_read, &mut List::uncapped())
            }


            pub fn settle_watching(
                world: &mut World,
                cut: bool,
                fail_read: bool,
                findings: &mut List<forge::Findings>,
            ) -> Option<people::ActKey> {
                let mut out = Queue::uncapped();
                for _ in 0..256_u32 {
                    engine::release(&mut world.root, &world.env, &mut out);
                    engine::release(&mut world.root, &world.env, &mut out);
                    match out.pop() {
                        Some(Request::Forge { call, repository, op: Op::Read(read) }) => {
                            assert_eq!(repository, HOME);
                            let result = if fail_read { Err(Error::Unavailable) } else { world.answer(read) };
                            world.event(Event::Forge(Box::new(forge::Event::Client(skein_forge_client::Event::Answered {
                                call,
                                result,
                                cost: 1,
                                free: 0,
                                rate: None,
                            }))));
                        }
                        Some(Request::Store(StoreRequest::Commit { number, writes })) => {
                            world.store.apply(&writes);
                            if cut {
                                for write in &writes {
                                    if let Write::Save(Record::Core(core::Record::People(people::Stored::Acted {
                                        key, act, ..
                                    }))) = write
                                        && let jig_domain_contract::ops::Op::MakeStanding { .. } = act.op
                                    {
                                        return Some(*key);
                                    }
                                }
                            }
                            world.event(Event::Store(StoreInput::Committed { number, fill: world.store.fill }));
                        }
                        Some(Request::Store(StoreRequest::Load { owner, range, after, most, .. })) => {
                            let (rows, next) = world.store.load(&range, after.as_ref(), most);
                            world.event(Event::Store(StoreInput::Loaded { owner, rows, next }));
                        }
                        Some(Request::Store(StoreRequest::Engine(core_store::Out::Load {
                            load,
                            range: core_store::Range::Read(range),
                        }))) => {
                            let core::reads::Scope::Retention { .. } = range.scope else { panic!("retention read") };
                            world.event(Event::Store(StoreInput::Engine(core_store::In::Loaded {
                                load,
                                result: core_store::Answer::Rows(core_store::Rows::Read { rows: Box::new([]), next: None }),
                            })));
                        }
                        Some(Request::Party(PartyRequest::Deliver(Delivery::ForgeDocument {
                            watcher: FINDINGS_WATCH,
                            document,
                        }))) => {
                            let forge::Document::Findings(document) = *document else {
                                panic!("the findings watch got another document")
                            };
                            findings.push(document).unwrap();
                            world.event(Event::Party(PartyInput::Delivered { watcher: FINDINGS_WATCH }));
                        }
                        Some(Request::Party(_)) => {}
                        Some(Request::ToChild(released)) => world.event(Event::Released(released)),
                        Some(other) => panic!("unexpected role output: {other:?}"),
                        None => return None,
                    }
                }
                panic!("role work did not settle")
            }


            pub fn revision(world: &World) -> &forge::DotTemperRevision {
                world.root.project_temper_revision(PROJECT).expect("home read")
            }


            pub fn observe(world: &mut World, cut: bool, fail_read: bool) -> Option<people::ActKey> {
                observe_watching(world, cut, fail_read, &mut List::uncapped())
            }


            pub fn observe_watching(
                world: &mut World,
                cut: bool,
                fail_read: bool,
                findings: &mut List<forge::Findings>,
            ) -> Option<people::ActKey> {
                let before = revision(world).observed;
                world.notice();
                for _ in 0..16_u32 {
                    world.event(Event::Resume);
                    let saved = settle_watching(world, cut, fail_read, findings);
                    if saved.is_some() || revision(world).observed > before {
                        return saved;
                    }
                    let next = world.root.next_deadline(&world.env).expect("the home has an outstanding observation");
                    world.env.now = world.env.now.max(next);
                    world.fake_env.now = world.env.now;
                    engine::fire(&mut world.root, &world.env);
                }
                panic!(
                    "the home's observation did not move: now {:?}, next {:?}, ready {}, admitted {}, revision {:?}",
                    world.env.now,
                    world.root.next_deadline(&world.env),
                    world.root.ready(),
                    engine::domain::admits(&world.root, &world.env.limits),
                    revision(world)
                )
            }


            pub fn land(world: &mut World, path: &[u8], content: &[u8]) {
                world.advance(path, content);
                observe(world, false, false);
            }


            pub fn reset(world: &mut World, tip: u64) {
                fake::reset_branch(&mut world.forge, &world.fake_env, REPOSITORY, MAIN, tip, 7).unwrap();
                observe(world, false, false);
            }


            pub fn live(world: &World, task: u64) -> &tasks::TaskRecord {
                test_access::core(&world.root.engine).tasks.task(task).expect("task is live")
            }


            pub fn restart(world: &mut World) {
                (world.root, world.env) = started(&mut world.store, true);
                world.fake_env.now = world.env.now;
                settle(world, false, false);
            }


            pub fn made_key(world: &World, task: u64) -> people::ActKey {
                for row in world.store.rows.values() {
                    if let Record::Core(core::Record::People(people::Stored::Acted {
                        key,
                        outcome: people::Outcome::Created { first, .. },
                        ..
                    })) = row
                        && *first == task
                    {
                        return *key;
                    }
                }
                panic!("the made role keeps an answer under its own key");
            }


            pub fn acted_rows(world: &World) -> u32 {
                let mut count = 0_u32;
                for key in world.store.rows.keys() {
                    if let engine::Key::Core(core::Key::People(people::Key::Acted(_))) = key {
                        count = count.checked_add(1).expect("bounded act rows");
                    }
                }
                count
            }


            pub fn party_act(key: u8, op: PartyOp) -> Act {
                Act::one(
                    Actor::Party { sign_in: OWNER_SIGN_IN, key: [key; 16], reply: ReplyTo::new(Token::new(u64::from(key))) },
                    ApplicationScope::Project(PROJECT),
                    op,
                )
            }


            pub fn party(world: &mut World, key: u8, op: PartyOp) {
                world.event(Event::Party(PartyInput::Act {
                    act: Box::new(party_act(key, op)),
                    carrying: None,
                    models: Box::new([]),
                    kinds: Box::new([]),
                }));
                settle(world, false, false);
            }


            pub fn tasks_step(world: &mut World, event: tasks::Event) {
                let mut out = Queue::uncapped();
                tasks::step(
                    &mut test_access::core_mut(&mut world.root.engine).tasks,
                    &world.env.with(world.env.limits.tasks),
                    event,
                    &mut out,
                );
                while let Some(request) = out.pop() {
                    if let tasks::Request::Save { record } = request {
                        world.store.keep(Record::Core(core::Record::Tasks(record)));
                    } else if let tasks::Request::Refused { problem, .. } = request {
                        panic!("fixture task refused: {problem:?}");
                    }
                }
            }


            pub fn jig_tasks(world: &mut World, event: tasks::Event) {
                let mut out = Queue::uncapped();
                let env = engine::limits::environment_core(&world.env);
                test_access::step_core(&mut world.root.engine, &env, test_access::CoreEvent::Tasks(event), &mut out);
                let mut decision = engine::Decision::decide(&mut world.root.journal, &world.env.limits.journal);
                super::route_requests_for_test(&mut world.root, &world.env, &mut decision, out);
                let mut now = Queue::uncapped();
                engine::domain::close(&mut world.root, &world.env, decision, &mut now);
                engine::domain::stage_now(&mut world.root, &mut now);
                settle(world, false, false);
            }


            pub fn period(world: &mut World, period: u64) {
                let next = Wall::from_nanos(86_400_000_000_000);
                world.event(Event::Party(PartyInput::Period { project: PROJECT, period, budget: 1000, next: Some(next) }));
            }


            pub fn name_amendment(name: &[u8], reason: &[u8]) -> Box<people::Amendment> {
                Box::new(people::Amendment {
                    tracked: None,
                    addressed: None,
                    instructions: None,
                    spec: None,
                    wake: None,
                    dependencies: None,
                    authority: None,
                    llm: None,
                    reason: reason.into(),
                    cadence: None,
                    name: Some(name.into()),
                })
            }


            pub fn file_role() -> (World, u64) {
                let mut world = world();
                land(&mut world, ROLE, A);
                let task = revision(&world).roles.first().expect("fixture file role").task;
                (world, task)
            }


            pub fn party_role(world: &mut World, key: u8, charter: u32) -> u64 {
                let mut member = jig_test_profile::fixtures::people_member(b"a person's role", 60);
                member.flags.ended_by = people::EndedBy::Standing;
                member.executor = people::TaskExecutor::Agent { charter };
                member.label = 3;
                member.authority.spend = 60;
                member.budget = people::Budget::Named;
                member.contract = people::Contract::Report { words: world.env.limits.tasks.result_bytes };
                party(world, key, PartyOp::Create { batch: jig_domain_contract::ops::Batch::People(Box::new([member])) });
                let task = world.root.deployment().tasks;
                assert_eq!(live(world, task).executor(), tasks::Executor::Agent { charter });
                task
            }


            pub fn number(world: &mut World, family: core::Family) -> u64 {
                core::fresh(&mut test_access::core_mut(&mut world.root.engine).counters, family).unwrap()
            }


            pub fn set_now(world: &mut World, task: u64) -> engine::Key {
                use jig_domain_notes as notes;
                let scope = notes::Scope::Goal { project: PROJECT, goal: task };
                let name = number(world, core::Family::Message);
                let live_attempt = live(world, task).attempt;
                let mut out = Queue::uncapped();
                notes::step(
                    &mut test_access::core_mut(&mut world.root.engine).notes,
                    &world.env.with(world.env.limits.notes),
                    notes::Event::Write {
                        owner: Token::new(1),
                        entry: notes::New {
                            name,
                            scope: scope.clone(),
                            description: b"now".as_slice().into(),
                            body: b"Sorting the inbox.\nOne finding left.".as_slice().into(),
                            references: List::with_capacity(0),
                            author: notes::Author::Task { task, attempt: live_attempt },
                        },
                        recalled: None,
                    },
                    &mut out,
                );
                let mut key = None;
                while let Some(request) = out.pop() {
                    if let notes::Request::Load { owner, range: notes::Range::Lines { .. } | notes::Range::Entry { .. } } = request
                    {
                        notes::step(
                            &mut test_access::core_mut(&mut world.root.engine).notes,
                            &world.env.with(world.env.limits.notes),
                            notes::Event::Loaded { owner, rows: notes::Rows { records: List::with_capacity(0) }, more: false },
                            &mut out,
                        );
                    } else if let notes::Request::Save { record } = request {
                        let row = Record::Core(core::Record::Notes(record));
                        if let engine::Key::Core(core::Key::Notes(notes::Key::Entry { .. })) = row.key() {
                            key = Some(row.key());
                        }
                        world.store.keep(row);
                    } else if let notes::Request::Refused { why, .. } = request {
                        panic!("fixture note refused: {why:?}");
                    }
                }
                key.expect("Now note kept")
            }


        }
    };
}
