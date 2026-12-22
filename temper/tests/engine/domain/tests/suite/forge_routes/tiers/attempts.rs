//! A range's kept forge job identities.
use super::*;
use forge_top::{LoggedVerdict, TierAttemptPart};
use temper_engine_domain_world::observed_run::ObservedRun;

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

pub(super) fn red_with_jobs() -> (World, ObservedRun, [u64; 3], u64, [CompletedJob; 4]) {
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
        (TierAttemptPart::Whole, tip, whole),
        (TierAttemptPart::Rerun, tip, rerun),
        (TierAttemptPart::Probe, blamed, probe),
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
    expected: &[(TierAttemptPart, skein_forge::api::Commit, CompletedJob); 3],
) {
    let log = log(world);
    let words = execution_words(world, task);
    let [(.., whole), _, _] = expected;
    for (part, commit, CompletedJob { run, job }) in expected {
        let mut attempts = log.attempts.iter().filter(|a| a.tier.as_ref() == b"slow" && a.run == 2 && a.part == *part);
        let attempt = attempts.next().expect("kept job for this part");
        assert!(attempts.next().is_none(), "one job for {part:?}");
        assert_eq!((attempt.execution.commit, attempt.execution.run.id), (*commit, run.id));
        assert_eq!((attempt.job.job, attempt.job.attempt), (job.id, job.attempt));

        let hex = forge_top::commit_text(commit);
        let hex = std::str::from_utf8(&hex).expect("hex commit");
        let pin = format!("; read_ci what=job commit={hex} run={} job={} attempt={}", run.id, job.id, job.attempt);
        assert_eq!(words.lines().filter(|line| line.ends_with(&pin)).count(), 1, "{pin}\n{words}");
    }
    for (commit, red) in [(cleared, false), (blamed, true)] {
        let landing = log.landings.iter().find(|landing| landing.commit == commit).expect("logged landing");
        let verdict = &landing.tiers.iter().find(|entry| entry.tier.as_ref() == b"slow").expect("slow tier").verdict;
        let execution = match verdict {
            LoggedVerdict::Red { run: 2, whole, .. } if red => whole,
            LoggedVerdict::Cleared { run: 2, whole } if !red => whole,
            other => panic!("unexpected verdict {other:?}"),
        };
        assert_eq!(execution.as_ref().map(|execution| execution.run.id), Some(whole.run.id));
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
    const WORKFLOW_JOBS: usize = 16;
    let (mut world, _) = chat_world(false, Tier { long_job_names: true, ..Tier::default() });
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
    let spec_bytes = usize::try_from(world.env.limits.tasks.spec_bytes).expect("spec bound");
    assert!(words.len() + parameter_bytes <= spec_bytes);
    let attempts = &log(&world).attempts;
    assert_eq!(attempts.len(), WORKFLOW_JOBS, "cutting task words does not cut the landing log");
    let shown = words.lines().filter(|line| line.starts_with("Judged run job ")).count();
    assert!(shown > 0 && shown < attempts.len());
    let checks = format!("read_ci what=checks commit={}", hex_commit(tip));
    assert!(words.lines().any(|line| line.contains("more job attempts") && line.ends_with(&checks)), "{words}");
}
