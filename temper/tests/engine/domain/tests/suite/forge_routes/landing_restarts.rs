//! Root restarts retain worker preparation, proof and the turn, and reload batch size
//! (temper/docs/design/domain/landing.md, 4.1, and temper/docs/design/domain/landing-prepare.md, 1, and temper/docs/design/domain/landing-turn.md, 1–2, and temper/docs/design/domain/landing.md, 15–16;
//! temper/docs/design/domain/landing-preparing.md, 4–7).
use super::super::{goal_branch, goal_landing};
use super::*;
use temper_engine_domain_forge_change as change;
use temper_engine_domain_forge_landing as landing;
use temper_engine_domain_world::tier_runs::Tier;
use temper_protocol_worker_wire::v1::Record as WorkerRecord;

const SLOTS: u32 = 9;

fn worker_hello(world: &World) -> engine::Event {
    let mut event = hello_prepare(SLOTS);
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello, .. }, .. }) = &mut event
    else {
        panic!("hello")
    };
    hello.bounds.message_bytes = world.env.limits.tasks.message_bytes;
    event
}

fn turn_world() -> World {
    turn_world_with_gate_latency(None)
}

fn turn_world_with_gate_latency(landing_gate_latency: Option<Duration>) -> World {
    turn_world_configured(Gate::default(), landing_gate_latency)
}

pub(super) fn turn_world_configured(gate: Gate, landing_gate_latency: Option<Duration>) -> World {
    turn_world_with_settings(gate, landing_gate_latency, None, false)
}

const GOAL_AND_LATCH: &[(&[u8], &[u8])] = &[
    (b".temper/ways.toml", b"offer = ['goal', 'latch']\n"),
    temper_engine_domain_world::starting::MAIN_GOAL[1],
    temper_engine_domain_world::starting::MAIN_GOAL[2],
    temper_engine_domain_world::starting::MAIN_GOAL[3],
    (
        b".temper/ways/latch.toml",
        br"headline = 'Latch'
start = 'report'
[tasks.report]
executor = { agent = 'goal' }
",
    ),
];

pub(super) fn goal_turn_world(gate: Gate) -> World {
    turn_world_with_settings(gate, None, None, true)
}

fn turn_world_with_settings(
    gate: Gate,
    landing_gate_latency: Option<Duration>,
    tier: Option<Tier>,
    goals: bool,
) -> World {
    let mut world = World::configured_limits(
        true,
        true,
        false,
        1000,
        gate,
        None,
        StoryLimits {
            scripted_ways: goals,
            goal_files: if goals { GOAL_AND_LATCH } else { &[] },
            turn: true,
            landing_gate_latency,
            tier,
            // The provider and store admit four; the initial project's policy below admits one.
            batch: Some(4),
            landing_members: Some(4),
            slots: Some(SLOTS),
            tasks: Some(16),
            authority_batch: Some(4),
            spec_bytes: Some(2048),
            result_bytes: Some(1024),
            inbox_messages: Some(8),
            ..StoryLimits::default()
        },
    )
    .with_landing_batch(1)
    .with_forge_holds(16);
    if gate.agent {
        world.env.limits.brief.budgets.task = 512;
    }
    let mut client = world.env.limits.forge.client;
    client.pending = 8;
    world = world.with_forge_client(client);
    world.adopt();
    world.send(worker_hello(&world));
    world.manual_prepare_jobs();
    world
}

pub(in crate::forge_routes) fn tick(world: &mut World) {
    // Decisions take no simulated time; idle waits advance to the next peer or root timer.
    let interval = world.tick_interval;
    world.tick_interval = Duration::ZERO;
    if world.events.is_empty() && world.store.pending.is_empty() {
        let next = if world.pending.is_empty() {
            world.root.quiescent().then(|| world.root.next_deadline(&world.env)).flatten()
        } else {
            world.fake.next_deadline()
        };
        if let Some(next) = next {
            world.advance_to(world.env.now.max(next));
        }
    }
    world.prepare_tick();
    world.tick_interval = interval;
}

fn restart(world: &mut World) {
    world.drain_cut();
    world.restart_same();
    world.send(worker_hello(world));
}

pub(super) fn pushed_change(world: &mut World, owner: &engine::Assignment, call: u64) -> (u64, engine::Assignment) {
    let (change, producer) = make_change(world, owner, call, b"org/repo");
    let branch = producer.workspace.repositories[0].push.as_ref().expect("producer branch").clone();
    let base = world.fake.branch(b"org/repo", b"main").expect("main");
    // Distinct paths stack without conflicts and keep successive landings' keys different.
    let commit = world.worker_commit(base, format!("fix-{call}").as_bytes(), b"fixed");
    world.run_push(&producer, &branch, commit, 1);
    (change, producer)
}

#[test]
fn a_restart_between_a_shared_release_and_its_steps_keeps_one_cohort() {
    let (mut world, members @ [a, b], latch) = super::gating_pair();
    world.drain_cut();
    world.held_reads = Some(Vec::new());
    world.hold_read_for = Some(b);
    goal_landing::finish_run(
        &mut world,
        &latch,
        tasks::TaskResult::Report { words: b"Release both".as_slice().into() },
    );
    for _ in 0..PAIR_TICKS {
        world.tick();
        if members.iter().all(|task| world.store.change(*task).expect("stored member").settling) {
            break;
        }
    }
    for task in members {
        let row = world.store.change(task).expect("stored member");
        assert!(
            row.settling,
            "release stored before the step of {task}: {:?}; latch: {:?}",
            row.change.state,
            task_row(&world, latch.task).map(|row| &row.phase)
        );
    }
    assert!(landing_rows(&world).is_empty(), "no landing before the restart");
    // The store has committed the marks; abandon any reads of the old root.
    world.crash_restart(71);
    world.send(hello_prepare(4));
    for _ in 0..PAIR_TICKS {
        tick(&mut world);
        if matches!(
            world.root.forge().change(a).map(|row| &row.change.state),
            Some(temper_engine_domain_forge_change::State::Ready { .. })
        ) && world.held_reads.as_ref().is_some_and(|reads| !reads.is_empty())
        {
            break;
        }
    }
    let first = world.root.forge().change(a).expect("restored first member");
    assert!(matches!(first.change.state, temper_engine_domain_forge_change::State::Ready { .. }));
    assert!(!first.settling, "the first member stepped");
    assert!(world.root.forge().change(b).expect("restored second member").settling, "restart kept the mark");
    assert!(landing_rows(&world).is_empty(), "ready member cannot form without the second decision");
    world.hold_read_for = None;
    for call in world.held_reads.take().expect("held reads from the new process") {
        world.out.push(call);
    }
    world.collect();
    for _ in 0..PAIR_TICKS {
        tick(&mut world);
        if !landing_rows(&world).is_empty() {
            break;
        }
    }
    let rows = landing_rows(&world);
    let [row] = rows.as_slice() else {
        panic!("one landing, got {rows:?}; second member: {:?}", world.root.forge().change(b));
    };
    assert_eq!(row.landing.members.iter().map(|member| member.change).collect::<Vec<_>>(), members);
}

fn assert_unheld(world: &World) {
    for row in landing_rows(world) {
        assert!(!matches!(row.landing.phase, forge_top::LandingPhase::Held { .. }), "{row:?}");
        for task in std::iter::once(row.landing.task).chain(row.landing.members.iter().map(|member| member.change)) {
            let kept = task_row(world, task);
            if kept.is_none() && task == row.landing.task && row.landing.phase == landing::Phase::Cancelled {
                continue; // A cancelled row can outlive its task.
            }
            let task = kept.expect("task");
            assert!(!matches!(task.phase, tasks::Phase::Held { .. }), "task {}: {:?}", task.number, task.phase);
        }
    }
}

pub(super) fn await_prepare(world: &mut World) -> u64 {
    for _ in 0..PAIR_TICKS {
        tick(world);
        assert_unheld(world);
        if !world.jobs.is_empty() {
            break;
        }
    }
    assert_eq!(world.jobs.len(), 1, "one worker prepare");
    let job = &world.jobs[0];
    assert_eq!(job.kind, jig_domain_link::JobKind(1));
    let landing = job.workspace.expect("prepare workspace").workstream;
    assert!(world.job_workspaces.contains_key(&job.run.raw()), "worker has the workspace");
    let row = landing_rows(world).into_iter().find(|row| row.landing.task == landing).expect("landing");
    assert_eq!(row.landing.phase, forge_top::LandingPhase::Preparing);
    landing
}

pub(super) fn answer_prepare(world: &mut World) {
    // The world's worker stacks from the assigned workspace and answers through answer_job.
    world.automatic_prepare_jobs();
    tick(world);
    world.manual_prepare_jobs();
    assert!(world.jobs.is_empty(), "worker answered the assigned prepare");
}

pub(super) fn await_landed(world: &mut World, landing: u64) {
    for _ in 0..PAIR_TICKS {
        tick(world);
        assert_unheld(world);
        assert!(world.jobs.is_empty(), "no second prepare job");
        let row = landing_rows(world).into_iter().find(|row| row.landing.task == landing).expect("landing");
        if ended(world, landing) && row.landing.members.iter().all(|member| ended(world, member.change)) {
            return;
        }
    }
    let row = landing_rows(world).into_iter().find(|row| row.landing.task == landing).expect("landing");
    panic!(
        "landing {landing} did not finish at {:?}: {:?}; members {:?}",
        world.env.wall,
        row.landing.phase,
        row.landing
            .members
            .iter()
            .map(|member| (member.change, member.landed.is_some(), member.told, ended(world, member.change)))
            .collect::<Vec<_>>()
    );
}

fn assert_first_round_landed(world: &World, landing: u64, changes: &[u64]) {
    assert_landed(world, landing, changes, 1, 1);
}

fn assert_landed(world: &World, landing: u64, changes: &[u64], round: u16, prepares: usize) {
    let row = landing_rows(world).into_iter().find(|row| row.landing.task == landing).expect("landing");
    assert_eq!(row.landing.phase, forge_top::LandingPhase::Landed);
    assert_eq!(row.landing.preparation, round);
    assert_eq!(row.landing.members.iter().map(|member| member.change).collect::<Vec<_>>(), changes);
    for member in &row.landing.members {
        assert!(member.landed.is_some() && member.told);
        assert_eq!(member.left, None);
        assert!(ended(world, member.change));
        let change = goal_landing::row(world, member.change);
        assert_eq!(change.change.repairs, 0);
        assert!(matches!(change.change.state, temper_engine_domain_forge_change::State::Landed { .. }));
    }
    assert_eq!(
        world
            .job_workspaces
            .values()
            .filter(|workspace| workspace.repositories.iter().any(|item| item.prefixes.iter().any(|branch| row
                .landing
                .members
                .iter()
                .any(|member| member.branch == *branch))))
            .count(),
        prepares,
        "prepare children assigned to the landing"
    );
    let top = row.landing.members.last().expect("top");
    assert_eq!(world.fake.branch(b"org/repo", b"main"), fake::commit_count(&top.landed.expect("top landed")));
    assert_eq!(
        world
            .writes
            .iter()
            .filter(|write| matches!(write, api::Write::Dispatch { branch, .. } if *branch == top.branch))
            .count(),
        1,
        "one dispatch at the top"
    );
    assert_eq!(
        world.writes.iter().filter(|write| matches!(write, api::Write::Merge { number, how: api::MergeHow::FastForwardOnly, .. } if Some(*number) == row.landing.round.pull)).count(),
        1,
        "one fast-forward"
    );
}

// Expiring the worker's git identity fences its claim, not the atomic admission.
pub(crate) fn marked_prepare() -> (World, u64, u64) {
    let mut world = turn_world();
    let intent = adoption_chat(&world);
    let project = intent.project();
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(mut batch) }) =
        intent.ops.into_boxed().into_iter().next()
    else {
        panic!("chat")
    };
    batch[0].budget = people::Budget::AsAllowed { cap: Some(250) };
    let chat = assigned_chat(
        &mut world,
        92,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) },
        ),
    );
    let (change, producer) = pushed_change(&mut world, &chat, 95);
    world.send(engine::Event::Credential { number: 1, generation: 2, valid: Duration::ZERO });
    finish_producer(&mut world, &producer, forge_world::REPO);
    for _ in 0..PAIR_TICKS {
        tick(&mut world);
        if let Some(row) = landing_rows(&world).into_iter().find(|row| {
            row.landing.phase == forge_top::LandingPhase::Preparing
                && row.landing.members.iter().all(|member| member.asked == Some(1))
        }) {
            let landing = row.landing.task;
            assert_eq!(row.landing.preparation, 1);
            assert!(row.job.is_none(), "job history starts at the first claim");
            let children = prepare_children(&world, landing);
            assert_eq!(children.len(), 1, "marks and child stored together");
            assert_eq!(task_row(&world, landing).expect("landing task").delegates.as_ref(), children);
            let child = task_row(&world, children[0]).expect("prepare child");
            assert!(
                child.open_attempt().is_none_or(|attempt| attempt.claimed.is_none()),
                "no claim: {:?}",
                child.open_attempt()
            );
            assert!(world.jobs.is_empty(), "no prepare assigned");
            // The mark and child above are durable. Drain the remaining
            // terminals without making the child's credential usable.
            world.drain_cut();
            assert!(world.jobs.is_empty(), "the credential still fences assignment");
            assert!(world.store.pending.is_empty(), "marks committed");
            assert!(world.pending.is_empty(), "no outstanding forge submissions at the cut");
            return (world, change, landing);
        }
    }
    panic!("prepare marks not saved");
}

fn prepare_children(world: &World, landing: u64) -> Vec<u64> {
    // Include ended children: a replacement must not hide the earlier admission.
    let mut children: Vec<_> = world
        .store
        .rows
        .values()
        .filter_map(|record| match record {
            Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row) | tasks::Stored::Ended(row)))
                if row.requester == tasks::Party::Task(landing)
                    && matches!(row.executor(), tasks::Executor::Job { .. }) =>
            {
                Some(row.number)
            }
            _ => None,
        })
        .collect();
    children.sort_unstable();
    children
}

fn assert_prepare_history(world: &World, change: u64, landing: u64, expected: &[(u64, u64)]) {
    use forge_top::history as h;
    let jobs: Vec<_> = world
        .store
        .rows
        .values()
        .filter_map(|record| match record {
            Record::Forge { row } => match row.as_ref() {
                forge_top::Stored::HistoryEvent(event)
                    if event.change == change && matches!(event.what, h::What::Job { job: h::Job::Prepare, .. }) =>
                {
                    Some(event)
                }
                _ => None,
            },
            Record::Core(_) => None,
        })
        .collect();
    assert_eq!(jobs.len(), expected.len());
    for (event, (child, attempt)) in jobs.iter().zip(expected) {
        assert_eq!(event.what, h::What::Job { job: h::Job::Prepare, task: *child });
        assert_eq!(u64::from(event.attempt), *attempt);
        assert_eq!(event.operation, *child);
        assert_eq!(event.landing.map(|within| (within.task, within.round)), Some((landing, 1)));
        let attempts: Vec<_> =
            expected.iter().filter_map(|(task, attempt)| (*task == *child).then_some(*attempt)).collect();
        assert_eq!(claimed_attempts(world, *child), attempts);
        assert!(matches!(task_row(world, *child).expect("settled prepare child").phase, tasks::Phase::Ended(_)));
    }
    assert_unheld(world);
    assert!(!world.store.rows.values().any(|record| matches!(record,
        Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row) | tasks::Stored::Ended(row)))
            if matches!(row.executor(), tasks::Executor::Person(_)) || !row.questions.is_empty()
                || row.inbox.iter().any(|word| matches!(word.kind, tasks::MessageKind::Question)))));
}

#[test]
fn a_restart_after_prepare_admission_claims_that_child_once() {
    let (mut world, change, landing) = marked_prepare();
    let children = prepare_children(&world, landing);
    restart(&mut world);
    assert_eq!(await_prepare(&mut world), landing);
    let job = (world.jobs[0].run.raw(), world.jobs[0].attempt.raw());
    assert_eq!(job.0, children[0]);
    assert_prepare_record(&world, landing, job);
    assert_eq!(claimed_attempts(&world, job.0), [job.1]);
    answer_prepare(&mut world);
    await_landed(&mut world, landing);
    assert_first_round_landed(&world, landing, &[change]);
    assert_eq!(prepare_children(&world, landing), children);
    assert_prepare_history(&world, change, landing, &[job]);
    world.close();
}

fn assert_prepare_record(world: &World, landing: u64, job: (u64, u64)) {
    let row = landing_rows(world).into_iter().find(|row| row.landing.task == landing).expect("landing");
    assert_eq!(row.landing.phase, forge_top::LandingPhase::Preparing);
    assert_eq!(row.landing.members[0].asked, Some(1));
    let kept = row.job.as_ref().expect("claimed prepare");
    assert_eq!((kept.step.task, u64::from(kept.step.attempt)), job);
    assert_eq!(kept.round, 1);
    assert_eq!(kept.members.as_ref(), [0]);
}

fn claimed_attempts(world: &World, child: u64) -> Vec<u64> {
    let mut attempts: Vec<_> = world
        .store
        .rows
        .values()
        .filter_map(|record| match record {
            Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Attempt(row)))
                if row.task == child && row.claimed.is_some() =>
            {
                Some(row.attempt)
            }
            _ => None,
        })
        .collect();
    if let Some(attempt) = &task_row(world, child).expect("child").open_attempt()
        && attempt.claimed.is_some()
    {
        attempts.push(attempt.attempt);
    }
    attempts.sort_unstable();
    attempts.dedup();
    attempts
}

pub(crate) fn start_prepare(world: &mut World, landing: u64) -> (u64, u64) {
    world.send(engine::Event::Credential { number: 1, generation: 3, valid: Duration::from_secs(3600) });
    assert_eq!(await_prepare(world), landing);
    let job = (world.jobs[0].run.raw(), world.jobs[0].attempt.raw());
    assert_prepare_record(world, landing, job);
    assert_eq!(prepare_children(world, landing), [job.0]);
    assert_eq!(claimed_attempts(world, job.0), [job.1]);
    job
}

fn member_branch(world: &World, landing: u64) -> Box<[u8]> {
    landing_rows(world).into_iter().find(|row| row.landing.task == landing).expect("landing").landing.members[0]
        .branch
        .clone()
}

#[test]
fn a_lost_prepare_worker_retries_the_same_child_after_its_writers_settle() {
    lost_prepare(false);
}

#[test]
fn a_lost_prepare_worker_retries_the_same_child_across_restart() {
    lost_prepare(true);
}

#[expect(
    clippy::too_many_lines,
    reason = "one recovery couples loss, a restart cut, writer settlement and the retained prefix"
)]
fn lost_prepare(reboot: bool) {
    let (mut world, change, landing) = marked_prepare();
    let first = start_prepare(&mut world, landing);
    let branch = member_branch(&world, landing);
    let writer = tasks::Writer::Run { task: first.0, attempt: first.1 };
    assert_eq!(goal_branch::writer(&world, &branch), Some(writer));
    let _report = world.push_prepare();
    let prefix = world.fake.branch(b"org/repo", &branch).expect("lost worker's prefix");
    world.jobs.clear();
    world.forge_reads = Some(Vec::new());
    let mut held = Vec::new();
    world.send(protocol::lost(Token::new(7)));
    world.advance_to(world.env.now.saturating_add(world.env.limits.fleet.grace).saturating_add(Duration::from_secs(1)));
    for _ in 0..PAIR_TICKS {
        held.extend(take_member_answers(&mut world, &branch));
        world.tick();
        assert_unheld(&world);
        assert!(world.jobs.is_empty(), "no prepare while its writer awaits a read");
        assert_eq!(prepare_children(&world, landing), [first.0]);
        assert_eq!(claimed_attempts(&world, first.0), [first.1]);
        if !held.is_empty()
            && world.store.rows.values().any(|record| {
                matches!(record,
                Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Attempt(row)))
                    if row.task == first.0 && row.attempt == first.1 && row.ended.is_some())
            })
        {
            break;
        }
    }
    assert!(!held.is_empty(), "loss asks a fresh read of the member's branch");
    assert_eq!(goal_branch::writer(&world, &branch), Some(writer), "loss retains the slot until read-back");
    let ended = world
        .store
        .rows
        .values()
        .find_map(|record| match record {
            Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Attempt(row)))
                if row.task == first.0 && row.attempt == first.1 =>
            {
                Some(row)
            }
            _ => None,
        })
        .expect("first attempt ended");
    let ended_at = ended.ended.expect("first ended before second claim");
    assert!(
        matches!(ended.end, Some(tasks::EndKind::Failed { class: tasks::Class::Lost, .. })),
        "worker lost past fleet grace"
    );
    if reboot {
        for _ in 0..PAIR_TICKS {
            if world.events.is_empty() && world.store.pending.is_empty() && world.pending.is_empty() {
                break;
            }
            held.extend(take_member_answers(&mut world, &branch));
            world.tick_without_resume();
        }
        assert_eq!(claimed_attempts(&world, first.0), [first.1], "retry claims only after restart");
        world.restart_same();
        // Answers withheld from the stopped process do not answer startup's fresh reads.
        held.clear();
        world.forge_reads = Some(Vec::new());
        world.events.retain(|event| {
            !matches!(event, engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { .. }, .. }))
        });
    }
    let mut hello = worker_hello(&world);
    if let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello, .. }, .. }) = &mut hello
    {
        hello.hosting = world
            .assigned
            .iter()
            .filter(|run| {
                matches!(task_row(&world, run.task).expect("assigned task").phase,
            tasks::Phase::Active(tasks::Active::Running { attempt }) if attempt == run.attempt)
            })
            .map(|run| protocol::hosting(run.task, run.attempt, jig_domain_link::Phase::Active))
            .collect();
    }
    world.send(hello);
    // Past the lost retry's backoff, a read still owns the first attempt's slot.
    world.advance_to(
        world.env.now.saturating_add(world.env.limits.tasks.retries.lost.max).saturating_add(Duration::from_secs(1)),
    );
    for _ in 0..PAIR_TICKS {
        held.extend(take_member_answers(&mut world, &branch));
        world.tick();
        assert_eq!(goal_branch::writer(&world, &branch), Some(writer));
        assert_eq!(claimed_attempts(&world, first.0), [first.1], "no overlapping writer claims");
        if !held.is_empty() && world.events.is_empty() && world.store.pending.is_empty() && world.pending.is_empty() {
            break;
        }
    }
    assert!(!held.is_empty(), "the member's branch is read before retrying");
    for answer in held {
        world.send(answer);
    }
    for _ in 0..PAIR_TICKS {
        world.tick();
        assert_unheld(&world);
        if goal_branch::writer(&world, &branch) == Some(writer) {
            assert_eq!(claimed_attempts(&world, first.0), [first.1], "first writer excludes a second claim");
        }
        if !world.jobs.is_empty() {
            break;
        }
    }
    assert_eq!(world.jobs.len(), 1, "one retry assignment after read-back");
    let second = (world.jobs[0].run.raw(), world.jobs[0].attempt.raw());
    assert_eq!(second.0, first.0);
    assert_ne!(second.1, first.1);
    assert_eq!(goal_branch::writer(&world, &branch), Some(tasks::Writer::Run { task: second.0, attempt: second.1 }));
    assert_eq!(claimed_attempts(&world, first.0), [first.1, second.1]);
    assert!(
        task_row(&world, second.0)
            .expect("retried child")
            .open_attempt()
            .as_ref()
            .expect("second attempt")
            .claimed
            .expect("claimed")
            >= ended_at
    );
    answer_prepare(&mut world);
    await_landed(&mut world, landing);
    assert_first_round_landed(&world, landing, &[change]);
    let row = landing_rows(&world).into_iter().find(|row| row.landing.task == landing).expect("landed");
    assert_eq!(row.landing.members[0].landed, Some(translate::commit(prefix)), "recovered prefix stays");
    assert_eq!(prepare_children(&world, landing), [first.0]);
    assert_prepare_history(&world, change, landing, &[first, second]);
    world.close();
}

#[test]
fn a_prepare_answer_kept_before_restart_is_read_without_asking_again() {
    let (mut world, change, landing) = marked_prepare();
    let job = start_prepare(&mut world, landing);
    let branch = member_branch(&world, landing);
    world.forge_reads = Some(Vec::new());
    answer_prepare(&mut world);
    let prefix = world.fake.branch(b"org/repo", &branch).expect("answered prefix");
    let mut held = Vec::new();
    for _ in 0..PAIR_TICKS {
        held.extend(take_member_answers(&mut world, b"main"));
        world.tick();
        if !held.is_empty()
            && ended(&world, job.0)
            && goal_branch::writer(&world, &branch).is_none()
            && world.events.is_empty()
            && world.store.pending.is_empty()
            && world.pending.is_empty()
        {
            break;
        }
    }
    assert!(!held.is_empty(), "landing's base read waits after the answer is saved");
    assert_eq!(goal_branch::writer(&world, &branch), None, "ended answer frees its writer before restart");
    assert!(ended(&world, job.0));
    let row = landing_rows(&world).into_iter().find(|row| row.landing.task == landing).expect("landing");
    assert_eq!(row.landing.phase, forge_top::LandingPhase::Preparing);
    let owner = task_row(&world, landing).expect("landing task");
    assert!(
        owner
            .inbox
            .iter()
            .any(|word| word.from == tasks::Party::Task(job.0) && matches!(word.kind, tasks::MessageKind::Result(_))),
        "answer kept unread before a landing decision"
    );
    assert_eq!(row.landing.members[0].candidate, None, "answer not decided yet");
    assert_eq!(claimed_attempts(&world, job.0), [job.1]);
    assert_eq!(prepare_children(&world, landing), [job.0]);
    assert!(world.jobs.is_empty(), "worker ended");
    // The inbox answer survives; startup replaces the old process's withheld base read.
    world.restart_same();
    world.send(worker_hello(&world));
    await_landed(&mut world, landing);
    assert_first_round_landed(&world, landing, &[change]);
    assert_eq!(landing_rows(&world)[0].landing.members[0].landed, Some(translate::commit(prefix)));
    assert_eq!(prepare_children(&world, landing), [job.0]);
    assert_eq!(claimed_attempts(&world, job.0), [job.1]);
    assert_prepare_history(&world, change, landing, &[job]);
    world.close();
}

pub(super) fn person(world: &mut World, key: u8, ask: jig_domain_people::PartyIntent) {
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = ask;
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(u64::from(key))),
                    sign_in: world.signed_in.expect("owner signed in"),
                    key: [key; 16],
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
}

#[test]
fn a_goals_held_landing_prepares_after_start_brings_its_job() {
    use jig_domain_core::settings::{Brought, Setting};

    // This turn delegates prepare job 1; it does not use the copy finish job.
    const PREPARE: authority::Executor = authority::Executor::Job(1);
    fn without_prepare(kinds: &[authority::Executor]) -> Box<[authority::Executor]> {
        kinds.iter().copied().filter(|kind| *kind != PREPARE).collect()
    }
    let mut old = goal_branch::stock_defaults();
    let policy = &mut old.policies.get_mut(&1).expect("stock policy").policy;
    policy.ceiling.delegation.kinds = without_prepare(&policy.ceiling.delegation.kinds);
    for role in &mut policy.roles {
        role.authority.delegation.kinds = without_prepare(&role.authority.delegation.kinds);
    }
    old.rules.ceiling.delegation.kinds = without_prepare(&old.rules.ceiling.delegation.kinds);
    old.brought = without_prepare(&old.brought);
    let mut world = World::configured_stock_turn(
        &old,
        &stock::box_model(),
        &temper_engine_domain_world::forge_routes::box_limits(),
    )
    .with_landing_deployment(Box::new([]));
    world.adopt();
    goal_landing::project_plan(&mut world);
    let spend = old.rules.maximum_run_spend;
    super::super::goal_closes::hello_goal_worker(&mut world, Token::new(7), 0, spend, Box::new([prepare_bound()]));
    world.manual_prepare_jobs();
    let goal = goal_branch::assign_goal(&mut world, 92, goal_branch::stock_request());
    let branch = format!("temper/{0}/g{0}", goal.task);
    let main = goal_branch::branch_tip(&mut world, b"main");
    world.run_push_edit(&goal, branch.as_bytes(), b"fixed", b"fixed in the goal", 1);
    let answer = goal_landing::mine(&mut world, &goal, 95, br#"{"words":"Land the goal","branch":"mine"}"#);
    let Some(engine::CallAnswer::Delegated(made)) = answer else { panic!("goal landing admitted: {answer:?}") };
    let member = made[0].task;
    let (landing, revision) = held_for_prepare(&mut world, member, "job 1");
    assert_eq!(goal_branch::branch_tip(&mut world, b"main"), main);
    assert!(world.jobs.is_empty(), "prepare was refused");

    let mut next = goal_branch::stock_defaults();
    next.brought = Box::new([PREPARE]);
    world.drain_cut();
    world.restart_with_delegation_defaults(&next);
    world.until(Until::Ready);
    assert_eq!(
        live_task(&world, goal.task).phase,
        tasks::Phase::Active(tasks::Active::Running { attempt: goal.attempt }),
        "the worker still hosts the goal's original attempt"
    );
    assert_eq!(
        held_for_prepare(&mut world, member, "job 1"),
        (landing, revision),
        "start leaves the existing hold intact"
    );
    tiers::sign_in(&mut world);
    person(
        &mut world,
        98,
        people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Release { task: landing, revision, again: None },
        ),
    );
    assert_eq!(await_prepare(&mut world), landing);
    answer_prepare(&mut world);
    await_landed(&mut world, landing);
    assert_first_round_landed(&world, landing, &[member]);
    assert_ne!(goal_branch::branch_tip(&mut world, b"main"), main);
    let brought = world.root.settings_brought();
    assert_eq!(brought.executors.as_ref(), [PREPARE]);
    assert_eq!(brought.gained.as_ref(), [Setting::ProjectPolicy { project: 1 }]);
    assert!(brought.tasks > 0 && brought.left.is_empty(), "{brought:?}");

    world.drain_cut();
    world.restart_same();
    world.until(Until::Ready);
    assert_eq!(*world.root.settings_brought(), Brought::default());
    assert_first_round_landed(&world, landing, &[member]);
    world.close();
}

fn held_for_prepare(world: &mut World, member: u64, reason: &str) -> (u64, u64) {
    for _ in 0..PAIR_TICKS {
        for row in landing_rows(world) {
            let landing = row.landing.task;
            if row.landing.members.iter().any(|entry| entry.change == member)
                && let Some(task) = task_row(world, landing)
                && let tasks::Phase::Held { source: Some(source), .. } = &task.phase
                && let tasks::HoldSource::Account { words, .. } = source.as_ref()
            {
                let words = std::str::from_utf8(words).expect("hold words");
                assert!(words.contains(reason), "{words}");
                return (landing, task.revisions.hold);
            }
        }
        world.tick();
    }
    panic!("goal's landing did not hold: {:?}", goal_landing::row(world, member));
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "the same story checks admission, effects and replay through the scoped acts"
)]
fn releasing_a_stopped_landing_replaces_its_cancelled_prepare_once() {
    let (mut world, change, landing) = marked_prepare();
    let first = start_prepare(&mut world, landing);
    person(
        &mut world,
        96,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Stop { task: landing, reason: Box::from(b"Parking the task".as_slice()) },
        ),
    );
    for _ in 0..PAIR_TICKS {
        world.tick();
        if matches!(task_row(&world, landing).expect("stopped landing").phase, tasks::Phase::Held { .. }) {
            break;
        }
    }
    assert!(matches!(task_row(&world, landing).expect("stopped landing").phase, tasks::Phase::Held { .. }));
    assert_eq!(landing_rows(&world)[0].landing.phase, forge_top::LandingPhase::Preparing);
    person(
        &mut world,
        97,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Cancel {
                task: first.0,
                reason: b"end prepare while its landing is stopped".as_slice().into(),
                grace: None,
            },
        ),
    );
    let job = world.jobs.pop().expect("stopped worker's job");
    let event = world.protocol.answer_job(
        Token::new(7),
        job.run.raw(),
        job.attempt.raw(),
        host::JobEnding::Failed {
            failure: host::JobFailure::Cancelled(host::Reason::Engine),
            detail: Box::new([]),
            work: host::Work { left: None, saved: None },
        },
    );
    world.send(event);
    for _ in 0..PAIR_TICKS {
        world.tick();
        if matches!(
            task_row(&world, first.0).expect("child").phase,
            tasks::Phase::Ended(tasks::Ending::Cancelled { .. })
        ) {
            break;
        }
    }
    assert!(
        matches!(task_row(&world, first.0).expect("child").phase, tasks::Phase::Ended(tasks::Ending::Cancelled { .. })),
        "person's cancel ends the child while the landing stays stopped"
    );
    assert!(matches!(task_row(&world, landing).expect("stopped landing").phase, tasks::Phase::Held { .. }));
    let row = landing_rows(&world)[0];
    assert_eq!(row.landing.phase, forge_top::LandingPhase::Preparing);
    assert_eq!(row.landing.members[0].asked, Some(1));
    assert_eq!(
        row.job.as_ref().expect("cancelled prepare").step.outcome,
        Some(forge_top::history::JobOutcome::Cancelled)
    );
    assert_eq!(prepare_children(&world, landing), [first.0]);
    assert_eq!(claimed_attempts(&world, first.0), [first.1]);
    assert!(world.jobs.is_empty(), "prepare absent at release");
    let revision = task_row(&world, landing).expect("held landing").revisions.hold;
    person(
        &mut world,
        98,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Release { task: landing, revision, again: None },
        ),
    );
    assert_eq!(await_prepare(&mut world), landing);
    let replacement = (world.jobs[0].run.raw(), world.jobs[0].attempt.raw());
    assert_ne!(replacement.0, first.0);
    assert_eq!(prepare_children(&world, landing), [first.0, replacement.0]);
    assert_eq!(claimed_attempts(&world, replacement.0), [replacement.1]);
    assert_prepare_record(&world, landing, replacement);
    answer_prepare(&mut world);
    let prefix = world.fake.branch(b"org/repo", &member_branch(&world, landing)).expect("replacement's prefix");
    await_landed(&mut world, landing);
    let row = landing_rows(&world)[0];
    assert_eq!(row.landing.phase, forge_top::LandingPhase::Landed);
    assert_eq!(row.landing.preparation, 1);
    assert_eq!(row.landing.members.len(), 1);
    let member = &row.landing.members[0];
    assert_eq!(member.change, change);
    assert_eq!(member.left, None);
    assert!(member.told && ended(&world, change));
    assert_eq!(member.landed, Some(translate::commit(prefix)), "replacement's prefix lands");
    assert_eq!(goal_landing::row(&world, change).change.repairs, 0);
    assert_eq!(world.fake.branch(b"org/repo", b"main"), Some(prefix));
    assert_eq!(world.job_workspaces.len(), 2, "one assignment per child");
    assert_eq!(
        world
            .writes
            .iter()
            .filter(|write| matches!(write, api::Write::Dispatch { branch, .. } if *branch == member.branch))
            .count(),
        1
    );
    assert_eq!(world.writes.iter().filter(|write| matches!(write, api::Write::Merge { number, how: api::MergeHow::FastForwardOnly, .. } if Some(*number) == row.landing.round.pull)).count(), 1);
    assert_prepare_history(&world, change, landing, &[first, replacement]);
    world.close();
}

#[test]
fn a_landing_released_while_its_prepare_lives_waits_then_asks_once() {
    use jig_domain_contract::{ops::Op, requests::ApplicationScope};

    const DELEGATE_ROOM: u32 = 1; // Only the old prepare or its replacement fits under the landing.
    const RELEASED_ROUND: u16 = 2; // The release ends round one (landing-preparing.md, 6).
    const PREPARES: usize = 2; // One child before the release and one replacement.
    const FAILURE: &str = "prepare failed";
    const RELEASE: u8 = 96;
    const CANCEL: u8 = 97;
    let (mut world, change) = super::landing::produced_turn_change_with(&StoryLimits {
        turn: true,
        task_delegates: Some(DELEGATE_ROOM),
        ..StoryLimits::default()
    });
    world.manual_prepare_jobs();
    let landing = await_prepare(&mut world);
    let first = world.jobs[0].run.raw();
    for attempt in 0..=world.env.limits.tasks.retries.run.retries {
        if attempt != 0 {
            assert_eq!(await_prepare(&mut world), landing);
        }
        let job = world.jobs.pop().expect("prepare attempt");
        assert_eq!(job.run.raw(), first, "retry keeps its child");
        let event = world.protocol.answer_job(
            Token::new(7),
            job.run.raw(),
            job.attempt.raw(),
            host::JobEnding::Failed {
                failure: host::JobFailure::Failed,
                detail: FAILURE.as_bytes().into(),
                work: host::Work { left: None, saved: None },
            },
        );
        world.send(event);
    }
    let (held_landing, revision) = held_for_prepare(&mut world, change, FAILURE);
    assert_eq!(held_landing, landing);
    assert!(matches!(
        task_row(&world, first).expect("prepare child").phase,
        tasks::Phase::Held { why: tasks::Hold::Failures(tasks::Class::Run), .. }
    ));

    let scope = ApplicationScope::Project(1);
    person(&mut world, RELEASE, people::PartyIntent::one(scope, Op::Release { task: landing, revision, again: None }));
    for _ in 0..PAIR_TICKS {
        tick(&mut world);
        for fact in std::iter::from_fn(|| world.root.pop_fact()) {
            assert!(
                !matches!(&fact, engine::Fact::StepRefused { task, problem, .. }
                    if *task == landing && problem.why == tasks::Refusal::Delegates),
                "release asked before the prepare slot was free: {fact:?}"
            );
        }
        assert_eq!(prepare_children(&world, landing), [first]);
        if world.root.quiescent()
            && world.store.pending.is_empty()
            && world.pending.is_empty()
            && world.events.is_empty()
        {
            break;
        }
    }
    assert_unheld(&world);
    assert!(landing_rows(&world)[0].landing.round.ending.is_some(), "ending round waits");
    assert!(matches!(task_row(&world, first).expect("prepare child").phase, tasks::Phase::Held { .. }));
    person(
        &mut world,
        CANCEL,
        people::PartyIntent::one(
            scope,
            Op::Cancel { task: first, reason: b"end the held prepare".as_slice().into(), grace: None },
        ),
    );
    assert_eq!(await_prepare(&mut world), landing);
    let replacement = world.jobs[0].run.raw();
    assert_ne!(replacement, first);
    assert!(matches!(
        task_row(&world, first).expect("cancelled prepare").phase,
        tasks::Phase::Ended(tasks::Ending::Cancelled { .. })
    ));
    answer_prepare(&mut world);
    await_landed(&mut world, landing);
    assert_eq!(prepare_children(&world, landing), [first, replacement]);
    assert_landed(&world, landing, &[change], RELEASED_ROUND, PREPARES);
    world.close();
}

fn take_member_answers(world: &mut World, branch: &[u8]) -> Vec<engine::Event> {
    let mut held = Vec::new();
    while let Some(index) = world.events.iter().position(|event| {
        matches!(event,
        engine::Event::Forge(event) if matches!(event.as_ref(),
            forge_top::Event::Client(skein_forge_client::Event::Answered { call, .. })
                if world.forge_reads.as_ref().expect("recorded reads").iter().any(|(issued, read)|
                    issued == call && matches!(read, api::Read::Branch { branch: name } if name.as_ref() == branch))))
    }) {
        held.push(world.events.remove(index).expect("selected branch answer"));
    }
    held
}

fn running_proof(world: &mut World, landing: u64) -> u64 {
    let row = landing_rows(world).into_iter().find(|row| row.landing.task == landing).expect("proving landing");
    let candidate = row.landing.members[0].candidate.expect("candidate");
    let raw::Answer::Runs(runs) = world.external(
        1,
        raw::Op::Read(raw::Read::Runs {
            workflow: Some(b"gate.yml".as_slice().into()),
            commit: Some(fake::commit_count(&candidate).expect("fake candidate")),
            number: None,
            page: 1,
            limit: 2,
        }),
    ) else {
        panic!("dispatched runs")
    };
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].state, raw::RunState::Running, "the proof is in flight at the cut");
    runs[0].id
}

#[derive(Clone, Copy)]
enum Cut {
    Preparing,
    Proving,
    Turn,
}

fn ready_unmade_pair(tier: Option<Tier>) -> (World, [forge_top::ChangeRow; 2]) {
    let mut world = turn_world_with_settings(Gate::default(), None, tier, false);
    world.drain_cut();
    world.restart_with_batch(2);
    world.send(worker_hello(&world));
    world.until(Until::Ready);
    world.root.hold_landings(true);
    let intent = adoption_chat(&world);
    let project = intent.project();
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(mut batch) }) =
        intent.ops.into_boxed().into_iter().next()
    else {
        panic!("chat")
    };
    batch[0].budget = people::Budget::AsAllowed { cap: Some(250) };
    let chat = assigned_chat(
        &mut world,
        92,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) },
        ),
    );
    let (a, producer_a) = pushed_change(&mut world, &chat, 95);
    let (b, producer_b) = pushed_change(&mut world, &chat, 96);
    finish_producer(&mut world, &producer_a, forge_world::REPO);
    finish_producer(&mut world, &producer_b, forge_world::REPO);
    for _ in 0..PAIR_TICKS {
        tick(&mut world);
        if batch_waiting(&world, &[a, b]) {
            break;
        }
    }
    assert!(batch_waiting(&world, &[a, b]), "two ready changes before the cut");
    world.drain_cut();
    let mut changes = [world.store.change(a).expect("first change"), world.store.change(b).expect("second change")];
    changes.sort_by_key(|row| (row.change.ready_since, row.task));
    (world, changes)
}

fn seed_unmade(world: &mut World, unmade: Vec<forge_top::Stored>) {
    world.store.seed(unmade.into_iter().map(|row| Record::Forge { row: Box::new(row) }).collect(), Box::new([]));
}

#[test]
fn an_unmade_landings_members_form_again_and_land_after_restart() {
    let (mut world, changes) = ready_unmade_pair(None);
    let queue = changes.each_ref().map(|row| row.task);
    let ready = changes.each_ref().map(|row| row.change.ready_since);
    seed_unmade(&mut world, crate::reconcile::unmade_landing(&changes));
    world.restart_same();
    // As in restart_waiting_batch, finish both restart reads before letting the train form.
    world.root.hold_landings(true);
    world.send(worker_hello(&world));
    for _ in 0..PAIR_TICKS {
        tick(&mut world);
        if batch_waiting(&world, &queue) {
            break;
        }
    }
    assert!(batch_waiting(&world, &queue), "members ready after the start");
    crate::reconcile::assert_cancelled_landing(&world.store);
    for (task, first_ready) in queue.iter().zip(ready) {
        let row = world.store.change(*task).expect("member");
        assert_eq!(world.root.forge().landing_of(row.task), None);
        assert_eq!(row.change.ready_since, first_ready);
    }
    world.release_landings();
    let landing = await_prepare(&mut world);
    assert_ne!(landing, crate::reconcile::UNMADE);
    answer_prepare(&mut world);
    await_landed(&mut world, landing);
    assert_first_round_landed(&world, landing, &queue);
    assert_eq!(world.merges, 1, "one train turn lands both members");
    for change in queue {
        assert!(matches!(
            world.store.change(change).expect("landed change").change.state,
            temper_engine_domain_forge_change::State::Landed { .. }
        ));
    }
    world.close();
}

const MAIN: &[u8] = b"main";

#[derive(Clone, Copy)]
enum ReadbackTip {
    Base,
    Candidate,
    Descendant,
}

fn seed_taskless_turn(world: &mut World, changes: &[forge_top::ChangeRow; 2], tip: ReadbackTip) -> [u64; 2] {
    let mut rows = crate::reconcile::unmade_landing(changes);
    let row = rows
        .iter_mut()
        .find_map(|row| match row {
            forge_top::Stored::Landing(row) => Some(row),
            _ => None,
        })
        .expect("synthetic landing row");
    let base = world.fake.branch(b"org/repo", MAIN).expect("main");
    let mut parent = base;
    let mut prefixes = [0; 2];
    row.landing.preparation = 1;
    row.landing.phase = landing::Phase::Turn { at: world.env.wall };
    row.landing.round.merges = 1;
    for (index, ((member, change), prefix)) in
        row.landing.members.iter_mut().zip(changes).zip(&mut prefixes).enumerate()
    {
        let head = world.fake.branch(b"org/repo", &change.branch).expect("change head");
        let files = forge_world::landings::stack_files(&world.fake, parent, head, world.fake_env.limits.limits.commits);
        let combine = if index == 0 { landing::Combine::Merge } else { landing::Combine::Squash };
        let merge_parent = (combine == landing::Combine::Merge).then_some(head);
        *prefix = fake::commit_tree(
            &mut world.fake,
            &world.fake_env.limits,
            Some(parent),
            merge_parent,
            files,
            b"Prepared prefix",
        )
        .expect("prepared prefix");
        parent = *prefix;
        member.base = Some(translate::commit(base));
        member.head = Some(translate::commit(head));
        member.candidate = Some(translate::commit(*prefix));
        member.round = Some(1);
        member.combined = Some(combine);
    }
    if !matches!(tip, ReadbackTip::Base) {
        assert_eq!(
            world.external(
                1,
                raw::Op::Git(raw::Git::Push { branch: MAIN.into(), commit: parent, expected: Some(base) })
            ),
            raw::Answer::Pushed(raw::Pushed::Pushed)
        );
    }
    if matches!(tip, ReadbackTip::Descendant) {
        fake::advance(&mut world.fake, &world.fake_env, b"org/repo", MAIN, b"later", b"outside the train", 1)
            .expect("a later commit containing the top");
    }
    seed_unmade(world, rows);
    prefixes
}

fn pause_taskless_turn_readback(world: &mut World, repository: skein_forge::api::Repository) {
    world.held_reads = Some(Vec::new());
    world.hold_reads_at_any_step = true;
    world.restart_with_landing_held(true);
    expect_taskless_turn_paused(world, repository);
}

fn expect_taskless_turn_paused(world: &mut World, repository: skein_forge::api::Repository) {
    for _ in 0..PAIR_TICKS {
        tick(world);
        if world.root.ready() && world.held_reads.as_ref().is_some_and(|reads| !reads.is_empty()) {
            break;
        }
    }
    assert!(world.root.ready(), "the deferred ending does not block the switch");
    assert!(!world.root.forge().repository_fresh(repository), "fresh reads are still out");
    let row = world.root.forge().landing(crate::reconcile::UNMADE).expect("kept turn");
    assert!(matches!(row.landing.phase, landing::Phase::Turn { .. }));
    assert_eq!(world.root.forge().train_holder(repository, MAIN), Some(crate::reconcile::UNMADE));
    assert!(
        !std::iter::from_fn(|| world.root.pop_fact()).any(|fact| matches!(fact, engine::Fact::LandingUnmade { .. }))
    );
}

fn resume_taskless_turn_readback(world: &mut World) {
    for read in world.held_reads.take().expect("fresh reads held") {
        world.out.push(read);
    }
    world.collect();
}

fn taskless_warning(world: &mut World) -> engine::Fact {
    let warnings: Vec<_> = std::iter::from_fn(|| world.root.pop_fact())
        .filter(|fact| matches!(fact, engine::Fact::LandingUnmade { .. }))
        .collect();
    let [warning] = warnings.try_into().expect("one ending warning");
    warning
}

fn expect_taskless_turn_landed(
    world: &mut World,
    changes: &[forge_top::ChangeRow; 2],
    prefixes: [u64; 2],
    settled_entries: &[u64],
) {
    let repository = changes[0].repository;
    for _ in 0..PAIR_TICKS {
        tick(world);
        if changes.iter().all(|before| {
            world.store.change(before.task).is_some_and(|row| matches!(row.change.state, change::State::Landed { .. }))
        }) {
            break;
        }
    }
    crate::reconcile::assert_cancelled_landing(&world.store);
    assert!(world.root.forge().train_free(repository, MAIN));
    for (before, prefix) in changes.iter().zip(prefixes.map(translate::commit)) {
        let change = world.store.change(before.task).expect("landed change");
        assert!(matches!(change.change.state, change::State::Landed { merge, .. } if merge == prefix));
        assert_eq!(change.handed, before.handed + 1, "the turn's landed ask was handed once");
        assert!(change.asks.is_empty(), "the change took its landed ask");
        let landed: Vec<_> = world
            .store
            .rows
            .values()
            .filter_map(|row| match row {
                Record::Forge { row } => match row.as_ref() {
                    forge_top::Stored::HistoryEvent(event)
                        if event.change == change.task && event.what == forge_top::history::What::Landed =>
                    {
                        Some(event.head)
                    }
                    _ => None,
                },
                Record::Core(_) => None,
            })
            .collect();
        assert_eq!(landed, [Some(prefix)], "one landed event at the member's own prefix");
        assert!(
            matches!(world.store.rows.get(&Key::Forge(forge_top::Key::Verification { repository, commit: prefix })),
            Some(Record::Forge { row }) if matches!(row.as_ref(), forge_top::Stored::Verification(row)
                if row.changes.as_ref() == [change.task])),
            "landed member goes on to verify"
        );
    }
    assert_eq!(
        taskless_warning(world),
        engine::Fact::LandingUnmade {
            task: crate::reconcile::UNMADE,
            repository,
            branch: MAIN.into(),
            changes: Box::new([]),
            settled_entries: settled_entries.into(),
            readback: true,
            landed: Box::new([changes[0].task, changes[1].task]),
            unrecorded: Box::new([changes[1].task]),
        }
    );
    assert!(
        !world.writes.iter().any(|write| matches!(write, skein_forge::api::Write::Merge { .. })),
        "the gone task makes neither a merge nor a squash record"
    );
}

// A live verifying change may step at an ordinary restart. Compare the
// ending itself and its asks, rather than unrelated procedure counters.
fn close_taskless_turn_story(world: &mut World, changes: &[forge_top::ChangeRow; 2]) {
    world.oracle_settle();
    let handed = changes.each_ref().map(|row| world.store.change(row.task).expect("member").handed);
    world.restart_same();
    world.oracle_settle();
    crate::reconcile::assert_cancelled_landing(&world.store);
    assert!(
        !std::iter::from_fn(|| world.root.pop_fact()).any(|fact| matches!(fact, engine::Fact::LandingUnmade { .. }))
    );
    assert_eq!(changes.each_ref().map(|row| world.store.change(row.task).expect("member").handed), handed);
    world.ends.close(world.env.now, &world.store).expect("world ends cleanly");
}

#[test]
fn a_taskless_turn_reads_the_candidate_and_hands_each_prefix() {
    let (mut world, changes) = ready_unmade_pair(Some(Tier::default()));
    let prefixes = seed_taskless_turn(&mut world, &changes, ReadbackTip::Candidate);
    pause_taskless_turn_readback(&mut world, changes[0].repository);
    let mut inspection = skein_world::inspect::Inspection::new("engine", temper_engine_inspect::KINDS);
    temper_engine_inspect::inspect(&world.root, &mut inspection);
    let moment = skein_world::inspect::Moment { seed: 71, at: world.env.now, iteration: 0 };
    assert_eq!(inspection.check_violation(moment), Ok(()), "the deferred taskless turn is still owed readback");
    resume_taskless_turn_readback(&mut world);
    expect_taskless_turn_landed(&mut world, &changes, prefixes, &[]);
    close_taskless_turn_story(&mut world, &changes);
}

#[test]
fn a_taskless_turn_waits_for_its_confirmed_merge_to_show_on_the_train() {
    use forge_top::writes::{Operation, Sender, WriteState, Writes, Written};

    let (mut world, changes) = ready_unmade_pair(Some(Tier::default()));
    let prefixes = seed_taskless_turn(&mut world, &changes, ReadbackTip::Base);
    let base = world.fake.branch(b"org/repo", MAIN).expect("main");
    let repository = changes[0].repository;
    seed_unmade(
        &mut world,
        vec![forge_top::Stored::Writes(Writes {
            name: forge_top::Name {
                forge: repository.forge,
                repository: repository.repository,
                what: forge_top::What::Branch(Box::new([MAIN.into()])),
            },
            head: Some(translate::commit(prefixes[1])),
            next: 2,
            entries: Box::new([Written {
                copy: None,
                order: 1,
                sender: Sender::Entry { task: crate::reconcile::UNMADE, entry: 1 },
                state: WriteState::Confirmed,
                operation: Operation::MergedInto {
                    pull: 91,
                    before: Some(translate::commit(base)),
                    after: Some(translate::commit(prefixes[1])),
                },
            }]),
        })],
    );
    pause_taskless_turn_readback(&mut world, repository);
    resume_taskless_turn_readback(&mut world);
    for _ in 0..PAIR_TICKS {
        tick(&mut world);
    }
    assert_eq!(world.root.forge().train_holder(repository, MAIN), Some(crate::reconcile::UNMADE));
    assert_eq!(
        world.external(
            1,
            raw::Op::Git(raw::Git::Push { branch: MAIN.into(), commit: prefixes[1], expected: Some(base) })
        ),
        raw::Answer::Pushed(raw::Pushed::Pushed)
    );
    expect_taskless_turn_landed(&mut world, &changes, prefixes, &[]);
    close_taskless_turn_story(&mut world, &changes);
}

#[test]
fn a_restart_repeats_a_taskless_turns_unfinished_readback() {
    let (mut world, changes) = ready_unmade_pair(Some(Tier::default()));
    let prefixes = seed_taskless_turn(&mut world, &changes, ReadbackTip::Descendant);
    pause_taskless_turn_readback(&mut world, changes[0].repository);
    // Finish ordinary journal answers while the targeted reads are still held,
    // then discard the first process's held calls, not its durable store.
    world.drain_cut();
    pause_taskless_turn_readback(&mut world, changes[0].repository);
    resume_taskless_turn_readback(&mut world);
    expect_taskless_turn_landed(&mut world, &changes, prefixes, &[]);
    close_taskless_turn_story(&mut world, &changes);
}

#[test]
fn a_taskless_turn_reading_its_base_ends_without_landing() {
    let (mut world, changes) = ready_unmade_pair(None);
    seed_taskless_turn(&mut world, &changes, ReadbackTip::Base);
    let repository = changes[0].repository;
    pause_taskless_turn_readback(&mut world, repository);
    resume_taskless_turn_readback(&mut world);
    expect_taskless_turn_waiting(&mut world, &changes, &[]);
    close_taskless_turn_story(&mut world, &changes);
}

fn expect_taskless_turn_waiting(world: &mut World, changes: &[forge_top::ChangeRow; 2], settled_entries: &[u64]) {
    let repository = changes[0].repository;
    for _ in 0..PAIR_TICKS {
        tick(world);
        if crate::reconcile::cancelled_landing(&world.store) {
            break;
        }
    }
    crate::reconcile::assert_cancelled_landing(&world.store);
    assert!(world.root.forge().train_free(repository, MAIN));
    let row = world.root.forge().landing(crate::reconcile::UNMADE).expect("ended row");
    assert!(row.landing.members.iter().all(|member| member.landed.is_none()));
    for before in changes {
        let after = world.store.change(before.task).expect("ready change");
        assert_eq!(after.change.state, before.change.state);
        assert_eq!(after.handed, before.handed);
    }
    assert_eq!(
        taskless_warning(world),
        engine::Fact::LandingUnmade {
            task: crate::reconcile::UNMADE,
            repository,
            branch: MAIN.into(),
            changes: Box::new(changes.each_ref().map(|row| row.task)),
            settled_entries: settled_entries.into(),
            readback: false,
            landed: Box::new([]),
            unrecorded: Box::new([]),
        }
    );
}

const SENT_MERGE: u64 = 777;

fn seed_sent_merge(world: &mut World, changes: &[forge_top::ChangeRow; 2], made: bool) -> ([u64; 2], u64) {
    use skein_forge::api::{MergeHow, Write as ForgeWrite};
    use skein_forge_client::{Attempt, Condition, Effect, Entry, Position};
    let prefixes = seed_taskless_turn(world, changes, ReadbackTip::Base);
    let task = crate::reconcile::UNMADE;
    let key = Key::Forge(forge_top::Key::Landing(task));
    let Some(Record::Forge { row }) = world.store.rows.get(&key) else { panic!("taskless turn") };
    let forge_top::Stored::Landing(mut row) = *row.clone() else { panic!("taskless turn") };
    let branch = row.landing.round.branch.clone();
    let head = prefixes[1];
    assert_eq!(
        world.external(1, raw::Op::Git(raw::Git::Push { branch: branch.clone(), commit: head, expected: None })),
        raw::Answer::Pushed(raw::Pushed::Pushed)
    );
    let raw::Answer::Created(pull) = world.external(
        1,
        raw::Op::Write(raw::Write::OpenPull {
            opens_empty: false,
            title: b"Prepared turn".as_slice().into(),
            body: Box::new([]),
            head: branch,
            base: MAIN.into(),
        }),
    ) else {
        panic!("round pull opens")
    };
    if made {
        assert_eq!(
            world.external(
                1,
                raw::Op::Write(raw::Write::Merge { number: pull, head, how: raw::MergeHow::FastForwardOnly })
            ),
            raw::Answer::Merged(head)
        );
    }
    row.landing.round.pull = Some(pull);
    let base = row.landing.members[1].base;
    row.entries = Box::new([forge_top::LandingEntry {
        entry: SENT_MERGE,
        member: 1,
        gate: 0,
        operation: forge_top::Operation::Merge,
        run: None,
        preparation: Some(1),
        base,
    }]);
    let now = world.env.now;
    let wall = world.env.wall;
    let lifetime = world.env.limits.forge.client.lifetime;
    let entry = Entry {
        number: SENT_MERGE,
        task,
        repository: changes[0].repository,
        effect: Effect {
            write: ForgeWrite::Merge { number: pull, head: translate::commit(head), how: MergeHow::FastForwardOnly },
            condition: Condition::Merge { base: MAIN.into() },
        },
        start: Some(Position { at: now, comment: 0, review: 0, review_page: 1 }),
        attempt: Some(Attempt {
            sent: now,
            deadline: now.saturating_add(lifetime),
            wall,
            expires: skein_lib::Wall::from_nanos(wall.as_nanos() + lifetime.as_nanos()),
        }),
        failures: 0,
        queued: false,
    };
    seed_unmade(
        world,
        vec![
            forge_top::Stored::Landing(row),
            forge_top::Stored::Entry { entry, held: false },
            forge_top::Stored::Flight { task, entry: SENT_MERGE },
        ],
    );
    (prefixes, pull)
}

fn expect_merge_find_out(world: &mut World, pull: u64) {
    for _ in 0..PAIR_TICKS {
        if world.held_reads.as_ref().expect("reads held").iter().any(|request| {
            matches!(request, engine::Request::Forge { op: skein_forge::api::Op::Read(skein_forge::api::Read::Pull { number, .. }), .. } if *number == pull)
        }) {
            return;
        }
        tick(world);
    }
    panic!("the outbox must look for pull {pull} before settling the sent merge");
}

pub(crate) fn taskless_sent_merge(made: bool) {
    let (mut world, changes) = ready_unmade_pair(made.then(Tier::default));
    let (prefixes, pull) = seed_sent_merge(&mut world, &changes, made);
    let repository = changes[0].repository;
    let entry = Key::Forge(forge_top::Key::Entry(SENT_MERGE));
    let flight = Key::Forge(forge_top::Key::Flight { task: crate::reconcile::UNMADE, entry: SENT_MERGE });
    pause_taskless_turn_readback(&mut world, repository);
    expect_merge_find_out(&mut world, pull);
    assert!(world.store.rows.contains_key(&entry), "the attempted write has not settled while reads are out");
    if !made {
        world.crash_restart(9761);
        expect_taskless_turn_paused(&mut world, repository);
        expect_merge_find_out(&mut world, pull);
        assert!(world.store.rows.contains_key(&entry), "the second start still owes settlement");
    }
    resume_taskless_turn_readback(&mut world);
    if made {
        expect_taskless_turn_landed(&mut world, &changes, prefixes, &[SENT_MERGE]);
    } else {
        expect_taskless_turn_waiting(&mut world, &changes, &[SENT_MERGE]);
    }
    assert!(!world.store.rows.contains_key(&entry));
    assert!(!world.store.rows.contains_key(&flight));
    assert!(
        !world.writes.iter().any(|write| matches!(write, skein_forge::api::Write::Merge { .. })),
        "the merge is never sent again"
    );
    close_taskless_turn_story(&mut world, &changes);
}

#[test]
fn an_engine_restarts_in_each_turn_landing_phase() {
    // Committing the dispatch cut takes simulated time; the proof must outlast it.
    const PROOF_TIME: Duration = Duration::from_secs(10);
    let mut world = turn_world_with_gate_latency(Some(PROOF_TIME));
    let intent = adoption_chat(&world);
    let project = intent.project();
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(mut batch) }) =
        intent.ops.into_boxed().into_iter().next()
    else {
        panic!("chat")
    };
    batch[0].budget = people::Budget::AsAllowed { cap: Some(250) };
    let chat = assigned_chat(
        &mut world,
        92,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) },
        ),
    );
    for (call, cut) in [(95, Cut::Preparing), (96, Cut::Proving), (97, Cut::Turn)] {
        let (change, producer) = pushed_change(&mut world, &chat, call);
        finish_producer(&mut world, &producer, forge_world::REPO);
        let landing = await_prepare(&mut world);
        let mut proof = None;
        if matches!(cut, Cut::Preparing) {
            let job = (world.jobs[0].run, world.jobs[0].attempt);
            restart(&mut world);
            world.until(Until::Ready);
            assert_eq!(world.jobs.len(), 1);
            assert_eq!((world.jobs[0].run, world.jobs[0].attempt), job);
            answer_prepare(&mut world);
        } else {
            answer_prepare(&mut world);
            if matches!(cut, Cut::Turn) {
                world.hold_write_answers = Some(HoldWrite::Merge);
            }
            for _ in 0..PAIR_TICKS {
                tick(&mut world);
                assert_unheld(&world);
                assert!(world.jobs.is_empty(), "no second prepare");
                let ready = match cut {
                    Cut::Preparing => unreachable!(),
                    Cut::Proving => world.writes.iter().any(|write| matches!(write, api::Write::Dispatch { branch, .. } if *branch == landing_rows(&world).into_iter().find(|row| row.landing.task == landing).expect("landing").landing.round.branch)),
                    Cut::Turn => !world.held_write_answers.is_empty(),
                };
                if ready {
                    break;
                }
            }
            world.drain_cut();
            let row = landing_rows(&world).into_iter().find(|row| row.landing.task == landing).expect("cut landing");
            match cut {
                Cut::Preparing => unreachable!(),
                Cut::Proving => {
                    assert_eq!(row.landing.phase, forge_top::LandingPhase::Proving);
                    proof = Some(running_proof(&mut world, landing));
                }
                Cut::Turn => {
                    assert!(matches!(row.landing.phase, forge_top::LandingPhase::Turn { .. }));
                    assert_eq!(world.held_write_answers.len(), 1, "merge made, answer held");
                }
            }
            world.restart_same();
            world.forge_reads = Some(Vec::new());
            world.send(worker_hello(&world));
            world.release_write_answers();
        }
        await_landed(&mut world, landing);
        assert_first_round_landed(&world, landing, &[change]);
        if let Some(run) = proof {
            assert!(
                world
                    .forge_reads
                    .as_ref()
                    .expect("recorded reads")
                    .iter()
                    .any(|(_, read)| matches!(read, api::Read::Run { run: found } if *found == run)),
                "restart finds the same dispatched run"
            );
        }
    }
    assert_eq!(landing_rows(&world).len(), 3);
    assert_eq!(world.job_workspaces.len(), 3);
    assert_eq!(world.writes.iter().filter(|write| matches!(write, api::Write::Dispatch { .. })).count(), 3);
    assert_eq!(world.writes.iter().filter(|write| matches!(write, api::Write::Merge { .. })).count(), 3);
    assert_eq!(world.assigned.len(), 4, "one chat and three producers, no repairs");
    world.close();
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one restart couples four goals' readiness, preparation and per-goal landing news"
)]
fn four_goals_land_together_after_loading_batch_four() {
    let mut world = goal_turn_world(Gate::default());
    world.env.limits.tasks.project_goals = 4;
    world.env.limits.people.requests = 12;
    world.drain_cut();
    world.restart_with_batch(4);
    world.send(worker_hello(&world));
    world.until(Until::Ready);
    let mut goals = Vec::new();
    let mut changes = Vec::new();
    let mut producers = Vec::new();
    for key in 92..96 {
        let goal = walking::goal(
            &mut world,
            key,
            b"Make one fix into main",
            jig_test_profile::fixtures::Goal { budget: 100, priority: 3, deadline: None },
        );
        let (change, producer) = pushed_change(&mut world, &goal, 100 + u64::from(key));
        goals.push(goal);
        changes.push(change);
        producers.push(producer);
    }
    let mut report = temper_engine_domain_world::starting::call(Some(b"latch"));
    report.words = [b'x'; 128].as_slice().into();
    report.values.budget = Some(tasks::TemplateBudget::AsAllowed { cap: Some(20) });
    let latch_run = walking::goal_from(&mut world, 96, report);
    let latch = latch_run.task;
    for (index, change) in changes.iter().enumerate() {
        world.send(engine::Event::Party(engine::PartyInput::Act {
            act: Box::new({
                let intent = jig_domain_people::PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(1),
                    jig_domain_contract::ops::Op::Amend {
                        task: *change,
                        revision: live_task(&world, *change).revisions.spec,
                        change: jig_domain_contract::ops::Amending::People {
                            amendment: Box::new(people::Amendment {
                                name: None,
                                tracked: None,
                                addressed: None,
                                instructions: None,
                                spec: None,
                                wake: None,
                                dependencies: Some(Box::new([latch])),
                                authority: None,
                                llm: None,
                                reason: b"Ready together".as_slice().into(),
                            }),
                            release: None,
                        },
                    },
                );
                jig_domain_contract::ops::Act {
                    by: jig_domain_contract::ops::Actor::Party {
                        reply: ReplyTo::new(Token::new(300 + *change)),
                        sign_in: world.signed_in.expect("owner"),
                        key: [u8::try_from(index + 100).expect("key"); 16],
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
        assert_eq!(live_task(&world, *change).waiting_on.as_ref(), [latch]);
    }
    for producer in &producers {
        finish_producer(&mut world, producer, forge_world::REPO);
    }
    for _ in 0..PAIR_TICKS {
        tick(&mut world);
        if changes.iter().all(|change| {
            matches!(
                goal_landing::row(&world, *change).change.state,
                temper_engine_domain_forge_change::State::Gating { .. }
            )
        }) {
            break;
        }
    }
    assert!(
        changes.iter().all(|change| matches!(
            goal_landing::row(&world, *change).change.state,
            temper_engine_domain_forge_change::State::Gating { .. }
        )),
        "all four await the same readiness decision behind the latch: {:?}",
        changes.iter().map(|change| goal_landing::row(&world, *change).change.state).collect::<Vec<_>>()
    );
    assert!(landing_rows(&world).is_empty(), "the latch keeps all four changes");
    goal_landing::finish_run(
        &mut world,
        &latch_run,
        tasks::TaskResult::Report { words: b"Ready together".as_slice().into() },
    );
    let landing = await_prepare(&mut world);
    let job = &world.jobs[0];
    let spec = temper_protocol_worker_wire::v1::JobSpec::decode(
        &temper_protocol_worker_wire::v1::CEILINGS,
        &mut skein_lib::Reader::new(&job.spec),
    )
    .expect("prepare spec");
    let request: serde_json::Value = serde_json::from_slice(spec.request.as_ref()).expect("prepare request");
    assert_eq!(request["members"].as_array().expect("stack").len(), 4);
    // Equal goal priorities leave first-ready time, then task number, to order the queue.
    let mut queue = changes.clone();
    queue.sort_by_key(|change| (goal_landing::row(&world, *change).change.ready_since.expect("ready"), *change));
    answer_prepare(&mut world);
    await_landed(&mut world, landing);
    assert_eq!(landing_rows(&world).len(), 1);
    assert_first_round_landed(&world, landing, &queue);
    let row = landing_rows(&world)[0];
    for (goal, change) in goals.iter().zip(changes.iter()) {
        assert_eq!(goal_landing::row(&world, *change).goal, Some(goal.task));
        let member = row.landing.members.iter().find(|member| member.change == *change).expect("goal's member");
        let prefix = String::from_utf8(engine::commit_text(&member.landed.expect("prefix")).into_vec()).expect("hex");
        let expected = format!("landing {landing}: change {} landed at {prefix}", member.change);
        assert_eq!(
            live_task(&world, goal.task)
                .inbox
                .iter()
                .filter(|message| matches!(message.kind, tasks::MessageKind::News { .. })
                    && message.words.as_ref() == expected.as_bytes())
                .count(),
            1,
            "each goal hears its own prefix"
        );
    }
    assert_eq!(world.writes.iter().filter(|write| matches!(write, api::Write::Dispatch { .. })).count(), 1);
    assert_eq!(world.writes.iter().filter(|write| matches!(write, api::Write::Merge { .. })).count(), 1);
}

#[test]
fn a_quiet_proving_landing_lists_its_gate_wait_in_the_core_task_document() {
    use jig_domain_core::{AtBound, Bound, WaitKind, WaitObject, documents, reads};
    use temper_client_protocol_wire::waits::{LANDING_RUN, THING_GATE, THING_RUN};

    let mut world = turn_world_with_gate_latency(Some(Duration::from_secs(120)));
    let intent = adoption_chat(&world);
    let project = intent.project();
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(mut batch) }) =
        intent.ops.into_boxed().into_iter().next()
    else {
        panic!("chat")
    };
    batch[0].budget = people::Budget::AsAllowed { cap: Some(250) };
    let chat = assigned_chat(
        &mut world,
        92,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) },
        ),
    );
    let (_, producer) = pushed_change(&mut world, &chat, 95);
    finish_producer(&mut world, &producer, forge_world::REPO);
    let landing = await_prepare(&mut world);
    answer_prepare(&mut world);
    for _ in 0..PAIR_TICKS {
        tick(&mut world);
        if world.events.is_empty()
            && world.pending.is_empty()
            && world.store.idle()
            && world.root.quiescent()
            && task_row(&world, landing).is_some_and(|row| row.phase == tasks::Phase::Active(tasks::Active::Idle))
            && world.root.forge().landing(landing).is_some_and(|row| {
                row.follows().iter().any(|follow| follow.entry.run.is_some_and(|mark| mark.clock.is_some()))
            })
        {
            break;
        }
    }
    world.drain_cut();
    assert!(world.root.quiescent());
    assert_eq!(task_row(&world, landing).expect("landing task").phase, tasks::Phase::Active(tasks::Active::Idle));
    let reads::Answer::Document(document) = world.party_read(reads::Read::Task { task: landing }) else {
        panic!("a task document for the proving landing")
    };
    let documents::Document::Task(document) = *document else { panic!("task document") };
    let [wait] = document.waits.as_slice() else { panic!("one gate wait: {:?}", document.waits) };
    assert_eq!(wait.kind, WaitKind::Step);
    let WaitObject::Procedure { step, things } = &wait.object else { panic!("procedure wait") };
    assert_eq!(*step, LANDING_RUN);
    let [gate, run] = things.as_slice() else { panic!("gate and run: {things:?}") };
    assert_eq!((gate.what, gate.number, gate.owner), (THING_GATE, 0, None));
    assert_eq!((run.what, run.owner), (THING_RUN, None));
    assert_ne!(run.number, 0);
    assert!(matches!(wait.bound, Bound::At { at, then: AtBound::Hold } if at > world.env.wall));
    await_landed(&mut world, landing);
    world.close();
}
