//! Tier run waits (temper/docs/design/domain/forge/waits.md, 11).
use super::*;
use jig_domain_core_vocabulary::waits::{AtBound, Reported, ReportedBound, Thing, Unbounded, WaitKind, WaitObject};
use skein_lib::List;

#[track_caller]
fn report(out: &[Request]) -> &[Reported] {
    out.iter()
        .find_map(|request| match request {
            Request::Waits { task: TIER_TASK, waits } => Some(waits.as_slice()),
            _ => None,
        })
        .expect("a replacement report for the tier task")
}

fn thing(what: u32, number: u64) -> Thing {
    Thing { what, number, owner: None }
}

#[track_caller]
fn assert_wait(out: &[Request], step: u32, things: &[Thing], since: Wall, bound: ReportedBound) {
    let [wait] = report(out) else { panic!("one tier wait") };
    assert_eq!(wait.kind, WaitKind::Step);
    assert_eq!(wait.object, WaitObject::Procedure { step, things: List::from_boxed(things.into()) });
    assert_eq!(wait.since, since);
    assert_eq!(wait.bound, bound);
}

fn proceed(d: &mut Domain, clock: &Env<Limits>, entry: u64, released: bool) -> Box<[Request]> {
    let mut out = Queue::uncapped();
    step(
        d,
        clock,
        Event::StepTier { task: TIER_TASK, entry, heard: TierHeard { released, message_bytes: 4096 } },
        &mut out,
    );
    collect(out)
}

fn read_run(d: &mut Domain, clock: &Env<Limits>, run: api::Run) -> Box<[Request]> {
    let mut out = Queue::uncapped();
    for request in answer_at(d, clock, api::Answer::Runs { runs: Box::new([run]), more: false }) {
        out.push(request);
    }
    room::finish_step(d, clock, &mut out);
    collect(out)
}

fn live_run(d: &mut Domain, clock: &Env<Limits>, state: api::RunState) -> api::Run {
    d.tier_ops.follows.get_mut(&(REPO, TIER.into())).unwrap().wall = Some(clock.wall);
    let mut run = workflow(d, api::Conclusion::Success, Some(1));
    run.state = state;
    run.conclusion = None;
    run.jobs[0].state = state;
    run.jobs[0].conclusion = None;
    run
}

#[test]
fn a_tier_runner_wait_reports_and_holds_at_its_execution_bound() {
    let mut d = dispatched();
    let mut clock = env();
    let run = live_run(&mut d, &clock, api::RunState::Waiting);
    let bound = clock.limits.change_policy.runner_wait;
    let at = fixtures::wall_after(&clock, bound);
    let out = read_run(&mut d, &clock, run);
    assert_wait(&out, 504, &[thing(4, RUN)], clock.wall, ReportedBound::At { at, then: AtBound::Hold });
    let wakes = fixtures::advance(&mut d, &mut clock, bound);
    assert!(wakes.iter().any(|request| matches!(request, Request::WakeProcedure { task: TIER_TASK })));
    let out = proceed(&mut d, &clock, 500, false);
    assert_eq!(row(&d).held, Some(TierHeld::RunnerWait));
    assert_eq!(report(&out), []);
}

#[test]
fn a_running_tier_has_no_deadline() {
    let mut d = dispatched();
    let mut clock = env();
    let run = live_run(&mut d, &clock, api::RunState::Running);
    let out = read_run(&mut d, &clock, run);
    assert_wait(&out, 505, &[thing(4, RUN)], clock.wall, ReportedBound::None(Unbounded::NoDeadline));
    let elapsed =
        clock.limits.waits.step.max(clock.limits.change_policy.runner_wait).saturating_add(Duration::from_secs(60));
    fixtures::advance(&mut d, &mut clock, elapsed);
    let out = proceed(&mut d, &clock, 500, false);
    assert_eq!(choice(&out), Some(&TierDecision::Wait { until: None }));
    assert!(row(&d).held.is_none());
}

#[test]
fn the_tiers_baseline_read_does_not_have_a_task_or_a_wait() {
    let mut d = restoring(None);
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    let out = outputs(&mut d, Event::CatchUp);
    assert!(!out.iter().any(|request| matches!(request, Request::Waits { .. } | Request::TierDecision { .. })));
    seen(&mut d, None, BASE);
    assert!(row(&d).task.is_none());
    let mut clock = env();
    let elapsed = clock.limits.waits.step.saturating_add(Duration::from_secs(60));
    let out = fixtures::advance(&mut d, &mut clock, elapsed);
    assert!(!out.iter().any(|request| matches!(request, Request::Waits { .. } | Request::TierDecision { .. })));
    let out = baseline_answer(&mut d, Ok(api::Answer::Commit(BASE)));
    assert!(!out.iter().any(|request| matches!(request, Request::Waits { .. } | Request::TierDecision { .. })));
    assert_eq!(requests(&key_trees(&mut d)), [(1, BASE)]);
}

#[test]
fn a_tier_step_hold_preserves_its_in_flight_write_on_release() {
    let mut d = configured(None);
    baseline(&mut d);
    attach(&mut d, 1, TIER_TASK);
    let mut clock = env();
    let out = proceed(&mut d, &clock, OPEN, false);
    let entry = Thing { what: 1, number: OPEN, owner: Some(TIER_TASK) };
    assert_wait(&out, 502, &[entry], clock.wall, ReportedBound::Figure(AtBound::Hold));
    let span = clock.limits.waits.step;
    let wake = fixtures::advance(&mut d, &mut clock, span);
    assert!(wake.iter().any(|request| matches!(request, Request::WakeProcedure { task: TIER_TASK })));
    let out = proceed(&mut d, &clock, 500, false);
    let Some(TierDecision::Held { words }) = choice(&out) else { panic!("the branch-write wait should hold") };
    assert!(words.starts_with(b"Tier browser run 1 no progress at making its branch for "));
    assert!(words.ends_with(format!(": waiting for entry {OPEN} of task {TIER_TASK}").as_bytes()));
    assert!(row(&d).posting.is_none());
    assert_eq!(report(&out), []);
    let out = proceed(&mut d, &clock, 501, true);
    assert_wait(&out, 502, &[entry], clock.wall, ReportedBound::Figure(AtBound::Hold));
    assert_eq!(row(&d).branch, TierBranch::Pending { entry: OPEN });
    assert!(!d.entries.contains_key(&501));
    assert_eq!(row(&d).record.run.as_ref().unwrap().faults, 0);
}

#[test]
fn a_tier_report_hold_reissues_the_read_without_spending_a_fault() {
    let mut d = dispatched();
    let mut clock = env();
    clock.limits.waits.step = Duration::from_secs(30 * 60);
    let run = workflow(&d, api::Conclusion::Failure, Some(1));
    answer(&mut d, api::Answer::Runs { runs: Box::new([run.clone()]), more: false });
    let key = (REPO, TIER.into());
    d.tiers.get_mut(&key).unwrap().record.run.as_mut().unwrap().faults = 1;
    let out = answer_at(&mut d, &clock, api::Answer::Run(run));
    let mut pending = Queue::uncapped();
    for request in out.into_vec() {
        pending.push(request);
    }
    room::finish_step(&mut d, &clock, &mut pending);
    assert_wait(&collect(pending), 506, &[thing(4, RUN)], clock.wall, ReportedBound::Figure(AtBound::Hold));
    proceed(&mut d, &clock, 500, false);
    let first = *d.tier_ops.reads.iter().next().expect("artifact read in flight").0;
    clock.wall = fixtures::wall_after(&clock, clock.limits.waits.step);
    let out = proceed(&mut d, &clock, 501, false);
    let Some(TierDecision::Held { words }) = choice(&out) else { panic!("the report read should hold") };
    assert_eq!(
        words.as_ref(),
        b"Tier browser run 1 no progress at reading its report for 30 minutes: waiting for run 71's report"
    );
    assert_eq!(report(&out), []);
    assert!(row(&d).posting.is_none());
    let out = proceed(&mut d, &clock, 502, true);
    assert_wait(&out, 506, &[thing(4, RUN)], clock.wall, ReportedBound::Figure(AtBound::Hold));
    assert_eq!(row(&d).record.run.as_ref().unwrap().faults, 1);
    let second = *d.tier_ops.reads.iter().next().expect("fresh artifact read in flight").0;
    assert_ne!(first, second);
    assert!(!d.tier_ops.reads.contains_key(&first));
}

#[test]
fn a_tier_names_the_task_that_blocks_its_dispatch() {
    const BLOCKER: u64 = 400;
    let mut d = configured(None);
    baseline(&mut d);
    attach(&mut d, 1, TIER_TASK);
    tier_step(&mut d, OPEN, false);
    made(&mut d, OPEN, skein_forge_client::Made::Branch(BASE));
    let mut gate = runs::follow();
    gate.task = BLOCKER;
    gate.workflow = b"tier.yml".as_slice().into();
    gate.commit = BASE;
    let run = row(&d).record.run.as_ref().unwrap();
    gate.inputs = landing::inputs(BASE, run.key, None, false);
    d.landing
        .flights
        .insert(
            ReceiptKey { project: 5, repository: REPO, check: Check::Gate(b"gate".as_slice().into()), key: run.key },
            gate,
        )
        .unwrap();
    let out = tier_step(&mut d, DISPATCH, false);
    assert_wait(&out, 503, &[thing(2, BLOCKER)], env().wall, ReportedBound::None(Unbounded::Behind(BLOCKER)));
    assert!(!d.entries.contains_key(&DISPATCH));
}

#[test]
fn a_tiers_step_wait_pauses_during_an_outage() {
    let mut d = dispatching();
    let mut clock = fixtures::gather_clock();
    let since = clock.wall;
    fixtures::advance(&mut d, &mut clock, Duration::from_secs(1));
    let probe = fixtures::outage_probe(&mut d, &clock);
    let out = collect(fixtures::answer_at(&mut d, &clock, probe, Err(api::Error::Unavailable)));
    assert_eq!(d.inspection_outage(REPO.forge), Some(clock.wall));
    assert_wait(&out, 503, &[thing(8, u64::from(REPO.forge))], clock.wall, ReportedBound::None(Unbounded::Outage));
    let gap = clock.limits.waits.step;
    fixtures::advance(&mut d, &mut clock, gap);
    let probe = fixtures::outage_probe(&mut d, &clock);
    let out = collect(fixtures::answer_at(&mut d, &clock, probe, Ok(api::Answer::Commit(BASE))));
    assert_eq!(d.inspection_outage(REPO.forge), None);
    let at = Wall::from_nanos(since.as_nanos() + gap.as_nanos() * 2);
    assert_wait(
        &out,
        503,
        &[Thing { what: 1, number: DISPATCH, owner: Some(TIER_TASK) }],
        since,
        ReportedBound::At { at, then: AtBound::Hold },
    );
    assert!(row(&d).held.is_none());
}

#[test]
fn a_restored_tier_reports_fresh_reads_or_an_empty_held_report_once() {
    for held in [None, Some(TierHeld::RunnerWait)] {
        let d = dispatched();
        let mut saved = row(&d).clone();
        let is_held = held.is_some();
        saved.held = held;
        let mut cold = restoring(None);
        outputs(&mut cold, Event::Restore { record: Stored::Tier(saved) });
        let clock = env();
        let mut out = Queue::uncapped();
        step(&mut cold, &clock, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic }, &mut out);
        step(&mut cold, &clock, Event::CatchUp, &mut out);
        let out = collect(out);
        assert_eq!(out.iter().filter(|request| matches!(request, Request::Waits { task: TIER_TASK, .. })).count(), 1);
        if is_held {
            assert_eq!(report(&out), []);
        } else {
            let [wait] = report(&out) else { panic!("one fresh-reads wait") };
            assert_eq!(wait.kind, WaitKind::Step);
            let WaitObject::Procedure { things, .. } = &wait.object else { panic!("procedure wait") };
            assert_eq!(things.as_slice(), &[thing(16, u64::from(REPO.forge))]);
            assert_eq!(wait.since, Wall::EPOCH);
            assert_eq!(wait.bound, ReportedBound::Figure(AtBound::Hold));
        }
    }
}

#[test]
fn a_tier_in_the_outbox_line_reports_room_behind_its_owner() {
    let mut d = configured(None);
    baseline(&mut d);
    attach(&mut d, 1, TIER_TASK);
    for number in 100..100 + u64::from(LIMITS.entries) {
        outputs(&mut d, Event::Enqueue { entry: status(number, 7) });
    }
    let out = tier_step(&mut d, OPEN, false);
    let [wait] = report(&out) else { panic!("one room wait") };
    assert_eq!(wait.kind, WaitKind::Room);
    assert_eq!(wait.since, env().wall);
    assert_eq!(wait.bound, ReportedBound::None(Unbounded::Behind(7)));
    let WaitObject::Procedure { step, things } = &wait.object else { panic!("procedure room") };
    assert_eq!(*step, 502);
    assert_eq!(things.as_slice().first(), Some(&Thing { what: 1, number: 100, owner: Some(7) }));
}
