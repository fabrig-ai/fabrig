//! A listening App is not required for prompt landings (temper/docs/design/domain/forge/keeping-up.md, 2).
use crate::protocol::step_change_for;
use skein_fake_forge_domain::{Observation, api::Check};
use skein_fake_forge_github::delivery::Config;
use skein_forge_kit::joint::{self, REPO};
use skein_lib::{Duration, Rng, Wall};
use temper_engine_domain_forge as top;
use temper_engine_domain_forge_change as change;
use temper_engine_forge_world::{
    changes::{branch_name, change_row},
    translate::commit,
};
use temper_engine_protocol_forge_world::protocol::Protocol;

const GOAL: u64 = 1;
const TASKS: [u64; 3] = [51, 52, 53];
const SEEDS: u64 = 4;
const BASE: &[u8] = b"temper/g1";
const POLICY: &[u8] = b"format = 1\n[[rules]]\n\
    pattern = { segments = ['branch', 'temper'], last = 'exact', value = 'g1' }\n\
    enforce = true\nci = true\nup_to_date = true\n";
const CI_MIN: Duration = Duration::from_secs(20);
const CI_MAX: Duration = Duration::from_secs(300);
const MERGE_LIMIT: Duration = Duration::from_secs(60);
const CI_EVENTS: [&[u8]; 3] = [b"check_run", b"workflow_job", b"check_suite"];

struct Sibling {
    task: u64,
    pull: u64,
    original: u64,
    due: bool,
    until: Option<Wall>,
    finished: bool,
}

fn sibling(world: &mut Protocol, task: u64) -> Sibling {
    let branch = format!("temper/{task}");
    world.produce_from(BASE, branch.as_bytes(), format!("change-{task}").as_bytes(), b"work for the goal");
    let pull = world.open_pull(branch.as_bytes(), BASE);
    let original = world.branch(branch.as_bytes());
    let mut row = change_row();
    row.task = task;
    row.goal = Some(GOAL);
    row.branch = branch.as_bytes().into();
    row.base = BASE.into();
    row.pull = Some(pull);
    row.change.task = task;
    row.change.since = world.wall();
    row.change.last_head = Some(commit(original));
    row.change.state = change::State::Checking { head: commit(original) };
    world.event(top::Event::Change { row });
    let branch = branch_name(branch.as_bytes());
    world.event(top::Event::Names {
        task,
        resources: Box::new([
            branch.clone(),
            top::Name { forge: REPO.forge, repository: REPO.repository, what: top::What::Pull(pull) },
        ]),
    });
    world.event(top::Event::Hold { entry: 0, task, resource: branch, from: None });
    Sibling { task, pull, original, due: true, until: None, finished: false }
}

// Stand in for the root's procedure scheduler, without probing CI or stepping on a test timer.
fn land(world: &mut Protocol, siblings: &mut [Sibling], seed: u64) {
    // A CI and a merge per sibling may run in series after their heads update.
    let deadline = Wall::from_nanos(
        world.wall().as_nanos()
            + u64::try_from(TASKS.len()).expect("siblings") * (CI_MAX.as_nanos() + MERGE_LIMIT.as_nanos()),
    );
    let mut entry = 1;
    for _ in 0..1024 {
        for request in world.take_seen() {
            match request {
                top::Request::WakeProcedure { task } => {
                    if let Some(sibling) = siblings.iter_mut().find(|sibling| sibling.task == task) {
                        sibling.due = true;
                    }
                }
                top::Request::ChangeDecision { task, decision, entry, .. } => {
                    if let Some(entry) = entry {
                        world.event(top::Event::Committed { entry });
                    }
                    let sibling = siblings.iter_mut().find(|sibling| sibling.task == task).expect("goal sibling");
                    match decision {
                        change::Decision::Wait { until } => sibling.until = until,
                        change::Decision::Ready | change::Decision::None => sibling.due = true,
                        change::Decision::Effect(_) => {}
                        change::Decision::Finish { .. } => {
                            sibling.finished = true;
                            world.event(top::Event::Unnamed { task });
                        }
                        other => panic!("seed {seed}, change {task}: {other:?}"),
                    }
                }
                _ => {}
            }
        }
        if siblings.iter().all(|sibling| sibling.finished) {
            return;
        }
        if world.wall() >= deadline {
            break;
        }
        let mut next = deadline;
        for sibling in siblings.iter_mut().filter(|sibling| !sibling.finished) {
            if sibling.due || sibling.until.is_some_and(|at| at <= world.wall()) {
                sibling.due = false;
                sibling.until = None;
                step_change_for(world, sibling.task, entry, change::Status::Unknown, false);
                entry += 1;
                next = world.wall();
            } else if let Some(until) = sibling.until {
                next = next.min(until);
            }
        }
        world.run_until_output(next);
    }
    let pending: Vec<_> = siblings
        .iter()
        .filter(|sibling| !sibling.finished)
        .map(|sibling| {
            let state = match world.stored().get(&top::Key::ChangeHot(sibling.task)) {
                Some(top::Stored::ChangeHot(row)) => Some(&row.change.state),
                _ => None,
            };
            (sibling.task, state)
        })
        .collect();
    panic!("seed {seed}: goal did not settle: {pending:?}");
}

fn case(seed: u64) -> (Duration, usize) {
    let mut checks = joint::checks(1000);
    // The fake draws a new duration for each head's CI, including after updates.
    checks.latency_min = CI_MIN;
    checks.latency_max = CI_MAX;
    let deliveries =
        Config { update_min: Duration::from_secs(1), update_max: Duration::from_secs(3), ..Config::standard() };
    let mut world =
        Protocol::github_with_delivery_log(seed, checks, &temper_limits_fixtures::small().forge, deliveries);
    world.adopt();
    let mut rng = Rng::new(seed);
    let mut order = TASKS;
    for last in (1..order.len()).rev() {
        let i = rng.below(u64::try_from(last + 1).expect("siblings"));
        order.swap(last, usize::try_from(i).expect("drawn sibling"));
    }
    // Keep push or pull news flowing even when all of the CI deliveries disappear.
    let mut omitted = vec![if rng.below(2) == 0 { b"push".as_slice() } else { b"pull_request".as_slice() }];
    if rng.below(2) == 0 {
        omitted.extend(CI_EVENTS);
    } else {
        omitted.extend(CI_EVENTS.into_iter().filter(|_| rng.below(2) == 0));
    }
    world.omit_github_log_events(&omitted);
    world.push_file(b"main", b".temper/landing.toml", POLICY);
    world.produce_file(BASE, b"design", b"the goal's design");
    let mut siblings = order.map(|task| sibling(&mut world, task));
    world.run_for(0);
    land(&mut world, &mut siblings, seed);
    world.run_for(0);
    assert!(
        world.stored().iter().all(|(key, _)| !matches!(key, top::Key::Entry(_))),
        "seed {seed}: no unsettled writes"
    );
    let (longest, hinted) = check_landings(&world, &siblings, seed);
    world.finish();
    (longest, hinted)
}

fn check_landings(world: &Protocol, siblings: &[Sibling], seed: u64) -> (Duration, usize) {
    let mut longest = Duration::ZERO;
    let mut hinted = 0;
    let mut updated = 0;
    for sibling in siblings {
        let (merged_at, head) = world
            .timed_observations()
            .find_map(|(at, observation)| match observation {
                Observation::Merged { number, base, head, .. } if *number == sibling.pull && base.as_ref() == BASE => {
                    Some((at, *head))
                }
                _ => None,
            })
            .expect("each sibling merges into the goal branch");
        let verdict = world
            .timed_observations()
            .find_map(|(at, observation)| match observation {
                Observation::Reported { commit, state: Check::Passed, .. } if *commit == head => Some(at),
                _ => None,
            })
            .expect("the final head has a passing verdict on the fake");
        let wait =
            Duration::from_nanos(merged_at.as_nanos().checked_sub(verdict.as_nanos()).expect("verdict precedes merge"));
        assert!(wait <= MERGE_LIMIT, "seed {seed}, change {}: CI to merge took {wait:?}", sibling.task);
        longest = longest.max(wait);
        hinted += usize::from(
            world.hints().iter().any(|hint| hint.hint.change == skein_forge::api::Change::Commit(commit(head))),
        );
        updated += usize::from(head != sibling.original);
        assert_eq!(
            world.file(world.branch(BASE), format!("change-{}", sibling.task).as_bytes()),
            Some(b"work for the goal".as_slice())
        );
    }
    assert_eq!(updated, 2, "seed {seed}: both later siblings must update to the moved base");
    assert!(world.delivery_hints() > 0, "seed {seed}: the App's log supplies hints");
    eprintln!(
        "seed {seed}: longest CI-to-merge wait {:.3}s; {hinted} of {} final heads hinted",
        std::time::Duration::from_nanos(longest.as_nanos()).as_secs_f64(),
        siblings.len()
    );
    (longest, hinted)
}

#[test]
fn three_github_siblings_land_within_a_minute_of_ci() {
    let mut longest = Duration::ZERO;
    let mut hinted = 0;
    for seed in 1..=SEEDS {
        let (wait, heard) = case(seed);
        longest = longest.max(wait);
        hinted += heard;
    }
    assert!(
        hinted > 0 && hinted < usize::try_from(SEEDS).expect("seeds") * TASKS.len(),
        "exercise CI both with log news and without it"
    );
    eprintln!(
        "longest CI-to-merge wait across {SEEDS} seeds: {:.3}s",
        std::time::Duration::from_nanos(longest.as_nanos()).as_secs_f64()
    );
}
