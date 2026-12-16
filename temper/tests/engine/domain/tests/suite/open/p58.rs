//! A landing repair's verdict regates without a person's release.
//! temper/docs/design/domain/forge/change/repairs.md, A landing repair.
use super::*;
use crate::forge_routes::{landing::produced_turn_change_with, reviews::finish_review};
use jig_domain_core::test_access;

// Includes the prepare, gate, repair delivery and one new gate dispatch.
const SETTLE_TICKS: u32 = 1200;
const GATES_WITH_REGATE: usize = 2; // The failed gate and its one fresh dispatch.

fn dispatches(world: &World) -> usize {
    world.writes.iter().filter(|write| matches!(write, skein_forge::api::Write::Dispatch { .. })).count()
}

fn finish_no_test(world: &mut World, repair: &engine::Assignment) {
    finish_review(world, repair, tasks::TaskResult::Verdict { raised: Box::new([]),
        code: forge::REPAIR_NO_TEST,
        fields: Box::new([]),
        words: b"The gate's jobs name no failing test. The named tests pass at the unchanged head; nothing needs changing.".as_slice().into(),
    });
}

fn landing_repair(named_tests: bool) -> (World, u64, engine::Assignment) {
    let (mut world, task) = produced_turn_change_with(&StoryLimits {
        turn: true,
        dispatch_passes: Some(0),
        dispatch_by_test: named_tests,
        dispatch_tests: named_tests.then_some(b"file".as_slice()),
        ..StoryLimits::default()
    });
    assert_eq!(
        world.root.forge().landing_way(1),
        temper_engine_domain_forge_change::Way::Turn,
        "turn fixture home: {:?}",
        world.root.project_temper_revision(1)
    );
    assert!(world.root.forge().landing_file_in_force(1).is_some());
    let mut repair = None;
    for _ in 0..SETTLE_TICKS {
        world.prepare_tick();
        if let Some((child, change::Delegate::Repair(why))) = change_row(&world, task).delegate {
            assert!(matches!(why, change::Repair::Landing { .. } | change::Repair::LandingAt { .. }));
            if let Some(run) = world.assigned.iter().find(|run| run.task == child) {
                repair = Some(run.clone());
                break;
            }
        }
    }
    let repair = repair.unwrap_or_else(|| {
        panic!("failed landing gate assigns a repair: {:?}; {:?}", change_row(&world, task), landing_rows(&world))
    });
    (world, task, repair)
}

#[test]
fn a_repair_whose_tests_pass_regates_by_itself() {
    let (mut world, task, repair) = landing_repair(false);
    assert!(
        task_row(&world, repair.task)
            .expect("repair task")
            .spec
            .words
            .windows(b"No test:".len())
            .any(|w| w == b"No test:"),
        "the repair offers the typed no-test verdict"
    );
    let row = change_row(&world, task);
    let head = world.fake.branch(b"org/repo", &row.branch).expect("repair head");
    let before = dispatches(&world);
    assert_eq!(before, 1, "one failed landing gate");
    finish_no_test(&mut world, &repair);
    for _ in 0..SETTLE_TICKS {
        world.prepare_tick();
        if dispatches(&world) > before {
            break;
        }
    }
    assert_eq!(world.fake.branch(b"org/repo", &row.branch), Some(head), "no new commit");
    assert_eq!(
        dispatches(&world),
        before + 1,
        "a passing no-test repair must regate once without a person's release; state: {:?}",
        change_row(&world, task).change.state
    );
    assert!(!matches!(task_row(&world, task).expect("change").phase, tasks::Phase::Held { .. }));
    one_repair_after_the_regate(&mut world, task, repair.task);
    world.close();
}

fn one_repair_after_the_regate(world: &mut World, task: u64, repair: u64) {
    // The gate stays red. Settle its measurement and cleanup before the restart oracle.
    for _ in 0..SETTLE_TICKS {
        world.prepare_tick();
        if matches!(task_row(world, task).expect("change").phase, tasks::Phase::Held { .. })
            && landing_rows(world).iter().all(|landing| {
                task_row(world, landing.landing.task).is_none_or(|row| matches!(row.phase, tasks::Phase::Ended(_)))
            })
        {
            break;
        }
    }
    let row = change_row(world, task);
    assert!(matches!(
        row.change.state,
        change::State::Held { hold: change::Hold { cause: change::Cause::RedStands, .. }, .. }
    ));
    assert_eq!(row.repair_tasks.as_ref(), [repair]);
    assert_eq!(row.change.repairs, 1, "one original repair; the regate spends none");
    assert_eq!(dispatches(world), GATES_WITH_REGATE);
    assert!(matches!(task_row(world, task).expect("held change").phase, tasks::Phase::Held { .. }));
}

fn pause_pull_read(world: &mut World, task: u64) -> engine::Request {
    world.hold_read_for = Some(task);
    world.held_reads = Some(Vec::new());
    for _ in 0..SETTLE_TICKS {
        world.prepare_tick();
        let Some(read) = world.held_reads.as_mut().expect("capturing a change read").pop() else { continue };
        world.held_reads = None;
        if matches!(
            read,
            engine::Request::Forge { op: skein_forge::api::Op::Read(skein_forge::api::Read::Pull { .. }), .. }
        ) {
            world.hold_read_for = None;
            return read;
        }
        // The repair's ending needs the branch read, not the pull read.
        world.out.push(read);
        world.collect();
        world.held_reads = Some(Vec::new());
    }
    panic!("the change did not gather its pull");
}

#[test]
fn a_flake_verdict_restarts_the_already_due_change() {
    const WORDS: &[u8] = b"The test passed again at the unchanged head";
    let (mut world, task, repair) = landing_repair(true);
    let pending_read = pause_pull_read(&mut world, task);
    let offered = test_access::core(world.root.test_engine()).tasks.procedure_due(task).expect("change has a due step");
    finish_review(
        &mut world,
        &repair,
        tasks::TaskResult::Verdict {
            raised: Box::new([]),
            code: forge::REPAIR_FLAKE,
            fields: Box::new([]),
            words: WORDS.into(),
        },
    );
    for _ in 0..SETTLE_TICKS {
        world.prepare_tick();
        if task_row(&world, repair.task).is_some_and(|row| matches!(row.phase, tasks::Phase::Ended(_))) {
            break;
        }
    }
    let phase = &task_row(&world, repair.task).expect("repair ended").phase;
    assert!(
        matches!(
            phase,
            tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Verdict { code: forge::REPAIR_FLAKE, .. }))
        ),
        "repair phase: {phase:?}"
    );
    assert_eq!(test_access::core(world.root.test_engine()).tasks.procedure_due(task), Some(offered));
    let row = change_row(&world, task);
    assert_eq!(row.delegate, None, "the ending reaches the due change before its old read answers");
    assert!(row.delegate_flake, "the verdict is kept for the fresh branch read");

    world.out.push(pending_read);
    world.collect();
    one_repair_after_the_regate(&mut world, task, repair.task);
    world.close();
}
