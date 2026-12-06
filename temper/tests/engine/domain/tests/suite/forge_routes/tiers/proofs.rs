//! A tier verdict proves a finding's current claim (temper/docs/design/domain/finding-proofs.md, 8).
use super::*;
use crate::forge_routes::{change_claims, finding_claim_landings as claims, red_findings};
use forge_top::{Finding, FindingKind, FindingState, MissedSource, ProofEvidence, ProvedRun};
use skein_forge::api::{Answer, Read};
use temper_engine_domain_forge_change::Wait;
use temper_landing_fixtures::{ProjectLanding, Way};

#[path = "proofs/flake_rates.rs"]
mod flake_rates;
#[path = "proofs/flake_trials.rs"]
mod flake_trials;

const NUMBER: u32 = claims::NUMBER;
const TEST: &[u8] = change_claims::TEST;
const SLOW: &[u8] = b"slow";
const WORKFLOW: &[u8] = b"slow.yml";
const SECOND: &[u8] = b"second";
const SECOND_WORKFLOW: &[u8] = b"goal.yml";
const PASS: &[u8] = br"<testsuite><testcase classname='suite' name='findings::claimed'/></testsuite>";
const OTHER: &[u8] = br"<testsuite><testcase name='other'/></testsuite>";
const SKIP: &[u8] = br"<testsuite><testcase name='other'/><testcase classname='suite' name='findings::claimed'><skipped/></testcase></testsuite>";
const PARTIAL: &[u8] = br"<testsuite><testcase name='other'/><testcase classname='suite' name='findings::clai";

fn configuration(two: bool) -> ProjectLanding {
    let mut landing = super::super::landing::go_live::landing(Way::Queue);
    landing.wait = Wait::Landed;
    landing.repositories[0].gates = Box::new([]);
    let slow = temper_landing_fixtures::TierCheck {
        name: SLOW.into(),
        workflow: WORKFLOW.into(),
        ignored: Box::default(),
        artifact: b"report".as_slice().into(),
        format: policy::Format::Junit,
        follows: forge_top::Follows::Landing,
        span_ms: 0,
        description: Box::default(),
    };
    landing.repositories[0].tiers = if two {
        // Both baselines start at once; the second tier waits out the first verdict.
        Box::new([
            slow.clone(),
            temper_landing_fixtures::TierCheck {
                name: SECOND.into(),
                workflow: SECOND_WORKFLOW.into(),
                span_ms: 240_000,
                ..slow
            },
        ])
    } else {
        Box::new([slow])
    };
    landing
}

fn tier_world(two: bool) -> World {
    tier_world_with_jobs(two, false)
}

fn tier_world_with_jobs(two: bool, trial_job: bool) -> World {
    let mut world = World::configured_limits(
        true,
        true,
        false,
        1000,
        Gate::default(),
        None,
        StoryLimits {
            tier: Some(Tier { goals: two, wait: Wait::Landed, ..Tier::default() }),
            project_landing: Some((1, configuration(two))),
            spec_bytes: Some(4096),
            trial_job,
            slots: trial_job.then_some(3),
            message_bytes: trial_job.then_some(512),
            ..StoryLimits::default()
        },
    );
    world.declare_settings_kinds();
    world.forge_reads = Some(Vec::new());
    world
}

fn qa_world(two: bool) -> World {
    let mut world = tier_world(two);
    world.store.seed(Box::new([change_claims::finding(NUMBER, FindingKind::Qa)]), Box::new([]));
    world
}

fn land(world: &mut World, owner: &engine::Assignment, call: u64, words: &[u8], path: &[u8], content: &[u8]) -> u64 {
    let answer = change_tool::change(world, owner, call, None, words);
    let change = produce_delegated(world, answer, claims::MAIN, path, content);
    until(world, LANDING_TICKS, "change integrated", |world| {
        matches!(change_state(world, change), State::Landed { .. } | State::Cleared { .. })
    });
    change
}

fn claim(world: &mut World, owner: &engine::Assignment, call: u64, path: &[u8], content: &[u8]) -> u64 {
    land(world, owner, call, claims::WORDS, path, content)
}

fn current(world: &World) -> &Finding {
    claims::finding(world, NUMBER)
}

fn assert_waiting(world: &World, number: u32) {
    let finding = current(world);
    assert_eq!((finding.state, finding.closed()), (FindingState::Claimed, false), "{finding:?}");
    let claim = finding.claim.as_ref().expect("current claim");
    assert_eq!(claim.number, number);
    assert!(claim.integrated.is_some());
}

fn assert_back(world: &World, why: &[u8]) {
    let finding = current(world);
    assert_eq!((finding.state, finding.closed(), finding.goal, finding.hander), (FindingState::New, false, None, None));
    assert_eq!((finding.claim.as_ref(), finding.why.as_deref()), (None, Some(why)));
}

fn assert_proved(world: &World, source: &[u8], number: u64, claim: u32) {
    let finding = current(world);
    assert_eq!(finding.state, FindingState::Claimed);
    assert!(finding.closed());
    let proof = finding.proved.as_ref().expect("proved claim");
    assert_eq!(proof.claim, claim);
    assert_eq!(proof.evidence, ProofEvidence::Run(ProvedRun { source: source.into(), run: number, test: TEST.into() }));
    let integration = finding.claim.as_ref().expect("current claim").integrated.expect("integrated claim");
    assert!(integration.at < proof.at && proof.at <= world.env.wall, "{integration:?}, {proof:?}");
}

fn dispatched(world: &mut World, workflow: &[u8], index: usize) -> raw::Run {
    until(world, RUN_TICKS * 3, "whole workflow dispatched", |world| {
        tier_runs::workflow_runs(world, workflow).len() > index
    });
    tier_runs::workflow_runs(world, workflow)[index].clone()
}

fn report_read(world: &World, run: &raw::Run) -> Read {
    Read::Artifact {
        run: run.id,
        name: b"report".as_slice().into(),
        max_bytes: world.env.limits.forge.client.answer_bytes,
    }
}

fn script_report(world: &mut World, run: &raw::Run, file: &[u8], truncated: bool) {
    let read = report_read(world, run);
    let answer = Answer::File {
        head: translate::commit(run.commit),
        path: b"report.xml".as_slice().into(),
        bytes: file.into(),
        truncated,
    };
    world.scripted_forge_reads.push((read, Ok(answer)));
}

fn artifact_reads(world: &World) -> Vec<u64> {
    world
        .forge_reads
        .as_ref()
        .expect("recorded forge reads")
        .iter()
        .filter_map(|(_, read)| match read {
            Read::Artifact { run, .. } => Some(*run),
            _ => None,
        })
        .collect()
}

fn judged(world: &mut World, source: &[u8], number: u64) {
    until(world, RUN_TICKS * 3, "tier kept the verdict", |world| {
        tier_runs::named_tier(world, source).record.last_run == Some(number)
            && tier_runs::named_tier(world, source).posting.is_none()
    });
    sign_in(world);
}

#[test]
fn a_whole_pass_closes_the_claim_and_show_names_its_evidence() {
    let (mut world, chat) = start_chat(qa_world(false));
    baseline(&mut world);
    assert_eq!(artifact_reads(&world), [] as [u64; 0], "the passing baseline has no waiter");
    claim(&mut world, &chat, 93, b"checkout", b"repaired");
    let run = dispatched(&mut world, WORKFLOW, 1);
    script_report(&mut world, &run, PASS, false);
    judged(&mut world, SLOW, 2);
    assert_eq!(artifact_reads(&world), [run.id]);
    assert_proved(&world, SLOW, 2, 1);
    let answer = world.scripted_call(&chat, 94, engine::Tool::Finding(engine::FindingCall::Show { number: NUMBER }));
    let answer = temper_engine_smith::answer(&answer);
    let printed = std::str::from_utf8(answer.text()).expect("UTF-8 finding show");
    assert!(printed.contains("proved: by slow run 2, test suite.findings::claimed, at "), "{printed}");
    world.oracle_settle();
}

#[test]
fn a_failed_test_returns_the_finding_to_its_owner() {
    let (mut world, chat) = start_chat(qa_world(false));
    baseline(&mut world);
    red_findings::save_setting(
        &mut world,
        1,
        15,
        &forge_top::settings::Value::ProjectTriager(forge_top::settings::ProjectTriager {
            owner: forge_top::settings::AreaOwner::Task(chat.task),
        }),
        95,
    );
    claim(&mut world, &chat, 93, b"failures", TEST);
    judged(&mut world, SLOW, 2);
    assert_back(&world, b"its test suite.findings::claimed failed in slow run 2");
    assert_eq!(current(&world).holding.as_ref().expect("returned to the owner").holder, Some(chat.task));
    world.oracle_settle();
}

#[test]
fn a_whole_report_missing_the_test_returns_the_finding() {
    let (mut world, chat) = start_chat(qa_world(false));
    baseline(&mut world);
    claim(&mut world, &chat, 93, b"checkout", b"repaired");
    let run = dispatched(&mut world, WORKFLOW, 1);
    script_report(&mut world, &run, OTHER, false);
    judged(&mut world, SLOW, 2);
    assert_back(&world, b"its test suite.findings::claimed is not in slow run 2");
    world.oracle_settle();
}

#[test]
fn the_first_tier_only_marks_a_miss_when_a_second_can_prove_the_claim() {
    let (mut world, chat) = start_chat(qa_world(true));
    baseline(&mut world);
    judged(&mut world, SECOND, 1);
    claim(&mut world, &chat, 93, b"checkout", b"repaired");
    let run = dispatched(&mut world, WORKFLOW, 1);
    script_report(&mut world, &run, OTHER, false);
    judged(&mut world, SLOW, 2);
    assert_waiting(&world, 1);
    assert_eq!(
        current(&world).claim.as_ref().expect("current claim").missed.as_ref(),
        [MissedSource { source: SLOW.into(), run: Some(2) }]
    );
    let second = dispatched(&mut world, SECOND_WORKFLOW, 1);
    script_report(&mut world, &second, PASS, false);
    judged(&mut world, SECOND, 2);
    assert_proved(&world, SECOND, 2, 1);
    world.oracle_settle();
}

#[test]
fn an_older_tip_does_not_judge_a_claim() {
    let (mut world, chat) = start_chat(qa_world(false));
    let first = dispatched(&mut world, WORKFLOW, 0);
    script_report(&mut world, &first, PASS, false);
    let change = claim(&mut world, &chat, 93, b"checkout", b"repaired");
    judged(&mut world, SLOW, 1);
    assert_waiting(&world, 1);
    assert!(world.forge_reads.as_ref().expect("recorded forge reads").iter().any(|(_, read)| {
        *read == Read::Compare { before: merge(&world, change), after: translate::commit(first.commit) }
    }));
    assert_eq!(artifact_reads(&world), [] as [u64; 0]);
    let second = dispatched(&mut world, WORKFLOW, 1);
    script_report(&mut world, &second, PASS, false);
    judged(&mut world, SLOW, 2);
    assert_proved(&world, SLOW, 2, 1);
    world.oracle_settle();
}

#[test]
fn a_many_verdict_does_not_judge_a_claim() {
    let (mut world, chat) = start_chat(qa_world(false));
    baseline(&mut world);
    // The failed cases exceed the tier's count, not the fake forge's byte bound.
    world.fake_env.limits.limits.content_bytes = 4096;
    let failures = std::iter::once(std::str::from_utf8(TEST).expect("UTF-8 test id").to_owned())
        .chain((0..world.env.limits.forge.tiers.failing_tests).map(|id| format!("test{id}")))
        .collect::<Vec<_>>()
        .join("\n");
    claim(&mut world, &chat, 93, b"failures", failures.as_bytes());
    let whole = dispatched(&mut world, WORKFLOW, 1);
    judged(&mut world, SLOW, 2);
    assert_eq!(tier(&world).record.failing, policy::Failures::Many);
    assert_eq!(artifact_reads(&world), [whole.id], "only the failed part reads its artifact");
    assert_waiting(&world, 1);
    assert_eq!(current(&world).claim.as_ref().expect("current claim").missed.as_ref(), []);
    let before = tier_runs::runs(&world).len();
    land(&mut world, &chat, 94, b"Fix the suite", b"failures", b"");
    let clean = dispatched(&mut world, WORKFLOW, before);
    script_report(&mut world, &clean, PASS, false);
    judged(&mut world, SLOW, 3);
    assert_proved(&world, SLOW, 3, 1);
    world.oracle_settle();
}

#[test]
fn a_report_cut_before_the_test_does_not_mark_it_missing() {
    let (mut world, chat) = start_chat(qa_world(false));
    baseline(&mut world);
    let claimed = claim(&mut world, &chat, 93, b"checkout", b"repaired");
    let run = dispatched(&mut world, WORKFLOW, 1);
    script_report(&mut world, &run, PARTIAL, true);
    judged(&mut world, SLOW, 2);
    assert_waiting(&world, 1);
    assert_eq!(current(&world).claim.as_ref().expect("current claim").missed.as_ref(), []);
    let tip =
        fake::advance(&mut world.fake, &world.fake_env, b"org/repo", claims::MAIN, b"checkout", b"another edit", 1)
            .expect("outside landing");
    let complete = dispatched(&mut world, WORKFLOW, 2);
    script_report(&mut world, &complete, PASS, false);
    judged(&mut world, SLOW, 3);
    assert_proved(&world, SLOW, 3, 1);
    assert!(
        world.forge_reads.as_ref().expect("recorded forge reads").iter().any(|(_, read)| {
            *read == Read::Compare { before: merge(&world, claimed), after: translate::commit(tip) }
        }),
        "a tip outside the log uses the forge's comparison"
    );
    world.oracle_settle();
}

#[test]
fn a_skipped_test_is_not_listed() {
    let (mut world, chat) = start_chat(qa_world(false));
    baseline(&mut world);
    claim(&mut world, &chat, 93, b"checkout", b"repaired");
    let run = dispatched(&mut world, WORKFLOW, 1);
    script_report(&mut world, &run, SKIP, false);
    judged(&mut world, SLOW, 2);
    assert_back(&world, b"its test suite.findings::claimed is not in slow run 2");
    world.oracle_settle();
}

#[test]
fn a_start_without_the_last_source_returns_the_finding() {
    let (mut world, chat) = start_chat(qa_world(true));
    baseline(&mut world);
    judged(&mut world, SECOND, 1);
    claim(&mut world, &chat, 93, b"checkout", b"repaired");
    let slow = dispatched(&mut world, WORKFLOW, 1);
    script_report(&mut world, &slow, OTHER, false);
    judged(&mut world, SLOW, 2);
    assert_waiting(&world, 1);
    assert_eq!(current(&world).claim.as_ref().expect("current claim").missed.len(), 1);
    until(&mut world, LANDING_TICKS, "restart cut", restart_cut);
    world.restart_with_project_landing(1, configuration(false));
    until(&mut world, LANDING_TICKS, "claim returned at start", |world| current(world).state == FindingState::New);
    assert_back(&world, b"its tier second is gone");
    world.oracle_settle();
}

#[test]
fn an_in_flight_verdict_cannot_judge_a_replacement_claim() {
    let (mut world, chat) = start_chat(qa_world(false));
    baseline(&mut world);
    claim(&mut world, &chat, 93, b"checkout", b"first fix");
    let first = dispatched(&mut world, WORKFLOW, 1);
    script_report(&mut world, &first, PASS, false);
    let second = claim(&mut world, &chat, 94, b"checkout", b"replacement fix");
    judged(&mut world, SLOW, 2);
    assert_waiting(&world, 2);
    let claim = current(&world).claim.as_ref().expect("current claim");
    assert_eq!(claim.change, second);
    assert_eq!(claim.missed.as_ref(), []);
    let next = dispatched(&mut world, WORKFLOW, 2);
    script_report(&mut world, &next, PASS, false);
    judged(&mut world, SLOW, 3);
    assert_proved(&world, SLOW, 3, 2);
    world.oracle_settle();
}

#[test]
fn a_restart_after_the_rerun_reads_the_whole_part_for_proof() {
    let (mut world, chat) = start_chat(qa_world(false));
    baseline(&mut world);
    claim(&mut world, &chat, 93, b"failures", b"other");
    let whole = dispatched(&mut world, WORKFLOW, 1);
    script_report(&mut world, &whole, br"<testsuite><testcase classname='suite' name='findings::claimed'/><testcase name='other'><failure/></testcase></testsuite>", false);
    until(&mut world, RUN_TICKS * 2, "rerun complete, before verdict", |world| {
        let row = tier(world);
        row.result.is_some()
            && row.record.run.as_ref().is_some_and(|run| matches!(run.part, policy::Part::Rerun { .. }))
            && restart_cut(world)
    });
    let row = tier(&world);
    assert_eq!(row.whole_run, Some(whole.id));
    assert_ne!(row.result.as_ref().expect("final receipt").run.id, whole.id, "the final part is not the whole one");
    assert_waiting(&world, 1);
    world.restart_same();
    judged(&mut world, SLOW, 2);
    assert_proved(&world, SLOW, 2, 1);
    world.oracle_settle();
}
