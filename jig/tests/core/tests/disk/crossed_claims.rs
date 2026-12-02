//! domain/engine/executors-transcripts.md, 1: a crossed live claim is settled before retrying.

use crate::closed_proofs;
use jig_core_world::world::Setup;
use jig_domain_link::{Hosting, Phase};

use closed_proofs::{SEED, SETS, TAIL};
use jig_core_world::fixtures;
use jig_core_world::world::World;
use jig_domain_core as core;
use jig_domain_tasks as tasks;
use jig_test_domain as root;
use skein_lib::{Duration, Token};

// The world's fleet grace (jig_test_profile::limits); check its two sides one nanosecond apart.
const GRACE: Duration = Duration::from_secs(5);
const TICK: Duration = Duration::from_nanos(1);
const BEFORE_GRACE: Duration = Duration::from_nanos(4_999_999_999);
const WAKE: u8 = 87;
fn live_resumed() -> (World, u64, u64) {
    let mut world = closed_proofs::parked();
    let read = world.say(WAKE);
    // A real committed turn in the resumed attempt, with no additional said
    // text: the closed window's rendered tail stays the named TAIL fixture.
    world.turn(1, 1, Some(read), &closed_proofs::turn(b""));
    // Hold time through restart and peer traffic so the grace's two sides
    // are exact; the ordinary scripted drain advances a millisecond per step.
    let (now, wall) = world.clocks();
    world.set_clock(now, wall);
    let assignment = world.assigned.as_ref().expect("live resumed assignment");
    let (task, attempt) = (assignment.task, assignment.attempt);
    (world, task, attempt)
}

fn hosting(world: &World) -> Hosting {
    let assignment = world.assigned.as_ref().expect("live resumed assignment");
    Hosting { run: Token::new(assignment.task), attempt: Token::new(assignment.attempt), phase: Phase::Active }
}

fn lost_once_then_fresh(world: &mut World, task: u64, attempt: u64) {
    assert_eq!(
        closed_proofs::tries(world),
        tasks::Tries { transient: 0, permanent: 0, run: 0, agent: 0, lost: 1, invalid: 0, infrastructure: 0 }
    );
    assert_eq!(fixtures::live_row(world, task).run().expect("hosted fixture").refusals, 0);
    world.retry_due();
    closed_proofs::fresh(world);
    assert_eq!(closed_proofs::tail(world), Some(TAIL));
    assert!(closed_proofs::proof(world).attempt > attempt);
}

fn next_fresh_claim() -> (World, u64, u64) {
    let (mut world, task, _) = live_resumed();
    closed_proofs::close(&mut world);
    closed_proofs::restart(&mut world);
    world.advance(GRACE);
    world.retry_due();
    let next = closed_proofs::proof(&world).attempt;
    (world, task, next)
}

#[test]
fn a_crossed_claim_listed_at_hello_is_stopped_and_lost() {
    let (mut world, task, attempt) = live_resumed();
    closed_proofs::close(&mut world);
    world.restart(SEED, false);
    let proof = closed_proofs::proof(&world);
    assert!(proof.crossed);
    assert_eq!(proof.window, Some(core::CurrentWindow { attempt: 2, turn: 1, closed: true }));
    let hosted = hosting(&world);
    closed_proofs::hello_hosting(&mut world, Box::new([hosted]));
    world.grant_account(1);
    assert_eq!(world.cancellations, [(task, attempt)]);
    assert_eq!(closed_proofs::tries(&world).lost, 0, "cancelling waits for the worker's answer");
    assert_eq!(world.assignments.last(), Some(&(task, attempt)), "the next run still waits");

    let last_turn = fixtures::live_row(&world, task).turn();
    world.turn(2, 2, None, &closed_proofs::turn(b"late crossed turn"));
    let late = root::Key::Core(core::Key::Core(core::CoreKey::Turn { task, attempt, turn: 2 }));
    assert!(!world.store.rows.contains_key(&late));
    assert_eq!(fixtures::live_row(&world, task).turn(), last_turn);
    // The chat fixture takes no resources, so there is no writer slot to
    // exercise; keep that explicit instead of claiming writer coverage.
    assert!(fixtures::live_row(&world, task).holdings.is_empty());
    world.end(tasks::End::Failed(tasks::Class::Agent), 1);
    lost_once_then_fresh(&mut world, task, attempt);
}

#[test]
fn a_crossed_claim_no_worker_lists_is_lost_once_the_grace_passes() {
    let (mut world, task, attempt) = live_resumed();
    closed_proofs::close(&mut world);
    closed_proofs::restart(&mut world);
    assert!(closed_proofs::proof(&world).crossed);
    assert_eq!(jig_test_profile::limits().engine.fleet.grace, GRACE);
    world.advance(BEFORE_GRACE);
    assert_eq!(closed_proofs::tries(&world).lost, 0);
    assert_eq!(world.assignments.last(), Some(&(task, attempt)));
    world.advance(TICK);
    lost_once_then_fresh(&mut world, task, attempt);
}

#[test]
fn an_in_process_crossed_claim_yet_to_commit_a_turn_is_not_started() {
    let mut world = World::new(Setup { seed: SEED, owner_sets: SETS, ..Setup::default() });
    let (task, attempt) = (world.task(), world.attempt());
    let (now, wall) = world.clocks();
    world.set_clock(now, wall);
    closed_proofs::close(&mut world);
    let mut config = jig_core_world::world::fixture(SEED, false).0;
    config.core.workers_in_process = true;
    world.restart_with(config);
    assert!(world.domain.ready());
    assert_eq!(fixtures::live_row(&world, task).run().expect("hosted fixture").refusals, 1);
    assert_eq!(fixtures::live_row(&world, task).tries().lost, 0);
    assert_eq!(world.clocks(), (now, wall), "settlement waits for no grace");
    closed_proofs::hello(&mut world);
    world.grant_account(1);
    world.advance(Duration::from_millis(100));
    assert!(closed_proofs::proof(&world).attempt > attempt, "retry must place a new claim");
    closed_proofs::fresh_because(&world, None);
    assert_eq!(closed_proofs::tail(&world), None);
    // Engine 6 step 3 settles the dead engine/in-process claim: phase, retry, reserve and activity change durably.
    world.broken();
}

#[test]
fn a_crash_before_adoption_ends_the_crossed_claim_at_the_next_restart() {
    let (mut world, task, attempt) = live_resumed();
    closed_proofs::close(&mut world);
    world.hold_switch = true;
    world.restart(SEED, false);
    world.store.fault(jig_test_store_files::Fault::Hold { commits: 1 });
    world.finish_switch();
    assert!(closed_proofs::proof(&world).crossed, "crossing survives before adoption");
    // Crash the root before its durable wires commit is acknowledged.
    // No worker has listed this attempt, and no grace has elapsed.
    closed_proofs::restart(&mut world);
    assert!(closed_proofs::proof(&world).crossed);
    assert_eq!(closed_proofs::tries(&world).lost, 0);
    world.advance(BEFORE_GRACE);
    assert_eq!(closed_proofs::tries(&world).lost, 0);
    world.advance(TICK);
    lost_once_then_fresh(&mut world, task, attempt);
    world.advance(GRACE);
    assert_eq!(closed_proofs::tries(&world).lost, 1, "the old claim is counted once");
}

#[test]
fn the_next_attempt_restarted_before_its_first_turn_is_adopted() {
    let (mut world, task, attempt) = next_fresh_claim();
    let hosted = hosting(&world);
    world.restart(SEED, false);
    closed_proofs::hello_hosting(&mut world, Box::new([hosted]));
    world.grant_account(1);
    assert_eq!(fixtures::live_row(&world, task).phase, tasks::Phase::Active(tasks::Active::Running { attempt }));
    assert!(!closed_proofs::proof(&world).crossed);
    assert_eq!(closed_proofs::tries(&world).lost, 1);
    assert_eq!(world.cancellations.len(), 0);
    world.advance(GRACE);
    assert_eq!(closed_proofs::tries(&world).lost, 1);
    assert_eq!(world.assignments.last(), Some(&(task, attempt)));
}

#[test]
fn a_crossed_successor_before_its_first_turn_starts_fresh_without_a_tail() {
    let (mut world, task, attempt) = next_fresh_claim();
    closed_proofs::close(&mut world);
    closed_proofs::restart(&mut world);
    assert!(closed_proofs::proof(&world).crossed);
    assert_eq!(closed_proofs::proof(&world).window, None);
    let refusals = fixtures::live_row(&world, task).run().expect("hosted fixture").refusals;
    world.advance(GRACE);
    assert_eq!(fixtures::live_row(&world, task).tries().lost, 1);
    assert_eq!(fixtures::live_row(&world, task).run().expect("hosted fixture").refusals, refusals + 1);
    world.advance(Duration::from_millis(100));
    closed_proofs::fresh_because(&world, None);
    assert!(closed_proofs::proof(&world).attempt > attempt);
    // domain/engine/README.md, 10's default: no current window was committed by the
    // intervening fresh attempt, so its successor loses the old tail.
    assert_eq!(closed_proofs::tail(&world), None);
}

fn writer_slot(world: &World, task: u64, attempt: u64) -> Option<&tasks::WriterSlot> {
    world.store.rows.values().find_map(|row| {
        if let root::Record::Core(core::Record::Tasks(tasks::Stored::Writer(slot))) = row
            && slot.writer == (tasks::Writer::Run { task, attempt })
        {
            Some(slot)
        } else {
            None
        }
    })
}

#[test]
fn a_crossed_claims_writer_slot_waits_for_the_read_afresh() {
    let (mut configuration, _) = jig_core_world::world::fixture(SEED, false);
    configuration.resource_kinds[0] = jig_test_profile::resource_kinds();
    let mut world =
        World::new(Setup { seed: SEED, configuration: Some(configuration), owner_sets: SETS, ..Setup::default() });
    fixtures::configure_resources(&mut world);
    let parent = (world.task(), world.attempt());
    let spec = fixtures::resource_member(&world, 1, b"writer with a crossed proof");
    let task = fixtures::delegate(&mut world, parent, 1, spec);
    // Leave only the writer running. Its caller waits for the delegate.
    world.send(root::Event::Answer {
        read: None,
        refused: Box::new([]),
        channel: Token::new(7),
        task: parent.0,
        attempt: parent.1,
        cumulative: 0,
        end: tasks::End::Parked,
    });
    let attempt = world.attempt();
    let (now, wall) = world.clocks();
    world.set_clock(now, wall);
    world.hold_lost_reads = true;
    closed_proofs::close(&mut world);
    let hosted = hosting(&world);
    world.restart(SEED, false);
    closed_proofs::hello_hosting(&mut world, Box::new([hosted]));
    world.grant_account(1);
    let reads = world.systems[0].reads().len();
    let assignments = world.assignments.len();
    assert!(closed_proofs::proof(&world).crossed);
    assert_eq!(world.cancellations, [(task, attempt)]);
    world.end(tasks::End::Failed(tasks::Class::Agent), 0);
    assert_eq!(fixtures::live_row(&world, task).tries().lost, 1);
    assert!(writer_slot(&world, task, attempt).expect("lost run retains its slot").lost);
    assert_eq!(world.pending_lost_reads.len(), 1, "one resource needs a fresh read");
    // Let the retry become due while the connector's answer is held.
    world.advance(Duration::from_secs(1));
    assert_eq!(world.assignments.len(), assignments, "no replacement can write before the fresh read");
    assert_eq!(world.systems[0].reads().len(), reads);
    assert!(writer_slot(&world, task, attempt).is_some());
    world.finish_lost_reads();
    world.retry_due();
    assert_eq!(world.systems[0].reads().len(), reads + 1);
    assert!(writer_slot(&world, task, attempt).is_none());
    assert_eq!(world.task(), task);
    assert!(world.attempt() > attempt, "the replacement is placed after the fresh read");
    assert!(writer_slot(&world, task, world.attempt()).is_some());
    closed_proofs::fresh_because(&world, None);
}
