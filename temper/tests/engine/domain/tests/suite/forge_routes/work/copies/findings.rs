//! Findings in a goal's assigned brief (temper/docs/design/domain/finding-acceptance.md, 3).
use super::super::super::{change_claims, goal_branch, live_task};
use super::*;
use forge_top::{Finding, FindingCleared, FindingKind, FindingProof, FindingState, ProofChoice, Severity};

const OPEN: &str =
    "Findings you fix: your goal lands only once each is claimed by a change it lands, or returned with why.\n";
const CLOSE: &str = "A change claims finding N with a line Fixes-finding: N in its commits' trailers or its pull request's body, and names its test with Finding-test: N TEST where its proof is test; the finding tool's return act, with its number and why, returns one to its owner.\n";
const FIRST: &str = "finding 1/1: qa, high, proof test: Broken test\n";
const SECOND: &str = "finding 1/2: red, high, proof runs: Red after landing on main: tier slow\n";
const GOAL_REQUEST: u8 = 92;
const CI_ALWAYS_PASSES: u32 = 1000;
const TITLE_BYTES: usize = 200; // The stored finding title's bound.
const RETRY_DELAY: Duration = Duration::from_secs(60); // Longer than the ticks to fence the answer and restart.

fn section(run: &engine::Assignment) -> Option<Box<[u8]>> {
    let charter = temper_engine_smith::charter(run);
    let mut sections = charter.brief.sections.iter().filter(|section| section.title.as_ref() == b"Findings you fix");
    let text = sections.next().map(|section| section.text.clone());
    assert!(sections.next().is_none(), "only one Findings you fix section per brief");
    text
}

fn start(brief: Option<engine::BriefLimits>) -> (World, u64) {
    let brief = Some(brief.unwrap_or(temper_limits_fixtures::small().root.brief));
    let world = World::configured_limits(
        true,
        true,
        false,
        CI_ALWAYS_PASSES,
        Gate::default(),
        None,
        goal_branch::with_goals(StoryLimits { brief, ..StoryLimits::default() }),
    )
    .with_transient_retry(tasks::Retry { retries: 1, base: RETRY_DELAY, max: RETRY_DELAY });
    let mut world = goal_branch::method(world);
    // Leave the task due with no worker, so the findings exist before its first plan.
    let goal = goal_branch::start_goal(&mut world, GOAL_REQUEST, goal_branch::goal_request(goal_branch::DEFAULT_WORDS));
    world.until(Until::ForgeReplies);
    (world, goal)
}

fn restore_findings(world: &mut World, rows: impl IntoIterator<Item = Finding>) {
    world.store.seed(rows.into_iter().map(change_claims::finding_record).collect(), Box::new([]));
    world.restart_same();
}

fn routed(goal: u64, number: u32, kind: FindingKind, title: &str) -> Finding {
    Finding {
        state: FindingState::Routed,
        goal: Some(goal),
        severity: Severity::High,
        title: title.as_bytes().into(),
        ..change_claims::finding_row(number, kind)
    }
}

fn qa(goal: u64) -> Finding {
    routed(goal, 1, FindingKind::Qa, "Broken test")
}

fn red(goal: u64) -> Finding {
    routed(goal, 2, FindingKind::Red, "Red after landing on main: tier slow")
}

fn host(world: &mut World) {
    world.send(protocol::hello_slots(CHANNEL, 2, Box::new([])));
}

fn assign(world: &mut World, goal: u64, rows: impl IntoIterator<Item = Finding>) -> engine::Assignment {
    restore_findings(world, rows);
    host(world);
    first_turn(world, goal)
}

fn full(lines: &str) -> String {
    format!("{OPEN}{lines}{CLOSE}")
}

#[test]
fn a_goal_brief_lists_its_routed_findings_in_order() {
    let (mut world, goal) = start(None);
    let mut cleared = red(goal);
    cleared.number = 3;
    cleared.cleared = Some(FindingCleared { run: 1, at: cleared.at });
    let run = assign(&mut world, goal, [cleared, red(goal), qa(goal)]);
    assert_eq!(section(&run).as_deref(), Some(full(&format!("{FIRST}{SECOND}")).as_bytes()));
    world.close();
}

#[test]
fn a_goal_without_uncleared_routes_has_no_findings_section() {
    for cleared_red in [false, true] {
        let (mut world, goal) = start(None);
        let mut cleared = red(goal);
        cleared.cleared = Some(FindingCleared { run: 1, at: cleared.at });
        let run = assign(&mut world, goal, cleared_red.then_some(cleared));
        assert_eq!(section(&run), None);
        world.close();
    }
}

#[test]
fn a_fresh_run_reads_the_goals_current_routes() {
    const REMAINING: &str = "finding 1/1: qa, high, proof person: Broken test\n";
    let (mut world, goal) = start(None);
    let mut first = qa(goal);
    first.proof =
        Some(ProofChoice { proof: FindingProof::Person, why: Some(b"Needs demonstration".as_slice().into()) });
    let mut dropped = red(goal);
    let run = assign(&mut world, goal, [first, dropped.clone()]);
    let failed = world.protocol.answer(
        CHANNEL,
        goal,
        run.attempt,
        0,
        tasks::End::Failed(tasks::Class::Transient),
        engine::Parts::none(),
    );
    world.send(failed);
    world.until(Until::ForgeReplies);
    let tasks::Phase::Active(tasks::Active::BackingOff { until }) = live_task(&world, goal).phase else {
        panic!("a fresh run is due after the transient failure");
    };
    dropped.state = FindingState::Dropped;
    restore_findings(&mut world, [dropped]);
    world.until(Until::ForgeReplies);
    world.advance_to(Time::from_nanos(until.as_nanos()).max(world.env.now));
    world.until(Until::SecondAssignment);
    let next = world.assigned.last().expect("retried goal");
    assert_eq!(section(next).as_deref(), Some(full(REMAINING).as_bytes()));
    world.close();
}

#[test]
fn a_findings_cut_keeps_whole_lines_and_the_count() {
    const PREFIX: &str = "finding 1/1: qa, high, proof test: ";
    const OMITTED: &str = "and 2 more.\n";
    // One retained line with its LF, plus the framing and omitted count.
    const READ_BYTES: usize = OPEN.len() + PREFIX.len() + TITLE_BYTES + 1 + OMITTED.len() + CLOSE.len();
    let mut brief = temper_limits_fixtures::small().root.brief;
    brief.read_bytes = READ_BYTES.try_into().expect("small section bound");
    let (mut world, goal) = start(Some(brief));
    let title = format!("{}é", "x".repeat(TITLE_BYTES - "é".len()));
    let first = routed(goal, 1, FindingKind::Qa, &title);
    let third = routed(goal, 3, FindingKind::Qa, "One more to fix");
    let run = assign(&mut world, goal, [third, red(goal), first]);
    assert_eq!(section(&run).as_deref(), Some(full(&format!("{PREFIX}{title}\n{OMITTED}")).as_bytes()));
    world.close();
}

#[test]
fn a_finding_line_does_not_split_a_utf8_character() {
    const PROJECT: u32 = u32::MAX;
    const FINDING: u32 = u32::MAX;
    const GOAL: u64 = 1;
    const PREFIX: &str = "finding 4294967295/4294967295: feedback, medium, proof person: ";
    const LINE_BYTES: usize = 256; // A multibyte character starts at its last byte.
    let kept = "x".repeat(LINE_BYTES - 1 - PREFIX.len());
    let row = Finding {
        project: PROJECT,
        severity: Severity::Medium,
        ..routed(GOAL, FINDING, FindingKind::Feedback, &format!("{kept}é"))
    };
    assert_eq!(forge_top::findings::routed_brief_line(&row).as_ref(), format!("{PREFIX}{kept}").as_bytes());
}

#[test]
fn the_briefs_total_budget_recuts_findings_by_line() {
    const OMITTED: &str = "and 2 more.\n";
    const TOTAL_BYTES: u32 = 1000; // Room for the goal's other sections and one short finding, not the long ones.
    let mut brief = temper_limits_fixtures::small().root.brief;
    brief.brief_bytes = TOTAL_BYTES;
    let (mut world, goal) = start(Some(brief));
    let title = "x".repeat(TITLE_BYTES);
    let second = routed(goal, 2, FindingKind::Qa, &title);
    let third = routed(goal, 3, FindingKind::Qa, &title);
    let run = assign(&mut world, goal, [third, second, qa(goal)]);
    assert_eq!(section(&run).as_deref(), Some(full(&format!("{FIRST}{OMITTED}")).as_bytes()));
    world.close();
}

#[test]
fn findings_cannot_be_dropped_when_the_brief_is_full() {
    const SLOTS: u32 = 3; // The scripted goal already requires Task, Now and Recipes.
    let mut brief = temper_limits_fixtures::small().root.brief;
    brief.sections = SLOTS;
    let (mut world, goal) = start(Some(brief));
    restore_findings(&mut world, [qa(goal)]);
    host(&mut world);
    world.until(Until::ForgeReplies);
    let mut refusal = None;
    while let Some(fact) = world.root.pop_fact() {
        if let engine::Fact::BriefFailed { task, counts, reason } = fact
            && task == goal
        {
            refusal = Some((counts, reason));
        }
    }
    assert_eq!(refusal, Some(("permanent", b"brief: no room for its required sections".as_slice().into())));
    world.close();
}
