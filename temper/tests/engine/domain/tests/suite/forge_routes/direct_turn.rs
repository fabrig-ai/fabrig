//! Direct turns, including their writer and readback (temper/docs/design/domain/forge/change/direct.md, 4).
use super::direct_change;
use super::goal_branch::{branch_tip, forge_hold, writer};
use super::goal_landing::{mine, row};
use super::landing::{hello_prepare, landing_rows};
use super::*;
use skein_codec::Record as _;
use skein_forge::api;
use temper_engine_domain_forge_change::{State, Way};
use temper_engine_domain_forge_landing::Phase;
use temper_protocol_worker_wire::v1;

const CHANNEL: Token = Token::new(7);
const SLOTS: u32 = 3;
const BATCH: u16 = 2;
// Main, the goal, two changes and each change's prefix can coexist.
const BRANCHES: u32 = 6;
// The home's method files and goal plan, two changes and two rounds of prefixes.
const COMMITS: u32 = 32;
const STEPS: u32 = 1200;
const REQUEST: u64 = 94;
const WRITER: u64 = 2;
const REPO: &[u8] = b"org/repo";
const MAIN: &[u8] = b"main";
const CHANGE: &[u8] = br#"{"words":"Add a file","landing":"goal"}"#;
const MAIN_CHANGE: &[u8] = br#"{"words":"Add a file"}"#;
const FAIL: &[u8] = b"lease could not be pushed";

pub(super) fn hello(world: &World) -> engine::Event {
    let mut event = hello_prepare(SLOTS);
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello, .. }, .. }) = &mut event
    else {
        panic!("worker hello");
    };
    let mut jobs = hello.jobs.to_vec();
    jobs.push(temper_engine_service_vocabulary::limits::land_bound());
    hello.jobs = jobs.into_boxed_slice();
    hello.bounds.message_bytes = world.env.limits.tasks.message_bytes;
    event
}

fn project(file: &str, repository_goal: bool) -> (World, engine::Assignment) {
    direct_change::project_with(
        Way::Turn,
        repository_goal,
        &format!("{file}batch = {BATCH}\n"),
        StoryLimits {
            batch: Some(BATCH),
            forge_branches: Some(BRANCHES),
            forge_commits: Some(COMMITS),
            ..StoryLimits::default()
        },
        hello,
    )
}

fn direct_project() -> (World, engine::Assignment) {
    project(&direct_change::file(Way::Turn, false, false), false)
}

fn produce_change(world: &mut World, goal: &engine::Assignment, request: u64, input: &[u8], path: &[u8]) -> u64 {
    let Some(engine::CallAnswer::Delegated(children)) = mine(world, goal, request, input) else {
        panic!("goal delegates its change");
    };
    let [change] = children.as_ref() else { panic!("one change") };
    let producer = questions::next_producer(world, change.task);
    let branch = row(world, change.task).base;
    let tip = branch_tip(world, &branch);
    early_start::push(world, &producer, tip, path);
    early_start::finish(world, &producer, b"Add a file");
    change.task
}

fn await_ready(world: &mut World, task: u64) {
    for _ in 0..STEPS {
        if matches!(row(world, task).change.state, State::Ready { .. }) {
            return;
        }
        world.tick();
    }
    panic!("change {task} did not become ready: {:?}", row(world, task).change.state);
}

pub(super) fn ready_change(
    world: &mut World,
    goal: &engine::Assignment,
    request: u64,
    input: &[u8],
    path: &[u8],
) -> u64 {
    let task = produce_change(world, goal, request, input, path);
    await_ready(world, task);
    task
}

pub(super) fn land_job(world: &mut World) -> (host::JobAssignment, forge_top::jobs::LandRequest, u64) {
    for _ in 0..STEPS {
        if let Some(position) = world.jobs.iter().position(|job| job.kind.0 == forge_top::LAND_KIND) {
            let job = world.jobs.remove(position);
            let landing = job.workspace.as_ref().expect("land workspace").workstream;
            let request = forge_top::jobs::land_request(&job.spec).expect("commandless land request");
            return (job, request, landing);
        }
        world.tick();
    }
    panic!("no land job: {:?}; rows {:?}", world.call_errors, landing_rows(world));
}

fn answer(world: &mut World, job: &host::JobAssignment, answer: &v1::LandAnswer) {
    let result = answer.encode(&v1::CEILINGS).expect("land answer");
    let end = world.protocol.answer_job(
        CHANNEL,
        job.run.raw(),
        job.attempt.raw(),
        host::JobEnding::Finished { result, work: host::Work { left: None, saved: None } },
    );
    world.send(end);
}

pub(super) fn landing(world: &World, task: u64) -> &forge_top::LandingRow {
    world.root.forge().landing(task).expect("live landing")
}

pub(super) fn candidate(world: &World, landing_task: u64) -> u64 {
    let row = landing(world, landing_task);
    let top = usize::from(temper_engine_domain_forge_landing::top(&row.landing).expect("proved prefix"));
    world.fake.branch(REPO, &row.landing.members[top].branch).expect("pushed candidate")
}

pub(super) fn move_train(world: &mut World, job: &host::JobAssignment, branch: &[u8], commit: u64) {
    world.job_push(CHANNEL, job, branch, commit, WRITER);
    answer(world, job, &v1::LandAnswer::Landed(v1::Commit { commit: translate::commit(commit) }));
}

fn no_round_pull(world: &World, task: u64) {
    assert!(landing(world, task).direct);
    assert_eq!(landing(world, task).landing.round.pull, None);
}

#[test]
fn two_direct_members_land_in_one_turn_below_the_goal() {
    let (mut world, goal) = direct_project();
    let first = ready_change(&mut world, &goal, REQUEST, CHANGE, b"first");
    let second = ready_change(&mut world, &goal, REQUEST + 1, CHANGE, b"second");
    let branch = row(&world, first).base;
    let tip = branch_tip(&mut world, &branch);
    world.release_landings();
    let (job, request, task) = land_job(&mut world);
    let row = landing(&world, task);
    let prefixes: Vec<_> =
        row.landing.members.iter().map(|member| (member.change, member.candidate.unwrap())).collect();
    assert_eq!(prefixes.iter().map(|(change, _)| *change).collect::<Vec<_>>(), [first, second]);
    assert!(row.landing.members.iter().all(|member| member.pull.is_none()));
    no_round_pull(&world, task);
    assert_eq!(live_task(&world, task).requester, tasks::Party::Task(goal.task));
    assert_eq!(forge_hold(&world, &branch).expect("the goal's branch hold").task, goal.task);
    assert_eq!(writer(&world, &branch), Some(tasks::Writer::Run { task: job.run.raw(), attempt: job.attempt.raw() }));
    let commit = candidate(&world, task);
    assert_eq!(request.branch, branch);
    assert_eq!(request.tip, translate::commit(tip));
    assert_eq!(request.land, v1::Land::Commit(v1::Commit { commit: translate::commit(commit) }));
    let item = &world.job_workspaces[&job.run.raw()].repositories[0];
    assert_eq!(item.push.as_deref(), Some(branch.as_ref()));
    let tag = item.tag;
    assert!(
        matches!(
            world.ask_push((CHANNEL, job.run.raw(), job.attempt.raw()), tag, &branch, Some(tip), tip),
            Some(temper_protocol_worker_wire::v1::Answer::Unadmitted { .. })
        ),
        "the job cannot admit a commit other than the proved prefix"
    );
    move_train(&mut world, &job, &branch, commit);
    for (change, prefix) in prefixes {
        direct_change::assert_landed_result(&mut world, change, &prefix, "squashed");
    }
    assert_eq!(branch_tip(&mut world, &branch), commit);
    assert!(world.writes.iter().all(|write| !matches!(
        write,
        api::Write::OpenPull { .. } | api::Write::Merge { .. } | api::Write::Close { .. }
    )));
    assert_eq!(
        world.external(1, raw::Op::Read(raw::Read::OpenPulls { head: None, base: Some(branch), page: 1, limit: 1 })),
        raw::Answer::Pulls(Box::new([]))
    );
    world.close();
}

#[test]
fn a_design_delivery_stales_the_lease_and_the_turn_reprepares() {
    let (mut world, goal) = direct_project();
    let change = ready_change(&mut world, &goal, REQUEST, CHANGE, b"change");
    let branch = row(&world, change).base;
    world.release_landings();
    let (first, request, task) = land_job(&mut world);
    let before = branch_tip(&mut world, &branch);
    let moved = world.worker_commit(before, b".goal/plan.md", b"revised design");
    world.run_push(&goal, &branch, moved, WRITER);
    answer(&mut world, &first, &v1::LandAnswer::Stale(v1::LandStale { tip: Some(translate::commit(moved)) }));
    let (job, next, same_task) = land_job(&mut world);
    assert_eq!(same_task, task);
    let row = landing(&world, task);
    assert_eq!(row.landing.stale_proofs, 1);
    assert_ne!(next.tip, request.tip);
    assert_eq!(next.tip, translate::commit(moved));
    no_round_pull(&world, task);
    let commit = candidate(&world, task);
    move_train(&mut world, &job, &branch, commit);
    prepared_landing::landed(&mut world, change);
    assert_eq!(branch_tip(&mut world, &branch), commit);
    assert!(world.writes.iter().all(|write| !matches!(write, api::Write::OpenPull { .. } | api::Write::Close { .. })));
    world.close();
}

fn install_direct_rule(world: &mut World) {
    let file = direct_change::file(Way::Turn, false, false);
    world.advance_home_file(temper_protocol_temper_dir::LANDING_TOML, file.as_bytes());
}

#[test]
fn a_direct_turn_records_the_pull_of_an_earlier_member() {
    let old = direct_change::file(Way::Turn, false, true)
        .replace("ci = true", "ci = false")
        .replace("up_to_date = true", "up_to_date = false");
    let (mut world, goal) = project(&old, false);
    let change = ready_change(&mut world, &goal, REQUEST, CHANGE, b"earlier");
    let saved = row(&world, change);
    assert!(!saved.direct);
    let pull = saved.pull.expect("the member's retained pull");
    install_direct_rule(&mut world);
    world.release_landings();
    let (job, _, task) = land_job(&mut world);
    no_round_pull(&world, task);
    let commit = candidate(&world, task);
    move_train(&mut world, &job, &saved.base, commit);
    prepared_landing::landed(&mut world, change);
    assert!(world.writes.iter().any(|write| *write
        == (api::Write::Merge {
            number: pull,
            head: saved.change.last_head.unwrap(),
            how: api::MergeHow::Recorded { commit: translate::commit(commit) },
        })));
    let raw::Answer::Pull(found) = world.external(1, raw::Op::Read(raw::Read::Pull { number: pull })) else {
        panic!("retained pull");
    };
    assert_eq!(found.merged, Some(commit));
    world.close();
}

#[test]
fn a_direct_turn_holds_an_unheld_train_without_deleting_it() {
    let file = direct_change::file(Way::Turn, false, false)
        .replace("ci = true", "pull_request = false\nci = false")
        .replace("up_to_date = true", "up_to_date = false");
    let (mut world, goal) = project(&file, true);
    let change = produce_change(&mut world, &goal, REQUEST, MAIN_CHANGE, b"into-main");
    let review = reviews::next_assignment(&mut world, 2);
    ways::approve(&mut world, &review);
    await_ready(&mut world, change);
    assert_eq!(row(&world, change).base.as_ref(), MAIN);
    world.release_landings();
    let (job, _, task) = land_job(&mut world);
    assert_eq!(live_task(&world, task).requester, tasks::Party::Deployment { project: 1 });
    assert_eq!(forge_hold(&world, MAIN).expect("the landing's own train hold").task, task);
    let commit = candidate(&world, task);
    assert!(
        world.writes.iter().any(|write| matches!(write,
            api::Write::Status { commit: at, check: api::Check::Passed, .. } if *at == translate::commit(commit)
        )),
        "the test gate posts on the proved prefix"
    );
    move_train(&mut world, &job, MAIN, commit);
    prepared_landing::landed(&mut world, change);
    await_landing_end(&mut world, task);
    assert_eq!(branch_tip(&mut world, MAIN), commit);
    assert!(forge_hold(&world, MAIN).is_none());
    world.close();
}

pub(super) fn await_landing_end(world: &mut World, task: u64) {
    for _ in 0..STEPS {
        if goal_landing::ended(world, task).is_some() {
            return;
        }
        world.tick();
    }
    panic!("landing {task} didn't finish: {:?}", landing(world, task).landing.phase);
}

#[test]
fn a_lost_land_answer_is_settled_from_the_branch() {
    let (mut world, goal) = direct_project();
    let change = ready_change(&mut world, &goal, REQUEST, CHANGE, b"lost");
    let branch = row(&world, change).base;
    world.release_landings();
    let (job, _, task) = land_job(&mut world);
    let commit = candidate(&world, task);
    world.job_push(CHANNEL, &job, &branch, commit, WRITER);
    world.send(protocol::lost(CHANNEL));
    prepared_landing::landed(&mut world, change);
    assert_eq!(branch_tip(&mut world, &branch), commit);
    await_landing_end(&mut world, task);
    assert!(world.jobs.is_empty(), "the readback made another job unnecessary");
    world.close();
}

#[test]
fn a_failed_land_job_holds_with_candidate_and_branch() {
    let (mut world, goal) = direct_project();
    let change = ready_change(&mut world, &goal, REQUEST, CHANGE, b"failure");
    let branch = row(&world, change).base;
    let before = branch_tip(&mut world, &branch);
    world.release_landings();
    let (job, request, task) = land_job(&mut world);
    let v1::Land::Commit(rejected) = request.land else { panic!("commit request") };
    let mut next = job;
    for retry in 0..=world.env.limits.tasks.retries.permanent.retries {
        if retry != 0 {
            let (job, _, owner) = land_job(&mut world);
            assert_eq!(owner, task);
            assert_eq!(next.run, job.run, "jig's retry is the same job");
            next = job;
        }
        let event = world.protocol.answer_job(
            CHANNEL,
            next.run.raw(),
            next.attempt.raw(),
            host::JobEnding::Failed {
                failure: host::JobFailure::Undelivered(host::DeliveryOutcome::Refused),
                detail: FAIL.into(),
                work: host::Work { left: None, saved: None },
            },
        );
        world.send(event);
    }
    for _ in 0..STEPS {
        if matches!(landing(&world, task).landing.phase, Phase::Held { .. })
            && matches!(live_task(&world, task).phase, tasks::Phase::Held { .. })
        {
            break;
        }
        world.tick();
    }
    let recorded = world.root.forge().landing_hold_words(task).expect("the failed push holds");
    let expected = skein_lib::bytes::concat(&[
        b"turn: push of ",
        &forge_top::commit_text(&rejected.commit),
        b" to ",
        &branch,
        b": ",
        FAIL,
    ]);
    assert_eq!(String::from_utf8_lossy(&recorded), String::from_utf8_lossy(&expected));
    assert_eq!(branch_tip(&mut world, &branch), before);
    direct_change::release(&mut world, &goal, task);
    let (retry, request, same_task) = land_job(&mut world);
    assert_eq!(same_task, task);
    assert_eq!(request.tip, translate::commit(before));
    let commit = candidate(&world, task);
    move_train(&mut world, &retry, &branch, commit);
    direct_change::assert_landed_result(&mut world, change, &translate::commit(commit), "squashed");
    world.close();
}

#[test]
fn a_direct_prefix_review_reads_the_member_branch_and_train_tip() {
    const EXACT: &str = r#"[{ number = 1, blocking = true, freshness = "exact" }]"#;
    let (mut world, goal) = project(&direct_change::rule_file(Way::Turn, EXACT, "[]", false), false);
    let change = produce_change(&mut world, &goal, REQUEST, CHANGE, b"reviewed");
    let branch = row(&world, change).base;
    let base = translate::commit(branch_tip(&mut world, &branch));
    let head_review = reviews::next_assignment(&mut world, 2);
    ways::approve(&mut world, &head_review);
    await_ready(&mut world, change);
    world.release_landings();
    let prefix_review = reviews::next_assignment(&mut world, 3);
    let State::Judging { target, .. } = row(&world, change).change.state else { panic!("a prefix review") };
    no_round_pull(&world, target.landing);
    assert!(world.jobs.is_empty(), "the prefix is not proved before its review");
    let section = prefix_review
        .sections
        .iter()
        .find(|section| section.kind == engine::BriefKind::Forge(engine::ForgeBriefKind::Change))
        .expect("a branch brief instead of the round's pull request");
    let engine::BriefBody::Text(body) = &section.body else { panic!("the prefix's comparison is present") };
    let identity = skein_lib::bytes::concat(&[
        b"Branch: ",
        &target.branch,
        b"\nBase: ",
        &forge_top::commit_text(&base),
        b"\nHead: ",
        &forge_top::commit_text(&target.prefix),
        b"\n",
    ]);
    assert!(body.starts_with(&identity), "{}", String::from_utf8_lossy(body));
    ways::approve(&mut world, &prefix_review);
    let (job, _, task) = land_job(&mut world);
    let commit = candidate(&world, task);
    move_train(&mut world, &job, &branch, commit);
    direct_change::assert_landed_result(&mut world, change, &target.prefix, "squashed");
    world.close();
}
