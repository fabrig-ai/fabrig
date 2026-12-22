//! The member's goal hears every committed transition.
use super::*;
use temper_engine_domain_world::observed_run::ObservedRun;
use temper_protocol_worker_wire::v1::Record as WorkerRecord;

fn produced_goal_with_checks(passes: u32) -> (World, u64, u64) {
    produced_goal_in(StoryLimits { turn: true, dispatch_passes: Some(passes), ..StoryLimits::default() })
}

const GATE_TESTS: &str = "test suite first\ntest suite second\n";

fn produced_goal_in(limits: StoryLimits) -> (World, u64, u64) {
    let report_path = limits.dispatch_tests;
    let world = World::configured_limits(true, true, false, 1000, Gate::default(), None, limits);
    let (mut world, goal, producer, _) = change_world_in(world, Change { tracked: true, ..Change::default() });
    world.send(hello_prepare(2));
    let tasks::Party::Task(change) = live_task(&world, producer.task).requester else { panic!("change requester") };
    push_change(&mut world, &producer, b"org/repo");
    if let Some(path) = report_path {
        let branch = producer.workspace.repositories[0].push.as_ref().expect("producer branch");
        world.run_push_edit(&producer, branch, path, GATE_TESTS.as_bytes(), 1);
    }
    fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"other", b"base moved", 2)
        .expect("base moves");
    finish_producer(&mut world, &producer, forge_world::REPO);
    (world, goal.task, change)
}
fn hex(commit: &[u8; 32]) -> String {
    String::from_utf8(engine::commit_text(commit).into_vec()).expect("hex commit")
}
pub(super) fn news(world: &World, goal: u64, landing: u64) -> Vec<String> {
    let prefix = format!("landing {landing}: ");
    let mut lines: Vec<_> = world
        .store
        .rows
        .values()
        .filter_map(|record| {
            let Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Activity(row))) = record else {
                return None;
            };
            if row.task != goal {
                return None;
            }
            let tasks::Line::Heard(message) = &row.line else { return None };
            if !matches!(message.kind, tasks::MessageKind::News { .. }) || !message.words.starts_with(prefix.as_bytes())
            {
                return None;
            }
            Some((row.position, String::from_utf8(message.words.to_vec()).expect("landing news")))
        })
        .collect();
    lines.sort_by_key(|(position, _)| *position);
    lines.into_iter().map(|(_, words)| words).collect()
}
fn candidate_repair() -> (World, u64, ObservedRun) {
    let (mut world, _, change) = produced_goal_with_checks(0);
    for _ in 0..1200 {
        world.prepare_tick();
        if world.assigned.iter().any(|run| {
            task_row(&world, run.task).is_some_and(|row| row.spec.words.starts_with(b"Repair landing gate 0 at "))
        }) {
            break;
        }
    }
    let repair = world
        .assigned
        .iter()
        .find(|run| {
            task_row(&world, run.task).is_some_and(|row| row.spec.words.starts_with(b"Repair landing gate 0 at "))
        })
        .unwrap_or_else(|| {
            panic!(
                "candidate failure assigned a repair: {:?}",
                world
                    .assigned
                    .iter()
                    .map(|run| task_row(&world, run.task).map(|row| &row.spec.words))
                    .collect::<Vec<_>>()
            )
        })
        .clone();
    (world, change, repair)
}

#[test]
fn a_real_candidate_failure_delegates_an_own_head_repair_with_its_run_and_jobs() {
    use temper_engine_domain_forge_change::{Repair, State};

    let (world, change, repair) = candidate_repair();
    let row = super::super::light_rules::change_row(&world, change);
    let own_head = row.change.last_head.expect("own head");
    let State::Repairing { why: Repair::LandingAt { candidate, .. }, .. } = row.change.state else {
        panic!("a candidate repair: {:?}", row.change.state);
    };
    assert_ne!(candidate, own_head);
    let receipt = world
        .store
        .rows
        .values()
        .find_map(|record| {
            let Record::Forge { row } = record else { return None };
            let forge_top::Stored::Receipt { receipt, .. } = row.as_ref() else { return None };
            (!receipt.passed && receipt.candidate == candidate).then_some(receipt)
        })
        .expect("the failing candidate's receipt");
    let context = std::str::from_utf8(ci_words(&repair)).expect("failure context");
    let run = std::str::from_utf8(&receipt.run.url).expect("run link");
    let base = hex(&receipt.base.expect("candidate's base"));
    let job = receipt.jobs.first().expect("failed job");
    let job = std::str::from_utf8(&job.name).expect("job name");
    let logs = std::str::from_utf8(&receipt.logs).expect("retained log");
    let log_end = logs.lines().rfind(|line| !line.is_empty()).expect("log end");
    for evidence in [run, &hex(&candidate), &base, job, log_end] {
        assert!(!evidence.is_empty() && context.contains(evidence), "the repair receives {evidence}: {context}");
    }
    assert!(
        matches!(&repair.workspace.repositories[0].start, engine::ForgeStart::Branch(branch) if *branch == row.branch)
    );
}

fn reported_failure() -> (World, u64, ObservedRun, forge_top::Receipt) {
    let (mut world, _, change) = produced_goal_in(StoryLimits {
        turn: true,
        dispatch_by_test: true,
        dispatch_tests: Some(b"failures"),
        ..StoryLimits::default()
    });
    let repair = wait_for_landing_repair(&mut world, change, None);
    let receipt = world
        .store
        .rows
        .values()
        .find_map(|record| {
            let Record::Forge { row } = record else { return None };
            let forge_top::Stored::Receipt { receipt, .. } = row.as_ref() else { return None };
            (!receipt.passed).then(|| receipt.clone())
        })
        .expect("failed receipt");
    (world, change, repair, receipt)
}

fn wait_for_landing_repair(world: &mut World, change: u64, after: Option<u64>) -> ObservedRun {
    for _ in 0..1200 {
        world.prepare_tick();
        if let Some((child, temper_engine_domain_forge_change::Delegate::Repair(_))) =
            super::light_rules::change_row(world, change).delegate
            && Some(child) != after
            && let Some(run) = world.assigned.iter().find(|run| run.task == child)
        {
            return run.clone();
        }
    }
    panic!(
        "expected a landing repair after {after:?}: {:?}",
        super::light_rules::change_row(world, change).change.state
    );
}

#[test]
fn a_later_landing_reuses_a_failed_receipt_without_dispatching_again() {
    let (mut world, change, first, receipt) = reported_failure();
    let branch = first.workspace.repositories[0].push.as_ref().expect("repair branch");
    // The gate ignores docs, so this delivery makes a new commit but not a new check key.
    world.run_push_edit(&first, branch, b"docs/guide.md", b"Explain the change", 1);
    finish_producer(&mut world, &first, forge_world::REPO);
    let second = wait_for_landing_repair(&mut world, change, Some(first.task));
    let row = super::light_rules::change_row(&world, change);
    let Some((
        _,
        temper_engine_domain_forge_change::Delegate::Repair(temper_engine_domain_forge_change::Repair::LandingAt {
            candidate,
            ..
        }),
    )) = row.delegate
    else {
        panic!("candidate repair: {:?}", row.delegate);
    };
    assert_ne!(candidate, receipt.candidate);
    let dispatches = world.writes.iter().filter(|write| matches!(write, api::Write::Dispatch { .. })).count();
    assert_eq!(dispatches, 1, "the later landing reused the failure, without a new dispatch");
    let brief = std::str::from_utf8(ci_words(&second)).expect("the recipient's CI section");
    let link = std::str::from_utf8(&receipt.run.url).expect("the original run link");
    let base = receipt.base.expect("the original run's base");
    for evidence in [link, &hex(&receipt.candidate), &hex(&base)] {
        assert!(brief.contains(evidence), "the second repair is missing original run evidence {evidence}: {brief}");
    }
    for key in GATE_TESTS.lines() {
        assert!(brief.contains(key), "the second repair receives the original failed test {key}: {brief}");
    }
}

#[test]
fn a_landing_repair_reads_gate_checks_at_its_head_and_candidate_and_follows_the_job_pin() {
    use super::super::change_tool::named_read;
    let (mut world, change, repair) = candidate_repair();
    let row = super::super::light_rules::change_row(&world, change);
    let head = row.change.last_head.expect("change head");
    let (_, temper_engine_domain_forge_change::Delegate::Repair(why)) = row.delegate.expect("repair") else {
        panic!("repair delegate")
    };
    let temper_engine_domain_forge_change::Repair::LandingAt { candidate, .. } = why else {
        panic!("candidate repair")
    };
    let failure = world
        .store
        .rows
        .values()
        .find_map(|record| match record {
            Record::Forge { row } => match row.as_ref() {
                forge_top::Stored::Receipt { receipt, .. } if receipt.candidate == candidate && !receipt.passed => {
                    Some(receipt.clone())
                }
                _ => None,
            },
            Record::Core(_) => None,
        })
        .expect("receipt");
    assert_ne!(head, failure.candidate);
    let job = failure.jobs.first().expect("failed job");
    let expected_pin = format!(
        "read_ci what=job commit {} run {} job {} attempt {}",
        hex(&failure.candidate),
        failure.run.id,
        job.job,
        job.attempt
    );
    let expected_status = format!("temper/gate/{}: failed", String::from_utf8_lossy(&job.name));
    let tasks::Party::Task(goal) = live_task(&world, change).requester else { panic!("goal") };
    let chat = world.assigned.iter().rev().find(|run| run.task == goal).expect("goal run").clone();
    for (index, commit) in [head, failure.candidate].into_iter().enumerate() {
        let raw_head = u64::from_be_bytes(commit[8..16].try_into().unwrap());
        world.external(
            1,
            raw::Op::Write(raw::Write::Status {
                commit: raw_head,
                context: b"own-check".as_slice().into(),
                state: raw::Check::Passed,
                description: Box::new([]),
                link: Box::new([]),
            }),
        );
        let input = format!(r#"{{"commit":"{}"}}"#, hex(&commit));
        let own = named_read(&mut world, &chat, 500 + u32::try_from(index).unwrap(), b"read_checks", input.as_bytes());
        let engine::CallAnswer::ForgeRead(ref own_result) = own else { panic!("forge checks") };
        let Ok(skein_forge::api::Answer::Checks(ref own_statuses)) = **own_result else { panic!("checks") };
        let checks =
            named_read(&mut world, &repair, 600 + u32::try_from(index).unwrap(), b"read_checks", input.as_bytes());
        let engine::CallAnswer::ForgeRead(ref result) = checks else { panic!("forge checks") };
        let Ok(skein_forge::api::Answer::Checks(ref statuses)) = **result else { panic!("checks") };
        assert!(!own_statuses.is_empty(), "the forge has the commit's own checks");
        assert_eq!(&statuses[..own_statuses.len()], own_statuses.as_ref());
        assert_eq!(statuses.len(), own_statuses.len() + failure.jobs.len());
        let rendered = temper_engine_smith::answer(&checks);
        let text = std::str::from_utf8(rendered.text()).expect("checks text");
        assert!(text.contains(&expected_status), "{text}");
        assert!(text.contains(std::str::from_utf8(&failure.run.url).unwrap()), "{text}");
        let pin = text.lines().find(|line| *line == expected_pin).expect("candidate job pin");
        let pin = pin.strip_prefix("read_ci what=job ").expect("job read");
        let fields: Vec<_> = pin.split_ascii_whitespace().collect();
        let input =
            format!(r#"{{"head":"{}","run":{},"job":{},"attempt":{}}}"#, fields[1], fields[3], fields[5], fields[7]);
        let answer =
            named_read(&mut world, &repair, 510 + u32::try_from(index).unwrap(), b"read_job", input.as_bytes());
        let rendered = temper_engine_smith::answer(&answer);
        assert!(!rendered.error(), "{answer:?}");
        assert!(rendered.text().ends_with(b"failing check test 3\n"), "{}", String::from_utf8_lossy(rendered.text()));
    }
    let other = format!(r#"{{"commit":"{}"}}"#, hex(&failure.base.expect("round base")));
    let ordinary = named_read(&mut world, &chat, 520, b"read_checks", other.as_bytes());
    let repair_checks = named_read(&mut world, &repair, 620, b"read_checks", other.as_bytes());
    assert_eq!(repair_checks, ordinary, "another commit gets only forge checks");
}

fn joined_batch() -> (World, ObservedRun, Vec<u64>) {
    let mut world = World::configured_limits(
        true,
        true,
        false,
        1000,
        Gate::default(),
        None,
        StoryLimits {
            scripted_ways: true,
            goal_files: temper_engine_domain_world::starting::MAIN_GOAL,
            turn: true,
            // The provider and store retain room for the held three-member batch.
            landing_members: Some(3),
            batch: Some(3),
            ..StoryLimits::default()
        },
    )
    .with_landing_batch(1)
    .with_landing_held(true);
    world.adopt();
    world.send(protocol::hello_with(
        Token::new(7),
        0,
        2,
        jig_domain_link::Bounds { message_bytes: 256, ..protocol::bounds() },
        Box::new([]),
    ));
    let mut changes = Vec::new();
    let goal = walking::goal(
        &mut world,
        92,
        b"make three fixes",
        jig_test_profile::fixtures::Goal { budget: 200, priority: 3, deadline: None },
    );
    for call in [94, 95, 96] {
        changes.push(ready_goal_change(&mut world, &goal, call));
    }
    world.advance_ticks(600);
    assert!(landing_rows(&world).is_empty(), "full room leaves all three waiting");
    for change in &changes {
        assert!(matches!(
            super::light_rules::change_row(&world, *change).change.state,
            temper_engine_domain_forge_change::State::Ready { .. }
        ));
    }
    restart_waiting_batch(&mut world, 3, &changes);
    for _ in 0..600 {
        world.tick();
        if !landing_rows(&world).is_empty() {
            break;
        }
    }
    assert!(!landing_rows(&world).is_empty(), "restart forms the waiting batch");
    (world, goal, changes)
}

fn ready_goal_change(world: &mut World, goal: &engine::Assignment, call: u64) -> u64 {
    let answer = change_tool::change(world, goal, call, None, b"Small fix");
    let engine::CallAnswer::Delegated(made) = answer else { panic!("start change: {answer:?}") };
    let change = made[0].task;
    for _ in 0..600 {
        if world
            .assigned
            .iter()
            .any(|run| task_row(world, run.task).is_some_and(|row| row.requester == tasks::Party::Task(change)))
        {
            break;
        }
        world.tick();
    }
    let producer = world
        .assigned
        .iter()
        .find(|run| task_row(world, run.task).is_some_and(|row| row.requester == tasks::Party::Task(change)))
        .expect("producer")
        .clone();
    push_change(world, &producer, b"org/repo");
    finish_producer(world, &producer, forge_world::REPO);
    world.advance_ticks(100);
    change
}

#[test]
fn a_batch_request_grants_every_prefix_and_each_goal_hears_its_own_prefix() {
    let (mut world, goal, changes) = joined_batch();
    world.manual_prepare_jobs();
    world.send(protocol::hello_with(
        Token::new(7),
        0,
        2,
        jig_domain_link::Bounds { message_bytes: 256, ..protocol::bounds() },
        Box::new([]),
    ));
    for _ in 0..800 {
        world.tick();
        if !world.jobs.is_empty() {
            break;
        }
    }
    let job = world.jobs.first().expect("one stack prepare");
    let task = job.workspace.expect("workspace").workstream;
    let row = landing_rows(&world).into_iter().find(|row| row.landing.task == task).expect("landing");
    let branches: Vec<_> = row.landing.members.iter().map(|m| m.branch.clone()).collect();
    let spec = temper_protocol_worker_wire::v1::JobSpec::decode(
        &temper_protocol_worker_wire::v1::CEILINGS,
        &mut skein_lib::Reader::new(&job.spec),
    )
    .expect("job spec");
    let request: serde_json::Value = serde_json::from_slice(spec.request.as_ref()).expect("worker request");
    assert_eq!(request["from"], hex(&row.landing.members[0].base.expect("base")));
    let members = request["members"].as_array().expect("members");
    assert_eq!(members.len(), 3);
    for (index, member) in members.iter().enumerate() {
        assert_eq!(member["number"], index + 1);
        assert_eq!(member["prefix"], String::from_utf8_lossy(&branches[index]).as_ref());
    }
    assert_eq!(
        world.job_workspaces.get(&job.run.raw()).expect("typed items").repositories[0].prefixes.as_ref(),
        branches
    );
    for branch in &branches {
        assert!(world.store.rows.values().any(|record| matches!(record, Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Writer(slot))) if matches!(slot.writer, tasks::Writer::Run { .. }) && slot.resource.path.last().is_some_and(|last| *last == *branch))));
    }
    world.automatic_prepare_jobs();
    for _ in 0..2400 {
        world.tick();
        if ended(&world, task) && changes.iter().all(|change| ended(&world, *change)) {
            break;
        }
    }
    assert!(ended(&world, task), "batch procedure ends");
    let row = landing_rows(&world).into_iter().find(|row| row.landing.task == task).expect("landed batch");
    let top = row.landing.members[2].landed.expect("top landed");
    let lines = news(&world, goal.task, task);
    for (index, member) in row.landing.members.iter().enumerate() {
        let prefix = member.landed.expect("member landed");
        let proving = format!(
            "landing {task}: change {} proving at {} on {}{}",
            member.change,
            hex(&prefix),
            hex(&member.base.expect("base")),
            if index == 2 { String::new() } else { format!(", under {}", hex(&top)) }
        );
        assert_eq!(lines.iter().filter(|line| **line == proving).count(), 1, "{proving}: {lines:?}");
        assert_eq!(
            lines
                .iter()
                .filter(|line| **line == format!("landing {task}: change {} landed at {}", member.change, hex(&prefix)))
                .count(),
            1
        );
        assert!(world.fake.branch(b"org/repo", &member.branch).is_none(), "prefix released");
    }
    let tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report { words, .. })) =
        &task_row(&world, task).expect("ended").phase
    else {
        panic!("landing report")
    };
    for member in &row.landing.members {
        assert!(String::from_utf8_lossy(words).contains(&hex(&member.landed.expect("prefix"))));
    }
}
