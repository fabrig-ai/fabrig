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

#[test]
fn a_person_proof_asks_the_filer_with_a_role_and_otherwise_asks_owners() {
    use forge_top::{Filer, FindingKind, FindingState, FindingsFilter};
    const OWNER: u64 = 1;
    const TASK_FILED: u32 = 5;
    const WITHOUT_ROLE: u32 = 6;
    const PARTY_FILED: u32 = 7;
    let mut world = World::configured_limits(
        true,
        true,
        false,
        READY_TICKS,
        Gate::default(),
        Some(jig_protocol_config_fixtures::small().core.documents),
        StoryLimits { spec_bytes: Some(4096), ..StoryLimits::default() },
    );
    let filings = [(TASK_FILED, Filer::Task(40)), (WITHOUT_ROLE, Filer::Party(9))].map(|(number, filer)| {
        finding_record(forge_top::Finding { filer, ..finding_row(number, FindingKind::Feedback) })
    });
    world.store.seed(Box::new(filings), Box::new([]));
    let mut world = super::super::change_tool::coordinated(world);
    let owner = world.signed_in.expect("owner signed in");
    crate::forge_routes::paths::sign_in_reader(&mut world);
    world.send(engine::Event::Party(engine::PartyInput::Application {
        scope: people::ApplicationScope::Project(PROJECT),
        reply_to: ReplyTo::new(Token::new(917)),
        sign_in: world.signed_in.expect("the reader signed in"),
        key: [17; 16],
        digest: [0; 32],
        carried: None,
        request: engine::Application::FileFinding(forge_top::FileFinding {
            kind: FindingKind::Feedback,
            ..crate::findings::file(None)
        }),
    }));
    world.until(Until::Ready);
    let Filer::Party(filer) = stories::finding(&world, PARTY_FILED).filer else { panic!("a person's filing") };
    assert_ne!(filer, OWNER);
    world.signed_in = Some(owner);
    world.send(protocol::hello_slots(CHANNEL, 2, Box::new([])));
    let chat = super::super::change_tool::coordinator(&mut world, 92, 400);
    let (_, producer) =
        delegate(&mut world, &chat, 94, b"Fix checkout\n\nFixes-finding: 5\nFixes-finding: 6\nFixes-finding: 7");
    land(&mut world, &producer);

    for (number, asked) in [(PARTY_FILED, Some(filer)), (TASK_FILED, None), (WITHOUT_ROLE, None)] {
        let row = stories::finding(&world, number);
        let claim = row.claim.as_ref().expect("integrated claim");
        let ask = row.ask.as_ref().expect("the integration asked for acceptance");
        assert_eq!(row.state, FindingState::Claimed);
        assert_eq!(
            (ask.claim, ask.asked, ask.since, ask.raised, &ask.why),
            (claim.number, asked, claim.integrated.expect("integration").at, false, &None,)
        );
    }
    let mine = FindingsFilter::Triage { state: Some(FindingState::New), mine: true };
    let member = crate::findings::findings_document(&world.root, PROJECT, filer, mine);
    assert_eq!(member.rows.iter().map(|row| row.number).collect::<Vec<_>>(), [PARTY_FILED]);
    assert_eq!(member.rows[0].ask.as_ref().expect("ask in the row").asked, Some(filer));
    let owner = crate::findings::findings_document(&world.root, PROJECT, OWNER, mine);
    assert_eq!(owner.rows.iter().map(|row| row.number).collect::<Vec<_>>(), [WITHOUT_ROLE, TASK_FILED]);
    assert!(owner.rows.iter().all(|row| row.ask.as_ref().is_some_and(|ask| ask.asked.is_none())));
    world.oracle_settle();
}
