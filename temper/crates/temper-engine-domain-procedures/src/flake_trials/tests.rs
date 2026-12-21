//! Step inputs for a procedure proving a pinned flake claim.
use super::*;
use jig_domain_contract::{effects, parts};
use jig_domain_link::JobKind;
use skein_lib::{Reader, Time};
use temper_engine_domain_boundary::ForgeStart;
use temper_engine_step_kit::{goal_hold, project_charters::owned_repository, start::limits};
use v1::Record as _;

const CONNECTOR: u16 = 7;
const PARENT: u64 = goal_hold::HOLDER;
const JOB: u64 = 20;
const CHANGE: u64 = 5;
const PROJECT: u32 = 5;
const NUMBER: u32 = 1;
const CLAIM: u32 = 2;
const REPO: Repository = Repository { forge: 1, repository: 1 };
const PIN: Commit = [0x12; 32];
const LATER: Commit = [0x34; 32];
const SOURCE: &[u8] = b"slow";
const FIRST: &[u8] = b"suite.alpha";
const SECOND: &[u8] = b"suite.beta";
const COUNT: u32 = 13; // The clean-trial count for one failure in one opportunity.
const PASSED: u32 = 5;
const REMAINING: u32 = 8; // COUNT less PASSED.
const SPENT: u64 = 725;
const LOG: &[u8] = b"seed 17 disagreed\nsecond line";
const CHECKOUT_ERROR: &[u8] = b"checkout unavailable";
const HOOK_CEILING_MS: u32 = 1_800_500;
const HOOK_SECONDS: u32 = 1_801; // The fractional second rounds up.
const HOOK_CEILINGS: [(u32, u32); 2] = [(1_800_000, 1_800), (HOOK_CEILING_MS, HOOK_SECONDS)];
const INTEGRATED: Wall = Wall::from_nanos(10);
const LATER_AT: Wall = Wall::from_nanos(11);
const JOB_EXECUTOR: tasks::Executor = tasks::Executor::Job { kind: forge::TRIAL_KIND };

fn fixture() -> (forge::Domain, Env<Limits>) {
    let mut env = Env { now: Time::ZERO, wall: Wall::from_nanos(12), limits: limits() };
    env.limits.forge.hook_timeout_max_ms = HOOK_CEILING_MS;
    let config = forge::Config { push: None, namespace: b"test".as_slice().into(), writers: Box::new([]) };
    let forge = forge::Domain::new(
        &env.limits.forge,
        7,
        config,
        &[forge::GitIdentity { forge: REPO.forge, credential: 1 }],
        &[],
        false,
    )
    .expect("bounded forge fixture");
    (forge, env)
}

fn restore(forge: &mut forge::Domain, env: &Env<Limits>, record: forge::Stored) {
    forge.restore_begin(env.wall);
    forge::step(forge, &env.with(env.limits.forge), forge::Event::Restore { record }, &mut Queue::uncapped());
}

fn trials(passed: u32, cpu_ms: u64, job: Option<u64>, waited: bool) -> forge::FlakeTrials {
    forge::FlakeTrials { claim: CLAIM, pinned: Some(PIN), count: COUNT, passed, cpu_ms, job, waited, log: None }
}

fn claim(forge: &forge::Domain, env: &Env<Limits>, trials: forge::FlakeTrials) -> forge::Finding {
    let filing = forge::VerdictFiling {
        project: PROJECT,
        kind: forge::FindingKind::Flake,
        severity: forge::Severity::Low,
        title: b"Two flaky tests".as_slice().into(),
        body: Box::new([]),
        signature: forge::FindingSignature {
            repository: REPO,
            source: SOURCE.into(),
            ids: Box::new([FIRST.into(), SECOND.into()]),
            first: FIRST.into(),
            many: false,
        },
        blame: None,
        follow: None,
    };
    let mut row = forge
        .prepare_verdict_filing(&env.limits.forge, INTEGRATED, forge::Filer::Task(CHANGE), &filing)
        .expect("a bounded flake filing")
        .row;
    row.state = forge::FindingState::Claimed;
    row.claims = CLAIM;
    row.claim = Some(forge::FindingClaim {
        number: CLAIM,
        change: CHANGE,
        pull: None,
        repository: REPO,
        branch: b"main".as_slice().into(),
        commits: Box::new([PIN]),
        test: None,
        integrated: Some(forge::ClaimIntegration { commit: PIN, at: INTEGRATED }),
        sources: Box::new([]),
        missed: Box::new([]),
    });
    row.trials = Some(trials);
    row
}

fn restored_claim(trials: forge::FlakeTrials) -> (forge::Domain, Env<Limits>) {
    let (mut forge, env) = fixture();
    let row = claim(&forge, &env, trials);
    restore(&mut forge, &env, forge::Stored::Finding(row));
    (forge, env)
}

fn kept(forge: &forge::Domain) -> &forge::Finding {
    forge.finding(PROJECT, NUMBER).expect("the trial's finding")
}

fn driver(claim: u32, phase: Phase) -> Driver {
    Driver {
        subject: Subject { project: PROJECT, number: NUMBER, claim, repository: REPO },
        initial: PIN,
        at: INTEGRATED,
        phase,
    }
}

fn flights(claim: u32) -> Flights {
    let mut flights = Flights::default();
    flights.drivers.insert(PARENT, driver(claim, Phase::Running(JOB))).expect("one trial procedure");
    flights
}

fn job() -> tasks::TaskRecord {
    let mut job = jig_protocol_store_kit::task_record_with_part(tasks::ExecutorPart::new(JOB_EXECUTOR));
    job.number = JOB;
    job.project = PROJECT;
    job.requester = tasks::Party::Task(PARENT);
    job
}

fn finish(
    forge: &mut forge::Domain,
    env: &Env<Limits>,
    job_claim: u32,
    result: v1::TrialResult,
) -> Queue<forge::Request> {
    let mut job = job();
    let bytes = result.encode(&v1::CEILINGS).expect("bounded trial result");
    job.phase = tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Job { bytes }));
    let mut out = Queue::uncapped();
    ended(&mut flights(job_claim), forge, env, CONNECTOR, &job, &mut out);
    out
}

fn job_spec(limits: &forge::Limits, row: &forge::Finding) -> tasks::JobSpec {
    let bound = JobBound {
        kind: JobKind(forge::TRIAL_KIND),
        spec: wire::TRIAL_SPEC_BYTES,
        result: wire::TRIAL_RESULT_BYTES,
        deadline: Duration::from_secs(u64::from(HOOK_SECONDS)),
    };
    *member(limits, Some(bound), &goal_hold::holder(Box::new([])), row)
        .expect("trial job within the bound")
        .spec
        .job
        .expect("the trial job's specification")
}

#[test]
fn a_trial_job_rounds_the_live_hook_ceiling_up() {
    let (forge, env) = fixture();
    let mut limits = env.limits.forge;
    let row = claim(&forge, &env, trials(0, 0, None, false));
    for (ms, seconds) in HOOK_CEILINGS {
        limits.hook_timeout_max_ms = ms;
        assert_eq!(job_spec(&limits, &row).deadline, Duration::from_secs(u64::from(seconds)));
    }
}

#[test]
fn a_trial_workspace_uses_the_rounded_ceiling_at_its_read_only_pin() {
    let (mut forge, mut env) = fixture();
    let row = claim(&forge, &env, trials(0, 0, Some(JOB), false));
    restore(&mut forge, &env, forge::Stored::Repository(owned_repository(REPO.forge)));
    restore(&mut forge, &env, forge::Stored::Finding(row));
    let context = parts::Preparation {
        task: JOB,
        project: PROJECT,
        requester: tasks::Party::Task(PARENT),
        root: PARENT,
        attempt: 1,
        executor: JOB_EXECUTOR,
        workspace_policy: None,
        write_verdict: effects::Answer::Allow,
        spec: job().spec,
        saved: Box::new([]),
        documents: Box::new([]),
        core: Box::new([]),
        slots: 0,
        budget: 0,
    };
    let flights = flights(CLAIM);
    for (ms, seconds) in HOOK_CEILINGS {
        env.limits.forge.hook_timeout_max_ms = ms;
        let plan = workspace(&flights, &forge, &env, &context).expect("trial workspace");
        assert_eq!(plan.run.workspace.hook_timeout_max_seconds, seconds);
        let [repository] = plan.run.workspace.repositories.as_ref() else { panic!("one read-only checkout") };
        assert_eq!(repository.start, ForgeStart::Commit(PIN));
        assert!(repository.push.is_none() && repository.save.is_none() && !repository.delivers);
    }
}

#[test]
fn a_trial_job_requests_only_the_unproved_count() {
    let (forge, env) = fixture();
    for (passed, remaining) in [(0, COUNT), (PASSED, REMAINING)] {
        let row = claim(&forge, &env, trials(passed, 0, None, false));
        let job = job_spec(&env.limits.forge, &row);
        let spec = v1::JobSpec::decode(&v1::CEILINGS, &mut Reader::new(&job.bytes)).expect("job envelope");
        let request = v1::TrialRequest::decode(&v1::CEILINGS, &mut Reader::new(&spec.request)).expect("trial request");
        assert_eq!((request.project, request.number, request.claim), (PROJECT, NUMBER, CLAIM));
        assert_eq!((request.source.as_ref(), request.ids.as_slice()), (SOURCE, &[FIRST.into(), SECOND.into()][..]));
        assert_eq!(request.trials, remaining);
    }
}

#[test]
fn a_timed_trial_keeps_its_progress_without_closing() {
    let (mut forge, env) = restored_claim(trials(0, 0, Some(JOB), false));
    finish(&mut forge, &env, CLAIM, v1::TrialResult { passed: PASSED, cpu_ms: SPENT, end: v1::TrialEnd::Time });
    let row = kept(&forge);
    let trials = row.trials.as_ref().expect("trial record");
    assert_eq!((trials.passed, trials.cpu_ms, trials.job), (PASSED, SPENT, None));
    assert!(!row.closed());
}

#[test]
fn a_completed_trial_proves_the_count_with_total_cpu_at_the_pin() {
    for (before, spent, passed, cpu_ms, total) in [(0, 0, COUNT, 2401, 2401), (PASSED, SPENT, REMAINING, 2015, 2740)] {
        let (mut forge, env) = restored_claim(trials(before, spent, Some(JOB), false));
        finish(&mut forge, &env, CLAIM, v1::TrialResult { passed, cpu_ms, end: v1::TrialEnd::Done });
        let row = kept(&forge);
        let trials = row.trials.as_ref().expect("trial record");
        assert_eq!((trials.passed, trials.job), (COUNT, None));
        let proof = row.proved.as_ref().expect("trials proved the claim");
        assert_eq!(proof.claim, CLAIM);
        assert_eq!(
            proof.evidence,
            forge::ProofEvidence::Trials(forge::ProvedTrials { count: COUNT, commit: PIN, cpu_ms: total })
        );
    }
}

#[test]
fn a_failed_trial_returns_the_finding_with_its_progress_and_log() {
    const FAILED: u32 = 2; // The trial immediately after one pass.
    let (mut forge, env) = fixture();
    let mut row = claim(&forge, &env, trials(0, 0, Some(JOB), false));
    row.goal = Some(CHANGE);
    row.hander = Some(forge::Filer::Task(CHANGE));
    restore(&mut forge, &env, forge::Stored::Finding(row));
    let mut out = finish(
        &mut forge,
        &env,
        CLAIM,
        v1::TrialResult {
            passed: 1,
            cpu_ms: 75,
            end: v1::TrialEnd::Failed(v1::TrialFailed { trial: FAILED, log: LOG.into() }),
        },
    );
    let row = kept(&forge);
    assert_eq!(row.state, forge::FindingState::New);
    assert!(!row.closed());
    assert!(row.claim.is_none() && row.goal.is_none() && row.hander.is_none());
    assert_eq!(row.why.as_deref(), Some(b"trial 2 failed at 121212121212".as_slice()));
    let trials = row.trials.as_ref().expect("kept failed proof");
    assert_eq!((trials.passed, trials.cpu_ms, trials.log.as_deref()), (1, 75, Some(LOG)));
    let mut delivered = false;
    while let Some(request) = out.pop() {
        if let forge::Request::ReturnFinding(returned) = request
            && (returned.project, returned.number) == (PROJECT, NUMBER)
        {
            delivered = true;
            break;
        }
    }
    assert!(delivered, "the failed trial returns its finding");
}

#[test]
fn an_unrun_trial_waits_with_no_job_or_acceptance() {
    let (mut forge, env) = restored_claim(trials(0, 0, Some(JOB), false));
    finish(
        &mut forge,
        &env,
        CLAIM,
        v1::TrialResult {
            passed: 2,
            cpu_ms: 114,
            end: v1::TrialEnd::Unrun(v1::TrialUnrun { words: b"exit 3".as_slice().into() }),
        },
    );
    let row = kept(&forge);
    let trials = row.trials.as_ref().expect("the parked trial");
    assert_eq!((trials.pinned, trials.waited, trials.job), (Some(PIN), true, None));
    assert!(row.ask.is_none());
}

fn landing(commit: Commit, at: Wall, verdict: forge::LoggedVerdict) -> forge::LoggedLanding {
    forge::LoggedLanding {
        commit,
        branch: b"main".as_slice().into(),
        at,
        changes: Box::new([]),
        tiers: Box::new([forge::LoggedTier { tier: SOURCE.into(), verdict }]),
        checks: None,
    }
}

#[test]
fn a_parked_trial_repins_only_to_a_later_cleared_landing() {
    const RUN: u64 = 2;
    const CPU: u64 = 114;
    let (mut forge, env) = fixture();
    let row = claim(&forge, &env, trials(2, CPU, None, true));
    restore(&mut forge, &env, forge::Stored::Repository(owned_repository(REPO.forge)));
    restore(&mut forge, &env, forge::Stored::Finding(row));
    let driver = driver(CLAIM, Phase::Idle);
    for (verdict, expected) in [
        (forge::LoggedVerdict::Verifying, None),
        (forge::LoggedVerdict::Cleared { run: RUN + 1, whole: None }, Some((Some(LATER), true, 0, CPU))),
    ] {
        let log = forge::LandingLog {
            repository: REPO,
            recent_main: None,
            attempts: Box::new([]),
            landings: Box::new([
                landing(PIN, INTEGRATED, forge::LoggedVerdict::Cleared { run: RUN, whole: None }),
                landing(LATER, LATER_AT, verdict),
            ]),
        };
        restore(&mut forge, &env, forge::Stored::LandingLog(log));
        let mut update = None;
        if let Some(candidate) = candidate(&forge, driver.subject, Some((PARENT, driver))) {
            let trials = candidate.update.expect("repin the trial").trials.expect("the repinned trial");
            update = Some((trials.pinned, trials.waited, trials.passed, trials.cpu_ms));
        }
        assert_eq!(update, expected);
    }
}

#[test]
fn a_retried_trial_checkout_failure_asks_the_owners_instead_of_retrying_the_job() {
    let (mut forge, env) = restored_claim(trials(0, 114, Some(JOB), true));
    let mut job = job();
    job.phase = tasks::Phase::Active(tasks::Active::BackingOff { until: env.wall });
    job.run_mut().expect("a worker job").retry_notice = Some(tasks::RetryNotice::Failed {
        class: tasks::Class::Infrastructure,
        count: 1,
        allowance: 2,
        reason: Some(CHECKOUT_ERROR.into()),
    });
    let (cancel, unusable) = backed_off(&mut flights(CLAIM), &forge, &job).expect("handle the failed checkout");
    let procedures::Up::Control { control: procedures::Control::Cancel(cancel), .. } = cancel else {
        panic!("the failed checkout is cancelled instead of retried")
    };
    assert_eq!(cancel.task, JOB);
    let (row, why) = unusable.expect("the current trial could not run");
    unrun(&mut forge, &env, row, why, &mut Queue::uncapped());
    let row = kept(&forge);
    let ask = row.pending_ask().expect("owners' acceptance");
    assert_eq!(
        (ask.claim, ask.asked, ask.why.as_deref()),
        (CLAIM, None, Some(b"its trials could not run: checkout unavailable".as_slice()))
    );
    assert_eq!(row.trials.as_ref().expect("the unavailable trial").job, None);
}

#[test]
fn a_finished_job_credits_only_its_own_claim() {
    let (mut forge, env) = restored_claim(trials(0, 0, Some(JOB), false));
    // Even a matching child number is not evidence for a different claim.
    finish(&mut forge, &env, CLAIM - 1, v1::TrialResult { passed: COUNT, cpu_ms: 300, end: v1::TrialEnd::Done });
    let row = kept(&forge);
    let trials = row.trials.as_ref().expect("the replacement trial record");
    assert_eq!(row.claim.as_ref().expect("replacement claim").number, CLAIM);
    assert_eq!((trials.passed, trials.cpu_ms, trials.job), (0, 0, Some(JOB)));
    assert!(row.proved.is_none());
}
