//! Blocking judgement at the round prefix.
use skein_forge::api;
use temper_engine_domain_forge as top;
use temper_engine_domain_forge_change as change;
use temper_engine_domain_forge_landing as landing;
use temper_engine_forge_world::{
    World, changes,
    landings::{self, CHANGE, LANDING},
    translate,
};
const MEMBER: &[u8] = b"temper/51";
const GATE: u64 = 9;
const SETTLED_REPORT: &[u8] =
    br#"{"combined":[{"member":1,"by":"merge","settled":{"with":"branch","count":1,"files":["FILE"],"cut":false}}]}"#;
fn reviewed(kind: change::GateKind, freshness: change::Freshness) -> World {
    let mut world = landings::turn_world();
    world.produce(MEMBER);
    world.push_file(b"main", b"base", b"base moved");
    let head = translate::commit(world.branch(MEMBER));
    let mut row = changes::change_row();
    row.pull = Some(world.open_pull(MEMBER, b"main"));
    row.change.last_head = Some(head);
    row.change.ready_since = Some(world.wall());
    row.change.state = change::State::Ready { head, ready_since: world.wall() };
    row.change.gates = Box::new([change::Gate { number: GATE, kind, blocking: true, freshness, eager: true }]);
    row.change.clean = Box::new([]);
    row.verdicts = Box::new([change::GateReport { revision: 0, number: GATE, head, status: change::Status::Passed }]);
    world.event(top::Event::Change { row });
    assert_eq!(world.change(CHANGE).change.gates.len(), 1);
    let row = landings::landing_row(world.change(CHANGE));
    landings::register(&mut world, row);
    world
}
fn prepare_prefix(world: &mut World, first: u64, report: &[u8], squash: bool) -> api::Commit {
    for entry in first..first + 40 {
        if matches!(landings::step_landing_raw(world, LANDING, entry), landing::Decision::Prepare { .. }) {
            let member = &world.landing(LANDING).landing.members[0];
            assert_eq!(member.candidate, None);
            assert_eq!(member.settled, None, "no settlement without a prefix");
            let prefix = translate::commit(world.prepare_landing(LANDING, squash));
            if !report.is_empty() {
                landings::step_landing_report(world, LANDING, entry + 1, report);
            }
            return prefix;
        }
    }
    panic!("no prepare: {:?}", world.landing(LANDING));
}
fn request_judgement(world: &mut World, first: u64) -> api::Commit {
    for entry in first..first + 40 {
        let decision = landings::step_landing(world, LANDING, entry);
        if decision == (landing::Decision::Judge { member: 0 }) {
            return world.landing(LANDING).landing.members[0].candidate.expect("prefix");
        }
        assert_ne!(decision, landing::Decision::Finish, "judgement is asked at the prefix");
    }
    panic!("no prefix judgement: {:?}", world.landing(LANDING));
}
fn change_step(world: &mut World, entry: u64) -> change::Decision {
    changes::change_step_task(world, CHANGE, entry, change::Status::Passed, Box::new([]), false, false)
}
fn ask_gate(world: &mut World, prefix: api::Commit, entry: u64) {
    assert_eq!(
        change_step(world, entry),
        change::Decision::Delegate(change::Delegate::Gate { number: GATE, head: prefix })
    );
    world.event(top::Event::Delegated {
        task: CHANGE,
        child: 71,
        kind: change::Delegate::Gate { number: GATE, head: prefix },
        close_at: None,
        recipe: None,
    });
}
fn verdict(world: &mut World, passed: bool) {
    world.event(top::Event::DelegateResult {
        review_verdict: true,
        ended_at: None,
        task: CHANGE,
        child: 71,
        status: if passed { change::Status::Passed } else { change::Status::Failed },
        failed: false,
        lost: false,
        cancelled: false,
        no_change: false,
        flake: false,
        no_test: false,
        words: b"reviewed the prefix".as_slice().into(),
    });
}
fn judge_settled_prefix(world: &mut World, prefix: api::Commit, expected: landing::Settlement) {
    assert_eq!(request_judgement(world, 150), prefix);
    assert_eq!(world.landing(LANDING).landing.members[0].settled, Some(expected.clone()));
    ask_gate(world, prefix, 200);
    world.restart();
    assert_eq!(world.landing(LANDING).landing.members[0].settled, Some(expected));
    let mut waiting = false;
    for entry in 210..250 {
        let decision = landings::step_landing(world, LANDING, entry);
        assert_ne!(decision, landing::Decision::Finish);
        if decision == (landing::Decision::Wait { until: None, on: landing::Awaited::Judgement { member: 0 } }) {
            waiting = true;
            break;
        }
    }
    assert!(waiting, "the landing waits for the prefix review");
    assert!(world.landing(LANDING).landing.members[0].landed.is_none());
    verdict(world, true);
    change_step(world, 250);
    landings::drive_landing(world, LANDING);
    assert_eq!(world.landing(LANDING).landing.members[0].landed, Some(prefix));
}

#[test]
fn a_reported_settlement_asks_for_clean_review_at_the_prefix_and_waits() {
    let mut world = reviewed(change::GateKind::Agent, change::Freshness::Clean);
    let prefix = prepare_prefix(&mut world, 100, SETTLED_REPORT, false);
    let settlement =
        landing::Settlement { earlier: false, count: 1, files: Box::new([b"FILE".as_slice().into()]), cut: false };
    judge_settled_prefix(&mut world, prefix, settlement);
}

#[test]
fn an_unreported_prefix_asks_for_clean_review_at_the_prefix_and_waits() {
    for squash in [false, true] {
        let mut world = reviewed(change::GateKind::Agent, change::Freshness::Clean);
        let prefix = prepare_prefix(&mut world, 100, b"", squash);
        let unknown = landing::Settlement { earlier: false, count: 0, files: Box::new([]), cut: false };
        judge_settled_prefix(&mut world, prefix, unknown);
    }
}

#[test]
fn exact_reviews_and_checks_wait_at_the_round_pull_beside_tests_and_survive_restart() {
    for (kind, freshness) in
        [(change::GateKind::Agent, change::Freshness::Exact), (change::GateKind::Check, change::Freshness::Clean)]
    {
        let mut world = reviewed(kind, freshness);
        let prefix = request_judgement(&mut world, 100);
        ask_gate(&mut world, prefix, 200);
        let expected = world.change(CHANGE).change.state.clone();
        let change::State::Judging { target, .. } = &expected else { panic!("judging is durable") };
        let row = &world.landing(LANDING).landing;
        assert_eq!(
            (target.landing, target.round, Some(target.pull), &target.branch, &target.base, target.prefix),
            (LANDING, row.preparation, row.round.pull, &row.round.branch, &row.branch, prefix)
        );
        assert_ne!(Some(target.pull), world.change(CHANGE).pull);
        let workspace = world
            .workspace_item(top::items::Seed {
                project: landings::PROJECT,
                modify: false,
                task: 71,
                parent: Some(CHANGE),
                repository: temper_engine_forge_world::REPO,
                run_branch: Box::new([]),
                saved_branch: None,
            })
            .expect("review checkout");
        assert_eq!(workspace.start, top::items::Start::Branch(target.branch.clone()));
        assert_eq!(workspace.push, None);
        let brief = String::from_utf8(world.pull_brief(CHANGE, prefix).into_vec()).expect("pull brief");
        assert!(
            brief.contains(&format!(
                "Pull request: #{}\nBranch: {}\nBase: main\nHead: ",
                target.pull,
                String::from_utf8_lossy(&target.branch)
            )),
            "{brief}"
        );
        world.restart();
        assert_eq!(world.change(CHANGE).change.state, expected);
        for entry in 210..225 {
            assert_ne!(
                landings::step_landing(&mut world, LANDING, entry),
                landing::Decision::Finish,
                "judgement blocks after tests"
            );
        }
        assert!(world.take_calls().iter().any(|op| matches!(op, api::Op::Write(api::Write::Dispatch { .. }))));
        assert!(world.landing(LANDING).landing.members[0].landed.is_none());
        verdict(&mut world, true);
        change_step(&mut world, 230);
        assert!(matches!(world.change(CHANGE).change.state, change::State::Ready { .. }));
        landings::drive_landing(&mut world, LANDING);
        assert_eq!(world.landing(LANDING).landing.members[0].landed, Some(prefix));
    }
}
