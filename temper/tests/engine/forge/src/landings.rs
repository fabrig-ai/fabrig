//! Scripted root for landing-by-turn stories (domain/landing.md, 16).
use crate::{REPO, World, changes};
use jig_domain_contract as contract;
use skein_fake_forge_domain::{api as raw, commit_count};
use skein_lib::Wall;
use temper_engine_domain_forge as top;
use temper_engine_domain_forge_change as change;
use temper_engine_domain_forge_landing as landing;

pub const PROJECT: u32 = 5;
pub const CHANGE: u64 = 51;
pub const LANDING: u64 = 61;

/// Expected hold for the `org/repo` gate fixture when all its jobs fault in set-up.
#[must_use]
pub fn setup_fault_hold_words(row: &top::LandingRow, inspect: impl Fn(&raw::Read) -> raw::Answer) -> String {
    let landing::Phase::Held { why: landing::Hold::Faults { member, gate }, .. } = row.landing.phase else {
        panic!("fault hold")
    };
    let member = &row.landing.members[usize::from(member)];
    let candidate = member.candidate.expect("candidate");
    let retries = member.gates[usize::from(gate)].faults;
    let raw::Answer::Runs(runs) = inspect(&raw::Read::Runs {
        workflow: Some(b"gate.yml".as_slice().into()),
        commit: Some(commit_count(&candidate).expect("fake candidate")),
        number: None,
        page: 1,
        limit: 1,
    }) else {
        panic!("candidate gate run")
    };
    let raw::Answer::Jobs(jobs) = inspect(&raw::Read::Jobs { run: runs.first().expect("gate run").id }) else {
        panic!("candidate gate jobs")
    };
    // When all jobs fault in set-up, the verdict names the first one.
    let job = std::str::from_utf8(&jobs.first().expect("gate job").name).expect("job name");
    let candidate = String::from_utf8(top::commit_text(&candidate).into_vec()).expect("hex commit");
    format!(
        "gate gate of org/repo: the runner's fault at {candidate}: job {job} failed in set-up; the change wasn't judged; retries: {retries}"
    )
}

/// The scripted root takes the landing's branch holds as it forms the task
/// (domain/landing.md, 4.2, domain/landing-prepare.md, 1.1).
pub fn register(world: &mut World, row: top::LandingRow) {
    for member in &row.landing.members {
        world.event(top::Event::Hold {
            entry: 0,
            task: row.landing.task,
            resource: top::Name {
                forge: member.repository.forge,
                repository: member.repository.repository,
                what: top::What::Branch(member.branch.split(|byte| *byte == b'/').map(Into::into).collect()),
            },
            from: None,
        });
    }
    world.event(top::Event::Landing { row });
}
#[must_use]
pub fn turn_world() -> World {
    turn_in(World::turn())
}
#[must_use]
pub fn turn_in(mut world: World) -> World {
    world.adopt();
    assert!(world.project_landing(
        PROJECT,
        change::Way::Turn,
        Box::new([top::RepositoryGates {
            tiers: Box::new([]),
            repository: REPO,
            gates: Box::new([landing::Gate {
                name: Box::from(b"gate".as_slice()),
                workflow: Box::from(b"gate.yml".as_slice()),
                ignored: Box::new([Box::from(b"docs".as_slice())]),
                blocking: true,
                base: false,
                report: None,
            }])
        }])
    ));
    world
}
#[must_use]
pub fn landing_row(change: &top::ChangeRow) -> top::LandingRow {
    top::LandingRow {
        direct: false,
        push: None,
        formed: None,
        read_hold: None,
        gate_hold: None,
        last_event: None,
        turn_since: None,
        step_since: None,
        waiting: None,
        follows: None,
        flake_reruns: Box::new([]),
        room: None,
        job: None,
        landing: landing::Landing {
            last_left: None,
            searched: None,
            round: landing::Round::new(format!("temper/1/l{LANDING}").into_bytes().into_boxed_slice()),

            task: LANDING,
            project: PROJECT,
            phase: landing::Phase::Waiting,
            members: Box::new([landing::Member {
                round: None,
                unit: 0,
                branch: Box::from(b"temper/1/l61".as_slice()),
                combined: None,
                settled: None,
                recorded: false,
                told: false,
                judging: false,
                leave_told: false,
                left: None,
                change: change.task,
                repository: landing::Repository {
                    forge: change.repository.forge,
                    repository: change.repository.repository,
                },
                pull: Some(change.pull.expect("opened change")),
                head: None,
                base: None,
                candidate: None,
                gates: if change.base.as_ref() == b"main" {
                    Box::new([landing::GateProof {
                        proof: landing::Proof::Unkeyed,
                        posted: landing::Posted::Nothing,
                        faults: 0,
                    }])
                } else {
                    Box::new([])
                },
                asked: None,
                landed: None,
            }]),
            preparation: 0,
            stale_proofs: 0,
            last_prepare: None,
            branch: change.base.clone(),
        },
        previous_asks: Box::new([]),
        entries: Box::new([]),
    }
}
pub fn step_landing(world: &mut World, task: u64, entry: u64) -> landing::Decision {
    let decision = step_landing_raw(world, task, entry);
    if let landing::Decision::Prepare { .. } = decision {
        world.prepare_landing(task, false);
    }
    decision
}
pub fn step_landing_raw(world: &mut World, task: u64, entry: u64) -> landing::Decision {
    step_landing_report(world, task, entry, b"")
}
pub fn step_landing_report(world: &mut World, task: u64, entry: u64, report: &[u8]) -> landing::Decision {
    step_landing_heard(world, task, entry, prepare_heard(world, task, report))
}
/// A prefix taken when the prepare report did not arrive.
#[must_use]
pub fn unreported_settlement() -> change::Settlement {
    change::Settlement { earlier: false, count: 0, files: Box::new([]), cut: false }
}

/// The scripted worker's result after its pushes. Empty means the report did not arrive.
#[must_use]
pub fn prepare_heard(world: &World, task: u64, report: &[u8]) -> top::LandingHeard {
    let outcomes = if report.is_empty() {
        Box::new([])
    } else {
        let members = u32::try_from(world.landing(task).landing.members.len()).expect("member count");
        top::preparation::outcomes(report, members).expect("scripted prepare result")
    };
    top::LandingHeard {
        push: temper_engine_domain_forge::PushHearing::Absent,
        job: None,
        outcomes,
        dependencies: Box::new([]),
        held: Box::new([]),
        ended: Box::new([]),
        failure: report.into(),
        preparation: Some(landing::Preparation::Idle),
        released: false,
        cancelled: false,
        kept: Box::new([]),
    }
}
pub fn step_landing_heard(world: &mut World, task: u64, entry: u64, heard: top::LandingHeard) -> landing::Decision {
    let result = read_landing_step(world, task, entry, heard);
    if let Some(entry) = result.entry {
        world.event(top::Event::Committed { entry });
        world.run_for(1);
    }
    result.decision
}
pub struct LandingStep {
    pub decision: landing::Decision,
    pub entry: Option<u64>,
    pub evidence: Option<Box<[top::LandingEvidence]>>,
    pub news: Vec<(u64, Box<[u8]>)>,
}
pub fn read_landing_step(world: &mut World, task: u64, entry: u64, heard: top::LandingHeard) -> LandingStep {
    world.take_seen();
    world.event(top::Event::StepLanding { task, entry, heard });
    let mut decision = None;
    let mut committed = None;
    let mut evidence = None;
    let mut news = Vec::new();
    for _ in 0..world.landing_step_seconds() {
        world.run_for(1);
        for request in world.take_seen() {
            if let top::Request::LandingNews { task, member, step } = request {
                news.push(world.landing_news_words(task, member, step).expect("committed news"));
            }
            if let top::Request::LandingDecision { task: decided, decision: choice, entry, evidence: facts, .. } =
                request
                && decided == task
            {
                decision = Some(choice);
                committed = entry;
                evidence = facts;
            }
        }
        if decision.is_some() {
            break;
        }
    }
    LandingStep { decision: decision.expect("landing step made a decision"), entry: committed, evidence, news }
}

pub fn drive_landing(world: &mut World, task: u64) {
    // Each bounded step reserves fresh entries for the landing and all its members.
    const STEPS: u64 = 120;
    for position in 0..STEPS {
        let entry = task * 1000 + position * 10;
        let decision = step_landing(world, task, entry);
        let members: Vec<_> = world
            .landing(task)
            .landing
            .members
            .iter()
            .filter_map(|m| {
                if m.left.is_some()
                    && world.change(m.change).asks.is_empty()
                    && matches!(
                        world.change(m.change).change.state,
                        change::State::Repairing { .. }
                            | change::State::Resolving { .. }
                            | change::State::WaitingProducer { .. }
                    )
                {
                    None
                } else {
                    Some(m.change)
                }
            })
            .collect();
        for (index, member) in members.into_iter().enumerate() {
            changes::change_step_task(
                world,
                member,
                entry + 1 + u64::try_from(index).expect("member"),
                change::Status::Passed,
                Box::new([]),
                false,
                false,
            );
        }
        if decision == landing::Decision::Finish {
            return;
        }
        wait_for_run_poll(world, decision);
    }
    panic!("landing did not finish: {:?}", world.landing(task));
}

/// Let a running gate make progress without delaying the next landing step per member.
pub fn wait_for_run_poll(world: &mut World, decision: landing::Decision) {
    if let landing::Decision::Wait { until: Some(at), on: landing::Awaited::Run { .. } } = decision {
        world.run_for(at.as_nanos().saturating_sub(world.wall().as_nanos()).div_ceil(1_000_000_000));
    }
}
/// Open a produced change and let its actual procedure reach Ready.
pub fn ready_change(world: &mut World, task: u64, branch: &[u8]) {
    ready_change_into(world, task, branch, b"main");
}
pub fn ready_change_into(world: &mut World, task: u64, branch: &[u8], base: &[u8]) {
    ready_change_claiming(world, task, branch, base, Box::new([]));
}

/// The producer's accepted claim trailers accompany the change into the landing.
pub fn ready_change_claiming(
    world: &mut World,
    task: u64,
    branch: &[u8],
    base: &[u8],
    claims: Box<[top::ChangeClaim]>,
) {
    let pull = world.open_pull(branch, base);
    let head = crate::translate::commit(world.branch(branch));
    let mut row = changes::change_row();
    row.task = task;
    row.branch = Box::from(branch);
    row.base = Box::from(base);
    row.change.task = task;
    row.change.state = change::State::Gating { head, asked: Box::new([]) };
    row.change.last_head = Some(head);
    row.change.since = world.wall();
    row.change.ready_since = Some(Wall::from_nanos(100_000_000_000));
    row.pull = Some(pull);
    row.claims = claims;
    world.event(top::Event::Change { row });
    changes::change_step_task(world, task, task, change::Status::Passed, Box::new([]), false, false);
}
#[must_use]
pub fn first_landing() -> World {
    let mut world = turn_world();
    world.produce(b"temper/51");
    world.push_file(b"main", b"base", b"main moved");
    ready_change(&mut world, CHANGE, b"temper/51");
    let row = landing_row(world.change(CHANGE));
    world.event(top::Event::Landing { row });
    drive_landing(&mut world, LANDING);
    world
}

/// A documentation-only successor whose prepare is performed by the change.
pub fn documentation_landing(world: &mut World, change: u64, landing: u64, branch: &[u8]) {
    world.produce_file(branch, b"docs/guide.md", b"A guide");
    ready_change(world, change, branch);
    let mut row = landing_row(world.change(change));
    row.landing.task = landing;
    row.landing.round = landing::Round::new(format!("temper/1/l{landing}").into_bytes().into_boxed_slice());
    row.landing.members[0].branch.clone_from(&row.landing.round.branch);
    world.event(top::Event::Landing { row });
    drive_landing(world, landing);
}

/// The world's scripted deployment: only task creation and hold control are faked;
/// train eligibility, queue order, admission and unit closure are the forge's.
#[derive(Default)]
pub struct Trains {
    pub dependencies: Vec<top::ChangeDependencies>,
    pub held: Vec<(u64, Box<[u8]>)>,
    next: u64,
}
impl Trains {
    pub fn judge(&mut self, world: &mut World) {
        let waiting = world.top.waiting_trains();
        for _ in 0..world.top.inspection_limits().changes {
            let Some((repository, branch)) = world.top.empty_refused_train(&waiting) else { break };
            world.event(top::Event::TrainRefusal { repository, branch, cause: None });
        }
        for (repository, branch) in waiting {
            loop {
                let held: Vec<_> = self.held.iter().map(|(task, _)| *task).collect();
                let units = world.top.waiting_units(repository, &branch, &held, &self.dependencies, world.wall());
                if !self.judge_units(world, repository, &branch, &units) {
                    break;
                }
            }
        }
    }

    /// Judge a queue of sealed units, including units supplied directly by a scenario.
    /// True if a landing formed or a refusal held a unit.
    pub fn judge_units(
        &mut self,
        world: &mut World,
        repository: skein_forge::api::Repository,
        branch: &[u8],
        units: &[top::WaitingUnit],
    ) -> bool {
        let selection = world.top.select_waiting(repository, branch, units);
        if let Some(index) = selection.hold.first() {
            let unit = &units[*index as usize];
            self.held.push((unit.task, world.top.unit_words(&unit.changes)));
            return true;
        }
        if selection.take.is_empty() {
            return false;
        }
        let selected: Vec<u64> =
            selection.take.iter().flat_map(|index| units[*index as usize].changes.iter().copied()).collect();
        match world.top.landing_admits(PROJECT, &selected) {
            Ok(()) => {}
            Err(top::LandingRefusal::Landings) => {
                if !world
                    .top
                    .forming_refusal(repository, branch)
                    .is_some_and(|(refusal, _)| refusal.cause == top::FormingRefusal::Landings)
                {
                    world.event(top::Event::TrainRefusal {
                        repository,
                        branch: branch.into(),
                        cause: Some(top::FormingRefusal::Landings),
                    });
                }
                return false;
            }
            Err(_) => return false,
        }
        self.next = self.next.max(LANDING);
        let task = units[selection.take[0] as usize].changes[0];
        let mut row = landing_row(world.change(task));
        row.landing.task = self.next;
        row.landing.round = landing::Round::new(format!("temper/{0}/l{0}", self.next).into_bytes().into_boxed_slice());
        let mut members = Vec::new();
        for (number, index) in selection.take.iter().enumerate() {
            for change in &units[*index as usize].changes {
                let mut member = landing_row(world.change(*change)).landing.members[0].clone();
                let gates =
                    if world.top.repository(repository).expect("adopted train repository").settings.default_branch
                        == row.landing.branch
                    {
                        world.top.repository_gates(PROJECT, repository).map_or(0, |configured| configured.gates.len())
                    } else {
                        0
                    };
                member.gates = vec![
                    landing::GateProof {
                        proof: landing::Proof::Unkeyed,
                        posted: landing::Posted::Nothing,
                        faults: 0
                    };
                    gates
                ]
                .into_boxed_slice();
                member.unit = u16::try_from(number).expect("unit count");
                member.branch = if members.is_empty() {
                    row.landing.round.branch.clone()
                } else {
                    format!("temper/{0}/l{0}-{1}", self.next, members.len() + 1).into_bytes().into_boxed_slice()
                };
                members.push(member);
            }
        }

        row.landing.members = members.into_boxed_slice();
        let branches: Vec<_> = row.landing.members.iter().map(|member| member.branch.clone()).collect();
        world.event(top::Event::Landing { row });
        for branch in branches {
            world.event(top::Event::Hold {
                entry: 0,
                task: self.next,
                resource: top::Name {
                    forge: repository.forge,
                    repository: repository.repository,
                    what: top::What::Branch(branch.split(|byte| *byte == b'/').map(Into::into).collect()),
                },
                from: None,
            });
        }
        self.next += 1;
        true
    }

    pub fn ready(&mut self, world: &mut World, task: u64, branch: &[u8]) {
        ready_change(world, task, branch);
        self.judge(world);
    }
    pub fn land(&mut self, world: &mut World, task: u64) {
        drive_landing(world, task);
        self.judge(world);
    }
    pub fn restart(&mut self, world: &mut World) {
        world.restart();
        world.run_for(1);
        self.judge(world);
    }
    pub fn release(&mut self, world: &mut World, task: u64) {
        self.held.retain(|(held, _)| *held != task);
        self.judge(world);
    }
}

/// A change into a goal's branch, still proved and merged by its landing.
pub fn ready_on(world: &mut World, task: u64, branch: &[u8], base: &[u8]) {
    ready_on_with_way(world, task, branch, base, None);
}

/// Seed a change with a recorded way, without running the way reader.
pub fn ready_on_with_way(
    world: &mut World,
    task: u64,
    branch: &[u8],
    base: &[u8],
    way_policy: Option<Box<top::change_way::ChangeWay>>,
) {
    world.produce_on(branch, base);
    let pull = world.open_pull(branch, base);
    let head = crate::translate::commit(world.branch(branch));
    let mut row = changes::change_row();
    row.task = task;
    row.branch = Box::from(branch);
    row.base = Box::from(base);
    row.change.task = task;
    row.change.way = change::Way::Turn;
    row.change.state = change::State::Ready { head, ready_since: world.wall() };
    row.change.ready_since = Some(world.wall());
    row.change.last_head = Some(head);
    row.pull = Some(pull);
    row.way_policy = way_policy;
    world.event(top::Event::Change { row });
}

/// The scripted worker applies only the member's diff onto the prefix below.
#[must_use]
pub fn stack_files(
    forge: &skein_fake_forge_domain::Domain,
    below: u64,
    head: u64,
    bound: u32,
) -> Box<[skein_fake_forge_domain::api::File]> {
    let mut pending = std::collections::BTreeSet::from([head]);
    let mut common = None;
    for _ in 0..bound {
        let Some(commit) = pending.pop_last() else { break };
        if forge.is_ancestor(commit, below) {
            common = Some(commit);
            break;
        }
        let object = forge.object(commit).expect("fetched head ancestry");
        pending.extend(object.parent);
        pending.extend(object.merge_parent);
    }
    let common = common.expect("a common ancestor within the fake's commit bound");
    let before = &forge.object(common).expect("merge base").tree;
    let after = &forge.object(head).expect("member head").tree;
    let mut tree: std::collections::BTreeMap<_, _> = forge
        .object(below)
        .expect("prefix below")
        .tree
        .iter()
        .map(|(path, bytes)| (path.clone(), bytes.clone()))
        .collect();
    let paths: std::collections::BTreeSet<_> =
        before.iter().chain(after.iter()).map(|(path, _)| path.clone()).collect();
    for path in paths {
        if before.get(&path) == after.get(&path) {
            continue;
        }
        assert!(
            tree.get(&path) == before.get(&path) || tree.get(&path) == after.get(&path),
            "selected member must merge cleanly"
        );
        match after.get(&path) {
            Some(bytes) => {
                tree.insert(path, bytes.clone());
            }
            None => {
                tree.remove(&path);
            }
        }
    }
    tree.into_iter().map(|(path, content)| skein_fake_forge_domain::api::File { path, content }).collect()
}
pub fn close_landing(world: &mut World, task: u64) {
    close_landing_at(world, task, 90_000);
}
/// Release several landings in one world with disjoint root entry ranges.
pub fn close_landing_at(world: &mut World, task: u64, first: u64) {
    world.event(top::Event::SettleEffects { task, root: task, ending: top::ReleaseEnding::Done });
    world.event(top::Event::Release { task, root: task, ending: top::ReleaseEnding::Done, reason: None, entry: first });
    world.event(top::Event::Committed { entry: first });
    world.run_for(5);
    for entry in first + 1..first + 10 {
        world.event(top::Event::ContinueRelease { task, entry });
        world.event(top::Event::Committed { entry });
        world.run_for(5);
        let requests = world.take_seen();
        if requests.iter().any(|request| matches!(request, top::Request::Up(contract::Up::Effects(contract::effects::Up::Released { task: ended })) if *ended == task)) {
            return;
        }
    }
    panic!("landing {task} did not release");
}
