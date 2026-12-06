//! A claim on a change landing directly into the base (temper/docs/design/domain/finding-proofs.md, 5–8).
use super::*;
use crate::forge_routes::{finding_claim_landings as stories, red_findings};

#[test]
fn a_direct_claim_integrates_with_its_junit_sources() {
    use stories::{MAIN, NUMBER, WORDS, finding, merged};
    let (mut world, change, producer) = fixture(true, WORDS);
    land(&mut world, &producer);
    let row = finding(&world, NUMBER);
    let claim = row.claim.as_ref().expect("direct claim");
    assert_eq!((row.state, claim.number, claim.change), (forge_top::FindingState::Claimed, 1, change));
    assert_eq!(claim.branch.as_ref(), MAIN);
    assert_eq!(claim.integrated.expect("integrated at the direct landing").commit, merged(&world, change));
    assert_eq!(claim.sources.as_ref(), [Box::from(b"slow".as_slice())]);
    world.oracle_settle();
}

fn land(world: &mut World, producer: &engine::Assignment) {
    let branch = producer.workspace.repositories[0].push.as_deref().expect("the producer branch");
    crate::forge_routes::change_tool::land_change(world, producer, branch);
}

fn assert_sent_back(junit: bool, words: &[u8], why: &[u8]) {
    use stories::{NUMBER, finding, merged};
    let (mut world, change, producer) = fixture(junit, words);
    land(&mut world, &producer);
    merged(&world, change);
    let row = finding(&world, NUMBER);
    assert_eq!(
        (row.state, row.claims, &row.claim, row.why.as_deref()),
        (forge_top::FindingState::New, 1, &None, Some(why))
    );
    world.oracle_settle();
}

#[test]
fn integration_without_a_test_returns_the_finding_to_triage() {
    assert_sent_back(true, b"Fix checkout\n\nFixes-finding: 4", b"its claim names no test");
}

#[test]
fn integration_without_junit_sources_returns_the_finding_to_triage() {
    assert_sent_back(false, stories::WORDS, b"no gate or tier of org/repo lists the tests it runs");
}

#[test]
fn a_landing_does_not_claim_a_dropped_finding_or_cleared_red() {
    use forge_top::{FindingKind, FindingState};
    const DROPPED: u32 = 4;
    const CLEARED: u32 = 5;
    let dropped = forge_top::Finding { state: FindingState::Dropped, ..finding_row(DROPPED, FindingKind::Feedback) };
    let red = forge_top::Finding {
        cleared: Some(forge_top::findings::FindingCleared { run: 1, at: skein_lib::Wall::EPOCH }),
        ..finding_row(CLEARED, FindingKind::Red)
    };
    let (mut world, _, producer) = fixture_with_findings(
        fixture_world(true),
        b"A fix for two findings\n\nFixes-finding: 4\nFixes-finding: 5",
        Box::new([finding_record(dropped), finding_record(red)]),
    );
    land(&mut world, &producer);
    for number in [DROPPED, CLEARED] {
        let row = stories::finding(&world, number);
        assert_eq!((row.claims, &row.claim), (0, &None), "finding {number}");
    }
    world.oracle_settle();
}

#[test]
fn a_revert_of_an_integrated_claim_starts_the_owners_holding() {
    use forge_top::settings::{AreaOwner, ProjectTriager, Value};
    use forge_top::{FindingKind, FindingState};
    use stories::{MAIN, NUMBER, merged};
    const REVERT: u64 = 96;
    const TRIAGER_KIND: u32 = 15;
    const SET_TRIAGER: u8 = 95;
    let mut world = fixture_world(true);
    world.declare_settings_kinds();
    let (mut world, fixed, producer) = fixture_with_findings(
        world,
        b"Fix checkout\n\nFixes-finding: 4",
        Box::new([finding(NUMBER, FindingKind::Feedback)]),
    );
    let tasks::Party::Task(owner) = live_task(&world, fixed).requester else {
        panic!("the change belongs to its coordinator")
    };
    let chat = world.assigned.iter().find(|run| run.task == owner).expect("the coordinator runs").clone();
    red_findings::save_setting(
        &mut world,
        PROJECT,
        TRIAGER_KIND,
        &Value::ProjectTriager(ProjectTriager { owner: AreaOwner::Task(chat.task) }),
        SET_TRIAGER,
    );
    land(&mut world, &producer);
    let original = stories::finding(&world, NUMBER).holding.clone();
    let reverted = merged(&world, fixed);
    let (change, producer) = delegate(&mut world, &chat, REVERT, b"Revert the checkout");
    land_revert(&mut world, change, &producer, MAIN, reverted);
    let pull = crate::forge_routes::goal_landing::row(&world, change).pull.expect("a reverting pull");
    let row = stories::finding(&world, NUMBER);
    let holding = row.holding.as_ref().expect("the returned finding has a holding");
    assert_eq!((row.state, row.goal, row.hander, &row.claim, row.claims), (FindingState::New, None, None, &None, 1));
    assert_eq!(row.why.as_deref(), Some(format!("its claim was reverted by #{pull}").as_bytes()));
    assert_eq!(holding.holder, Some(chat.task));
    assert!(holding.generation > original.expect("the integrated claim settled its holding").generation);
    world.oracle_settle();
}
