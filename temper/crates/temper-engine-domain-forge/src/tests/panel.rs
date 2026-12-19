use super::*;
use jig_domain_people::ApplicationScope;
use temper_client_protocol_wire::v1 as w;
use temper_engine_domain_forge_change as change;

fn panel(d: &Domain) -> Panel {
    d.panel(fixtures::CHANGE, ApplicationScope::Project(5), env().wall, &LIMITS).expect("known change")
}
fn with_row(row: ChangeRow) -> Domain {
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
    d
}
#[test]
fn a_producing_change_before_its_branch_is_pushed_draws_a_whole_panel_with_no_head_or_pull() {
    let mut row = fixtures::opening_row();
    row.change.state = change::State::Producing { requested: true };
    row.change.last_head = None;
    row.pending = None;
    let shown = panel(&with_row(row));
    assert_eq!((shown.task, shown.forge), (fixtures::CHANGE, REPO.forge));
    assert_eq!((shown.owner.as_ref(), shown.name.as_ref()), (b"org".as_slice(), b"repo".as_slice()));
    assert_eq!((shown.branch.as_ref(), shown.landing.as_ref()), (b"temper/51".as_slice(), b"main".as_slice()));
    assert_eq!(shown.step, PanelStep::Producing);
    assert_eq!((shown.head, shown.pull, shown.hold, shown.runs), (None, None, None, None));
    assert_eq!(shown.ci, change::Status::Unknown);
    assert!(shown.gates.is_empty());
    let policy = LIMITS.change_policy;
    assert_eq!(shown.repairs, PanelUsed { used: 0, limit: policy.repairs });
    assert_eq!(shown.resolutions, PanelUsed { used: 0, limit: policy.resolutions });
    assert_eq!(shown.updates, PanelUsed { used: 0, limit: policy.updates });
}
#[test]
fn a_pull_panel_shows_head_checks_without_a_comparison() {
    let mut row = fixtures::opening_row();
    row.pull = Some(17);
    row.change.last_head = Some(fixtures::HEAD);
    row.checks = Some(HeadChecks { head: fixtures::HEAD, finish: FinishCheck::NotRun, base: None });
    let shown = panel(&with_row(row.clone()));
    assert_eq!(shown.pull, Some(17));
    assert!(!shown.direct);
    assert_eq!(shown.checks, row.checks);
    assert_eq!(shown.compare, None);
}

#[test]
fn a_direct_panel_reads_paths_once_at_its_selected_base_and_head() {
    use skein_forge::api::{Answer, Op, Read};
    const MERGE_BASE: [u8; 32] = [5; 32];
    let mut clock = fixtures::gather_clock();
    clock.limits.client.rows = 2;
    let mut d = fixtures::adopted_domain();
    let mut row = fixtures::opening_row();
    row.pending = None;
    row.direct = true;
    row.pull = None;
    row.change.last_head = Some(fixtures::HEAD);
    row.change.state = change::State::Gating { head: fixtures::HEAD, asked: Box::new([]) };
    row.checks = Some(HeadChecks { head: fixtures::HEAD, finish: FinishCheck::Passed, base: Some(MERGE_BASE) });
    let empty = PanelCompare { base: MERGE_BASE, files: Box::new([]), changed: 0 };
    outputs(&mut d, Event::Change { row: row.clone() });
    d.changes.get_mut(&fixtures::CHANGE).unwrap().direct = true;
    fixtures::settle_home_reads(&mut d, &clock, fixtures::BASE);
    let shown = panel(&d);
    assert!(shown.direct);
    assert_eq!(shown.pull, None);
    assert_eq!(shown.checks, row.checks);
    assert_eq!(shown.compare, Some(empty.clone()));

    gather_diverged_head(&mut d, &clock);
    let (call, op) = fixtures::next_at(&mut d, &clock);
    assert_eq!(op, Op::Read(Read::Compare { before: MERGE_BASE, after: fixtures::HEAD }));
    let files = Box::new([Box::from(b"src/lib.rs".as_slice()), Box::from(b"README.md".as_slice())]);
    let out = fixtures::answer_at(
        &mut d,
        &clock,
        call,
        Ok(Answer::Compare {
            before: MERGE_BASE,
            after: fixtures::HEAD,
            behind: 0,
            ahead: 3,
            base: None,
            files: files.clone(),
            changed: 5,
        }),
    );
    assert!(collected(out).contains(&Request::Marked { tasks: Box::new([fixtures::CHANGE]) }));
    let kept = PanelCompare { base: MERGE_BASE, files, changed: 5 };
    assert_eq!(panel(&d).compare, Some(kept.clone()));

    gather_diverged_head(&mut d, &clock);
    assert!(d.steps.is_empty(), "the step does not start another comparison at the same head");
    assert_eq!(panel(&d).compare, Some(kept));
    assert_eq!(panel(&with_row(row)).compare, Some(empty.clone()), "restoring the row does not restore paths");

    let landed = d.changes.get_mut(&fixtures::CHANGE).unwrap();
    landed.change.state = change::State::Landed { merge: [0xab; 32], since: clock.wall };
    let landed = landed.clone();
    domain::save_change(&mut d, &mut Queue::uncapped(), landed);
    assert_eq!(panel(&d).compare, Some(empty), "a landed change keeps the link without the paths");
}

fn gather_diverged_head(d: &mut Domain, clock: &Env<Limits>) {
    use skein_forge::api::{Answer, CommitMessage};
    step(d, clock, fixtures::change_step(), &mut Queue::uncapped());
    for commit in [fixtures::HEAD, fixtures::BASE] {
        fixtures::answer_next_at(d, clock, Ok(Answer::Commit(commit)));
    }
    let range = |id| Answer::Commits {
        commits: Box::new([CommitMessage { id, time: 0, parents: Box::new([]), message: Box::new([]) }]),
        more: false,
    };
    fixtures::answer_next_at(d, clock, Ok(range(fixtures::BASE)));
    // Reverse ancestry is cached for the pair.
    if !d.panel_compares.contains_key(&fixtures::CHANGE) {
        fixtures::answer_next_at(d, clock, Ok(range(fixtures::HEAD)));
    }
}

#[test]
fn a_live_panel_only_shows_an_owners_sign_off_at_its_head() {
    let mut row = fixtures::opening_row();
    row.change.last_head = Some(fixtures::HEAD);
    let at = Wall::from_nanos(9);
    assert!(panel(&with_row(row.clone())).signed.is_empty());

    row.owner_signed = Some(SignOff { person: 7, head: fixtures::HEAD, at });
    let shown = panel(&with_row(row.clone()));
    assert_eq!(shown.signed.as_ref(), [ChangesSigned { person: 7, head: fixtures::HEAD, at, name: None }]);
    assert!(shown.approvals.is_empty());

    row.change.last_head = Some(fixtures::BASE);
    assert!(panel(&with_row(row)).signed.is_empty());
}

#[test]
fn a_landed_panel_shows_the_kept_sign_offs_in_order_instead_of_the_live_owners() {
    let mut row = fixtures::opening_row();
    let head = fixtures::HEAD;
    let at = Wall::from_nanos(9);
    let later = Wall::from_nanos(10);
    row.change.last_head = Some(head);
    row.change.state = change::State::Landed { merge: fixtures::BASE, since: later };
    row.owner_signed = Some(SignOff { person: 3, head, at });
    row.signed = Box::new([SignOff { person: 8, head: [4; 32], at }, SignOff { person: 7, head, at: later }]);
    assert_eq!(
        panel(&with_row(row)).signed.as_ref(),
        [
            ChangesSigned { person: 8, head: [4; 32], at, name: None },
            ChangesSigned { person: 7, head, at: later, name: None },
        ],
    );
}

fn room_saves_mark_the_change(requests: &[Request], room: Option<u64>) {
    let mut saved_change = false;
    for (index, request) in requests.iter().enumerate() {
        if let Request::Save { record: Stored::ChangeHot(saved), .. } = request {
            saved_change = true;
            assert_eq!(saved.task, fixtures::CHANGE);
            assert_eq!(saved.room, room);
            assert_eq!(
                requests.get(index.checked_add(1).unwrap()),
                Some(&Request::Marked { tasks: Box::new([fixtures::CHANGE]) })
            );
        }
    }
    assert!(saved_change);
}
#[test]
fn an_outbox_wait_is_shown_and_cleared_by_marked_saves() {
    let mut d = outbox_room::full();
    outputs(&mut d, Event::Change { row: outbox_room::row(fixtures::CHANGE) });
    assert_eq!(panel(&d).wait, None);
    let waited = outbox_room::open(&mut d, fixtures::CHANGE, 21);
    assert_eq!(panel(&d).wait, Some(PanelWait::OutboxRoom));
    assert_eq!(panel(&d).step, PanelStep::Opening);
    room_saves_mark_the_change(&waited, Some(1));
    outbox_room::free_one(&mut d);
    assert_eq!(panel(&d).wait, Some(PanelWait::OutboxRoom));
    let admitted = outbox_room::open(&mut d, fixtures::CHANGE, 101);
    assert!(d.entries.contains_key(&101));
    assert_eq!(panel(&d).wait, None);
    room_saves_mark_the_change(&admitted, None);
}
#[test]
fn a_landing_repair_panel_shows_the_gate_without_its_settlement_sample() {
    let mut row = fixtures::opening_row();
    row.change.state = change::State::Repairing {
        requested: true,
        why: change::Repair::LandingAt {
            gate: 13,
            candidate: fixtures::HEAD,
            below: None,
            settled: Some(change::Settlement {
                earlier: true,
                count: 2,
                files: Box::new([Box::from(b"src/lib.rs".as_slice())]),
                cut: true,
            }),
        },
    };
    assert_eq!(panel(&with_row(row)).step, PanelStep::Repairing(w::Reason::Landing(w::GateReason { gate: 13 })));
}

#[test]
fn a_copy_repair_panel_keeps_its_reason_after_release() {
    const HOLDER: u64 = 41;
    const GATE: u64 = 7;
    const LANDING_GATE: u16 = 13;
    let head = fixtures::HEAD;
    let cause = change::Cause::Copy { holder: HOLDER };
    for (why, reason) in [
        (change::Repair::Gate(GATE), w::Reason::Gate(w::GateReason { gate: GATE })),
        (change::Repair::Ci, w::Reason::Ci),
        (change::Repair::Semantic, w::Reason::Semantic),
        (change::Repair::Review { head }, w::Reason::Review),
        (
            change::Repair::Landing { gate: LANDING_GATE },
            w::Reason::Landing(w::GateReason { gate: u64::from(LANDING_GATE) }),
        ),
    ] {
        let mut row = fixtures::opening_row();
        row.change = change::hold_copy(row.change, HOLDER, head, why, b"Needs a repair", env().wall).change;
        let step = PanelStep::Repairing(reason);
        let before = panel(&with_row(row.clone()));
        assert_eq!((before.step, before.hold, before.runs), (step.clone(), Some(cause), None));
        row.change = change::release(
            &row.change,
            change::ReleaseTrigger::Task { owes_readback: false, close: false },
            None,
            None,
            env().wall,
        )
        .expect("copy hold releases to a wait")
        .change;
        let waiting = panel(&with_row(row));
        assert_eq!((waiting.step, waiting.hold, waiting.runs), (step, None, None));
    }
}

#[test]
fn a_copy_repair_has_a_hold_then_a_repair_fact() {
    use crate::parts::ChangeFact;

    const HOLDER: u64 = 41;
    const GATE: u64 = 7;
    let mut row = fixtures::opening_row();
    let since = env().wall;
    let cause = change::Cause::Copy { holder: HOLDER };
    row.change =
        change::hold_copy(row.change, HOLDER, fixtures::HEAD, change::Repair::Gate(GATE), b"Needs a repair", since)
            .change;
    let change::State::Held { was, .. } = row.change.state.clone() else { panic!("copy hold") };
    assert_eq!(change_attention(&row), Some(ChangeFact::Held { since, cause }));
    row.change.state = *was;
    assert_eq!(change_attention(&row), Some(ChangeFact::Repairing { since, why: change::Repair::Gate(GATE) }));
}

#[test]
fn each_step_and_held_step_comes_from_the_retained_record() {
    let head = fixtures::HEAD;
    let since = env().wall;
    let rows = [
        (change::State::Ready { head, ready_since: since }, PanelStep::Ready { landing: None }),
        (
            change::State::Preparing { from: head, main: fixtures::BASE, ready_since: since },
            PanelStep::Preparing { landing: None },
        ),
        (change::State::Producing { requested: true }, PanelStep::Producing),
        (change::State::WaitingProducer { base: fixtures::BASE }, PanelStep::Producing),
        (change::State::Opening { requested: false }, PanelStep::Opening),
        (change::State::Recreating { head }, PanelStep::Recreating),
        (change::State::Reopening { requested: true, retarget: true }, PanelStep::Reopening),
        (change::State::Checking { head }, PanelStep::Checking),
        (change::State::Gating { head, asked: Box::new([]) }, PanelStep::Gating),
        (change::State::Queued { head, ready_since: since }, PanelStep::Queued { place: 1, ahead: Box::new([]) }),
        (change::State::First { head, ready_since: since }, PanelStep::First),
        (change::State::Updating { from: head, base: fixtures::BASE, ready_since: since }, PanelStep::Updating),
        (change::State::Resolving { requested: true, base: fixtures::BASE }, PanelStep::Resolving),
        (
            change::State::Repairing { requested: true, why: change::Repair::Gate(7) },
            PanelStep::Repairing(w::Reason::Gate(w::GateReason { gate: 7 })),
        ),
        (change::State::Landing { head }, PanelStep::Landing),
        (
            change::State::Landed { merge: fixtures::BASE, since: Wall::from_nanos(17) },
            PanelStep::Landed { merge: fixtures::BASE },
        ),
    ];
    for (state, step) in rows {
        for hold in [None, Some(change::Cause::Stalled)] {
            let mut row = fixtures::opening_row();
            row.change.last_head = Some(head);
            row.change.ready_since = Some(since);
            row.change.state = match hold {
                Some(why) => {
                    change::State::Held { was: Box::new(state.clone()), hold: change::Hold::new(why, Wall::EPOCH) }
                }
                None => state.clone(),
            };
            let d = with_row(row.clone());
            let got = panel(&d);
            assert_eq!(got.step, step);
            assert_eq!(got.way, row.change.way);
            assert_eq!(got.in_landing, d.landing_of(row.task));
            assert_eq!(got.hold, hold);
            assert_eq!(got.task, row.task);
            assert_eq!(got.forge, REPO.forge);
            assert_eq!(got.owner.as_ref(), b"org");
            assert_eq!(got.name.as_ref(), b"repo");
            assert_eq!(got.branch, row.branch);
            assert_eq!(got.landing, row.base);
            assert_eq!(got.pull, row.pull);
            assert_eq!(got.head, Some(head));
            assert_eq!(got.repairs, PanelUsed { used: row.change.repairs, limit: LIMITS.change_policy.repairs });
            assert!(got.within());
        }
    }
}
#[test]
fn unknown_subjects_and_other_scopes_have_no_panel() {
    let d = with_row(fixtures::opening_row());
    for (task, scope) in [
        (0, ApplicationScope::Project(5)),
        (999, ApplicationScope::Project(5)),
        (fixtures::CHANGE, ApplicationScope::Project(6)),
        (fixtures::CHANGE, ApplicationScope::Deployment),
        (fixtures::CHANGE, ApplicationScope::Own),
    ] {
        assert_eq!(d.panel(task, scope, env().wall, &LIMITS), None);
    }
}
#[test]
fn every_record_save_marks_its_change_after_the_save() {
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let row = fixtures::opening_row();
    let requests = outputs(&mut d, Event::Change { row: row.clone() });
    let mut saves = 0_usize;
    for (index, request) in requests.iter().enumerate() {
        if let Request::Save { record: Stored::ChangeHot(saved), .. } = request {
            saves += 1;
            assert_eq!(saved.task, row.task);
            assert_eq!(requests.get(index + 1), Some(&Request::Marked { tasks: Box::new([row.task]) }));
        }
    }
    assert!(saves > 0);
}

fn queued(task: u64, priority: i32, seconds: u64) -> ChangeRow {
    let mut row = fixtures::opening_row();
    row.task = task;
    row.change.task = task;
    row.priority = priority;
    let since = Wall::from_nanos(seconds.checked_mul(1_000_000_000).expect("test time"));
    row.change.state = change::State::Queued { head: fixtures::HEAD, ready_since: since };
    row.change.ready_since = Some(since);
    row.pending = None;
    row
}
#[test]
fn queue_place_uses_priority_time_aging_and_the_base_repairs_precedence() {
    type QueueCase = ([(u64, i32, u64); 3], bool, [u64; 3]);
    let cases: [QueueCase; 3] = [
        ([(51, 9, 95), (52, 1, 96), (53, 9, 90)], false, [52, 53, 51]),
        ([(51, 9, 60), (52, 1, 96), (53, 9, 90)], false, [51, 52, 53]),
        ([(51, 9, 95), (52, 1, 96), (53, 9, 90)], true, [51, 52, 53]),
    ];
    for (rows, repair, expected) in cases {
        let mut d = domain();
        outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
        for (task, priority, seconds) in rows {
            let mut row = queued(task, priority, seconds);
            row.base_repair = repair && task == 51;
            outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
        }
        for (index, task) in expected.iter().enumerate() {
            let got = d.panel(*task, ApplicationScope::Project(5), env().wall, &LIMITS).expect("queued panel");
            let mut ahead = skein_lib::List::with_capacity(PANEL_AHEAD);
            for predecessor in expected.get(..index).expect("predecessors").iter().rev() {
                ahead.push(*predecessor).expect("ahead room");
            }
            assert_eq!(
                got.step,
                PanelStep::Queued { place: u32::try_from(index + 1).expect("place"), ahead: ahead.into_boxed() }
            );
        }
    }
}
#[test]
fn a_long_queue_counts_every_place_but_carries_only_the_nearest_ahead() {
    const CHANGES: u32 = PANEL_AHEAD + 3;
    let limits = Limits { changes: CHANGES, ..LIMITS };
    let mut d = Domain::new(
        &limits,
        4,
        Config { push: None, namespace: Box::from(&b"test"[..]), writers: Box::new([]) },
        &[],
        &configured(),
        false,
    )
    .expect("long queue bounds");
    let environment = Env { limits, ..env() };
    d.restore_begin(environment.wall);
    let mut out = Queue::uncapped();
    step(&mut d, &environment, Event::Restore { record: Stored::Repository(adopted()) }, &mut out);
    for task in 1..=u64::from(CHANGES) {
        step(&mut d, &environment, Event::Restore { record: Stored::Change(Box::new(queued(task, 0, 95))) }, &mut out);
    }
    let got = d.panel(u64::from(CHANGES), ApplicationScope::Project(5), env().wall, &limits).expect("last panel");
    let mut ahead = skein_lib::List::with_capacity(PANEL_AHEAD);
    for task in (u64::from(CHANGES - PANEL_AHEAD)..u64::from(CHANGES)).rev() {
        ahead.push(task).expect("ahead room");
    }
    assert_eq!(got.step, PanelStep::Queued { place: CHANGES, ahead: ahead.into_boxed() });
}
#[test]
fn queue_entry_and_departure_mark_the_nearest_followers_within_the_subject_bound() {
    let mut d = with_row(queued(52, 2, 90));
    let mut expected = queued(51, 1, 90);
    let got = outputs(&mut d, Event::Change { row: expected.clone() });
    expected.history = d.change(51).expect("queued change").history;
    assert_eq!(
        got.last_chunk::<3>().expect("queue save follows its history"),
        &[
            Request::Save { record: Stored::ChangeHot(Box::new(expected.split().1)), release: None, read_afresh: None },
            Request::Marked { tasks: Box::new([51, changes_subject(5), APPROVALS_SUBJECT, 52]) },
            Request::Marked { tasks: Box::new([status_subject(5)]) },
        ]
    );
    // Refusing an outstanding delegate holds the queued change, taking it out.
    outputs(
        &mut d,
        Event::Delegated { task: 51, child: 90, kind: change::Delegate::Produce, close_at: None, recipe: None },
    );
    let got = outputs(&mut d, Event::DelegateRefused { task: 51, child: 90 });
    let Some([Request::Save { .. }, Request::Marked { tasks }, Request::Marked { tasks: status }]) =
        got.last_chunk::<3>()
    else {
        panic!("save and mark: {got:?}")
    };
    assert_eq!(tasks.as_ref(), &[51, changes_subject(5), APPROVALS_SUBJECT, 52]);
    assert_eq!(status.as_ref(), &[status_subject(5)]);
}
#[test]
fn a_queue_entry_ahead_of_a_long_queue_marks_the_subject_bound_with_the_status_in_the_last_place() {
    const CHANGES: u32 = MARKED + 4;
    let limits = Limits { changes: CHANGES, ..LIMITS };
    let mut d = Domain::new(
        &limits,
        4,
        Config { push: None, namespace: Box::from(&b"test"[..]), writers: Box::new([]) },
        &[],
        &configured(),
        false,
    )
    .expect("queue bounds");
    let environment = Env { limits, ..env() };
    d.restore_begin(environment.wall);
    let mut out = Queue::uncapped();
    step(&mut d, &environment, Event::Restore { record: Stored::Repository(adopted()) }, &mut out);
    let entering = u64::from(CHANGES);
    for task in 1..entering {
        step(&mut d, &environment, Event::Restore { record: Stored::Change(Box::new(queued(task, 0, 95))) }, &mut out);
    }
    status::rebuild_queues(&mut d, &limits, &mut Queue::uncapped());
    let mut out = Queue::uncapped();
    step(&mut d, &environment, Event::Change { row: queued(entering, -10, 95) }, &mut out);
    let mut marks = skein_lib::List::uncapped();
    while let Some(request) = out.pop() {
        if let Request::Marked { tasks } = request {
            marks.push(tasks).expect("room for every mark");
        }
    }
    let tasks = marks.as_slice().last().expect("the entry's mark follows its save");
    let mut expected = skein_lib::List::with_capacity(MARKED);
    expected.push(entering).expect("own subject");
    expected.push(changes_subject(5)).expect("project changes");
    expected.push(APPROVALS_SUBJECT).expect("approvals");
    for task in 1..u64::from(MARKED - 3) {
        expected.push(task).expect("nearest followers");
    }
    expected.push(status_subject(5)).expect("status replaces the farthest follower");
    assert_eq!(*tasks, expected.into_boxed());
    for marked in &marks {
        assert!(marked.len() <= usize::try_from(MARKED).expect("bound fits"), "{marked:?}");
    }
    // A panel past the bound is not marked: it reads its new place when it is next opened.
    let beyond =
        d.panel(u64::from(CHANGES - 1), ApplicationScope::Project(5), env().wall, &limits).expect("last panel");
    let PanelStep::Queued { place, ahead } = beyond.step else { panic!("still queued") };
    assert_eq!(place, CHANGES);
    assert_eq!(u32::try_from(ahead.len()).expect("ahead fits"), CHANGES - 1);
}
#[test]
fn leaving_the_queue_and_coming_back_moves_the_place_behind_it_and_marks_it_each_time() {
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    for task in 51..=53 {
        outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(queued(task, 1, task))) });
    }
    let place = |d: &Domain, task| match d.panel(task, ApplicationScope::Project(5), env().wall, &LIMITS) {
        Some(Panel { step: PanelStep::Queued { place, .. }, .. }) => place,
        other => panic!("queued panel expected: {other:?}"),
    };
    assert_eq!(place(&d, 53), 3);
    let marks_53 = |out: &[Request]| {
        let mut marked = false;
        for request in out {
            if let Request::Marked { tasks } = request
                && tasks.contains(&53)
            {
                marked = true;
            }
        }
        marked
    };
    let questions = queued(52, 1, 52).questions;
    let out = outputs(&mut d, Event::RelayRefused { task: 52, questions, words: b"Relay refused".as_slice().into() });
    assert!(marks_53(&out), "a queue exit marks the change behind: {out:?}");
    assert_eq!(place(&d, 53), 2);
    let out = outputs(&mut d, Event::ReleaseChange { task: 52, release: None });
    assert!(marks_53(&out), "a re-entry marks the change behind: {out:?}");
    assert_eq!(place(&d, 53), 3, "re-entry keeps its first ready time and so its place");
    assert_eq!(place(&d, 52), 2);
}
#[test]
fn gates_are_judged_at_the_head_with_failed_and_pending_verdicts_taking_precedence() {
    let mut row = fixtures::opening_row();
    row.change.gates = Box::new([
        change::Gate {
            number: 1,
            kind: change::GateKind::Agent,
            blocking: true,
            freshness: change::Freshness::Exact,
            eager: false,
        },
        change::Gate {
            number: 2,
            kind: change::GateKind::Person,
            blocking: false,
            freshness: change::Freshness::Clean,
            eager: false,
        },
        change::Gate {
            number: 3,
            kind: change::GateKind::Check,
            blocking: true,
            freshness: change::Freshness::Exact,
            eager: false,
        },
    ]);
    row.change.clean = Box::new([fixtures::BASE]);
    row.verdicts = Box::new([
        change::GateReport { revision: 0, number: 1, head: fixtures::BASE, status: change::Status::Passed },
        change::GateReport { revision: 0, number: 2, head: fixtures::BASE, status: change::Status::Passed },
        change::GateReport { revision: 0, number: 3, head: fixtures::HEAD, status: change::Status::Failed },
    ]);
    let got = panel(&with_row(row));
    assert_eq!(
        got.gates.as_ref(),
        &[
            PanelGate { number: 1, kind: change::GateKind::Agent, blocking: true, verdict: change::Status::Unknown },
            PanelGate { number: 2, kind: change::GateKind::Person, blocking: false, verdict: change::Status::Passed },
            PanelGate { number: 3, kind: change::GateKind::Check, blocking: true, verdict: change::Status::Failed },
        ]
    );
}
#[test]
fn a_gate_whose_review_runs_at_the_head_is_pending() {
    let gate = |number| change::Gate {
        number,
        kind: change::GateKind::Agent,
        blocking: true,
        freshness: change::Freshness::Exact,
        eager: false,
    };
    for (head, verdict) in [(fixtures::HEAD, change::Status::Pending), (fixtures::BASE, change::Status::Unknown)] {
        let mut row = fixtures::opening_row();
        row.change.gates = Box::new([gate(1), gate(2)]);
        row.change.state = change::State::Gating { head: fixtures::HEAD, asked: Box::new([1]) };
        row.delegate = Some((90, change::Delegate::Gate { number: 1, head }));
        let got = panel(&with_row(row));
        assert_eq!(got.runs, Some(90));
        assert_eq!(
            got.gates.as_ref(),
            &[
                PanelGate { number: 1, kind: change::GateKind::Agent, blocking: true, verdict },
                PanelGate {
                    number: 2,
                    kind: change::GateKind::Agent,
                    blocking: true,
                    verdict: change::Status::Unknown
                },
            ]
        );
    }
}
#[test]
fn a_fresh_ci_read_marks_a_changed_verdict_and_restart_forgets_it() {
    let (mut d, _) = fixtures::opening();
    fixtures::missing_pull(&mut d);
    let got = fixtures::answer_next(&mut d, Ok(fixtures::checks(skein_forge::api::Check::Pending)));
    let [Request::Save { record: Stored::ChangeHot(saved), .. }, Request::Marked { tasks }] = got.as_ref() else {
        panic!("observed contexts saved, panel marked: {got:?}")
    };
    assert_eq!(saved.result.checks.bytes.as_ref(), b"ci pending");
    assert_eq!(tasks.as_ref(), &[fixtures::CHANGE]);
    assert_eq!(panel(&d).ci, change::Status::Pending);
    let row = d.change(fixtures::CHANGE).expect("kept change").clone();
    let mut restarted = with_row(row);
    ready(&mut restarted);
    assert_eq!(panel(&restarted).ci, change::Status::Unknown);
}
#[test]
fn admission_accepts_large_internal_output_and_rejects_oversized_panel_names() {
    let limits = Limits { output: u32::MAX, ..LIMITS };
    assert!(valid(&limits));
    Domain::new(
        &limits,
        4,
        Config { push: None, namespace: Box::from(&b"test"[..]), writers: Box::new([]) },
        &[],
        &configured(),
        false,
    )
    .expect("large internal output does not limit admission");
    assert!(!valid(&Limits { name_bytes: PANEL_NAME_BYTES + 1, ..LIMITS }));
    assert!(valid(&LIMITS));
}

#[test]
fn priority_moves_mark_the_nearest_followers_and_stop_at_the_mark_bound() {
    const CHANGES: u32 = MARKED + 3;
    let limits = Limits { changes: CHANGES, ..LIMITS };
    let mut d = Domain::new(
        &limits,
        4,
        Config { push: None, namespace: Box::from(&b"test"[..]), writers: Box::new([]) },
        &[],
        &configured(),
        false,
    )
    .expect("queue bounds");
    let environment = Env { limits, ..env() };
    d.restore_begin(environment.wall);
    let mut out = Queue::uncapped();
    step(&mut d, &environment, Event::Restore { record: Stored::Repository(adopted()) }, &mut out);
    for task in 1..=u64::from(CHANGES) {
        step(&mut d, &environment, Event::Restore { record: Stored::Change(Box::new(queued(task, 0, 95))) }, &mut out);
    }
    status::rebuild_queues(&mut d, &limits, &mut Queue::uncapped());
    d.priority(&environment, u64::from(CHANGES), -10, &mut out);
    let Some(Request::Save { record: Stored::ChangeHot(row), .. }) = out.pop() else { panic!("priority saved") };
    assert_eq!(row.priority, -10_i32);
    let Some(Request::Marked { tasks }) = out.pop() else { panic!("priority marked") };
    let mut expected = skein_lib::List::with_capacity(MARKED);
    expected.push(u64::from(CHANGES)).expect("own task");
    expected.push(changes_subject(5)).expect("project changes");
    expected.push(APPROVALS_SUBJECT).expect("approvals");
    for task in 1..u64::from(MARKED - 2) {
        expected.push(task).expect("nearest followers");
    }
    assert_eq!(tasks, expected.into_boxed());
    assert!(out.is_empty());
    // Moving it behind the same followers also invalidates them in their new order.
    d.priority(&environment, u64::from(CHANGES), 10, &mut out);
    let Some(Request::Save { .. }) = out.pop() else { panic!("priority saved") };
    let Some(Request::Marked { tasks: moved }) = out.pop() else { panic!("move marked") };
    assert_eq!(moved, tasks);
    assert!(out.is_empty());
}
#[test]
fn ci_replacements_mark_once_and_repeated_reads_are_inert() {
    let mut d = with_row(fixtures::opening_row());
    let mut out = Queue::uncapped();
    for status in [change::Status::Pending, change::Status::Passed, change::Status::Failed] {
        let read = change::Ci { head: fixtures::HEAD, status };
        domain::keep_panel_ci(&mut d, fixtures::CHANGE, read, &mut out);
        assert_eq!(out.pop(), Some(Request::Marked { tasks: Box::new([fixtures::CHANGE]) }));
        assert_eq!(panel(&d).ci, status);
        domain::keep_panel_ci(&mut d, fixtures::CHANGE, read, &mut out);
        assert!(out.is_empty());
    }
    domain::keep_panel_ci(
        &mut d,
        fixtures::CHANGE,
        change::Ci { head: fixtures::BASE, status: change::Status::Passed },
        &mut out,
    );
    assert_eq!(out.pop(), Some(Request::Marked { tasks: Box::new([fixtures::CHANGE]) }));
    assert_eq!(panel(&d).ci, change::Status::Unknown);
}

#[test]
fn terminal_panel_rejects_a_saved_verdict_at_another_head() {
    for state in [change::State::Landed { merge: fixtures::BASE, since: Wall::from_nanos(17) }, change::State::Ended] {
        let mut row = fixtures::opening_row();
        row.change.state = state;
        row.ci = Some(change::Ci { head: fixtures::BASE, status: change::Status::Passed });
        assert_eq!(panel(&with_row(row)).ci, change::Status::Unknown);
    }
}

#[test]
fn ending_a_change_saves_its_last_ci_with_its_history() {
    let mut row = fixtures::opening_row();
    row.pending = None;
    let mut d = with_row(row);
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);

    let read = change::Ci { head: fixtures::HEAD, status: change::Status::Failed };
    let mut out = Queue::uncapped();
    domain::keep_panel_ci(&mut d, fixtures::CHANGE, read, &mut out);
    let requests = outputs(
        &mut d,
        Event::Release {
            task: fixtures::CHANGE,
            root: fixtures::CHANGE,
            ending: ReleaseEnding::Cancelled,
            reason: None,
            entry: fixtures::OPEN,
        },
    );
    let mut records = skein_lib::List::with_capacity(LIMITS.changes);
    for request in requests {
        if let Request::Save { record: Stored::ChangeHot(row), .. } = request {
            records.push(row).expect("fixture changes fit");
        }
    }
    assert!(!records.is_empty(), "the finish saves its change");
    for saved in &records {
        assert_eq!(saved.change.state, change::State::Ended);
        assert_eq!(saved.ci, Some(read));
    }
    let saved = records.as_slice().last().expect("finish saved");
    assert_eq!(
        panel(&with_row(ChangeRow::join(d.change_cold.get(&saved.task).unwrap().clone(), *saved.clone()))).ci,
        change::Status::Failed
    );
}

/// The parent commits every save; replaying them in order restores each key's
/// last value without copying any of the connector's volatile working set.
fn commit_panel_records(records: &mut skein_lib::List<Stored>, requests: Box<[Request]>) {
    for request in requests {
        if let Request::Save { record, .. } = request {
            records.push(record).expect("fixture's durable records fit");
        }
    }
}

#[test]
fn landed_panel_keeps_passed_ci_across_a_restart() {
    use skein_forge::api::{Answer, State};
    use skein_forge_client::RecoveryClock;

    // Keep every save in this finite script, including history's event and index rows.
    let repository = Stored::Repository(adopted());
    let mut records = skein_lib::List::uncapped();
    records.push(repository.clone()).expect("repository fits");
    let mut d = fixtures::connected_domain();
    outputs(&mut d, Event::Restore { record: repository });
    outputs(&mut d, Event::Restored { clock: RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);

    let mut row = fixtures::opening_row();
    row.pending = None;
    row.effect = change::EffectResult::None;
    row.pull = Some(fixtures::open_pull().number);
    row.change.state = change::State::Landing { head: fixtures::HEAD };
    commit_panel_records(&mut records, outputs(&mut d, Event::Change { row }));

    fixtures::step_change(&mut d);
    let mut merged = fixtures::open_pull();
    merged.state = State::Closed;
    merged.merged = Some(fixtures::BASE);
    for answer in [
        Answer::Commit(fixtures::HEAD),
        Answer::Commit(fixtures::BASE),
        Answer::Pull(merged),
        fixtures::checks(skein_forge::api::Check::Passed),
        Answer::Commits { commits: Box::new([]), more: false },
        Answer::Reviews { reviews: Box::new([]), more: false, cut: false },
    ] {
        commit_panel_records(&mut records, fixtures::answer_next(&mut d, Ok(answer)));
    }
    let before = panel(&d);
    commit_panel_records(&mut records, outputs(&mut d, Event::Settle));
    drop(d);

    let mut restarted = domain();
    for record in records.into_boxed() {
        outputs(&mut restarted, Event::Restore { record });
    }
    outputs(&mut restarted, Event::Restored { clock: RecoveryClock::Monotonic });
    outputs(&mut restarted, Event::CatchUp);

    let after = panel(&restarted);
    assert_eq!(before.step, PanelStep::Landed { merge: fixtures::BASE });
    assert_eq!(after.step, PanelStep::Landed { merge: fixtures::BASE });
    assert_eq!(after.head, Some(fixtures::HEAD));
    assert_eq!((before.ci, after.ci), (change::Status::Passed, change::Status::Passed));
}

fn add_panel_landing(d: &mut Domain) {
    let row = landing_routes::merge_landing_row(false);
    outputs(d, Event::Restore { record: Stored::Landing(row) });
    d.landing.restore_memberships().unwrap();
}

#[test]
fn a_turn_change_in_ready_has_a_panel_naming_its_landing() {
    for landing in [None, Some(61)] {
        let mut row = fixtures::opening_row();
        row.change.way = change::Way::Turn;
        row.change.state = change::State::Ready { head: fixtures::HEAD, ready_since: env().wall };
        let mut d = with_row(row);
        if landing.is_some() {
            add_panel_landing(&mut d);
        }
        let got = panel(&d);
        assert_eq!(got.step, PanelStep::Ready { landing });
        assert_eq!(got.way, change::Way::Turn);
        assert_eq!(got.in_landing, landing);
    }
}
#[test]
fn a_preparing_change_has_a_panel() {
    for held in [false, true] {
        let mut row = fixtures::opening_row();
        row.change.way = change::Way::Turn;
        let state = change::State::Preparing { from: fixtures::HEAD, main: fixtures::BASE, ready_since: env().wall };
        row.change.state = if held {
            change::State::Held { was: Box::new(state), hold: change::Hold::new(change::Cause::Stalled, Wall::EPOCH) }
        } else {
            state
        };
        let mut d = with_row(row);
        add_panel_landing(&mut d);
        let got = panel(&d);
        assert_eq!(got.step, PanelStep::Preparing { landing: Some(61) });
        assert_eq!(got.way, change::Way::Turn);
        assert_eq!(got.in_landing, Some(61));
        assert_eq!(got.hold, if held { Some(change::Cause::Stalled) } else { None });
    }
}

#[test]
fn after_landing_steps_keep_each_tiers_verdict_and_repairing_run() {
    use temper_engine_domain_forge_tiers::{Blame, Failures};
    let merge = fixtures::BASE;
    let lines: Box<[Box<[u8]>]> = Box::new([
        Box::from(b"fast run 2".as_slice()),
        Box::from(b"slow run 1 \xc2\xb7 suspected of many tests".as_slice()),
        Box::from(b"later waiting".as_slice()),
    ]);
    for (state, expected) in [
        (change::State::Landed { merge, since: env().wall }, PanelStep::Verifying { merge, tiers: lines.clone() }),
        (change::State::Red { merge, since: env().wall }, PanelStep::Red { merge, tiers: lines.clone() }),
        (change::State::Cleared { merge }, PanelStep::Cleared { merge, tiers: lines.clone(), uncleared: false }),
        (change::State::Uncleared { merge }, PanelStep::Cleared { merge, tiers: lines.clone(), uncleared: true }),
    ] {
        let mut row = fixtures::opening_row();
        row.change.state = state;
        let mut d = with_row(row);
        let verification = Verification {
            repository: REPO,
            commit: merge,
            changes: Box::new([fixtures::CHANGE]),
            tiers: Box::new([
                TierVerification {
                    tier: Box::from(b"fast".as_slice()),
                    verdict: Some(TierVerdict { run: 1, blame: Blame::Owns(Failures::Many) }),
                    repaired: Some(TierRepair { run: 2, tip: fixtures::HEAD, by: None }),
                },
                TierVerification {
                    tier: Box::from(b"slow".as_slice()),
                    verdict: Some(TierVerdict { run: 1, blame: Blame::Suspect(Failures::Many) }),
                    repaired: None,
                },
                TierVerification { tier: Box::from(b"later".as_slice()), verdict: None, repaired: None },
            ]),
        };
        d.verifications.insert((REPO, merge), verification).expect("verification room");
        assert_eq!(panel(&d).step, expected);
    }
}

#[test]
fn tier_lines_show_runs_in_flight_failed_ids_and_outright_clearance() {
    use temper_engine_domain_forge_tiers as p;
    let merge = fixtures::BASE;
    let mut row = fixtures::opening_row();
    row.change.state = change::State::Landed { merge, since: env().wall };
    let mut d = with_row(row);
    running_tier(&mut d, 7, merge, &[merge]);
    d.verifications
        .insert(
            (REPO, merge),
            Verification {
                repository: REPO,
                commit: merge,
                changes: Box::new([fixtures::CHANGE]),
                tiers: Box::new([
                    TierVerification { tier: Box::from(b"slow".as_slice()), verdict: None, repaired: None },
                    TierVerification {
                        tier: Box::from(b"red".as_slice()),
                        verdict: Some(TierVerdict {
                            run: 4,
                            blame: p::Blame::Owns(p::Failures::Tests(Box::new([
                                Box::from(b"one".as_slice()),
                                Box::from(b"two".as_slice()),
                            ]))),
                        }),
                        repaired: None,
                    },
                    TierVerification {
                        tier: Box::from(b"green".as_slice()),
                        verdict: Some(TierVerdict { run: 5, blame: p::Blame::Cleared }),
                        repaired: None,
                    },
                ]),
            },
        )
        .expect("verification room");
    assert_eq!(
        panel(&d).step,
        PanelStep::Verifying {
            merge,
            tiers: Box::new([
                Box::from(b"slow run 7 running".as_slice()),
                Box::from(b"red run 4 \xc2\xb7 owns 2 tests: one, two".as_slice()),
                Box::from(b"green run 5".as_slice()),
            ])
        }
    );
}

#[test]
fn a_landing_during_the_baseline_waits_for_the_next_run() {
    let mut d = waiting_changes(&[(fixtures::CHANGE, fixtures::HEAD)]);
    running_tier(&mut d, 1, fixtures::BASE, &[]);
    assert_tier_panel(&d, fixtures::CHANGE, fixtures::HEAD, b"slow waiting");
    running_tier(&mut d, 2, fixtures::HEAD, &[fixtures::HEAD]);
    assert_tier_panel(&d, fixtures::CHANGE, fixtures::HEAD, b"slow run 2 running");
}

#[test]
fn later_landings_wait_until_the_next_run_covers_them() {
    const NEXT_CHANGE: u64 = 52;
    const LAST_CHANGE: u64 = 53;
    const LAST_TIP: skein_forge::api::Commit = [6; 32];
    let later = [(NEXT_CHANGE, fixtures::HEAD), (LAST_CHANGE, LAST_TIP)];
    let mut d = waiting_changes(&[(fixtures::CHANGE, fixtures::BASE), later[0], later[1]]);
    running_tier(&mut d, 2, fixtures::BASE, &[fixtures::BASE]);
    assert_tier_panel(&d, fixtures::CHANGE, fixtures::BASE, b"slow run 2 running");
    for (task, merge) in later {
        assert_tier_panel(&d, task, merge, b"slow waiting");
    }
    running_tier(&mut d, 3, LAST_TIP, &[fixtures::HEAD, LAST_TIP]);
    for (task, merge) in later {
        assert_tier_panel(&d, task, merge, b"slow run 3 running");
    }
}

fn waiting_changes(changes: &[(u64, skein_forge::api::Commit)]) -> Domain {
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    for (task, merge) in changes {
        let mut row = fixtures::opening_row();
        row.task = *task;
        row.change.task = *task;
        row.change.state = change::State::Landed { merge: *merge, since: env().wall };
        outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
        d.verifications
            .insert(
                (REPO, *merge),
                Verification {
                    repository: REPO,
                    commit: *merge,
                    changes: Box::new([*task]),
                    tiers: Box::new([TierVerification {
                        tier: Box::from(b"slow".as_slice()),
                        verdict: None,
                        repaired: None,
                    }]),
                },
            )
            .expect("verification room");
    }
    d
}

fn assert_tier_panel(d: &Domain, task: u64, merge: skein_forge::api::Commit, line: &[u8]) {
    let shown = d.panel(task, ApplicationScope::Project(5), env().wall, &LIMITS).expect("known change");
    assert_eq!(shown.step, PanelStep::Verifying { merge, tiers: Box::new([Box::from(line)]) });
}

fn running_tier(d: &mut Domain, number: u64, tip: skein_forge::api::Commit, commits: &[skein_forge::api::Commit]) {
    use temper_engine_domain_forge_tiers as p;
    let tier: Box<[u8]> = Box::from(b"slow".as_slice());
    let mut landings = skein_lib::List::uncapped();
    for commit in commits {
        landings.push(p::Landing { commit: *commit, key: *commit }).expect("landing room");
    }
    d.tiers
        .insert(
            (REPO, tier.clone()),
            TierRow {
                whole_run: None,
                whole: None,
                job_reading: None,
                job_observations: Box::new([]),
                many: None,
                posting: None,
                hold: None,
                waiting: Box::new([]),
                unkept: 0,
                observations: Box::new([]),
                repository: REPO,
                tier,
                task: Some(61),
                requested: false,
                cancelled: false,
                purpose: None,
                pending: Box::new([]),
                baseline: None,
                branch: TierBranch::Absent,
                probe: None,
                flight: None,
                held: None,
                result: None,
                received: false,
                goals: Box::new([]),
                goal: None,
                started: None,
                record: p::Record {
                    sequence: number,
                    last_run: None,
                    judged: None,
                    failing: p::Failures::Tests(Box::new([])),
                    flakes: Box::new([]),
                    run: Some(p::Run {
                        checks: None,
                        number,
                        tip,
                        key: tip,
                        landings: landings.into_boxed(),
                        part: p::Part::Whole,
                        faults: 0,
                    }),
                },
            },
        )
        .expect("tier room");
}

#[test]
fn a_panel_shows_its_questions() {
    let blocked = Some(change::Blocked { dependency: Some(38), since: Wall::from_nanos(123) });
    let mut row = fixtures::opening_row();
    row.questions = change::Questions {
        waiting: Box::new([]),
        answered: Box::new([]),
        amended: Box::new([]),
        replies: Box::new([]),
        route: change::Route::Up,
        taken: 2,
        open: Box::new([
            change::Open {
                asker: 71,
                number: 1,
                line: Box::from(b"Which branch?".as_slice()),
                words: Box::from(b"Which branch?".as_slice()),
                person: None,
                stands: change::Stands::Asked,
            },
            change::Open {
                asker: 72,
                number: 2,
                line: Box::from(b"Which check?".as_slice()),
                words: Box::from(b"Which check?".as_slice()),
                person: None,
                stands: change::Stands::Taken,
            },
            change::Open {
                asker: 73,
                number: 3,
                line: Box::from(b"Which dependency?".as_slice()),
                words: Box::from(b"Which dependency?".as_slice()),
                person: None,
                stands: change::Stands::Held {
                    answer: Box::from(b"answer words stay private".as_slice()),
                    question: 83,
                    blocked,
                },
            },
        ]),
    };
    let got = panel(&with_row(row));
    assert_eq!(
        got.questions,
        PanelQuestions {
            route: change::Route::Up,
            taken: PanelUsed { used: 2, limit: LIMITS.change_policy.questions },
            open: Box::new([
                PanelQuestion {
                    asker: 71,
                    number: 1,
                    line: Box::from(b"Which branch?".as_slice()),
                    stands: PanelStands::Asked
                },
                PanelQuestion {
                    asker: 72,
                    number: 2,
                    line: Box::from(b"Which check?".as_slice()),
                    stands: PanelStands::Taken
                },
                PanelQuestion {
                    asker: 73,
                    number: 3,
                    line: Box::from(b"Which dependency?".as_slice()),
                    stands: PanelStands::Held { blocked }
                },
            ]),
        }
    );
    assert!(got.within());
}

#[test]
fn a_panel_shows_at_most_eight_questions() {
    let mut row = fixtures::opening_row();
    let mut open = skein_lib::List::with_capacity(9);
    for number in 1..=9 {
        open.push(change::Open {
            asker: 71,
            number,
            line: Box::from(b"Question".as_slice()),
            words: Box::from(b"Question".as_slice()),
            person: None,
            stands: change::Stands::Taken,
        })
        .expect("nine questions fit the record");
    }
    row.questions.open = open.into_boxed();
    let got = panel(&with_row(row));
    assert_eq!(got.questions.open.len(), 8);
    for (index, question) in got.questions.open.iter().enumerate() {
        assert_eq!(
            question.number,
            u64::try_from(index.checked_add(1).expect("question index fits")).expect("question number")
        );
    }
}

#[test]
fn a_panel_bounds_question_lines_in_bytes_and_open_questions() {
    let mut got = panel(&with_row(fixtures::opening_row()));
    // Two-byte UTF-8 words make the bound a byte count rather than a character count.
    let line = "é".repeat(change::QUESTION_LINE / 2).into_bytes().into_boxed_slice();
    got.questions.open = Box::new([PanelQuestion { asker: 71, number: 1, line, stands: PanelStands::Asked }]);
    assert!(got.within());
    got.questions.open[0].line = Box::from("é".repeat(change::QUESTION_LINE / 2 + 1).as_bytes());
    assert!(!got.within());
    let mut open = skein_lib::List::with_capacity(9);
    for number in 1..=9 {
        open.push(PanelQuestion { asker: 71, number, line: Box::new([]), stands: PanelStands::Taken })
            .expect("fixture room");
    }
    got.questions.open = open.into_boxed();
    assert!(!got.within());
}

#[test]
fn red_panels_keep_all_sixteen_full_length_test_ids() {
    use temper_engine_domain_forge_tiers::{Blame, Failures};
    let merge = fixtures::BASE;
    let mut row = fixtures::opening_row();
    row.change.state = change::State::Red { merge, since: env().wall };
    let mut d = with_row(row);
    let mut ids = skein_lib::List::with_capacity(16);
    for byte in b'a'..=b'p' {
        ids.push(Box::<[u8]>::from([byte; 256])).unwrap();
    }
    d.verifications
        .insert(
            (REPO, merge),
            Verification {
                repository: REPO,
                commit: merge,
                changes: Box::new([fixtures::CHANGE]),
                tiers: Box::new([TierVerification {
                    tier: Box::from(b"slow".as_slice()),
                    verdict: Some(TierVerdict {
                        run: 3,
                        blame: Blame::Owns(Failures::Tests(ids.clone().into_boxed())),
                    }),
                    repaired: None,
                }]),
            },
        )
        .unwrap();
    let shown = panel(&d);
    assert!(shown.within());
    let PanelStep::Red { tiers, .. } = shown.step else { panic!("red panel") };
    assert!(tiers[0].starts_with(b"slow run 3 \xc2\xb7 owns 16 tests: "));
    for id in ids.as_slice() {
        assert!(skein_lib::bytes::find(&tiers[0], id).is_some());
    }
}

#[test]
fn an_opened_changes_source_survives_taking_and_landing() {
    let head = fixtures::HEAD;
    for (state, step, kept) in [
        (change::State::Taking { requested: false }, PanelStep::Taking, None),
        (change::State::Taking { requested: true }, PanelStep::Taking, Some(head)),
        (change::State::Opening { requested: false }, PanelStep::Opening, Some(head)),
        (
            change::State::Landed { merge: fixtures::BASE, since: env().wall },
            PanelStep::Landed { merge: fixtures::BASE },
            Some(head),
        ),
    ] {
        for at in [None, Some(fixtures::BASE)] {
            let mut row = fixtures::opening_row();
            row.opened_source = Some(ChangeSource { branch: b"docs/x".as_slice().into(), at, finish: None });
            row.kept = kept;
            row.change.state = state.clone();
            let got = panel(&with_row(row));
            assert_eq!(got.step, step);
            assert_eq!(got.source, Some(PanelSource { branch: b"docs/x".as_slice().into(), at, kept }));
        }
    }
    assert_eq!(panel(&with_row(fixtures::opening_row())).source, None);
}
