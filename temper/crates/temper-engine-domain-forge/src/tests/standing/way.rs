use super::*;
use crate::change_way::{ChangeWay, WayCharter, WayGate, WayPathRule, WayRequirements, way_gate_number};
use jig_domain_people::ApplicationScope;
use skein_forge::api::{Answer, Check, Error, Op, Read};
use temper_engine_domain_forge_change::Freshness;

pub(crate) fn policy() -> ChangeWay {
    ChangeWay {
        producer: None,
        producer_recipe: None,
        producer_doing: None,
        landing: WayRequirements { ci: false, up_to_date: false, approvals: Box::new([]) },
        gates: Box::new([]),
        rules: Box::new([]),
        way: None,
        priority: None,
        share: None,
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
        let signed = d.landing_sign_offs(CHANGE, HEAD, &evidence, (reviews, None));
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
fn way_approvals_wait_for_both_roles_beside_the_floors_own_count() {
    let (mut d, evidence) = fixture();
    let mut floor = rule();
    floor.approvals = Box::new([RuleApproval { people: 2, ..owner() }]);
    keep(&mut d, 0, 1, floor);
    let mut way = policy();
    let maintainer = RuleApproval { role: 1, ..owner() };
    way.landing.approvals = Box::new([owner(), maintainer]);
    let row = d.changes.get_mut(&CHANGE).unwrap();
    row.way_policy = Some(Box::new(way));
    row.change.state = change::State::Queued { head: HEAD, ready_since: env().wall };
    row.pull = Some(1);
    let project = reviewers()[0];
    let owner = Reviewer { role: 0, person: 8, ..project };
    let other_owner = Reviewer { person: 9, ..owner };
    for (reviews, counts) in [
        ([owner, other_owner].as_slice(), [0, 0, 1]),
        ([project].as_slice(), [2, 1, 0]),
        ([owner, project].as_slice(), [1, 0, 0]),
        ([owner, other_owner, project].as_slice(), [0, 0, 0]),
    ] {
        let met = counts == [0; 3];
        assert!(d.keep_review_facts(env().wall, CHANGE, facts_at(HEAD, true, Box::from(reviews))));
        let (ready, _) = domain::queue_ready(&d, d.change(CHANGE).unwrap(), &LIMITS);
        assert_eq!(ready.len(), u32::from(met));
        assert_eq!(judged(&d, 5, &evidence, reviews), Some(if met { JudgeVerdict::Met } else { JudgeVerdict::Wait }));
        let panel = d.panel(CHANGE, ApplicationScope::Project(5), env().wall, &LIMITS).unwrap();
        assert_eq!(panel.approvals.len(), 3);
        for (line, (scope, role, remaining)) in panel.approvals.iter().zip([
            (0, 0, counts[0]),
            (change_way::WAY_RULE_SCOPE, 0, counts[1]),
            (change_way::WAY_RULE_SCOPE, 1, counts[2]),
        ]) {
            assert_eq!((line.scope, line.rule, line.role, line.remaining), (scope, 1, role, Some(remaining)));
        }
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

fn gather_step(d: &mut Domain, check: Check) -> Queue<Request> {
    fixtures::step_change(d);
    fixtures::answer_next(d, Ok(Answer::Commit(HEAD)));
    fixtures::answer_next(d, Ok(Answer::Commit(fixtures::BASE)));
    let mut pull = fixtures::open_pull();
    if check == Check::Pending {
        pull.ci = skein_forge::api::Ci::Pending;
    }
    fixtures::answer_next(d, Ok(Answer::Pull(pull)));
    fixtures::finish_open_checks(d, check);
    let (call, op) = fixtures::next_call(d);
    assert!(matches!(op, Op::Read(Read::Reviews { .. })));
    fixtures::answer_at(d, &env(), call, Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }))
}

fn walk_step(d: &mut Domain, paths: Option<&[&[u8]]>) {
    use crate::tests::{
        check_temper_dir::nest,
        walk::{Pages, Trees},
    };
    gather_step(d, Check::Pending);
    let mut trees = Trees::new();
    trees.put(fixtures::BASE, Box::new([]));
    let mut root = skein_lib::List::with_capacity(2);
    if let Some(paths) = paths {
        for path in paths {
            root.push(nest(&mut trees, path, 1)).unwrap();
        }
    }
    trees.put(HEAD, root.into_boxed());
    for _ in 0_u32..6 {
        if !fixtures::walking_paths(d) {
            break;
        }
        let (call, op) = fixtures::next_call(d);
        let Op::Read(read @ Read::Tree { .. }) = op else { panic!("a tree read: {op:?}") };
        let answer = if paths.is_some() {
            Ok(trees.answer(&read, Pages::Whole))
        } else {
            Err(Error::TooLarge(skein_forge::api::Excess::unnamed()))
        };
        let requests = fixtures::answer_at(d, &env(), call, answer);
        fixtures::ordinary_method_probes(d, &env(), requests);
    }
}

#[test]
fn way_defaults_add_ci_and_select_path_only_gates_at_the_walked_head() {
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
            blocking: true,
            freshness: Freshness::Exact,
            lens: None,
            max_verdicts: None,
            doing: None,
        }]);
        way.rules = Box::new([WayPathRule {
            patterns: Box::new([b"docs/**".as_slice().into()]),
            gates: Box::new([b"review".as_slice().into()]),
            landing: WayRequirements { ci: true, ..way.landing.clone() },
            unless_only: false,
        }]);
        d.changes.get_mut(&CHANGE).unwrap().way_policy = Some(Box::new(way));
        let paths = [path];
        walk_step(&mut d, if known { Some(&paths) } else { None });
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

#[test]
fn unless_only_defaults_add_ci_only_on_outside_or_unknown_paths() {
    let docs = b"docs/a.md".as_slice();
    let source = b"src/lib.rs".as_slice();
    for (paths, covered) in [
        (Some([docs].as_slice()), false),
        (Some([docs, source].as_slice()), true),
        (None, true),
        (Some([].as_slice()), false),
    ] {
        let mut d = queued_fixture();
        keep(&mut d, 0, 1, rule());
        let mut way = policy();
        way.rules = Box::new([WayPathRule {
            patterns: Box::new([b"docs/**".as_slice().into()]),
            gates: Box::new([]),
            landing: WayRequirements { ci: true, ..way.landing.clone() },
            unless_only: true,
        }]);
        d.changes.get_mut(&CHANGE).unwrap().way_policy = Some(Box::new(way));
        walk_step(&mut d, paths);
        let row = d.change(CHANGE).unwrap();
        let touched = d.change_touched(CHANGE);
        assert_eq!(d.change_requires(row, &adopted(), touched).ci, covered, "{paths:?}");
        let (_, mut evidence) = fixture();
        evidence.touched = touched;
        evidence.ci = change::Status::Pending;
        assert_eq!(judged(&d, 5, &evidence, &[]), Some(if covered { JudgeVerdict::Wait } else { JudgeVerdict::Met }));
    }
}

fn review_gate(charter: WayCharter, blocking: bool, freshness: Freshness) -> WayGate {
    WayGate {
        name: b"review".as_slice().into(),
        defaults: false,
        charter,
        path_only: false,
        blocking,
        freshness,
        lens: None,
        max_verdicts: None,
        doing: None,
        llm: None,
    }
}

fn gated_change(blocking: bool, freshness: Freshness) -> Domain {
    let mut d = queued_fixture();
    keep(&mut d, 0, 1, rule());
    let mut way = policy();
    way.gates = Box::new([review_gate(WayCharter::Project(b"reviewer".as_slice().into()), blocking, freshness)]);
    let row = d.changes.get_mut(&CHANGE).unwrap();
    row.way_policy = Some(Box::new(way));
    row.change.state = change::State::Gating { head: HEAD, asked: Box::new([]) };
    d
}

fn gating_decision(d: &mut Domain) -> change::Decision {
    let gathered = gather_step(d, Check::Passed);
    let requests = fixtures::ordinary_method_probes(d, &env(), gathered);
    for request in &requests {
        if let Request::ChangeDecision { task: CHANGE, decision, .. } = request {
            return decision.clone();
        }
    }
    panic!("no decision: {requests:?}");
}

fn report_review(d: &mut Domain, kind: change::Delegate, status: change::Status) {
    const CHILD: u64 = 52;
    outputs(d, Event::Delegated { task: CHANGE, child: CHILD, kind, close_at: None, recipe: None });
    outputs(
        d,
        Event::DelegateResult {
            ended_at: None,
            task: CHANGE,
            child: CHILD,
            status,
            review_verdict: false,
            no_change: false,
            flake: false,
            no_test: false,
            failed: false,
            lost: false,
            cancelled: false,
            words: b"review remarks".as_slice().into(),
        },
    );
}

#[test]
fn an_advisory_way_review_reports_without_repairing_or_holding_the_merge() {
    for blocking in [false, true] {
        let mut d = gated_change(blocking, Freshness::Exact);
        let number = way_gate_number(0);
        let kind = change::Delegate::Gate { number, head: HEAD };
        assert_eq!(gating_decision(&mut d), change::Decision::Delegate(kind.clone()));
        report_review(&mut d, kind, change::Status::Failed);
        let panel = d.panel(CHANGE, ApplicationScope::Project(5), env().wall, &LIMITS).unwrap();
        assert_eq!((panel.gates[0].blocking, panel.gates[0].verdict), (blocking, change::Status::Failed));
        let (_, mut evidence) = fixture();
        evidence.gates = d.change(CHANGE).unwrap().verdicts.clone();
        if blocking {
            assert_eq!(judged(&d, 5, &evidence, &[]), Some(JudgeVerdict::Refuse));
            assert_eq!(
                gating_decision(&mut d),
                change::Decision::Delegate(change::Delegate::Repair(change::Repair::Gate(number)))
            );
        } else {
            assert_eq!(judged(&d, 5, &evidence, &[]), Some(JudgeVerdict::Met));
            assert_eq!(gating_decision(&mut d), change::Decision::Ready);
            let row = d.changes.get_mut(&CHANGE).unwrap();
            assert_eq!(row.change.repairs, 0);
            row.change.state = change::State::First { head: HEAD, ready_since: env().wall };
            row.change.owns_turn = true;
            assert!(matches!(
                gating_decision(&mut d),
                change::Decision::Effect(change::Effect::Merge { head: HEAD, .. })
            ));
        }
    }
}

#[test]
fn a_way_review_carries_through_a_clean_update_only_at_clean_freshness() {
    for freshness in [Freshness::Clean, Freshness::Exact] {
        let mut d = gated_change(true, freshness);
        let number = way_gate_number(0);
        let row = d.changes.get_mut(&CHANGE).unwrap();
        row.change.clean = Box::new([fixtures::BASE]);
        row.verdicts = Box::new([change::GateReport {
            number,
            head: fixtures::BASE,
            status: change::Status::Passed,
            revision: row.spec_revision,
        }]);
        let (_, mut evidence) = fixture();
        evidence.gates = row.verdicts.clone();
        let (expected, decision) = match freshness {
            Freshness::Clean => (JudgeVerdict::Met, change::Decision::Ready),
            Freshness::Exact => {
                (JudgeVerdict::Wait, change::Decision::Delegate(change::Delegate::Gate { number, head: HEAD }))
            }
        };
        assert_eq!(judged(&d, 5, &evidence, &[]), Some(expected), "{freshness:?}");
        assert_eq!(gating_decision(&mut d), decision, "{freshness:?}");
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
        blocking: true,
        freshness: Freshness::Exact,
        lens: None,
        max_verdicts: None,
        doing: None,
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
fn a_lensed_deployment_review_runs_beside_the_floor_review() {
    let mut d = gated_change(true, Freshness::Exact);
    keep(&mut d, 0, 1, floor_gate());
    let row = d.changes.get_mut(&CHANGE).unwrap();
    let gate = &mut row.way_policy.as_mut().unwrap().gates[0];
    gate.charter = WayCharter::Deployment(row.review_charter);
    gate.lens = Some(b"data safety".as_slice().into());
    for number in [1, way_gate_number(0)] {
        let kind = change::Delegate::Gate { number, head: HEAD };
        assert_eq!(gating_decision(&mut d), change::Decision::Delegate(kind.clone()));
        report_review(&mut d, kind, change::Status::Passed);
    }
    assert_eq!(gating_decision(&mut d), change::Decision::Ready);
}
#[test]
fn a_deployment_review_with_its_own_model_runs_beside_the_floor_review() {
    let mut d = gated_change(true, Freshness::Exact);
    keep(&mut d, 0, 1, floor_gate());
    let row = d.changes.get_mut(&CHANGE).unwrap();
    let gate = &mut row.way_policy.as_mut().unwrap().gates[0];
    gate.charter = WayCharter::Deployment(row.review_charter);
    gate.llm = Some(jig_domain_tasks::LlmChoice {
        main: jig_domain_tasks::ModelEffort { model: 2, effort: None, speed: None },
        subagents: Box::new([]),
        account: None,
        later: None,
    });
    for number in [1, way_gate_number(0)] {
        let kind = change::Delegate::Gate { number, head: HEAD };
        assert_eq!(gating_decision(&mut d), change::Decision::Delegate(kind.clone()));
        report_review(&mut d, kind, change::Status::Passed);
    }
    assert_eq!(gating_decision(&mut d), change::Decision::Ready);
}

#[test]
fn a_shared_review_takes_blocking_and_exactness_only_from_its_blocking_counts() {
    use Freshness::{Clean, Exact};
    use JudgeVerdict::{Met, Wait};
    let (mut d, mut evidence) = fixture();
    let reviewer = d.change(CHANGE).unwrap().review_charter;
    evidence.gates[0].head = fixtures::BASE;
    d.changes.get_mut(&CHANGE).unwrap().change.clean = Box::new([fixtures::BASE]);
    for (floor_blocks, floor_at, way_blocks, way_at, effective, expected) in [
        (true, JudgeFreshness::Clean, false, Exact, Clean, Met),
        (false, JudgeFreshness::Clean, true, Exact, Exact, Wait),
        (false, JudgeFreshness::Exact, true, Clean, Clean, Met),
        (true, JudgeFreshness::Exact, true, Clean, Exact, Wait),
        (false, JudgeFreshness::Clean, false, Exact, Clean, Met),
    ] {
        let mut floor = floor_gate();
        floor.gates[0].blocking = floor_blocks;
        floor.gates[0].freshness = floor_at;
        keep(&mut d, 0, 1, floor);
        let mut way = policy();
        way.gates = Box::new([review_gate(WayCharter::Deployment(reviewer), way_blocks, way_at)]);
        d.changes.get_mut(&CHANGE).unwrap().way_policy = Some(Box::new(way));
        let row = d.change(CHANGE).unwrap();
        let selected = d.step_gates(&LIMITS, row, &adopted(), Touched::UNKNOWN).unwrap();
        assert_eq!(selected.len(), 1);
        assert_eq!(
            (selected[0].number, selected[0].blocking, selected[0].freshness),
            (1, floor_blocks || way_blocks, effective)
        );
        assert_eq!(judged(&d, 5, &evidence, &[]), Some(expected));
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
        blocking: true,
        freshness: Freshness::Exact,
        lens: None,
        max_verdicts: None,
        doing: None,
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

const FLOOR_GATE: u32 = 1;
pub(super) const STOCK_RULE: &[u8] = b"[landing]\nwait = 'landed'\n";
const REVIEW_RECIPE: &[u8] = b"review";

pub(crate) fn recorded_capped_way(reviewer: u32) -> ChangeWay {
    // Use the capped gate decoded from a commissioned change's recorded text.
    let text = br"into = 'base'
questions = 'none'
rules = []
[producer]
charter = 'implementer'
scope = 'project'
[landing]
ci = false
up_to_date = false
approvals = []
[[gates]]
from = 'way'
name = 'review'
charter = 'reviewer'
scope = 'deployment'
max_verdicts = 1
";
    let record = temper_protocol_ways::read_change(text).expect("capped change record");
    let mut way = policy();
    way.gates = Box::new([WayGate {
        max_verdicts: record.gates[0].max_verdicts,
        doing: None,
        ..review_gate(WayCharter::Deployment(reviewer), true, Freshness::Exact)
    }]);
    way
}

#[test]
fn a_capped_review_absorbs_only_the_implicit_stock_gate() {
    use crate::tests::ci_start::project_file::home_file;
    use crate::{Criterion, settings::stock_project_rule};
    use change::GateKind::{Agent, Check};

    let explicit = temper_landing_fixtures::rule_text(&[stock_project_rule()]);
    let named = way_gate_number(0);
    let (reviewed, head) = tests::change::empty_repair::completed(false);
    let reviewed = reviewed.change(CHANGE).unwrap();
    let (_, mut evidence) = fixture();
    evidence.head = Some(head);
    evidence.prior = reviewed.change.clone();
    evidence.gates = reviewed.verdicts.clone();
    assert_eq!(evidence.gates[0].status, change::Status::Failed);
    let judge = |d: &Domain, evidence: &ChangeEvidence| d.judge_landing(5, 5, 0, CHANGE, head, evidence, (&[], None));
    let fallback = Criterion::WayGate { number: named, freshness: JudgeFreshness::Clean };
    let home = Criterion::Gate { number: FLOOR_GATE, freshness: JudgeFreshness::Clean };
    let deployment = Criterion::Gate { number: FLOOR_GATE, freshness: JudgeFreshness::Exact };
    let own = Criterion::WayGate { number: named, freshness: JudgeFreshness::Exact };
    for (file, deploy, checks, floor_kind, shared, expected) in [
        (None, false, false, None, true, &[Criterion::Ci, fallback, own][..]),
        (Some(STOCK_RULE), false, false, None, true, &[Criterion::Ci, fallback][..]),
        (Some(explicit.as_ref()), false, false, Some(Agent), false, &[Criterion::Ci, home, own][..]),
        (None, true, false, Some(Agent), true, &[deployment, Criterion::Ci, fallback, own][..]),
        (None, false, true, Some(Check), false, &[Criterion::Ci, home, own][..]),
    ] {
        let mut d = domain();
        let mut repo = adopted();
        let mut row = reviewed.clone();
        let mut way = recorded_capped_way(row.review_charter);
        if file == Some(STOCK_RULE) {
            way.gates[0].blocking = false;
        }
        row.way_policy = Some(Box::new(way));
        if checks {
            repo.ci = false;
            repo.checks = Box::new([FLOOR_GATE]);
        }
        outputs(&mut d, Event::Restore { record: Stored::Repository(repo.clone()) });
        if let Some(file) = file {
            outputs(&mut d, Event::Restore { record: home_file(file) });
        }
        outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        outputs(&mut d, Event::CatchUp);
        if deploy {
            keep(&mut d, 0, FLOOR_GATE, floor_gate());
        }
        let row = d.change(CHANGE).unwrap();
        let selected = d.step_gates(&LIMITS, row, &repo, Touched::UNKNOWN).unwrap();
        let named_agent = (named, Agent);
        let independent = [(u64::from(FLOOR_GATE), floor_kind.unwrap_or(Agent)), named_agent];
        let wanted = if floor_kind.is_some() { independent.as_slice() } else { core::slice::from_ref(&named_agent) };
        assert_eq!(selected.len(), wanted.len(), "{file:?} {deploy} {checks}");
        assert_eq!(domain::queue_ready(&d, row, &LIMITS).0.len(), u32::from(floor_kind.is_none()));
        for (gate, expected) in selected.iter().zip(wanted) {
            assert_eq!((gate.number, gate.kind), *expected);
            assert!(gate.blocking);
        }
        d.changes.get_mut(&CHANGE).unwrap().change.gates = selected;
        let row = d.change(CHANGE).unwrap();
        let coverage = d.review_coverage(row);
        assert_eq!(coverage.fallback, shared.then_some(named));
        for &(number, _) in wanted {
            let kind = change::Delegate::Gate { number, head: HEAD };
            let recipe = change_way::delegate_recipe(row, &kind, coverage.touched);
            #[expect(clippy::manual_map, reason = "borrow the admitted display name without a closure")]
            let name = match &recipe {
                Some(recipe) => Some(recipe.name.as_ref()),
                None => None,
            };
            assert_eq!(name, (number == named).then_some(REVIEW_RECIPE));
            if number == named {
                assert_eq!(
                    temper_engine_domain_ways::work::change::delegate(row, kind),
                    Some((
                        jig_domain_tasks::Executor::Agent { charter: row.review_charter },
                        jig_domain_tasks::CharterScope::Deployment,
                        None,
                    ))
                );
                let words = change_words::review_words(row, number, &HEAD, &[], 1024, coverage).unwrap();
                assert_eq!(skein_lib::bytes::find(&words, b"also judges the implicit stock review").is_some(), shared);
            }
        }
        let mut criteria = d.landing_criteria(row, head, &evidence, false).unwrap();
        assert_eq!(criteria.as_ref(), expected, "{file:?} {deploy} {checks}");
        criteria = d.landing_criteria(row, head, &evidence, true).unwrap();
        assert_eq!(criteria.as_ref(), [Criterion::UpToDate]);
        let expected = if floor_kind.is_some() { JudgeVerdict::Wait } else { JudgeVerdict::Met };
        assert_eq!(judge(&d, &evidence), Some(expected), "{file:?} {deploy} {checks}");
        if floor_kind.is_some() {
            let mut independent = evidence.clone();
            independent.gates = Box::new([
                evidence.gates[0],
                change::GateReport { revision: 0, head, number: u64::from(FLOOR_GATE), status: change::Status::Passed },
            ]);
            assert_eq!(judge(&d, &independent), Some(JudgeVerdict::Met));
        }
    }
}

#[test]
fn incompatible_capped_reviews_leave_the_fallback_due() {
    let model = jig_domain_tasks::LlmChoice {
        main: jig_domain_tasks::ModelEffort { model: 2, effort: None, speed: None },
        subagents: Box::new([]),
        account: None,
        later: None,
    };
    let (mut d, _) = fixture();
    keep_home(&mut d, 5, STOCK_RULE);
    let row = d.change(CHANGE).unwrap();
    for (charter, lens, llm) in [
        (WayCharter::Deployment(row.review_charter), Some(b"tests".as_slice().into()), None),
        (WayCharter::Deployment(row.review_charter), None, Some(model)),
        (WayCharter::Project(b"reviewer".as_slice().into()), None, None),
    ] {
        let mut way = recorded_capped_way(row.review_charter);
        way.gates[0].charter = charter;
        way.gates[0].lens = lens;
        way.gates[0].llm = llm;
        let selected = d
            .configured_change_gates(&LIMITS, &adopted(), b"main", Touched::UNKNOWN, Some((&way, row.review_charter)))
            .unwrap();
        assert_eq!(gate_ids(&selected).as_ref(), [u64::from(FLOOR_GATE), way_gate_number(0)]);
    }
}

pub(crate) fn gate_ids(gates: &[change::Gate]) -> Box<[u64]> {
    let mut ids = skein_lib::List::with_capacity(u32::try_from(gates.len()).unwrap());
    for gate in gates {
        ids.push(gate.number).unwrap();
    }
    ids.into_boxed()
}
