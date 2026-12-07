//! Task creation through the child boundary for a project with no charter set.
use super::step_project_fixture::{World, old_store, start};
use crate::{Domain, Limits};
use jig_domain_core::test_access;
use jig_domain_tasks as tasks;
use skein_lib::Env;
use temper_engine_step_kit::{project_charters::*, start::limits};

#[test]
fn a_project_without_method_or_home_keeps_the_zero_task_stamp() {
    let mut world = World::new(&[]);
    let (row, sets) = world.revision_commit();
    assert!(!row.method);
    assert_eq!(sets, None);
    assert_zero_stamp(&mut world.root, &world.env);

    let limits = limits();
    let mut store = old_store(&limits, false);
    store.keep(revision(&[(IMPLEMENTER, WORDS), (WAYS, OFFERS), (WAY, BUILD)]));
    let (mut root, env) = start(&limits, &mut store, true);
    assert!(root.project_home(PROJECT).is_none());
    assert!(root.project_temper_revision(PROJECT).is_some(), "last good revision outlives its home status");
    assert_zero_stamp(&mut root, &env);
}

#[test]
fn a_good_read_after_stock_only_gives_jig_a_moved_set() {
    use temper_engine_domain_forge::{CharterRoom, DeploymentCharters, InForce, WakeRoom};

    const LINK: &[u8] = b"+++\nsettings = 'custom'\n+++\nKeep this.\n";
    const SHORT: &[u8] = b"+++\nsettings = 'custom'\n+++\nKeep.\n";
    const FAULTED_TIP: &[u8] = b"+++\nsettings = 'custom'\n+++\nThe later tip has these words.\n";
    for changed in [false, true] {
        let mut world = World::new(&[(CAREFUL, FAULTED_TIP), (IMPLEMENTER, WORDS), (WAYS, OFFERS), (WAY, BUILD)]);
        let mut bounds = limits();
        bounds.tasks.charters = 2;
        let kept = jig_domain_core::ProjectCharters {
            project: PROJECT,
            revision: 4,
            charters: Box::new([implementer()]),
            source: REPOSITORY.into(),
            composed: Box::new([]),
        };
        world.store.keep(saved_set(kept.clone()));
        world.store.keep(revision(&[(CAREFUL, LINK), (IMPLEMENTER, WORDS), (WAYS, OFFERS), (WAY, BUILD)]));
        (world.root, world.env) = start(&bounds, &mut world.store, true);
        let InForce::Stock(_) = world.root.forge.temper_in_force(PROJECT) else { panic!("the retained tree faults") };
        let (row, set) = world.revision_commit();
        assert!(row.refused.is_some());
        assert!(set.is_none());
        assert_eq!(test_access::core(&world.root.engine).project_charter_set(PROJECT, kept.revision), Some(&kept));

        let mut offered = skein_lib::List::with_capacity(2);
        for name in [b"implementer".as_slice(), b"custom"] {
            offered
                .push(CharterRoom { name: name.into(), bytes: Some(100), parts: 1, wakes: WakeRoom::UNBOUNDED })
                .unwrap();
        }
        world.root.forge.give_deployment_charters(DeploymentCharters {
            offered: offered.into_boxed(),
            reviewer: None,
            limit: 2,
        });
        world.advance(CAREFUL, if changed { SHORT } else { LINK });
        world.notice();
        let (row, set) = world.revision_commit();
        assert_eq!(row.number, kept.revision + u64::from(changed));
        assert_eq!(world.root.forge.temper_in_force(PROJECT), InForce::Revision(&row));
        let given = match set {
            Some(set) => Some(set.revision),
            None => None,
        };
        assert_eq!(given, changed.then_some(row.number));
    }
}

fn assert_zero_stamp(root: &mut Domain, env: &Env<Limits>) {
    let task = super::projection_settled::make_task(
        root,
        env,
        None,
        tasks::Executor::Agent { charter: 1 },
        tasks::Party::Deployment { project: PROJECT },
    );
    assert_eq!(test_access::core(&root.engine).project_charters(PROJECT), 0);
    assert_eq!(test_access::core(&root.engine).tasks.task(task).unwrap().charters, 0);
}
