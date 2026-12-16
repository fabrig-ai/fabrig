//! Engine story fixtures for temper/docs/design/domain/after-landing-runs.md, 2–3, and temper/docs/design/domain/after-landing.md, 5–6 and 12.
use crate::forge_routes::{Gate, StoryLimits, World};
use crate::tier_runs;
use jig_domain_tasks as tasks;
use skein_fake_forge_domain::api as raw;
use skein_lib::Duration;
use skein_lib::Token;
use temper_engine_domain as engine;
use temper_engine_domain::{Key, Record};
use temper_engine_domain_forge as forge_top;
use temper_engine_domain_forge_change::State;
use temper_engine_domain_forge_tiers::Format;
use temper_engine_forge_world as forge_world;

/// The root, store and independent forge all replay seed 71.
pub const SEED: u64 = 71;
/// Three 600-tick windows cover a 90-second workflow and its polling.
pub const RUN_TICKS: u32 = 1800;
/// The producer and landing fixture's 600 ticks, at 100 milliseconds each.
pub const LANDING_TICKS: u32 = 600;
pub const FAILURES: &[u8] = b"suite.alpha\nsuite.beta\n";
// The red's full diagnostic, two change results, and eight inbox messages.
const NEWS_MESSAGE_BYTES: u32 = 1024;
const NEWS_RESULT_BYTES: u32 = 512;
const NEWS_INBOX_BYTES: u32 = 4096;
// The change world's recipient census and four retained call answers.
const NEWS_INBOX_RECIPIENTS: u32 = 32;
const NEWS_CALL_RECORDS: u32 = 4;
// Four changes' CI topics, the goal's landing topic and its idle timer.
const GOAL_SUBSCRIPTIONS: u32 = 6;
// Result reservations and the subscription credits, with core news kept separately.
const GOAL_INBOX_MESSAGES: u32 = 16;
const GOAL_INBOX_BYTES: u32 = 8192;
// The walking fixture's one role, twice the inbox, and four extra recipients.
const GOAL_INBOX_RECIPIENTS: u32 = GOAL_INBOX_MESSAGES * 2 + 1 + 4;
// Four change calls and the timer retain their replay answers.
const GOAL_CALL_RECORDS: u32 = 5;
pub(crate) const LONG_JOB_COUNT: u32 = 16;
pub(crate) const LONG_JOB_NAME_BYTES: u32 = 256;
const GOAL_SPAN_MS: u64 = 1_200_000; // domain/after-landing-runs.md, 1: g's 20-minute span.

#[derive(Clone, Copy)]
pub struct Tier {
    pub wait: temper_engine_domain_forge_change::Wait,
    pub silent: bool,
    pub bound_ms: u64,
    pub goals: bool,
    pub long_job_names: bool,
}

impl Default for Tier {
    fn default() -> Self {
        Self {
            wait: temper_engine_domain_forge_change::Wait::Cleared,
            silent: false,
            bound_ms: 7_200_000,
            goals: false,
            long_job_names: false,
        }
    }
}

#[must_use]
pub(crate) fn checks(options: Tier) -> Box<[temper_landing_fixtures::TierCheck]> {
    let slow = temper_landing_fixtures::TierCheck {
        name: b"slow".as_slice().into(),
        workflow: b"slow.yml".as_slice().into(),
        ignored: Box::new([b"docs".as_slice().into()]),
        artifact: b"report".as_slice().into(),
        format: Format::Junit,
        follows: temper_engine_domain_forge::Follows::Landing,
        span_ms: 0,
        description: Box::default(),
    };
    if options.goals {
        let goal = temper_landing_fixtures::TierCheck {
            name: b"goal".as_slice().into(),
            workflow: b"goal.yml".as_slice().into(),
            follows: forge_top::Follows::Goals,
            span_ms: GOAL_SPAN_MS,
            ..slow.clone()
        };
        Box::new([slow, goal])
    } else {
        Box::new([slow])
    }
}

#[must_use]
pub(crate) fn workflows(tier: Option<Tier>, gates: Box<[raw::Workflow]>) -> Box<[raw::Workflow]> {
    let mut workflows = gates.into_vec();
    if let Some(tier) = tier {
        workflows.push(raw::Workflow {
            requirements: Box::new([]),
            file: b"slow.yml".as_slice().into(),
            jobs: if tier.long_job_names {
                (0..LONG_JOB_COUNT)
                    .map(|job| {
                        let mut name = vec![b'x'; skein_lib::usize_of(LONG_JOB_NAME_BYTES)];
                        name[0] = b'a' + u8::try_from(job).expect("one letter per fixture job");
                        name.into_boxed_slice()
                    })
                    .collect()
            } else {
                Box::new([b"test".as_slice().into()])
            },
            latency_min: Duration::from_secs(90),
            latency_max: Duration::from_secs(90),
            silent: if tier.silent { 1000 } else { 0 },
            passes: 1000,
            cue: Some(raw::Cue::Tests { path: b"failures".as_slice().into() }),
            fails: Box::new([]),
            flaky: Box::new([]),
            report: Some(raw::Report {
                artifact: b"report".as_slice().into(),
                format: raw::ReportFormat::Junit,
                deflate: false,
            }),
            select: Some(b"temper_tests".as_slice().into()),
        });
        if tier.goals {
            let mut goal = workflows.last().expect("slow workflow").clone();
            goal.file = b"goal.yml".as_slice().into();
            workflows.push(goal);
        }
    }
    workflows.into_boxed_slice()
}

#[must_use]
pub fn world(turn: bool, tier: Tier) -> World {
    configured(turn, tier, StoryLimits::default())
}

fn configured(turn: bool, tier: Tier, limits: StoryLimits) -> World {
    World::configured_limits(
        true,
        true,
        false,
        1000,
        Gate::default(),
        None,
        StoryLimits {
            turn,
            tier: Some(tier),
            tasks: Some(12),
            slots: limits.slots.or(limits.kinds.then_some(3)),
            spec_bytes: Some(if turn { 16_384 } else { 4_096 }),
            // A whole forge read can carry all 16 jobs; the task spec is still 4096 bytes.
            forge_answer_bytes: limits.forge_answer_bytes.or(tier.long_job_names.then_some(8192)),
            forge_rows: limits.forge_rows.or(tier.long_job_names.then_some(LONG_JOB_COUNT)),
            ..limits
        },
    )
}

/// Room for the red's header, test ids, run URL and log, and both change results.
#[must_use]
pub fn news_world() -> World {
    news_world_with(Tier::default(), false, crate::starting::MAIN_GOAL, None)
}

/// The news world with a second tier following goal branches every 20 minutes.
#[must_use]
pub fn goal_world() -> World {
    goal_world_with_slots(None)
}

/// The goal-tier world with room for several hosted goal attempts.
#[must_use]
pub fn goal_world_with_slots(slots: Option<u32>) -> World {
    news_world_with(
        Tier { goals: true, wait: temper_engine_domain_forge_change::Wait::Landed, ..Tier::default() },
        false,
        &[],
        slots,
    )
}

/// Red findings exercise project triager settings through the root's settings entrance.
#[must_use]
pub fn findings_world() -> World {
    findings_world_for_milestones(Tier::default())
}

#[must_use]
pub fn findings_world_with(tier: Tier) -> World {
    news_world_with(tier, true, &[], None)
}

/// A finding world in which gathered goals land each change directly on main.
#[must_use]
pub fn findings_world_for_milestones(tier: Tier) -> World {
    news_world_with(tier, true, BASE_MILESTONE, None)
}

// Keep milestone ancestry but judge the goal's changes on main.
const BASE_MILESTONE: &[(&[u8], &[u8])] = &[
    (b".temper/ways.toml", b"offer = ['milestone']\n"),
    crate::starting::MAIN_GOAL[1],
    crate::starting::MAIN_GOAL[2],
    (
        b".temper/ways/milestone.toml",
        br"headline = 'Milestone'
start = 'milestone'
[tasks.milestone]
executor = 'gathering'
gathers = 'goal'
[tasks.goal]
executor = { agent = 'goal' }
tracked = true
delegates = { change = {} }
[tasks.change]
executor = 'change'
into = 'base'
producer = 'build'
gates = []
[tasks.build]
executor = { agent = 'build' }
contract = 'change'
",
    ),
];

fn news_world_with(
    options: Tier,
    kinds: bool,
    goal_files: &'static [(&'static [u8], &'static [u8])],
    slots: Option<u32>,
) -> World {
    let mut limits = StoryLimits {
        kinds,
        slots,
        message_bytes: Some(NEWS_MESSAGE_BYTES),
        message_result_bytes: Some(NEWS_RESULT_BYTES),
        message_inbox_bytes: Some(NEWS_INBOX_BYTES),
        inbox_recipients: Some(NEWS_INBOX_RECIPIENTS),
        call_records: Some(NEWS_CALL_RECORDS),
        scripted_ways: true,
        goal_closer: options.goals || kinds,
        goal_files,
        close_kind: options.goals.then_some(true),
        ..StoryLimits::default()
    };
    if options.goals {
        limits.subscriptions = Some(GOAL_SUBSCRIPTIONS);
        limits.inbox_messages = Some(GOAL_INBOX_MESSAGES);
        let close_bytes = temper_engine_service_vocabulary::limits::CLOSE_RESULT_BYTES;
        limits.goal_report_words = Some(NEWS_RESULT_BYTES);
        limits.message_result_bytes = Some(close_bytes.max(NEWS_RESULT_BYTES));
        limits.message_inbox_bytes = Some(GOAL_INBOX_BYTES + GOAL_INBOX_MESSAGES * close_bytes);
        limits.inbox_recipients = Some(GOAL_INBOX_RECIPIENTS);
        limits.call_records = Some(GOAL_CALL_RECORDS);
    }
    configured(false, options, limits)
}

/// A tracked goal, following the variant the world offers: into main or on its own branch.
pub fn goal(world: &mut World, key: u8) -> engine::Assignment {
    let mut call = crate::starting::goal_call(
        b"goal",
        1,
        b"Repair a red after landing",
        jig_test_profile::fixtures::Goal { budget: 400, priority: 0, deadline: None },
    );
    call.values.budget = Some(tasks::TemplateBudget::AsAllowed { cap: Some(400) });
    crate::walking::goal_from(world, key, call)
}

/// Red news alone, apart from ordinary landing news in the same inbox.
#[must_use]
pub fn red_news(world: &World, goal: u64) -> Vec<&tasks::Word> {
    let Some(engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))) =
        world.store.rows.get(&engine::Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(goal))))
    else {
        panic!("live goal")
    };
    row.inbox
        .iter()
        .filter(|word| {
            matches!(word.kind, tasks::MessageKind::News { .. }) && word.words.starts_with(b"Red after landing:")
        })
        .collect()
}

/// The independent forge's dispatched slow runs, oldest first.
#[must_use]
pub fn runs(world: &World) -> Vec<raw::Run> {
    workflow_runs(world, b"slow.yml")
}

/// Dispatched runs of one fixture workflow, oldest first.
#[must_use]
pub fn workflow_runs(world: &World, workflow: &[u8]) -> Vec<raw::Run> {
    let mut runs = Vec::new();
    for page in 1..=world.fake_env.limits.limits.workflow_runs + 1 {
        let raw::Answer::Runs(part) = world
            .fake
            .inspect(
                &world.fake_env.limits,
                b"org/repo",
                &raw::Read::Runs { workflow: Some(workflow.into()), commit: None, number: None, page, limit: 100 },
            )
            .expect("forge runs")
        else {
            panic!("forge runs")
        };
        if part.is_empty() {
            runs.sort_by_key(|run: &raw::Run| run.number);
            return runs;
        }
        runs.extend(part.into_vec().into_iter().filter(|run| run.event == raw::RunEvent::Dispatch));
    }
    panic!("forge run pages exceed their bound")
}

#[must_use]
pub fn run_url(run: &raw::Run) -> String {
    format!("http://forge/org/repo/actions/runs/{}", run.number)
}

/// Failed jobs' failing-step logs, the same ends the forge serves for a job read.
#[must_use]
pub fn job_logs(world: &World, run: &raw::Run) -> Vec<temper_engine_domain_forge::JobLog> {
    let raw::Answer::Jobs(jobs) =
        world.fake.inspect(&world.fake_env.limits, b"org/repo", &raw::Read::Jobs { run: run.id }).expect("run jobs")
    else {
        panic!("run jobs")
    };
    jobs.into_vec()
        .into_iter()
        .filter(|job| job.conclusion == Some(raw::Conclusion::Failure))
        .map(|job| {
            let step = job.steps.iter().find(|step| step.status == raw::StepStatus::Failure).expect("failed step");
            temper_engine_domain_forge::JobLog { name: job.name, end: Some(step.log.clone()) }
        })
        .collect()
}

/// Complete the typed run read with the fake's jobs, as the forge protocol does
/// (skein/docs/design/forge/forgejo-operations.md, 1). The root world's generic projection carries
/// the run alone; the forge world's projection uses the same `run_jobs` builder.
pub fn tick(world: &mut World) {
    try_tick(world).unwrap_or_else(|finding| panic!("{finding}"));
}

/// The same tier-job projection, returning a workload's first finding.
pub fn try_tick(world: &mut World) -> Result<(), String> {
    for event in &mut world.events {
        if let engine::Event::Forge(event) = event
            && let temper_engine_domain_forge::Event::Client(skein_forge_client::Event::Answered {
                result: Ok(skein_forge::api::Answer::Run(run)),
                ..
            }) = event.as_mut()
        {
            let raw::Answer::Jobs(jobs) = world
                .fake
                .inspect(&world.fake_env.limits, b"org/repo", &raw::Read::Jobs { run: run.id })
                .expect("run jobs")
            else {
                panic!("jobs answer")
            };
            run.jobs = temper_engine_forge_world::translate::run_jobs(jobs);
        }
    }
    world.try_tick()
}

#[must_use]
pub fn task(world: &World, number: u64) -> &tasks::TaskRecord {
    // Live sorts before Ended in the durable key order, including at a restart cut.
    for key in [tasks::Key::Live(number), tasks::Key::Ended(number)] {
        if let Some(Record::Core(jig_domain_core::Record::Tasks(
            tasks::Stored::Live(row) | tasks::Stored::Ended(row),
        ))) = world.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(key)))
        {
            return row;
        }
    }
    panic!("story task")
}

#[must_use]
pub fn change(world: &World, number: u64) -> forge_top::ChangeRow {
    world.store.change(number).expect("durable change")
}

/// Poll only the changing state, without joining and cloning the change's cold fields.
#[must_use]
pub fn change_state(world: &World, number: u64) -> &State {
    &world.store.change_hot(number).expect("durable change").change.state
}

#[must_use]
pub fn tier(world: &World) -> &forge_top::TierRow {
    named_tier(world, b"slow")
}

#[must_use]
pub fn named_tier<'a>(world: &'a World, name: &[u8]) -> &'a forge_top::TierRow {
    find_tier(world, name).unwrap_or_else(|| panic!("tier {:?}", std::str::from_utf8(name)))
}

fn find_tier<'a>(world: &'a World, name: &[u8]) -> Option<&'a forge_top::TierRow> {
    let Record::Forge { row } =
        world.store.rows.get(&Key::Forge(forge_top::Key::Tier { repository: forge_world::REPO, tier: name.into() }))?
    else {
        panic!("forge row")
    };
    let forge_top::Stored::Tier(row) = row.as_ref() else { panic!("tier row") };
    Some(row)
}

pub fn until(world: &mut World, ticks: u32, description: &str, met: impl Fn(&World) -> bool) {
    until_with_peer(world, ticks, description, |_| {}, met);
}

pub fn until_with_peer(
    world: &mut World,
    ticks: u32,
    description: &str,
    mut peer: impl FnMut(&mut World),
    met: impl Fn(&World) -> bool,
) {
    for _ in 0..ticks {
        if met(world) {
            return;
        }
        tier_runs::tick(world);
        peer(world);
    }
    assert!(
        met(world),
        "{description}: seed={SEED}, time={:?}, tier={:?}, changes={:?}, tasks={:?}",
        world.env.now,
        find_tier(world, b"slow"),
        world
            .store
            .rows
            .values()
            .filter_map(|row| match row {
                Record::Forge { row } => match row.as_ref() {
                    forge_top::Stored::ChangeHot(row) => Some((row.task, &row.change.state)),
                    _ => None,
                },
                Record::Core(_) => None,
            })
            .collect::<Vec<_>>(),
        world
            .store
            .rows
            .values()
            .filter_map(|row| match row {
                Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row))) =>
                    Some((row.number, &row.phase)),
                _ => None,
            })
            .collect::<Vec<_>>()
    );
}

pub fn produce_delegated(
    world: &mut World,
    answer: engine::CallAnswer,
    base: &[u8],
    path: &[u8],
    content: &[u8],
) -> u64 {
    produce_delegated_with_peer(world, answer, base, path, content, |_, _| {})
}

/// The same bounded landing with a scripted independent peer.
pub fn produce_delegated_with_peer(
    world: &mut World,
    answer: engine::CallAnswer,
    base: &[u8],
    path: &[u8],
    content: &[u8],
    mut peer: impl FnMut(&mut World, u64),
) -> u64 {
    let engine::CallAnswer::Delegated(made) = answer else { panic!("change delegated") };
    let number = made[0].task;
    until(world, LANDING_TICKS, "producer assigned", |world| {
        world.assigned.iter().any(|run| task(world, run.task).requester == tasks::Party::Task(number))
    });
    let producer = world
        .assigned
        .iter()
        .find(|run| task(world, run.task).requester == tasks::Party::Task(number))
        .expect("producer")
        .clone();
    let branch = producer.workspace.repositories[0].push.clone().expect("producer branch");
    let raw::Answer::Commit(base) = world.external(1, raw::Op::Read(raw::Read::Branch { branch: base.into() })) else {
        panic!("landing branch tip")
    };
    let head = world.worker_commit(base, path, content);
    world.run_push(&producer, &branch, head, 1);
    let event = world.protocol.answer(
        Token::new(7),
        producer.task,
        producer.attempt,
        5,
        tasks::End::Finished {
            result: tasks::TaskResult::Change {
                raised: Box::new([]),
                title: tasks::ChangeTitle::new(b"Small fix".as_slice().into()),
                connector: 0,
                kind: 2,
                resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
                words: b"pushed".as_slice().into(),
            },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    world.send(event);
    until_with_peer(
        world,
        LANDING_TICKS,
        "change landed and verifying",
        |world| peer(world, number),
        |world| matches!(change_state(world, number), State::Landed { .. }),
    );
    number
}

#[must_use]
pub fn merge(world: &World, number: u64) -> skein_forge::api::Commit {
    match change(world, number).change.state {
        State::Landed { merge, .. }
        | State::Red { merge, .. }
        | State::Cleared { merge }
        | State::Uncleared { merge } => merge,
        ref state => panic!("change landed: {state:?}"),
    }
}

/// Settle the verdict's writes and observe the forge changes they made before a cold oracle.
pub fn posted(world: &mut World) {
    until(world, LANDING_TICKS, "verdict posts observed", |world| {
        for record in world.store.rows.values() {
            let Record::Forge { row } = record else { continue };
            match row.as_ref() {
                forge_top::Stored::Tier(tier) if tier.posting.as_ref().is_some_and(|posting| posting.part == 0) => {
                    return false;
                }
                forge_top::Stored::Client(skein_forge_client::Stored::Live(live))
                    if live.watch.resource.repository == forge_world::REPO =>
                {
                    if let Some(item) = &live.cached.item {
                        let Ok(raw::Answer::Item { item: current, .. }) = world.fake.inspect(
                            &world.fake_env.limits,
                            b"org/repo",
                            &raw::Read::Item { number: item.number, after: 0, since: None },
                        ) else {
                            continue;
                        };
                        if item.updated != current.updated {
                            return false;
                        }
                    }
                }
                _ => {}
            }
        }
        restart_cut(world)
    });
}

#[must_use]
pub fn restart_cut(world: &World) -> bool {
    world.store.pending.is_empty() && world.pending.is_empty()
}
