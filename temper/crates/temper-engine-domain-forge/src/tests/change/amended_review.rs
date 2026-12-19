//! The report keeps the revision read when asked, not when it ends.
use super::*;
use skein_forge::api::Answer;
use temper_engine_domain_forge_change as c;

fn gate_step(d: &mut Domain) -> Box<[Request]> {
    fixtures::step_change(d);
    for answer in [Answer::Commit(fixtures::HEAD), Answer::Commit(fixtures::BASE), Answer::Pull(fixtures::open_pull())]
    {
        fixtures::answer_next(d, Ok(answer));
    }
    fixtures::finish_open(d);
    fixtures::answer_next(d, Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }))
}

fn assert_asked(out: &[Request], kind: c::Delegate) {
    let mut asked = false;
    for rq in out {
        if let Request::ChangeDecision { decision: c::Decision::Delegate(delegate), .. } = rq {
            asked |= *delegate == kind;
        }
    }
    assert!(asked, "{out:?}");
}

#[test]
fn a_review_ending_after_amendment_reports_at_its_asked_revision() {
    let (mut d, _) = fixtures::opening();
    let row = d.changes.get_mut(&fixtures::CHANGE).expect("change");
    row.pending = None;
    row.effect = c::EffectResult::None;
    row.delegate = None;
    row.delegate_status = c::Status::Unknown;
    row.change.state = c::State::Gating { head: fixtures::HEAD, asked: Box::new([]) };
    row.change.gates = Box::new([c::Gate {
        number: 9,
        kind: c::GateKind::Agent,
        blocking: true,
        freshness: c::Freshness::Exact,
        eager: false,
    }]);
    let kind = c::Delegate::Gate { number: 9, head: fixtures::HEAD };
    let asked = gate_step(&mut d);
    assert_asked(&asked, kind.clone());
    outputs(
        &mut d,
        Event::Delegated { task: fixtures::CHANGE, child: 52, kind: kind.clone(), close_at: None, recipe: None },
    );
    let mut revision_output = Queue::uncapped();
    d.refresh_spec_revision(fixtures::CHANGE, 1, &mut revision_output);
    assert_eq!(d.change(fixtures::CHANGE).expect("amended").gate_revision, 0);
    assert_eq!(
        d.change(fixtures::CHANGE).expect("amended").delegate,
        Some((52, kind.clone())),
        "the review asked before the amendment runs on"
    );
    outputs(
        &mut d,
        Event::DelegateResult {
            ended_at: None,
            task: fixtures::CHANGE,
            child: 52,
            status: c::Status::Passed,
            review_verdict: false,
            no_change: false,
            failed: false,
            lost: false,
            flake: false,
            no_test: false,
            cancelled: false,
            words: b"approved".as_slice().into(),
        },
    );
    let report = d.change(fixtures::CHANGE).expect("reported").verdicts[0];
    assert_eq!(report.revision, 0);
    assert_eq!(report.status, c::Status::Passed);
    let again = gate_step(&mut d);
    assert_asked(&again, kind);
    let row = d.change(fixtures::CHANGE).expect("asked again");
    assert_eq!(row.gate_revision, 1);
    assert!(row.change.gate_failures.is_empty());
    assert_eq!(row.change.repairs, 0);
}

pub(super) const SNAPSHOT_READS: u32 = 24;
pub(super) const ROUND_ONE: u32 = 1;
pub(super) const TWO_ROUNDS: u32 = 2;
pub(super) const REVIEWER: u64 = 52;
const NEXT_REVIEWER: u64 = 54;
pub(super) const FINAL_REPAIR: u64 = 53;
pub(super) const REPAIRED: [u8; 32] = [9; 32];
pub(super) const FINDINGS: &[u8] = b"Cover the empty input case";
pub(super) const DELIVERY: &[u8] = b"Covered the empty input case";

pub(super) fn named() -> u64 {
    change_way::way_gate_number(0)
}

pub(super) fn record_way(row: &mut ChangeRow, cap: u32) {
    use crate::change_way::{ChangeWay, WayCharter, WayGate, WayRequirements, way_gate};
    let gate = WayGate {
        name: b"review".as_slice().into(),
        defaults: false,
        charter: WayCharter::Deployment(row.review_charter),
        path_only: false,
        llm: None,
        blocking: true,
        freshness: c::Freshness::Exact,
        lens: None,
        max_verdicts: Some(cap),
        doing: None,
    };
    row.change.gates = Box::new([way_gate(named(), &gate)]);
    row.way_policy = Some(Box::new(ChangeWay {
        producer: Some(WayCharter::Deployment(row.producing_charter)),
        producer_recipe: Some(b"implement".as_slice().into()),
        producer_doing: None,
        landing: WayRequirements { ci: true, up_to_date: true, approvals: Box::new([]) },
        gates: Box::new([gate]),
        rules: Box::new([]),
        way: None,
        priority: None,
        share: None,
    }));
}

fn cap_domain() -> Domain {
    let mut d = fixtures::adopted_domain();
    standing::without_standing_gate(&mut d, 5);
    d
}

pub(super) fn capped(cap: u32) -> Domain {
    let mut d = cap_domain();
    let mut row = fixtures::opening_row();
    row.pending = None;
    row.pull = Some(fixtures::open_pull().number);
    row.effect = c::EffectResult::None;
    row.delegate_status = c::Status::Unknown;
    row.change.state = c::State::Gating { head: fixtures::HEAD, asked: Box::new([]) };
    record_way(&mut row, cap);
    outputs(&mut d, Event::Change { row });
    let name = run_branch(b"51");
    outputs(
        &mut d,
        Event::Restore { record: Stored::BranchHead(BranchHead { name, commit: fixtures::HEAD, owned: true }) },
    );
    d
}

pub(super) fn restart(d: &Domain) -> Domain {
    let mut next = fixtures::connected_domain();
    outputs(&mut next, Event::Restore { record: Stored::Repository(adopted()) });
    standing::without_standing_gate(&mut next, 5);
    let (cold, hot) = saved(d).clone().split();
    let records = [Stored::ChangeCold(Box::new(cold)), Stored::ChangeHot(Box::new(hot))];
    for record in records {
        outputs(&mut next, Event::Restore { record });
    }
    for (_, row) in &d.writes {
        outputs(&mut next, Event::Restore { record: Stored::Writes(row.clone()) });
    }
    for (_, row) in &d.heads {
        outputs(&mut next, Event::Restore { record: Stored::BranchHead(row.clone()) });
    }
    outputs(&mut next, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut next, Event::CatchUp);
    next
}

pub(super) fn saved(d: &Domain) -> &ChangeRow {
    d.change(fixtures::CHANGE).expect("capped change")
}

pub(super) fn spent(d: &Domain) -> u32 {
    saved(d).change.capped_reviews.first().expect("named cap").spent
}

pub(super) fn review_at(head: [u8; 32]) -> c::Delegate {
    c::Delegate::Gate { number: named(), head }
}

pub(super) fn repair() -> c::Delegate {
    c::Delegate::Repair(c::Repair::Gate(named()))
}

pub(super) fn admitted(d: &mut Domain, child: u64, kind: c::Delegate) {
    let recipe = change_way::delegate_recipe(saved(d), &kind, Touched::UNKNOWN);
    outputs(d, Event::Delegated { task: fixtures::CHANGE, child, kind, close_at: None, recipe });
}

pub(super) fn verdict(child: u64, status: c::Status) -> Event {
    Event::DelegateResult {
        task: fixtures::CHANGE,
        child,
        ended_at: None,
        status,
        review_verdict: true,
        no_change: false,
        flake: false,
        no_test: false,
        failed: false,
        lost: false,
        cancelled: false,
        words: FINDINGS.into(),
    }
}

pub(in crate::tests) struct Snapshot {
    pub head: [u8; 32],
    pub updated: bool,
    pub ci: bool,
}

impl Snapshot {
    pub(in crate::tests) const fn green(head: [u8; 32]) -> Self {
        Self { head, updated: true, ci: true }
    }

    pub(super) fn answer(&self, op: skein_forge::api::Op) -> Answer {
        use skein_forge::api::{Check, Ci, CommitMessage, Op, Read};
        match op {
            Op::Read(Read::Branch { branch }) => {
                Answer::Commit(if branch.as_ref() == b"main" { fixtures::BASE } else { self.head })
            }
            Op::Read(Read::Pull { .. } | Read::PullFor { .. }) => Answer::Pull(skein_forge::api::Pull {
                commit: self.head,
                ci: if self.ci { Ci::Passed } else { Ci::Failed },
                ..fixtures::open_pull()
            }),
            Op::Read(Read::Checks { commit }) => {
                fixtures::checks(if self.ci || commit != self.head { Check::Passed } else { Check::Failed })
            }
            Op::Read(Read::Commits { before, after, .. }) => Answer::Commits {
                commits: if (!self.updated && before == self.head && after == fixtures::BASE)
                    || (before == fixtures::BASE && after == self.head)
                {
                    Box::new([CommitMessage { time: 0, id: after, parents: Box::new([]), message: Box::new([]) }])
                } else {
                    Box::new([])
                },
                more: false,
            },
            Op::Read(Read::Reviews { .. }) => Answer::Reviews { reviews: Box::new([]), more: false, cut: false },
            Op::Read(Read::Compare { before, after }) => {
                Answer::Compare { base: None, before, after, ahead: 1, behind: 0, files: Box::new([]), changed: 0 }
            }
            other @ (Op::Read(_) | Op::Write(_)) => panic!("unexpected capped review read: {other:?}"),
        }
    }
}

pub(super) fn decide(d: &mut Domain, facts: &Snapshot) -> c::Decision {
    fixtures::step_change(d);
    finish_reads(d, facts)
}

pub(super) fn finish_reads(d: &mut Domain, facts: &Snapshot) -> c::Decision {
    finish_decision(d, facts).0
}

pub(in crate::tests) fn finish_decision(d: &mut Domain, facts: &Snapshot) -> (c::Decision, Option<ChangeEvidence>) {
    use skein_forge::api::{Error, Op, Read};
    for _ in 0..SNAPSHOT_READS {
        let (call, op) = fixtures::next_call(d);
        let answer = match &op {
            Op::Read(Read::File { path, .. }) if path.as_ref() == b".temper" => Err(Error::Missing),
            Op::Read(_) | Op::Write(_) => Ok(facts.answer(op)),
        };
        for request in fixtures::answer(d, call, answer) {
            if let Request::ChangeDecision { task: fixtures::CHANGE, decision, evidence, .. } = request {
                return (decision, evidence);
            }
        }
    }
    panic!("capped review decision")
}

pub(super) fn start_review(d: &mut Domain, head: [u8; 32], child: u64) {
    let kind = review_at(head);
    assert_eq!(decide(d, &Snapshot::green(head)), c::Decision::Delegate(kind.clone()));
    admitted(d, child, kind);
}

#[test]
fn a_two_round_request_spends_once_across_duplicate_delivery_and_restart() {
    let mut d = capped(TWO_ROUNDS);
    let head = fixtures::HEAD;
    start_review(&mut d, head, REVIEWER);
    for _ in 0..TWO_ROUNDS {
        outputs(&mut d, verdict(REVIEWER, c::Status::Failed));
    }
    let mut d = restart(&d);
    let why = repair();
    assert_eq!(decide(&mut d, &Snapshot::green(head)), c::Decision::Delegate(why.clone()));
    admitted(&mut d, FINAL_REPAIR, why.clone());
    outputs(&mut d, verdict(REVIEWER, c::Status::Failed));
    assert_eq!(spent(&d), ROUND_ONE);
    assert_eq!(saved(&d).final_review_head(named()), None);
    assert_eq!(saved(&d).delegate, Some((FINAL_REPAIR, why)));
    assert_eq!(saved(&d).change.repairs, 1);
    empty_repair::pushed(&mut d, FINAL_REPAIR, head, REPAIRED);
    outputs(&mut d, empty_repair::repair_terminal(FINAL_REPAIR, false, false));
    start_review(&mut d, REPAIRED, NEXT_REVIEWER);
    outputs(&mut d, verdict(NEXT_REVIEWER, c::Status::Passed));
    assert_eq!(spent(&d), TWO_ROUNDS);
    assert_eq!(saved(&d).repair_tasks.as_ref(), &[FINAL_REPAIR]);
    assert!(saved(&d).change.review_finished(named(), 0, REPAIRED));
}

#[test]
fn a_valid_first_approval_finishes_a_two_round_gate() {
    let mut d = capped(TWO_ROUNDS);
    let head = fixtures::HEAD;
    start_review(&mut d, head, REVIEWER);
    outputs(&mut d, verdict(REVIEWER, c::Status::Passed));
    let row = saved(&d);
    assert_eq!(spent(&d), ROUND_ONE);
    assert!(row.change.review_capped(named()));
    assert!(!row.change.review_capped(1));
    assert!(row.change.review_finished(named(), 0, head));
    assert_eq!(row.delegate, None);
    assert!(!matches!(decide(&mut d, &Snapshot::green(head)), c::Decision::Delegate(c::Delegate::Gate { .. })));
}

#[test]
fn an_amended_two_round_review_spends_then_asks_at_the_new_revision() {
    let mut d = capped(TWO_ROUNDS);
    let head = fixtures::HEAD;
    start_review(&mut d, head, REVIEWER);
    d.refresh_spec_revision(fixtures::CHANGE, 1, &mut Queue::uncapped());
    outputs(&mut d, verdict(REVIEWER, c::Status::Passed));
    start_review(&mut d, head, NEXT_REVIEWER);
    let row = saved(&d);
    assert_eq!(spent(&d), ROUND_ONE);
    assert!(!row.change.review_finished(named(), 1, head));
    assert_eq!(row.delegate, Some((NEXT_REVIEWER, review_at(head))));
    assert_eq!(row.gate_revision, 1);
    assert!(row.change.gate_failures.is_empty());
}

#[test]
fn an_amended_last_review_spends_then_holds_without_a_new_child() {
    let mut d = capped(ROUND_ONE);
    let head = fixtures::HEAD;
    start_review(&mut d, head, REVIEWER);
    d.refresh_spec_revision(fixtures::CHANGE, 1, &mut Queue::uncapped());
    outputs(&mut d, verdict(REVIEWER, c::Status::Failed));
    assert_eq!(decide(&mut d, &Snapshot::green(head)), c::Decision::Hold(c::Cause::Failed));
    let row = saved(&d);
    let c::State::Held { hold, .. } = &row.change.state else { panic!("held change") };
    assert_eq!(spent(&d), ROUND_ONE);
    assert_eq!(row.delegate, None);
    assert_eq!(row.final_review_head(named()), None);
    assert!(hold.words.ends_with(b"An amended spec needs a new change."));
}

#[test]
fn capped_review_failures_retry_and_hold_without_spending_rounds() {
    const ATTEMPTS: [u64; 3] = [REVIEWER, NEXT_REVIEWER, 55];
    let mut d = capped(ROUND_ONE);
    let head = fixtures::HEAD;
    for child in ATTEMPTS {
        start_review(&mut d, head, child);
        let mut failure = verdict(child, c::Status::Failed);
        if let Event::DelegateResult { failed, review_verdict, .. } = &mut failure {
            *failed = true;
            *review_verdict = false;
        }
        outputs(&mut d, failure);
    }
    assert_eq!(decide(&mut d, &Snapshot::green(head)), c::Decision::Hold(c::Cause::Failed));
    assert_eq!(spent(&d), 0);
    let row = saved(&d);
    assert_eq!(row.change.gate_failures.first().unwrap().count, c::REVIEW_ATTEMPTS);
    assert_eq!(row.delegate, None);
    assert_eq!(row.change.repairs, 0);
}

#[test]
fn a_verdict_racing_ci_cancellation_spends_without_finishing() {
    let mut d = capped(ROUND_ONE);
    let head = fixtures::HEAD;
    start_review(&mut d, head, REVIEWER);
    let red = Snapshot { ci: false, ..Snapshot::green(head) };
    assert_eq!(decide(&mut d, &red), c::Decision::CancelGates { head });
    outputs(&mut d, verdict(REVIEWER, c::Status::Passed));
    assert_eq!(decide(&mut d, &red), c::Decision::Hold(c::Cause::Failed));
    assert_eq!(spent(&d), ROUND_ONE);
    let row = saved(&d);
    assert!(row.verdicts.is_empty());
    assert!(!row.change.review_finished(named(), 0, head));
    assert_eq!(row.delegate, None);
}
