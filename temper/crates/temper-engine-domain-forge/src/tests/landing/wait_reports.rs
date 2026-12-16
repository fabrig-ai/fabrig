use super::*;
use jig_domain_core_vocabulary::waits::{Reported, ReportedBound, Thing, Unbounded, WaitKind, WaitObject};
use skein_lib::List;
use temper_client_protocol_wire::waits::{LANDING_JUDGEMENT, LANDING_READY, LANDING_RECEIPT, THING_FORGE, THING_TASK};

const LANDING: u64 = 61;
const HOLDER: u64 = 62;

#[test]
fn quiet_landing_reports_name_the_change_or_turn_holder_and_clear_for_prepare_and_hold() {
    use policy::{Awaited, Phase};
    let mut d = connected_member_landing();
    let clock = env();
    let mut row = d.landing(LANDING).unwrap().clone();
    let since = clock.wall;
    let change = row.landing.members[0].change;
    let mut holder = row.clone();
    holder.landing.task = HOLDER;
    holder.landing.phase = Phase::Turn { at: since };
    let mut other = d.change(change).unwrap().clone();
    other.task = 52;
    other.change.task = 52;
    other.branch = b"temper/52".as_slice().into();
    other.pull = Some(3);
    d.changes.insert(other.task, other).unwrap();
    holder.landing.members[0].change = 52;
    holder.landing.members[0].pull = Some(3);
    landing::save(&mut d, &clock, holder, &mut Queue::uncapped());
    for (on, step, name) in [
        (Awaited::Ready { member: 0 }, LANDING_READY, LandingWaitFor::Ready),
        (Awaited::Judgement { member: 0 }, LANDING_JUDGEMENT, LandingWaitFor::Judgement),
    ] {
        row.waiting = Some(on);
        let report = report_row(&mut d, &clock, &row);
        assert_eq!(
            wait_report(&report, LANDING),
            Some(
                [Reported {
                    since,
                    kind: WaitKind::Step,
                    object: WaitObject::Procedure {
                        step,
                        things: List::from_boxed(Box::new([Thing { what: THING_TASK, number: change, owner: None }]))
                    },
                    bound: ReportedBound::None(Unbounded::Behind(change)),
                }]
                .as_slice()
            )
        );
        task_wait_through_outage(&mut d, &clock, name, &wait_report(&report, LANDING).unwrap()[0]);
    }
    let turn = Reported {
        since,
        kind: WaitKind::Turn,
        object: WaitObject::Task(HOLDER),
        bound: ReportedBound::None(Unbounded::Behind(HOLDER)),
    };
    row.waiting = Some(Awaited::Turn);
    let report = report_row(&mut d, &clock, &row);
    assert_eq!(wait_report(&report, LANDING), Some([turn.clone()].as_slice()));
    task_wait_through_outage(&mut d, &clock, LandingWaitFor::Turn, &turn);
    row.waiting = Some(Awaited::Prepare);
    assert_eq!(wait_report(&report_row(&mut d, &clock, &row), LANDING), Some([].as_slice()));
    row.waiting = Some(Awaited::Turn);
    assert_eq!(wait_report(&report_row(&mut d, &clock, &row), LANDING), Some([turn].as_slice()));
    row.landing.phase = Phase::Held { was: Box::new(row.landing.phase), why: policy::Hold::Read };
    assert_eq!(wait_report(&report_row(&mut d, &clock, &row), LANDING), Some([].as_slice()));
    row.waiting = Some(Awaited::Release);
    assert_eq!(wait_report(&report_row(&mut d, &clock, &row), LANDING), None);
    assert_panel_wait(&d, &clock, LANDING, LandingWaitFor::Release, None);
}

fn report_row(d: &mut Domain, clock: &Env<Limits>, row: &LandingRow) -> Box<[Request]> {
    let mut out = Queue::uncapped();
    landing::save(d, clock, row.clone(), &mut out);
    crate::room::finish_step(d, clock, &mut out);
    collected(out)
}

#[test]
fn a_gate_report_tracks_its_runner_wait_then_its_running_deadline() {
    use jig_domain_core_vocabulary::waits::AtBound;
    use skein_forge::api::RunState;
    use temper_client_protocol_wire::waits::{LANDING_RUN, THING_GATE, THING_RUN};
    const OUTAGE: Duration = Duration::from_secs(4);
    let (mut d, _, mut run) = clocked_gate();
    let mut clock = env();
    let since = clock.wall;
    let object = WaitObject::Procedure {
        step: LANDING_RUN,
        things: List::from_boxed(Box::new([
            Thing { what: THING_GATE, number: 0, owner: None },
            Thing { what: THING_RUN, number: run.number, owner: None },
        ])),
    };
    let wait = |since, at| Reported {
        kind: WaitKind::Step,
        object: object.clone(),
        since,
        bound: ReportedBound::At { at, then: AtBound::Hold },
    };
    let runner_at = advanced_wall(since, clock.limits.change_policy.runner_wait);
    let (_, report) = poll_clocked_gate_with_report(&mut d, &clock, &run);
    assert_eq!(report.as_deref(), Some([wait(since, runner_at)].as_slice()));
    assert_panel_wait(&d, &clock, LANDING, LandingWaitFor::Run, Some(&report.unwrap()[0]));
    clock = outbox_room::later(&clock, Duration::from_secs(2));
    let (_, report) = poll_clocked_gate_with_report(&mut d, &clock, &run);
    assert_eq!(report, None, "another waiting reading moves neither since nor the runner deadline");
    run.state = RunState::Running;
    let running_at = advanced_wall(clock.wall, Duration::from_nanos(5_000_000_001));
    let (_, report) = poll_clocked_gate_with_report(&mut d, &clock, &run);
    assert_eq!(report.as_deref(), Some([wait(clock.wall, running_at)].as_slice()));
    assert_panel_wait(&d, &clock, LANDING, LandingWaitFor::Run, Some(&report.unwrap()[0]));
    let since = clock.wall;
    clock = outbox_room::later(&clock, Duration::from_secs(1));
    let behind =
        step_wait(LANDING_RUN, clock.wall, ReportedBound::None(Unbounded::Outage), &[wait_thing(THING_FORGE, 1)]);
    let out = connection(&mut d, &clock, false);
    assert_eq!(wait_report(&out, LANDING), Some([behind.clone()].as_slice()));
    assert_panel_wait(&d, &clock, LANDING, LandingWaitFor::Run, Some(&behind));
    // This span extends the running bound even before another run reading arrives.
    clock = outbox_room::later(&clock, OUTAGE);
    let out = connection(&mut d, &clock, true);
    assert_eq!(wait_report(&out, LANDING), Some([wait(since, advanced_wall(running_at, OUTAGE))].as_slice()));
}

#[test]
fn a_gate_holds_at_its_reported_bound_before_its_poll() {
    use jig_domain_core_vocabulary::waits::AtBound;
    use skein_forge::api::RunState;
    // The clocked gate's five-second running bound is strict.
    const TIMEOUT: Duration = Duration::from_secs(5);
    const TICK: Duration = Duration::from_nanos(1);
    const POLL: Duration = Duration::from_secs(10);
    let (mut d, _, mut run) = clocked_gate();
    let mut clock = env();
    clock.limits.client.poll = POLL;
    run.state = RunState::Running;
    let (decision, report) = poll_clocked_gate_with_report(&mut d, &clock, &run);
    let policy::Decision::Wait { until, .. } = decision else { panic!("running gate: {decision:?}") };
    let deadline = advanced_wall(clock.wall, TIMEOUT.saturating_add(TICK));
    let report = report.expect("gate wait report");
    let wake = Request::WakeProcedure { task: LANDING };
    d.offered_change(fixtures::CHANGE);
    d.wait_landing(&clock, LANDING, until);

    assert_eq!(until, Some(advanced_wall(clock.wall, POLL)));
    assert_eq!(report[0].bound, ReportedBound::At { at: deadline, then: AtBound::Hold });
    assert_eq!(d.next_wall_deadline(), Some(deadline));
    assert!(!collected(fixtures::advance(&mut d, &mut clock, TIMEOUT)).contains(&wake));
    assert!(collected(fixtures::advance(&mut d, &mut clock, TICK)).contains(&wake));
    let (held, report) = poll_clocked_gate_with_report(&mut d, &clock, &run);
    assert_eq!(held, policy::Decision::Hold(policy::Hold::Timeout { member: 0, gate: 0, run: run.number }));
    let (held_at, _) = d.landing_advance(LANDING).expect("the hold advanced the landing");
    assert_eq!(held_at, deadline);
    assert_eq!(report.as_deref(), Some([].as_slice()));
    assert_eq!(d.landing_hold_words(LANDING).unwrap().as_ref(), b"gate gate of org/repo: run 8 running past its bound");
}

#[test]
fn the_timeout_reads_start_at_the_run_bound_and_hold_if_the_run_read_stalls() {
    use jig_domain_core_vocabulary::waits::AtBound;
    use skein_forge::api::{Op, Read, RunState};
    use temper_client_protocol_wire::waits::{LANDING_READ_RUN, THING_RUN};
    const STALL: Duration = Duration::from_secs(2);
    let (mut d, _, mut run) = clocked_gate();
    let mut clock = env();
    clock.limits.change_policy.stall = STALL;
    run.state = RunState::Running;
    let (decision, report) = poll_clocked_gate_with_report(&mut d, &clock, &run);
    let policy::Decision::Wait { until, .. } = decision else { panic!("running gate") };
    let ReportedBound::At { at, then: AtBound::Hold } = report.unwrap()[0].bound else {
        panic!("run wait has a timeout")
    };
    d.offered_change(fixtures::CHANGE);
    d.wait_landing(&clock, LANDING, until);
    let span = Duration::from_nanos(at.as_nanos() - clock.wall.as_nanos());
    let out = fixtures::advance(&mut d, &mut clock, span);
    assert!(collected(out).contains(&Request::WakeProcedure { task: LANDING }));
    d.offered_landing(LANDING);
    let offered = collected(offer_clocked_gate(&mut d, &clock));
    assert_eq!(fixtures::next_at(&mut d, &clock).1, Op::Read(Read::Run { run: run.id }));
    let report = owned_wait_report(&offered, LANDING).expect("confirmation replaces the run wait");
    assert_eq!(report[0].since, at);
    assert_eq!(report[0].bound, ReportedBound::At { at: advanced_wall(at, STALL), then: AtBound::Hold });
    let WaitObject::Procedure { step, things } = &report[0].object else { panic!("confirmation step") };
    assert_eq!(*step, LANDING_READ_RUN);
    assert_eq!(things.as_slice(), &[Thing { what: THING_RUN, number: run.number, owner: None }]);
    assert_eq!(d.landing(LANDING).unwrap().landing.phase, policy::Phase::Proving);

    let mut out = fixtures::advance(&mut d, &mut clock, STALL);
    judge_ready(&mut d, &clock, &mut out);
    assert!(collected(out).contains(&Request::LandingDecision {
        task: LANDING,
        decision: policy::Decision::Hold(policy::Hold::Read),
        entry: None,
        evidence: None,
        head_trailers: Box::new([]),
    }));
    assert!(d.landing_hold_words(LANDING).unwrap().starts_with(b"read: run for run 8: no answer"));
}

#[test]
fn a_run_found_complete_by_the_timeout_read_takes_its_verdict() {
    use jig_domain_core_vocabulary::waits::AtBound;
    use skein_forge::api::{Answer, Conclusion, Op, Read, RunState};
    let (mut d, key, mut run) = clocked_gate();
    let mut clock = env();
    run.state = RunState::Running;
    let (_, report) = poll_clocked_gate_with_report(&mut d, &clock, &run);
    let ReportedBound::At { at, then: AtBound::Hold } = report.unwrap()[0].bound else {
        panic!("run wait has a timeout")
    };
    let span = Duration::from_nanos(at.as_nanos() - clock.wall.as_nanos());
    fixtures::advance(&mut d, &mut clock, span);
    offer_clocked_gate(&mut d, &clock);
    let (call, op) = fixtures::next_at(&mut d, &clock);
    assert_eq!(op, Op::Read(Read::Run { run: run.id }));
    let last_poll = run.clone();
    run.state = RunState::Completed;
    run.conclusion = Some(Conclusion::Success);
    fixtures::answer_at(&mut d, &clock, call, Ok(Answer::Run(run)));
    let (decision, _) = finish_clocked_gate(&mut d, &clock, &last_poll);
    assert!(!matches!(decision, policy::Decision::Hold(_)), "fresh green beats the timeout: {decision:?}");
    assert!(d.receipt(&key).expect("the completed run has a receipt").passed);
}

fn connection(d: &mut Domain, clock: &Env<Limits>, connected: bool) -> Box<[Request]> {
    let state = if connected {
        Connection::Connected { id: 7, login: b"bot".as_slice().into() }
    } else {
        Connection::NotConnected
    };
    let mut out = Queue::uncapped();
    step(d, clock, Event::Connection { forge: REPO.forge, state }, &mut out);
    collected(out)
}

fn task_wait_through_outage(d: &mut Domain, clock: &Env<Limits>, name: LandingWaitFor, wait: &Reported) {
    assert_panel_wait(d, clock, LANDING, name, Some(wait));
    let later = outbox_room::later(clock, Duration::from_secs(1));
    for connected in [false, true] {
        let out = connection(d, &later, connected);
        assert_eq!(wait_report(&out, LANDING), None, "the record stays published");
        assert_panel_wait(d, &later, LANDING, name, Some(wait));
    }
}

#[test]
fn another_landings_receipt_keeps_its_task_wait_through_an_outage() {
    let (mut d, key, run) = clocked_gate();
    let clock = env();
    poll_clocked_gate_with_report(&mut d, &clock, &run);
    d.landing.flights.get_mut(&key).unwrap().task = HOLDER;
    let mut row = d.landing(LANDING).unwrap().clone();
    row.waiting = Some(policy::Awaited::Receipt { member: 0, gate: 0 });
    let (since, _) = d.landing_advance(LANDING).unwrap();
    let wait = step_wait(
        LANDING_RECEIPT,
        since,
        ReportedBound::None(Unbounded::Behind(HOLDER)),
        &[wait_thing(THING_TASK, HOLDER)],
    );
    let out = report_row(&mut d, &clock, &row);
    assert_eq!(wait_report(&out, LANDING), Some([wait.clone()].as_slice()));
    task_wait_through_outage(&mut d, &clock, LandingWaitFor::Receipt, &wait);
}
