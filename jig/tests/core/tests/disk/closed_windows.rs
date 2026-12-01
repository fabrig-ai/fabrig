//! Independent QA from domain/engine/executors-transcripts.md 1, over planted crossed proofs and closed windows.

use super::closed_proofs as windows;

use jig_core_world::fixtures;
use jig_core_world::world;
use jig_domain_core as core;
use jig_domain_tasks as tasks;
use skein_lib::Duration;

fn wake(world: &mut world::World) {
    world.say(87);
}
fn unchanged(world: &world::World, tries: tasks::Tries, refused: u32) {
    assert_eq!(windows::tries(world), tries, "closing spends no try");
    assert_eq!(fixtures::live_row(world, windows::proof(world).task).run().expect("hosted fixture").refusals, refused);
}
fn closed(world: &world::World) {
    assert_eq!(windows::proof(world).window, Some(core::CurrentWindow { attempt: 2, turn: 1, closed: true }));
}

#[test]
fn closed_window_starts_fresh_with_only_its_tail() {
    let mut world = windows::parked();
    let tries = windows::tries(&world);
    let task = windows::proof(&world).task;
    let refused = fixtures::live_row(&world, task).run().expect("hosted fixture").refusals;
    windows::close(&mut world);
    windows::restart(&mut world);
    closed(&world);
    wake(&mut world);
    windows::fresh(&world);
    assert_eq!(windows::tail(&world), Some(windows::TAIL));
    unchanged(&world, tries, refused);
}

#[test]
fn repeated_restart_retains_closed_window_and_tail() {
    let mut world = windows::parked();
    let tries = windows::tries(&world);
    windows::close(&mut world);
    windows::restart(&mut world);
    windows::restart(&mut world);
    closed(&world);
    wake(&mut world);
    windows::fresh(&world);
    assert_eq!(windows::tail(&world), Some(windows::TAIL));
    assert_eq!(windows::tries(&world), tries);
}

#[test]
fn unread_closed_tail_starts_without_counting_a_failure() {
    let mut world = windows::parked();
    let task = windows::proof(&world).task;
    let tries = windows::tries(&world);
    let refused = fixtures::live_row(&world, task).run().expect("hosted fixture").refusals;
    windows::close(&mut world);
    windows::restart(&mut world);
    world.store.unread_transcript(task);
    let assignments = world.assignments.len();
    wake(&mut world);
    windows::fresh(&world);
    assert_eq!(windows::tail(&world), None);
    assert_eq!(world.assignments.len(), assignments + 1);
    let attempt = world.assigned.as_ref().expect("immediate assignment").attempt;
    world.advance(Duration::from_secs(1));
    assert_eq!(world.assigned.as_ref().expect("same assignment").attempt, attempt);
    assert_eq!(world.assignments.len(), assignments + 1);
    unchanged(&world, tries, refused);
    // The store deliberately keeps the closed transcript unreadable.
    world.broken();
}

#[test]
fn transient_ending_keeps_closed_tail_for_the_retry() {
    let mut world = windows::parked();
    // End the resumed attempt as transient instead of parked.
    world.say(88);
    world.end(tasks::End::Failed(tasks::Class::Transient), 0);
    let mut tries = windows::tries(&world);
    tries.transient = 1; // The scripted transient ending, with no additional restart charge.
    let task = windows::proof(&world).task;
    let refused = fixtures::live_row(&world, task).run().expect("hosted fixture").refusals;
    windows::close(&mut world);
    windows::restart(&mut world);
    world.retry_due();
    windows::fresh(&world);
    assert_eq!(windows::tail(&world), Some(windows::TAIL));
    unchanged(&world, tries, refused);
}

#[test]
fn first_turn_after_closed_window_opens_a_resumable_conversation() {
    let mut world = windows::parked();
    windows::close(&mut world);
    windows::restart(&mut world);
    wake(&mut world);
    let assignment = world.assigned.as_ref().expect("fresh assignment");
    let attempt = assignment.attempt;
    let message = assignment.messages.last().expect("wake message").number;
    world.turn(1, 1, Some(message), &windows::turn(b"fresh conversation"));
    assert_eq!(windows::proof(&world).window, Some(core::CurrentWindow { attempt, turn: 1, closed: false }));
    world.end(tasks::End::Parked, 1);
    windows::restart(&mut world);
    world.say(89);
    let assignment = world.assigned.as_ref().expect("resumed assignment");
    assert!(assignment.run.policy.resume);
    assert_eq!(assignment.conversation, attempt);
    assert_eq!(assignment.transcript.len(), 1);
    assert_eq!(assignment.transcript[0], windows::turn(b"fresh conversation"));
}

#[test]
fn closed_tail_loads_past_the_resume_limit() {
    let mut world = windows::parked();
    windows::close(&mut world);
    let mut config = world::fixture(windows::SEED, false).0;
    config.core.settings.resume_bytes = 1;
    world.restart_with(config);
    windows::hello(&mut world);
    world.grant_account(1);
    wake(&mut world);
    windows::fresh(&world);
    assert_eq!(windows::tail(&world), Some(windows::TAIL));
}
