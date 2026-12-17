//! Warm jobs at each move of the landing branch a tier follows (temper/docs/design/domain/forge/warm-jobs.md, 2–6 and 8).
use super::*;
use jig_domain_core::settings::{Edit, Item, Setting, WorkerSetting};
use jig_domain_link::{JobAssignment, JobBound, JobKind};
use skein_forge::api::{Commit, Repository};
use temper_engine_domain_world::kinds;
use temper_protocol_worker_wire::v1 as w;
use w::Record as _;

const WARM: JobKind = JobKind(11);
const FIRST: u32 = 1;
const SECOND: u32 = 2;
const THIRD: u32 = 3;
const SLOTS: u32 = 3;
const TICKS: u32 = 400;
const DETAIL: &[u8] = b"hook `.temper/hooks/warm`: exited 3\nno space left";
const WORDS: &[u8] = b"hook `.temper/hooks/warm`: exited 3";

fn channel(worker: u32) -> Token {
    Token::new(70 + u64::from(worker))
}

fn world() -> World {
    let workers = [FIRST, SECOND, THIRD].map(|number| WorkerSetting {
        number,
        name: format!("worker-{number}").into_bytes().into_boxed_slice(),
        places: SLOTS,
        digest: Some([7; 32]),
        withdrawn: false,
    });
    let mut world = World::configured_limits(
        true,
        true,
        false,
        1000,
        Gate::default(),
        None,
        StoryLimits {
            // A tier on main keeps it watched, as fabrig's does; warm jobs keep no watch of their own (2).
            tier: Some(temper_engine_domain_world::tier_runs::Tier::default()),
            warm_job: true,
            spec_bytes: Some(4096),
            slots: Some(SLOTS),
            workers: Some(3),
            message_bytes: Some(512),
            worker_settings: Some(Box::new(workers)),
            ..StoryLimits::default()
        },
    );
    world.adopt();
    world
}

fn hello(world: &mut World, worker: u32, covers: bool, bases: &[(Repository, Commit)]) {
    let jobs: Box<[JobBound]> =
        if covers { Box::new([temper_engine_service_vocabulary::limits::warm_bound()]) } else { Box::new([]) };
    let mut bounds = protocol::bounds();
    bounds.message_bytes = world.env.limits.tasks.message_bytes;
    let mut event = protocol::hello_with_jobs(channel(worker), worker - 1, SLOTS, bounds, Box::new([]), jobs);
    if !bases.is_empty() {
        let engine::Event::Worker(engine::WorkerInput::Link { link, .. }) = &mut event else { panic!("hello") };
        let engine::Link::Hello { worker, hello } = std::mem::replace(link, engine::Link::Lost) else {
            panic!("hello")
        };
        *link = engine::Link::HelloWithBases { worker, hello, bases: bases.into() };
    }
    world.send(event);
    world.oracle_settle();
}

fn main_tip(world: &World) -> Commit {
    translate::commit(world.main_tip())
}

fn move_main(world: &mut World, content: &[u8]) -> Commit {
    let commit = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"file", content, 1)
        .expect("a landing move");
    let commit = translate::commit(commit);
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint {
        hint: skein_forge::api::Hint {
            repository: forge_world::REPO,
            change: skein_forge::api::Change::Branch(b"main".as_slice().into()),
            key: None,
        },
    })));
    commit
}

fn settle(world: &mut World) {
    for _ in 0..TICKS {
        world.tick();
    }
    world.oracle_settle();
}

/// The worker that a warm job reached, with the head it names.
fn take_jobs(world: &mut World) -> Vec<(u32, JobAssignment, Commit)> {
    settle(world);
    let mut taken = Vec::new();
    let mut kept = Vec::new();
    for job in std::mem::take(&mut world.jobs) {
        if job.kind != WARM {
            kept.push(job);
            continue;
        }
        let link = world.job_channels[&job.run.raw()];
        let worker = [FIRST, SECOND, THIRD].into_iter().find(|&worker| channel(worker) == link).expect("a worker");
        let spec = w::JobSpec::decode(&w::CEILINGS, &mut skein_lib::Reader::new(&job.spec)).expect("job spec");
        let request =
            w::WarmRequest::decode(&w::CEILINGS, &mut skein_lib::Reader::new(&spec.request)).expect("warm request");
        assert_eq!(request.branch.as_ref(), b"main");
        taken.push((worker, job, request.head));
    }
    world.jobs = kept;
    taken
}

fn workers_of(jobs: &[(u32, JobAssignment, Commit)]) -> Vec<u32> {
    let mut workers: Vec<u32> = jobs.iter().map(|(worker, ..)| *worker).collect();
    workers.sort_unstable();
    workers
}

fn answer(world: &mut World, job: &JobAssignment, worker: u32, ending: host::JobEnding) {
    let event = world.protocol.answer_job(channel(worker), job.run.raw(), job.attempt.raw(), ending);
    world.send(event);
    world.oracle_settle();
}

fn warmed(world: &mut World, job: &JobAssignment, worker: u32, head: Commit) {
    finished(world, job, worker, w::WarmEnd::Warmed(w::WarmedHead { head }));
}

fn finished(world: &mut World, job: &JobAssignment, worker: u32, end: w::WarmEnd) {
    let result = w::WarmResult { end }.encode(&w::CEILINGS).expect("bounded warm result");
    answer(world, job, worker, host::JobEnding::Finished { result, work: host::Work { left: None, saved: None } });
}

fn failed(world: &mut World, job: &JobAssignment, worker: u32, detail: &[u8]) {
    let ending = host::JobEnding::Failed {
        failure: host::JobFailure::Failed,
        detail: detail.into(),
        work: host::Work { left: None, saved: None },
    };
    answer(world, job, worker, ending);
}

fn rows(world: &World) -> Vec<forge_top::WarmRow> {
    world.root.forge().warm_rows().iter().cloned().collect()
}

fn base_of(world: &World, worker: u32) -> Option<Commit> {
    rows(world).into_iter().find(|row| row.worker == worker && row.repository == forge_world::REPO)?.base
}

fn failure_of(world: &World, worker: u32) -> Option<forge_top::WarmFailure> {
    rows(world).into_iter().find(|row| row.worker == worker)?.failure
}

#[test]
fn a_move_sends_one_job_to_each_covering_worker_and_one_at_a_time() {
    let mut world = world();
    let first = main_tip(&world);
    hello(&mut world, FIRST, true, &[]);
    hello(&mut world, SECOND, true, &[]);
    hello(&mut world, THIRD, false, &[]);
    assert_eq!(workers_of(&take_jobs(&mut world)), Vec::<u32>::new(), "no base and no hook: nothing to catch up");

    let second = move_main(&mut world, b"two");
    let jobs = take_jobs(&mut world);
    assert_eq!(workers_of(&jobs), [FIRST, SECOND]);
    assert!(jobs.iter().all(|(_, job, head)| *head == second && job.deadline > Duration::from_secs(3600)));
    assert_ne!(first, second);

    // One at a time: a move while the jobs are out sends nothing.
    let third = move_main(&mut world, b"three");
    assert_eq!(workers_of(&take_jobs(&mut world)), Vec::<u32>::new());

    // The job's end sends the next at the newest head.
    let (_, one, _) = jobs.iter().find(|(worker, ..)| *worker == FIRST).expect("worker 1's job");
    warmed(&mut world, one, FIRST, second);
    assert_eq!(base_of(&world, FIRST), Some(second));
    let next = take_jobs(&mut world);
    assert_eq!(workers_of(&next), [FIRST]);
    assert_eq!(next[0].2, third);

    // Where the head did not move, the end sends nothing.
    let (_, two, _) = jobs.iter().find(|(worker, ..)| *worker == SECOND).expect("worker 2's job");
    warmed(&mut world, two, SECOND, second);
    warmed(&mut world, &next[0].1, FIRST, third);
    let more = take_jobs(&mut world);
    assert_eq!(workers_of(&more), [SECOND], "only the worker behind the head");
    assert_eq!(more[0].2, third);
    assert_eq!(base_of(&world, FIRST), Some(third));
}

#[test]
fn a_worker_is_caught_up_from_its_hello() {
    let mut world = world();
    let first = main_tip(&world);
    let second = move_main(&mut world, b"two");
    assert!(take_jobs(&mut world).is_empty(), "no worker is linked");

    // A base behind the head gets a job at once.
    hello(&mut world, SECOND, true, &[(forge_world::REPO, first)]);
    let jobs = take_jobs(&mut world);
    assert_eq!(workers_of(&jobs), [SECOND]);
    assert_eq!(jobs[0].2, second);
    warmed(&mut world, &jobs[0].1, SECOND, second);
    assert_eq!(workers_of(&take_jobs(&mut world)), Vec::<u32>::new());

    // With no base, a repository a job warmed is hooked: a job at once.
    hello(&mut world, FIRST, true, &[]);
    let jobs = take_jobs(&mut world);
    assert_eq!(workers_of(&jobs), [FIRST]);
    assert_eq!(jobs[0].2, second);

    // A base at the head gets none.
    hello(&mut world, THIRD, true, &[(forge_world::REPO, second)]);
    assert_eq!(workers_of(&take_jobs(&mut world)), Vec::<u32>::new());
}

#[test]
fn no_hook_clears_the_base_and_the_mark() {
    let mut world = world();
    let first = main_tip(&world);
    hello(&mut world, FIRST, true, &[(forge_world::REPO, first)]);
    assert_eq!(workers_of(&take_jobs(&mut world)), Vec::<u32>::new());
    assert_eq!(base_of(&world, FIRST), Some(first));
    let second = move_main(&mut world, b"two");
    let jobs = take_jobs(&mut world);
    assert_eq!(jobs[0].2, second);
    finished(&mut world, &jobs[0].1, FIRST, w::WarmEnd::NoHook);
    assert_eq!(base_of(&world, FIRST), None);
    hello(&mut world, SECOND, true, &[]);
    assert!(take_jobs(&mut world).is_empty(), "no hook: no catch-up without a base");
}

#[test]
fn a_failed_try_is_tried_again_and_a_held_job_waits_for_the_next_move() {
    let mut world = world();
    hello(&mut world, FIRST, true, &[]);
    let second = move_main(&mut world, b"two");
    let jobs = take_jobs(&mut world);
    let (_, job, _) = &jobs[0];
    let task = job.run.raw();
    failed(&mut world, job, FIRST, DETAIL);
    let failure = failure_of(&world, FIRST).expect("the failed try is recorded at once");
    assert_eq!(failure.head, second);
    assert_eq!(failure.words.as_ref(), WORDS);
    let mut attempt = job.attempt.raw();
    let mut tries = 1;
    loop {
        settle(&mut world);
        let Some(position) = world.jobs.iter().position(|job| job.kind == WARM) else { break };
        let job = world.jobs.remove(position);
        assert_eq!(job.run.raw(), task, "jig tries the same job again");
        assert_ne!(job.attempt.raw(), attempt, "a second attempt");
        attempt = job.attempt.raw();
        tries += 1;
        assert!(tries < 20, "the tries are bounded");
        failed(&mut world, &job, FIRST, DETAIL);
    }
    assert!(tries > 1, "a failed try was tried again");
    assert!(failure_of(&world, FIRST).is_some(), "the spent job's failure stays");
    assert!(take_jobs(&mut world).is_empty(), "no job follows a held job until the next move");

    let third = move_main(&mut world, b"three");
    let next = take_jobs(&mut world);
    assert_eq!(workers_of(&next), [FIRST]);
    assert_eq!(next[0].2, third);
    assert_ne!(next[0].1.run.raw(), task);
}

#[test]
fn a_job_out_at_a_restart_is_still_its_workers_and_none_is_sent_beside_it() {
    let mut world = world();
    hello(&mut world, FIRST, true, &[]);
    let second = move_main(&mut world, b"two");
    let out = take_jobs(&mut world);
    assert_eq!((workers_of(&out), out[0].2), (vec![FIRST], second));
    world.oracle_settle();
    world.restart_same();
    hello(&mut world, FIRST, true, &[]);
    let after = take_jobs(&mut world);
    // The restart remakes the one job; it never sends a second beside it.
    assert_eq!(after.len(), 1, "{after:?}");
    assert_eq!((after[0].0, after[0].2), (FIRST, second));
    assert_eq!(workers_of(&take_jobs(&mut world)), Vec::<u32>::new());
    warmed(&mut world, &after[0].1, FIRST, second);
    assert_eq!(base_of(&world, FIRST), Some(second));
    assert!(take_jobs(&mut world).is_empty(), "the head did not move");
}

const WATCH: Token = Token::new(950);
const NAME: &[u8] = b"org/repo";

fn served(world: &World) -> Box<[engine::BaseRow]> {
    world.bases_documents.iter().rev().find(|(watcher, _)| *watcher == WATCH).expect("a bases delivery").1.clone()
}

fn base_row(worker: u32, head: Option<Commit>, failure: Option<forge_top::WarmFailure>) -> engine::BaseRow {
    engine::BaseRow { worker, repository: NAME.into(), head, failure }
}

#[test]
fn the_subject_serves_each_workers_bases_and_is_marked_as_they_change() {
    let mut world = world();
    hello(&mut world, FIRST, true, &[]);
    hello(&mut world, SECOND, true, &[]);
    world.watch_bases(WATCH);
    assert!(served(&world).is_empty(), "no entry has a base or a failure yet");

    let second = move_main(&mut world, b"two");
    let jobs = take_jobs(&mut world);
    assert_eq!(workers_of(&jobs), [FIRST, SECOND]);
    let (_, one, _) = jobs.iter().find(|(worker, ..)| *worker == FIRST).expect("worker 1's job");
    let (_, two, _) = jobs.iter().find(|(worker, ..)| *worker == SECOND).expect("worker 2's job");

    // Each change is delivered to the live watch, without a new one.
    let before = world.bases_documents.len();
    warmed(&mut world, one, FIRST, second);
    assert!(world.bases_documents.len() > before, "the base's move marks the subject");
    assert_eq!(*served(&world), [base_row(FIRST, Some(second), None)]);

    failed(&mut world, two, SECOND, DETAIL);
    let failure = failure_of(&world, SECOND).expect("worker 2's failure");
    assert_eq!(failure.head, second);
    let served = served(&world);
    assert_eq!(served.len(), 2);
    assert_eq!(served[0], base_row(FIRST, Some(second), None));
    assert_eq!(served[1], base_row(SECOND, None, Some(failure.clone())));
    assert_eq!(failure.words.as_ref(), WORDS);
    assert_ne!(failure.at.as_nanos(), 0);
}

#[test]
fn a_withdrawn_workers_rows_leave_the_next_delivery() {
    let mut world = world();
    let first = main_tip(&world);
    hello(&mut world, FIRST, true, &[(forge_world::REPO, first)]);
    hello(&mut world, SECOND, true, &[(forge_world::REPO, first)]);
    world.watch_bases(WATCH);
    assert_eq!(*served(&world), [base_row(FIRST, Some(first), None), base_row(SECOND, Some(first), None)]);

    // A worker is withdrawn once its link is gone; the lost link keeps its rows.
    world.send(protocol::lost(channel(SECOND)));
    world.oracle_settle();
    assert_eq!(served(&world).len(), 2);
    let revision = world.root.settings_revision();
    let item = Item { setting: Setting::Worker(SECOND), edit: Edit::Removed };
    world.send(kinds::change(world.signed_in.expect("signed-in owner"), revision, 77, Box::new([item])));
    world.oracle_settle();
    assert_eq!(*served(&world), [base_row(FIRST, Some(first), None)]);
}
