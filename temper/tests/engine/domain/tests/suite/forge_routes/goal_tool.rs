//! A coordinator's legacy call is resolved from its work (temper/docs/design/domain/ways/README.md, 6).
use super::*;
use temper_engine_domain_world::forge_routes::{ChangeOwner, change_method, host_change_owner, start_change_owner};

#[test]
fn a_goal_calls_change_and_its_change_is_made() {
    let configured = World::configured(true, true);
    let bound = configured.env.limits.tasks.result_bytes;
    let mut world = change_method(configured, ChangeOwner::Goal, false, bound);
    host_change_owner(&mut world);
    let run = start_change_owner(&mut world, 92, b"Coordinate the fix", tasks::TemplateBudget::Amount(400));
    let charter = temper_engine_smith::charter(&run);
    assert!(!charter.grants.host_tools.iter().any(|tool| tool.name.as_ref() == b"change"));
    let engine::CallAnswer::Delegated(made) = change_tool::change(&mut world, &run, 94, None, b"Small fix") else {
        panic!("the held change recipe is admitted")
    };
    let change = made[0].task;
    let row = live_task(&world, change);
    assert_eq!(row.requester, tasks::Party::Task(run.task));
    assert_eq!(row.executor(), tasks::Executor::Procedure { connector: 0, code: 2 });
    for _ in 0..200 {
        world.tick();
        if world.store.rows.values().any(|r| {
            matches!(r, Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))
            if row.requester == tasks::Party::Task(change) && matches!(row.executor(), tasks::Executor::Agent { .. }))
        }) {
            return;
        }
    }
    panic!("change producer not delegated");
}
