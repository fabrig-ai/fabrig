mod head_pace;

use super::*;
use crate::api::{Conclusion, ContextCue, Job, JobWait, Run, RunEvent, RunState, StepStatus};
use crate::image::Refusal;

const ORDER: &[&[u8]] = &[b"lint", b"unit", b"e2e"];

fn at(seconds: u64) -> Time {
    Time::from_nanos(Duration::from_secs(seconds).as_nanos())
}

fn fixed(seconds: u64) -> (Duration, Duration) {
    let span = Duration::from_secs(seconds);
    (span, span)
}

fn configured() -> (Config, Setup) {
    let zero = Duration::ZERO;
    let config = Config { limits: Limits { contexts: 3, ..LIMITS }, latency_min: zero, latency_max: zero, ..calm() };
    let mut setup = setup();
    setup.checks.contexts = names(ORDER);
    setup.checks.sequence = Some(Box::new([None, Some(fixed(0)), Some(fixed(7))]));
    setup.hooked = false;
    (config, setup)
}

fn advance(h: &mut Harness, path: &[u8], content: &[u8]) -> u64 {
    crate::advance(&mut h.domain, &h.env, REPOSITORY, MAIN, path, content, ENGINE).unwrap()
}

fn run(h: &Harness, head: u64) -> Run {
    let Answer::Runs(runs) =
        h.inspect(&Read::Runs { workflow: None, commit: Some(head), number: None, page: 1, limit: 2 }).unwrap()
    else {
        panic!("runs")
    };
    let [run] = runs.as_ref() else { panic!("one run for the head") };
    run.clone()
}

fn jobs(h: &Harness, run: u64) -> Box<[Job]> {
    let Answer::Jobs(jobs) = h.inspect(&Read::Jobs { run }).unwrap() else { panic!("jobs") };
    jobs
}

fn assert_checks(h: &Harness, head: u64, expected: &[Check]) {
    let run = run(h, head);
    let jobs = jobs(h, run.id);
    let Answer::Checks(checks) = h.inspect(&Read::Checks { commit: head }).unwrap() else { panic!("checks") };
    assert_eq!(checks.len(), expected.len());
    assert_eq!(jobs.len(), expected.len());
    for (job, &want) in jobs.iter().zip(expected) {
        let mut found = false;
        for check in &checks {
            if check.status.context == job.name {
                assert_eq!(check.status.state, want, "context {:?}", job.name);
                let reference = match want {
                    Check::Pending | Check::Failed => Some(JobRef { run: job.run, job: job.id, attempt: job.attempt }),
                    Check::Passed | Check::Skipped => None,
                };
                assert_eq!(check.job, reference);
                found = true;
            }
        }
        assert!(found, "a status for every context in the run");
    }
}

fn assert_job(h: &Harness, job: &Job, need: Option<&[u8]>, wait: Option<JobWait>, conclusion: Option<Conclusion>) {
    let Answer::Job { job: read, steps } = h.inspect(&Read::Job { job: job.id }).unwrap() else { panic!("job") };
    assert_eq!(&read, job);
    assert_eq!(steps, job.steps);
    if let Some(need) = need {
        assert_eq!(job.needs, names(&[need]));
    } else {
        assert!(job.needs.is_empty());
    }
    assert_eq!((job.wait, job.conclusion), (wait, conclusion));
    if wait.is_some() {
        assert_eq!(job.state, RunState::Running);
        assert!(steps.is_empty());
        assert_eq!(
            h.inspect(&Read::Log { job: job.id, attempt: job.attempt, step: None }),
            Err(Error::Missing(What::Job))
        );
    } else if conclusion.is_none() {
        assert_eq!(job.state, RunState::Running);
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[1].status, StepStatus::Running);
    } else {
        assert_eq!(job.state, RunState::Completed);
    }
}

#[test]
fn a_sequence_starts_one_job_at_a_time_and_only_the_marked_heads_e2e_fails() {
    use Check::{Failed, Passed, Pending};
    let (config, mut setup) = configured();
    setup.checks.cues =
        Box::new([ContextCue { context: copy_of(b"e2e"), cue: Cue::Declared { path: copy_of(b".ci/e2e") } }]);
    let mut h = Harness::with(config, setup);
    let marked = advance(&mut h, b".ci/e2e", b"fail\n");
    let id = run(&h, marked).id;
    h.until(at(4));
    assert_checks(&h, marked, &[Pending, Pending, Pending]);
    let queued = jobs(&h, id);
    assert_job(&h, &queued[0], None, None, None);
    assert_job(&h, &queued[1], Some(b"lint"), Some(JobWait::Needs), None);
    assert_job(&h, &queued[2], Some(b"unit"), Some(JobWait::Needs), None);
    assert_eq!(h.domain.next_deadline(), Some(at(5)), "lint inherits five seconds");

    h.env.now = at(5);
    fire(&mut h.domain, &h.env, &mut h.out);
    assert_checks(&h, marked, &[Passed, Pending, Pending]);
    let started = jobs(&h, id);
    assert_job(&h, &started[0], None, None, Some(Conclusion::Success));
    assert_job(&h, &started[1], Some(b"lint"), None, None);
    assert_job(&h, &started[2], Some(b"unit"), Some(JobWait::Needs), None);
    assert_eq!(h.domain.next_deadline(), Some(at(5)), "unit's override is zero, not inherited");
    h.until(at(11));
    assert_checks(&h, marked, &[Passed, Passed, Pending]);
    assert_job(&h, &jobs(&h, id)[2], Some(b"unit"), None, None);
    assert_eq!(h.domain.next_deadline(), Some(at(12)));
    h.until(at(12));
    assert_checks(&h, marked, &[Passed, Passed, Failed]);
    assert_eq!(run(&h, marked).conclusion, Some(Conclusion::Failure));
    assert_eq!(h.domain.next_deadline(), None);

    let clean =
        crate::commit_tree(&mut h.domain, &h.env.limits, Some(marked), None, files(&[(b"README", b"clean")]), b"")
            .unwrap();
    h.push(ENGINE, MAIN, clean).unwrap();
    h.settle();
    assert_checks(&h, clean, &[Passed, Passed, Passed]);
    assert_checks(&h, marked, &[Passed, Passed, Failed]);
}

#[test]
fn failed_and_skipped_predecessors_release_their_successors_and_declared_phases() {
    use Check::{Failed, Passed, Pending, Skipped};
    for (rule, end) in [(b"wait 4s pull-file x".as_slice(), 13), (b"wait 4s run 2s pull-file x", 9)] {
        let (config, mut setup) = configured();
        setup.checks.sequence = Some(Box::new([None, Some(fixed(6)), Some(fixed(7))]));
        setup.checks.cues = Box::new([
            ContextCue { context: copy_of(b"lint"), cue: Cue::Declared { path: copy_of(b".ci/lint") } },
            ContextCue { context: copy_of(b"unit"), cue: Cue::Declared { path: copy_of(b".ci/unit") } },
        ]);
        let mut h = Harness::with(config, setup);
        let head = h.commit(FIRST, &[(b".ci/lint", b"run 3s fail"), (b".ci/unit", rule)]);
        h.push(ENGINE, b"work", head).unwrap();
        let id = run(&h, head).id;
        assert_eq!(h.domain.next_deadline(), Some(at(3)), "declared run replaces inherited pace");
        assert_job(&h, &jobs(&h, id)[1], Some(b"lint"), Some(JobWait::Needs), None);
        h.until(at(3));
        assert_checks(&h, head, &[Failed, Pending, Pending]);
        assert_eq!(run(&h, head).wait, Some(JobWait::Runner));
        assert_job(&h, &jobs(&h, id)[1], Some(b"lint"), Some(JobWait::Runner), None);
        assert_job(&h, &jobs(&h, id)[2], Some(b"unit"), Some(JobWait::Needs), None);
        assert_eq!(h.domain.next_deadline(), Some(at(7)), "wait starts after lint ends");
        h.until(at(7));
        assert_job(&h, &jobs(&h, id)[1], Some(b"lint"), None, None);
        assert_eq!(h.domain.next_deadline(), Some(at(end)), "explicit run, or unit's override after wait");
        h.until(at(end));
        assert_checks(&h, head, &[Failed, Skipped, Pending]);
        assert_job(&h, &jobs(&h, id)[2], Some(b"unit"), None, None);
        h.until(at(end + 7));
        assert_checks(&h, head, &[Failed, Skipped, Passed]);
        assert_eq!(run(&h, head).conclusion, Some(Conclusion::Failure));
    }
}

#[test]
fn seeded_sequence_draws_replay_after_restoring_a_partly_elapsed_job() {
    use Check::{Passed, Pending};
    let (config, mut setup) = configured();
    let override_range = Some((Duration::from_secs(4), Duration::from_secs(5)));
    setup.checks.sequence = Some(Box::new([None, override_range, override_range]));
    setup.checks.latency_min = Duration::from_secs(2);
    setup.checks.latency_max = Duration::from_secs(3);
    setup.checks.cue = Some(Cue::Message { fail: copy_of(b"never") });
    let mut original = Harness::with(config.clone(), setup.clone());
    let mut replay = Harness::with(config.clone(), setup.clone());
    let head = advance(&mut original, b"README", b"range");
    assert_eq!(advance(&mut replay, b"README", b"range"), head);
    original.env.now = at(1);
    fire(&mut original.domain, &original.env, &mut original.out);
    let image = original.domain.image().unwrap();
    let mut restored = Harness::with(config.clone(), setup);
    restored.domain = Domain::from_image(&config, &image).unwrap();
    let id = run(&original, head).id;
    assert_eq!(jobs(&original, id), jobs(&restored, id));
    assert_checks(&restored, head, &[Pending, Pending, Pending]);
    assert_job(&restored, &jobs(&restored, id)[2], Some(b"unit"), Some(JobWait::Needs), None);

    for (deadline, states) in [
        (2_016_788_294, [Passed, Pending, Pending]),
        (6_599_718_587, [Passed, Passed, Pending]),
        (10_849_150_109, [Passed, Passed, Passed]),
    ] {
        let continued = Time::from_nanos(deadline);
        let resumed = Time::from_nanos(deadline - at(1).as_nanos());
        for (h, at) in [(&mut original, continued), (&mut replay, continued), (&mut restored, resumed)] {
            assert_eq!(h.domain.next_deadline(), Some(at));
            h.until(at);
            assert_checks(h, head, &states);
        }
        assert_eq!(jobs(&original, id), jobs(&restored, id));
    }
    assert_eq!(restored.domain.next_deadline(), None);
}

#[test]
fn a_silent_sequence_job_never_releases_the_next_job() {
    let (config, mut setup) = configured();
    setup.checks.silent = 1000;
    let mut h = Harness::with(config, setup);
    let head = advance(&mut h, b"README", b"silent");
    assert_eq!(h.domain.next_deadline(), None);
    h.until(at(60));
    let run = run(&h, head);
    let jobs = jobs(&h, run.id);
    assert_checks(&h, head, &[Check::Pending; 3]);
    assert_job(&h, &jobs[0], None, None, None);
    assert_job(&h, &jobs[1], Some(b"lint"), Some(JobWait::Needs), None);
    assert_job(&h, &jobs[2], Some(b"unit"), Some(JobWait::Needs), None);
}

#[test]
fn cancelling_commit_ci_cancels_the_active_and_blocked_jobs_without_timers() {
    let (config, mut setup) = configured();
    setup.checks.sequence = Some(Box::new([None, Some(fixed(6)), Some(fixed(7))]));
    let mut h = Harness::with(config, setup);
    let head = advance(&mut h, b"README", b"cancel");
    let id = run(&h, head).id;
    h.until(at(6));
    assert_eq!(h.domain.next_deadline(), Some(at(11)));
    assert_job(&h, &jobs(&h, id)[2], Some(b"unit"), Some(JobWait::Needs), None);
    assert_eq!(h.call(MAINTAINER, write(Write::Cancel { run: id })), Ok(Answer::Done));
    assert_eq!(h.domain.next_deadline(), None);
    h.until(at(60));
    assert_checks(&h, head, &[Check::Passed, Check::Failed, Check::Failed]);
    let ended = run(&h, head);
    assert_eq!((ended.conclusion, ended.cancelled_by), (Some(Conclusion::Cancelled), Some(MAINTAINER)));
    let cancelled = jobs(&h, id);
    assert_job(&h, &cancelled[0], None, None, Some(Conclusion::Success));
    for (job, need) in cancelled.iter().skip(1).zip([b"lint".as_slice(), b"unit"]) {
        assert_job(&h, job, Some(need), None, Some(Conclusion::Cancelled));
        for step in &job.steps {
            assert_ne!(step.status, StepStatus::Failure);
        }
    }
}

#[test]
fn a_pull_rebinding_replaces_the_sequence_and_its_active_successors_timer() {
    use Check::{Passed, Pending};
    let (mut config, mut setup) = configured();
    config.limits.name_bytes = 32; // Room for the cue's full-width pull number.
    setup.checks.sequence = Some(Box::new([None, Some(fixed(4)), Some(fixed(7))]));
    setup.checks.cues =
        Box::new([ContextCue { context: copy_of(b"unit"), cue: Cue::Declared { path: copy_of(b".ci/unit") } }]);
    let mut h = Harness::with(config, setup);
    let head = h.commit(FIRST, &[(b".ci/unit", b"pull-file gate-{pull}"), (b"gate-1", b"present")]);
    h.push(ENGINE, b"work", head).unwrap();
    let push = run(&h, head);
    h.until(at(7));
    assert_checks(&h, head, &[Passed, Pending, Pending]);
    assert_eq!(h.domain.next_deadline(), Some(at(9)), "push unit job is active");
    assert_eq!(h.open(b"work"), Ok(Answer::Created(1)));
    let bound = run(&h, head);
    assert_ne!(bound.id, push.id);
    assert_eq!(bound.event, RunEvent::PullRequest);
    assert_eq!(h.inspect(&Read::Run { run: push.id }), Err(Error::Missing(What::Job)));
    assert_eq!(h.domain.next_deadline(), Some(at(12)), "old unit timer is gone, new lint timer is armed");
    h.until(at(9));
    assert_checks(&h, head, &[Pending, Pending, Pending]);
    assert_job(&h, &jobs(&h, bound.id)[1], Some(b"lint"), Some(JobWait::Needs), None);
    h.until(at(12));
    assert_checks(&h, head, &[Passed, Pending, Pending]);
    assert_eq!(h.domain.next_deadline(), Some(at(16)));
    h.until(at(16));
    assert_checks(&h, head, &[Passed, Passed, Pending]);
    assert_eq!(h.domain.next_deadline(), Some(at(23)));
    h.until(at(23));
    assert_checks(&h, head, &[Passed; 3]);
    assert_eq!(h.domain.next_deadline(), None);
}

#[test]
fn sequence_admission_refuses_bad_shape_ranges_and_automatic_reruns() {
    let (config, setup) = configured();
    let cap = Duration::from_secs(60);
    let over = Duration::from_nanos(cap.as_nanos() + 1);
    for (checks, refused) in [
        (
            Checks { sequence: Some(Box::new([None])), ..setup.checks.clone() },
            Refusal::Malformed("check sequence ranges"),
        ),
        (
            Checks { sequence: Some(Box::new([None, None, None, None])), ..setup.checks.clone() },
            Refusal::Limits("check sequence ranges"),
        ),
        (
            Checks { sequence: Some(Box::new([None, Some((cap, Duration::ZERO)), None])), ..setup.checks.clone() },
            Refusal::Malformed("check sequence"),
        ),
        (
            Checks { sequence: Some(Box::new([None, Some((cap, over)), None])), ..setup.checks.clone() },
            Refusal::Malformed("check sequence"),
        ),
        (Checks { latency_max: over, ..setup.checks.clone() }, Refusal::Malformed("check sequence")),
        (Checks { reruns: 1, ..setup.checks.clone() }, Refusal::Malformed("check sequence")),
    ] {
        let mut h = Harness::with(config.clone(), setup.clone());
        h.env.limits.made_checks = checks.clone();
        assert_eq!(
            crate::create_repository(&mut h.domain, &h.env.limits, 3, b"ai/made", b"made", ENGINE),
            Err(Error::Refused)
        );
        assert_eq!(h.domain.repositories.len(), 1);
        let valid_image = h.domain.image().unwrap();
        assert_eq!(
            Domain::from_image(&h.env.limits, &valid_image).unwrap_err(),
            Refusal::Malformed("check sequence defaults")
        );
        let id = h.domain.id(REPOSITORY);
        h.domain.repositories.get_mut(id).unwrap().checks = checks;
        let invalid_image = h.domain.image().unwrap();
        assert_eq!(Domain::from_image(&config, &invalid_image).unwrap_err(), refused);
    }
}

#[test]
fn an_inclusive_sixty_second_range_is_accepted_and_retained() {
    let (mut config, mut setup) = configured();
    setup.checks.latency_max = Duration::from_secs(60);
    setup.checks.latency_min = setup.checks.latency_max;
    setup.checks.sequence = Some(Box::new([None, Some(fixed(60)), Some(fixed(0))]));
    config.made_checks = setup.checks.clone();
    let mut h = Harness::with(config, setup);
    let head = advance(&mut h, b"README", b"cap");
    let image = h.domain.image().unwrap();
    h.domain = Domain::from_image(&h.env.limits, &image).unwrap();
    assert_eq!(h.domain.next_deadline(), Some(at(60)));
    h.until(at(60));
    assert_checks(&h, head, &[Check::Passed, Check::Pending, Check::Pending]);
    assert_eq!(h.domain.next_deadline(), Some(at(120)));
    h.until(at(120));
    assert_checks(&h, head, &[Check::Passed; 3]);
}

#[test]
#[expect(clippy::disallowed_macros, reason = "a retained image captured from the pre-sequence writer")]
fn a_retained_parallel_image_continues_both_jobs_at_once() {
    let bytes = include_bytes!("parallel-ci.image");
    let (mut config, setup) = configured();
    config.made_checks = setup.checks.clone();
    let mut h = Harness::with(config.clone(), setup);
    h.domain = Domain::from_image(&config, bytes).unwrap();
    for (_, repository) in &h.domain.repositories {
        assert!(repository.items.is_empty());
    }
    let head = h.branch(b"work").unwrap();
    assert_eq!(h.domain.image().unwrap().as_ref(), bytes);
    assert_checks(&h, head, &[Check::Pending; 2]);
    let parallel = jobs(&h, run(&h, head).id);
    for job in &parallel {
        assert_job(&h, job, None, None, None);
    }
    assert_eq!(h.domain.next_deadline(), Some(at(4)), "the five-second timers have four seconds left");
    h.until(at(4));
    assert_checks(&h, head, &[Check::Passed; 2]);
    let later = advance(&mut h, b"README", b"still parallel");
    for job in &jobs(&h, run(&h, later).id) {
        assert_job(&h, job, None, None, None);
    }
    h.until(at(9));
    assert_checks(&h, later, &[Check::Passed; 2]);
}
