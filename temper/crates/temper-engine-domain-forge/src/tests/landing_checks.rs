//! A repo and its landing check use the same file and deployment figures
//! (temper/docs/design/protocol/landing-file.md, 5).
use super::*;
use crate::tests::LIMITS;
use temper_protocol_temper_dir::LANDING_TOML;

// One above LIMITS.rerun_processes; FOUR is at the figure.
const FOUR: &[u8] = b"[landing]\nflakes = { rerun = 4 }\n";
const FIVE: &[u8] = b"[landing]\nflakes = { rerun = 5 }\n";
const REFUSED: &[u8] = b".temper/landing.toml:2: `flakes`: 5 is past this deployment's checkout.rerun_processes, 4";

#[test]
fn a_landing_candidate_cannot_exceed_the_deployments_rerun_figure() {
    assert_eq!(LIMITS.rerun_processes, 4);
    let mut admitted = Turn::with_method(true, false, false, &[file(LANDING_TOML, FOUR)]);
    let requests = admitted.step(91, ReadFault::None);
    let members = evidence(&requests, 91);
    assert_eq!(members.len(), 1);
    assert_eq!(
        members[0].facts.temper_dir.check,
        TemperDirCheck::Passed { tree: admitted.candidate, ci: CiEvidence::default() }
    );

    let mut turn = Turn::with_method(true, false, false, &[file(LANDING_TOML, FIVE)]);
    let requests = turn.step(91, ReadFault::None);
    let why = policy::Leave::TemperDir { red: turn.candidate, green: turn.base };
    assert!(requests.iter().any(|r| matches!(
        r,
        Request::LandingDecision { decision: policy::Decision::Leave { member: 0, why: actual }, .. } if *actual == why
    )));
    let repaired = turn.d.change(FIRST).expect("covered change");
    assert!(matches!(repaired.change.state, change::State::Repairing { requested: false, .. }));
    assert!(repaired.temper_dir_fault.as_deref().expect("repair account").ends_with(REFUSED));
    assert_eq!(turn.forge.branch_tip(MAIN), turn.base);
}

#[test]
fn home_landing_revision_keeps_the_last_good_file() {
    let mut world = World::new(37, Vec::new());
    world.restore_home();
    world.trigger(None);
    world.settle();
    assert!(world.d.home_landing_revision(PROJECT).is_none());

    let head = world.advance(LANDING_TOML, FOUR);
    world.trigger(Some(head));
    world.settle();
    let revision = world.d.home_landing_revision(PROJECT).expect("the home's good read");
    assert!(revision.method);
    assert_eq!(revision.commit, Some(head));
    assert_eq!(revision.landing_file(), Some(FOUR));
    assert_eq!(revision.files.as_ref(), [DotTemperFile { path: LANDING_TOML.into(), bytes: FOUR.into() }]);
    assert!(world.d.judge_temper_revision(revision, world.d.deployment_charters()).faults.is_empty());

    let red = world.advance(LANDING_TOML, FIVE);
    world.trigger(Some(red));
    world.settle();
    let revision = world.d.home_landing_revision(PROJECT).expect("the home's last good read");
    assert_eq!(revision.commit, Some(head));
    assert_eq!(revision.landing_file(), Some(FOUR));
    assert!(revision.refused.as_ref().expect("the newer read was refused").words.ends_with(REFUSED));
}
