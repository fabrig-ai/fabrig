//! Only a way's held goal closes into its recipe's base (temper/docs/design/domain/ways/roots.md, 1).
use super::{StoryLimits, Token, Until, World, fake, forge_top, protocol, raw, stock, tasks, translate};
use super::{
    catch_up, close_change, goal_branch, goal_closer, goal_closes, goal_landing, live_task, merge_job, reviews, ways,
    work,
};
use temper_engine_domain_forge_change::State;
use temper_engine_service_vocabulary::limits::close_bound;

const GOAL: &[u8] = b"goal";
const REPO: &[u8] = b"org/repo";
const BASE: &[u8] = b"staging";
const MAIN: &[u8] = b"main";
const CHANNEL: Token = Token::new(7);
const START: u8 = 150;
const GOAL_BUDGET: u64 = 200_000;
const PROJECT: u32 = 1;

#[test]
fn a_restored_stock_goal_catches_up_and_lands_into_its_recipe_base() {
    let mut world = adopted();
    assert!(
        world.root.forge().landing_file_in_force(PROJECT).is_some(),
        "fixture floor rules: {:?}",
        world.root.forge().temper_in_force(PROJECT)
    );
    let spend = jig_domain_core::test_access::core(world.root.test_engine()).authority.rules().maximum_run_spend;
    goal_closes::hello_goal_worker(&mut world, CHANNEL, 0, spend, Box::new([protocol::merge_bound(), close_bound()]));
    let mut call = work::call(Some(GOAL));
    call.values.budget = Some(tasks::TemplateBudget::Amount(GOAL_BUDGET));
    let (goal, _, _) = work::started(work::start(&mut world, START, call), GOAL);
    let recipe = jig_domain_core::test_access::core(world.root.test_engine()).work(goal).expect("goal recipes");
    let parameters = &recipe.named(GOAL).expect("the goal's own recipe").parameters;
    let change_text = bytes_parameter(parameters, super::engine::ways::RECIPE_CHANGE).to_vec();
    let branch = format!("temper/{goal}/g{goal}");
    let branch = branch.as_bytes();
    let run = reviews::next_assignment(&mut world, 0);
    let head = world.run_push_edit(&run, branch, b"goal-work", b"Goal's work", 2);
    world.until(Until::ForgeReplies);
    world.restart_same();
    world.until(Until::Ready);
    let main = goal_branch::branch_tip(&mut world, MAIN);
    let base = fake::advance(&mut world.fake, &world.fake_env, REPO, BASE, b"base-work", b"Base advanced", 1)
        .expect("the adopted base advances after the goal branches");

    goal_landing::finish_run(
        &mut world,
        &run,
        tasks::TaskResult::Report { raised: Box::new([]), words: b"Built the goal".as_slice().into() },
    );
    let closer = goal_closes::closer_of(&mut world, goal);
    let close = goal_closer::close_job(&mut world);
    let close_task = change_for_job(&world, &close, closer);
    let read = goal_closes::finish_outdated(&mut world, close_task, &close);
    assert_eq!(read.landing, translate::commit(base), "the close reads the restored hold's base, not main");

    let merge = goal_closer::close_job(&mut world);
    let catch_up = change_for_job(&world, &merge, closer);
    catch_up::check_job(&world, catch_up, &merge, branch, head, base);
    let merged = catch_up::push_merge(&mut world, merge_job::Writer::Job(CHANNEL, &merge), head, base);
    goal_landing::status(&mut world, merged, raw::Check::Passed);
    catch_up::finish_job(&mut world, &merge, br#"{"left":[]}"#);
    goal_closer::wait_ended(&mut world, catch_up);

    let reclose = goal_closer::close_job(&mut world);
    change_for_job(&world, &reclose, closer);
    close_change::finish_with(&mut world, &reclose, br#"{"settled":[]}"#);
    let landing = goal_closer::wait_landing(&mut world, closer);
    assert_eq!(
        bytes_parameter(&live_task(&world, landing).spec.parameters, forge_top::WAY_CHANGE),
        change_text,
        "the land step carries the goal's recorded change text"
    );
    let head = goal_branch::branch_tip(&mut world, branch);
    goal_landing::status(&mut world, head, raw::Check::Passed);
    // The catch-up's squash does not bring its base into the branch's ancestry.
    // Stock goal requires an up-to-date landing, so check the updated head too.
    ways::until(&mut world, "the updated head's checks", |world| {
        let State::Checking { head: updated } = world.store.change(landing)?.change.state else { return None };
        (updated != translate::commit(head)).then_some(())
    });
    let updated = goal_branch::branch_tip(&mut world, branch);
    goal_landing::status(&mut world, updated, raw::Check::Passed);
    goal_closer::wait_ended(&mut world, landing);
    goal_closer::wait_ended(&mut world, goal);

    let row = goal_landing::row(&world, landing);
    let (State::Landed { merge, .. } | State::Cleared { merge }) = row.change.state else {
        panic!("the closer's change did not land: {:?}", row.change.state);
    };
    assert_eq!(goal_closer::result_words(&world, goal), goal_closer::result_words(&world, closer));
    assert_eq!(row.base.as_ref(), BASE);
    assert_eq!(translate::commit(goal_branch::branch_tip(&mut world, BASE)), merge);
    assert_eq!(goal_branch::branch_tip(&mut world, MAIN), main);
    world.oracle_settle();
}

fn adopted() -> World {
    let defaults = goal_branch::stock_defaults();
    let limits = temper_engine_domain_world::forge_routes::box_limits();
    let mut world = World::configured_stock_limits_with(
        &defaults,
        &stock::box_model(),
        &limits,
        StoryLimits {
            goal_closer: true,
            merge_kind: true,
            close_kind: Some(true),
            landing_deployment: Some(Box::new([])),
            ..StoryLimits::default()
        },
    );
    world.configure_landing_file(
        PROJECT,
        forge_top::settings::ProjectLanding { temper_dir_sign_off: false, ..Default::default() },
    );
    world.declare_settings_kinds();
    world.adopt_landing(BASE);
    ways::until(&mut world, "the adopted home", |world| {
        (world.root.project_temper_revision(PROJECT)?.number > 0).then_some(())
    });
    world.work_answers = Some(Vec::new());
    world
}

fn bytes_parameter(parameters: &[tasks::Parameter], number: u32) -> &[u8] {
    parameters
        .iter()
        .find_map(|parameter| match parameter {
            tasks::Parameter::Bytes { name, value } if *name == number => Some(value.as_ref()),
            _ => None,
        })
        .expect("the branch change text")
}

fn change_for_job(world: &World, job: &jig_domain_host::JobAssignment, closer: u64) -> u64 {
    let tasks::Party::Task(task) = live_task(world, job.run.raw()).requester else { panic!("change for the job") };
    assert_eq!(live_task(world, task).requester, tasks::Party::Task(closer));
    task
}
