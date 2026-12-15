//! A chat's change runs through the root's deployment-funded landing task.
use super::*;
use jig_domain_core::test_access;
pub(super) use protocol::prepare_bound;
use skein_forge::api;

pub(crate) fn task_row(world: &World, task: u64) -> Option<&tasks::TaskRecord> {
    let live = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(task)));
    let ended = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(task)));
    world.store.rows.get(&live).into_iter().chain(world.store.rows.get(&ended)).find_map(|record| match record {
        Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row) | tasks::Stored::Ended(row)))
            if row.number == task =>
        {
            Some(row.as_ref())
        }
        _ => None,
    })
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one producer lifecycle follows saved work through parking, resumption and its committed finish"
)]
fn a_parked_producers_existing_change_waits_for_its_resumed_terminal_to_commit() {
    let (mut world, chat, producer, branch) = change_world(false, 1000, None);
    let tasks::Party::Task(change) = live_task(&world, producer.task).requester else {
        panic!("producer belongs to its change")
    };
    let base = world.fake.branch(b"org/repo", b"main").expect("current main after installing the way");
    let pushed = world.worker_commit(base, b"file", b"existing edit");
    world.run_push(&producer, &branch, pushed, 1);
    let tag = forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository);
    let saved_branch = format!("temper/{}/s{}", live_task(&world, producer.task).root, producer.task).into_bytes();
    world.run_push(&producer, &saved_branch, pushed, 2);
    let timer = world.protocol.call(
        Token::new(7),
        producer.task,
        producer.attempt,
        u64::MAX,
        engine::Call {
            completion: u32::MAX,
            position: 1,
            tool: engine::Tool::Subscribe {
                kind: tasks::SubscriptionKind::Timer { at: skein_lib::Wall::from_nanos(u64::MAX), period: None },
            },
        },
    );
    world.send(timer);
    world.until(Until::Ready);
    let parked = world.protocol.answer(
        Token::new(7),
        producer.task,
        producer.attempt,
        0,
        tasks::End::Parked,
        engine::Parts {
            documents: None,
            copy: None,
            saved: Some(Box::new([tag])),
            pushed: Box::new([forge_top::Pushed { tag, commit: translate::commit(pushed), checked: true }]),
            preparation: None,
        },
    );
    world.send(parked);
    world.until(Until::Ready);
    assert_eq!(live_task(&world, producer.task).phase, tasks::Phase::Active(tasks::Active::Idle));
    assert_eq!(world.merges, 0);
    let ask = jig_domain_people::PartyIntent::one(
        jig_domain_contract::requests::ApplicationScope::Project(1),
        jig_domain_contract::ops::Op::Message {
            task: producer.task,
            words: b"Finish the existing change without another edit".as_slice().into(),
            kind: jig_domain_contract::ops::MessageKind::Words,
        },
    );
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = ask;
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(950)),
                    sign_in: world.signed_in.expect("person"),
                    key: [95; 16],
                },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    for _ in 0..200 {
        world.tick();
        if world.assigned.iter().any(|run| run.task == producer.task && run.attempt > producer.attempt) {
            break;
        }
    }
    let resumed = world
        .assigned
        .iter()
        .find(|run| run.task == producer.task && run.attempt > producer.attempt)
        .expect("parked producer resumed")
        .clone();
    assert_eq!(resumed.saved.as_ref(), [tag]);
    assert!(
        matches!(&resumed.workspace.repositories[0].start, engine::ForgeStart::Saved(name) if name.as_ref() == saved_branch)
    );
    assert_eq!(resumed.workspace.repositories[0].push.as_deref(), Some(branch.as_ref()));
    world.advance_ticks(200);
    assert_eq!(world.fake.branch(b"org/repo", &branch), Some(pushed), "no extra edit or commit");
    assert_eq!(world.merges, 0, "withheld terminal keeps the existing change unlanded");
    assert!(!matches!(task_row(&world, change).expect("change").phase, tasks::Phase::Ended(_)));
    let terminal = world.protocol.answer(
        Token::new(7),
        resumed.task,
        resumed.attempt,
        0,
        tasks::End::Finished {
            result: tasks::TaskResult::Change {
                raised: Box::new([]),
                title: jig_domain_tasks::ChangeTitle::new(b"Small fix".as_slice().into()),
                connector: 0,
                kind: 2,
                resource: tag,
                words: b"existing edit delivered".as_slice().into(),
            },
            cancel_delegates: false,
        },
        engine::Parts {
            documents: None,
            copy: None,
            saved: None,
            pushed: Box::new([forge_top::Pushed { tag, commit: translate::commit(pushed), checked: true }]),
            preparation: None,
        },
    );
    goal_landing::status(&mut world, pushed, raw::Check::Passed);
    world.send(terminal);
    for _ in 0..200 {
        world.tick();
        if matches!(task_row(&world, change).expect("change").phase, tasks::Phase::Ended(_)) {
            break;
        }
    }
    assert!(world.store.rows.contains_key(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(producer.task)))));
    assert!(
        matches!(task_row(&world, change).expect("landed change").phase, tasks::Phase::Ended(tasks::Ending::Done(_))),
        "change {:?}",
        world.store.change(change)
    );
    assert_eq!(world.merges, 1);
    let main = world.fake.branch(b"org/repo", b"main").expect("landed main");
    assert_eq!(
        world.fake.object(main).expect("merge object").tree.get(b"file".as_slice()).map(AsRef::as_ref),
        Some(b"existing edit".as_slice())
    );
    assert!(live_task(&world, chat.task).inbox.iter().any(|word| word.from == tasks::Party::Task(change)
        && matches!(word.kind, tasks::MessageKind::Result(tasks::ResultKind::Change { .. }))));
}

pub(super) fn hello_prepare(slots: u32) -> engine::Event {
    prepare_hello(Token::new(7), slots, prepare_bound())
}

fn prepare_hello(channel: Token, slots: u32, bound: jig_domain_link::JobBound) -> engine::Event {
    let mut event = protocol::hello_slots(channel, slots, Box::new([]));
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello, .. }, .. }) = &mut event
    else {
        panic!("hello")
    };
    hello.jobs = Box::new([bound]);
    event
}

pub(crate) fn produced_turn_change(landing_members: Option<u32>) -> (World, u64) {
    produced_turn_change_with(&StoryLimits { turn: true, landing_members, ..StoryLimits::default() })
}

pub(crate) fn produced_turn_change_with(limits: &StoryLimits) -> (World, u64) {
    produced_with_hold(limits, false)
}
pub(crate) fn produced_with_hold(limits: &StoryLimits, held: bool) -> (World, u64) {
    produced_with_worker(turn_world(limits, held), hello_prepare(limits.slots.unwrap_or(2)))
}

pub(super) fn turn_world(limits: &StoryLimits, held: bool) -> World {
    World::configured_limits(true, true, false, 1000, Gate::default(), None, limits.clone()).with_landing_held(held)
}

pub(super) fn produced_with_worker(world: World, hello: engine::Event) -> (World, u64) {
    produced_with_worker_and_files(world, hello, &[], None)
}

pub(super) fn produced_with_worker_and_files(
    world: World,
    hello: engine::Event,
    files: &[(&[u8], &[u8])],
    owner_budget: Option<u64>,
) -> (World, u64) {
    use temper_engine_domain_world::forge_routes::{ChangeOwner, change_method_with, start_change_owner};
    let bound = world.env.limits.tasks.result_bytes;
    let mut world = change_method_with(world, ChangeOwner::Untracked, false, bound, files);
    world.send(hello);
    let owner =
        start_change_owner(&mut world, 92, b"Make a change", tasks::TemplateBudget::AsAllowed { cap: owner_budget });
    let title = b"Small fix. Keep the full detail.".as_slice();
    let engine::CallAnswer::Delegated(made) = change_tool::change(&mut world, &owner, 93, None, title) else {
        panic!("change delegated")
    };
    let change = made[0].task;
    world.until(Until::SecondAssignment);
    let producer = world.assigned[1].clone();
    let branch = producer.workspace.repositories[0].push.as_ref().expect("producer branch").clone();
    assert!(branch.starts_with(b"temper/"));
    world.external(1, raw::Op::Git(raw::Git::Create { branch: branch.clone(), commit: world.main_tip() }));
    fake::advance(&mut world.fake, &world.fake_env, b"org/repo", &branch, b"file", b"fixed", 1)
        .expect("producer pushes");
    fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"other", b"main moved", 2)
        .expect("main moves under change");
    let answer = world.protocol.answer(
        Token::new(7),
        producer.task,
        producer.attempt,
        5,
        tasks::End::Finished {
            result: tasks::TaskResult::Change {
                raised: Box::new([]),
                title: jig_domain_tasks::ChangeTitle::new(title.into()),
                connector: 0,
                kind: 2,
                resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
                words: b"pushed".as_slice().into(),
            },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    world.send(answer);
    (world, change)
}

// One chat, its ready change and four person tasks exercise live-room refusal.
pub(crate) const LIVE_ROOM: u32 = 6;

fn cancel_filler(world: &mut World, task: u64, key: u8, reason: &[u8]) {
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Cancel { task, reason: reason.into(), grace: None },
            );
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(u64::from(key))),
                    sign_in: world.signed_in.expect("owner"),
                    key: [key; 16],
                },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
}

pub(crate) fn fill_live_room(world: &mut World) -> Vec<u64> {
    let tasks = world.env.limits.tasks.tasks;
    let mut fillers = Vec::new();
    for at in 0..tasks {
        let key = 180 + u8::try_from(at).expect("fixture task bound");
        let live = world
            .store
            .rows
            .values()
            .filter(|record| matches!(record, Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(_)))))
            .count();
        if live == usize::try_from(tasks).expect("fixture task bound") {
            break;
        }
        let intent = world.chat(1, b"Keep a place until forming");
        let project = intent.project();
        let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(mut batch) }) =
            intent.ops.into_boxed().into_iter().next()
        else {
            panic!("person task template")
        };
        let filler = &mut batch[0];
        filler.executor = people::TaskExecutor::Person(people::PersonAddress::Role(0));
        filler.contract = people::Contract::Report { words: jig_domain_tasks::REPORT_FLOOR };
        filler.flags = people::Flags::PLAIN;
        filler.budget = people::Budget::Named;
        // A person's filler needs a live place, not a share of the work budget.
        filler.authority.spend = 0;
        filler.authority.delegation = people::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
        world.send(engine::Event::Party(engine::PartyInput::Act {
            act: Box::new({
                let intent = jig_domain_people::PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(project),
                    jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) },
                );
                jig_domain_contract::ops::Act {
                    by: jig_domain_contract::ops::Actor::Party {
                        reply: ReplyTo::new(Token::new(u64::from(key))),
                        sign_in: world.signed_in.expect("owner"),
                        key: [key; 16],
                    },
                    scope: intent.scope,
                    ops: intent.ops,
                    compound: intent.compound,
                }
            }),
            carrying: None,
            models: Box::new([]),
            kinds: Box::new([]),
        }));
        world.oracle_settle();
        let Some(people::Reply::Outcome(people::Outcome::Created { first, .. })) = world.web_replies.last() else {
            panic!("person filler: {:?}", world.web_replies.last());
        };
        assert_eq!(live_task(world, *first).executor(), tasks::Executor::Person(tasks::PersonAddress::Role(0)));
        fillers.push(*first);
    }
    assert!(fillers.len() >= 2, "landing and prepare each need a returned place");
    assert_eq!(
        world
            .store
            .rows
            .values()
            .filter(|record| matches!(record, Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(_)))))
            .count(),
        usize::try_from(tasks).expect("fixture task bound")
    );
    fillers
}

#[test]
fn a_refused_landing_forms_nothing_and_retries_after_room_returns() {
    let world = turn_world(
        &StoryLimits {
            turn: true,
            tasks: Some(LIVE_ROOM),
            person_executor: true,
            party_requests: Some(LIVE_ROOM + 2),
            ..StoryLimits::default()
        },
        true,
    );
    // Leave the person enough unreserved funds for the tasks filling live room.
    let (mut world, change) = produced_with_worker_and_files(world, hello_prepare(2), &[], Some(250));
    world.oracle_settle();
    assert!(batch_waiting(&world, &[change]));
    let ready_since = world.store.change(change).expect("ready change").change.ready_since;
    let fillers = fill_live_room(&mut world);
    let before = world.root.deployment().tasks;
    world.root.hold_landings(false);
    let refusal_at = world.env.wall;
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Priority { task: change, priority: 0 })));
    world.oracle_settle();
    let after = world.root.deployment().tasks;
    let rows = landing_rows(&world);
    let orphan_holds: Vec<_> = world
        .store
        .rows
        .values()
        .filter(|record| {
            matches!(record,
        Record::Forge { row } if matches!(row.as_ref(), forge_top::Stored::Hold(hold)
            if test_access::core(world.root.test_engine()).tasks.task(hold.task).is_none()))
        })
        .collect();
    assert!(rows.is_empty() && orphan_holds.is_empty(), "refused make left rows={rows:?}, holds={orphan_holds:?}");
    assert_eq!(after, before + 1, "no second forming in the same decision");
    let row = world.store.change(change).expect("waiting change");
    assert_eq!(world.root.forge().landing_of(row.task), None);
    assert_eq!(row.change.ready_since, ready_since);
    assert!(matches!(row.change.state, temper_engine_domain_forge_change::State::Ready { .. }));
    let mut warnings = Vec::new();
    while let Some(fact) = world.root.pop_fact() {
        if let engine::Fact::LandingRefused { task, repository, branch, why, changes } = fact {
            assert_eq!(task, after);
            assert_eq!(repository, forge_world::REPO);
            assert_eq!(branch.as_ref(), b"main");
            assert_eq!(why.as_ref(), b"Live");
            assert_eq!(changes.as_ref(), [change]);
            warnings.push(task);
        }
    }
    assert_eq!(warnings.len(), 1);
    let retry = skein_lib::Wall::from_nanos(refusal_at.as_nanos() + world.env.limits.forge.queue_window.as_nanos());
    let refused = refused_trains(&world);
    let [line] = refused.as_ref() else { panic!("one refused train: {refused:?}") };
    assert_eq!(line.train.repository, forge_world::REPO);
    assert_eq!(line.train.branch.as_ref(), b"main");
    assert_eq!(line.since, refusal_at);
    assert_eq!(line.changes.as_ref(), [change]);
    assert_eq!(line.cause, forge_top::RefusedTrainCause::Jig { make: after, why: Box::from(&b"Live"[..]), retry });
    cancel_filler(&mut world, fillers[0], 190, b"Room for landing");
    world.oracle_settle();
    assert!(landing_rows(&world).is_empty(), "room alone does not skip the queue window");
    assert!(
        matches!(task_row(&world, fillers[0]).expect("ended filler").phase, tasks::Phase::Ended(_)),
        "cancel replies={:?}",
        world.web_replies
    );
    world.advance_to(Time::from_nanos(retry.as_nanos()));
    // Let the timer form the landing, but leave activation for its owner Resume.
    for _ in 0..10 {
        world.tick_without_resume();
        if !landing_rows(&world).is_empty() {
            break;
        }
    }
    let landing = landing_rows(&world).first().expect("one returned place admits the landing").landing.task;
    assert!(test_access::core(world.root.test_engine()).tasks.task(landing).is_some());
    assert!(refused_trains(&world).is_empty(), "forming clears the panel's refusal");
    // The prepare job is a task too; return its own place before activation.
    cancel_filler(&mut world, fillers[1], 191, b"Room for prepare");
    for _ in 0..600 {
        world.prepare_tick();
        if ended(&world, change) {
            break;
        }
    }
    assert_eq!(
        world.merges,
        1,
        "landings={:?}, change={:?}, ready={} stop={:?} now={:?}",
        landing_rows(&world),
        world.store.change(change),
        world.root.ready(),
        world.root.start_stop(),
        world.env.now
    );
    assert!(ended(&world, change));
}

fn refused_trains(world: &World) -> Box<[forge_top::RefusedTrain]> {
    let project = 1;
    let Some(forge_top::Document::Landings(panel)) = world.root.forge().document(
        forge_top::landings_subject(project, false),
        people::ApplicationScope::Project(project),
        1,
        world.env.wall,
        &world.env.limits.forge,
    ) else {
        panic!("project landings view")
    };
    panel.refused
}

#[test]
fn a_landing_completes_with_production_owner_sets() {
    let sets = temper_engine_service_vocabulary::store::OWNER_SETS;
    let mut world = turn_world(&StoryLimits { turn: true, ..StoryLimits::default() }, false).with_owner_sets(sets);
    world.restart_with_owner_sets(sets);
    assert!(!world.store.pending_generation, "the first open already registered this build");
    let (mut world, change) = produced_with_worker(world, hello_prepare(2));
    let mut landing = None;
    for _ in 0..600 {
        world.prepare_tick();
        landing = landing.or_else(|| landing_rows(&world).first().map(|row| row.landing.task));
        if landing.is_some_and(|task| ended(&world, task)) && ended(&world, change) {
            break;
        }
    }
    let task = task_row(&world, landing.expect("landing formed")).expect("landing task kept");
    assert!(matches!(task.phase, tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report { .. }))));
    assert_eq!(world.merges, 1, "the landing merged the change");
}

#[test]
fn a_receipt_from_before_the_switch_reads_at_the_current_layout() {
    use skein_codec::layout::{Mode, Plan, Workspace};

    let sets = temper_engine_service_vocabulary::store::OWNER_SETS;
    let mut owners = sets.sets.to_vec();
    let application =
        owners.iter_mut().find(|set| set.owner == jig_protocol_store::Owner::Application).expect("temper");
    let mut families = application.families.to_vec();
    let family = families.iter_mut().find(|family| family.name == "temper-store").expect("kept store text");
    let prior =
        family.current.replacen("record ReceiptRow { report: ReceiptReport = unset ", "record ReceiptRow { ", 1);
    assert_ne!(prior, family.current, "the earlier build has no receipt report field");
    let current_schema = skein_codec::schema::parse(family.current.as_bytes()).expect("current text");
    let prior_schema = skein_codec::schema::parse(prior.as_bytes()).expect("earlier text");
    family.current = Box::leak(prior.into_boxed_str());
    application.families = Box::leak(families.into_boxed_slice());
    let before = jig_protocol_store::OwnerSets { sets: Box::leak(owners.into_boxed_slice()) };

    let mut world = World::configured(true, true).with_owner_sets(before);
    world.adopt();
    world.until(Until::ForgeReplies);
    let receipt_key = forge_top::ReceiptKey {
        project: 1,
        repository: forge_world::REPO,
        check: forge_top::Check::Gate(b"test".as_slice().into()),
        key: [4; 32],
    };
    let receipt = forge_top::Stored::Receipt {
        key: receipt_key.clone(),
        receipt: forge_top::Receipt {
            report: forge_top::ReceiptReport::Unset,
            base: None,
            jobs: Box::new([]),
            passed: true,
            logs: Box::new([]),
            failures: None,
            run: forge_top::ReceiptRun { id: 1, number: 1, url: Box::new([]) },
            candidate: [3; 32],
            ended: skein_lib::Wall::EPOCH,
        },
    };
    let key = temper_protocol_store::keys::encode(&forge_top::Key::Receipt(receipt_key), 1024).expect("receipt key");
    let current = temper_protocol_store::records::encode(&receipt);
    let now = current_schema.root(b"Row", Some(b"receipt")).expect("current receipt");
    let prior = prior_schema.root(b"Row", Some(b"receipt")).expect("earlier receipt");
    let write = Plan::between(Mode::Read, &current_schema, now, &[], &prior_schema, prior, &[]).expect("drop report");
    let mut work = Workspace::new();
    assert!(work.fit(&write));
    let mut earlier = skein_lib::Buffer::with_capacity(u32::try_from(current.len()).expect("small fixture row"));
    write.convert(&current, &mut earlier, &mut work).expect("write the earlier build's bytes");
    assert_ne!(earlier.as_slice(), current.as_ref());
    world.store.seed_application_bytes(key.clone(), earlier.as_slice().into());
    assert_eq!(world.store.application_bytes(key.clone()).as_deref(), Some(earlier.as_slice()));

    world.restart_with_owner_sets(sets);
    assert!(world.store.pending_generation, "a copy awaits the engine's switch");
    world.until(Until::Ready);
    assert!(!world.store.pending_generation, "the engine switched before serving");
    assert_eq!(world.store.application_bytes(key.clone()), Some(current.clone()), "the copy supplied the default");

    world.crash_restart(1);
    assert!(!world.store.pending_generation, "the new build reopened the active copy");
    world.until(Until::Ready);
    assert_eq!(world.store.application_bytes(key), Some(current));
}

#[test]
fn a_coordinators_change_lands_by_turn() {
    let (mut world, change) = produced_turn_change(None);
    let mut landing = None;
    for _ in 0..600 {
        world.prepare_tick();
        for record in world.store.rows.values() {
            if let Record::Forge { row } = record
                && let forge_top::Stored::Landing(row) = row.as_ref()
            {
                landing = Some(row.landing.task);
            }
        }
        if landing.is_some_and(|landing| {
            task_row(&world, landing).is_some_and(|row| matches!(row.phase, tasks::Phase::Ended(_)))
        }) && task_row(&world, change).is_some_and(|row| matches!(row.phase, tasks::Phase::Ended(_)))
        {
            break;
        }
    }
    let landing = landing.unwrap_or_else(|| {
        panic!(
            "landing made: {:?}",
            world.store.rows.values().filter(|record| matches!(record, Record::Forge { .. })).collect::<Vec<_>>()
        )
    });
    let row = task_row(&world, landing).expect("landing task");
    assert_eq!(row.executor(), tasks::Executor::Procedure { connector: 0, code: 3 });
    assert_eq!(row.requester, tasks::Party::Deployment { project: 1 });
    assert_eq!(row.spec.words.as_ref(), b"Land Small fix. Keep the full detail.");
    assert!(row.dependencies.is_empty());
    for kind in [3, 4, 6, 9, 12, 15, 16, 17] {
        assert!(row.authority.grants.iter().any(|grant| grant.kind == kind), "landing granted kind {kind}");
    }
    assert!(!row.authority.grants.iter().any(|grant| grant.kind == 5));
    let tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report { words, .. })) = &row.phase else {
        panic!("landing done: {:?}; writes={:?}", row.phase, world.writes);
    };
    let report = words.clone();
    let own_branch =
        &landing_rows(&world).into_iter().find(|row| row.landing.task == landing).expect("round").landing.round.branch;
    assert_eq!(world.fake.branch(b"org/repo", own_branch), None, "the landing releases its own held branch");
    let change_row = task_row(&world, change).expect("change task");
    let tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Change { words, .. })) = &change_row.phase else {
        panic!("change done: {:?}", change_row.phase)
    };
    let change_result = words.clone();
    let raw::Answer::Commit(main) = world.external(1, raw::Op::Git(raw::Git::Fetch { want: raw::Want::Default }))
    else {
        panic!("main tip")
    };
    let main = translate::commit(main);
    let mut hex = String::new();
    for byte in &main[..20] {
        write!(&mut hex, "{byte:02x}").expect("commit hex");
    }
    assert_eq!(report.as_ref(), format!("org/repo {hex}\n").as_bytes());
    assert!(std::str::from_utf8(&change_result).expect("change result text").contains(&hex));
    assert_eq!(
        world
            .writes
            .iter()
            .filter(|write| matches!(write, api::Write::OpenPull { head, .. } if head.windows(2).any(|bytes| bytes == b"/l")))
            .count(),
        1
    );
    assert_eq!(
        world
            .writes
            .iter()
            .filter(|write| matches!(write, api::Write::Dispatch { workflow, .. } if workflow.as_ref() == b"gate.yml"))
            .count(),
        1
    );
    assert_eq!(world.writes.iter().filter(|write| matches!(write, api::Write::Status { commit, context, .. } if *commit == main && context.as_ref() == b"temper/gate/gate")).count(), 2);
    assert_eq!(world.writes.iter().filter(|write| matches!(write, api::Write::Merge { head, how: api::MergeHow::FastForwardOnly, .. } if *head == main)).count(), 1);
    assert_eq!(world.merges, 1);
}

#[test]
fn a_goal_is_kept_on_its_own_changes_landing_by_turn() {
    let world = World::configured_limits(
        true,
        true,
        false,
        1000,
        Gate::default(),
        None,
        StoryLimits { turn: true, ..StoryLimits::default() },
    );
    let (mut world, goal, producer, branch) = change_world_in(world, Change { tracked: true, ..Change::default() });
    world.send(hello_prepare(2));
    let owner = live_task(&world, goal.task);
    assert_ne!(owner.root, goal.task, "goal is delegated");
    let tasks::Party::Task(change) = live_task(&world, producer.task).requester else {
        panic!("producer belongs to change")
    };
    assert_eq!(live_task(&world, change).requester, tasks::Party::Task(goal.task));
    let subscription = world.store.rows.values().find_map(|record| match record {
        Record::Forge { row } => match row.as_ref() {
            forge_top::Stored::Subscription(row) if row.task == goal.task
                && matches!(&row.topic, forge_top::Topic::Landings { branch, .. } if branch.as_ref() == b"main") => Some(row.number),
            _ => None,
        },
        Record::Core(_) => None,
    }).expect("goal's landing subscription");
    let event =
        world.protocol.answer(Token::new(7), goal.task, goal.attempt, 0, tasks::End::Parked, engine::Parts::none());
    world.send(event);
    for _ in 0..30 {
        world.prepare_tick();
    }
    world.external(1, raw::Op::Git(raw::Git::Create { branch: branch.clone(), commit: world.main_tip() }));
    fake::advance(&mut world.fake, &world.fake_env, b"org/repo", &branch, b"file", b"fixed", 1)
        .expect("producer pushes");
    let event = world.protocol.answer(
        Token::new(7),
        producer.task,
        producer.attempt,
        5,
        tasks::End::Finished {
            result: tasks::TaskResult::Change {
                raised: Box::new([]),
                title: jig_domain_tasks::ChangeTitle::new(b"Small fix".as_slice().into()),
                connector: 0,
                kind: 2,
                resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
                words: b"pushed".as_slice().into(),
            },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    world.send(event);
    for _ in 0..600 {
        world.prepare_tick();
    }
    assert_eq!(world.merges, 1);
    let inbox = &live_task(&world, goal.task).inbox;
    let news: Vec<_> = inbox
        .iter()
        .filter_map(|word| match word.kind {
            tasks::MessageKind::News { subscription: number, class, .. } if number == subscription => Some(class),
            _ => None,
        })
        .collect();
    assert_eq!(news, [tasks::NewsClass::Kept], "own landing never wakes goal");
    assert!(
        inbox
            .iter()
            .any(|word| word.from == tasks::Party::Task(change) && matches!(word.kind, tasks::MessageKind::Result(_))),
        "change result reaches goal"
    );
    assert!(task_row(&world, change).is_some_and(|row| matches!(
        row.phase,
        tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Change { .. }))
    )));
}

pub(crate) fn full_landing_room() -> (World, u64, u64) {
    ready_behind_landing_in(1, true)
}

pub(crate) fn ready_behind_landing(landings: u32) -> (World, u64, u64) {
    ready_behind_landing_in(landings, false)
}

fn ready_behind_landing_in(landings: u32, across: bool) -> (World, u64, u64) {
    let (mut world, first) = produced_turn_change_with(&StoryLimits {
        turn: true,
        across,
        landing_members: Some(1),
        landings: Some(landings),
        slots: Some(3),
        forge_branches: Some(8),
        forge_calls: Some(4),
        forge_pending: Some(8),
        ..StoryLimits::default()
    });
    world.manual_prepare_jobs();
    for _ in 0..600 {
        world.tick();
        if !world.jobs.is_empty() && world.events.is_empty() && world.store.idle() && world.root.quiescent() {
            break;
        }
    }
    let landing = world.root.forge().landing_of(first).expect("first landing");
    assert!(world.jobs.iter().any(|job| job.workspace.is_some_and(|workspace| workspace.workstream == landing)));
    let chat = world.assigned[0].clone();
    let (name, repository) = if across {
        adopt_library(&mut world);
        (b"org/lib".as_slice(), LIB)
    } else {
        (b"org/repo".as_slice(), forge_world::REPO)
    };
    let (change, producer) = make_change(&mut world, &chat, 101, name);
    push_change(&mut world, &producer, name);
    finish_producer(&mut world, &producer, repository);
    for _ in 0..600 {
        world.tick();
        if world
            .root
            .forge()
            .change(change)
            .is_some_and(|row| matches!(row.change.state, temper_engine_domain_forge_change::State::Ready { .. }))
            && world.events.is_empty()
            && world.store.idle()
            && world.root.quiescent()
        {
            return (world, change, landing);
        }
    }
    panic!("second change ready behind the unanswered prepare");
}

#[test]
fn a_ready_change_waits_when_landing_room_is_full() {
    let (mut world, change, landing) = full_landing_room();
    for _ in 0..300 {
        world.prepare_tick();
    }
    assert!(task_row(&world, change).is_some_and(|row| matches!(row.phase, tasks::Phase::Active(_))));
    let row = world
        .store
        .rows
        .values()
        .find_map(|record| match record {
            Record::Forge { row } => match row.as_ref() {
                forge_top::Stored::ChangeHot(row) if row.task == change => Some(row),
                _ => None,
            },
            Record::Core(_) => None,
        })
        .expect("change remains");
    assert_eq!(world.root.forge().landing_of(row.task), None);
    assert!(matches!(row.change.state, temper_engine_domain_forge_change::State::Ready { .. }));
    assert!(landing_rows(&world).iter().all(|row| row.landing.members.iter().all(|member| member.change != change)));
    assert!(world.jobs.iter().any(|job| job.workspace.is_some_and(|workspace| workspace.workstream == landing)));
    assert_eq!(world.merges, 0);
    let mut warnings = 0;
    while let Some(fact) = world.root.pop_fact() {
        if let engine::Fact::LandingTableRefused { repository, branch, limit, holders, changes } = fact {
            assert_eq!(repository, LIB);
            assert_eq!(branch.as_ref(), b"main");
            assert_eq!(limit, 1);
            assert_eq!(holders.as_ref(), [landing]);
            assert_eq!(changes.as_ref(), [change]);
            warnings += 1;
        }
    }
    assert_eq!(warnings, 1);
    let repository = world
        .store
        .rows
        .values()
        .find_map(|record| match record {
            Record::Forge { row } => match row.as_ref() {
                forge_top::Stored::Repository(row) if row.provider == LIB => Some(row),
                _ => None,
            },
            Record::Core(_) => None,
        })
        .expect("stored repository");
    assert_eq!(repository.refusals.len(), 1);
    assert_eq!(repository.refusals[0].branch.as_ref(), b"main");
    assert_eq!(repository.refusals[0].cause, forge_top::FormingRefusal::Landings);
}

#[path = "ends_untouched.rs"]
mod ends;

const LIB: api::Repository = api::Repository { forge: 1, repository: 4 };
// Four single-member horizons cover two preparations, the turn and its partial retry.
const PAIR_TICKS: usize = 4 * 600;

fn adopt_library(world: &mut World) {
    world.adopted.clear();
    world.send(engine::Event::Party(engine::PartyInput::Application {
        scope: people::ApplicationScope::Project(1),
        reply_to: ReplyTo::new(Token::new(94)),
        sign_in: world.signed_in.expect("signed in"),
        key: [94; 16],
        digest: [6; 32],
        carried: None,
        request: engine::Application::Forge(forge_top::Ask::Adopt(forge_top::Adoption {
            project: 1,
            home: false,
            forge: LIB.forge,
            host: b"forge.example".as_slice().into(),
            owner: b"org".as_slice().into(),
            name: b"lib".as_slice().into(),
            prefix: b"temper/".as_slice().into(),
            role: forge_top::Role::Owned,
            landing: b"main".as_slice().into(),
            ci: true,
            checks: Box::new([]),
        })),
    }));
    world.until(Until::Adopted);
    assert!(matches!(world.adopted.as_slice(), [forge_top::ApplicationOutcome::Adopted(_)]));
}

fn make_change(
    world: &mut World,
    chat: &engine::Assignment,
    name: u64,
    repository: &[u8],
) -> (u64, engine::Assignment) {
    let engine::CallAnswer::Delegated(made) = change_tool::change(world, chat, name, Some(repository), b"Small fix")
    else {
        panic!("change delegated")
    };
    let change = made[0].task;
    for _ in 0..PAIR_TICKS {
        if let Some(run) = world
            .assigned
            .iter()
            .find(|run| task_row(world, run.task).is_some_and(|row| row.requester == tasks::Party::Task(change)))
        {
            return (change, run.clone());
        }
        world.prepare_tick();
    }
    panic!("producer assigned for {change}: {:?}", task_row(world, change));
}

fn push_change(world: &mut World, producer: &engine::Assignment, repository: &[u8]) {
    let branch = producer.workspace.repositories[0].push.as_ref().expect("producer branch").clone();
    let raw::Answer::Commit(base) =
        world.external_at(repository, 1, raw::Op::Git(raw::Git::Fetch { want: raw::Want::Default }))
    else {
        panic!("main commit")
    };
    let head = world.worker_commit(base, b"file", b"fixed");
    world.run_push(producer, &branch, head, 1);
}

fn finish_producer(world: &mut World, producer: &engine::Assignment, repository: api::Repository) {
    let tasks::Contract::Change { connector, kind, .. } = live_task(world, producer.task).contract else {
        panic!("producer contract")
    };
    let answer = world.protocol.answer(
        Token::new(7),
        producer.task,
        producer.attempt,
        5,
        tasks::End::Finished {
            result: tasks::TaskResult::Change {
                raised: Box::new([]),
                title: jig_domain_tasks::ChangeTitle::new(b"Small fix".as_slice().into()),
                connector,
                kind,
                resource: forge_top::tag(repository.forge, repository.repository),
                words: b"pushed".as_slice().into(),
            },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    world.send(answer);
}

struct Pair {
    world: World,
    chat: engine::Assignment,
    a: u64,
    b: u64,
    producer_a: engine::Assignment,
    producer_b: engine::Assignment,
}

fn turn_chat() -> (World, engine::Assignment) {
    turn_chat_with_library_gate(None)
}

fn turn_chat_with_library_gate(library_gate_latency: Option<Duration>) -> (World, engine::Assignment) {
    use temper_engine_domain_world::forge_routes::{ChangeOwner, change_method, start_change_owner};
    let world = World::configured_limits(
        true,
        true,
        false,
        1000,
        Gate::default(),
        None,
        StoryLimits { turn: true, across: true, library_gate_latency, ..StoryLimits::default() },
    );
    let bound = world.env.limits.tasks.result_bytes;
    let mut world = change_method(world, ChangeOwner::Untracked, false, bound);
    adopt_library(&mut world);
    world.send(hello_prepare(3));
    let owner = start_change_owner(&mut world, 92, &[b'x'; 128], tasks::TemplateBudget::AsAllowed { cap: Some(250) });
    (world, owner)
}

fn pair_producers(same_repository: bool, library_gate_latency: Option<Duration>) -> Pair {
    let (mut world, chat) = turn_chat_with_library_gate(library_gate_latency);
    let upstream_name = if same_repository { b"org/repo".as_slice() } else { b"org/lib".as_slice() };
    let (a, producer_a) = make_change(&mut world, &chat, 95, upstream_name);
    let (b, producer_b) = make_change(&mut world, &chat, 96, b"org/repo");
    Pair { world, chat, a, b, producer_a, producer_b }
}

fn add_dependency(world: &mut World, chat: &engine::Assignment, a: u64, b: u64) {
    let mut amendment = temper_engine_domain_world::fixtures::task_amendment(None, None, b"land upstream first");
    amendment.dependencies = Some(Box::new([a]));
    let revision = live_task(world, b).revisions.spec;
    let event = world.protocol.call(
        Token::new(7),
        chat.task,
        chat.attempt,
        97,
        engine::Call {
            completion: 97,
            position: 1,
            tool: engine::Tool::Amend { keep_parameters: false, target: b, revision, amendment },
        },
    );
    world.send(event);
    for _ in 0..PAIR_TICKS {
        world.prepare_tick();
        if live_task(world, b).waiting_on.as_ref() == [a] {
            break;
        }
    }
    assert_eq!(live_task(world, b).waiting_on.as_ref(), [a], "amend accepted: {:?}", world.answers);
}

fn pushed_pair(same_repository: bool) -> Pair {
    pushed_pair_with_library_gate(same_repository, None)
}

fn pushed_pair_with_library_gate(same_repository: bool, latency: Option<Duration>) -> Pair {
    let Pair { mut world, chat, a, b, producer_a, producer_b } = pair_producers(same_repository, latency);
    let upstream_name = if same_repository { b"org/repo".as_slice() } else { b"org/lib".as_slice() };
    push_change(&mut world, &producer_a, upstream_name);
    push_change(&mut world, &producer_b, b"org/repo");
    fake::advance(&mut world.fake, &world.fake_env, upstream_name, b"main", b"other", b"main moved", 2)
        .expect("upstream main moved");
    if !same_repository {
        fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"other", b"main moved", 2)
            .expect("downstream main moved");
    }
    Pair { world, chat, a, b, producer_a, producer_b }
}

fn dependent_pair(same_repository: bool) -> (World, u64, u64) {
    let Pair { mut world, chat, a, b, producer_a, producer_b } = pushed_pair(same_repository);
    add_dependency(&mut world, &chat, a, b);
    finish_producer(&mut world, &producer_a, if same_repository { forge_world::REPO } else { LIB });
    finish_producer(&mut world, &producer_b, forge_world::REPO);
    (world, a, b)
}

// A full batch is these stories' setup: finish its restart reads before giving
// the train room, so no waiting member is excluded (domain/landing-turn.md, 2).
fn restart_waiting_batch(world: &mut World, batch: u16, changes: &[u64]) {
    world.restart_with_unheld_batch(batch);
    world.root.hold_landings(true);
    for _ in 0..PAIR_TICKS {
        world.tick();
        if batch_waiting(world, changes) {
            break;
        }
    }
    assert!(batch_waiting(world, changes), "the restored batch settles while forming is held");
    assert_eq!(
        world.root.forge().landing_way(1),
        temper_engine_domain_forge_change::Way::Turn,
        "batch restart takes the Turn file"
    );
    world.release_landings();
}

fn batch_waiting(world: &World, changes: &[u64]) -> bool {
    world.root.ready()
        && changes.iter().all(|change| {
            test_access::core(world.root.test_engine()).tasks.task(*change).is_some()
                && test_access::core(world.root.test_engine()).tasks.procedure_due(*change).is_none()
                && world.store.change(*change).is_some_and(|row| {
                    matches!(row.change.state, temper_engine_domain_forge_change::State::Ready { .. })
                })
        })
}

fn landing_home_tree(world: &World) -> Vec<raw::File> {
    let tip = world.fake.branch(b"org/repo", b"main").expect("fixture home");
    world
        .fake
        .object(tip)
        .expect("fixture tree")
        .tree
        .iter()
        .filter(|(path, _)| {
            path.starts_with(b".temper/")
                || path.starts_with(b".forgejo/workflows/")
                || path.starts_with(b".github/workflows/")
        })
        .map(|(path, content)| raw::File { path: path.clone(), content: content.clone() })
        .collect()
}

pub(crate) fn landing_rows(world: &World) -> Vec<&forge_top::LandingRow> {
    world
        .store
        .rows
        .range(Key::Forge(forge_top::Key::Landing(u64::MIN))..=Key::Forge(forge_top::Key::Landing(u64::MAX)))
        .filter_map(|(_, record)| match record {
            Record::Forge { row } => match row.as_ref() {
                forge_top::Stored::Landing(row) => Some(row),
                _ => None,
            },
            Record::Core(_) => None,
        })
        .collect()
}

fn ended(world: &World, task: u64) -> bool {
    task_row(world, task).is_some_and(|row| matches!(row.phase, tasks::Phase::Ended(tasks::Ending::Done(_))))
}

fn land_pair(world: &mut World, a: u64, b: u64, stale_downstream: bool) {
    let mut moved = false;
    let mut ends = Vec::new();
    let mut upstream_landed = None;
    for _ in 0..PAIR_TICKS {
        world.prepare_tick();
        if stale_downstream
            && !moved
            && landing_rows(world).iter().any(|row| {
                row.landing.members.iter().any(|member| member.change == b)
                    && matches!(row.landing.phase, forge_top::LandingPhase::Turn { .. })
            })
        {
            fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"race", b"moved during proof", 2)
                .expect("downstream main moved before turn merge");
            moved = true;
        }
        for row in landing_rows(world) {
            for member in &row.landing.members {
                if member.change == a {
                    if let Some(commit) = upstream_landed {
                        assert_eq!(member.landed, Some(commit), "landed stays landed");
                    }
                    upstream_landed = member.landed;
                }
            }
        }
        for task in [a, b] {
            if ended(world, task) && !ends.contains(&task) {
                ends.push(task);
            }
        }
        if ends.len() == 2 && landing_rows(world).iter().all(|row| ended(world, row.landing.task)) {
            break;
        }
    }
    let changes: Vec<_> = world
        .store
        .rows
        .values()
        .filter_map(|record| match record {
            Record::Forge { row } => match row.as_ref() {
                forge_top::Stored::ChangeHot(row) => Some((
                    row.task,
                    world.root.forge().landing_of(row.task),
                    row.change.state.clone(),
                    row.pending,
                    row.effect,
                )),
                _ => None,
            },
            Record::Core(_) => None,
        })
        .collect();
    assert_eq!(moved, stale_downstream, "changes={changes:?}");
    if task_row(world, b).is_some_and(|row| row.dependencies.contains(&a)) {
        assert_eq!(ends, [a, b], "jig orders dependent task results");
    }
    ends.sort_unstable();
    let mut expected = [a, b];
    expected.sort_unstable();
    assert_eq!(
        ends,
        expected,
        "changes={changes:?}; rounds={:?}; landing tasks={:?}",
        landing_rows(world)
            .iter()
            .map(|row| (
                &row.landing.phase,
                row.landing.preparation,
                &row.landing.round,
                &row.landing.members[0].gates,
                &row.entries
            ))
            .collect::<Vec<_>>(),
        landing_rows(world)
            .iter()
            .map(|row| task_row(world, row.landing.task).map(|task| &task.phase))
            .collect::<Vec<_>>()
    );
}

fn assert_pair_result(world: &mut World, a: u64, b: u64, downstream_rebases: usize) {
    let rows = landing_rows(world);
    assert_eq!(rows.len(), 2, "one sealed landing per repository");
    let candidates = [a, b].map(|change| {
        let row = rows.iter().find(|row| row.landing.members[0].change == change).expect("member's landing");
        assert_eq!(row.landing.members.len(), 1);
        row.landing.members[0].landed.expect("member landed")
    });
    for (change, repository, candidate) in
        [(a, b"org/lib".as_slice(), candidates[0]), (b, b"org/repo".as_slice(), candidates[1])]
    {
        let raw::Answer::Commit(main) =
            world.external_at(repository, 1, raw::Op::Git(raw::Git::Fetch { want: raw::Want::Default }))
        else {
            panic!("landed main")
        };
        assert_eq!(translate::commit(main), candidate);
        let mut expected = String::new();
        write!(&mut expected, "{} ", std::str::from_utf8(repository).expect("repository name")).expect("report");
        for byte in &candidate[..20] {
            write!(&mut expected, "{byte:02x}").expect("commit hex");
        }
        expected.push('\n');
        let task = landing_rows(world)
            .iter()
            .find(|row| row.landing.members[0].change == change)
            .expect("landing")
            .landing
            .task;
        let tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report { words, .. })) =
            &task_row(world, task).expect("landing task").phase
        else {
            panic!("landing done")
        };
        assert_eq!(words.as_ref(), expected.as_bytes());
    }
    for (repository, expected) in [(LIB, 1), (forge_world::REPO, downstream_rebases)] {
        assert_eq!(
            world
                .repository_writes
                .iter()
                .filter(|(repo, write)| *repo == repository
                    && matches!(write, api::Write::OpenPull { head, .. } if head.windows(2).any(|bytes| bytes == b"/l")))
                .count(),
            expected
        );
        assert_eq!(
            world
                .repository_writes
                .iter()
                .filter(|(repo, write)| *repo == repository && matches!(write, api::Write::Dispatch { .. }))
                .count(),
            expected
        );
    }
    let mut merges = world
        .repository_writes
        .iter()
        .filter_map(|(repository, write)| match write {
            api::Write::Merge { head, how: api::MergeHow::FastForwardOnly, .. } => Some((*repository, *head)),
            _ => None,
        })
        .collect::<Vec<_>>();
    merges.sort_unstable();
    let mut expected = [(LIB, candidates[0]), (forge_world::REPO, candidates[1])];
    expected.sort_unstable();
    assert_eq!(merges, expected);
}

#[test]
fn dependent_changes_in_two_repositories_are_refused_as_a_unit() {
    let (mut world, a, b) = dependent_pair(false);
    for _ in 0..PAIR_TICKS {
        world.prepare_tick();
        if matches!(task_row(&world, a).expect("change").phase, tasks::Phase::Held { .. }) {
            break;
        }
    }
    assert_eq!(landing_rows(&world), Vec::<&forge_top::LandingRow>::new());
    let tasks::Phase::Held { source: Some(source), .. } = &task_row(&world, a).expect("held first change").phase else {
        panic!("unit refused")
    };
    let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("refusal account") };
    let words = std::str::from_utf8(words).expect("words");
    assert!(words.starts_with("unit of 2 changes:"));
    assert!(words.contains(&format!("C{a}")) && words.contains(&format!("C{b}")));
    assert!(words.contains("temper/docs/design/draft/merge-queue.md, 13"));
    assert!(!world.repository_writes.iter().any(|(_, write)| matches!(write, api::Write::Merge { .. })));
}

#[test]
fn a_stale_train_reprepares_without_repeating_the_other_trains_merge() {
    let Pair { mut world, a, b, producer_a, producer_b, .. } = pushed_pair(false);
    finish_producer(&mut world, &producer_a, LIB);
    finish_producer(&mut world, &producer_b, forge_world::REPO);
    land_pair(&mut world, a, b, true);
    assert_pair_result(&mut world, a, b, 2);
}

#[test]
fn dependent_changes_in_one_repository_land_in_two_landings() {
    let (mut world, a, b) = dependent_pair(true);
    land_pair(&mut world, a, b, false);
    let rows = landing_rows(&world);
    assert_eq!(rows.len(), 2);
    let mut members = rows
        .iter()
        .map(|row| row.landing.members.iter().map(|member| member.change).collect::<Vec<_>>())
        .collect::<Vec<_>>();
    members.sort();
    assert_eq!(members, [vec![a], vec![b]]);
}

#[test]
fn a_dependency_amendment_leaves_a_proving_landing_sealed() {
    let Pair { mut world, chat, a, b, producer_a, producer_b } = pushed_pair(false);
    finish_producer(&mut world, &producer_a, LIB);
    for _ in 0..PAIR_TICKS {
        world.prepare_tick();
        if world
            .repository_writes
            .iter()
            .any(|(repo, write)| *repo == LIB && matches!(write, api::Write::Dispatch { .. }))
        {
            break;
        }
    }
    let initial = landing_rows(&world)[0].landing.task;
    add_dependency(&mut world, &chat, a, b);
    assert_eq!(landing_rows(&world)[0].landing.task, initial);
    assert_eq!(landing_rows(&world)[0].landing.members.iter().map(|member| member.change).collect::<Vec<_>>(), [a]);
    assert_ne!(landing_rows(&world)[0].landing.phase, forge_top::LandingPhase::Waiting);
    finish_producer(&mut world, &producer_b, forge_world::REPO);
    land_pair(&mut world, a, b, false);
    assert_pair_result(&mut world, a, b, 1);
}

#[test]
fn a_dependency_between_two_formed_trains_does_not_keep_either_turn() {
    let Pair { mut world, chat, a, b, producer_a, producer_b } =
        pushed_pair_with_library_gate(false, Some(Duration::from_secs(120)));
    finish_producer(&mut world, &producer_a, LIB);
    finish_producer(&mut world, &producer_b, forge_world::REPO);
    for _ in 0..PAIR_TICKS {
        world.prepare_tick();
        if landing_rows(&world).len() == 2 {
            break;
        }
    }
    assert_eq!(landing_rows(&world).len(), 2);
    let ids = landing_rows(&world).iter().map(|row| row.landing.task).collect::<Vec<_>>();
    assert!(landing_rows(&world).iter().all(|row| row.landing.members.len() == 1));
    add_dependency(&mut world, &chat, a, b);
    let mut turned_before_upstream = false;
    for _ in 0..PAIR_TICKS {
        world.prepare_tick();
        let rows = landing_rows(&world);
        assert_eq!(rows.iter().map(|row| row.landing.task).collect::<Vec<_>>(), ids);
        assert!(rows.iter().all(|row| row.landing.members.len() == 1));
        let upstream = rows.iter().find(|row| row.landing.members[0].change == a).expect("upstream landing");
        let downstream = rows.iter().find(|row| row.landing.members[0].change == b).expect("downstream landing");
        let upstream_read_back = upstream.landing.members[0].landed.is_some();
        if !upstream_read_back
            && (matches!(downstream.landing.phase, forge_top::LandingPhase::Turn { .. })
                || downstream.landing.members[0].landed.is_some())
        {
            turned_before_upstream = true;
            assert!(
                world
                    .repository_writes
                    .iter()
                    .any(|(repo, write)| *repo == forge_world::REPO && matches!(write, api::Write::Dispatch { .. }))
            );
        }
        if ended(&world, a) && ended(&world, b) {
            break;
        }
    }
    assert!(turned_before_upstream, "each train has its own turn: {:?}", landing_rows(&world));
    assert!(ended(&world, a) && ended(&world, b));
    let merges = world
        .repository_writes
        .iter()
        .filter_map(|(repo, write)| if matches!(write, api::Write::Merge { .. }) { Some(*repo) } else { None })
        .collect::<Vec<_>>();
    assert_eq!(merges, [forge_world::REPO, LIB]);
}

#[test]
fn a_change_created_with_a_dependency_does_not_join_a_formed_landing() {
    let (mut world, chat) = turn_chat();
    let (a, producer_a) = make_change(&mut world, &chat, 95, b"org/lib");
    push_change(&mut world, &producer_a, b"org/lib");
    finish_producer(&mut world, &producer_a, LIB);
    for _ in 0..PAIR_TICKS {
        world.prepare_tick();
        if !landing_rows(&world).is_empty() {
            break;
        }
    }
    let change = engine::ChangeCall {
        recipe: Some(b"change".as_slice().into()),
        after: Box::new([engine::ChangeAfter::Task(a)]),
        after_present: true,
        ..engine::ChangeCall::words(b"Small fix".as_slice().into(), Some(b"org/repo".as_slice().into()))
    };
    let answer = world.scripted_call(
        &chat,
        96,
        engine::Tool::Start {
            batch: Box::new([engine::StartCall { wake_mark: false, call: change, advisor: None, agree: None }]),
        },
    );
    let engine::CallAnswer::Delegated(made) = answer else { panic!("change created with dependency: {answer:?}") };
    let b = made[0].task;
    for _ in 0..PAIR_TICKS {
        world.prepare_tick();
        if world.assigned.iter().any(|producer| producer.task != producer_a.task && producer.task != chat.task) {
            break;
        }
    }
    assert_eq!(landing_rows(&world).len(), 1);
    assert_eq!(landing_rows(&world)[0].landing.members.iter().map(|member| member.change).collect::<Vec<_>>(), [a]);
    assert!(!ended(&world, b), "new change is still producing, outside the sealed landing");
}

#[test]
fn the_prepare_jobs_conflict_result_ends_the_round_and_asks_for_resolution() {
    let (mut world, change) = produced_turn_change(None);
    world.manual_prepare_jobs();
    for _ in 0..600 {
        world.tick();
        if !world.jobs.is_empty() {
            break;
        }
    }
    assert_eq!(world.jobs.len(), 1);
    let job = world.jobs.remove(0);
    assert_eq!(job.kind, jig_domain_link::JobKind(1));
    let landing = job.workspace.as_ref().expect("job workspace").workstream;
    let result = br#"{"conflicts":[{"member":1,"with":"branch","files":["file"],"cut":false}]}"#;
    let event = world.protocol.answer_job(
        Token::new(7),
        job.run.raw(),
        job.attempt.raw(),
        host::JobEnding::Finished { result: result.as_slice().into(), work: host::Work { left: None, saved: None } },
    );
    world.send(event);
    for _ in 0..600 {
        world.tick();
        if task_row(&world, landing).is_some_and(|row| matches!(row.phase, tasks::Phase::Ended(_)))
            && matches!(
                super::light_rules::change_row(&world, change).change.state,
                temper_engine_domain_forge_change::State::Resolving { .. }
            )
        {
            break;
        }
    }
    assert!(matches!(task_row(&world, landing).expect("landing").phase, tasks::Phase::Ended(tasks::Ending::Done(_))));
    let row = landing_rows(&world).into_iter().find(|row| row.landing.task == landing).expect("round");
    assert!(row.landing.members[0].landed.is_none());
    assert!(
        matches!(super::light_rules::change_row(&world, change).change.state, temper_engine_domain_forge_change::State::Resolving { base, .. } if Some(base) == row.landing.members[0].base)
    );
    assert!(!world.writes.iter().any(|write| matches!(write, api::Write::Merge { .. } | api::Write::Update { .. })));
}

#[path = "landing_messages.rs"]
mod messages;
#[path = "landing_news.rs"]
mod news;

#[path = "landing_trains.rs"]
mod trains;
pub(crate) use trains::dependency_across_trains;

#[path = "landing_merge_drill.rs"]
mod merge_drill;

#[path = "landing_wait_drill.rs"]
pub(crate) mod wait_drill;

#[path = "landing_restarts.rs"]
pub(crate) mod restarts;
#[path = "landing_wakes.rs"]
pub(crate) mod wakes;

#[path = "landing_two_goals.rs"]
mod two_goals;

#[path = "landing_go_live.rs"]
pub(crate) mod go_live;

#[test]
fn prepare_history_uses_the_stored_child_end_after_the_child_leaves_the_live_set() {
    use forge_top::history as h;
    let (mut world, change) = produced_turn_change(None);
    for _ in 0..600 {
        world.prepare_tick();
        if task_row(&world, change).is_some_and(|row| matches!(row.phase, tasks::Phase::Ended(_))) {
            break;
        }
    }
    let events: Vec<_> = world
        .store
        .rows
        .values()
        .filter_map(|record| match record {
            Record::Forge { row } => match row.as_ref() {
                forge_top::Stored::HistoryEvent(event)
                    if event.change == change
                        && matches!(event.what, h::What::Job { .. } | h::What::JobEnded { .. }) =>
                {
                    Some(event)
                }
                _ => None,
            },
            Record::Core(_) => None,
        })
        .collect();
    assert_eq!(events.len(), 2);
    let h::What::Job { job: h::Job::Prepare, task } = events[0].what else { panic!("prepare start") };
    let child = task_row(&world, task).expect("stored child");
    assert!(test_access::core(world.root.test_engine()).tasks.task(task).is_none(), "the child is no longer live");
    assert_eq!((events[0].operation, events[0].attempt), (task, u32::try_from(child.attempt).unwrap()));
    assert_eq!(events[1].what, h::What::JobEnded { job: h::Job::Prepare, outcome: h::JobOutcome::Done });
    assert_eq!((events[1].operation, events[1].attempt), (events[0].operation, events[0].attempt));
    assert!(events[1].head.is_some());
}

#[test]
fn a_first_turn_prepare_is_delegated_under_stocks_executor_ceiling() {
    let (mut world, _) = produced_turn_change(None);
    world.manual_prepare_jobs();
    for _ in 0..600 {
        world.tick();
        if !world.jobs.is_empty() {
            break;
        }
    }
    assert_eq!(world.jobs.len(), 1, "first prepare needs no person's decision");
    assert_eq!(world.jobs[0].kind, jig_domain_link::JobKind(1));
}

#[test]
fn a_prepare_job_waits_for_a_worker_with_enough_time() {
    use jig_domain_core::{documents, reads};
    use jig_domain_fleet::{Figures, JobRefusal, JobShort, JobShortfall};
    use jig_domain_link::JobBound;

    const FIRST_WORKER: u32 = 1;
    const SLOTS: u32 = 2;
    const OLD_PREPARE_DEADLINE: Duration = Duration::from_secs(600);
    let limits = StoryLimits { turn: true, slots: Some(SLOTS), ..StoryLimits::default() };
    let short = JobBound { deadline: OLD_PREPARE_DEADLINE, ..prepare_bound() };
    // The old worker could cover this job's own deadline but not the kind's declaration.
    let world = turn_world(&limits, false).with_hook_ceiling(300_000);
    let (mut world, _) = produced_with_worker(world, prepare_hello(Token::new(7), SLOTS, short));
    world.manual_prepare_jobs();
    world.oracle_settle();
    let row = landing_rows(&world).into_iter().next().expect("landing formed");
    let job = world
        .store
        .rows
        .values()
        .find_map(|record| match record {
            Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(task)))
                if task.requester == tasks::Party::Task(row.landing.task)
                    && task.executor() == (tasks::Executor::Job { kind: forge_top::PREPARE_KIND }) =>
            {
                Some(task.number)
            }
            _ => None,
        })
        .expect("landing made its prepare delegate");
    let reads::Answer::Document(document) = world.party_read(reads::Read::Task { task: job }) else {
        panic!("prepare job document")
    };
    let documents::Document::Task(task) = *document else { panic!("task document") };
    assert_eq!(task.chip.phase, documents::PhaseLine::Active(tasks::Active::Due));
    assert_eq!(
        task.run_wait,
        Some(documents::TaskRunWait::Refused(documents::TaskWaitRefused::Job {
            kind: forge_top::PREPARE_KIND,
            refusal: JobRefusal {
                worker: Some(FIRST_WORKER),
                short: Some(JobShortfall {
                    why: JobShort::Deadline,
                    figures: Some(Figures { required: 86_400_000, offered: 600_000 }),
                }),
            },
        }))
    );
    assert!(world.jobs.is_empty(), "no assignment to the earlier worker");

    world.send(protocol::lost(Token::new(7)));
    world.send(prepare_hello(Token::new(8), SLOTS, prepare_bound()));
    let assigned = super::prepared_landing::next_job(&mut world);
    assert_eq!(assigned.run.raw(), job, "the same prepare job is placed");
    assert_eq!(assigned.kind.0, forge_top::PREPARE_KIND);
    assert_eq!(assigned.deadline, Duration::from_secs(600), "the deployment ceiling with the ten-minute floor");
}

fn assert_prepare_hold(world: &mut World, formed: Option<u64>, reason: &str) {
    let mut held = None;
    for _ in 0..600 {
        world.tick();
        held = landing_rows(world)
            .into_iter()
            .find(|row| {
                task_row(world, row.landing.task).is_some_and(|task| matches!(task.phase, tasks::Phase::Held { .. }))
            })
            .map(|row| row.landing.task);
        if held.is_some() {
            break;
        }
    }
    let held = held.expect("landing held");
    if let Some(formed) = formed {
        assert_eq!(held, formed, "the restored landing holds");
    }
    let task = task_row(world, held).expect("landing task");
    let tasks::Phase::Held { source: Some(source), .. } = &task.phase else {
        panic!("landing must hold with words: {:?}", task.phase)
    };
    let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("hold account") };
    let words = std::str::from_utf8(words).expect("account words");
    assert!(words.contains(reason), "{words}");
    assert!(words.len() <= skein_lib::usize_of(tasks::HOLD_ACCOUNT_BYTES), "{words}");
    assert!(
        words.ends_with(&format!(
            "; resolve this reason, then task release {0} --hold {1}; or task cancel {0} REASON",
            task.number, task.revisions.hold,
        )),
        "{words}"
    );
}

#[test]
fn an_undeclared_prepare_holds_the_landing_with_its_reason() {
    use temper_engine_domain_forge_change::Way;
    let (mut world, member) = produced_turn_change(None);
    assert_eq!(world.root.forge().landing_way(1), Way::Turn);
    world.manual_prepare_jobs();
    let mut formed = None;
    for _ in 0..600 {
        world.tick();
        if let Some(row) = landing_rows(&world).into_iter().next() {
            assert_eq!(row.landing.phase, forge_top::LandingPhase::Waiting);
            let [change] = row.landing.members.as_ref() else { panic!("one member") };
            assert_eq!(change.change, member);
            assert_eq!(change.asked, None, "no prepare admission before the cut");
            let landing = row.landing.task;
            assert!(task_row(&world, landing).expect("formed landing task").delegates.is_empty());
            assert!(world.jobs.is_empty(), "no assigned prepare: {:?}", world.jobs);
            formed = Some(landing);
            break;
        }
    }
    let formed = formed.expect("Turn formed and persisted before delegation");
    world.crash_restart_without_prepare(71);
    assert_prepare_hold(&mut world, Some(formed), "prepare job kind 1 is not declared");
    assert_eq!(world.root.forge().landing_way(1), Way::Queue);
    assert!(world.root.forge().landing_file_in_force(1).is_none());
}

#[test]
fn a_refused_prepare_holds_the_landing_with_authority_findings() {
    let (mut world, _) =
        produced_turn_change_with(&StoryLimits { turn: true, refuse_prepare: true, ..StoryLimits::default() });
    assert_prepare_hold(
        &mut world,
        None,
        "job 1 is outside the deployment's rules; an owner of the deployment adds it to the rules",
    );
}

fn gating_pair() -> (World, [u64; 2], engine::Assignment) {
    let world = World::configured_limits(
        true,
        true,
        false,
        1000,
        Gate::default(),
        None,
        StoryLimits { turn: true, batch: Some(2), slots: Some(4), ..StoryLimits::default() },
    );
    let mut world = change_tool::coordinated(world);
    let mut event = hello_prepare(4);
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello, .. }, .. }) = &mut event
    else {
        panic!("hello")
    };
    hello.bounds.message_bytes = 256;
    world.send(event);
    let coordinator = change_tool::coordinator(&mut world, 92, 250);
    let (a, producer_a) = make_change(&mut world, &coordinator, 95, b"org/repo");
    let (b, producer_b) = make_change(&mut world, &coordinator, 96, b"org/repo");
    push_change(&mut world, &producer_a, b"org/repo");
    push_change(&mut world, &producer_b, b"org/repo");
    let call = engine::ChangeCall {
        recipe: Some(b"report".as_slice().into()),
        ..engine::ChangeCall::words(b"Release together".as_slice().into(), None)
    };
    let answer = world.scripted_call(
        &coordinator,
        98,
        engine::Tool::Start {
            batch: Box::new([engine::StartCall { wake_mark: false, call, advisor: None, agree: None }]),
        },
    );
    let engine::CallAnswer::Delegated(made) = answer else { panic!("latch delegated: {answer:?}") };
    let latch = made[0].task;
    for _ in 0..PAIR_TICKS {
        world.tick();
        if world.assigned.iter().any(|run| run.task == latch) {
            break;
        }
    }
    let latch_run = world.assigned.iter().find(|run| run.task == latch).expect("latch run").clone();
    for task in [a, b] {
        let mut amendment = temper_engine_domain_world::fixtures::task_amendment(None, None, b"Ready together");
        amendment.dependencies = Some(Box::new([latch]));
        let revision = live_task(&world, task).revisions.spec;
        let answer = world.scripted_call(
            &coordinator,
            100 + task,
            engine::Tool::Amend { keep_parameters: false, target: task, revision, amendment },
        );
        assert!(matches!(answer, engine::CallAnswer::Amended { .. }), "amended: {answer:?}");
        assert_eq!(live_task(&world, task).waiting_on.as_ref(), [latch]);
    }
    world.slow_branch.clone_from(&producer_b.workspace.repositories[0].push);
    world.slow_branch_latency = skein_lib::Duration::from_secs(1);
    finish_producer(&mut world, &producer_a, forge_world::REPO);
    finish_producer(&mut world, &producer_b, forge_world::REPO);
    // The latch releases readiness, not production or opening: both changes
    // must be gating with their completed steps parked before it ends.
    for _ in 0..PAIR_TICKS {
        world.tick();
        if [a, b].iter().all(|task| {
            matches!(
                world.store.change(*task).expect("stored change").change.state,
                temper_engine_domain_forge_change::State::Gating { .. }
            ) && test_access::core(world.root.test_engine()).tasks.procedure_due(*task).is_none()
        }) {
            break;
        }
    }
    for task in [a, b] {
        assert!(matches!(
            world.store.change(task).expect("stored change").change.state,
            temper_engine_domain_forge_change::State::Gating { .. }
        ));
        assert!(test_access::core(world.root.test_engine()).tasks.procedure_due(task).is_none());
    }
    assert!(landing_rows(&world).is_empty(), "the latch keeps both changes");
    (world, [a, b], latch_run)
}

#[test]
fn a_train_forms_after_its_due_readiness_steps_settle() {
    let (mut world, [a, b], latch_run) = gating_pair();
    goal_landing::finish_run(
        &mut world,
        &latch_run,
        tasks::TaskResult::Report { raised: Box::new([]), words: b"Ready together".as_slice().into() },
    );
    world.manual_prepare_jobs();
    for _ in 0..PAIR_TICKS {
        world.tick();
        if !landing_rows(&world).is_empty() {
            break;
        }
    }
    let rows = landing_rows(&world);
    assert_eq!(rows.len(), 1);
    let mut queue = [a, b];
    queue.sort_by_key(|task| {
        (world.store.change(*task).expect("stored change").change.ready_since.expect("ready"), *task)
    });
    assert_eq!(rows[0].landing.members.iter().map(|member| member.change).collect::<Vec<_>>(), queue);
}

fn red_round_without_grant(kind: u16) -> (World, u64) {
    let (mut world, _) = produced_turn_change_with(&StoryLimits {
        turn: true,
        dispatch_passes: Some(0),
        omit_landing_grant: Some(kind),
        ..StoryLimits::default()
    });
    let mut landing = None;
    for _ in 0..1200 {
        world.prepare_tick();
        if let Some(row) = landing_rows(&world).into_iter().next() {
            landing = Some(row.landing.task);
            if task_row(&world, row.landing.task)
                .is_some_and(|task| matches!(task.phase, tasks::Phase::Held { .. } | tasks::Phase::Ended(_)))
            {
                break;
            }
        }
    }
    (world, landing.expect("red round formed"))
}

#[test]
fn a_red_only_member_frees_its_round_branch_without_a_delete_grant() {
    let (world, landing) = red_round_without_grant(15);
    let row = landing_rows(&world).into_iter().find(|row| row.landing.task == landing).expect("round");
    assert!(matches!(row.landing.members[0].left, Some(forge_top::LandingLeave::Failed { .. })));
    let task = task_row(&world, landing).expect("landing task");
    assert!(matches!(task.phase, tasks::Phase::Ended(tasks::Ending::Done(_))), "{:?}", task.phase);
    assert_eq!(world.fake.branch(b"org/repo", &row.landing.round.branch), None);
    for holding in &task.holdings {
        let tasks::Holding::Write { resource, .. } = holding else { panic!("round branch holding") };
        assert_eq!(test_access::core(world.root.test_engine()).tasks.holder(resource), None, "round branch freed");
    }
    assert_eq!(
        world
            .writes
            .iter()
            .filter(|write| matches!(write, api::Write::DeleteBranch { branch } if *branch == row.landing.round.branch))
            .count(),
        1
    );
}

#[test]
fn a_refused_round_effect_holds_the_landing_with_its_operation_and_cause() {
    let (world, landing) = red_round_without_grant(12);
    let task = task_row(&world, landing).expect("landing task");
    let tasks::Phase::Held { why: tasks::Hold::Effects, source: Some(source), .. } = &task.phase else {
        panic!("landing must retain its effect refusal: {:?}", task.phase)
    };
    let tasks::HoldSource::Account { entry: Some(_), words, .. } = source.as_ref() else { panic!("effect account") };
    let words = std::str::from_utf8(words).expect("account words");
    for expected in ["close or reopen pull request", "authority", "operation has no authority grant", "task release"] {
        assert!(words.contains(expected), "{words}");
    }
}

#[test]
fn a_failed_round_write_holds_the_landing_with_the_forge_answer() {
    let (mut world, _) = produced_turn_change(None);
    for _ in 0..600 {
        world.tick();
        if !landing_rows(&world).is_empty() {
            break;
        }
    }
    assert!(!landing_rows(&world).is_empty(), "landing formed before refusing its pull request");
    world.fail_open_writes = true;
    for _ in 0..600 {
        world.prepare_tick();
        if landing_rows(&world).iter().any(|row| {
            task_row(&world, row.landing.task).is_some_and(|task| matches!(task.phase, tasks::Phase::Held { .. }))
        }) {
            break;
        }
    }
    let row = landing_rows(&world).into_iter().next().expect("round");
    let task = task_row(&world, row.landing.task).expect("landing task");
    let tasks::Phase::Held { why: tasks::Hold::EffectFailed, source: Some(source), .. } = &task.phase else {
        panic!("landing retains its failed write: {:?}", task.phase)
    };
    let tasks::HoldSource::Account { entry: Some(_), words, .. } = source.as_ref() else { panic!("effect account") };
    let words = std::str::from_utf8(words).expect("account words");
    for expected in ["open pull request", "permission", "org/repo", "task release"] {
        assert!(words.contains(expected), "{words}");
    }
}

#[path = "landing_failed.rs"]
mod landing_failed;

#[path = "landing_delivery_restart.rs"]
mod delivery_restart;
#[path = "landing_goal_midproof.rs"]
mod goal_midproof;
#[path = "landing_merge_readback.rs"]
mod merge_readback;
#[path = "landing_stale_round.rs"]
mod stale_round;

#[path = "landing_copied.rs"]
mod copied;

pub(crate) fn the_operator_hold_waits_by_queue_and_turn_until_restart() {
    for turn in [false, true] {
        let (mut world, change) = produced_with_hold(&StoryLimits { turn, ..StoryLimits::default() }, true);
        for _ in 0..600 {
            world.prepare_tick();
        }
        assert_eq!(world.merges, 0);
        assert!(landing_rows(&world).is_empty(), "no train or landing task under the hold");
        super::tiers::sign_in(&mut world);
        let sign_in = world.signed_in.expect("reader");
        let Some(forge_top::Document::Change(panel)) = world.oracle_document(sign_in, 1, change) else {
            panic!("held change panel")
        };
        assert_eq!(panel.landing_hold(), Some(b"landing held until the engine starts without landing-held".as_slice()));
        world.drain_cut();
        world.restart_with_landing_held(false);
        world.send(hello_prepare(2));
        for _ in 0..600 {
            world.prepare_tick();
            if super::goal_landing::ended(&world, change).is_some() {
                break;
            }
        }
        assert!(super::goal_landing::ended(&world, change).is_some(), "released change lands");
        assert_eq!(world.merges, 1);
        world.close();
    }
}
