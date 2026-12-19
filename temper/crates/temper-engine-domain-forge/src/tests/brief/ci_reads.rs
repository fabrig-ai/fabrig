//! A repair's CI section after each of its job reads: no failed step, or no log to read.
use super::*;
use skein_forge::api::Error;

const BUILD_RUN: u64 = 4;
const LINT_RUN: u64 = 5;
const CI_BYTES: u32 = 512; // Both check headings and their cut log tails must fit.
const LONG_LOG: &[u8] = b"the first line of a long log that the cut drops\nfailing check build 3\n";

/// How the forge answers the reads a failed check causes.
#[derive(Clone, Copy)]
enum Forge {
    /// Build's job failed with no step, lint's failed at a step.
    OneNamesNoStep,
    /// Every read of a run or a job is refused with the error.
    Refuses(Error),
}

fn failed(context: &[u8], run: u64, job: u64) -> Status {
    Status {
        at: env().now,
        context: context.into(),
        check: Check::Failed,
        description: b"CI failed".as_slice().into(),
        url: b"/actions/runs/".as_slice().into(),
        job: Some(JobAttempt { head: HEAD, run, job, attempt: 1 }),
    }
}

/// The forge's answer to a read of a run or of a job log.
fn answer(forge: Forge, read: &Read) -> Result<Answer, Error> {
    match forge {
        Forge::Refuses(error) => return Err(error),
        Forge::OneNamesNoStep => {}
    }
    if let Read::Run { run } = read {
        let (job, step) = if *run == BUILD_RUN { (14, None) } else { (15, Some(1)) };
        Ok(Answer::Run(fixtures::failed_run(JobAttempt { head: HEAD, run: *run, job, attempt: 1 }, step)))
    } else if let Read::Job { attempt, max_bytes, .. } = read {
        let tail = LONG_LOG.len().saturating_sub(usize::try_from(*max_bytes).expect("u32"));
        let step =
            if attempt.run == BUILD_RUN { None } else { Some(Step { number: 1, name: b"Run lint".as_slice().into() }) };
        Ok(Answer::Job { attempt: *attempt, step, log: LONG_LOG[tail..].into(), truncated: tail > 0 })
    } else {
        panic!("unexpected read: {read:?}")
    }
}

/// The repair's CI section for build and lint, both failed, after the reads `forge` answers.
fn gathered(forge: Forge) -> Box<[u8]> {
    let checks = Box::new([failed(b"build", BUILD_RUN, 14), failed(b"lint", LINT_RUN, 15)]);
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let mut row = fixtures::opening_row();
    row.pull = Some(1);
    row.change.last_head = Some(HEAD);
    row.change.state = change::State::Repairing { requested: true, why: change::Repair::Ci };
    outputs(&mut d, Event::Change { row });
    outputs(
        &mut d,
        Event::PlanBrief {
            section: SECTION,
            partner: None,
            source: BriefSource::Ci {
                item: BriefItem { repository: REPO.repository, number: 1 },
                head: BriefCommit(HEAD),
            },
        },
    );
    let started = outputs(
        &mut d,
        Event::GatherPlanned {
            task: 9,
            section: SECTION,
            parts: 2,
            bytes: CI_BYTES,
            ci_budget: CI_BYTES,
            deadline: env().now.saturating_add(Duration::from_secs(30)),
        },
    );
    let [Request::BriefClient { event: skein_forge_client::Event::Read { owner, .. } }] = started.as_ref() else {
        panic!("one checks read: {started:?}")
    };
    let owner = *owner;
    let mut out = Queue::uncapped();
    assert!(brief::brief_answer(&mut d, owner, Ok(Answer::Checks(checks)), LIMITS.client.rows, env().now, &mut out));
    for _ in 0..LIMITS.client.rows.saturating_mul(2).saturating_add(1) {
        let Some(request) = out.pop() else { break };
        if let Request::BriefClient { event: skein_forge_client::Event::Read { read, .. } } = request {
            assert!(brief::brief_answer(&mut d, owner, answer(forge, &read), LIMITS.client.rows, env().now, &mut out));
        } else if let Request::BriefSized { section: SECTION, size: Ok(size) } = request {
            assert!(size <= CI_BYTES);
        } else if let Request::BriefReadRefused { section: SECTION, stage: "job", .. } = request {
            // An unreadable log is noted, and the section goes on without it.
        } else {
            panic!("unexpected gather output: {request:?}");
        }
    }
    take(&mut d)
}

/// The part of the section that begins at a check's heading, up to the next heading.
fn check<'a>(words: &'a str, name: &str) -> &'a str {
    for part in words.split("\nFailed check: ").skip(1) {
        if part.starts_with(name) {
            return part;
        }
    }
    panic!("{name} missing: {words}")
}

#[test]
fn a_job_with_no_failed_step_briefs_the_end_of_its_log_beside_a_job_that_names_one() {
    // Lint's workflow failure asks for the repair; build's runner fault does not name a step.
    let bytes = gathered(Forge::OneNamesNoStep);
    let words = text(&bytes);
    let build = check(words, "build\n");
    let lint = check(words, "lint\n");
    assert!(build.contains("the runner's: no step failed\n"), "{words}");
    assert!(build.contains("No step failed. End of the job's log:\n[log bytes cut]\n"), "{words}");
    assert!(build.contains("failing check build 3\n"), "{words}");
    assert!(!build.contains("Failed step: "), "{words}");
    assert!(lint.contains("Failed step: 1 Run lint\n"), "{words}");
    assert!(!lint.contains("the runner's: "), "{words}");
}

#[test]
fn an_unreadable_job_log_is_named_and_each_check_keeps_its_description_and_link() {
    for error in [Error::Missing, Error::MissingJob, Error::Unavailable] {
        let bytes = gathered(Forge::Refuses(error));
        let words = text(&bytes);
        assert!(words.contains("Failed check: build\n"), "{error:?}: {words}");
        assert!(words.contains("Failed check: lint\n"), "{error:?}: {words}");
        assert_eq!(words.matches("[job log could not be read]\n").count(), 2, "{error:?}: {words}");
        assert_eq!(words.matches("Description: CI failed\n").count(), 2, "{error:?}: {words}");
        assert_eq!(words.matches("Link: /actions/runs/\n").count(), 2, "{error:?}: {words}");
        assert!(words.ends_with("Repair the failed check.\n"), "{error:?}: {words}");
    }
}
