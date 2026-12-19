//! Held landing rules.
use super::*;
use crate::change_way::WayPathRule;
use crate::settings::{Asked, Edit, LandingRule, RuleApproval, RuleGate, SizedValue, Value};
use fixtures::{CHANGE, HEAD, opening_row};
use temper_engine_domain_forge_change as change;
use temper_engine_domain_forge_landing as policy;
pub(crate) mod way;

pub(crate) fn rule() -> LandingRule {
    let repository = adopted();
    LandingRule {
        sets: Box::new([]),
        pattern: GatePattern {
            segments: Box::new([
                Box::from(b"forge".as_slice()),
                repository.host,
                repository.owner,
                repository.name,
                Box::from(b"branch".as_slice()),
            ]),
            last: GateLast::Exact(Box::from(b"main".as_slice())),
        },
        enforce: true,
        ci: false,
        up_to_date: false,
        pull_request: true,
        gates: Box::new([]),
        approvals: Box::new([]),
    }
}

pub(crate) fn keep(d: &mut Domain, scope: u32, number: u32, rule: LandingRule) {
    if scope == 0 {
        d.keep_settings(
            &env(),
            2,
            None,
            &[Asked { kind: 1, scope, number, edit: Edit::Set(SizedValue { value: Value::Rule(rule), size: 128 }) }],
            &mut Queue::uncapped(),
        );
        return;
    }
    let mut rules = skein_lib::List::uncapped();
    if let Some((held, _)) = d.file_landing_rules(scope) {
        for row in held {
            rules.push(row.rule.clone()).expect("bounded file rule");
        }
    }
    let index = number.checked_sub(1).expect("rule position");
    if rules.len() < index {
        let file = temper_protocol_temper_dir::read_landing_file(UNMATCHED_RULE).expect("fixture rule");
        let dummy = &file.rules.first().expect("one rule").rule;
        while rules.len() < index {
            rules.push(dummy.clone()).expect("bounded file rule");
        }
    }
    if let Some(slot) = rules.get_mut(index) {
        *slot = rule;
    } else {
        assert_eq!(rules.len(), index);
        rules.push(rule).expect("bounded file rule");
    }
    let body = temper_landing_fixtures::rule_text(rules.as_slice());
    keep_home(d, scope, &body);
}

pub(crate) const UNMATCHED_RULE: &[u8] = b"[[rules]]\npattern = { segments = ['branch'], last = 'exact', value = 'uncovered' }\nenforce = false\nci = false\nup_to_date = false\n";

/// Keep the method in a sibling repository when a script changes a non-home tree.
pub(super) fn home_beside(d: &mut Domain) {
    d.repositories.get_mut(&REPO).expect("adopted").home = false;
    let mut home = adopted();
    home.provider.repository = 9;
    home.name = b"method".as_slice().into();
    d.repositories.insert(home.provider, Box::new(home)).expect("home beside changed repository");
}

/// Use the procedure's default CI and update waits without a standing gate.
pub(crate) fn without_standing_gate(d: &mut Domain, project: u32) {
    keep_home_at(d, project, fixtures::BASE, UNMATCHED_RULE);
}

pub(crate) fn keep_home(d: &mut Domain, project: u32, body: &[u8]) {
    keep_home_at(d, project, [23; 32], body);
}

pub(super) fn turn_without_standing_gate(d: &mut Domain, commit: skein_forge::api::Commit) {
    let body = skein_lib::bytes::concat(&[UNMATCHED_RULE, b"[landing]\nby = 'turn'\n"]);
    keep_home_at(d, 5, commit, &body);
}

pub(super) fn keep_home_at(d: &mut Domain, project: u32, commit: skein_forge::api::Commit, body: &[u8]) {
    d.restore_begin(env().wall);
    let home = match d.home(project) {
        Some(home) => home.provider,
        None => {
            let mut row = adopted();
            row.project = project;
            if project != 5 {
                row.provider.repository = 100_u32.checked_add(project).expect("fixture repository number");
            }
            let home = row.provider;
            outputs(d, Event::Restore { record: Stored::Repository(row) });
            home
        }
    };
    let version = if let Some(row) = d.temper_revision(project) {
        row.number.checked_add(1).expect("fixture revision")
    } else {
        1
    };
    outputs(
        d,
        Event::Restore {
            record: Stored::DotTemperRevision(DotTemperRevision {
                project,
                number: version,
                home,
                commit: Some(commit),
                method: false,
                delivery_hook: false,
                files: Box::new([DotTemperFile {
                    path: temper_protocol_temper_dir::LANDING_TOML.into(),
                    bytes: body.into(),
                }]),
                roles: Box::default(),
                observed: version,
                refused: None,
            }),
        },
    );
    crate::temper_revision::restore(d, env().wall, &mut Queue::uncapped());
    d.restore_home_landing_files(&mut Queue::uncapped());
    assert!(d.file_landing_rules(project).is_some(), "fixture home has rules: {:?}", d.restore_fit_failure());
}

pub(crate) fn fixture() -> (Domain, ChangeEvidence) {
    let mut d = domain_with_limits(&Limits {
        repositories: 3,
        client: skein_forge_client::Limits { repositories: 3, ..LIMITS.client },
        ..LIMITS
    });
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    keep_home(&mut d, 5, UNMATCHED_RULE);
    let row = opening_row();
    let evidence = ChangeEvidence {
        behind: None,
        readback_owed: false,
        nearest_write: None,
        touched: Touched::UNKNOWN,
        temper_dir: TemperDirEvidence::UNCOVERED,
        size: None,
        prior: row.change.clone(),
        head: Some(HEAD),
        base_tip: fixtures::BASE,
        contains_base: change::Status::Passed,
        ci: change::Status::Passed,
        gates: Box::new([change::GateReport { revision: 0, number: 1, head: HEAD, status: change::Status::Passed }]),
        reviews: Box::new([]),
        reviews_complete: true,
    };
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);
    (d, evidence)
}

fn reviewers() -> [Reviewer; 1] {
    [Reviewer { at: Wall::from_nanos(0), person: 7, role: 1, head: HEAD, verdict: skein_forge::api::Verdict::Approve }]
}

fn judged(d: &Domain, requirement: u16, evidence: &ChangeEvidence, reviewers: &[Reviewer]) -> Option<JudgeVerdict> {
    d.judge_landing(5, requirement, 0, CHANGE, HEAD, evidence, (reviewers, None))
}

fn landing(d: &mut Domain) {
    let member = policy::Member {
        round: None,
        unit: 0,
        branch: Box::from(b"temper/1/l61".as_slice()),
        combined: None,
        settled: None,
        recorded: false,
        told: false,
        judging: false,
        leave_told: false,
        left: None,
        change: CHANGE,
        repository: policy::Repository { forge: REPO.forge, repository: REPO.repository },
        pull: Some(1),
        head: Some(HEAD),
        base: Some(fixtures::BASE),
        candidate: Some(HEAD),
        gates: Box::new([]),
        asked: None,
        landed: None,
    };
    let row = LandingRow {
        direct: false,
        push: None,
        formed: None,
        read_hold: None,
        gate_hold: None,
        last_event: None,
        turn_since: None,
        step_since: None,
        waiting: None,
        follows: None,
        flake_reruns: Box::new([]),
        room: None,
        job: None,
        landing: policy::Landing {
            last_left: None,
            searched: None,
            round: temper_engine_domain_forge_landing::Round::new(Box::from(b"temper/1/l61".as_slice())),

            task: 61,
            project: 5,
            phase: policy::Phase::Preparing,
            members: Box::new([member]),
            preparation: 0,
            stale_proofs: 0,
            last_prepare: None,
            branch: Box::from(b"main".as_slice()),
        },
        previous_asks: Box::new([]),
        entries: Box::new([]),
    };
    assert!(d.landing.remember(row).is_none());
}

#[test]
fn a_stale_review_neither_authorizes_nor_refuses_a_merge() {
    for train in [false, true] {
        for configured in [false, true] {
            let (mut d, mut evidence) = fixture();
            let row = d.changes.get_mut(&CHANGE).expect("change");
            row.spec_revision = 1;
            row.change.gates = Box::new([change::Gate {
                number: 1,
                kind: change::GateKind::Agent,
                blocking: true,
                freshness: change::Freshness::Clean,
                eager: false,
            }]);
            let mut required = rule();
            if configured {
                required.gates = Box::new([RuleGate { number: 1, blocking: true, freshness: JudgeFreshness::Clean }]);
            }
            keep(&mut d, 0, 1, required);
            let task = if train {
                landing(&mut d);
                61
            } else {
                CHANGE
            };
            for status in [change::Status::Passed, change::Status::Failed] {
                evidence.gates[0].status = status;
                assert_eq!(d.judge_landing(5, 5, 0, task, HEAD, &evidence, (&[], None)), Some(JudgeVerdict::Wait));
            }
            evidence.gates[0].revision = 1;
            evidence.gates[0].status = change::Status::Passed;
            assert_eq!(d.judge_landing(5, 5, 0, task, HEAD, &evidence, (&[], None)), Some(JudgeVerdict::Met));
        }
    }
}

#[test]
fn the_landing_rules_meet_wait_and_refuse_as_their_criteria() {
    use JudgeVerdict::{Met, Refuse, Wait};
    use change::Status::{Failed, Passed, Pending};
    let (mut d, mut evidence) = fixture();
    let mut required = rule();
    required.ci = true;
    required.gates = Box::new([RuleGate { number: 1, blocking: true, freshness: JudgeFreshness::Exact }]);
    required.approvals = Box::new([RuleApproval { role: 1, people: 1, freshness: JudgeFreshness::Exact }]);
    keep(&mut d, 0, 1, required);
    for (ci, gate, approval, complete, expected) in [
        (Passed, Passed, skein_forge::api::Verdict::Approve, true, Met),
        (Pending, Passed, skein_forge::api::Verdict::Approve, true, Wait),
        (Passed, Failed, skein_forge::api::Verdict::Approve, true, Refuse),
        (Pending, Failed, skein_forge::api::Verdict::Approve, true, Refuse),
        (Passed, Pending, skein_forge::api::Verdict::RequestChanges, true, Refuse),
        (Passed, Passed, skein_forge::api::Verdict::Approve, false, Wait),
    ] {
        evidence.ci = ci;
        evidence.gates[0].status = gate;
        evidence.reviews_complete = complete;
        let reviewers = [Reviewer { verdict: approval, ..reviewers()[0] }];
        assert_eq!(judged(&d, 5, &evidence, &reviewers), Some(expected), "{ci:?}, {gate:?}, {approval:?}");
    }
    evidence.ci = Passed;
    evidence.gates[0].status = Passed;
    evidence.reviews_complete = true;
    evidence.head = None;
    assert_eq!(judged(&d, 5, &evidence, &reviewers()), Some(Wait));
    evidence.head = Some(HEAD);
    evidence.gates[0].head = fixtures::BASE;
    assert_eq!(judged(&d, 5, &evidence, &reviewers()), Some(Wait), "exact gates reject old heads");
    d.changes.get_mut(&CHANGE).expect("change").change.clean = Box::new([fixtures::BASE]);
    let mut clean = rule();
    clean.gates = Box::new([RuleGate { number: 1, blocking: true, freshness: JudgeFreshness::Clean }]);
    clean.approvals = Box::new([RuleApproval { role: 1, people: 1, freshness: JudgeFreshness::Clean }]);
    keep(&mut d, 0, 1, clean);
    let old_reviewers = [Reviewer { head: fixtures::BASE, ..reviewers()[0] }];
    assert_eq!(judged(&d, 5, &evidence, &old_reviewers), Some(Met));

    landing(&mut d);
    for (status, expected) in [(Passed, Met), (Pending, Wait), (Failed, Refuse)] {
        evidence.gates[0].status = status;
        assert_eq!(d.judge_landing(5, 5, 0, 61, HEAD, &evidence, (&old_reviewers, None)), Some(expected));
    }
    let mut ci = rule();
    ci.ci = true;
    keep(&mut d, 0, 1, ci);
    evidence.ci = Failed;
    assert_eq!(d.judge_landing(5, 5, 0, 61, HEAD, &evidence, (&[], None)), Some(Met), "landing CI judges its receipts");
}

#[test]
fn a_refusal_names_a_persons_request_only_when_an_approval_refuses_first() {
    use JudgeVerdict::{Refuse, Wait};
    use change::Status::{Failed, Passed};
    let older = [8; 32];
    for (requested, clean, freshness, ci, gate, complete, expected, verdict) in [
        (HEAD, [].as_slice(), JudgeFreshness::Exact, Passed, Passed, true, Some(HEAD), Refuse),
        (
            fixtures::BASE,
            [fixtures::BASE].as_slice(),
            JudgeFreshness::Clean,
            Passed,
            Passed,
            true,
            Some(fixtures::BASE),
            Refuse,
        ),
        (
            older,
            [older, fixtures::BASE].as_slice(),
            JudgeFreshness::Clean,
            Passed,
            Passed,
            true,
            Some(fixtures::BASE),
            Refuse,
        ),
        (HEAD, [fixtures::BASE].as_slice(), JudgeFreshness::Clean, Passed, Passed, true, Some(HEAD), Refuse),
        (fixtures::BASE, [].as_slice(), JudgeFreshness::Clean, Passed, Passed, true, None, Wait),
        (fixtures::BASE, [fixtures::BASE].as_slice(), JudgeFreshness::Exact, Passed, Passed, true, None, Wait),
        (HEAD, [].as_slice(), JudgeFreshness::Exact, Failed, Passed, true, None, Refuse),
        (HEAD, [].as_slice(), JudgeFreshness::Exact, Passed, Failed, true, None, Refuse),
        (HEAD, [].as_slice(), JudgeFreshness::Exact, Passed, Passed, false, None, Wait),
    ] {
        let (mut d, mut evidence) = fixture();
        d.changes.get_mut(&CHANGE).expect("change").change.clean = clean.into();
        let mut required = rule();
        required.ci = true;
        required.gates = Box::new([RuleGate { number: 1, blocking: true, freshness: JudgeFreshness::Exact }]);
        required.approvals = Box::new([RuleApproval { role: 1, people: 1, freshness }]);
        keep(&mut d, 0, 1, required);
        evidence.ci = ci;
        evidence.gates[0].status = gate;
        evidence.reviews_complete = complete;
        let mut requests: Box<[Reviewer]> = Box::new([Reviewer {
            head: requested,
            verdict: skein_forge::api::Verdict::RequestChanges,
            ..reviewers()[0]
        }]);
        if requested == older || (requested == HEAD && freshness == JudgeFreshness::Clean) {
            requests = Box::new([requests[0], Reviewer { person: 8, head: fixtures::BASE, ..requests[0] }]);
        }
        assert_eq!(judged(&d, 5, &evidence, &requests), Some(verdict));
        assert_eq!(
            d.review_request(CHANGE, HEAD, &evidence, &requests),
            expected,
            "{requested:?}, {freshness:?}, {ci:?}, {gate:?}, {complete}"
        );
        landing(&mut d);
        assert_eq!(d.review_request(61, HEAD, &evidence, &requests), None, "no repair of a goal landing");
    }
}

#[test]
fn rules_that_do_not_enforce_hold_nothing() {
    let (mut d, mut evidence) = fixture();
    let mut advice = rule();
    advice.enforce = false;
    advice.ci = true;
    advice.up_to_date = true;
    advice.gates = Box::new([RuleGate { number: 1, blocking: true, freshness: JudgeFreshness::Exact }]);
    advice.approvals = Box::new([RuleApproval { role: 1, people: 1, freshness: JudgeFreshness::Exact }]);
    keep(&mut d, 0, 1, advice);
    evidence.ci = change::Status::Failed;
    evidence.contains_base = change::Status::Failed;
    evidence.gates[0].status = change::Status::Failed;
    for requirement in [5, 6] {
        assert_eq!(judged(&d, requirement, &evidence, &[]), Some(JudgeVerdict::Met));
    }
}

#[test]
fn a_branch_no_enforcing_rule_covers_meets_both() {
    let (mut d, mut evidence) = fixture();
    evidence.head = None;
    for requirement in [5, 6] {
        assert_eq!(judged(&d, requirement, &evidence, &[]), Some(JudgeVerdict::Met));
    }
    let mut other = rule();
    other.pattern.last = GateLast::Exact(Box::from(b"elsewhere".as_slice()));
    other.ci = true;
    other.up_to_date = true;
    keep(&mut d, 0, 1, other);
    landing(&mut d);
    for requirement in [5, 6] {
        assert_eq!(judged(&d, requirement, &evidence, &[]), Some(JudgeVerdict::Met));
        assert_eq!(d.judge_landing(5, requirement, 0, 61, HEAD, &evidence, (&[], None)), Some(JudgeVerdict::Met));
        assert_eq!(d.judge_landing(5, requirement, 0, 61, [9; 32], &evidence, (&[], None)), None);
    }
}

#[test]
fn up_to_date_by_the_landing_rules() {
    let (mut d, mut evidence) = fixture();
    let mut required = rule();
    required.up_to_date = true;
    keep(&mut d, 0, 1, required);
    landing(&mut d);
    for (status, expected) in [
        (change::Status::Failed, JudgeVerdict::Refuse),
        (change::Status::Unknown, JudgeVerdict::Wait),
        (change::Status::Passed, JudgeVerdict::Met),
    ] {
        evidence.contains_base = status;
        assert_eq!(judged(&d, 6, &evidence, &[]), Some(expected));
        assert_eq!(d.judge_landing(5, 6, 0, 61, HEAD, &evidence, (&[], None)), Some(expected));
    }
    keep(&mut d, 0, 1, rule());
    evidence.contains_base = change::Status::Failed;
    assert_eq!(judged(&d, 6, &evidence, &[]), Some(JudgeVerdict::Met));
}

#[test]
fn a_project_branch_rule_covers_repositories_adopted_after_it() {
    let mut d = domain_with_limits(&Limits {
        repositories: 3,
        client: skein_forge_client::Limits { repositories: 3, ..LIMITS.client },
        ..LIMITS
    });
    let mut first = adopted();
    first.project = 1;
    outputs(&mut d, Event::Restore { record: Stored::Repository(first.clone()) });
    let mut required = rule();
    required.pattern.segments = Box::new([b"branch".as_slice().into()]);
    required.ci = true;
    required.gates = Box::new([RuleGate { number: 2, blocking: true, freshness: JudgeFreshness::Clean }]);
    keep(&mut d, 1, 2, required);
    let mut later = first.clone();
    later.provider.repository += 1;
    later.name = b"later".as_slice().into();
    outputs(&mut d, Event::Restore { record: Stored::Repository(later.clone()) });
    let mut other = later.clone();
    other.project = 2;
    other.provider.repository += 1;
    other.name = b"other".as_slice().into();
    outputs(&mut d, Event::Restore { record: Stored::Repository(other.clone()) });
    keep_home(&mut d, 2, UNMATCHED_RULE);
    for (repository, branch, covered) in [
        (&first, b"main".as_slice(), true),
        (&later, b"main".as_slice(), true),
        (&later, b"dev".as_slice(), false),
        (&other, b"main".as_slice(), false),
    ] {
        let gates = d.held_gates(&env().limits, repository, branch, Touched::UNKNOWN).expect("bounded gates");
        assert_eq!(gates.len(), usize::from(covered));
        if covered {
            let gate = gates.first().expect("covered gate");
            assert_eq!(gate.number, 2);
            assert!(gate.blocking);
        }
        assert_eq!(
            d.held_requires(repository, branch, Touched::UNKNOWN),
            Requires { ci: true, up_to_date: !covered, pull_request: true }
        );
    }
}

#[test]
fn project_rules_add_to_the_deployments() {
    let (mut d, mut evidence) = fixture();
    let mut ci = rule();
    ci.ci = true;
    keep(&mut d, 0, 1, ci);
    let mut project = rule();
    project.gates = Box::new([RuleGate { number: 1, blocking: true, freshness: JudgeFreshness::Exact }]);
    keep(&mut d, 6, 1, project.clone());
    evidence.gates[0].status = change::Status::Failed;
    assert_eq!(judged(&d, 5, &evidence, &[]), Some(JudgeVerdict::Met), "another project's rules");
    keep(&mut d, 5, 1, project);
    assert_eq!(judged(&d, 5, &evidence, &[]), Some(JudgeVerdict::Refuse));

    landing(&mut d);
    let mut second = opening_row();
    second.task = 52;
    second.change.task = 52;
    second.base = Box::from(b"goal".as_slice());
    let mut repository = adopted();
    repository.provider.repository = 3;
    repository.name = Box::from(b"another".as_slice());
    second.repository = repository.provider;
    d.repositories.insert(repository.provider, Box::new(repository.clone())).expect("second repository");
    let mut other_rule = rule();
    other_rule.pattern.segments[3] = repository.name;
    other_rule.ci = true;
    keep(&mut d, 0, 2, other_rule);
    d.changes.insert(52, second).expect("second change");
    let mut row = d.landing(61).expect("landing").clone();
    let first = row.landing.members[0].clone();
    let mut second = first.clone();
    second.change = 52;
    second.repository.repository = 3;
    second.candidate = Some([8; 32]);
    row.landing.members = Box::new([first, second]);
    landing_routes::restore_landing(&mut d, row);

    assert_eq!(d.judge_landing(5, 5, 0, 61, HEAD, &evidence, (&[], None)), Some(JudgeVerdict::Refuse));
    evidence.head = Some([8; 32]);
    evidence.prior = d.change(52).unwrap().change.clone();
    evidence.ci = change::Status::Failed;
    assert_eq!(
        d.judge_landing(5, 5, 0, 61, [8; 32], &evidence, (&[], None)),
        Some(JudgeVerdict::Met),
        "member's base selects its rules"
    );
}

#[test]
fn held_gates_block_only_under_enforcing_rules() {
    let mut d = domain();
    keep_home(&mut d, 5, UNMATCHED_RULE);
    let mut gates = rule();
    gates.gates = Box::new([
        RuleGate { number: 1, blocking: true, freshness: JudgeFreshness::Clean },
        RuleGate { number: 2, blocking: false, freshness: JudgeFreshness::Exact },
    ]);
    for enforce in [true, false] {
        gates.enforce = enforce;
        keep(&mut d, 0, 1, gates.clone());
        let selected = d.held_gates(&LIMITS, &adopted(), b"main", Touched::UNKNOWN).expect("gates");
        assert_eq!(selected.len(), 2);
        assert_eq!(
            selected[0],
            change::Gate {
                number: 1,
                kind: change::GateKind::Agent,
                blocking: enforce,
                freshness: change::Freshness::Clean,
                eager: false,
            }
        );
        assert!(!selected[1].blocking);
    }
    gates.enforce = true;
    gates.gates[0].freshness = JudgeFreshness::Exact;
    keep(&mut d, 5, 1, gates);
    let selected = d.held_gates(&LIMITS, &adopted(), b"main", Touched::UNKNOWN).expect("gates");
    assert_eq!(selected.len(), 2, "shared gate selected once");
    assert!(selected[0].blocking, "project enforcement adds to deployment advice");
    assert_eq!(selected[0].freshness, change::Freshness::Exact);
    assert!(d.held_gates(&LIMITS, &adopted(), b"other", Touched::UNKNOWN).expect("uncovered").is_empty());
    assert_eq!(d.held_gates(&LIMITS, &adopted(), b"a//b", Touched::UNKNOWN), None);
    assert_eq!(
        d.held_gates(
            &Limits { change_policy: change::Limits { gates: 1, ..LIMITS.change_policy }, ..LIMITS },
            &adopted(),
            b"main",
            Touched::UNKNOWN
        ),
        None
    );
    let mut repository = adopted();
    repository.ci = false;
    repository.checks = Box::new([1]);
    assert!(d.held_gates(&LIMITS, &repository, b"other", Touched::UNKNOWN).expect("adopted check")[0].blocking);
}

#[test]
fn held_requires_reads_the_held_rules() {
    let mut d = domain();
    keep_home(&mut d, 5, UNMATCHED_RULE);
    let repository = adopted();
    let both = Requires { ci: true, up_to_date: true, pull_request: true };
    assert_eq!(d.held_requires(&repository, b"main", Touched::UNKNOWN), both);
    let mut required = rule();
    required.pattern.last = GateLast::Open(Box::from(b"temper".as_slice()));
    keep(&mut d, 0, 1, required.clone());
    assert_eq!(
        d.held_requires(&repository, b"temper/1/g1", Touched::UNKNOWN),
        Requires { ci: false, up_to_date: false, pull_request: true }
    );
    assert_eq!(d.held_requires(&repository, b"main", Touched::UNKNOWN), both);
    required.enforce = false;
    required.ci = true;
    keep(&mut d, 0, 1, required);
    let mut project = rule();
    project.pattern.last = GateLast::Open(Box::from(b"temper".as_slice()));
    project.up_to_date = true;
    keep(&mut d, 6, 1, project.clone());
    assert_eq!(
        d.held_requires(&repository, b"temper/1/g1", Touched::UNKNOWN),
        Requires { ci: true, up_to_date: false, pull_request: true }
    );
    keep(&mut d, 5, 1, project);
    assert_eq!(d.held_requires(&repository, b"temper/1/g1", Touched::UNKNOWN), both);
    for branch in [b"a//b".as_slice(), b"", b"/a", b"a/"] {
        assert_eq!(d.held_requires(&repository, branch, Touched::UNKNOWN), both);
    }
    assert_eq!(d.requires(&repository, b"temper/1/g1", Touched::UNKNOWN), both, "compiled rules remain independent");
}

#[test]
fn requirement_5_is_guarded_and_6_observed() {
    let (d, evidence) = fixture();
    for parameters in [0, 1, u32::MAX] {
        assert!(d.guards_landing(5, 5, parameters));
        assert!(!d.guards_landing(5, 6, parameters));
        for requirement in [5, 6] {
            assert_eq!(
                d.judge_landing(5, requirement, parameters, CHANGE, HEAD, &evidence, (&[], None)),
                Some(JudgeVerdict::Met)
            );
        }
    }
}

#[test]
fn owner_attached_requirements_1_to_4_wait_without_a_criteria_table() {
    let (domain, evidence) = fixture();
    for requirement in 1..=4 {
        for parameters in [0, u32::MAX] {
            assert_eq!(
                domain.judge_landing(5, requirement, parameters, CHANGE, HEAD, &evidence, (&reviewers(), None)),
                Some(JudgeVerdict::Wait)
            );
            assert!(!domain.guards_landing(5, requirement, parameters));
        }
    }
}

#[test]
fn approval_panel_distinguishes_unread_incomplete_and_counted_reviews() {
    use crate::ReviewRead::{Complete, Incomplete, Unread};
    let (mut d, _) = fixture();
    let mut required = rule();
    required.approvals = Box::new([RuleApproval { role: 1, people: 1, freshness: JudgeFreshness::Clean }]);
    keep(&mut d, 0, 1, required);
    let row = d.change(CHANGE).unwrap();
    assert_eq!(d.panel_approvals(row)[0].read, Unread);
    assert_eq!(d.panel_approvals(row)[0].remaining, None);
    let approved = reviewers()[0];
    let conflict = Reviewer { verdict: skein_forge::api::Verdict::RequestChanges, ..approved };
    for (head, complete, reviews, read, remaining, count, refused) in [
        (Some(fixtures::BASE), true, [approved].as_slice(), Unread, None, 0, false),
        (Some(HEAD), false, [].as_slice(), Incomplete, Some(1), 0, false),
        (Some(HEAD), true, [].as_slice(), Complete, Some(1), 0, false),
        (Some(HEAD), true, [approved, approved].as_slice(), Complete, Some(0), 1, false),
        (Some(HEAD), true, [approved, conflict].as_slice(), Complete, Some(1), 0, true),
    ] {
        let facts = ReviewFacts {
            size: None,
            head,
            reviews_complete: complete,
            reviewers: Box::from(reviews),
            unmapped: Box::new([]),
        };
        assert!(d.keep_review_facts(env().wall, CHANGE, facts.clone()));
        assert!(!d.keep_review_facts(env().wall, CHANGE, facts), "unchanged reads need no duplicate panel mark");
        let line = &d.panel_approvals(d.change(CHANGE).unwrap())[0];
        assert_eq!((line.read, line.remaining, line.counted.len(), line.refused), (read, remaining, count, refused));
    }
    d.changes.get_mut(&CHANGE).unwrap().change.clean = Box::new([fixtures::BASE]);
    d.keep_review_facts(
        env().wall,
        CHANGE,
        ReviewFacts {
            size: None,
            head: Some(HEAD),
            reviews_complete: true,
            reviewers: Box::new([Reviewer { head: fixtures::BASE, ..approved }]),
            unmapped: Box::new([]),
        },
    );
    let lines = d.panel_approvals(d.change(CHANGE).unwrap());
    assert_eq!(lines[0].counted[0].head, fixtures::BASE, "clean freshness retains the review's head");
    assert_eq!(lines[0].remaining, Some(0));
    keep(&mut d, 0, 1, rule());
    assert!(d.panel_approvals(d.change(CHANGE).unwrap()).is_empty(), "removing a rule removes its line");
}

#[test]
fn approval_waits_are_live_changes_short_of_an_approval_at_their_last_head() {
    use change::State;
    let first = State::First { head: HEAD, ready_since: env().wall };
    let approved = reviewers()[0];
    let refused = Reviewer { verdict: skein_forge::api::Verdict::RequestChanges, ..approved };
    for (state, pull, head, complete, reviews, expected) in [
        (first.clone(), Some(1), Some(Some(HEAD)), true, [].as_slice(), Some((true, 1))),
        (State::Landing { head: HEAD }, Some(1), Some(Some(HEAD)), true, [].as_slice(), Some((true, 1))),
        (
            State::Queued { head: HEAD, ready_since: env().wall },
            Some(1),
            Some(Some(HEAD)),
            true,
            [].as_slice(),
            Some((true, 1)),
        ),
        (
            State::Held {
                was: Box::new(first.clone()),
                hold: temper_engine_domain_forge_change::Hold::new(change::Cause::Stalled, Wall::EPOCH),
            },
            Some(1),
            Some(Some(HEAD)),
            true,
            [].as_slice(),
            None,
        ),
        (first.clone(), Some(1), Some(Some(fixtures::BASE)), true, [].as_slice(), None),
        (first.clone(), Some(1), Some(None), true, [].as_slice(), None),
        (first.clone(), Some(1), None, true, [].as_slice(), None),
        (first.clone(), Some(1), Some(Some(HEAD)), false, [].as_slice(), Some((false, 1))),
        (first.clone(), Some(1), Some(Some(HEAD)), true, [approved].as_slice(), None),
        (first.clone(), Some(1), Some(Some(HEAD)), true, [refused].as_slice(), None),
        (first.clone(), None, Some(Some(HEAD)), true, [].as_slice(), None),
        (State::Ended, Some(1), Some(Some(HEAD)), true, [].as_slice(), None),
    ] {
        let (mut d, _) = fixture();
        let mut required = rule();
        required.approvals = Box::new([RuleApproval { role: 1, people: 1, freshness: JudgeFreshness::Exact }]);
        keep(&mut d, 0, 1, required.clone());
        let row = d.changes.get_mut(&CHANGE).expect("change");
        row.pull = pull;
        // Keep evidence while live so the terminal filter is exercised independently.
        if let Some(head) = head {
            d.keep_review_facts(
                env().wall,
                CHANGE,
                ReviewFacts {
                    size: None,
                    head,
                    reviews_complete: complete,
                    reviewers: Box::from(reviews),
                    unmapped: Box::new([]),
                },
            );
        }
        d.changes.get_mut(&CHANGE).expect("change").change.state = state.clone();
        let waits = d.approval_waits(env().wall, &LIMITS);
        let summary = match waits.first() {
            Some(row) => Some((row.whole, row.short.len())),
            None => None,
        };
        assert_eq!(summary, expected, "{state:?}, {pull:?}, {head:?}, {complete}, {reviews:?}");
        assert_eq!(waits.len(), usize::from(expected.is_some()));
        if let Some(wait) = waits.first() {
            assert_eq!(
                (wait.task, wait.project, wait.forge, wait.pull, wait.since),
                (CHANGE, 5, REPO.forge, 1, env().wall)
            );
            assert_eq!(wait.owner.as_ref(), b"org");
            assert_eq!(wait.name.as_ref(), b"repo");
            assert_eq!(wait.title.as_ref(), b"Small fix");
            let line = &wait.short[0];
            assert_eq!((line.scope, line.rule, line.role, line.required, line.sets), (0, 1, 1, 1, 0));
            assert!(line.counted.is_empty());
        }
        d.repositories.remove(&REPO);
        assert!(d.approval_waits(env().wall, &LIMITS).is_empty(), "only adopted repositories");
        d.repositories.insert(REPO, Box::new(adopted())).expect("repository room");
        required.enforce = false;
        keep(&mut d, 0, 1, required);
        assert!(d.approval_waits(env().wall, &LIMITS).is_empty(), "advice holds no approval");
    }
}

#[test]
fn approval_waits_keep_all_the_legacy_set_numbers() {
    for (sets, expected) in [([1, 3].as_slice(), 0b0101), ([].as_slice(), 0)] {
        let (mut d, _) = fixture();
        let mut required = rule();
        required.sets = sets.into();
        required.approvals = Box::new([RuleApproval { role: 1, people: 1, freshness: JudgeFreshness::Exact }]);
        keep(&mut d, 0, 1, required);
        let row = d.changes.get_mut(&CHANGE).unwrap();
        row.pull = Some(1);
        row.change.state = change::State::First { head: HEAD, ready_since: env().wall };
        d.keep_touched(CHANGE, Some(HEAD), touched(true));
        d.keep_review_facts(
            env().wall,
            CHANGE,
            ReviewFacts {
                size: None,
                head: Some(HEAD),
                reviews_complete: true,
                reviewers: Box::new([]),
                unmapped: Box::new([]),
            },
        );
        let waits = d.approval_waits(env().wall, &LIMITS);
        assert_eq!(waits.len(), 1);
        assert_eq!(waits[0].short[0].sets, expected, "rule {sets:?} touches every set it names");
    }
}

fn facts_at(head: [u8; 32], reviews_complete: bool, reviewers: Box<[Reviewer]>) -> ReviewFacts {
    ReviewFacts { size: None, head: Some(head), reviews_complete, reviewers, unmapped: Box::new([]) }
}

#[test]
fn approval_waits_keep_the_heads_first_time_and_order() {
    let (mut d, _) = fixture();
    let mut required = rule();
    required.approvals = Box::new([RuleApproval { role: 1, people: 1, freshness: JudgeFreshness::Exact }]);
    keep(&mut d, 0, 1, required.clone());
    let row = d.changes.get_mut(&CHANGE).expect("change");
    row.pull = Some(1);
    row.pending = None;
    row.title = Box::new([b'x'; LOGGED_TITLE_BYTES + 1]);
    row.change.state = change::State::First { head: HEAD, ready_since: env().wall };
    row.change.owns_turn = true;
    let mut second = row.clone();
    second.task = 52;
    second.change.task = 52;
    second.change.owns_turn = false;
    second.change.state = change::State::Queued { head: HEAD, ready_since: env().wall };
    d.changes.insert(52, second).expect("second change");
    let facts = facts_at(HEAD, false, Box::new([]));
    let a = Wall::from_nanos(10);
    let b = Wall::from_nanos(20);
    let c = Wall::from_nanos(30);
    assert!(d.keep_review_facts(a, CHANGE, facts.clone()));
    assert!(!d.keep_review_facts(b, CHANGE, facts.clone()));
    assert!(d.keep_review_facts(b, CHANGE, ReviewFacts { reviews_complete: true, ..facts.clone() }));
    let waits = d.approval_waits(env().wall, &LIMITS);
    assert_eq!(waits[0].since, a);
    assert_eq!(waits[0].title.len(), LOGGED_TITLE_BYTES);
    assert!(waits[0].title.ends_with("…".as_bytes()));
    assert_eq!(d.review_since(CHANGE), Some(a));
    let next = ReviewFacts { head: Some(fixtures::BASE), ..facts.clone() };
    assert!(d.keep_review_facts(c, CHANGE, next));
    assert_eq!(d.review_since(CHANGE), Some(c));
    assert!(d.approval_waits(env().wall, &LIMITS).is_empty(), "old facts leave the read");
    d.changes.get_mut(&CHANGE).expect("change").change.last_head = Some(fixtures::BASE);
    d.changes.get_mut(&52).expect("second").change.state = change::State::Landing { head: HEAD };
    assert!(d.keep_review_facts(b, 52, facts));
    let waits = d.approval_waits(env().wall, &LIMITS);
    assert_eq!(waits.len(), 2);
    assert_eq!([(waits[0].task, waits[0].since), (waits[1].task, waits[1].since)], [(52, b), (CHANGE, c)]);
    assert!(d.keep_review_facts(c, 52, facts_at(fixtures::BASE, true, Box::new([]))));
    d.changes.get_mut(&52).expect("second").change.last_head = Some(fixtures::BASE);
    let waits = d.approval_waits(env().wall, &LIMITS);
    assert_eq!(waits.len(), 2);
    assert_eq!([waits[0].task, waits[1].task], [CHANGE, 52]);
    // One met requirement is omitted while the remaining lines keep the panel's order.
    required.approvals = Box::new([
        RuleApproval { role: 1, people: 1, freshness: JudgeFreshness::Exact },
        RuleApproval { role: 2, people: 2, freshness: JudgeFreshness::Exact },
        RuleApproval { role: 3, people: 1, freshness: JudgeFreshness::Exact },
    ]);
    keep(&mut d, 0, 1, required);
    d.keep_review_facts(
        c,
        CHANGE,
        facts_at(fixtures::BASE, true, Box::new([Reviewer { head: fixtures::BASE, ..reviewers()[0] }])),
    );
    let waits = d.approval_waits(env().wall, &LIMITS);
    assert_eq!(waits[0].short.len(), 2);
    assert_eq!([waits[0].short[0].role, waits[0].short[1].role], [2, 3]);
    d.keep_review_facts(
        c,
        CHANGE,
        facts_at(
            fixtures::BASE,
            true,
            Box::new([Reviewer {
                role: 2,
                head: fixtures::BASE,
                verdict: skein_forge::api::Verdict::RequestChanges,
                ..reviewers()[0]
            }]),
        ),
    );
    assert_eq!(
        d.approval_waits(env().wall, &LIMITS).len(),
        1,
        "a refusal excludes the change even with other short approvals"
    );
    let row = d.changes.get_mut(&CHANGE).expect("change");
    row.change.state = change::State::Ended;
    let row = row.clone();
    domain::save_change(&mut d, &mut Queue::uncapped(), row);
    assert!(!d.review_facts.contains_key(&CHANGE));
    assert!(d.review_since(CHANGE).is_none());
}

pub(super) fn hold_way_path_rule(d: &mut Domain, pattern: &[u8]) {
    let mut policy = way::policy();
    policy.rules = Box::new([WayPathRule {
        patterns: Box::new([pattern.into()]),
        gates: Box::default(),
        landing: policy.landing.clone(),
        unless_only: false,
    }]);
    d.changes.get_mut(&CHANGE).unwrap().way_policy = Some(Box::new(policy));
}

pub(super) fn gather_rule_paths(
    d: &mut Domain,
    pull_base: Option<skein_forge::api::Commit>,
    behind: bool,
) -> (Token, skein_forge::api::Op) {
    use skein_forge::api::{Answer, Op, Read};
    hold_way_path_rule(d, b"docs/**");
    fixtures::step_change(d);
    fixtures::answer_next(d, Ok(Answer::Commit(HEAD)));
    fixtures::answer_next(d, Ok(Answer::Commit(fixtures::BASE)));
    fixtures::answer_next(
        d,
        Ok(Answer::Pull(skein_forge::api::Pull { merge_base: pull_base, ..fixtures::open_pull() })),
    );
    for _ in 0_u32..4 {
        let (call, op) = fixtures::next_call(d);
        match op {
            Op::Read(Read::Checks { .. }) => {
                fixtures::answer(d, call, Ok(fixtures::checks(skein_forge::api::Check::Passed)));
            }
            Op::Read(Read::Commits { after, .. }) => {
                let commits: Box<[_]> = if behind {
                    Box::new([skein_forge::api::CommitMessage {
                        id: after,
                        time: 0,
                        parents: Box::new([]),
                        message: Box::new([]),
                    }])
                } else {
                    Box::new([])
                };
                fixtures::answer(d, call, Ok(Answer::Commits { commits, more: false }));
            }
            Op::Read(Read::Reviews { number: 1, page: 1, skip: 0 }) => return (call, op),
            Op::Read(_) | Op::Write(_) => panic!("checks and ancestry before reviews, got {op:?}"),
        }
    }
    fixtures::next_call(d)
}

#[test]
fn a_step_walks_its_own_edits_after_reviews() {
    use super::walk::{Pages, Trees, blob, folder};
    use skein_forge::api::{Answer, Op, Read};
    const FORK: skein_forge::api::Commit = [99; 32];
    const OTHER: skein_forge::api::Commit = [98; 32];
    for (behind, comparison, pull, before, touched) in [
        (true, Some(FORK), Some(OTHER), FORK, false),
        (true, None, Some(FORK), FORK, false),
        (true, None, None, fixtures::BASE, true),
        (false, None, Some(FORK), fixtures::BASE, true),
    ] {
        let mut d = queued_fixture();
        let (call, read) = gather_rule_paths(&mut d, pull, behind);
        assert_eq!(read, Op::Read(Read::Reviews { number: 1, page: 1, skip: 0 }));
        fixtures::answer(&mut d, call, Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }));
        if behind {
            let (call, op) = fixtures::next_call(&mut d);
            assert_eq!(op, Op::Read(Read::Compare { before: fixtures::BASE, after: HEAD }));
            fixtures::answer(
                &mut d,
                call,
                Ok(Answer::Compare {
                    before: fixtures::BASE,
                    after: HEAD,
                    base: comparison,
                    ahead: 1,
                    behind: 1,
                    changed: 547,
                    files: Box::new([]),
                }),
            );
        }
        let mut trees = Trees::new();
        let docs = trees.intern(Box::new([blob(b"a.md", 1, 0o100_644)]));
        trees.put(fixtures::BASE, Box::new([folder(b"docs", docs)]));
        trees.put(FORK, Box::new([]));
        trees.put(HEAD, Box::new([]));
        for object in [before, HEAD].into_iter().chain(touched.then_some(docs)) {
            let (call, op) = fixtures::next_call(&mut d);
            let read = Read::Tree { object, page: 1 };
            assert_eq!(op, Op::Read(read.clone()));
            fixtures::answer(&mut d, call, Ok(trees.answer(&read, Pages::Whole)));
        }
        let result = d.change_touched(CHANGE);
        assert!(result.whole);
        assert_eq!(result.way_rules & 1 != 0, touched);
    }
}

#[test]
fn a_busy_tree_page_retries_without_discarding_earlier_pages() {
    use super::walk::{Pages, Trees, blob, folder};
    use skein_forge::api::{Answer, Op, Read};
    const REFUSED_PAGE: u32 = 2; // The fixture serves two entries on the first page.
    let mut d = queued_fixture();
    let (review, _) = gather_rule_paths(&mut d, None, false);
    fixtures::answer(&mut d, review, Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }));
    let mut trees = Trees::new();
    let docs = trees.intern(Box::new([blob(b"a.md", 1, 0o100_644)]));
    trees
        .put(fixtures::BASE, Box::new([folder(b"docs", docs), blob(b"one", 2, 0o100_644), blob(b"two", 3, 0o100_644)]));
    trees.put(HEAD, Box::new([]));
    let (first, _) = fixtures::next_call(&mut d);
    fill_other_read_slots(&mut d);
    let read = Read::Tree { object: fixtures::BASE, page: 1 };
    fixtures::answer(&mut d, first, Ok(trees.answer(&read, Pages::GitHub)));
    for _ in 1..CLIENT.pending {
        fixtures::answer_next(&mut d, Ok(Answer::Settings(adopted().settings)));
    }

    let mut clock = env();
    fixtures::advance(&mut d, &mut clock, Duration::from_secs(1));
    for (object, page) in [(fixtures::BASE, REFUSED_PAGE), (HEAD, 1), (docs, 1)] {
        let read = Read::Tree { object, page };
        let (call, op) = fixtures::next_at(&mut d, &clock);
        assert_eq!(op, Op::Read(read.clone()), "resume the original walk at the refused page");
        fixtures::answer_at(&mut d, &clock, call, Ok(trees.answer(&read, Pages::GitHub)));
    }
    let result = d.change_touched(CHANGE);
    assert!(result.whole);
    assert_eq!(result.way_rules & 1, 1, "the first page's docs entry was kept");
}

#[test]
fn a_busy_tree_read_waits_with_no_paths() {
    use skein_forge::api::{Answer, Op};
    let mut d = queued_fixture();
    let (call, _) = gather_rule_paths(&mut d, None, false);
    fill_other_read_slots(&mut d);
    let requests =
        fixtures::answer(&mut d, call, Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }));
    assert_eq!(domain::read_session::client_refusals(&mut d), 1, "only the walk was refused");
    assert_eq!(d.steps.len(), 1, "the gather is still waiting for its paths");
    assert_eq!(d.change_touched(CHANGE), Touched::UNKNOWN);
    for request in &requests {
        assert!(!matches!(request, Request::ChangeDecision { .. } | Request::Call { op: Op::Write(_), .. }));
    }
}

fn fill_other_read_slots(d: &mut Domain) {
    const FIRST_FILLER: u64 = 8001;
    for slot in 0..u64::from(CLIENT.pending - 1) {
        outputs(
            d,
            Event::Client(skein_forge_client::Event::Read {
                owner: Token::new(FIRST_FILLER.saturating_add(slot)),
                repository: REPO,
                read: skein_forge::api::Read::Settings,
            }),
        );
    }
}

#[test]
fn stored_sets_cover_every_change_of_the_branch() {
    use JudgeVerdict::Wait;
    for (path, whole) in [(Some(b"src/lib.rs".as_slice()), true), (Some(b"docs/a.md".as_slice()), true), (None, false)]
    {
        let (mut d, mut evidence) = fixture();
        let mut required = rule();
        required.sets = Box::new([1]);
        required.up_to_date = true;
        required.gates = Box::new([RuleGate { number: 1, blocking: true, freshness: JudgeFreshness::Exact }]);
        required.approvals = Box::new([RuleApproval { role: 1, people: 1, freshness: JudgeFreshness::Exact }]);
        keep(&mut d, 0, 1, required);
        let copied = match path {
            Some(path) => Some(Box::<[u8]>::from(path)),
            None => None,
        };
        let row = d.change(CHANGE).unwrap();
        assert!(!Domain::path_patterns(row, &mut skein_lib::Set::with_capacity(u32::MAX)));
        let touched = Domain::touched_paths(row, copied.as_slice(), whole);
        evidence.touched = touched;
        evidence.contains_base = change::Status::Unknown;
        assert_eq!(judged(&d, 5, &evidence, &[]), Some(Wait));
        assert_eq!(judged(&d, 6, &evidence, &[]), Some(Wait));
        evidence.head = Some(fixtures::BASE);
        for requirement in [5, 6] {
            assert_eq!(
                judged(&d, requirement, &evidence, &[]),
                Some(Wait),
                "untouched evidence at another head cannot waive a rule"
            );
        }
        assert_eq!(d.held_gates(&LIMITS, &adopted(), b"main", touched).unwrap().len(), 1);
        assert_eq!(
            d.requires(&adopted(), b"main", touched),
            Requires { ci: false, up_to_date: true, pull_request: true }
        );
        let mut rules = d.landing_rules(5);
        for held in &mut rules {
            held.rule.up_to_date = false;
        }
        assert_eq!(
            crate::settings::requires(&rules, &adopted(), b"main", touched),
            Requires { ci: false, up_to_date: false, pull_request: true },
            "the stored rule covers, whatever the paths"
        );
        let row = d.changes.get_mut(&CHANGE).expect("change");
        row.change.last_head = Some(HEAD);
        row.change.state = change::State::Queued { head: HEAD, ready_since: env().wall };
        row.pull = Some(1);
        d.keep_touched(CHANGE, Some(HEAD), touched);
        d.keep_review_facts(
            env().wall,
            CHANGE,
            ReviewFacts {
                size: None,
                head: Some(HEAD),
                reviews_complete: true,
                reviewers: Box::new([]),
                unmapped: Box::new([]),
            },
        );
        assert_eq!(d.panel_approvals(d.change(CHANGE).unwrap()).len(), 1);
        assert_eq!(d.approval_waits(env().wall, &LIMITS).len(), 1);
        assert_eq!(d.change_touched(CHANGE), touched);
        d.changes.get_mut(&CHANGE).unwrap().change.last_head = Some(fixtures::BASE);
        assert_eq!(d.change_touched(CHANGE), Touched::UNKNOWN, "old coverage is not reused at a new head");
        assert_eq!(d.panel_approvals(d.change(CHANGE).unwrap()).len(), 1);
    }
}

pub(super) fn queued_fixture() -> Domain {
    let (mut d, _) = fixture();

    fixtures::connect(&mut d);
    fixtures::settle_home_reads(&mut d, &env(), fixtures::BASE);
    let row = d.changes.get_mut(&CHANGE).expect("change");
    row.pending = None;
    row.effect = change::EffectResult::None;
    row.pull = Some(1);
    row.change.state = change::State::Queued { head: HEAD, ready_since: env().wall };
    row.change.ready_since = Some(env().wall);
    keep_home(&mut d, 5, UNMATCHED_RULE);
    d
}

#[test]
fn a_queued_step_hands_the_root_only_reviews_an_enforcing_approval_covers() {
    use skein_forge::api::Answer;
    for (enforce, asks, covered) in [(true, true, true), (true, false, false), (false, true, false)] {
        let mut d = queued_fixture();
        let mut required = rule();
        required.enforce = enforce;
        if asks {
            required.approvals = Box::new([RuleApproval { role: 1, people: 1, freshness: JudgeFreshness::Exact }]);
        }
        keep(&mut d, 0, 1, required);
        let mut owner = d.change(CHANGE).expect("queued").clone();
        owner.task = 52;
        owner.change.task = 52;
        owner.change.state = change::State::First { head: HEAD, ready_since: env().wall };
        owner.change.owns_turn = true;
        d.changes.insert(52, owner).expect("second change");
        fixtures::step_change(&mut d);
        fixtures::answer_next(&mut d, Ok(Answer::Commit(HEAD)));
        fixtures::answer_next(&mut d, Ok(Answer::Commit(fixtures::BASE)));
        fixtures::answer_next(&mut d, Ok(Answer::Pull(fixtures::open_pull())));
        fixtures::finish_open(&mut d);
        let finished = fixtures::answer_next_ordinary(
            &mut d,
            Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }),
        );
        let mut reviewed = 0_usize;
        let mut waited = false;
        for request in &finished {
            if let Request::Reviewed { task, evidence, .. } = request {
                reviewed = reviewed.saturating_add(1);
                assert_eq!(*task, CHANGE);
                assert_eq!(evidence.head, Some(HEAD));
                assert!(evidence.reviews_complete);
                assert!(evidence.reviews.is_empty());
            }
            if let Request::ChangeDecision { decision: change::Decision::Wait { until: None }, entry: None, .. } =
                request
            {
                waited = true;
            }
        }
        assert_eq!(reviewed, usize::from(covered), "enforce {enforce}, asks {asks}");
        assert!(waited);
        assert!(d.entries.is_empty(), "the queued step attempts no merge");
    }
}

#[test]
fn a_first_yields_on_kept_short_reviews_and_a_restart_wait_yields_again() {
    use skein_forge::api::Answer;
    let mut d = queued_fixture();
    let mut required = rule();
    required.approvals = Box::new([RuleApproval { role: 1, people: 1, freshness: JudgeFreshness::Exact }]);
    keep(&mut d, 0, 1, required);
    let row = d.changes.get_mut(&CHANGE).expect("change");
    row.change.state = change::State::First { head: HEAD, ready_since: env().wall };
    row.change.owns_turn = true;
    let mut next = row.clone();
    next.task = 52;
    next.change.task = 52;
    next.change.owns_turn = false;
    next.change.state =
        change::State::Queued { head: HEAD, ready_since: Wall::from_nanos(env().wall.as_nanos().saturating_add(1)) };
    d.changes.insert(52, next).expect("next change");
    let facts = ReviewFacts {
        size: None,
        head: Some(HEAD),
        reviews_complete: true,
        reviewers: Box::new([]),
        unmapped: Box::new([]),
    };
    assert!(d.keep_review_facts(env().wall, CHANGE, facts.clone()));
    outputs(&mut d, Event::ReviewsChanged { task: CHANGE });
    let row = d.change(CHANGE).expect("out of queue");
    assert_eq!(row.change.state, change::State::Queued { head: HEAD, ready_since: env().wall });
    assert!(!row.change.owns_turn, "the first gives up its turn in this decision");
    assert_eq!(d.changes_order(row, env().wall, &LIMITS).unwrap().as_slice(), &[52]);
    assert!(d.procedure_wakes.contains_key(&52), "the next is woken before any clock advances");
    // Restore the saved rows, without any volatile facts.
    let saved = row.clone();
    let next = d.change(52).expect("next change").clone();
    let mut required = rule();
    required.approvals = Box::new([RuleApproval { role: 1, people: 1, freshness: JudgeFreshness::Exact }]);
    d = queued_fixture();
    keep(&mut d, 0, 1, required);
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(saved)) });
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(next)) });
    assert!(d.review_facts.is_empty());
    assert_eq!(d.changes_order(d.change(CHANGE).unwrap(), env().wall, &LIMITS).unwrap().as_slice(), &[CHANGE, 52]);
    fixtures::step_change(&mut d);
    fixtures::answer_next(&mut d, Ok(Answer::Commit(HEAD)));
    fixtures::answer_next(&mut d, Ok(Answer::Commit(fixtures::BASE)));
    fixtures::answer_next(&mut d, Ok(Answer::Pull(fixtures::open_pull())));
    fixtures::finish_open(&mut d);
    let finished = fixtures::answer_next_without_method(
        &mut d,
        Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }),
    );
    let mut proposed = None;
    for request in &finished {
        if let Request::ChangeDecision {
            decision: change::Decision::Effect(change::Effect::Merge { .. }),
            entry: Some(entry),
            evidence: Some(evidence),
            ..
        } = request
        {
            proposed = Some((*entry, evidence.prior.clone()));
        }
    }
    let (entry, prior) = proposed.expect("without facts the first still asks to merge");
    assert!(d.keep_review_facts(env().wall, CHANGE, facts));
    outputs(&mut d, Event::VetoChange { task: CHANGE, entry, prior, leaves_queue: false });
    let row = d.change(CHANGE).expect("waiting merge");
    assert_eq!(row.change.state, change::State::Queued { head: HEAD, ready_since: env().wall });
    assert!(!row.change.owns_turn, "the merge wait yields without another step");
}

#[test]
fn approval_waits_keep_only_the_size_read_at_the_reviewed_head() {
    use skein_forge::api::{Answer, Size};
    let size = Size { files: 4, additions: 142, deletions: 18 };
    for (pull_head, pull_size, expected) in
        [(HEAD, Some(size), Some(size)), (HEAD, None, None), (fixtures::BASE, Some(size), None)]
    {
        let mut d = fixtures::connected_domain();
        outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        outputs(&mut d, Event::CatchUp);
        fixtures::settle_home_reads(&mut d, &env(), fixtures::BASE);
        keep_home(&mut d, 5, UNMATCHED_RULE);

        let mut required = rule();
        required.approvals = Box::new([RuleApproval { role: 1, people: 1, freshness: JudgeFreshness::Exact }]);
        keep(&mut d, 0, 1, required);
        let mut row = opening_row();
        row.pending = None;
        row.effect = change::EffectResult::None;
        row.pull = Some(1);
        row.change.state = change::State::First { head: HEAD, ready_since: env().wall };
        row.change.owns_turn = true;
        outputs(&mut d, Event::Change { row });
        // A pull behind its branch cannot supply approval facts. The next
        // gather sees the current pull, still without a size at that head.
        for (commit, size) in [(pull_head, pull_size), (HEAD, None)] {
            fixtures::step_change(&mut d);
            fixtures::answer_next(&mut d, Ok(Answer::Commit(HEAD)));
            fixtures::answer_next(&mut d, Ok(Answer::Commit(fixtures::BASE)));
            let pull = skein_forge::api::Pull { commit, size, ..fixtures::open_pull() };
            let read = fixtures::answer_next(&mut d, Ok(Answer::Pull(pull)));
            if commit == HEAD {
                break;
            }
            let mut waiting = false;
            for request in &read {
                waiting |= matches!(
                    request,
                    Request::ChangeDecision { decision: change::Decision::Wait { .. }, evidence: None, .. }
                );
            }
            assert!(waiting, "a stale pull cannot supply evidence: {read:?}");
        }
        fixtures::finish_open(&mut d);
        let requests = fixtures::answer_next_without_method(
            &mut d,
            Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }),
        );
        let mut evidence = None;
        for request in &requests {
            if let Request::ChangeDecision {
                decision: change::Decision::Effect(change::Effect::Merge { .. }),
                evidence: Some(facts),
                ..
            } = request
            {
                evidence = Some(facts);
            }
        }
        let evidence = evidence.expect("merge evidence");
        assert_eq!(evidence.head, Some(HEAD));
        assert_eq!(evidence.size, expected, "pull at {pull_head:?}");
        let facts = ReviewFacts {
            head: evidence.head,
            size: evidence.size,
            reviews_complete: evidence.reviews_complete,
            reviewers: Box::new([]),
            unmapped: Box::new([]),
        };
        let prior = evidence.prior.clone();
        outputs(&mut d, Event::VetoChange { task: CHANGE, entry: fixtures::OPEN + 1, prior, leaves_queue: false });
        assert!(d.keep_review_facts(env().wall, CHANGE, facts.clone()));
        assert_eq!(d.approval_waits(env().wall, &LIMITS)[0].size, expected);
        // A new head's facts replace the size rather than inheriting it.
        let next = ReviewFacts { head: Some(fixtures::BASE), size: None, ..facts };
        assert!(d.keep_review_facts(env().wall, CHANGE, next));
        d.changes.get_mut(&CHANGE).expect("change").change.last_head = Some(fixtures::BASE);
        assert_eq!(d.approval_waits(env().wall, &LIMITS)[0].size, None);
    }
}

#[test]
fn a_sign_off_reports_readiness_and_stays_out_of_queue() {
    use jig_domain_core_vocabulary::waits::{AtBound, ReportedBound, WaitKind};
    use temper_client_protocol_wire::waits as code;
    const RULE: u32 = 1;
    const ROLES: [u32; 4] = [1, 2, 3, 4]; // One more than the three roles in the object.
    const READY: Wall = Wall::from_nanos(95_000_000_000);
    let (mut d, _) = fixture();
    let mut required = rule();
    required.approvals = ROLES.map(|role| RuleApproval { role, people: 1, freshness: JudgeFreshness::Exact }).into();
    keep(&mut d, 0, RULE, required);
    let row = d.changes.get_mut(&CHANGE).expect("change");
    row.pull = Some(1);
    row.change.state = change::State::First { head: HEAD, ready_since: READY };
    row.change.ready_since = Some(READY);
    row.change.owns_turn = true;
    fixtures::connect(&mut d);
    d.keep_review_facts(env().wall, CHANGE, facts_at(HEAD, true, Box::new([])));
    let review = outputs(&mut d, Event::ReviewsChanged { task: CHANGE });
    let mut clock = env();
    let overdue = fixtures::advance(&mut d, &mut clock, LIMITS.waits.sign_off.saturating_add(Duration::from_secs(1)));
    let mut expected = step_wait(
        code::CHANGE_QUEUED,
        READY,
        ReportedBound::Figure(AtBound::Overdue),
        &[
            wait_thing(code::THING_RULE, u64::from(RULE)),
            wait_thing(code::THING_ROLE, u64::from(ROLES[0])),
            wait_thing(code::THING_ROLE, u64::from(ROLES[1])),
            wait_thing(code::THING_ROLE, u64::from(ROLES[2])),
        ],
    );
    expected.kind = WaitKind::SignOff;
    assert_eq!(wait_report(&review, CHANGE), Some([expected].as_slice()));
    for request in &overdue {
        assert!(!matches!(request, Request::ChangeDecision { decision: change::Decision::Hold(_), .. }));
    }
    let row = d.change(CHANGE).expect("waiting change");
    assert_eq!(row.change.state, change::State::Queued { head: HEAD, ready_since: READY });
    assert!(domain::queue_ready(&d, row, &LIMITS).0.is_empty());
}

#[test]
fn completed_named_reviews_authorize_queue_merges_at_an_admitted_repair() {
    use crate::tests::change::{
        amended_review::{Snapshot, finish_decision},
        empty_repair::{completed, ordinary_ci_repair},
    };
    use change::Status;
    for approved in [true, false] {
        let (mut d, reviewed) = completed(approved);
        let head = ordinary_ci_repair(&mut d, reviewed);
        keep_home(&mut d, 5, way::NO_RULES);
        let current = |d: &Domain| domain::first_in_queue(d, d.change(CHANGE).unwrap(), env().wall, &LIMITS);
        assert_eq!(current(&d), Some(CHANGE));
        fixtures::step_change(&mut d);
        let (decision, evidence) = finish_decision(&mut d, &Snapshot::green(head));
        assert!(
            matches!(decision, change::Decision::Effect(change::Effect::Merge { head: merged, .. }) if merged == head)
        );
        let mut evidence = evidence.expect("merge evidence from the queue step");
        let judge = |d: &Domain, requirement, at, facts: &ChangeEvidence| {
            d.judge_landing(5, requirement, 0, CHANGE, at, facts, (&[], None))
        };
        let report = evidence.gates.first().expect("retained review report");
        assert_eq!(report.head, if approved { reviewed } else { HEAD });
        assert_eq!(report.status, if approved { Status::Passed } else { Status::Failed });
        assert_eq!(judge(&d, 5, head, &evidence), Some(JudgeVerdict::Met));
        assert_eq!(judge(&d, 6, head, &evidence), Some(JudgeVerdict::Met));
        assert_eq!(judge(&d, 5, reviewed, &evidence), Some(JudgeVerdict::Wait));
        evidence.contains_base = Status::Failed;
        assert_eq!(judge(&d, 6, head, &evidence), Some(JudgeVerdict::Refuse));
        evidence.ci = Status::Failed;
        assert_eq!(judge(&d, 5, head, &evidence), Some(JudgeVerdict::Refuse));
        evidence.ci = Status::Passed;
        d.refresh_spec_revision(CHANGE, 1, &mut Queue::uncapped());
        assert_eq!(judge(&d, 5, head, &evidence), Some(JudgeVerdict::Wait));
        assert_eq!(d.change(CHANGE).unwrap().change.capped_reviews[0].spent, 1);
    }
}

#[test]
fn a_stale_capped_queue_owner_cannot_rank_ahead_of_ready_work() {
    use crate::tests::change::empty_repair::{completed, ordinary_ci_repair};
    const OTHER: u64 = 89;
    let (mut d, reviewed) = completed(false);
    let head = ordinary_ci_repair(&mut d, reviewed);
    keep_home(&mut d, 5, way::NO_RULES);
    let mut other = opening_row();
    other.task = OTHER;
    other.change.task = OTHER;
    other.pull = Some(2);
    other.change.state = change::State::Queued { head: HEAD, ready_since: env().wall };
    d.changes.insert(OTHER, other).unwrap();
    let own = d.changes.get_mut(&CHANGE).unwrap();
    own.change.state = change::State::First { head, ready_since: env().wall };
    own.change.owns_turn = true;
    let first = |d: &Domain| domain::first_in_queue(d, d.change(OTHER).unwrap(), env().wall, &LIMITS);
    assert_eq!(first(&d), Some(CHANGE));
    let (ready, _) = domain::queue_ready(&d, d.change(OTHER).unwrap(), &LIMITS);
    assert_eq!(ready.len(), 2);
    d.refresh_spec_revision(CHANGE, 1, &mut Queue::uncapped());
    assert_eq!(first(&d), Some(OTHER));
    let (ready, _) = domain::queue_ready(&d, d.change(OTHER).unwrap(), &LIMITS);
    assert_eq!(ready.len(), 1);
    assert_eq!(ready.as_slice()[0].task, OTHER);
}

/// A direct rule's approvals count distinct people's sign-offs at the change's own head: too few wait, enough
/// meet, a decline at the head refuses, and a head the change has left waits.
#[test]
fn a_direct_rules_approvals_are_met_by_enough_sign_offs_at_its_own_head() {
    use crate::{
        ApprovalDecline, ApprovalKey, Criterion, DirectApprovals, JudgeFreshness, JudgeVerdict, RuleSignOff, SignOff,
    };
    let key = ApprovalKey { scope: 1, rule: 2, role: 1 };
    let signed = |person, head| RuleSignOff { key, signed: SignOff { person, head, at: env().wall } };
    let criterion = |people| Criterion::Approval { key, people, freshness: JudgeFreshness::Clean };
    let other = [7; 32];
    let row = |signed: Vec<RuleSignOff>, decline: Option<ApprovalDecline>| {
        let mut row = opening_row();
        row.direct = true;
        row.change.last_head = Some(HEAD);
        row.direct_approvals = Some(Box::new(DirectApprovals {
            head: HEAD,
            signed: signed.into(),
            decline,
            ..DirectApprovals::default()
        }));
        row
    };
    let verdict =
        |row: &ChangeRow, people, head| crate::standing::direct_approval_verdict(row, criterion(people), head, None);
    let one = row(vec![signed(1, HEAD)], None);
    assert_eq!(verdict(&one, 2, Some(HEAD)), Some(JudgeVerdict::Wait), "one of two");
    assert_eq!(verdict(&one, 1, Some(HEAD)), Some(JudgeVerdict::Met), "one of one");
    let two = row(vec![signed(1, HEAD), signed(2, HEAD)], None);
    assert_eq!(verdict(&two, 2, Some(HEAD)), Some(JudgeVerdict::Met), "two of two");
    let stale = row(vec![signed(1, HEAD), signed(2, other)], None);
    assert_eq!(verdict(&stale, 2, Some(HEAD)), Some(JudgeVerdict::Wait), "a sign-off at another head");
    assert_eq!(verdict(&two, 2, Some(other)), Some(JudgeVerdict::Wait), "a head the change has left");
    assert_eq!(verdict(&two, 2, None), Some(JudgeVerdict::Wait), "no head");
    let declined =
        row(vec![signed(1, HEAD), signed(2, HEAD)], Some(ApprovalDecline { key, words: Box::from(b"No".as_slice()) }));
    assert_eq!(verdict(&declined, 2, Some(HEAD)), Some(JudgeVerdict::Refuse), "a decline at the head");
    let mut pull = two;
    pull.direct = false;
    assert_eq!(verdict(&pull, 2, Some(HEAD)), None, "a pull's approvals are the forge's");
}
