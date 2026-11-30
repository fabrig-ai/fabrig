//! A way's branch base is its immediate parent's held branch (temper/docs/design/domain/forge/branches.md, 1).
use super::super::super::{catch_up, close_change, goal_branch, goal_closer, goal_closes, goal_landing};
use super::*;
use temper_engine_service_vocabulary::limits::close_bound;

const REPO: &[u8] = b"org/repo";
const MAIN: &[u8] = b"main";

#[test]
fn a_nested_goal_waits_for_its_parents_making_across_restart() {
    // No checkout is needed to delegate, so the outer run can start while
    // the forge has made the parent ref but has not answered its creation.
    let mut defaults = goal_branch::stock_defaults();
    let charter = defaults.charters.iter_mut().find(|charter| charter.number == 5).expect("goal charter");
    charter.policy.inspect = false;
    charter.policy.modify = false;
    let mut world = nested_world(unadopted_with(&defaults), NESTED);
    worker(&mut world);
    world.hold_write_answers = Some(HoldWrite::All);
    let parent = start_outer(&mut world, None);
    let run = assigned(&mut world, parent);
    assert!(run.workspace.repositories.is_empty());
    let base = format!("temper/{parent}/g{parent}");
    for _ in 0..BOUND {
        if world.fake.branch(REPO, base.as_bytes()).is_some() {
            break;
        }
        world.tick();
    }
    let commit = world.fake.branch(REPO, base.as_bytes()).expect("parent ref before its creation answer");
    assert_eq!(world.fake.branch(REPO, MAIN), Some(commit));
    let main = fake::advance(&mut world.fake, &world.fake_env, REPO, MAIN, b"unrelated", b"Main advanced", 1)
        .expect("main advances independently of the parent's making");
    assert_ne!(commit, main);
    let child = delegated(&mut world, &run, 91, goal_tool(None, false));
    let branch = format!("temper/{parent}/g{child}");
    for _ in 0..BOUND {
        world.tick();
        if world.root.forge().making_waits(child) {
            break;
        }
    }
    assert!(goal_branch::forge_hold(&world, branch.as_bytes()).is_some(), "the child already holds its branch");
    assert!(
        matches!(
            goal_branch::forge_hold(&world, base.as_bytes()).expect("parent hold").writer,
            Some(forge_top::Writer::Entry(_))
        ),
        "the parent is still making"
    );
    assert_eq!(world.fake.branch(REPO, branch.as_bytes()), None, "child waits for the parent's making");
    assert!(world.root.forge().making_waits(child), "the missing child gives up its number while its parent makes");
    assert!(!world.root.forge().room_asked(child), "the child reserves nothing while its parent is making");
    world.crash_restart(91);
    for _ in 0..BOUND {
        world.tick();
        if world.fake.branch(REPO, branch.as_bytes()).is_some()
            && goal_branch::forge_hold(&world, branch.as_bytes()).is_some_and(|hold| hold.writer.is_none())
        {
            break;
        }
    }
    assert_eq!(world.fake.branch(REPO, branch.as_bytes()), Some(commit), "restart makes the child at its parent");
    assert!(goal_branch::forge_hold(&world, branch.as_bytes()).is_some_and(|hold| hold.writer.is_none()));
    world.oracle_settle();
}

#[test]
fn a_recipe_closer_skips_landing_when_the_parent_contains_the_child() {
    let (mut world, run) = nested();
    let base = format!("temper/{}/g{}", run.task, run.task);
    let child_tip = world.run_push_edit(&run, base.as_bytes(), b"plan", b"Parent design", 2);
    let child = delegated(&mut world, &run, 91, goal_tool(None, false));
    let goal = assigned(&mut world, child);
    let branch = format!("temper/{}/g{child}", run.task);
    assert_eq!(world.fake.branch(REPO, branch.as_bytes()), Some(child_tip));
    let parent_tip = world.run_push_edit(&run, base.as_bytes(), b"plan", b"Later parent design", 2);
    assert_ne!(parent_tip, child_tip, "containment, not tip equality");
    assert_ne!(world.fake.branch(REPO, MAIN), Some(child_tip));
    let closer = finish_nested_goal(&mut world, &goal);
    for _ in 0..BOUND {
        world.tick();
        if let Some(row) = goal_closer::closer_row(&world, closer) {
            assert!(row.landing_changes.is_empty(), "parent's ancestry already holds the child's tip");
        }
        if goal_landing::ended(&world, closer).is_some() {
            break;
        }
    }
    assert!(goal_landing::ended(&world, closer).is_some(), "the closer finishes without a land step");
    assert_eq!(world.fake.branch(REPO, base.as_bytes()), Some(parent_tip));
    world.oracle_settle();
}

#[test]
fn an_outdated_nested_close_catches_up_from_its_parent_branch() {
    let defaults = goal_branch::stock_defaults();
    let limits = temper_engine_domain_world::forge_routes::box_limits();
    let mut world = World::configured_stock_limits_with(
        &defaults,
        &stock::box_model(),
        &limits,
        StoryLimits {
            close_job: Some((Some(b".temper/close".as_slice().into()), true)),
            merge_kind: true,
            goal_closer: true,
            ..StoryLimits::default()
        },
    )
    .with_merge_job(b".temper/merge");
    world.fake_env.limits.limits.files = 16;
    world.fake_env.limits.limits.content_bytes = 2048;
    let mut world = nested_world(world, NESTED);
    goal_closes::hello_goal_worker(
        &mut world,
        CHANNEL,
        0,
        defaults.rules.maximum_run_spend,
        Box::new([protocol::merge_bound(), close_bound()]),
    );
    let parent = start_outer(&mut world, None);
    let run = assigned(&mut world, parent);
    let child = delegated(&mut world, &run, 91, goal_tool(None, false));
    let goal = assigned(&mut world, child);
    let base = format!("temper/{parent}/g{parent}");
    let branch = format!("temper/{parent}/g{child}");
    let head = world.run_push_edit(&goal, branch.as_bytes(), b"example", b"Child's work", 2);
    let parent_tip = world.run_push_edit(&run, base.as_bytes(), b"plan", b"Parent's newer work", 2);
    assert_ne!(world.fake.branch(REPO, MAIN), Some(parent_tip));
    let closer = finish_nested_goal(&mut world, &goal);
    let job = goal_closer::close_job(&mut world);
    assert_eq!(job.kind, close_bound().kind);
    let tasks::Party::Task(close) = live_task(&world, job.run.raw()).requester else { panic!("close change") };
    assert_eq!(live_task(&world, close).requester, tasks::Party::Task(closer));
    let at = goal_landing::row(&world, close).close_at.expect("close read both tips");
    assert_eq!(at.branch, translate::commit(head));
    assert_eq!(at.landing, translate::commit(parent_tip), "close reads the parent's tip, not main");
    let head_hex = forge_top::commit_text(&at.branch);
    let head_hex = std::str::from_utf8(&head_hex).expect("hex commit");
    let finding = format!(r#"{{"outdated":{{"head":"{head_hex}","why":"window"}}}}"#);
    close_change::finish_with(&mut world, &job, finding.as_bytes());
    let merge = goal_closer::close_job(&mut world);
    let tasks::Party::Task(update) = live_task(&world, merge.run.raw()).requester else { panic!("catch-up change") };
    let update_row = live_task(&world, update);
    assert_eq!(update_row.requester, tasks::Party::Task(closer));
    let hex = forge_top::commit_text(&translate::commit(parent_tip));
    let short = std::str::from_utf8(&hex[..12]).expect("short hex commit");
    assert_eq!(update_row.spec.words.as_ref(), format!("Catch goal {child} up from {base} at {short}.").as_bytes());
    catch_up::check_job(&world, update, &merge, branch.as_bytes(), head, parent_tip);
    world.oracle_settle();
}
