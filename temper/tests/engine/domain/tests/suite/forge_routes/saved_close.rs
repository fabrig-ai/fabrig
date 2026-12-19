//! Saved work is deleted through the task's durable close. The forge's release of a saved name and an unpushed branch
//! are its unit tests (`saved_close`, `removal`); the engine's naming of the saved branches is `saved_branches`.
use super::saved_retry::{finish_change, saved_repair_retry};
use super::*;

const LANDINGS: u32 = 1; // The repair lets its one change land.
const TICKS: u32 = 200; // The root world's durable round-trip bound.

fn ended(world: &World, task: u64) -> bool {
    world.store.rows.contains_key(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(task))))
}

#[test]
fn a_retried_repairs_saved_branch_is_deleted_as_it_closes() {
    let (mut world, mut workspace, retry, _) = saved_repair_retry();
    let engine::ForgeStart::Saved(saved) = &retry.workspace.repositories[0].start else {
        panic!("retry resumes its saved work")
    };
    let saved = saved.clone();
    let parts = workspace.attempt(&mut world, &retry, false);
    let head = temper_worker_checkout_world::translate::fake(temper_worker_domain_checkout::git::Commit::new(
        parts.pushed[0].commit,
    ));
    for context in [b"CI".as_slice(), b"build"] {
        world.external(
            1,
            raw::Op::Write(raw::Write::Status {
                commit: head,
                context: context.into(),
                state: raw::Check::Passed,
                description: Box::new([]),
                link: Box::new([]),
            }),
        );
    }
    finish_change(&mut world, &retry, b"repaired", parts);
    for _ in 0..TICKS {
        world.tick();
        if ended(&world, retry.task) && world.merges != 0 {
            break;
        }
    }
    assert!(ended(&world, retry.task), "repair closed");
    assert_eq!(world.merges, LANDINGS, "repaired change landed");
    assert_eq!(world.fake.branch(b"org/repo", &saved), None, "closed task left its saved branch on the forge");
    assert!(world.writes.contains(&skein_forge::api::Write::DeleteBranch { branch: saved }));
    world.close();
}
