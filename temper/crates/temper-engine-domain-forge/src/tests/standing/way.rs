use super::*;
use crate::change_way::{ChangeWay, WayCharter, WayGate, WayPathRule, WayRequirements, way_gate_number};
use jig_domain_people::ApplicationScope;
use skein_forge::api::{Answer, Check, Error, Op, Read};

pub(crate) fn policy() -> ChangeWay {
    ChangeWay {
        producer: None,
        landing: WayRequirements { ci: false, up_to_date: false, approvals: Box::new([]) },
        gates: Box::new([]),
        rules: Box::new([]),
    }
}

pub(crate) fn owner() -> RuleApproval {
    RuleApproval { role: 0, people: 1, freshness: JudgeFreshness::Exact }
}

#[test]
fn a_way_sign_off_controls_queue_and_turn_admission_and_is_counted_at_merge() {
    let (mut d, evidence) = fixture();
    keep(&mut d, 0, 1, rule());
    let mut way = policy();
    way.landing.approvals = Box::new([owner()]);
    let row = d.changes.get_mut(&CHANGE).unwrap();
    row.way_policy = Some(Box::new(way));
    row.pull = Some(1);
    row.change.state = change::State::Queued { head: HEAD, ready_since: env().wall };
    let owner = Reviewer { role: 0, ..reviewers()[0] };
    for (reviews, expected) in [([].as_slice(), JudgeVerdict::Wait), ([owner].as_slice(), JudgeVerdict::Met)] {
        let met = expected == JudgeVerdict::Met;
        assert!(d.keep_review_facts(env().wall, CHANGE, facts_at(HEAD, true, Box::from(reviews))));
        let row = d.change(CHANGE).unwrap();
        let (ready, _) = domain::queue_ready(&d, row, &LIMITS);
        assert_eq!(ready.len(), u32::from(met));
        assert_eq!(domain::first_in_queue(&d, row, env().wall, &LIMITS), if met { Some(CHANGE) } else { None });
        let panel = d.panel(CHANGE, ApplicationScope::Project(5), env().wall, &LIMITS).unwrap();
        assert_eq!(panel.approvals[0].remaining, Some(u32::from(!met)));
        assert_eq!(panel.approvals[0].counted.as_ref(), reviews);
        assert_eq!(judged(&d, 5, &evidence, reviews), Some(expected));
        let signed = d.landing_sign_offs(CHANGE, HEAD, &evidence, reviews);
        if met {
            assert_eq!(signed.as_ref(), [SignOff { person: owner.person, head: HEAD, at: owner.at }]);
        } else {
            assert!(signed.is_empty());
        }

        let row = d.changes.get_mut(&CHANGE).unwrap();
        row.change.way = change::Way::Turn;
        row.change.state = change::State::Ready { head: HEAD, ready_since: env().wall };
        assert_eq!(d.waiting_changes(REPO, b"main").len(), usize::from(met));
        let row = d.changes.get_mut(&CHANGE).unwrap();
        row.change.way = change::Way::Queue;
        row.change.state = change::State::Queued { head: HEAD, ready_since: env().wall };
    }
}

#[test]
fn a_ways_up_to_date_wait_adds_to_a_floor_that_does_not_update() {
    let (mut d, mut evidence) = fixture();
    keep(&mut d, 0, 1, rule());
    let mut way = policy();
    way.landing.up_to_date = true;
    d.changes.get_mut(&CHANGE).unwrap().way_policy = Some(Box::new(way));
    let change = d.change(CHANGE).unwrap();
    assert_eq!(d.change_requires(change, &adopted(), Touched::UNKNOWN), Requires { ci: false, up_to_date: true });
    for (contains, expected) in [
        (change::Status::Unknown, JudgeVerdict::Wait),
        (change::Status::Failed, JudgeVerdict::Refuse),
        (change::Status::Passed, JudgeVerdict::Met),
    ] {
        evidence.contains_base = contains;
        assert_eq!(judged(&d, 6, &evidence, &[]), Some(expected));
    }
}

fn compare_step(d: &mut Domain, path: &[u8], known: bool) {
    fixtures::step_change(d);
    fixtures::answer_next(d, Ok(Answer::Commit(HEAD)));
    fixtures::answer_next(d, Ok(Answer::Commit(fixtures::BASE)));
    let pull = skein_forge::api::Pull { ci: skein_forge::api::Ci::Pending, ..fixtures::open_pull() };
    fixtures::answer_next(d, Ok(Answer::Pull(pull)));
    fixtures::finish_open_checks(d, Check::Pending);
    fixtures::answer_next(d, Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }));
    let (call, op) = fixtures::next_call(d);
    assert_eq!(op, Op::Read(Read::Compare { before: fixtures::BASE, after: HEAD }));
    let answer = if known {
        Ok(Answer::Compare {
            before: fixtures::BASE,
            after: HEAD,
            ahead: 1,
            behind: 0,
            files: Box::new([path.into()]),
            changed: 1,
        })
    } else {
        Err(Error::Missing)
    };
    let requests = fixtures::answer_at(d, &env(), call, answer);
    fixtures::ordinary_method_probes(d, &env(), requests);
}

#[test]
fn way_defaults_add_ci_and_select_path_only_gates_at_the_compared_head() {
    for (path, known, path_only, covered, gate_runs) in [
        (b"docs/a.md".as_slice(), true, true, true, true),
        (b"src/a.rs".as_slice(), true, true, false, false),
        (b"src/a.rs".as_slice(), false, true, true, true),
        (b"src/a.rs".as_slice(), true, false, false, true),
        (b"docs/a.md".as_slice(), true, false, true, true),
    ] {
        let mut d = queued_fixture();
        keep(&mut d, 0, 1, rule());
        let mut way = policy();
        way.gates = Box::new([WayGate {
            name: b"review".as_slice().into(),
            defaults: true,
            path_only,
            charter: WayCharter::Project(b"lens".as_slice().into()),
            llm: None,
        }]);
        way.rules = Box::new([WayPathRule {
            patterns: Box::new([b"docs/**".as_slice().into()]),
            gates: Box::new([b"review".as_slice().into()]),
            landing: WayRequirements { ci: true, ..way.landing.clone() },
        }]);
        d.changes.get_mut(&CHANGE).unwrap().way_policy = Some(Box::new(way));
        compare_step(&mut d, path, known);
        let row = d.change(CHANGE).unwrap();
        let panel = d.panel(CHANGE, ApplicationScope::Project(5), env().wall, &LIMITS).unwrap();
        assert_eq!(panel.ci_required, covered);
        assert_eq!(panel.gates.len(), usize::from(gate_runs));
        assert_eq!(d.change_requires(row, &adopted(), d.change_touched(CHANGE)).ci, covered);
        if gate_runs {
            assert_eq!(panel.gates[0].number, way_gate_number(0));
        }

        let (_, mut evidence) = fixture();
        evidence.touched = d.change_touched(CHANGE);
        evidence.gates = Box::new([]);
        evidence.ci = change::Status::Pending;
        assert_eq!(
            judged(&d, 5, &evidence, &[]),
            Some(if covered || gate_runs { JudgeVerdict::Wait } else { JudgeVerdict::Met })
        );
        evidence.gates = Box::new([change::GateReport {
            revision: 0,
            number: way_gate_number(0),
            head: HEAD,
            status: change::Status::Passed,
        }]);
        assert_eq!(judged(&d, 5, &evidence, &[]), Some(if covered { JudgeVerdict::Wait } else { JudgeVerdict::Met }));
        evidence.ci = change::Status::Passed;
        evidence.gates[0].status = change::Status::Failed;
        assert_eq!(
            judged(&d, 5, &evidence, &[]),
            Some(if gate_runs { JudgeVerdict::Refuse } else { JudgeVerdict::Met })
        );
    }
}

fn floor_gate() -> LandingRule {
    let mut floor = rule();
    floor.gates = Box::new([RuleGate { number: 1, blocking: true, freshness: JudgeFreshness::Exact }]);
    floor
}

#[test]
fn either_review_can_refuse_when_the_floor_and_way_have_different_judges() {
    let (mut d, mut evidence) = fixture();
    keep(&mut d, 0, 1, floor_gate());
    let mut way = policy();
    way.gates = Box::new([WayGate {
        name: b"review".as_slice().into(),
        defaults: false,
        path_only: false,
        charter: WayCharter::Project(b"lens".as_slice().into()),
        llm: None,
    }]);
    d.changes.get_mut(&CHANGE).unwrap().way_policy = Some(Box::new(way));
    let row = d.change(CHANGE).unwrap();
    let selected = d.step_gates(&LIMITS, row, &adopted(), Touched::UNKNOWN).unwrap();
    let way_number = way_gate_number(0);
    assert_eq!(selected.len(), 2);
    assert_eq!((selected[0].number, selected[1].number), (1, way_number));
    evidence.gates = Box::new([evidence.gates[0], change::GateReport { number: way_number, ..evidence.gates[0] }]);
    assert_eq!(judged(&d, 5, &evidence, &[]), Some(JudgeVerdict::Met));
    for rejected in [0, 1] {
        evidence.gates[rejected].status = change::Status::Failed;
        assert_eq!(judged(&d, 5, &evidence, &[]), Some(JudgeVerdict::Refuse));
        evidence.gates[rejected].status = change::Status::Passed;
    }
}

#[test]
fn the_ways_deployment_reviewer_shares_the_floor_review_but_not_a_check() {
    let (mut d, mut evidence) = fixture();
    keep(&mut d, 0, 1, floor_gate());
    let mut way = policy();
    let row = d.changes.get_mut(&CHANGE).unwrap();
    way.gates = Box::new([WayGate {
        name: b"review".as_slice().into(),
        defaults: false,
        path_only: false,
        charter: WayCharter::Deployment(row.review_charter),
        llm: None,
    }]);
    row.way_policy = Some(Box::new(way));
    let row = d.change(CHANGE).unwrap();
    let repo = adopted();
    let selected = d.step_gates(&LIMITS, row, &repo, Touched::UNKNOWN).unwrap();
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[0].number, 1);
    assert_eq!(judged(&d, 5, &evidence, &[]), Some(JudgeVerdict::Met));

    let mut repo = repo;
    repo.ci = false;
    repo.checks = Box::new([1]);
    let selected = d.step_gates(&LIMITS, row, &repo, Touched::UNKNOWN).unwrap();
    assert_eq!(selected.len(), 2);
    assert_eq!(selected[0].kind, change::GateKind::Check);
    assert_eq!(selected[1].number, way_gate_number(0));
    d.repositories.insert(repo.provider, Box::new(repo)).unwrap();
    assert_eq!(judged(&d, 5, &evidence, &[]), Some(JudgeVerdict::Wait));
    evidence.gates =
        Box::new([evidence.gates[0], change::GateReport { number: way_gate_number(0), ..evidence.gates[0] }]);
    assert_eq!(judged(&d, 5, &evidence, &[]), Some(JudgeVerdict::Met));
}
