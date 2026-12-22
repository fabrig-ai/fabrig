//! Fake workers answer the flake proof's kind-9 assignments.
use super::*;
use forge_top::{FindingSignature, FlakeRate};
use jig_domain_link::{JobAssignment, JobKind};
use skein_forge::api::{Commit, Repository};
use temper_engine_domain_world::observed_run::ObservedRun;
use temper_protocol_worker_wire::v1 as w;
use w::Record as _;

const CHANNEL: Token = Token::new(7);
const FIRST: &[u8] = b"suite.alpha";
const SECOND_ID: &[u8] = b"suite.beta";
const FIX: &[u8] = b"Fix the suite's flake\n\nFixes-finding: 4";
const COUNT: u32 = 13;
const LOG: &[u8] = b"seed 17 disagreed\nsecond line";

fn fixture(numbers: &[u32], two_tiers: bool) -> (World, ObservedRun) {
    let (mut world, chat) = before_baseline(numbers, two_tiers);
    baseline(&mut world);
    (world, chat)
}

fn before_baseline(numbers: &[u32], two_tiers: bool) -> (World, ObservedRun) {
    let mut world = tier_world_with_jobs(two_tiers, true);
    let rows = numbers.iter().map(|&number| {
        let mut row = change_claims::finding_row(number, FindingKind::Flake);
        row.signature = Some(FindingSignature {
            repository: Repository { forge: 1, repository: 2 },
            source: SLOW.into(),
            ids: Box::new([FIRST.into(), SECOND_ID.into()]),
            first: FIRST.into(),
            many: false,
        });
        row.rate = Some(FlakeRate { failed: 1, opportunities: 1, frozen: false });
        change_claims::finding_record(row)
    });
    world.store.seed(rows.collect(), Box::new([]));
    let mut bounds = protocol::bounds();
    bounds.message_bytes = world.env.limits.tasks.message_bytes;
    let hello = protocol::hello_with_jobs(
        CHANNEL,
        0,
        3,
        bounds,
        Box::new([]),
        Box::new([
            protocol::prepare_bound(),
            protocol::merge_bound(),
            temper_engine_service_vocabulary::limits::trial_bound(),
        ]),
    );
    start_chat_on(world, hello)
}

fn jobs(world: &World) -> impl Iterator<Item = &JobAssignment> {
    world.jobs.iter().filter(|job| job.kind == JobKind(9))
}

fn next_job(world: &mut World, number: u32, claim: u32, commit: Commit, remaining: u32) -> JobAssignment {
    until(world, RUN_TICKS, "a worker gets the pinned trial job", |world| jobs(world).next().is_some());
    let index = world.jobs.iter().position(|job| job.kind == JobKind(9)).expect("the trial job arrived");
    let job = world.jobs.remove(index);
    let workspace = &world.job_workspaces[&job.run.raw()];
    let [repository] = workspace.repositories.as_ref() else { panic!("one read-only checkout") };
    assert_eq!(repository.start, engine::ForgeStart::Commit(commit));
    assert!(repository.push.is_none() && repository.save.is_none() && !repository.delivers);
    let spec = w::JobSpec::decode(&w::CEILINGS, &mut skein_lib::Reader::new(&job.spec)).expect("job envelope");
    let request =
        w::TrialRequest::decode(&w::CEILINGS, &mut skein_lib::Reader::new(&spec.request)).expect("trial request");
    assert_eq!((request.project, request.number, request.claim, request.trials), (1, number, claim, remaining));
    assert_eq!(
        (request.source.as_ref(), request.ids.as_slice()),
        (SLOW, &[Box::from(FIRST), Box::from(SECOND_ID)][..])
    );
    assert_eq!(current_job(world, number), Some(job.run.raw()));
    job
}

fn current_job(world: &World, number: u32) -> Option<u64> {
    claims::finding(world, number).trials.as_ref().and_then(|trials| trials.job)
}

fn result(world: &mut World, job: &JobAssignment, passed: u32, cpu_ms: u64, end: w::TrialEnd) {
    let result = w::TrialResult { passed, cpu_ms, end }.encode(&w::CEILINGS).expect("bounded trial answer");
    answer(world, job, host::JobEnding::Finished { result, work: host::Work { left: None, saved: None } });
}

fn answer(world: &mut World, job: &JobAssignment, ending: host::JobEnding) {
    let event = world.protocol.answer_job(CHANNEL, job.run.raw(), job.attempt.raw(), ending);
    world.send(event);
    world.oracle_settle();
}

fn landed(world: &mut World, chat: &engine::Assignment, call: u64, words: &[u8], path: &[u8]) -> Commit {
    let change = land(world, chat, call, words, path, b"fixed");
    claims::merged(world, change)
}

fn assert_unpinned(world: &World) {
    let trials = current(world).trials.as_ref().expect("integrated proof");
    assert_eq!((trials.count, trials.pinned, trials.job), (COUNT, None, None));
    assert!(jobs(world).next().is_none());
}

fn first_job(world: &mut World, chat: &engine::Assignment) -> (Commit, JobAssignment) {
    let commit = landed(world, chat, 93, FIX, b"checkout");
    assert_unpinned(world);
    judged(world, SLOW, 2);
    (commit, next_job(world, NUMBER, 1, commit, COUNT))
}

fn show(world: &mut World) -> String {
    let printed = temper_engine_domain_world::tier_task_show::print(world, &[b"finding", b"show", b"1/4"], false);
    assert_eq!(printed.status, 0, "{printed:?}");
    String::from_utf8(printed.stdout.into_vec()).expect("finding text")
}

#[test]
fn a_flake_pins_only_after_all_tiers_clear_and_closes_at_its_count() {
    let (mut world, chat) = fixture(&[NUMBER], true);
    let commit = landed(&mut world, &chat, 93, FIX, b"checkout");
    assert_unpinned(&world);
    judged(&mut world, SLOW, 2);
    assert_unpinned(&world);
    judged(&mut world, SECOND, 2);
    let job = next_job(&mut world, NUMBER, 1, commit, COUNT);
    assert_eq!(current(&world).trials.as_ref().expect("trial record").pinned, Some(commit));
    result(&mut world, &job, COUNT, 2401, w::TrialEnd::Done);
    let finding = current(&world);
    assert!(finding.closed());
    let evidence = &finding.proved.as_ref().expect("the job proved the claim").evidence;
    assert!(matches!(evidence, ProofEvidence::Trials(trials) if trials.commit == commit));
    world.close();
}

#[test]
fn a_trial_lost_at_restart_is_remade_with_only_the_unproved_count() {
    let (mut world, chat) = fixture(&[NUMBER], false);
    let (commit, first) = first_job(&mut world, &chat);
    result(&mut world, &first, 5, 725, w::TrialEnd::Time);
    let lost = next_job(&mut world, NUMBER, 1, commit, 8);
    world.oracle_settle();
    world.restart_same();
    let resumed = next_job(&mut world, NUMBER, 1, commit, 8);
    assert_ne!(resumed.run, lost.run, "restart makes another job");
    result(&mut world, &resumed, 8, 2015, w::TrialEnd::Done);
    let evidence = &current(&world).proved.as_ref().expect("trials proved the claim after restart").evidence;
    assert!(matches!(evidence, ProofEvidence::Trials(trials) if trials.cpu_ms == 2740), "{evidence:?}");
}

#[test]
fn a_failed_trial_returns_to_its_owner_with_a_log_in_news_and_show() {
    let (mut world, chat) = fixture(&[NUMBER], false);
    red_findings::save_setting(
        &mut world,
        1,
        15,
        &forge_top::settings::Value::ProjectTriager(forge_top::settings::ProjectTriager {
            owner: forge_top::settings::AreaOwner::Task(chat.task),
        }),
        95,
    );
    let (_, first) = first_job(&mut world, &chat);
    let shown = show(&mut world);
    assert!(shown.contains("0 of 13 passed"), "{shown}");
    result(&mut world, &first, 1, 75, w::TrialEnd::Failed(w::TrialFailed { trial: 2, log: LOG.into() }));
    let row = current(&world);
    assert_eq!(row.holding.as_ref().expect("returned to the owner").holder, Some(chat.task));
    let news = red_findings::news(&world, chat.task);
    assert!(
        news.iter().any(|entry| {
            skein_lib::bytes::find(&entry.words, b"trial 2 failed").is_some()
                && skein_lib::bytes::find(&entry.words, LOG).is_some()
        }),
        "{news:?}"
    );
    let shown = show(&mut world);
    assert!(shown.contains("1 of 13 passed"), "{shown}");
    assert!(shown.contains("seed 17 disagreed") && shown.contains("second line"), "{shown}");
}

#[test]
fn two_unrunnable_jobs_wait_for_a_later_cleared_landing_then_ask_the_owners() {
    let (mut world, chat) = fixture(&[NUMBER], false);
    let (original, first) = first_job(&mut world, &chat);
    result(&mut world, &first, 2, 114, w::TrialEnd::Unrun(w::TrialUnrun { words: b"exit 3".as_slice().into() }));
    assert!(jobs(&world).next().is_none() && current(&world).ask.is_none());
    world.restart_same();
    world.oracle_settle();
    sign_in(&mut world);
    assert_eq!(current(&world).trials.as_ref().expect("waiting trial record").pinned, Some(original));
    assert!(jobs(&world).next().is_none() && current_job(&world, NUMBER).is_none());
    let retry = landed(&mut world, &chat, 94, b"Make the trial runnable", b"runner");
    assert_ne!(retry, original);
    assert!(jobs(&world).next().is_none());
    judged(&mut world, SLOW, 3);
    let second = next_job(&mut world, NUMBER, 1, retry, COUNT);
    let trials = current(&world).trials.as_ref().expect("retried trial");
    assert_eq!(trials.cpu_ms, 114, "CPU spent before restart still counts at the new pin");
    answer(
        &mut world,
        &second,
        host::JobEnding::Failed {
            failure: host::JobFailure::Failed,
            detail: b"checkout unavailable".as_slice().into(),
            work: host::Work { left: None, saved: None },
        },
    );
    let ask = current(&world).ask.as_ref().expect("acceptance after two unusable lands");
    assert_eq!((ask.claim, ask.asked), (1, None));
    assert!(jobs(&world).next().is_none());
}

#[test]
fn the_older_flake_claim_runs_first_and_has_the_repository_to_itself() {
    const OLDER: u32 = 5;
    let (mut world, chat) = before_baseline(&[NUMBER, OLDER], false);
    // Put the newer claim first in finding order; a single run will clear both landings.
    let older = landed(&mut world, &chat, 93, b"Fix another flake\n\nFixes-finding: 5", b"one");
    let newer = landed(&mut world, &chat, 94, FIX, b"two");
    judged(&mut world, SLOW, 2);
    let job = next_job(&mut world, OLDER, 1, older, COUNT);
    world.oracle_settle();
    let trials = current(&world).trials.as_ref().expect("trial record");
    assert_eq!((trials.pinned, trials.job), (Some(newer), None));
    assert!(jobs(&world).next().is_none());
    result(&mut world, &job, COUNT, 1000, w::TrialEnd::Done);
    let _next = next_job(&mut world, NUMBER, 1, newer, COUNT);
    world.oracle_settle();
}

#[test]
fn a_trial_result_cannot_close_a_replacement_claim() {
    let (mut world, chat) = fixture(&[NUMBER], false);
    let (_, old) = first_job(&mut world, &chat);
    let commit = landed(&mut world, &chat, 94, FIX, b"replacement");
    assert_eq!(current(&world).claim.as_ref().expect("current claim").number, 2);
    judged(&mut world, SLOW, 3);
    result(&mut world, &old, COUNT, 300, w::TrialEnd::Done);
    let finding = current(&world);
    assert!(!finding.closed() && finding.proved.is_none());
    assert_eq!(finding.claim.as_ref().expect("replacement claim").number, 2);
    assert_eq!(finding.trials.as_ref().expect("replacement trials").cpu_ms, 0);
    let _new = next_job(&mut world, NUMBER, 2, commit, COUNT);
    world.oracle_settle();
}
