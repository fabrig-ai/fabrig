use jig_domain_tasks::{self as tasks, Active, Cancel, End, Event, Key, Party, Phase, Refusal, Stored, TaskResult};
use jig_tasks_world::{LIMITS, Reply, World, task};
use skein_lib::Wall;

const BEFORE_CLAIM_ACCOUNT: u32 = 71;
const DURABLE_CLAIM_ACCOUNT: u32 = 72;

fn writer_with_hold(writer: u64, holder: u64) -> (World, jig_domain_tasks::Name) {
    use jig_domain_tasks::{Funder, HoldKind, Holding, Name, ResourceKind, Taken};
    let mut w = World::new(51, LIMITS);
    w.configure_holds(1, vec![ResourceKind { kind: 1, hold: HoldKind::Exclusive { taken: Taken::Waits } }]);
    let resource = Name { connector: 1, path: Box::new([b"held".as_slice().into()]) };
    let held = Holding::Write { resource: resource.clone(), kind: 1, idle_bound: None };
    let mut parent = task(1, &[]);
    parent.holdings = Box::new([held.clone()]);
    parent.numbers.budget = 300;
    parent.authority.budget.spend = 300;
    assert_eq!(w.make(Party::Person(1), vec![parent, task(3, &[])]), Reply::Made(vec![1, 3]));
    if writer == 1 {
        assert_eq!(w.claim_budget_writing(1, 1, 50, Box::new([resource.clone()])), Reply::Done);
    }
    if writer != holder {
        let mut child = task(2, &[]);
        child.funder = Funder::Task(1);
        if holder == 2 {
            child.holdings = Box::new([held]);
        }
        assert_eq!(w.make(Party::Task(1), vec![child]), Reply::Made(vec![2]));
    }
    if writer == 2 {
        assert_eq!(w.claim_budget_writing(2, 1, 50, Box::new([resource.clone()])), Reply::Done);
    }
    (w, resource)
}

#[test]
fn a_cancelled_lost_writer_survives_two_restarts() {
    use jig_domain_tasks::Class;
    // A run can write its own hold, an ancestor's, or one handed to a delegate.
    for (writer, holder) in [(1, 1), (2, 1), (1, 2)] {
        let (mut w, resource) = writer_with_hold(writer, holder);
        let unrelated = w.record(3).clone();
        w.restart();
        assert_eq!(w.runs.get(&writer), Some(&1));
        let reply_to = w.to();
        w.send(Event::Cancel {
            reply_to,
            by: Party::Person(1),
            operation: Cancel { task: writer, reason: b"stop".as_slice().into(), grace: None, message: None },
        });
        w.terminal(writer, End::Failed(Class::Lost));
        // Drive every obligation offered before the connector confirms its read.
        while let Some(task) = w.closing.iter().next().copied() {
            w.settle(task);
        }
        w.restart();
        assert!(w.records.contains_key(&Key::Live(writer)));
        assert!(w.record(holder).holds_taken);
        assert!(w.records.values().any(|row| matches!(row, Stored::Writer(slot)
            if slot.resource == resource && slot.lost)));
        let reply_to = w.to();
        w.send(Event::EffectInFlight { reply_to, task: holder, resource: resource.clone(), entry: 99 });
        assert_eq!(
            w.replies.last_key_value().expect("writer fence reply").1,
            &Reply::Refused(tasks::Problem::new(Some(holder), Refusal::HoldTaken))
        );
        w.send(Event::ReadAfresh { resource });
        assert!(!w.records.values().any(|row| matches!(row, Stored::Writer(_))));
        while let Some(task) = w.closing.iter().next().copied() {
            w.settle(task);
        }
        assert!(!w.records.contains_key(&Key::Live(writer)));
        assert!(w.records.contains_key(&Key::Ended(writer)));
        w.restart();
        assert_eq!(w.record(3), &unrelated);
        assert!(!w.records.values().any(|row| matches!(row, Stored::Writer(_))));
    }
}

#[test]
fn make_and_claim_have_independent_before_and_after_durable_cuts() {
    let mut w = World::new(20, LIMITS);
    let reply_to = w.to();
    w.stage(Event::Make {
        reads_project: false,
        maker: None,
        places: Box::new([]),
        reply_to,
        creator: Party::Person(1),
        batch: Box::new([task(1, &[])]),
    });
    assert_eq!(w.live(), 0);
    assert!(w.activations.is_empty());
    w.restart();
    assert_eq!(w.live(), 0);
    let reply_to = w.to();
    w.stage(Event::Make {
        reads_project: false,
        maker: None,
        places: Box::new([]),
        reply_to,
        creator: Party::Person(1),
        batch: Box::new([task(2, &[])]),
    });
    w.durable();
    assert!(w.activations.is_empty());
    w.restart();
    assert!(w.activations.contains(&2));
    let reply_to = w.to();
    w.send(Event::Prepare { reply_to, task: 2 });
    let reply_to = w.to();
    w.stage(Event::Claim {
        sources: None,
        fresh: None,
        session_end: None,
        offered: jig_domain_tasks::Reasons::ALL,
        reasons: jig_domain_tasks::Reasons::FIRST,
        account: Some(BEFORE_CLAIM_ACCOUNT),
        reply_to,
        task: 2,
        attempt: 10,
        resumed: false,
        budget: 100,
        writes: Box::new([]),
    });
    assert!(w.runs.is_empty());
    w.restart();
    assert_eq!(w.record(2).attempt, 0);
    assert_eq!(w.record(2).kept_account(), None);
    assert!(w.activations.contains(&2));
    let reply_to = w.to();
    w.send(Event::Prepare { reply_to, task: 2 });
    let reply_to = w.to();
    w.stage(Event::Claim {
        sources: None,
        fresh: None,
        session_end: None,
        offered: jig_domain_tasks::Reasons::ALL,
        reasons: jig_domain_tasks::Reasons::FIRST,
        account: Some(DURABLE_CLAIM_ACCOUNT),
        reply_to,
        task: 2,
        attempt: 11,
        resumed: false,
        budget: 100,
        writes: Box::new([]),
    });
    w.durable();
    assert!(w.runs.is_empty());
    w.restart();
    assert_eq!(w.runs.get(&2), Some(&11));
    assert_eq!(w.record(2).kept_account(), Some(DURABLE_CLAIM_ACCOUNT));
    assert_eq!(w.record(2).phase, Phase::Active(Active::Claimed { attempt: 11 }));
    w.finish(2);
    w.settle(2);
}

#[test]
fn stale_claims_and_replayed_terminal_are_and_do_not_mutate() {
    let mut w = World::new(22, LIMITS);
    w.make(Party::Person(1), vec![task(1, &[])]);
    w.claim(1, 4);
    let reply_to = w.to();
    w.send(Event::Claim {
        sources: None,
        fresh: None,
        session_end: None,
        offered: jig_domain_tasks::Reasons::ALL,
        reasons: jig_domain_tasks::Reasons::FIRST,
        account: None,
        reply_to,
        task: 1,
        attempt: 4,
        resumed: false,
        budget: 100,
        writes: Box::new([]),
    });
    assert!(
        matches!(w.replies.last_key_value().expect("reply").1, Reply::Refused(problem) if problem.why == Refusal::Attempt)
    );
    w.terminal(1, End::Refused);
    let record = w.record(1).clone();
    let reply_to = w.to();
    w.send(Event::Activation {
        reads_project: false,
        saved: None,
        reply_to,
        task: 1,
        attempt: 4,
        end: End::Failed(jig_domain_tasks::Class::Lost),
        cause: jig_domain_tasks::Cause::Unpriced,
        stopped: jig_domain_tasks::RunStop::empty(),
    });
    assert_eq!(w.record(1), &record);
    assert!(matches!(
        w.replies.last_key_value().expect("reply").1,
        Reply::Acknowledged(jig_domain_tasks::Accepted::Already)
    ));
}

#[test]
fn a_crash_before_finished_decision_resumes_current_attempt() {
    let mut w = World::new(24, LIMITS);
    w.make(Party::Person(1), vec![task(1, &[])]);
    w.claim_task(1);
    let started = w.record(1).run_since();
    assert!(started.is_some());
    let reply_to = w.to();
    w.stage(Event::Activation {
        reads_project: false,
        saved: None,
        reply_to,
        task: 1,
        attempt: 1,
        end: End::Finished {
            result: TaskResult::Report { raised: Box::new([]), words: Box::new([1]) },
            cancel_delegates: false,
        },
        cause: jig_domain_tasks::Cause::Unpriced,
        stopped: jig_domain_tasks::RunStop::empty(),
    });
    assert!(w.results.is_empty());
    assert!(w.closing.is_empty());
    w.restart();
    assert_eq!(w.runs.get(&1), Some(&1));
    assert_eq!(w.record(1).run_since(), started);
    w.finish(1);
    w.settle(1);
}

#[test]
fn terminal_and_settlement_each_have_a_durable_cut_before_delivery() {
    let mut w = World::new(26, LIMITS);
    w.make(Party::Person(1), vec![task(1, &[])]);
    w.claim_task(1);
    let reply_to = w.to();
    w.stage(Event::Activation {
        reads_project: false,
        saved: None,
        reply_to,
        task: 1,
        attempt: 1,
        end: End::Finished {
            result: TaskResult::Report { raised: Box::new([]), words: Box::new([1]) },
            cancel_delegates: false,
        },
        cause: jig_domain_tasks::Cause::Unpriced,
        stopped: jig_domain_tasks::RunStop::empty(),
    });
    w.durable();
    assert!(w.closing.is_empty());
    assert!(w.results.is_empty());
    w.restart();
    assert!(w.closing.contains(&1));
    assert!(!w.runs.contains_key(&1));
    w.stage(Event::EffectsSettled { task: 1 });
    w.durable();
    assert!(w.results.is_empty());
    w.restart();
    w.observe(jig_tasks_world::referee::Seen::Settled { task: 1 });
    w.stage(Event::Settled { task: 1 });
    w.durable();
    assert_eq!(w.results.len(), 1);
    assert!(!w.records.contains_key(&Key::Live(1)));
    w.restart();
    assert_eq!(w.results.len(), 1);
    assert!(w.closing.is_empty());
}

#[test]
fn wall_correction_does_not_move_a_live_backoff_but_restore_reprojects_it() {
    use skein_lib::{Duration, Wall};
    let mut w = World::new(28, LIMITS);
    w.make(Party::Person(1), vec![task(1, &[])]);
    w.claim_task(1);
    w.terminal(1, End::Refused);
    w.env.wall = Wall::from_nanos(Duration::from_secs(100).as_nanos());
    w.advance();
    assert!(w.activations.contains(&1));
    w.claim(1, 2);
    w.terminal(1, End::Refused);
    w.env.wall = Wall::from_nanos(Duration::from_secs(200).as_nanos());
    w.restart();
    w.advance();
    assert!(w.activations.contains(&1));
}

#[test]
fn delegate_cancel_cut_after_durability_stops_adopted_runs_then_closes_deepest() {
    let mut w = World::new(27, LIMITS);
    w.make(Party::Person(1), vec![task(1, &[])]);
    w.claim_task(1);
    w.make(Party::Task(1), vec![task(2, &[])]);
    w.claim_task(2);
    w.make(Party::Task(2), vec![task(3, &[])]);
    w.claim_task(3);
    w.observe(jig_tasks_world::referee::Seen::Cancelled { task: 2 });
    let reply_to = w.to();
    w.stage(Event::Activation {
        reads_project: false,
        saved: None,
        reply_to,
        task: 1,
        attempt: 1,
        end: End::Finished {
            result: TaskResult::Report { raised: Box::new([]), words: Box::new([1]) },
            cancel_delegates: true,
        },
        cause: jig_domain_tasks::Cause::Unpriced,
        stopped: jig_domain_tasks::RunStop::empty(),
    });
    w.durable();
    assert!(w.stops.is_empty());
    w.restart();
    assert_eq!(w.stops.len(), 2);
    w.complete_cancel();
    assert_eq!(w.results.len(), 3);
}

#[test]
fn dependency_progress_survives_restore_without_loading_retained_ends() {
    let mut w = World::new(29, LIMITS);
    w.make(Party::Person(1), vec![task(1, &[]), task(2, &[]), task(3, &[1, 2])]);
    w.finish_task(1);
    assert_eq!(w.record(3).waiting_on.as_ref(), [2]);
    let before = w.records.clone();
    w.restart();
    assert_eq!(w.records, before);
    assert!(!w.activations.contains(&3));
    w.finish_task(2);
    assert!(w.record(3).waiting_on.is_empty());
    w.restart();
    w.finish_task(3);
    assert_eq!(w.results.len(), 3);
}

#[test]
fn waiting_restore_keeps_saved_recipient_entry_and_time_without_routing() {
    use jig_domain_tasks::{Escalation, EscalationHolder, Hold, MessageKind, Request, Was, fire, step};
    use skein_lib::Queue;
    let mut source = World::new(37, LIMITS);
    source.make(Party::Person(1), vec![task(1, &[]), task(2, &[])]);
    let since = Wall::from_nanos(7);
    let entry = 41;
    let states = [
        Escalation::Waiting { revision: 4, holder: EscalationHolder::Task(2), entry, since, holding: None },
        Escalation::Waiting { revision: 4, holder: EscalationHolder::Person(1), entry, since, holding: None },
        Escalation::Waiting {
            revision: 4,
            holder: EscalationHolder::Role { project: 1, role: 0 },
            entry,
            since,
            holding: None,
        },
        Escalation::Rejected {
            revision: 4,
            by: jig_domain_tasks::EscalationDecider::Person(1),
            reason: b"no".as_slice().into(),
        },
    ];
    for state in states {
        for elapsed in [false, true] {
            let mut env = source.env.with(LIMITS);
            env.wall =
                Wall::from_nanos(since.as_nanos() + if elapsed { LIMITS.escalation_stall.as_nanos() + 1 } else { 1 });
            let mut domain = jig_tasks_world::domain(&LIMITS, 37);
            let mut out = Queue::uncapped();
            for record in source.records.values().filter(|row| row.key().live()) {
                let mut record = record.clone();
                if let Stored::Live(task) = &mut record {
                    if task.number == 1 {
                        task.phase = Phase::Held { was: Was::Active(Active::Due), why: Hold::Deadline, source: None };
                        task.revisions.hold = 4;
                        task.escalation = state.clone();
                    } else {
                        task.phase = Phase::Active(Active::Idle);
                        task.run_mut().expect("hosted fixture").offered = jig_domain_tasks::Reasons::FIRST;
                    }
                }
                step(&mut domain, &env, Event::Restore { record }, &mut out);
            }
            assert!(out.is_empty());
            step(&mut domain, &env, Event::Check, &mut out);
            assert!(domain.checked());
            step(&mut domain, &env, Event::Restored, &mut out);
            let requests = std::iter::from_fn(|| out.pop()).collect::<Vec<_>>();
            assert!(
                !requests.iter().any(|row| matches!(
                    row,
                    Request::EscalationNeeded { .. }
                        | Request::EscalationStalled { .. }
                        | Request::RestoreRefused { .. }
                )),
                "restart routes nothing: {requests:?}"
            );
            assert_eq!(domain.task(1).expect("restored held task").escalation, state);
            if matches!(state, Escalation::Waiting { holder: EscalationHolder::Task(2), .. }) {
                let context = requests
                    .iter()
                    .find_map(|request| {
                        if let Request::Activate { context } = request {
                            (context.task == 2).then_some(context)
                        } else {
                            None
                        }
                    })
                    .expect("saved task holder wakes");
                let word = context
                    .inbox
                    .iter()
                    .find(|word| matches!(word.kind, MessageKind::Escalation { task: 1, revision: 4 }))
                    .expect("original virtual escalation");
                assert_eq!(word.number, entry);
                assert_eq!(word.at, since);
                assert_eq!(domain.run_message(2), Some(entry));
            }
            if let Escalation::Waiting { holder: EscalationHolder::Role { .. }, .. } = state {
                assert_eq!(domain.next_deadline(), None, "a final role never arms a stall");
            }
            fire(&mut domain, &env, &mut out);
            let stalled = std::iter::from_fn(|| out.pop())
                .filter(|row| matches!(row, Request::EscalationStalled { task: 1, revision: 4, .. }))
                .count();
            let timed = matches!(
                state,
                Escalation::Waiting { holder: EscalationHolder::Task(_) | EscalationHolder::Person(_), .. }
            );
            assert_eq!(stalled, usize::from(elapsed && timed));
            assert_eq!(domain.task(1).expect("held after timer").escalation, state);
            if elapsed && let Escalation::Waiting { holder: EscalationHolder::Role { .. }, .. } = state {
                decide_overdue_escalation(&mut domain, &env, &mut out);
            }
        }
    }
}

fn decide_overdue_escalation(
    domain: &mut tasks::Domain,
    env: &skein_lib::Env<tasks::Limits>,
    out: &mut skein_lib::Queue<tasks::Request>,
) {
    let reply_to = skein_lib::ReplyTo::new(skein_lib::Token::new(1));
    let by = tasks::EscalationDecider::Person(1);
    let reason = b"keep this held".as_slice().into();
    tasks::step(
        domain,
        env,
        Event::DecideEscalation {
            reply_to,
            task: 1,
            revision: 4,
            by,
            entry: None,
            decision: tasks::EscalationDecision::Reject { reason },
        },
        out,
    );
    assert!(
        std::iter::from_fn(|| out.pop()).any(|r| matches!(
            r,
            tasks::Request::EscalationDecided { outcome: tasks::EscalationOutcome::Rejected, .. }
        ))
    );
    let escalation = &domain.task(1).expect("rejected escalation remains held").escalation;
    assert!(matches!(escalation, tasks::Escalation::Rejected { by: winner, .. } if *winner == by));
}

fn load(
    rows: Vec<Stored>,
    env: &skein_lib::Env<jig_domain_tasks::Limits>,
) -> (jig_domain_tasks::Domain, skein_lib::Queue<tasks::Request>) {
    let mut domain = jig_tasks_world::domain(&env.limits, 38);
    let mut out = skein_lib::Queue::uncapped();
    for record in rows.into_iter().filter(|row| row.key().live()) {
        jig_domain_tasks::step(&mut domain, env, Event::Restore { record }, &mut out);
    }
    (domain, out)
}

fn load_and_link(rows: Vec<Stored>, env: &skein_lib::Env<jig_domain_tasks::Limits>) -> jig_domain_tasks::Domain {
    let (mut domain, mut out) = load(rows, env);
    jig_domain_tasks::step(&mut domain, env, Event::Check, &mut out);
    assert!(out.is_empty(), "loading and linking must not act: {out:?}");
    assert!(domain.checked());
    domain
}

fn refuses_link(source: &World, key: Key, target: Key) {
    refuses_rows(source.records.values().cloned().collect(), &source.env, key, target);
}

fn refuses_rows(rows: Vec<Stored>, env: &skein_lib::Env<tasks::Limits>, key: Key, target: Key) {
    let (mut domain, mut out) = load(rows, env);
    jig_domain_tasks::step(&mut domain, env, Event::Check, &mut out);
    let expected = tasks::RestoreFailure { key, cause: tasks::RestoreCause::Link { target } };
    assert_eq!(domain.restore_failure(), Some(expected));
    assert!(matches!(out.pop(), Some(tasks::Request::RestoreRefused { problem }) if problem.why == Refusal::Restore));
    assert!(out.is_empty(), "a refused link emits no writes or lifecycle work");
    assert!(!domain.checked());
}

#[test]
fn missing_root_refuses_with_record_and_target_after_load() {
    let mut source = World::new(38, LIMITS);
    source.make(Party::Person(1), vec![task(1, &[])]);
    if let Some(Stored::Live(row)) = source.records.get_mut(&Key::Live(1)) {
        row.root = 99;
    }
    refuses_link(&source, Key::Live(1), Key::Live(99));
}

#[test]
fn missing_waiting_dependency_refuses_with_record_and_target_after_load() {
    let mut source = World::new(39, LIMITS);
    source.make(Party::Person(1), vec![task(1, &[]), task(2, &[1])]);
    source.records.remove(&Key::Live(1));
    refuses_link(&source, Key::Live(2), Key::Live(1));
}

#[test]
fn missing_ended_stub_refuses_with_record_and_target_after_load() {
    let mut source = World::new(40, LIMITS);
    source.make(Party::Person(1), vec![task(1, &[])]);
    source.make(Party::Task(1), vec![task(2, &[]), task(3, &[])]);
    let reply_to = source.to();
    source.send(Event::Introduce { reply_to, by: 1, left: 2, right: 3 });
    source.finish_task(2);
    assert!(source.record(3).references.contains(&2));
    assert!(source.records.remove(&Key::Stub(2)).is_some());
    refuses_link(&source, Key::Live(3), Key::Stub(2));
}

#[test]
fn missing_funder_refuses_with_record_and_target_after_load() {
    let mut source = World::new(41, LIMITS);
    source.make(Party::Person(1), vec![task(1, &[])]);
    source.records.remove(&Key::Ledger(jig_domain_tasks::Funder::Period { project: 1, period: 0 }));
    refuses_link(&source, Key::Live(1), Key::Ledger(tasks::Funder::Period { project: 1, period: 0 }));
}

#[test]
fn restore_fits_payload_and_collection_bounds_and_keeps_failure_sticky() {
    struct Case {
        name: &'static str,
        apply: fn(&mut jig_domain_tasks::TaskRecord),
        cause: RestoreCause,
    }
    use jig_domain_tasks::{Request, RestoreBound, RestoreCause, RestoreFailure, step};
    let mut source = World::new(42, LIMITS);
    source.make(Party::Person(1), vec![task(1, &[])]);
    let cases = [
        Case {
            name: "unfinished dependencies",
            cause: RestoreCause::Bound {
                which: RestoreBound::Dependencies,
                held: u64::from(LIMITS.dependencies) + 1,
                limit: u64::from(LIMITS.dependencies),
            },
            apply: |row| {
                row.waiting_on = vec![1; skein_lib::length::usize_of(LIMITS.dependencies + 1)].into_boxed_slice();
            },
        },
        Case {
            name: "spec bytes",
            cause: RestoreCause::Bound {
                which: RestoreBound::SpecBytes,
                held: u64::from(LIMITS.spec_bytes) + 1,
                limit: u64::from(LIMITS.spec_bytes),
            },
            apply: |row| {
                row.spec.words = vec![b'x'; skein_lib::length::usize_of(LIMITS.spec_bytes + 1)].into_boxed_slice();
            },
        },
        Case {
            name: "escalation reason",
            cause: RestoreCause::Bound {
                which: RestoreBound::ResultBytes,
                held: u64::from(LIMITS.result_bytes) + 1,
                limit: u64::from(LIMITS.result_bytes),
            },
            apply: |row| {
                row.escalation = jig_domain_tasks::Escalation::Rejected {
                    revision: 1,
                    by: jig_domain_tasks::EscalationDecider::Person(1),
                    reason: vec![b'x'; skein_lib::length::usize_of(LIMITS.result_bytes + 1)].into_boxed_slice(),
                }
            },
        },
        Case {
            name: "report allowance",
            cause: RestoreCause::Bound {
                which: RestoreBound::ResultBytes,
                held: u64::from(LIMITS.result_bytes) + 1,
                limit: u64::from(LIMITS.result_bytes),
            },
            apply: |row| {
                row.contract = jig_domain_tasks::Contract::Report { words: LIMITS.result_bytes + 1 };
            },
        },
        Case {
            name: "accounting overflow",
            cause: RestoreCause::Accounting,
            apply: |row| {
                row.numbers =
                    jig_domain_tasks::Numbers { budget: u64::MAX, spent: u64::MAX, spent_below: 1, reserved: 0 }
            },
        },
    ];
    for case in cases {
        let mut row = source.record(1).clone();
        (case.apply)(&mut row);
        let mut domain = jig_tasks_world::domain(&LIMITS, 42);
        let mut out = skein_lib::Queue::uncapped();
        step(&mut domain, &source.env, Event::Restore { record: Stored::Live(Box::new(row)) }, &mut out);
        assert!(matches!(out.pop(), Some(Request::RestoreRefused { .. })));
        assert!(out.is_empty());
        let expected = Some(RestoreFailure { key: Key::Live(1), cause: case.cause });
        assert_eq!(domain.restore_failure(), expected, "{}", case.name);
        step(&mut domain, &source.env, Event::Check, &mut out);
        step(&mut domain, &source.env, Event::Restored, &mut out);
        assert!(!domain.checked());
        assert_eq!(domain.restore_failure(), expected, "{}", case.name);
        assert!(out.is_empty());
    }
}

#[test]
fn restore_does_not_rejudge_shape_phase_authorization_or_funding_conservation() {
    struct Case {
        name: &'static str,
        apply: fn(&mut jig_domain_tasks::TaskRecord),
    }
    use jig_domain_tasks::{Escalation, EscalationHolder, Funder, Hold, Was};
    let mut source = World::new(43, LIMITS);
    source.make(Party::Person(1), vec![task(1, &[]), task(2, &[])]);
    let cases = [
        Case {
            name: "activity before creation",
            apply: |row| {
                row.created_at = Wall::from_nanos(1);
                row.last_activity = Wall::EPOCH;
            },
        },
        Case {
            name: "run observation",
            apply: |row| {
                row.run_mut().expect("hosted fixture").run_since = Some(Wall::EPOCH);
            },
        },
        Case {
            name: "backoff without notice",
            apply: |row| {
                row.phase = Phase::Active(Active::BackingOff { until: Wall::EPOCH });
            },
        },
        Case {
            name: "attempt disagreement",
            apply: |row| {
                row.phase = Phase::Active(Active::Running { attempt: 99 });
                row.run_mut().expect("hosted fixture").open_attempt = Some(jig_domain_tasks::OpenAttempt {
                    sources: None,
                    guide_limit: 0,
                    attempt: 99,
                    claimed: None,
                    started: None,
                    from: 0,
                    end: None,
                });
                row.attempt = 1;
            },
        },
        Case {
            name: "routing escalation",
            apply: |row| {
                row.escalation = Escalation::Routing { revision: 1 };
            },
        },
        Case {
            name: "unadmitted person holder",
            apply: |row| {
                row.escalation = Escalation::Waiting {
                    revision: 0,
                    holder: EscalationHolder::Person(2),
                    entry: 0,
                    since: Wall::EPOCH,
                    holding: None,
                }
            },
        },
        Case {
            name: "held without escalation revision",
            apply: |row| {
                row.phase = Phase::Held { was: Was::Active(Active::Due), why: Hold::Deadline, source: None };
            },
        },
        Case {
            name: "unrelated task funder",
            apply: |row| {
                row.funder = Funder::Task(2);
            },
        },
        Case {
            name: "reservation imbalance",
            apply: |row| {
                row.numbers.reserved = 1;
            },
        },
    ];
    for case in cases {
        let mut rows = source.records.values().cloned().collect::<Vec<_>>();
        for record in &mut rows {
            if let Stored::Live(row) = record
                && row.number == 1
            {
                (case.apply)(row);
            }
        }
        let expected = rows
            .iter()
            .find_map(|row| if let Stored::Live(row) = row { (row.number == 1).then(|| *row.clone()) } else { None })
            .expect("changed live row");
        let restored = load_and_link(rows, &source.env);
        assert_eq!(restored.task(1), Some(&expected), "{}", case.name);
    }
}

#[test]
fn live_writer_refuses_invalid_open_flags_and_funding_before_committing() {
    let mut source = World::new(44, LIMITS);
    for executor in [
        jig_domain_tasks::Executor::Person(jig_domain_tasks::PersonAddress::Person(1)),
        jig_domain_tasks::Executor::Procedure { connector: 1, code: 1 },
    ] {
        let mut member = task(1, &[]);
        member.executor = executor;
        member.flags.conversation = true;
        member.flags.ended_by = jig_domain_tasks::EndedBy::Requester;
        assert!(matches!(source.make(Party::Person(1), vec![member]), Reply::Refused(_)));
        assert_eq!(source.live(), 0);
    }
    source.make(Party::Person(1), vec![task(1, &[])]);
    let before = source.records.clone();
    let mut unrelated = task(2, &[]);
    unrelated.funder = jig_domain_tasks::Funder::Task(1);
    assert!(matches!(source.make(Party::Person(1), vec![unrelated]), Reply::Refused(_)));
    assert_eq!(source.records, before);
}

#[test]
fn missing_writer_task_refuses_with_record_and_target_after_load() {
    let mut source = World::new(45, LIMITS);
    source.make(Party::Person(1), vec![task(1, &[])]);
    let mut rows = source.records.values().cloned().collect::<Vec<_>>();
    rows.push(Stored::Writer(jig_domain_tasks::WriterSlot {
        number: 7,
        resource: jig_domain_tasks::Name { connector: 1, path: Box::new([b"r".as_slice().into()]) },
        writer: jig_domain_tasks::Writer::Run { task: 99, attempt: 1 },
        lost: false,
    }));
    refuses_rows(rows, &source.env, Key::Writer(7), Key::Live(99));
}

#[test]
fn missing_hold_owner_refuses_with_record_and_target_after_load() {
    let mut source = World::new(46, LIMITS);
    source.make(Party::Person(1), vec![task(1, &[])]);
    let mut rows = source.records.values().cloned().collect::<Vec<_>>();
    rows.push(Stored::PlacedHold(Box::new(jig_domain_tasks::PlacedHold {
        number: 7,
        project: 1,
        owner: jig_domain_tasks::Owner::Task { task: 99 },
        mode: jig_domain_tasks::Mode::Stop,
        scope: jig_domain_tasks::Scope::Subtree { task: 1 },
        reason: Box::new([]),
        placed_at: 0,
        revision: 1,
        exempt: Box::new([]),
        lifted: false,
    })));
    refuses_rows(rows, &source.env, Key::PlacedHold(7), Key::Live(99));
}

#[test]
fn writer_referee_catches_phase_observations_and_positions_that_restore_does_not_judge() {
    struct Case {
        name: &'static str,
        apply: fn(&mut jig_domain_tasks::TaskRecord),
        expected: &'static str,
    }
    let mut source = World::new(47, LIMITS);
    source.make(Party::Person(1), vec![task(1, &[])]);
    let cases = [
        Case {
            name: "run observation",
            expected: "writer lifecycle observations or positions disagree",
            apply: |row| {
                row.run_mut().expect("hosted fixture").run_since = Some(Wall::EPOCH);
            },
        },
        Case {
            name: "question position",
            expected: "writer lifecycle observations or positions disagree",
            apply: |row| {
                row.question_lines = Box::new([jig_domain_tasks::QuestionLine {
                    message: 0,
                    line: 0,
                    answer: None,
                    resolution: None,
                    holding: None,
                }]);
            },
        },
        Case {
            name: "settled live row",
            expected: "writer kept a settled task live",
            apply: |row| {
                row.phase = Phase::Closing(jig_domain_tasks::Closing {
                    stage: jig_domain_tasks::Stage::Settled,
                    ending: jig_domain_tasks::Ending::Failed { reason: Box::new([]) },
                });
            },
        },
    ];
    for case in cases {
        let mut rows = source.records.clone();
        let Some(Stored::Live(row)) = rows.get_mut(&Key::Live(1)) else { panic!("live fixture") };
        (case.apply)(row);
        let mut judge = jig_tasks_world::accounting_referee::Accounting::default();
        judge.reset(&source.records);
        assert_eq!(judge.committed(&rows, &[]), Err(case.expected), "{}", case.name);
        load_and_link(rows.values().cloned().collect(), &source.env);
    }
}

#[test]
fn lifetime_made_counters_do_not_size_retained_live_containers() {
    let mut source = World::new(48, LIMITS);
    source.make(Party::Person(1), vec![task(1, &[])]);
    let mut rows = source.records.values().cloned().collect::<Vec<_>>();
    for row in &mut rows {
        if let Stored::Live(row) = row {
            row.made = u32::MAX;
        }
        if let Stored::Ledger(row) = row {
            row.made = u32::MAX;
        }
    }
    let restored = load_and_link(rows, &source.env);
    assert_eq!(restored.task(1).expect("linked task").made, u32::MAX);
    assert_eq!(
        restored.funding(jig_domain_tasks::Funder::Period { project: 1, period: 0 }).expect("linked period").made,
        u32::MAX
    );
}

#[test]
fn retained_llm_choices_must_fit_the_configured_executor_models() {
    use jig_domain_tasks::{LlmChoice, ModelEffort, Request, step};
    let mut source = World::new(49, LIMITS);
    source.make(Party::Person(1), vec![task(1, &[])]);
    for main in [
        ModelEffort { model: 0, effort: Some(1), speed: None },
        ModelEffort { model: 3, effort: None, speed: None },
        ModelEffort { model: 0, effort: Some(2), speed: None },
        ModelEffort { model: u8::MAX, effort: None, speed: None },
    ] {
        let mut rows = source.records.values().filter(|row| row.key().live()).cloned().collect::<Vec<_>>();
        for row in &mut rows {
            if let Stored::Live(row) = row {
                row.agent_mut().expect("agent fixture").llm =
                    Some(LlmChoice { later: None, account: None, main: Some(main), subagents: Some(Box::new([])) });
            }
        }
        let mut domain = jig_tasks_world::domain(&LIMITS, 49);
        let mut out = skein_lib::Queue::uncapped();
        for record in rows {
            step(&mut domain, &source.env, Event::Restore { record }, &mut out);
        }
        assert!(out.is_empty());
        step(&mut domain, &source.env, Event::Check, &mut out);
        let fits = main == (ModelEffort { model: 0, effort: Some(1), speed: None });
        assert_eq!(domain.checked(), fits);
        let refusals =
            std::iter::from_fn(|| out.pop()).filter(|row| matches!(row, Request::RestoreRefused { .. })).count();
        assert_eq!(refusals, usize::from(!fits));
        let why = match main {
            ModelEffort { model: 0, effort: Some(1), speed: None } => None,
            ModelEffort { model: 3, .. } => Some(jig_domain_tasks::RestoreLlmWhy::Charter),
            ModelEffort { model: 0, .. } => Some(jig_domain_tasks::RestoreLlmWhy::Effort),
            _ => Some(jig_domain_tasks::RestoreLlmWhy::Unconfigured),
        };
        assert_eq!(
            domain.restore_failure(),
            why.map(|why| jig_domain_tasks::RestoreFailure {
                key: Key::Live(1),
                cause: jig_domain_tasks::RestoreCause::LlmChoice { chosen: main, why },
            })
        );
    }
}

#[test]
fn a_completed_dependency_loaded_for_amendment_restores_without_an_optional_stub() {
    let mut source = World::new(50, LIMITS);
    source.make(Party::Person(1), vec![task(1, &[]), task(2, &[])]);
    source.finish_task(1);
    assert!(!source.records.contains_key(&Key::Stub(1)));
    let Some(Stored::Ended(ended)) = source.records.get(&Key::Ended(1)) else { panic!("ended dependency") };
    let place = jig_domain_tasks::DependencyPlace {
        number: 1,
        project: ended.project,
        requester: ended.requester,
        root: ended.root,
        depth: ended.depth,
        status: jig_domain_tasks::Status::Done,
    };
    let reply_to = source.to();
    let call = reply_to.into_token().raw();
    source.send(Event::Amend {
        reads_project: false,
        operation: tasks::Amend {
            funder: None,
            task: 2,
            message: 1,
            stop_run: false,
            amendment: Box::new(jig_domain_tasks::Amendment {
                wake_mark: None,
                cadence: None,
                name: None,
                tracked: None,
                addressed: None,
                instructions: None,
                release: None,
                spec: None,
                wake: None,
                dependencies: Some(Box::new([1])),
                authority: None,
                llm: None,
                reason: Box::new([]),
            }),
        },
        reply_to: skein_lib::ReplyTo::new(skein_lib::Token::new(call)),
        places: Box::new([place]),
        by: Party::Person(1),
    });
    assert_eq!(source.replies[&call], Reply::Done);
    assert_eq!(source.record(2).dependencies.as_ref(), [1]);
    assert!(source.record(2).waiting_on.is_empty());
    assert!(!source.records.contains_key(&Key::Stub(1)));
    let before = source.record(2).clone();
    source.restart();
    assert_eq!(source.record(2), &before);
}
