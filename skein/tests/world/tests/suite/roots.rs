//! Independent child roots, startup rollback and per-process metering.

use skein_io::kernel::{Error, Exit};
use skein_world::{Cut, Memory};
use skein_world_tests::fixtures::startup::{
    AFTER_FIRST_APPEND, APPEND_DESCRIPTOR_LIMIT, BASE_HANDLES, KILLED_CHILDREN, Processes, READY,
    ROOT_DESCRIPTOR_LIMIT, RestartFiles, Story, file_bytes, killed_child, launched, no_appends, only_parent, prefixed,
    processes, restart_appends, restart_child, restart_roots, restartable, trace_bytes,
};
use skein_world_tests::roots::{
    append_child, appends, file_child, missing_appends, missing_roots, roots, waiting_child,
};

const REPLAY: &[(bool, bool)] = &[(false, false), (true, false), (false, true)];

#[test]
fn independently_owned_roots_support_child_files_after_parent_close_and_settle_memory() {
    // Each independently rooted exchange process: peak 2,320 B plus 25%, rounded up.
    const CEILING: u64 = 2_900;
    const NOTE_READ_ROOM: u32 = 11; // Whole note plus one byte to detect an unexpected suffix.
    let mut outcome = launched(
        17,
        skein_sim::Config::calm(),
        file_child,
        roots,
        no_appends,
        Story::Exchange,
        Memory::Within(CEILING),
    );
    let Processes { parent, child } = processes(&outcome);
    assert_eq!(parent.received, READY);
    assert_eq!(child.expect("child admitted").received, b"gofrom child");
    assert_eq!(parent.child_exit, Some(Exit::Code(0)));
    assert!(outcome.peaks().expect("metered processes").iter().all(|peak| *peak <= CEILING));
    assert_eq!(file_bytes(&mut outcome.machine, b"note", NOTE_READ_ROOM), b"from child");
    outcome.machine.finish();
}

#[test]
fn killed_child_closes_all_startup_roots_under_its_own_memory_span() {
    let mut outcome =
        launched(19, skein_sim::Config::calm(), waiting_child, roots, no_appends, Story::Kill, Memory::Checked);
    assert_eq!(processes(&outcome).parent.child_exit, Some(Exit::Signal(9)));
    assert_eq!(outcome.killed.len(), KILLED_CHILDREN);
    assert!(killed_child(&outcome).peak().is_some());
    outcome.machine.finish();
}

#[test]
fn failed_startup_rolls_back_roots_and_never_admits_a_child() {
    let mut outcome = launched(
        23,
        skein_sim::Config::calm(),
        file_child,
        missing_roots,
        no_appends,
        Story::SpawnOnly,
        Memory::Checked,
    );
    assert!(only_parent(&outcome).results.contains(&Err(Error::NotFound)));
    outcome.machine.finish();
}

#[test]
fn startup_root_stories_replay_completion_reordering() {
    for &(kill, missing) in REPLAY {
        let mut first = skein_world_tests::roots::simulated(31, kill, missing);
        let mut second = skein_world_tests::roots::simulated(31, kill, missing);
        assert_eq!(first.trace, second.trace, "kill {kill}, missing {missing}: startup roots preserve seeded replay");
        first.machine.finish();
        second.machine.finish();
    }
}

#[test]
fn startup_roots_refuse_a_child_beyond_its_descriptor_limit() {
    let mut outcome = launched(
        29,
        skein_sim::Config { max_fds: ROOT_DESCRIPTOR_LIMIT, ..skein_sim::Config::calm() },
        file_child,
        roots,
        no_appends,
        Story::SpawnOnly,
        Memory::Checked,
    );
    assert!(only_parent(&outcome).results.contains(&Err(Error::TooManyOpenFiles)));
    outcome.machine.finish();
}

#[test]
fn startup_append_files_survive_parent_close_and_all_owned_handles_settle() {
    const SIDE_READ_ROOM: u32 = 5; // Whole side file plus one byte to detect an unexpected suffix.
    let mut outcome = prefixed(37).run();
    assert_eq!(processes(&outcome).parent.received, READY);
    assert_eq!(trace_bytes(&mut outcome.machine), b"prefix:onetwo");
    assert_eq!(file_bytes(&mut outcome.machine, b"side", SIDE_READ_ROOM), b"side");
    outcome.machine.finish();
}

#[test]
fn a_failed_later_startup_append_rolls_back_files_and_roots_before_admission() {
    let mut outcome = launched(
        41,
        skein_sim::Config::calm(),
        append_child,
        roots,
        missing_appends,
        Story::SpawnOnly,
        Memory::Checked,
    );
    assert!(only_parent(&outcome).results.contains(&Err(Error::NotFound)));
    outcome.machine.finish();
}

#[test]
fn a_killed_child_releases_its_startup_append_files_in_its_own_memory_span() {
    let mut outcome =
        launched(43, skein_sim::Config::calm(), waiting_child, roots, appends, Story::Kill, Memory::Checked);
    assert_eq!(outcome.killed.len(), KILLED_CHILDREN);
    assert!(killed_child(&outcome).peak().is_some());
    outcome.machine.finish();
}

#[test]
fn startup_append_descriptors_enter_the_childs_descriptor_limit() {
    let mut outcome = launched(
        47,
        skein_sim::Config { max_fds: APPEND_DESCRIPTOR_LIMIT, ..skein_sim::Config::calm() },
        append_child,
        roots,
        appends,
        Story::SpawnOnly,
        Memory::Checked,
    );
    assert!(only_parent(&outcome).results.contains(&Err(Error::TooManyOpenFiles)));
    outcome.machine.finish();
}

#[test]
fn a_restarted_process_appends_again_to_its_startup_file() {
    let (mut world, _) = restartable(53);
    let host = world.spawn_restartable_startup(restart_roots(), restart_appends(b"trace"), restart_child);
    world.cut(host, AFTER_FIRST_APPEND, Cut::Kill);
    let mut outcome = world.run();
    assert_eq!(trace_bytes(&mut outcome.machine.roots), b"oneonetwo");
    outcome.machine.roots.finish();
}

#[test]
fn a_planned_root_exit_restarts_on_the_same_disk_twice_without_a_kill() {
    const PLANNED: Exit = Exit::Code(75);
    fn root(inherited: &skein_sim_world::Inherited) -> skein_world_tests::hosted::Script {
        let mut root = restart_child(inherited);
        root.terminal = Some(PLANNED);
        root
    }

    let mut world = skein_sim_world::World::new(53, skein_sim::Config::calm()).with_machine(RestartFiles::default());
    let at = world.spawn_restartable_startup(restart_roots(), restart_appends(b"trace"), root);
    world.restart_on_exit(at, PLANNED);
    let mut pid = world.parts().1[at];
    for _ in 0..2 {
        for _ in 0..40 {
            world.step();
            if world.parts().1[at] != pid {
                break;
            }
        }
        let next = world.parts().1[at];
        assert_ne!(next, pid, "the drained process was replaced at the same index");
        pid = next;
    }
    world.process(at).terminal = Some(Exit::Code(0));
    for _ in 0..40 {
        if world.settled() {
            break;
        }
        world.step();
    }
    assert_eq!(world.parts().1[at], pid, "an ordinary stop does not request another start");
    let mut outcome = world.finish();
    assert!(outcome.killed.is_empty());
    assert_eq!(file_bytes(&mut outcome.machine.roots, b"trace", 19), b"onetwoonetwoonetwo");
    outcome.machine.roots.finish();
}

#[test]
fn a_failed_restartable_startup_append_closes_its_roots_and_fails() {
    let (mut world, handles) = restartable(59);
    let refusal = world
        .try_spawn_restartable_startup(restart_roots(), restart_appends(b"missing/trace"), restart_child)
        .expect_err("missing append fails startup");
    assert_eq!(refusal, "a restartable startup append trace opens: NotFound");
    assert_eq!(handles.get(), BASE_HANDLES);
}
