//! The branch-only route through a change (temper/docs/design/domain/forge/change/direct.md, 2–4 and 6).
use super::goal_landing::{ended, mine, row};
use super::*;
use skein_forge::api::{Read, Write as ForgeWrite};
use temper_engine_domain_forge_change::{Cause, State, Status, Way};
use temper_protocol_temper_dir::LANDING_TOML;

const PROJECT: u32 = 1;
const STEPS: u32 = 1000;
const CHANNEL: Token = Token::new(7);
const OWNER: u64 = 1;
const WRITER: u64 = 2;
const OUTSIDE: u64 = 1;
const MAIN: &[u8] = b"main";
const REPO: &[u8] = b"org/repo";
const GOAL_CHANGE: &[u8] = br#"{"words":"Add a file","landing":"goal"}"#;

pub(super) fn file(way: Way, review: bool, pull_request: bool) -> String {
    let gates = if review { r#"[{ number = 1, blocking = true, freshness = "clean" }]"# } else { "[]" };
    rule_file(way, gates, "[]", pull_request)
}

pub(super) fn rule_file(way: Way, gates: &str, approvals: &str, pull_request: bool) -> String {
    let mode = if way == Way::Turn { "turn" } else { "queue" };
    format!(
        r#"format = 1

[[rules]]
pattern = {{ segments = ["branch"], last = "exact", value = "main" }}
enforce = true
ci = true
up_to_date = true
gates = []
approvals = []

[[rules]]
pattern = {{ segments = ["branch", "temper"], last = "open", value = "" }}
enforce = true
pull_request = {pull_request}
ci = {pull_request}
up_to_date = {pull_request}
gates = {gates}
approvals = {approvals}

[landing]
by = "{mode}"
"#,
    )
}

fn configured(way: Way) -> World {
    configured_with(way, StoryLimits::default())
}

fn configured_with(way: Way, timing: StoryLimits) -> World {
    World::configured_limits(
        true,
        true,
        true,
        STEPS,
        Gate::default(),
        None,
        goal_branch::with_goals(StoryLimits {
            turn: way == Way::Turn,
            land_job: true,
            goal_report_words: Some(512),
            result_bytes: Some(512),
            person_executor: true,
            merge_kind: true,
            merge_authority: true,
            ..timing
        }),
    )
    .with_landing_deployment(Box::new([]))
}

fn project(way: Way, review: bool, repository_goal: bool) -> (World, engine::Assignment) {
    let mut world = prepared(configured(way), repository_goal, &file(way, review, false));
    hello(&mut world);
    let (mut world, goal) = assign_goal(world, way);
    world.root.hold_landings(true);
    (world, goal)
}

fn prepared(mut world: World, repository_goal: bool, file: &str) -> World {
    world.configure_home_landing_file(PROJECT, file.as_bytes());
    let mut world =
        if repository_goal { goal_branch::direct_method(world, b"goal") } else { goal_branch::method(world) };
    if !repository_goal {
        goal_landing::project_plan(&mut world);
    }
    world
}

pub(super) fn project_with(
    way: Way,
    repository_goal: bool,
    file: &str,
    timing: StoryLimits,
    hello: impl FnOnce(&World) -> engine::Event,
) -> (World, engine::Assignment) {
    let mut world = prepared(configured_with(way, timing), repository_goal, file);
    world.send(hello(&world));
    assign_goal(world, way)
}

pub(super) fn start_project(mut world: World, way: Way) -> (World, engine::Assignment) {
    hello(&mut world);
    assign_goal(world, way)
}

fn assign_goal(mut world: World, way: Way) -> (World, engine::Assignment) {
    let goal = goal_branch::assign_goal(&mut world, 92, goal_branch::goal_request(goal_branch::DEFAULT_WORDS));
    world.until(Until::Ready);
    assert_eq!(world.root.forge().landing_way(PROJECT), way);
    if way == Way::Turn {
        world.root.hold_landings(true);
    }
    (world, goal)
}

fn hello(world: &mut World) {
    world.send(protocol::hello_with_jobs(
        CHANNEL,
        0,
        3,
        protocol::bounds(),
        Box::new([]),
        Box::new([
            protocol::prepare_bound(),
            protocol::merge_bound(),
            temper_engine_service_vocabulary::limits::land_bound(),
        ]),
    ));
}

fn request(world: &mut World, goal: &engine::Assignment, input: &[u8]) -> (u64, engine::Assignment) {
    request_at(world, goal, 94, input)
}

fn request_at(world: &mut World, goal: &engine::Assignment, call: u64, input: &[u8]) -> (u64, engine::Assignment) {
    world.forge_reads = Some(Vec::new());
    let answer = mine(world, goal, call, input);
    let Some(engine::CallAnswer::Delegated(made)) = answer else { panic!("change admitted: {answer:?}") };
    let [change] = made.as_ref() else { panic!("one change") };
    let producer = questions::next_producer(world, change.task);
    assert_eq!(row(world, change.task).change.state, State::Producing { requested: true });
    (change.task, producer)
}

pub(super) fn goal_change(world: &mut World, goal: &engine::Assignment) -> (u64, engine::Assignment) {
    let (task, producer) = request(world, goal, GOAL_CHANGE);
    let row = row(world, task);
    assert_eq!(row.base.as_ref(), format!("temper/{0}/g{0}", goal.task).as_bytes());
    assert!(row.direct, "the choice is made before the producer pushes");
    assert_eq!(row.pull, None);
    (task, producer)
}

pub(super) fn push(world: &mut World, task: u64, producer: &engine::Assignment) -> u64 {
    let row = row(world, task);
    let base = goal_branch::branch_tip(world, &row.base);
    let head = world.worker_commit(base, b"added", b"the change");
    world.run_push(producer, &row.branch, head, WRITER);
    head
}

pub(super) fn state(world: &mut World, task: u64, condition: impl Fn(&State) -> bool) -> State {
    for _ in 0..STEPS {
        let current = row(world, task).change.state;
        if condition(&current) {
            return current;
        }
        world.tick();
    }
    panic!("change {task} at {:?}", row(world, task).change.state);
}

pub(super) fn gated(world: &mut World, task: u64, head: u64) {
    let gating = state(world, task, |state| matches!(state, State::Gating { .. }));
    assert_eq!(gating.pinned_head(), Some(translate::commit(head)));
}

pub(super) fn queued_first(world: &mut World, task: u64, head: u64) {
    let queued = state(world, task, |state| matches!(state, State::Queued { .. }));
    assert_eq!(queued.pinned_head(), Some(translate::commit(head)));
    let first = state(world, task, |state| matches!(state, State::First { .. }));
    assert_eq!(first.pinned_head(), Some(translate::commit(head)));
    for _ in 0..8 {
        world.tick();
        assert_eq!(row(world, task).change.state, first, "the change keeps its turn without a merge");
    }
}

pub(super) fn panel(world: &World, task: u64) -> forge_top::Panel {
    world
        .root
        .forge()
        .panel(task, people::ApplicationScope::Project(PROJECT), world.env.wall, &world.env.limits.forge)
        .expect("visible change panel")
}

pub(super) fn no_pull_traffic(world: &World, head: u64) {
    let reads = world.forge_reads.as_ref().expect("record reads");
    for (_, read) in reads {
        assert!(!matches!(read, Read::PullFor { .. } | Read::Pull { .. } | Read::Reviews { .. }), "{read:?}");
        assert_ne!(*read, Read::Checks { commit: translate::commit(head) });
    }
    for write in &world.writes {
        assert!(
            !matches!(
                write,
                ForgeWrite::OpenPull { .. }
                    | ForgeWrite::Reopen { .. }
                    | ForgeWrite::Update { .. }
                    | ForgeWrite::Merge { .. }
                    | ForgeWrite::Rerun { .. }
            ),
            "{write:?}"
        );
    }
}

fn no_pull(world: &mut World, task: u64) {
    let row = row(world, task);
    assert_eq!(row.pull, None);
    assert_eq!(
        world.external(
            OWNER,
            raw::Op::Read(raw::Read::OpenPulls { head: Some(row.branch), base: Some(row.base), page: 1, limit: 1 })
        ),
        raw::Answer::Pulls(Box::new([])),
        "the forge itself kept no pull for those branches"
    );
}

#[test]
fn a_direct_changes_route_is_pinned_before_gating_and_queuing() {
    let (mut world, goal) = project(Way::Queue, false, false);
    let (task, producer) = goal_change(&mut world, &goal);
    let head = push(&mut world, task, &producer);
    early_start::finish(&mut world, &producer, b"Add a file");
    gated(&mut world, task, head);
    queued_first(&mut world, task, head);
    let first = row(&world, task).change;
    let through = world.env.wall.as_nanos() + world.env.limits.forge.change_policy.stall.as_nanos();
    for _ in 0..400 {
        world.tick();
    }
    assert!(world.env.wall.as_nanos() > through, "wait past a normal change stall");
    assert_eq!(row(&world, task).change.state, first.state);
    // A replacement rule requiring a pull, CI and a fresh base cannot change this route.
    world.advance_home_file(LANDING_TOML, file(Way::Queue, false, true).as_bytes());
    let row_before = row(&world, task);
    let forge = world.root.forge();
    let repository = forge.repository(row_before.repository).expect("adopted repository");
    assert!(forge.held_requires(repository, &row_before.base, forge_top::Touched::UNKNOWN).pull_request);
    assert!(row(&world, task).direct, "policy edits cannot change the route");
    let panel = panel(&world, task);
    assert_eq!(panel.step, forge_top::PanelStep::First);
    assert_eq!(panel.pull, None);
    assert!(!panel.ci_required);
    world.root.hold_landings(false);
    let (job, request) = land_job(&mut world, task);
    let commit = push_landing(&mut world, &job, &request, b"added");
    answer_landed(&mut world, &job, commit);
    assert_landed(&mut world, task, commit, "squashed");
    no_pull_traffic(&world, head);
    world.close();
}

#[test]
fn a_direct_review_runs_at_the_pushed_head_before_its_turn() {
    let (mut world, goal) = project(Way::Queue, true, false);
    let (task, producer) = goal_change(&mut world, &goal);
    let head = push(&mut world, task, &producer);
    early_start::finish(&mut world, &producer, b"Add a file");
    gated(&mut world, task, head);
    let review = reviews::next_assignment(&mut world, 2);
    reviews::assert_review_head(&world, &review, translate::commit(head));
    assert_eq!(live_task(&world, review.task).requester, tasks::Party::Task(task));
    assert!(matches!(row(&world, task).change.state, State::Gating { .. }));
    ways::approve(&mut world, &review);
    queued_first(&mut world, task, head);
    assert!(row(&world, task).verdicts.iter().any(|gate| gate.number == 1 && gate.status == Status::Passed));
    no_pull_traffic(&world, head);
    no_pull(&mut world, task);
    world.root.hold_landings(false);
    let (job, request) = land_job(&mut world, task);
    let commit = push_landing(&mut world, &job, &request, b"added");
    answer_landed(&mut world, &job, commit);
    assert_landed(&mut world, task, commit, "squashed");
    world.close();
}

#[test]
fn a_direct_change_under_the_turn_is_ready_without_a_pull() {
    let (mut world, goal) = project(Way::Turn, false, false);
    let (task, producer) = goal_change(&mut world, &goal);
    let head = push(&mut world, task, &producer);
    early_start::finish(&mut world, &producer, b"Add a file");
    gated(&mut world, task, head);
    let ready = state(&mut world, task, |state| matches!(state, State::Ready { .. }));
    assert_eq!(ready.pinned_head(), Some(translate::commit(head)));
    no_pull_traffic(&world, head);
    no_pull(&mut world, task);
    cancel_task(&mut world, task);
    world.root.hold_landings(false);
    world.close();
}

pub(super) fn hint(world: &mut World, change: skein_forge::api::Change) {
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint {
        hint: skein_forge::api::Hint { repository: forge_world::REPO, change, key: None },
    })));
}

pub(super) fn held(world: &mut World, task: u64, cause: Cause) {
    let held = state(world, task, |state| matches!(state, State::Held { .. }));
    assert!(matches!(&held, State::Held { hold, .. } if hold.cause == cause), "{held:?}");
    for _ in 0..STEPS {
        if matches!(live_task(world, task).phase, tasks::Phase::Held { .. }) {
            return;
        }
        world.tick();
    }
    panic!("the task did not take its hold");
}

pub(super) fn release(world: &mut World, goal: &engine::Assignment, task: u64) {
    let revision = live_task(world, task).revisions.hold;
    let answer = world.scripted_call(goal, 95, engine::Tool::Release { target: task, revision, again: None });
    assert!(matches!(answer, engine::CallAnswer::Revised { .. }), "{answer:?}");
}

fn at_first(world: &mut World, goal: &engine::Assignment) -> (u64, u64) {
    let (task, producer) = goal_change(world, goal);
    let head = push(world, task, &producer);
    early_start::finish(world, &producer, b"Add a file");
    gated(world, task, head);
    queued_first(world, task, head);
    (task, head)
}

#[test]
fn a_moved_direct_branch_holds_then_releases_to_gating_at_the_new_head() {
    let (mut world, goal) = project(Way::Queue, false, false);
    let (task, old) = at_first(&mut world, &goal);
    let branch = row(&world, task).branch;
    let head = fake::advance(&mut world.fake, &world.fake_env, REPO, &branch, b"moved", b"external push", OUTSIDE)
        .expect("outside actor can push the branch");
    hint(&mut world, skein_forge::api::Change::BranchMoved { branch, head: translate::commit(head), actor: OUTSIDE });
    held(&mut world, task, Cause::BranchMoved);
    assert_eq!(row(&world, task).change.last_head, Some(translate::commit(old)));
    release(&mut world, &goal, task);
    gated(&mut world, task, head);
    assert_eq!(row(&world, task).change.last_head, Some(translate::commit(head)));
    no_pull_traffic(&world, old);
    no_pull_traffic(&world, head);
    no_pull(&mut world, task);
    world.root.hold_landings(false);
    let (job, request) = land_job(&mut world, task);
    let commit = push_landing(&mut world, &job, &request, b"moved");
    answer_landed(&mut world, &job, commit);
    assert_landed(&mut world, task, commit, "squashed");
    world.close();
}

#[test]
fn a_cancelled_direct_change_deletes_its_branch_and_touches_no_pull() {
    let (mut world, goal) = project(Way::Queue, false, false);
    let (task, head) = at_first(&mut world, &goal);
    let branch = row(&world, task).branch;
    no_pull(&mut world, task);
    let writes = world.writes.len();
    cancel_task(&mut world, task);
    assert_eq!(world.fake.branch(REPO, &branch), None);
    let goal_issue = world.root.forge().issue(goal.task).and_then(|issue| issue.number).expect("goal issue");
    let cleanup = world.writes[writes..].iter().filter(|write| {
        !matches!(write, ForgeWrite::Post { number, .. } | ForgeWrite::Edit { number, .. } if *number == goal_issue)
    });
    assert_eq!(cleanup.collect::<Vec<_>>(), [&ForgeWrite::DeleteBranch { branch }]);
    no_pull_traffic(&world, head);
    world.root.hold_landings(false);
    world.close();
}

#[test]
fn a_contained_direct_head_ends_with_no_change_before_its_turn() {
    let (mut world, goal) = project(Way::Queue, false, false);
    let (task, producer) = goal_change(&mut world, &goal);
    let head = push(&mut world, task, &producer);
    let base = row(&world, task).base;
    let descendant = world.worker_commit(head, b"descendant", b"the goal contains the producer's head");
    world.run_push(&goal, &base, descendant, WRITER);
    early_start::finish(&mut world, &producer, b"Add a file");
    state(&mut world, task, |state| {
        assert!(!matches!(state, State::Queued { .. } | State::First { .. }));
        matches!(state, State::NoChange { .. })
    });
    for _ in 0..STEPS {
        if ended(&world, task).is_some() {
            break;
        }
        world.tick();
    }
    assert!(ended(&world, task).is_some(), "contained change ended");
    assert_eq!(world.fake.branch(REPO, &base), Some(descendant));
    no_pull_traffic(&world, head);
    world.root.hold_landings(false);
    world.close();
}

#[test]
fn the_same_project_still_opens_a_pull_for_main() {
    let (mut world, goal) = project(Way::Queue, false, true);
    let (task, producer) = request(&mut world, &goal, br#"{"words":"Add a file"}"#);
    assert_eq!(row(&world, task).base.as_ref(), MAIN);
    assert!(!row(&world, task).direct);
    let head = push(&mut world, task, &producer);
    early_start::finish(&mut world, &producer, b"Add a file");
    state(&mut world, task, |state| matches!(state, State::Checking { .. }));
    let row = row(&world, task);
    let Some(number) = row.pull else { panic!("main's pull request is recorded") };
    let raw::Answer::Pull(pull) = world.external(OWNER, raw::Op::Read(raw::Read::Pull { number })) else {
        panic!("main's pull request exists on the forge")
    };
    assert_eq!(pull.commit, head);
    assert_eq!(pull.base.as_ref(), MAIN);
    assert_eq!(pull.state, raw::State::Open);
    assert!(panel(&world, task).ci_required);
    world.root.hold_landings(false);
    world.close();
}

fn land_job(world: &mut World, task: u64) -> (host::JobAssignment, forge_top::jobs::LandRequest) {
    let job = merge_job::next_job(world, task, false);
    assert_eq!(job.kind.0, forge_top::LAND_KIND);
    assert_eq!(live_task(world, job.run.raw()).requester, tasks::Party::Task(task));
    let request = forge_top::jobs::land_request(&job.spec).expect("commandless landing request");
    assert_eq!(request.branch, row(world, task).base);
    let [item] = world.job_workspaces[&job.run.raw()].repositories.as_ref() else { panic!("one landing item") };
    assert_eq!(item.push.as_deref(), Some(request.branch.as_ref()));
    assert_eq!(item.expected, Some(request.tip));
    (job, request)
}

fn answer(world: &mut World, job: &host::JobAssignment, result: &temper_protocol_worker_wire::v1::LandAnswer) {
    use temper_protocol_worker_wire::v1::{CEILINGS, Record};
    merge_job::finish_job(world, job, &result.encode(&CEILINGS).expect("bounded land result"));
}

fn push_landing(
    world: &mut World,
    job: &host::JobAssignment,
    request: &forge_top::jobs::LandRequest,
    path: &[u8],
) -> u64 {
    let tip = goal_branch::branch_tip(world, &request.branch);
    assert_eq!(request.tip, translate::commit(tip));
    let commit = world.worker_commit(tip, path, b"landed tree");
    world.job_push(CHANNEL, job, &request.branch, commit, WRITER);
    commit
}

fn answer_landed(world: &mut World, job: &host::JobAssignment, commit: u64) {
    use temper_protocol_worker_wire::v1;
    answer(world, job, &v1::LandAnswer::Landed(v1::Commit { commit: translate::commit(commit) }));
}

pub(super) fn assert_landed_result(world: &mut World, task: u64, commit: &skein_forge::api::Commit, method: &str) {
    let record = (0..STEPS)
        .find_map(|_| {
            let result = ended(world, task).cloned();
            if result.is_none() {
                world.tick();
            }
            result
        })
        .unwrap_or_else(|| panic!("change {task} at {:?}", row(world, task).change.state));
    let tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Change { kind, resource, words, .. })) =
        record.phase
    else {
        panic!("a branch result: {:?}", record.phase)
    };
    let row = row(world, task);
    assert_eq!((kind, resource), (2, u64::from(row.repository.repository)));
    let digits = forge_top::commit_text(commit);
    let digits = std::str::from_utf8(&digits).expect("commit text");
    let branch = std::str::from_utf8(&row.base).expect("branch text");
    let words = std::str::from_utf8(&words).expect("landing words");
    assert_eq!(words.lines().next(), Some(digits));
    assert!(
        words.lines().any(|line| line == format!("Landed: {method} into {branch} as {}.", &digits[..12])),
        "{words}"
    );
    assert!(!words.contains("pull request") && !words.contains("checks at "), "{words}");
}

fn assert_landed(world: &mut World, task: u64, commit: u64, method: &str) {
    assert_landed_result(world, task, &translate::commit(commit), method);
    let row = row(world, task);
    assert_eq!(world.fake.branch(REPO, &row.base), Some(commit));
    let log = world.root.forge().landing_log(row.repository).expect("landing log");
    let logged =
        log.landings.iter().find(|landing| landing.commit == translate::commit(commit)).expect("landed commit logged");
    let change = logged.changes.iter().find(|change| change.task == task).expect("landed change logged");
    assert_eq!(change.pull, None);
    assert_eq!(change.signed, row.signed);
    no_pull(world, task);
}

#[test]
fn two_direct_changes_land_in_turn_with_member_messages_and_branch_results() {
    let (mut world, goal) = project(Way::Queue, false, false);
    let (first, head) = at_first(&mut world, &goal);
    let (second, producer) = request_at(&mut world, &goal, 96, GOAL_CHANGE);
    assert_ne!(first, second);
    let next_head = push(&mut world, second, &producer);
    early_start::finish(&mut world, &producer, b"Add another file");
    state(&mut world, second, |state| matches!(state, State::Queued { .. }));
    world.root.hold_landings(false);
    let mut before = world.fake.branch(REPO, &row(&world, first).base).expect("goal tip");
    for (task, head) in [(first, head), (second, next_head)] {
        let (job, request) = land_job(&mut world, task);
        assert_eq!(request.tip, translate::commit(before));
        let forge_top::jobs::Land::Member(member) = &request.land else { panic!("member job") };
        assert_eq!(member.change, task);
        assert_eq!(member.head, translate::commit(head));
        assert_eq!(member.combine, forge_top::jobs::LandCombine::Squash);
        assert_eq!(member.upstream, Some(translate::commit(world.fake.branch(REPO, MAIN).expect("upstream tip"))));
        assert!(member.head_trailers);
        for message in [&member.message, &member.squash] {
            assert!(contains(message, format!("Change: {task}").as_bytes()));
            assert!(contains(message, b"Head:"));
            assert!(!contains(message, b"Pull-request:"));
        }
        assert!(contains(&member.squash, format!("Goal: {}", goal.task).as_bytes()));
        let commit = push_landing(&mut world, &job, &request, b"combined");
        answer_landed(&mut world, &job, commit);
        assert_landed(&mut world, task, commit, "squashed");
        assert!(
            world.forge_reads.as_ref().unwrap().iter().any(|(_, read)| *read
                == Read::Compare { before: translate::commit(before), after: translate::commit(commit) })
        );
        before = commit;
    }
    no_pull_traffic(&world, head);
    no_pull_traffic(&world, next_head);
    world.close();
}

#[test]
fn a_direct_land_conflict_resolves_then_lands_the_new_head() {
    use temper_protocol_worker_wire::v1;
    let (mut world, goal) = project(Way::Queue, false, false);
    let (task, head) = at_first(&mut world, &goal);
    world.root.hold_landings(false);
    let (job, request) = land_job(&mut world, task);
    let mut files = skein_lib::List::with_capacity(1);
    files.push(b"added".as_slice().into()).unwrap();
    answer(&mut world, &job, &v1::LandAnswer::Conflict(v1::Files { files }));
    let merge = merge_job::next_job(&mut world, task, false);
    assert_eq!(merge.kind.0, forge_top::MERGE_KIND);
    assert!(!row(&world, task).change.owns_turn);
    merge_job::finish_job(&mut world, &merge, br#"{"left":["added"]}"#);
    let resolution = reviews::next_assignment(&mut world, 2);
    assert_eq!(live_task(&world, resolution.task).requester, tasks::Party::Task(task));
    let resolved = world.worker_commit(head, b"added", b"resolved");
    world.run_push(&resolution, &row(&world, task).branch, resolved, WRITER);
    merge_job::finish_resolution(&mut world, &resolution);
    gated(&mut world, task, resolved);
    let (job, next) = land_job(&mut world, task);
    let forge_top::jobs::Land::Member(member) = &next.land else { panic!("resolved member") };
    assert_eq!(member.head, translate::commit(resolved));
    assert_eq!(next.tip, request.tip);
    assert_eq!(row(&world, task).change.resolutions, 1);
    let commit = push_landing(&mut world, &job, &next, b"resolved");
    answer_landed(&mut world, &job, commit);
    assert_landed(&mut world, task, commit, "squashed");
    no_pull_traffic(&world, resolved);
    world.close();
}

#[test]
fn a_stale_direct_land_retries_at_the_goals_new_tip_with_its_turn() {
    use temper_protocol_worker_wire::v1;
    let (mut world, goal) = project(Way::Queue, false, false);
    let (task, _) = at_first(&mut world, &goal);
    world.root.hold_landings(false);
    let (job, request) = land_job(&mut world, task);
    // Design can advance the branch before the job acquires its writer.
    let tip = world.run_push_edit(&goal, &request.branch, b"design", b"new design", WRITER);
    answer(&mut world, &job, &v1::LandAnswer::Stale(v1::LandStale { tip: Some(translate::commit(tip)) }));
    let (retry, request) = land_job(&mut world, task);
    assert_ne!(retry.run, job.run);
    assert_eq!(request.tip, translate::commit(tip));
    let change = row(&world, task).change;
    assert!(change.owns_turn);
    assert_eq!((change.updates, change.resolutions, change.repairs), (0, 0, 0));
    let commit = push_landing(&mut world, &retry, &request, b"added");
    answer_landed(&mut world, &retry, commit);
    assert_landed(&mut world, task, commit, "squashed");
    world.close();
}

#[test]
fn a_lost_direct_land_answer_is_settled_from_its_push() {
    let (mut world, goal) = project(Way::Queue, false, false);
    let (task, _) = at_first(&mut world, &goal);
    world.root.hold_landings(false);
    let (job, request) = land_job(&mut world, task);
    let commit = push_landing(&mut world, &job, &request, b"added");
    world.send(engine::Event::Worker(engine::WorkerInput::Link { channel: CHANNEL, link: engine::Link::Lost }));
    world.advance_to(world.env.now.saturating_add(world.env.limits.fleet.grace).saturating_add(Duration::from_secs(1)));
    hello(&mut world);
    assert_landed(&mut world, task, commit, "squashed");
    assert!(world.jobs.is_empty(), "the readback made another job unnecessary");
    world.close();
}

#[test]
fn a_direct_land_job_failure_holds_then_release_lands() {
    let (mut world, goal) = project(Way::Queue, false, false);
    let (task, _) = at_first(&mut world, &goal);
    world.root.hold_landings(false);
    for _ in 0..=world.env.limits.tasks.retries.permanent.retries {
        let (job, _) = land_job(&mut world, task);
        let event = world.protocol.answer_job(
            CHANNEL,
            job.run.raw(),
            job.attempt.raw(),
            host::JobEnding::Failed {
                failure: host::JobFailure::Undelivered(host::DeliveryOutcome::Refused),
                detail: b"write refused".as_slice().into(),
                work: host::Work { left: None, saved: None },
            },
        );
        world.send(event);
    }
    held(&mut world, task, Cause::Failed);
    assert_eq!(row(&world, task).producer_failure.as_deref(), Some(b"its land job failed: write refused".as_slice()));
    assert!(!row(&world, task).change.owns_turn);
    release(&mut world, &goal, task);
    let (job, request) = land_job(&mut world, task);
    let commit = push_landing(&mut world, &job, &request, b"added");
    answer_landed(&mut world, &job, commit);
    assert_landed(&mut world, task, commit, "squashed");
    world.close();
}

#[test]
fn a_legacy_goal_recipe_opens_a_pull_even_when_the_rule_asks_none() {
    let (mut world, goal) = project(Way::Queue, false, false);
    world.drain_cut();
    let key = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Work(goal.task)));
    let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Work(work)))) = world.store.rows.get(&key)
    else {
        panic!("the goal's work is saved")
    };
    let mut work = work.clone();
    for recipe in &mut work.recipes.recipes {
        recipe.kinds = Box::new([]);
    }
    world.store.seed(Box::new([Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Work(work)))]), Box::new([]));
    world.restart_same();
    world.until(Until::Ready);
    world.root.hold_landings(true);
    let (task, producer) = request(&mut world, &goal, GOAL_CHANGE);
    let current = row(&world, task);
    let repository = world.root.forge().repository(current.repository).expect("adopted repository");
    assert!(!world.root.forge().held_requires(repository, &current.base, forge_top::Touched::UNKNOWN).pull_request);
    assert!(!current.direct);
    assert!(matches!(live_task(&world, task).contract, tasks::Contract::Change { kind: 1, .. }));
    let head = push(&mut world, task, &producer);
    early_start::finish(&mut world, &producer, b"Add a file");
    state(&mut world, task, |state| matches!(state, State::First { .. }));
    let pull = row(&world, task).pull.expect("a legacy recipe opened its pull request");
    let raw::Answer::Pull(pull) = world.external(OWNER, raw::Op::Read(raw::Read::Pull { number: pull })) else {
        panic!("open pull")
    };
    assert_eq!(pull.commit, head);
    assert_eq!(pull.base, current.base);
    cancel_task(&mut world, task);
    world.root.hold_landings(false);
    world.close();
}

#[test]
fn a_direct_temper_edit_merges_its_base_before_owner_sign_off_and_landing() {
    const CI: &[u8] = b".temper/ci.toml";
    const EDIT: &[u8] = b"format = 1\n# Keep the gates.\n";
    let (mut world, goal) = project(Way::Queue, false, false);
    let (task, producer) = goal_change(&mut world, &goal);
    let initial = row(&world, task);
    let tip = goal_branch::branch_tip(&mut world, &initial.base);
    let head = world.worker_commit(tip, CI, EDIT);
    world.run_push(&producer, &initial.branch, head, WRITER);
    let tip = world.run_push_edit(&goal, &initial.base, b"design", b"base advanced", WRITER);
    early_start::finish(&mut world, &producer, b"Keep the gates");
    let job = merge_job::next_job(&mut world, task, false);
    assert_eq!(job.kind.0, forge_top::MERGE_KIND);
    assert!(matches!(row(&world, task).change.state, State::Updating { from, base, .. }
        if from == translate::commit(head) && base == translate::commit(tip)));
    let files = world.files_with(tip, &[(CI, EDIT)]);
    let merged = fake::merge_commit(&mut world.fake, &world.fake_env.limits, head, tip, files, b"Take the base")
        .expect("clean merge onto change branch");
    world.job_push(CHANNEL, &job, &initial.branch, merged, WRITER);
    merge_job::finish_job(&mut world, &job, br#"{"settled":[".temper/ci.toml"],"left":[]}"#);
    gated(&mut world, task, merged);
    world.root.hold_landings(false);
    let ask = (0..STEPS)
        .find_map(|_| {
            let ask = row(&world, task).owner_ask;
            if ask.is_none() {
                world.tick();
            }
            ask
        })
        .expect("asks for sign-off on the updated head");
    assert_eq!(ask.head, translate::commit(merged));
    assert!(world.jobs.is_empty(), "the unchecked head cannot land");
    owner_ask::approve(&mut world, ask.task);
    let (job, request) = land_job(&mut world, task);
    assert_eq!(request.tip, translate::commit(tip));
    let forge_top::jobs::Land::Member(member) = &request.land else { panic!("land member") };
    assert_eq!(member.head, ask.head);
    let signed = row(&world, task).signed;
    assert_eq!(signed.len(), 1);
    assert_eq!(signed[0].head, ask.head);
    let landed = push_landing(&mut world, &job, &request, CI);
    answer_landed(&mut world, &job, landed);
    assert_landed(&mut world, task, landed, "squashed");
    no_pull_traffic(&world, head);
    no_pull_traffic(&world, merged);
    world.close();
}

#[test]
fn a_lost_direct_land_with_a_refused_push_reads_a_new_lease() {
    let (mut world, goal) = project(Way::Queue, false, false);
    let (task, _) = at_first(&mut world, &goal);
    world.root.hold_landings(false);
    let (job, request) = land_job(&mut world, task);
    let tip = goal_branch::branch_tip(&mut world, &request.branch);
    let attempted = world.worker_commit(tip, b"added", b"not pushed");
    let tag = world.job_workspaces[&job.run.raw()].repositories[0].tag;
    let admitted =
        world.ask_push((CHANNEL, job.run.raw(), job.attempt.raw()), tag, &request.branch, Some(tip), attempted);
    assert_eq!(admitted, Some(temper_protocol_worker_wire::v1::Answer::Admitted));
    let name = forge_top::branch_name(row(&world, task).repository, &request.branch);
    let write = world.root.forge().nearest_write(&name).expect("admitted push record").order;
    let design = world.run_push_edit(&goal, &request.branch, b"design", b"the old lease no longer takes", WRITER);
    world.send(engine::Event::Worker(engine::WorkerInput::Link { channel: CHANNEL, link: engine::Link::Lost }));
    world.advance_to(world.env.now.saturating_add(world.env.limits.fleet.grace).saturating_add(Duration::from_secs(1)));
    for _ in 0..STEPS {
        if world.root.forge().write_entry(&name, write).is_none() {
            break;
        }
        world.tick();
    }
    let candidate = translate::commit(attempted);
    let readback = world
        .forge_reads
        .as_ref()
        .unwrap()
        .iter()
        .filter(|(_, read)| matches!(read, Read::Commits { after, .. } if *after == candidate))
        .count();
    assert_eq!(
        world.root.forge().write_entry(&name, write),
        None,
        "the branch read disproves the lost lease, {readback} ancestry reads"
    );
    hello(&mut world);
    let (retry, request) = land_job(&mut world, task);
    assert_ne!(retry.run, job.run);
    assert_eq!(request.tip, translate::commit(design));
    assert!(row(&world, task).change.owns_turn);
    let commit = push_landing(&mut world, &retry, &request, b"added");
    answer_landed(&mut world, &retry, commit);
    assert_landed(&mut world, task, commit, "squashed");
    world.close();
}
