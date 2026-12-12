//! A range's kept forge job identities (temper/docs/design/domain/after-landing-runs.md, 3).
use super::*;
use forge_top::{LoggedVerdict, ReceiptJob, ReceiptRun, TierAttempt, TierAttemptPart, TierExecution, TierJobOutcome};

pub(super) fn offset_run_ids(world: &mut World) {
    // One unrelated push creates a forge-wide run id, without spending a
    // repository run number in org/repo.
    fake::repository(
        &mut world.fake,
        &world.fake_env.limits,
        raw::Setup {
            id: 3,
            name: b"org/other".as_slice().into(),
            default: b"main".as_slice().into(),
            tree: Box::new([]),
            labels: Box::new([]),
            workflows: Box::new([]),
            protection: None,
            hooked: false,
            checks: raw::Checks {
                sequence: None,
                head_pace: Box::new([]),
                contexts: Box::new([b"check".as_slice().into()]),
                cues: Box::new([]),
                latency_min: Duration::ZERO,
                latency_max: Duration::ZERO,
                silent: 0,
                passes: 1000,
                reruns: 0,
                cue: None,
            },
        },
    );
    fake::advance(&mut world.fake, &world.fake_env, b"org/other", b"main", b"file", b"other run", 1)
        .expect("run in the second repository");
}

pub(super) struct CompletedJob {
    pub run: raw::Run,
    pub job: raw::Job,
}

// Read while the fake still retains the run, independently of Temper's log.
pub(super) fn completed_job(world: &World, run: &raw::Run) -> CompletedJob {
    let raw::Answer::Jobs(jobs) = world
        .fake
        .inspect(&world.fake_env.limits, b"org/repo", &raw::Read::Jobs { run: run.id })
        .expect("forge jobs by API run id")
    else {
        panic!("run jobs")
    };
    let [job] = jobs.as_ref() else { panic!("one job in the fixture's workflow") };
    CompletedJob { run: run.clone(), job: job.clone() }
}

fn expected_attempt(entry: &CompletedJob, part: TierAttemptPart, commit: skein_forge::api::Commit) -> TierAttempt {
    let CompletedJob { run, job } = entry;
    assert_ne!(run.id, run.number);
    assert_ne!(job.id, u64::from(job.index));
    assert_eq!(job.conclusion, Some(raw::Conclusion::Failure));
    TierAttempt {
        tier: b"slow".as_slice().into(),
        run: 2,
        part,
        execution: TierExecution {
            run: ReceiptRun {
                id: run.id,
                number: run.number,
                url: tier_runs::run_url(run).into_bytes().into_boxed_slice(),
            },
            commit,
        },
        job: ReceiptJob { job: job.id, attempt: job.attempt, name: job.name.clone() },
        outcome: TierJobOutcome::Failed,
    }
}

pub(super) fn red_with_jobs() -> (World, engine::Assignment, [u64; 3], u64, [CompletedJob; 4]) {
    let mut world = tier_runs::world(false, Tier::default());
    offset_run_ids(&mut world);
    let (world, chat) = start_chat(world);
    let mut jobs = Vec::new();
    let (world, landings, task) = red_range_in(world, &chat, Some(&mut jobs));
    jobs.sort_by_key(|entry| entry.run.number);
    (world, chat, landings, task, jobs.try_into().unwrap_or_else(|_| panic!("baseline and three parts")))
}

#[test]
fn tier_parts_keep_distinct_api_job_ids_and_the_verdict_keeps_the_whole_run() {
    let (mut world, _, [cleared, blamed, tip], task, [_, whole, rerun, probe]) = red_with_jobs();
    let tip = merge(&world, tip);
    let blamed = merge(&world, blamed);
    let cleared = merge(&world, cleared);
    let expected = [
        expected_attempt(&whole, TierAttemptPart::Whole, tip),
        expected_attempt(&rerun, TierAttemptPart::Rerun, tip),
        expected_attempt(&probe, TierAttemptPart::Probe, blamed),
    ];
    assert_evidence(&world, task, cleared, blamed, &expected);
    until(&mut world, LANDING_TICKS, "restart cut", restart_cut);
    world.restart_same();
    until(&mut world, LANDING_TICKS, "restored", restart_cut);
    assert_evidence(&world, task, cleared, blamed, &expected);
}

fn assert_evidence(
    world: &World,
    task: u64,
    cleared: skein_forge::api::Commit,
    blamed: skein_forge::api::Commit,
    expected: &[TierAttempt; 3],
) {
    let log = log(world);
    assert_eq!(log.attempts.iter().filter(|a| a.run == 2).collect::<Vec<_>>(), expected.iter().collect::<Vec<_>>());
    for (commit, red) in [(cleared, false), (blamed, true)] {
        let landing = log.landings.iter().find(|landing| landing.commit == commit).expect("logged landing");
        let verdict = &landing.tiers[0].verdict;
        let whole = match verdict {
            LoggedVerdict::Red { run: 2, whole, .. } if red => whole,
            LoggedVerdict::Cleared { run: 2, whole } if !red => whole,
            other => panic!("unexpected verdict {other:?}"),
        };
        assert_eq!(whole.as_ref(), Some(&expected[0].execution));
    }
    let words = execution_words(world, task);
    for (attempt, label) in expected.iter().zip(["Judged run", "Failed-test rerun", "Bisection probe"]) {
        let run = attempt.execution.run.id;
        let commit = forge_top::commit_text(&attempt.execution.commit);
        let commit = std::str::from_utf8(&commit).expect("hex commit");
        let name = std::str::from_utf8(&attempt.job.name).expect("fixture job name");
        let job = attempt.job.job;
        let line = format!(
            "{label} job {name}: attempt 1 failed; read_ci what=job commit={commit} run={run} job={job} attempt=1"
        );
        assert_eq!(
            words.lines().filter(|part| *part == line).count(),
            1,
            "missing or repeated job line: {line}\n{words}"
        );
    }
}

fn log(world: &World) -> &forge_top::LandingLog {
    let key = Key::Forge(forge_top::Key::LandingLog { repository: forge_world::REPO });
    let Record::Forge { row } = world.store.rows.get(&key).expect("landing log") else { panic!("forge record") };
    let forge_top::Stored::LandingLog(log) = row.as_ref() else { panic!("landing log") };
    log
}

#[test]
fn a_tier_judges_when_its_job_words_exceed_the_task_spec_ceiling() {
    const SPEC_BYTES: usize = 4096;
    let (mut world, _) = chat_world(false, Tier { long_job_names: true, ..Tier::default() });
    assert_eq!(usize::try_from(world.env.limits.tasks.spec_bytes).expect("spec bound"), SPEC_BYTES);
    until(&mut world, LANDING_TICKS, "tier task attached", |world| tier(world).task.is_some());
    let number = tier(&world).task.expect("baseline tier task");
    let tip = tier(&world).record.run.as_ref().expect("baseline execution").tip;
    until(&mut world, RUN_TICKS, "job words bounded and acknowledged while the tier still lives", |world| {
        tier(world).task == Some(number)
            && tier(world).job_observations.is_empty()
            && execution_words(world, number).contains("more job attempts")
    });
    until(&mut world, LANDING_TICKS, "bounded tier judged", |world| {
        tier(world).record.sequence == 1 && tier(world).posting.is_none()
    });
    tier_done(&world, 1, "Tier slow run 1: green, cleared 0 landings");
    let task = task(&world, number);
    let words = std::str::from_utf8(&task.spec.words).expect("task spec words");
    let parameter_bytes: usize = task
        .spec
        .parameters
        .iter()
        .map(|parameter| match parameter {
            tasks::Parameter::Bytes { value, .. } => value.len(),
            tasks::Parameter::Number { .. } | tasks::Parameter::Resource { .. } => 0,
        })
        .sum();
    assert!(words.len() + parameter_bytes <= SPEC_BYTES);
    let attempts = &log(&world).attempts;
    assert_eq!(attempts.len(), 16, "cutting task words does not cut the landing log");
    assert!(attempts.iter().all(|attempt| attempt.job.name.len() == 256));
    let shown = words.lines().filter(|line| line.starts_with("Judged run job ")).count();
    assert!(shown > 0 && shown < attempts.len());
    let tip = forge_top::commit_text(&tip);
    let tip = std::str::from_utf8(&tip).expect("hex tip");
    assert!(
        words.ends_with(&format!(
            "and {} more job attempts; read_ci what=checks commit={tip}\n",
            attempts.len() - shown
        )),
        "{words}"
    );
}
