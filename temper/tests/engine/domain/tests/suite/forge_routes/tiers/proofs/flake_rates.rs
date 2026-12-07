//! Count opportunities only in the step that keeps a tier's verdict
//! (temper/docs/design/domain/finding-proofs.md, 10).
use super::*;
use forge_top::{FlakeRate, FlakeTrials};

const REPO: &[u8] = b"org/repo";
const FLAKE: u32 = 1; // The fixture files its first finding.
const FIRST: &[u8] = b"suite.alpha";
const SECOND_ID: &[u8] = b"suite.beta";
const ONE_CASE: &[u8] = br"<testsuite><testcase name='suite.alpha'/></testsuite>";
const CUT_CASE: &[u8] = br"<testsuite><testcase name='suite.alpha'/><testcase name='suite.beta'";
const BOTH_CASES: &[u8] = br"<testsuite><testcase name='suite.alpha'/><testcase name='suite.beta'/></testsuite>";
const FAILED_CASE: &[u8] =
    br"<testsuite><testcase name='suite.alpha'><failure/></testcase><testcase name='suite.beta'/></testsuite>";
const FILED: FlakeRate = FlakeRate { failed: 1, opportunities: 1, frozen: false };
const CLAIM_WORDS: &[u8] = b"Fix the suite's flake\n\nFixes-finding: 1";

fn flakes(world: &mut World, ids: &[Box<[u8]>]) {
    fake::set_workflow_flaky(&mut world.fake, &world.fake_env, REPO, WORKFLOW, ids);
}

fn outside_landing(world: &mut World, path: &[u8], bytes: &[u8]) {
    fake::advance(&mut world.fake, &world.fake_env, REPO, claims::MAIN, path, bytes, 1).expect("outside landing");
}

fn file_flake(world: &mut World) {
    baseline(world);
    flakes(world, &[FIRST.into(), SECOND_ID.into()]);
    outside_landing(world, b"checkout", b"reworked");
    judged(world, SLOW, 2);
    flakes(world, &[]);
}

fn incident() -> World {
    let (mut world, _) = start_chat(tier_world(false));
    file_flake(&mut world);
    world
}

fn flake(world: &World) -> &Finding {
    claims::finding(world, FLAKE)
}

fn script_next(world: &mut World, index: usize, file: &[u8], cut: bool) {
    let whole = dispatched(world, WORKFLOW, index);
    script_report(world, &whole, file, cut);
}

fn subsequent_pass(world: &mut World, file: &[u8], cut: bool) {
    let index = tier_runs::workflow_runs(world, WORKFLOW).len();
    outside_landing(world, b"checkout", b"updated");
    script_next(world, index, file, cut);
    judged(world, SLOW, 3);
}

#[test]
fn a_tier_flake_files_at_one_failed_of_one() {
    let world = incident();
    assert_eq!(flake(&world).rate, Some(FILED));
}

#[test]
fn a_pass_listing_every_id_counts_one_opportunity() {
    let mut world = incident();
    subsequent_pass(&mut world, BOTH_CASES, false);
    assert_eq!(flake(&world).rate, Some(FlakeRate { opportunities: 2, ..FILED }));
    world.oracle_settle();
}

#[test]
fn a_failure_counts_once_whether_or_not_its_rerun_passes() {
    for (flaky, failing) in [(vec![FIRST.into()], b"".as_slice()), (vec![], FIRST)] {
        let mut world = incident();
        let index = tier_runs::workflow_runs(&world, WORKFLOW).len();
        flakes(&mut world, &flaky);
        outside_landing(&mut world, b"failures", failing);
        script_next(&mut world, index, FAILED_CASE, false);
        judged(&mut world, SLOW, 3);
        assert_eq!(flake(&world).rate, Some(FlakeRate { failed: 2, opportunities: 2, frozen: false }));
        world.oracle_settle();
    }
}

#[test]
fn an_enumeration_with_only_some_ids_counts_nothing() {
    for (report, cut) in [(ONE_CASE, false), (CUT_CASE, true)] {
        let mut world = incident();
        subsequent_pass(&mut world, report, cut);
        assert_eq!(flake(&world).rate, Some(FILED));
    }
}

#[test]
fn a_cut_listing_all_ids_still_counts_an_opportunity() {
    let mut world = incident();
    let cases = BOTH_CASES.strip_suffix(b"</testsuite>").expect("suite close");
    subsequent_pass(&mut world, cases, true);
    assert_eq!(flake(&world).rate, Some(FlakeRate { opportunities: 2, ..FILED }));
}

#[test]
fn a_many_verdict_does_not_count_an_opportunity() {
    let mut world = incident();
    let reads = artifact_reads(&world).len();
    world.fake_env.limits.limits.content_bytes = 4096;
    let failures = ["suite.alpha".to_owned(), "suite.beta".to_owned()]
        .into_iter()
        .chain((0..world.env.limits.forge.tiers.failing_tests).map(|id| format!("test{id}")))
        .collect::<Vec<_>>()
        .join("\n");
    outside_landing(&mut world, b"failures", failures.as_bytes());
    judged(&mut world, SLOW, 3);
    assert_eq!(flake(&world).rate, Some(FILED));
    assert_eq!(artifact_reads(&world).len(), reads + 1, "only the failed part reads its artifact");
}

#[test]
fn integration_freezes_the_rate_and_sets_the_unpinned_count() {
    let (mut world, chat) = start_chat(tier_world(false));
    file_flake(&mut world);
    subsequent_pass(&mut world, BOTH_CASES, false);
    let reads = artifact_reads(&world);
    land(&mut world, &chat, 93, CLAIM_WORDS, b"checkout", b"fixed");
    judged(&mut world, SLOW, 4);
    let frozen = FlakeRate { opportunities: 2, frozen: true, ..FILED };
    let trials =
        FlakeTrials { claim: 1, pinned: None, count: 31, passed: 0, cpu_ms: 0, job: None, waited: false, log: None };
    assert_eq!((flake(&world).rate, flake(&world).trials.as_ref()), (Some(frozen), Some(&trials)));
    assert_eq!(artifact_reads(&world), reads, "a frozen flake does not read the passing report");
    world.oracle_settle();
}

#[test]
fn integrating_an_older_flake_asks_the_owners() {
    let mut world = tier_world(false);
    world.store.seed(Box::new([change_claims::finding(FLAKE, FindingKind::Flake)]), Box::new([]));
    let (mut world, chat) = start_chat(world);
    baseline(&mut world);
    land(&mut world, &chat, 93, CLAIM_WORDS, b"checkout", b"fixed");
    let ask = flake(&world).ask.as_ref().expect("fallback acceptance on the integrated claim");
    assert_eq!((ask.claim, ask.asked, ask.why.as_deref()), (1, None, Some(b"its rate is unknown".as_slice())));
    world.oracle_settle();
}
