//! Stock way goals close without an agent's judgement after their work lands.
use super::close_change::{CLOSE_COUNTS, CLOSE_FAILURE, finish_with, refusal_with};
use super::goal_branch::{self, branch_tip, stock_defaults};
use super::goal_closer::{
    close_job, closer_row, finish_close as push_close, producer_for, result_words, wait_ended, wait_held, wait_landing,
};
use super::goal_landing::{ended, finish_run, mine, row, status};
use super::*;
use jig_client::contract as c;
use jig_domain_link::JobBound;
use jig_domain_notes as notes;
use temper_engine_domain_forge_change as change;
use temper_engine_service_vocabulary::limits::close_bound;
use temper_protocol_worker_wire::v1::Record as WorkerRecord;

#[path = "close_attention.rs"]
mod attention;
#[path = "close_output.rs"]
mod close_output;
#[path = "close_wait.rs"]
mod close_wait;
#[path = "ends_goals.rs"]
mod ends;

const CHANNEL: Token = Token::new(7);
const WORKER_POSITION: u32 = 0;
const GOAL_BUDGET: u64 = 148_632;
const WORKER_SLOTS: u32 = 4;
const STEPS: u32 = 4000;
const WORDS: &[u8] = b"Build the draft\n\nDraft: PATH";
const SINGLE_ATTEMPT: u8 = 1; // The project's bound holds on the first unsuccessful attempt.
const CLOSE_RETRIES: u32 = 1; // One retry distinguishes an untyped failure from a finished finding.

fn goal_world_in(template: u32, branch: bool) -> (World, engine::Assignment, Box<[u8]>) {
    goal_world_with_attempts(template, branch, engine::LANDING_ATTEMPTS)
}

fn goal_world_with_attempts(template: u32, branch: bool, attempts: u8) -> (World, engine::Assignment, Box<[u8]>) {
    let (world, goal, branch, _) = goal_world_with_authority(template, branch, attempts, None, None);
    (world, goal, branch)
}

pub(super) fn goal_world_with_authority(
    template: u32,
    branch: bool,
    attempts: u8,
    spend: Option<u64>,
    room: Option<u32>,
) -> (World, engine::Assignment, Box<[u8]>, people::Authority) {
    goal_world_on_landing(template, branch, attempts, spend, room, b"main", spend.is_some())
}

fn goal_world_on_landing(
    template: u32,
    branch: bool,
    attempts: u8,
    spend: Option<u64>,
    room: Option<u32>,
    landing: &[u8],
    budgets_on: bool,
) -> (World, engine::Assignment, Box<[u8]>, people::Authority) {
    let defaults = stock_defaults();
    let mut world = closer_world_with_merge(landing, attempts, &defaults, None, false, budgets_on);
    if room.is_none() {
        start_closer_worker(&mut world, defaults.rules.maximum_run_spend);
    }
    start_goal(world, template, branch, spend, room, landing)
}

fn start_closer_worker(world: &mut World, spend: u64) {
    hello_goal_worker(world, CHANNEL, WORKER_POSITION, spend, Box::new([JobBound { result: 8192, ..close_bound() }]));
}

fn closer_world(
    landing: &[u8],
    attempts: u8,
    defaults: &jig_domain_core::settings::Defaults,
    worker_settings: Option<Box<[jig_domain_core::settings::WorkerSetting]>>,
) -> World {
    closer_world_with_merge(landing, attempts, defaults, worker_settings, false, false)
}

fn closer_world_with_merge(
    landing: &[u8],
    attempts: u8,
    defaults: &jig_domain_core::settings::Defaults,
    worker_settings: Option<Box<[jig_domain_core::settings::WorkerSetting]>>,
    merge: bool,
    budgets_on: bool,
) -> World {
    let mut world = configured_closer_world(landing, attempts, defaults, worker_settings, merge);
    if budgets_on {
        world = world.with_budgets_on();
    }
    prepare_closer_world(world, landing)
}

fn configured_closer_world(
    landing: &[u8],
    attempts: u8,
    defaults: &jig_domain_core::settings::Defaults,
    worker_settings: Option<Box<[jig_domain_core::settings::WorkerSetting]>>,
    merge: bool,
) -> World {
    let model = stock::box_model();
    let mut limits = temper_engine_domain_world::forge_routes::box_limits();
    // One repair reaches the held landing without a long repair tree.
    limits.forge.change_policy.repairs = 1;
    if merge {
        limits.tasks.retries.run.retries = CLOSE_RETRIES;
    }
    let landing_deployment = Box::new([engine::LandingRule {
        sets: Box::new([]),
        connector: 1,
        kind: 4,
        enforce: true,
        pattern: authority::Pattern {
            segments: Box::new([
                b"forge".as_slice().into(),
                b"forge.example".as_slice().into(),
                b"org".as_slice().into(),
                b"repo".as_slice().into(),
                b"branch".as_slice().into(),
            ]),
            last: authority::Last::Exact(landing.into()),
        },
        ci: true,
        up_to_date: false,
        pull_request: true,
        gates: Box::new([]),
        approvals: Box::new([]),
    }]);
    // Bootstrap the store and root once with the complete closer fixture.
    World::configured_stock_limits_with(
        defaults,
        &model,
        &limits,
        StoryLimits {
            worker_settings,
            close_kind: Some(true),
            merge_kind: merge,
            goal_closer: true,
            landing_attempts: Some(attempts),
            landing_deployment: Some(landing_deployment),
            ..StoryLimits::default()
        },
    )
}

fn prepare_closer_world(mut world: World, landing: &[u8]) -> World {
    world.declare_settings_kinds();
    world.adopt_landing(landing);
    if landing != b"main" {
        fake::advance(&mut world.fake, &world.fake_env, b"org/repo", landing, b"Prepare landing", b"landing", 1)
            .expect("landing differs from the forge default");
    }
    world
}

pub(super) fn hello_goal_worker(
    world: &mut World,
    channel: Token,
    position: u32,
    run_spend: u64,
    jobs: Box<[JobBound]>,
) {
    hello_goal_worker_with_slots(world, channel, position, run_spend, jobs, WORKER_SLOTS);
}

pub(super) fn hello_goal_worker_with_slots(
    world: &mut World,
    channel: Token,
    position: u32,
    run_spend: u64,
    jobs: Box<[JobBound]>,
    slots: u32,
) {
    let model = stock::box_model();
    let mut event = protocol::hello_at(channel, position, slots, Box::new([]));
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello, .. }, .. }) = &mut event
    else {
        panic!("hello")
    };
    hello.bounds.turns = 800;
    hello.bounds.time = Duration::from_secs(28_800);
    hello.bounds.spend = run_spend;
    hello.bounds.message_bytes = world.env.limits.tasks.message_bytes;
    hello.bounds.inbox = world.env.limits.tasks.run_inbox;
    hello.bounds.endpoints = Box::new([jig_domain_link::EndpointBound {
        endpoint: model.endpoint,
        window: model.window,
        output: model.output,
    }]);
    hello.jobs = jobs;
    world.send(event);
}

fn start_goal(
    mut world: World,
    template: u32,
    branch: bool,
    spend: Option<u64>,
    room: Option<u32>,
    _landing: &[u8],
) -> (World, engine::Assignment, Box<[u8]>, people::Authority) {
    assert_eq!(template, 4, "this fixture starts stock held goals");
    assert!(branch);
    let mut call = stock_goal_ask(WORDS);
    if let Some(spend) = spend {
        call.values.budget = Some(tasks::TemplateBudget::AsAllowed { cap: Some(spend) });
    }
    let task = goal_branch::start_goal(&mut world, 92, call);
    world.until(Until::Ready);
    let row = live_task(&world, task);
    let mut full = jig_domain_core::authority_to_people(&jig_domain_core::tasks_authority(&row.authority))
        .expect("a person's grant");
    if let Some(room) = room {
        let mut authority = full.clone();
        authority.delegation.tasks = room;
        let revision = row.revisions.spec;
        let reply = super::milestones::ask(
            &mut world,
            90,
            people::PartyIntent::one(
                people::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Amend {
                    task,
                    revision,
                    change: jig_domain_contract::ops::Amending::People {
                        amendment: Box::new(people::Amendment {
                            cadence: None,
                            name: None,
                            tracked: None,
                            addressed: None,
                            instructions: None,
                            spec: None,
                            wake: None,
                            dependencies: None,
                            authority: Some(authority),
                            llm: None,
                            reason: b"Set the goal's delegation room".as_slice().into(),
                        }),
                        release: None,
                    },
                },
            ),
        );
        assert_eq!(reply, people::Outcome::Amended { task, released: false });
        assert_eq!(live_task(&world, task).authority.delegation.tasks, room);
        start_closer_worker(&mut world, stock_defaults().rules.maximum_run_spend);
    }
    full.spend = GOAL_BUDGET;
    let goal = reviews::next_assignment(&mut world, 0);
    assert_eq!(goal.task, task);
    let branch = goal_branch::goal_branch(task);
    (world, goal, branch, full)
}

fn stock_goal_ask(words: &[u8]) -> engine::StartWork {
    let mut call = work::call(Some(b"goal"));
    call.words = words.into();
    call.values.budget = Some(tasks::TemplateBudget::Amount(GOAL_BUDGET));
    call.values.priority = Some(1);
    call.values.up_to_date = Some(false);
    call
}

pub(super) fn legacy_goal_ask(world: &mut World, template: u32, words: &[u8]) -> c::Ask {
    let model = stock::box_model();
    let jig_domain_core::reads::Answer::Document(document) = world.party_read(jig_domain_core::reads::Read::Frame)
    else {
        panic!("person's frame")
    };
    let jig_domain_core::documents::Document::Frame(frame) = *document else { panic!("frame document") };
    let preset = temper_client_tools::limits::client().client;
    let link = jig_client_protocol_link::Limits::new(preset.domain, preset.exchanges).expect("client limits");
    let catalogue = jig_protocol_engine_clients::Model {
        new_until: None,
        number: 1,
        source: jig_domain_core::settings::ModelSource::Stock,
        estimated: false,
        name: model.name.clone(),
        provider: Some(model.provider),
        window: model.window,
        output: model.output,
        efforts: model.efforts.clone(),
        effort: model.effort.clone(),
        prices: jig_protocol_engine_clients::Prices {
            input: model.input_price,
            cached: model.cached_price,
            cache_write: model.cache_write_price,
            output: model.output_price,
            unit: model.price_unit,
        },
        description: None,
        shown: None,
        picker: true,
        speeds: Box::default(),
        speed: None,
    };
    let wire = jig_protocol_engine_clients::translate::owner::frame(
        &frame,
        skein_lib::Wall::from_nanos(86_400_000_000_000),
        &[catalogue],
        link.wire(),
    )
    .expect("person's creating offer");
    let me = jig_client_protocol_link::translate::documents::frame(wire, &link).expect("client's creating offer");
    let charter = if template == 4 { 5 } else { 2 };
    let judged = jig_client::shapes::set_goal_from(
        &me,
        1,
        template,
        jig_client::shapes::GoalDraft {
            cadence: None,
            words: c::Text::new(words.into(), me.words_bytes).expect("goal words fit"),
            executor: c::Executor::Agent { charter },
            budget: 148_632,
            deadline: None,
            priority: Some(1),
            llm: None,
        },
        c::Text::new(Box::new([]), me.words_bytes).expect("empty reason fits"),
    );
    let jig_client::shapes::Judged::Create(ask) = judged else { panic!("goal offered: {judged:?}") };
    ask
}

pub(crate) fn goal_world(template: u32) -> (World, engine::Assignment, Box<[u8]>) {
    if template == 2 {
        let mut world = goal_branch::direct_method(temper_engine_domain_world::starting::unadopted(), b"implementer");
        let spend = stock_defaults().rules.maximum_run_spend;
        hello_goal_worker(&mut world, CHANNEL, WORKER_POSITION, spend, Box::new([]));
        let goal = goal_branch::assign_goal(&mut world, 92, stock_goal_ask(WORDS));
        return (world, goal, b"main".as_slice().into());
    }
    goal_world_in(template, true)
}

fn make_change(world: &mut World, goal: &engine::Assignment, call: u64, title: &str) -> (u64, engine::Assignment) {
    let input = format!(r#"{{"words":"{title}","landing":"goal"}}"#);
    let answer = mine(world, goal, call, input.as_bytes());
    let Some(engine::CallAnswer::Delegated(made)) = answer else {
        panic!("change admitted: {answer:?}; {:?}", world.call_errors)
    };
    let task = made[0].task;
    (task, producer_for(world, task))
}
fn produce(world: &mut World, task: u64, branch: &[u8], producer: &engine::Assignment, title: &[u8]) {
    push_production(world, task, branch, producer, title);
    wait_ended(world, task);
}

fn push_production(world: &mut World, task: u64, branch: &[u8], producer: &engine::Assignment, title: &[u8]) {
    push_production_raising(world, task, branch, producer, title, b"");
}

fn push_production_raising(
    world: &mut World,
    task: u64,
    branch: &[u8],
    producer: &engine::Assignment,
    title: &[u8],
    raised: &[u8],
) {
    let own = row(world, task).branch.clone();
    let tip = branch_tip(world, branch);
    assert_eq!(
        world.external(1, raw::Op::Git(raw::Git::Create { branch: own.clone(), commit: tip })),
        raw::Answer::Branch(raw::Created::Created)
    );
    let head = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", &own, title, b"implemented", 1)
        .expect("producer pushed");
    status(world, head, raw::Check::Passed);
    finish_run(
        world,
        producer,
        tasks::TaskResult::Change {
            raised: raised.into(),
            title: tasks::ChangeTitle::new(title.into()),
            connector: 1,
            kind: 2,
            resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
            words: b"Implemented.\n\n## Left:\nnone".as_slice().into(),
        },
    );
}
fn goal_runs(world: &World, goal: u64) -> usize {
    world.assigned.iter().filter(|run| run.task == goal).count()
}
pub(super) fn closer_of(world: &mut World, goal: u64) -> u64 {
    for _ in 0..STEPS {
        if let Some(closer) = live_task(world, goal).closer {
            return closer;
        }
        world.tick();
    }
    panic!("goal did not make its closer: {:?}", live_task(world, goal))
}
pub(super) fn finish_close(world: &mut World, close: u64, branch: &[u8], job: &host::JobAssignment) {
    use temper_protocol_worker_wire::v1;
    let spec = v1::JobSpec::decode(&v1::CEILINGS, &mut skein_lib::Reader::new(&job.spec)).expect("close job spec");
    assert_eq!(spec.command.as_ref(), b"repo/.temper/hooks/close");
    assert!(spec.refusal);
    assert_eq!(Some(spec.request.as_ref()), row(world, close).close.as_deref());
    for _ in 0..STEPS {
        if world.pending.is_empty() {
            break;
        }
        world.tick();
    }
    let before = world.fake.branch(b"org/repo", branch).expect("goal branch");
    push_close(world, close, branch, job);
    let own = row(world, close).branch.clone();
    let head = world.fake.branch(b"org/repo", &own).expect("scripted close branch");
    assert_ne!(head, before, "the scripted command commits its status edit");
    status(world, head, raw::Check::Passed);
}
fn begin_closing(world: &mut World, goal: u64, branch: &[u8]) -> (u64, u64) {
    let closer = closer_of(world, goal);
    let job = close_job(world);
    let tasks::Party::Task(close) = live_task(world, job.run.raw()).requester else { panic!("close change") };
    finish_close(world, close, branch, &job);
    for _ in 0..STEPS {
        if ended(world, close).is_some() {
            break;
        }
        world.tick();
    }
    assert!(ended(world, close).is_some(), "close change: {:?}", row(world, close).change.state);
    let landing = wait_landing(world, closer);
    (closer, landing)
}
pub(super) fn finish_closing(world: &mut World, goal: u64, branch: &[u8]) -> (u64, u64) {
    let steps = begin_closing(world, goal, branch);
    pass_landing(world, goal, branch);
    steps
}

fn pass_landing(world: &mut World, goal: u64, branch: &[u8]) {
    let head = world.fake.branch(b"org/repo", branch).expect("goal branch awaiting its landing");
    status(world, head, raw::Check::Passed);
    wait_ended(world, goal);
}
fn assert_report(world: &World, goal: u64, closer: u64, landing: u64, changes: &[(u64, &[u8])]) {
    assert_eq!(result_words(world, goal), result_words(world, closer));
    let output = core::str::from_utf8(result_words(world, goal)).expect("goal report UTF-8");
    assert!(output.starts_with(&format!("Goal T{goal}: Build the draft\nLanded:\n")), "{output}");
    for (task, title) in changes {
        let title = core::str::from_utf8(title).expect("change title UTF-8");
        let pull = row(world, *task).pull.expect("landed change pull");
        assert!(
            output.contains(&format!("- T{task} {title}: pull request #{pull} into temper/{goal}/g{goal}\n")),
            "{output}"
        );
    }
    let merge = match row(world, landing).change.state {
        change::State::Landed { merge, .. } | change::State::Cleared { merge } => merge,
        ref state => panic!("landing landed: {state:?}"),
    };
    let commit = forge_top::commit_text(&merge);
    let commit = core::str::from_utf8(&commit).expect("merge commit UTF-8");
    assert!(
        output.contains(&format!(
            "The landing: pull request #{}, merged into main as {commit}",
            row(world, landing).pull.expect("landing pull")
        )),
        "{output}"
    );
}

fn next_close(world: &mut World, closer: u64) -> (u64, host::JobAssignment) {
    let job = close_job(world);
    assert_eq!(job.kind, close_bound().kind);
    let tasks::Party::Task(task) = live_task(world, job.run.raw()).requester else { panic!("close task") };
    assert_eq!(live_task(world, task).requester, tasks::Party::Task(closer));
    (task, job)
}

const REPORT_DESCRIPTION: &[u8] = b"report: Two of three parts are in.";
const REPORT_WITH_LEFT: &[u8] = b"I landed the parser.\n\nLeft: the switch, not yet cut.";

fn write_goal_report(
    world: &mut World,
    run: &engine::Assignment,
    call: u64,
    body: &[u8],
    previous: Option<(u64, u32)>,
) -> (u64, u32) {
    let (name, recalled) = previous.map_or((0, None), |(name, revision)| (name, Some(revision)));
    let answer = world.scripted_call(
        run,
        call,
        engine::Tool::Note {
            entry: notes::New {
                name,
                scope: notes::Scope::Goal { project: 1, goal: run.task },
                description: REPORT_DESCRIPTION.into(),
                body: body.into(),
                references: skein_lib::List::with_capacity(1),
                author: notes::Author::Task { task: run.task, attempt: run.attempt },
            },
            recalled,
            headline: None,
            records: Box::new([]),
        },
    );
    let engine::CallAnswer::NoteWritten { name, revision, .. } = answer else { panic!("report written: {answer:?}") };
    (name, revision)
}

fn wait_report_held(world: &mut World, goal: u64) -> u64 {
    let closer = closer_of(world, goal);
    wait_held(world, closer, goal);
    closer
}

fn restart_closing_at_cut(world: &mut World) {
    for _ in 0..STEPS {
        if temper_engine_domain_world::tier_runs::restart_cut(world) {
            world.restart_same();
            return;
        }
        world.tick();
    }
    panic!("closer did not reach a durable restart cut");
}

fn restart_closing(world: &mut World) {
    restart_closing_at_cut(world);
    world.until(Until::Ready);
}

pub(super) fn park_goal(world: &mut World, run: &engine::Assignment) {
    park_goal_spent(world, run, 0);
}

fn park_goal_spent(world: &mut World, run: &engine::Assignment, spent: u64) {
    answer_parked(world, run, spent);
    world.until(Until::Ready);
}

fn answer_parked(world: &mut World, run: &engine::Assignment, spent: u64) {
    world.scripted_read_inbox(run);
    let turns = live_task(world, run.task).turn();
    let mut event =
        world.protocol.answer(CHANNEL, run.task, run.attempt, spent, tasks::End::Parked, engine::Parts::none());
    let engine::Event::Worker(engine::WorkerInput::Link {
        link: engine::Link::Up { up: host::LinkUp::Answer { answer, .. }, .. },
        ..
    }) = &mut event
    else {
        panic!("worker answer")
    };
    answer.turns = turns;
    world.send(event);
}

pub(super) fn awakened(world: &mut World, goal: u64) -> engine::Assignment {
    awakened_by(world, goal, tasks::Reasons::ESCALATION)
}

pub(super) fn awakened_by(world: &mut World, goal: u64, reason: tasks::Reasons) -> engine::Assignment {
    let run = next_goal_run(world, goal);
    assert!(live_task(world, goal).run().expect("hosted fixture").reasons.contains(reason));
    run
}

fn next_goal_run(world: &mut World, goal: u64) -> engine::Assignment {
    for _ in 0..STEPS {
        if let Some(run) = world.assigned.iter().filter(|run| run.task == goal).nth(1) {
            assert_eq!(goal_runs(world, goal), 2);
            return run.clone();
        }
        world.tick();
    }
    panic!("goal was not woken by its escalation")
}
fn release(world: &mut World, goal: &engine::Assignment, task: u64, call: u64) {
    let revision = live_task(world, task).revisions.hold;
    let answer = world.scripted_call(goal, call, engine::Tool::Release { target: task, revision, again: None });
    assert!(matches!(answer, engine::CallAnswer::Revised { .. }), "{answer:?}");
}
fn settle(world: &mut World, goal: u64) {
    world.advance_ticks(100);
    assert_eq!(goal_runs(world, goal), 2, "the escalation wakes the goal exactly once");
    assert!(ended(world, goal).is_some());
}

#[test]
fn a_closer_reports_the_goals_later_finish_after_an_escalation() {
    let (mut world, goal, branch) = goal_world(4);
    let _note = write_goal_report(&mut world, &goal, 93, REPORT_WITH_LEFT, None);
    finish_run(
        &mut world,
        &goal,
        tasks::TaskResult::Report { raised: Box::new([]), words: b"First finish.".as_slice().into() },
    );
    let closer = wait_report_held(&mut world, goal.task);
    let run = awakened(&mut world, goal.task);
    release(&mut world, &run, closer, 94);
    finish_run(&mut world, &run, tasks::TaskResult::Failure { reason: b"Second finish.".as_slice().into() });

    let (same, landing) = finish_closing(&mut world, goal.task, &branch);
    assert_eq!(same, closer);
    assert_report(&world, goal.task, closer, landing, &[]);
    let words = core::str::from_utf8(result_words(&world, goal.task)).expect("goal report UTF-8");
    assert!(words.ends_with("The goal's finish:\n  failed: Second finish.\n"), "{words}");
    assert!(!words.contains("First finish."), "{words}");
    settle(&mut world, goal.task);
    world.close();
}

struct RefusedClose {
    world: World,
    run: engine::Assignment,
    close: u64,
    at: change::CloseAt,
}

fn goal_at_close() -> (World, u64, u64, u64, host::JobAssignment, change::CloseAt) {
    let (mut world, goal, branch) = goal_world(4);
    let head = translate::commit(branch_tip(&mut world, &branch));
    let main = translate::commit(branch_tip(&mut world, b"main"));
    park_goal(&mut world, &goal);
    let closer = closer_of(&mut world, goal.task);
    let job = close_job(&mut world);
    let tasks::Party::Task(close) = live_task(&world, job.run.raw()).requester else { panic!("close change") };
    let at = change::CloseAt { branch: head, landing: main, asked: true, refused: None, outdated: None };
    (world, goal.task, closer, close, job, at)
}

fn goal_with_refused_close(failures: &[&str], more: usize, counts: Option<[u8; 32]>) -> RefusedClose {
    let (mut world, goal, _, close, job, at) = goal_at_close();
    let result = refusal_with(at.branch, counts.map(|counts| (at.landing, counts)), failures, more);
    finish_with(&mut world, &job, &result);
    wait_held(&mut world, close, goal);
    let run = awakened(&mut world, goal);
    let at = change::CloseAt { refused: Some(change::CloseRefused { counts }), ..at };
    RefusedClose { world, run, close, at }
}

fn short(commit: [u8; 32]) -> String {
    let digits = forge_top::commit_text(&commit);
    core::str::from_utf8(&digits[..12]).expect("short commit").to_owned()
}

fn refusal_words(at: change::CloseAt, failures: &[&str], more: usize) -> String {
    let branch = short(at.branch);
    let (base, counts) = match at.refused.expect("refusal fixture").counts {
        Some(counts) => (short(at.landing), short(counts)),
        None => ("no base".to_owned(), "none".to_owned()),
    };
    let names = failures.join(", ");
    let more = if more == 0 { String::new() } else { format!(" and {more} more") };
    format!(
        "the close check refused the goal's branch at {branch}, against main at {base} with counts {counts}: {names}{more}; it checks again once the goal's branch or main moves."
    )
}

#[test]
fn a_restart_keeps_a_refused_closes_hold_and_inputs() {
    let RefusedClose { mut world, run, close, at, .. } =
        goal_with_refused_close(&[CLOSE_FAILURE], 0, Some(CLOSE_COUNTS));
    park_goal(&mut world, &run);
    restart_closing(&mut world);
    wait_held(&mut world, close, run.task);
    assert_eq!(row(&world, close).close_at, Some(at));
    super::goal_closer::assert_hold_words(&world, close, &refusal_words(at, &[CLOSE_FAILURE], 0));
    world.close();
}

fn land_close_repair(
    world: &mut World,
    goal: &engine::Assignment,
    branch: &[u8],
    work: u64,
    producer: &engine::Assignment,
    first: u64,
) {
    let assigned = world.assigned.len();
    produce(world, work, branch, producer, b"Repair after close");
    // The successful change can wake the goal while the closer reads for its replacement.
    // Return the goal run's lent funds without releasing the obsolete close.
    for _ in 0..STEPS {
        if ended(world, first).is_some() {
            break;
        }
        if let Some(next) = world.assigned[assigned..].iter().find(|next| next.task == goal.task).cloned() {
            park_goal(world, &next);
            break;
        }
        world.tick();
    }
    wait_ended(world, first);
}

fn replacement_close(world: &mut World, goal: u64, closer: u64, first: u64, work: u64) -> (u64, host::JobAssignment) {
    let tasks::Phase::Ended(tasks::Ending::Cancelled { reason, .. }) =
        &ended(world, first).expect("superseded close").phase
    else {
        panic!("held close was not cancelled");
    };
    let expected = format!("superseded by the goal's new work: changes {work} landed into its branch");
    assert_eq!(reason.as_ref(), expected.as_bytes());
    let job = close_job(world);
    let tasks::Party::Task(second) = live_task(world, job.run.raw()).requester else { panic!("second close change") };
    assert_eq!(closer_row(world, closer).expect("closer row").close_changes.as_ref(), &[first, second]);
    let expected = format!("{{\"version\":1,\"goal\":{goal},\"changes\":[{{\"task\":{work},\"landed\":true}}]}}");
    assert_eq!(row(world, second).close.as_deref(), Some(expected.as_bytes()));
    (second, job)
}

fn finish_replacement_close(
    world: &mut World,
    goal: u64,
    branch: &[u8],
    closer: u64,
    second: u64,
    job: &host::JobAssignment,
) {
    finish_close(world, second, branch, job);
    wait_ended(world, second);
    let _landing = wait_landing(world, closer);
    let head = world.fake.branch(b"org/repo", branch).expect("goal branch");
    status(world, head, raw::Check::Passed);
    wait_ended(world, closer);
    acknowledge_goal_close(world, goal);
}

pub(super) fn acknowledge_goal_close(world: &mut World, goal: u64) {
    // A coordinator run still live at the report acknowledges its cancellation.
    for _ in 0..STEPS {
        if ended(world, goal).is_some() {
            break;
        }
        if let tasks::Phase::Closing(tasks::Closing { stage: tasks::Stage::Run { attempt }, .. }) =
            live_task(world, goal).phase
        {
            let event = world.protocol.answer(CHANNEL, goal, attempt, 0, tasks::End::Parked, engine::Parts::none());
            world.send(event);
            break;
        }
        world.tick();
    }
    wait_ended(world, goal);
}

pub(super) fn repair_landing(world: &mut World, branch: &[u8], landing: u64, check: raw::Check) -> (u64, u64) {
    let head = world.fake.branch(b"org/repo", branch).expect("goal branch");
    let before = world.assigned.len();
    status(world, head, raw::Check::Failed);
    let repair = reviews::next_assignment(world, before);
    assert_eq!(live_task(world, repair.task).requester, tasks::Party::Task(landing));
    let next = world.run_push_edit(&repair, branch, b"repair", b"first repair", 1);
    status(world, next, check);
    finish_run(
        world,
        &repair,
        tasks::TaskResult::Change {
            raised: Box::new([]),
            title: tasks::ChangeTitle::new(b"Repair".as_slice().into()),
            connector: 1,
            kind: 2,
            resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
            words: b"Repair pushed".as_slice().into(),
        },
    );
    (next, repair.task)
}

fn assert_funds_wait(
    world: &mut World,
    run: &engine::Assignment,
    closer: u64,
    kind: temper_engine_domain_forge_closer::Step,
) {
    for _ in 0..STEPS {
        world.tick();
        if live_task(world, closer).phase == tasks::Phase::Active(tasks::Active::Idle)
            && closer_row(world, closer).expect("stepped closer").closer.hold.is_none()
            && closer_row(world, closer).expect("stepped closer").closer.retry == Some(kind)
        {
            break;
        }
    }
    assert!(matches!(
        live_task(world, run.task).phase,
        tasks::Phase::Active(tasks::Active::Claimed { .. } | tasks::Active::Running { .. })
    ));
    assert_eq!(
        live_task(world, closer).phase,
        tasks::Phase::Active(tasks::Active::Idle),
        "funds lent to the live goal run must wait, not hold"
    );
    assert_eq!(
        closer_row(world, closer).expect("waiting closer").closer.retry,
        Some(kind),
        "closer {:?}; numbers {:?}; errors {:?}",
        closer_row(world, closer),
        live_task(world, closer).numbers,
        world.call_errors
    );
    assert_eq!(closer_row(world, closer).expect("waiting closer").closer.hold, None);
}

#[test]
fn a_released_closer_waits_for_its_funds_lent_to_the_goals_run() {
    use temper_engine_domain_forge_closer::Step;
    let (mut world, goal, branch, _) = goal_world_on_landing(4, true, SINGLE_ATTEMPT, None, None, b"main", true);
    park_goal(&mut world, &goal);
    let closer = closer_of(&mut world, goal.task);
    let job = close_job(&mut world);
    let tasks::Party::Task(close) = live_task(&world, job.run.raw()).requester else { panic!("close change") };
    finish_close(&mut world, close, &branch, &job);
    wait_ended(&mut world, close);
    let landing = wait_landing(&mut world, closer);
    super::cancel_task(&mut world, landing);
    wait_held(&mut world, closer, goal.task);
    let run = awakened(&mut world, goal.task);
    release(&mut world, &run, closer, 94);
    assert_funds_wait(&mut world, &run, closer, Step::Land);
    assert_eq!(closer_row(&world, closer).expect("waiting closer").landing_changes.len(), 1);
    park_goal(&mut world, &run);
    let left = live_task(&world, closer).numbers;
    // Only the next landing may reserve funds after this park.
    let available = left.budget - left.spent - left.spent_below;
    for _ in 0..STEPS {
        if closer_row(&world, closer).expect("closer").landing_changes.len() == 2 {
            break;
        }
        world.tick();
    }
    let next = closer_row(&world, closer).expect("closer").closer.landing.expect("next landing");
    assert_ne!(next, landing);
    assert_eq!(live_task(&world, next).authority.budget.spend, available / 2);
    world.close();
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "the same story checks admission, effects and replay through the scoped acts"
)]
fn a_short_closer_names_its_lack_and_release_uses_the_goals_new_authority() {
    let minimum = stock_defaults().rules.minimum_run_spend;
    for spend_short in [true, false] {
        let left = minimum + 1;
        let (mut world, goal, branch, full) =
            goal_world_with_authority(4, true, 3, spend_short.then_some(left * 2), (!spend_short).then_some(2));
        // The run is admitted with `left`, then spends it so the closer still has too little.
        park_goal_spent(&mut world, &goal, if spend_short { left } else { 0 });
        let closer = closer_of(&mut world, goal.task);
        wait_held(&mut world, closer, goal.task);
        let run = awakened(&mut world, goal.task);
        if spend_short {
            assert_eq!(run.run.budget, left, "the whole funds the goal's run when half is too little");
        }
        let expected = if spend_short {
            format!(
                "the goal closer cannot delegate its next change within its authority: spend: {left} left, its change's half must pass {minimum}"
            )
        } else {
            "the goal closer cannot delegate its next change within its authority: tasks: 1 left, its change needs 2"
                .into()
        };
        let tasks::Phase::Held { source: Some(source), .. } = &live_task(&world, closer).phase else {
            panic!("short hold")
        };
        let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("short words") };
        assert!(words.starts_with(expected.as_bytes()), "{}", core::str::from_utf8(words).expect("hold UTF-8"));
        assert_eq!(
            closer_row(&world, closer).expect("short closer").closer.retry,
            Some(temper_engine_domain_forge_closer::Step::Close)
        );
        let revision = live_task(&world, goal.task).revisions.spec;
        world.send(engine::Event::Party(engine::PartyInput::Act {
            act: Box::new({
                let intent = jig_domain_people::PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(1),
                    jig_domain_contract::ops::Op::Amend {
                        task: goal.task,
                        revision,
                        change: jig_domain_contract::ops::Amending::People {
                            amendment: Box::new(people::Amendment {
                                cadence: None,
                                name: None,
                                tracked: None,
                                addressed: None,
                                instructions: None,
                                spec: None,
                                wake: None,
                                dependencies: None,
                                authority: Some(full),
                                llm: None,
                                reason: b"Fund the next closing step".as_slice().into(),
                            }),
                            release: None,
                        },
                    },
                );
                jig_domain_contract::ops::Act {
                    by: jig_domain_contract::ops::Actor::Party {
                        reply: ReplyTo::new(Token::new(97)),
                        sign_in: world.signed_in.expect("owner"),
                        key: [97; 16],
                    },
                    scope: intent.scope,
                    ops: intent.ops,
                    compound: intent.compound,
                }
            }),
            carrying: None,
            models: Box::new([]),
            kinds: Box::new([]),
        }));
        world.until(Until::Ready);
        // The goal widens its delegate's terms as well as replenishing its funds.
        let mut authority = live_task(&world, closer).authority.clone();
        let funds = live_task(&world, goal.task).numbers;
        authority.budget.spend = funds.budget - funds.spent - funds.spent_below - funds.reserved;
        authority.delegation.tasks = live_task(&world, goal.task).authority.delegation.tasks;
        let revision = live_task(&world, closer).revisions.spec;
        let amendment =
            temper_engine_domain_world::fixtures::task_amendment(None, Some(authority), b"Fund the closer's change");
        let answer = world.scripted_call(
            &run,
            93,
            engine::Tool::Amend { target: closer, revision, amendment, keep_parameters: false },
        );
        assert!(matches!(answer, engine::CallAnswer::Amended { .. }), "{answer:?}");
        release(&mut world, &run, closer, 94);
        park_goal(&mut world, &run);
        for _ in 0..STEPS {
            if !world.jobs.is_empty() {
                break;
            }
            world.tick();
        }
        assert!(
            !world.jobs.is_empty(),
            "spend short {spend_short}; closer {:?}; row {:?}",
            live_task(&world, closer).phase,
            closer_row(&world, closer)
        );
        let job = close_job(&mut world);
        let tasks::Party::Task(close) = live_task(&world, job.run.raw()).requester else { panic!("close change") };
        assert_eq!(live_task(&world, close).requester, tasks::Party::Task(closer));
        finish_close(&mut world, close, &branch, &job);
        wait_ended(&mut world, close);
        wait_landing(&mut world, closer);
        let head = world.fake.branch(b"org/repo", &branch).expect("goal branch");
        status(&mut world, head, raw::Check::Passed);
        wait_ended(&mut world, goal.task);
        world.close();
    }
}
