//! The deployment's base repair decides without asking and reports its decision.
use super::*;

const DECISION: &[u8] = b"Nobody is asked about this change: decide what your spec leaves open, and say in your report what you decided and why.";
const REPORT: &[u8] = b"Decided: kept the retry, since the spec leaves it open.";
const RESULT_BYTES: u32 = 512; // The report fits beside the merge identity and verification.

#[test]
#[expect(clippy::too_many_lines, reason = "the base repair story drives two consecutive change landings")]
fn a_broken_landing_branch_gets_one_deployment_repair_before_waiting_changes_land() {
    let world = World::configured_limits(
        true,
        true,
        false,
        1000,
        Gate { agent: true, ..Gate::default() },
        None,
        StoryLimits { result_bytes: Some(RESULT_BYTES), ..StoryLimits::default() },
    );
    let (mut world, _chat, producer, branch) = change_world_in(world, Change::default());
    let tasks::Party::Task(waiter) = live_task(&world, producer.task).requester else {
        panic!("producer belongs to a4")
    };
    assert!(matches!(
        world.external(2, raw::Op::Git(raw::Git::Create { branch: branch.clone(), commit: world.main_tip() })),
        raw::Answer::Branch(raw::Created::Created)
    ));
    let original = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", &branch, b"file", b"fix", 1)
        .expect("original change pushed");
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
                resource: temper_engine_domain_forge::tag(forge_world::REPO.forge, forge_world::REPO.repository),
                words: Box::from(&b"pushed"[..]),
            },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    world.send(event);
    for _ in 0..200 {
        world.tick();
        if world.assigned.len() >= 3 {
            break;
        }
    }
    let review = world.assigned.get(2).expect("first review").clone();
    assert!(world.store.change(waiter).expect("open change").pull.is_some());
    assert_eq!(live_task(&world, waiter).phase, tasks::Phase::Active(tasks::Active::Idle));
    assert!(goal_landing::ended(&world, waiter).is_none(), "a4 has no result at its open read");
    let red = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"base", b"broken", 1)
        .expect("person pushes red main");
    world.advance_ticks(20);
    assert!(matches!(
        world.external(
            1,
            raw::Op::Write(raw::Write::Status {
                commit: red,
                context: Box::from(&b"build"[..]),
                state: raw::Check::Failed,
                description: Box::new([]),
                link: Box::new([])
            })
        ),
        raw::Answer::Done
    ));
    goal_landing::finish_run(
        &mut world,
        &review,
        tasks::TaskResult::Verdict {
            raised: Box::new([]),
            code: 1,
            fields: Box::new([]),
            words: b"approved".as_slice().into(),
        },
    );
    for _ in 0..200 {
        world.tick();
        if world.assigned.len() >= 4 {
            break;
        }
    }
    let repair = world
        .assigned
        .get(3)
        .unwrap_or_else(|| {
            panic!(
                "base failure assigned deployment repair producer; task4={:?}; task5={:?}; assignments={:?}",
                world.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(4)))),
                world.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(5)))),
                world.assigned
            )
        })
        .clone();
    assert_eq!(live_task(&world, waiter).phase, tasks::Phase::Active(tasks::Active::Idle));
    assert!(goal_landing::ended(&world, waiter).is_none(), "a4 has no result while paused");
    assert_eq!(world.merges, 0, "nothing lands while main is red");
    let repairs: Vec<_> = world
        .store
        .rows
        .values()
        .filter_map(|record| match record {
            Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(task)))
                if task.requester == (tasks::Party::Deployment { project: 1 }) =>
            {
                Some(task)
            }
            _ => None,
        })
        .collect();
    let [procedure] = repairs.as_slice() else { panic!("one deployment repair: {repairs:?}") };
    assert_eq!(procedure.spec.words.as_ref(), b"Repair landing branch CI");
    assert_eq!(live_task(&world, repair.task).requester, tasks::Party::Task(procedure.number));
    assert_eq!(procedure.work, 0, "deployment repair belongs to no way");
    let repair_task = procedure.number;
    let repair_row = world.store.change(repair_task).expect("deployment repair change");
    assert_eq!(repair_row.questions.route, temper_engine_domain_forge_change::Route::None);
    let repair_producer = live_task(&world, repair.task);
    assert!(contains(&repair_producer.spec.words, DECISION), "the base repair producer is told to decide and report");
    assert_eq!(repair_producer.authority.tools.0 & jig_domain_core::ToolFamilies::JIG.message.0, 0);
    // No agent call intervenes: the deployment creates the repair on discovering red CI.
    let repair_branch = repair.workspace.repositories[0].push.as_ref().expect("repair branch").clone();
    assert_ne!(repair_branch, branch);
    assert!(world.store.rows.values().any(|stored| matches!(stored,
        Record::Forge { row, .. } if matches!(row.as_ref(), forge_top::Stored::ChangeHot(change)
            if world.store.change(change.task).unwrap().base_repair && change.queue_repair.is_none())
    )));
    assert!(matches!(
        world.external(2, raw::Op::Git(raw::Git::Create { branch: repair_branch.clone(), commit: red })),
        raw::Answer::Branch(raw::Created::Created)
    ));
    fake::advance(&mut world.fake, &world.fake_env, b"org/repo", &repair_branch, b"base", b"fixed", 1)
        .expect("base repair pushed");
    let event = world.protocol.answer(
        Token::new(7),
        repair.task,
        repair.attempt,
        5,
        tasks::End::Finished {
            result: tasks::TaskResult::Change {
                raised: Box::new([]),
                title: jig_domain_tasks::ChangeTitle::new(b"Small fix".as_slice().into()),
                connector: 0,
                kind: 2,
                resource: temper_engine_domain_forge::tag(forge_world::REPO.forge, forge_world::REPO.repository),
                words: REPORT.into(),
            },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    world.send(event);
    let mut reviewed = std::collections::BTreeSet::from([review.task]);
    for _ in 0..1000 {
        world.tick();
        for run in world.assigned.clone() {
            let needs_review =
                world.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(run.task)))).is_some_and(
                    |stored| {
                        matches!(stored,
                    Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(task)))
                        if matches!(task.contract, tasks::Contract::Verdict { .. }))
                    },
                );
            if needs_review && reviewed.insert(run.task) {
                goal_landing::finish_run(
                    &mut world,
                    &run,
                    tasks::TaskResult::Verdict {
                        raised: Box::new([]),
                        code: 1,
                        fields: Box::new([]),
                        words: b"approved".as_slice().into(),
                    },
                );
            }
        }
        if world
            .store
            .rows
            .values()
            .filter(|stored| {
                matches!(stored,
                    Record::Forge { row, .. } if matches!(row.as_ref(), forge_top::Stored::ChangeHot(change)
                        if matches!(change.change.state, temper_engine_domain_forge_change::State::Landed { .. }))
                )
            })
            .count()
            >= 2
        {
            break;
        }
    }
    assert_eq!(
        world
            .store
            .rows
            .values()
            .filter(|stored| matches!(stored,
                Record::Forge { row, .. } if matches!(row.as_ref(), forge_top::Stored::ChangeHot(change)
                    if matches!(change.change.state, temper_engine_domain_forge_change::State::Landed { .. }))
            ))
            .count(),
        2,
        "deployment repair and waiting change land; forge={:?}",
        world.store.rows.values().filter(|row| matches!(row, Record::Forge { .. })).collect::<Vec<_>>()
    );
    for _ in 0..200 {
        world.tick();
        if [repair_task, waiter].iter().all(|task| goal_landing::ended(&world, *task).is_some()) {
            break;
        }
    }
    let mut records = Vec::new();
    while let Some(record) = world.fake.pop_observation() {
        records.push(record);
    }
    assert_eq!(world.fake.observations_lost(), 0);
    let landings: Vec<_> = records
        .iter()
        .filter_map(|record| match record {
            fake::Observation::Merged { number, head, commit, .. } => Some((*number, *head, *commit)),
            _ => None,
        })
        .collect();
    assert_eq!(landings.len(), 2);
    let repair_row = world.store.change(repair_task).expect("repair change");
    let waiter_row = world.store.change(waiter).expect("waiting change");
    assert_eq!(landings[0].0, repair_row.pull.expect("repair pull"));
    assert_eq!(landings[1].0, waiter_row.pull.expect("a4 pull"));
    assert_ne!(landings[1].1, original, "a4 updates onto the repaired main");
    let raw::Answer::Comparison { contains_base, .. } = world.external(
        1,
        raw::Op::Read(raw::Read::Compare { base: landings[0].2, head: landings[1].1, page: 1, limit: 10 }),
    ) else {
        panic!("a4 compared with repaired main")
    };
    assert!(contains_base, "a4's updated head contains the repair merge");
    for (task, (_, head, merge)) in [(repair_task, landings[0]), (waiter, landings[1])] {
        let green = records.iter().position(|record| {
            matches!(record,
            fake::Observation::Reported { commit, state: raw::Check::Passed, .. } if *commit == head)
        });
        let landed = records.iter().position(|record| {
            matches!(record,
            fake::Observation::Merged { commit, .. } if *commit == merge)
        });
        assert!(green.zip(landed).is_some_and(|(green, landed)| green < landed));
        let ended = goal_landing::ended(&world, task).expect("landed task");
        let tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Change { words, .. })) = &ended.phase else {
            panic!("change result: {:?}", ended.phase)
        };
        let id = translate::commit(merge).iter().fold(String::new(), |mut id, byte| {
            write!(id, "{byte:02x}").expect("merge hex");
            id
        });
        assert!(words.windows(32).any(|word| word == &id.as_bytes()[..32]), "result names merge");
        if task == repair_task {
            assert!(
                contains(words, REPORT),
                "the decision reaches the change result: {:?}",
                String::from_utf8_lossy(words)
            );
        }
    }
    let key = Key::Forge(forge_top::Key::LandingLog { repository: forge_world::REPO });
    let log = world.store.rows.get(&key).expect("landing log");
    let Record::Forge { row } = log else { panic!("forge record") };
    let forge_top::Stored::LandingLog(log) = row.as_ref() else { panic!("landing log") };
    let main = log.recent_main.as_ref().expect("main capture");
    let row = main.changes.iter().find(|row| row.task == repair_task).expect("repair's main landing");
    assert_eq!(row.title, repair_row.title);
    assert_eq!(row.work, None);
    world.close();
}
