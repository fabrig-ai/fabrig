//! Installation HTTP traffic, with the root's wake-driven procedure scheduler.
//!
//! Two-minute warmup, then a 40-second observation window scaled by ninety. The shipped
//! 1800-second stall stays outside the window. CI takes 7200 virtual seconds.
//! Set `TEMPER_TEST_RATE` to a nonempty value to print the installation's HTTP routes and costs.
//! An empty value is unset.
//! The recorded window includes 30-second execution gathers (change/stalls.md, 2.1),
//! alongside 5-second listings, 20-second checks and 40-second slow reads.
//! Its per-kind counts retain the phase and shared base reads for each cohort.
//!
//! Busy stories keep changes unlanded, report staggered worker pushes every
//! 300 s, accept each reported new head, and let CI turn green after 120 s.
//! They warm for 300 s, measure 600 s, and scale by six. Main moves every
//! 600 s in the second shape. The upper envelope allows two fast/slow passes
//! per endpoint at the boundary: 12*(7*N+1) requests/hour. Cohort checks pin
//! required observations independently of a traffic floor. Fake replies take no time.
//! Busy changes have a one-update budget, reserved for their turn
//! (temper/docs/design/domain/forge/change/README.md, 2),
//! so these read-only traffic measurements do not issue pre-CI updates.
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};

use skein_fake_forge_domain::{Observation, api as raw};
use skein_forge_kit::joint::{self, REPO};
use skein_lib::{Duration, Wall};
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge_change as change;
use temper_engine_forge_world::{changes::change_row, translate::commit};
use temper_engine_protocol_forge_world::protocol::Protocol;
use temper_limits_fixtures::small;

const WINDOW: u64 = 40;
const SCALE: u64 = 3600 / WINDOW;
const KINDS: [&str; 16] = [
    "Base branch tip",
    "Base combined status",
    "Base check-runs",
    "Head branch",
    "Head combined status",
    "Head check-runs",
    "Pull item",
    "Pull comments",
    "Pull details",
    "Pull GraphQL",
    "Repository listing",
    "Pull lookup",
    "Compare",
    "Pull files",
    "Pull reviews",
    "File contents",
];

fn branch_name(branch: &[u8]) -> forge::Name {
    forge::Name {
        forge: REPO.forge,
        repository: REPO.repository,
        what: forge::What::Branch(branch.split(|byte| *byte == b'/').map(Box::from).collect()),
    }
}

struct Scheduler {
    due: Vec<bool>,
    until: Vec<Option<Wall>>,
    entry: u64,
    iterating: bool,
    steps: Vec<(Wall, u64)>,
}
impl Scheduler {
    fn run(&mut self, world: &mut Protocol, seconds: u64) {
        let end = Wall::from_nanos(world.wall().as_nanos() + Duration::from_secs(seconds).as_nanos());
        loop {
            for request in world.take_seen() {
                if let forge::Request::WakeProcedure { task } = request {
                    self.due[usize::try_from(task - 51).expect("task index")] = true;
                } else if let forge::Request::ChangeDecision { task, decision, entry, .. } = request {
                    let index = usize::try_from(task - 51).expect("task index");
                    if let Some(entry) = entry {
                        world.event(forge::Event::Committed { entry });
                    }
                    match decision {
                        change::Decision::Wait { until } => {
                            self.until[index] = Some(until.unwrap_or_else(|| {
                                Wall::from_nanos(
                                    world.wall().as_nanos() + temper_engine_forge_world::LIMITS.queue_window.as_nanos(),
                                )
                            }));
                        }
                        change::Decision::WaitForOwner { .. } => {
                            unreachable!("the forge routes the owner wait separately")
                        }
                        change::Decision::Hold(change::Cause::BranchMoved) if self.iterating => {
                            world.event(forge::Event::ReleaseChange { task, release: None });
                            self.due[index] = true;
                        }
                        other @ (change::Decision::None
                        | change::Decision::CancelProducer
                        | change::Decision::Delegate(_)
                        | change::Decision::CancelGates { .. }
                        | change::Decision::CancelRepair { .. }
                        | change::Decision::CancelMovedDelegate { .. }
                        | change::Decision::EndHold
                        | change::Decision::RepairEnded { .. }
                        | change::Decision::Effect(_)
                        | change::Decision::Ready
                        | change::Decision::QueueRepair
                        | change::Decision::Finish { .. }
                        | change::Decision::Failed
                        | change::Decision::NoChange
                        | change::Decision::Cancel
                        | change::Decision::Hold(_)
                        | change::Decision::ReplayJudgement(_)) => panic!("kept change must wait: {other:?}"),
                    }
                } else if let forge::Request::Refused { task } | forge::Request::ResourceRefused { task, .. } = request
                {
                    panic!("fixture capacity must admit task {task}");
                }
            }
            for index in 0..self.due.len() {
                if self.until[index].is_some_and(|at| world.wall() >= at) {
                    self.due[index] = true;
                }
                if self.due[index] {
                    self.due[index] = false;
                    self.until[index] = None;
                    if self.iterating {
                        self.steps.push((world.wall(), 51 + u64::try_from(index).expect("task")));
                    }
                    world.event(forge::Event::StepChange {
                        merge_job: false,
                        task: 51 + u64::try_from(index).expect("task index"),
                        entry: self.entry,
                        heard: change::Heard {
                            delegate_running: false,
                            flake: false,
                            no_test: false,
                            delegate_live: false,
                            review_request: None,
                            closer_waiting: false,
                            start_conflict: None,
                            lacking: None,
                            spend: None,
                            delegate: change::Status::Unknown,
                            effect: change::EffectResult::None,
                            released: false,
                            cancelled: false,
                        },
                        gates: Box::new([]),
                        queue_repair_active: false,
                        pending: Box::new([]),
                        kept: self.iterating,
                    });
                    self.entry += 1;
                }
            }
            world.run_for(0);
            if !world.seen().is_empty() {
                continue;
            }
            if world.wall() >= end {
                return;
            }
            let next = self.until.iter().flatten().copied().min().unwrap_or(end).min(end);
            world.run_until_output(next);
        }
    }
}

fn pending(count: usize) -> (Protocol, Scheduler) {
    configured(count, 7200, temper_engine_forge_world::LIMITS.change_policy.updates)
}

fn configured(count: usize, latency: u64, update_limit: u32) -> (Protocol, Scheduler) {
    let shipped = small().forge;
    let mut limits = temper_engine_forge_world::LIMITS;
    limits.client = shipped.client;
    limits.resources_per_task = shipped.resources_per_task;
    limits.change_policy.stall = shipped.change_policy.stall;
    limits.change_policy.updates = update_limit;
    let mut checks = joint::checks(1000);
    checks.latency_min = Duration::from_secs(latency);
    checks.latency_max = checks.latency_min;
    let mut world = Protocol::github_with_limits(71, checks, &limits);
    world.adopt();
    for index in 0..count {
        let task = 51 + u64::try_from(index).expect("task index");
        let branch = format!("temper/{task}").into_bytes().into_boxed_slice();
        world.produce_file(&branch, format!("file{task}").as_bytes(), b"change");
        let pull = world.open_pull(&branch, b"main");
        let head = commit(world.branch(&branch));
        let mut row = change_row();
        row.task = task;
        row.branch.clone_from(&branch);
        row.pull = Some(pull);
        row.change.task = task;
        row.change.since = world.wall();
        row.change.gates = Box::new([]);
        row.change.last_head = Some(head);
        row.change.state = change::State::Checking { head };
        world.event(forge::Event::Change { row });
        let name = branch_name(&branch);
        world.event(forge::Event::Names { task, resources: Box::new([name.clone(), branch_name(b"main")]) });
        world.event(forge::Event::Hold { entry: 0, task, resource: name.clone(), from: None });
        world.event(forge::Event::Rename {
            task,
            resources: Box::new([
                name,
                forge::Name { forge: REPO.forge, repository: REPO.repository, what: forge::What::Pull(pull) },
            ]),
        });
        world.run_for(0);
    }
    (
        world,
        Scheduler { due: vec![true; count], until: vec![None; count], entry: 1, iterating: false, steps: Vec::new() },
    )
}

fn commit_hex(number: u64) -> String {
    let mut hex = String::new();
    for byte in &commit(number)[..20] {
        write!(hex, "{byte:02x}").expect("write to string");
    }
    hex
}

// Snapshot after draining, then count newly completed HTTP lines. A timestamp
// filter including the start instant would count requests already in costs().
fn histogram(world: &Protocol, start: usize) -> BTreeMap<String, u64> {
    let bases: BTreeSet<_> = world
        .base_reads()
        .iter()
        .filter_map(|(_, _, commit)| *commit)
        .map(|commit| {
            let mut hex = String::new();
            for byte in &commit[..20] {
                write!(hex, "{byte:02x}").expect("write to string");
            }
            hex
        })
        .collect();
    let base = commit_hex(world.branch(b"main"));
    let mut table: BTreeMap<_, _> = KINDS.map(|kind| (kind.to_owned(), 0)).into_iter().collect();
    for (_, line) in world.requests().skip(start) {
        let text = std::str::from_utf8(line).expect("HTTP request line");
        let route = text.split(" HTTP/").next().expect("request target");
        if route.starts_with("GET /app/") || route.starts_with("POST /app/") {
            continue; // App JWT, outside the installation's budget.
        }
        let path = route.split_ascii_whitespace().nth(1).expect("HTTP target");
        let path = path.split('?').next().expect("path without query");
        let kind = if route == "POST /graphql" {
            "Pull GraphQL"
        } else {
            assert!(route.starts_with("GET "), "unexpected installation write: {route}");
            match path {
                "/repos/acme/widgets/branches/main" => "Base branch tip",
                "/repos/acme/widgets/issues" => "Repository listing",
                path if path.starts_with("/repos/acme/widgets/branches/temper/") => "Head branch",
                path if path.contains("/commits/") && path.ends_with("/status") => {
                    if path.contains(&base) || bases.iter().any(|base| path.contains(base)) {
                        "Base combined status"
                    } else {
                        "Head combined status"
                    }
                }
                path if path.contains("/commits/") && path.ends_with("/check-runs") => {
                    if path.contains(&base) || bases.iter().any(|base| path.contains(base)) {
                        "Base check-runs"
                    } else {
                        "Head check-runs"
                    }
                }
                path if path.contains("/issues/") && path.ends_with("/comments") => "Pull comments",
                path if path.starts_with("/repos/acme/widgets/issues/") => "Pull item",
                "/repos/acme/widgets/pulls" => "Pull lookup",
                path if path.contains("/compare/") => "Compare",
                path if path.ends_with("/files") => "Pull files",
                path if path.ends_with("/reviews") => "Pull reviews",
                path if path.contains("/contents/") => "File contents",
                path if path.starts_with("/repos/acme/widgets/pulls/") => "Pull details",
                _ => panic!("unexpected installation route: {route}"),
            }
        };
        *table.get_mut(kind).expect("named HTTP kind") += 1;
    }
    table
}

#[test]
fn pending_changes_installation_requests_per_hour() {
    // The home's landing file is watched separately from all pending changes.
    let home_polls = Duration::from_secs(WINDOW).as_nanos() / small().forge.client.poll.as_nanos();
    let totals = [2970, 6300, 10530].map(|change_rate| change_rate + home_polls * SCALE);
    let mut measured = Vec::new();
    for count in 1..=3 {
        let (mut world, mut scheduler) = pending(count);
        scheduler.run(&mut world, 120); // Past the shipped 30-second settle.
        let start = world.requests().count();
        let costs = world.costs();
        scheduler.run(&mut world, WINDOW);
        let table = histogram(&world, start);
        let total: u64 = table.values().sum();
        let changes = u64::try_from(count).expect("small change count");
        let gathers = [1, 3, 6][count - 1];
        let base_tips = [1, 3, 4][count - 1] + home_polls;
        // The window includes execution's poll_max gathers: fresh head checks,
        // ancestry and reviews, alongside the client's shared base and pull reads.
        let expected: BTreeMap<_, _> = KINDS
            .into_iter()
            .zip([
                base_tips,
                gathers,
                gathers,
                changes + gathers,
                2 * (changes + gathers),
                2 * (changes + gathers),
                2 * changes,
                2 * changes,
                2 * changes + gathers,
                2 * changes + gathers,
                8,
                0,
                gathers,
                0,
                gathers,
                0,
            ])
            .map(|(kind, count)| (kind.to_owned(), count))
            .collect();
        assert_eq!(table, expected, "recorded per-kind baseline for N={count}");
        assert_eq!(total * SCALE, totals[count - 1]);
        assert_eq!(total, world.costs() - costs, "all installation HTTP requests charged exactly once");
        assert_eq!(world.delivery_hints(), 0, "no public webhook or delivery hints in this shape");
        assert_eq!(world.writes(), 0, "all fixture pulls stay open; pending CI admits no writes");
        for index in 0..count {
            let task = 51 + u64::try_from(index).expect("task index");
            let Some(forge::Stored::ChangeHot(row)) = world.stored().get(&forge::Key::ChangeHot(task)) else {
                panic!("active change retained")
            };
            assert!(matches!(row.change.state, change::State::Checking { .. }));
            let Some(forge::Stored::ChangeCold(cold)) = world.stored().get(&forge::Key::ChangeCold(task)) else {
                panic!("cold change")
            };
            let head = world.branch(&cold.branch);
            assert!(world.observations().iter().any(|o| matches!(o,
                Observation::Reported { commit, state: raw::Check::Pending, .. } if *commit == head
            )));
            assert!(!world.observations().iter().any(|o| matches!(o,
                Observation::Reported { commit, state: raw::Check::Passed, .. } if *commit == head
            )));
        }
        measured.push(table);
        world.finish();
    }
    if temper_test_env::value(&temper_test_env::RATE).is_some() {
        eprintln!("requests/hour (equal to charged answer costs):     N=1     N=2     N=3");
        for kind in KINDS {
            eprintln!(
                "{kind:40} {:7} {:7} {:7}",
                measured[0][kind] * SCALE,
                measured[1][kind] * SCALE,
                measured[2][kind] * SCALE
            );
        }
        let [one, two, three] = totals;
        eprintln!("{:40} {one:7} {two:7} {three:7}", "TOTAL");
    }
}

// A kept procedure still decides on CI changes, but never queues a merge.
// The worker reports each push; BranchMoved acknowledgement accepts that head.
fn busy_run(world: &mut Protocol, scheduler: &mut Scheduler, count: usize, moving: bool, from: u64, to: u64) {
    let mut second = from;
    while second < to {
        if moving && second > 0 && second % 600 == 0 {
            world.push_file(b"main", b"other", &second.to_be_bytes());
        }
        for index in 0..count {
            let offset = u64::try_from(index * 300 / count).expect("stagger");
            if second > 0 && second % 300 == offset {
                let task = 51 + u64::try_from(index).expect("task");
                let branch = format!("temper/{task}");
                let name = branch_name(branch.as_bytes());
                world.event(forge::Event::Claim {
                    designs: Box::new([]),
                    task,
                    attempt: second,
                    writes: Box::new([name.clone()]),
                    holders: Box::new([]),
                });
                world.push_file(branch.as_bytes(), format!("file{task}").as_bytes(), &second.to_be_bytes());
                world.event(forge::Event::Answered {
                    task,
                    attempt: second,
                    pushed: Box::new([(name, commit(world.branch(branch.as_bytes())), true)]),
                });
            }
        }
        // The world fires its own timers; the story only adds claims and main moves.
        let next_claim = (0..count)
            .map(|index| {
                let offset = u64::try_from(index * 300 / count).expect("stagger");
                let distance = (offset + 300 - second % 300) % 300;
                second + if distance == 0 { 300 } else { distance }
            })
            .min()
            .expect("at least one change");
        let next_main = if moving { second + 600 - second % 600 } else { to };
        let next = next_claim.min(next_main).min(to);
        scheduler.run(world, next - second);
        second = next;
    }
}

fn sharing(world: &Protocol, start: usize, bucket: u64) -> (u64, u64, u64) {
    let bases: BTreeSet<_> = world.base_reads().iter().filter_map(|(_, _, commit)| *commit).collect();
    let mut groups = BTreeMap::new();
    let mut cohorts = BTreeMap::new();
    for (at, read, returned) in &world.base_reads()[start..] {
        let (commit, checks) = if let skein_forge::api::Read::Branch { .. } = read {
            (returned.expect("base tip answered"), false)
        } else if let skein_forge::api::Read::Checks { commit } = read {
            if !bases.contains(commit) {
                continue;
            }
            (*commit, true)
        } else {
            panic!("only tips and checks are sampled")
        };
        let first = cohorts.entry((commit, checks)).or_insert(at.as_nanos());
        if at.as_nanos() - *first >= bucket {
            *first = at.as_nanos();
        }
        *groups.entry((*first, commit, checks)).or_insert(0_u64) += 1;
    }
    let reads = groups.iter().map(|((_, _, checks), n)| n * if *checks { 2 } else { 1 }).sum();
    let save = groups.iter().map(|((_, _, checks), n)| (n - 1) * if *checks { 2 } else { 1 }).sum();
    let calls = groups.iter().filter(|((_, _, checks), _)| !checks).map(|(_, n)| n).sum();
    (reads, save, calls)
}

fn busy(moving: bool) {
    for count in 1..=3 {
        let (mut world, mut scheduler) = configured(count, 120, 1);
        scheduler.iterating = true;
        let epoch = world.wall().as_nanos();
        busy_run(&mut world, &mut scheduler, count, moving, 0, 300);
        let start = world.requests().count();
        let read_start = world.base_reads().len();
        let step_start = scheduler.steps.len();
        let costs = world.costs();
        busy_run(&mut world, &mut scheduler, count, moving, 300, 900);
        let table = histogram(&world, start);
        let total: u64 = table.values().sum();
        assert_eq!(total, world.costs() - costs);
        assert_eq!(world.writes(), 0);
        assert_eq!(world.delivery_hints(), 0);
        let nominal = if moving { [2316_u64, 4716, 7626] } else { [2292_u64, 4674, 7566] };
        let band = 12 * (7 * u64::try_from(count).expect("count") + 1);
        // The domain's own base-lag hint (StepStage::Base) keeps this unhooked
        // repository hearing, so checking pulls rest poll doubling to poll_max,
        // unstretched (temper/docs/design/domain/forge/keeping-up.md, 2,
        // "Where a change waits"; skein/docs/design/forge/client.md, 4.1).
        // See "Design departs" in temper/docs/design/domain/forge/keeping-up.status.md.
        assert!(total * 6 <= nominal[count - 1] + band, "N={count}: {table:?}");
        let exact = sharing(&world, read_start, 1);
        let second = sharing(&world, read_start, 1_000_000_000);
        assert_eq!(exact.0, table["Base branch tip"] + table["Base combined status"] + table["Base check-runs"]);
        let offered: Vec<_> = scheduler.steps[step_start..].iter().map(|(at, _)| *at).collect();
        assert!(!offered.is_empty(), "the iterating workload must offer fresh steps");
        let issued: Vec<_> = world.base_reads()[read_start..]
            .iter()
            .filter_map(|(at, read, _)| matches!(read, skein_forge::api::Read::Branch { .. }).then_some(*at))
            .collect();
        // Identical fresh reads in one cohort share a call; keeping reads
        // retain their own calls. No cohort may lose its base observation.
        // Capacity retries stay inside the offered step and may add later
        // cohorts without another procedure activation.
        assert!(skein_lib::len_u64(issued.len()) <= table["Head branch"], "each base read needs a read round");
        assert!(
            offered.iter().collect::<BTreeSet<_>>().is_subset(&issued.iter().collect::<BTreeSet<_>>()),
            "no offered cohort loses its base observation"
        );
        assert_eq!(exact.2, skein_lib::len_u64(issued.len()));
        assert_eq!(second.1, exact.1, "no additional cohort within one second");
        for (_, stored) in world.stored() {
            if let forge::Stored::ChangeHot(row) = stored {
                assert!(matches!(row.change.state, change::State::Checking { .. } | change::State::Gating { .. }));
            }
        }
        if temper_test_env::value(&temper_test_env::RATE).is_some() {
            eprintln!(
                "moving={moving} N={count} total/h={} base/h={} save exact/1s={}/{} base_calls={} (600s)",
                total * 6,
                exact.0 * 6,
                exact.1 * 6,
                second.1 * 6,
                exact.2
            );
            for (kind, n) in &table {
                eprintln!("{kind}: {}", n * 6);
            }
            for (at, task) in &scheduler.steps[step_start..] {
                eprintln!("task={task} chain +{}ms", (at.as_nanos() - epoch) / 1_000_000);
            }
        }
        world.finish();
    }
}

#[test]
fn iterating_changes_installation_requests_per_hour() {
    busy(false);
}
#[test]
fn moving_main_installation_requests_per_hour() {
    busy(true);
}
