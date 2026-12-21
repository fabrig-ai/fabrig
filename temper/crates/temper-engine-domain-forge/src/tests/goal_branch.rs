use super::*;
use jig_domain_contract as contract;
use skein_forge::api::{Answer, BranchCreation, Commit, Error, Op, Read, Write};

mod copy;
mod merging;

const GOAL: u64 = 7;
const OTHER: u64 = 8;
const TAKING: u64 = 21;
const CLOSING: u64 = 22;
const GOAL_BRANCH: &[u8] = b"temper/7/g7";
const TIP: Commit = [4; 32];

pub(super) fn name(branch: &[u8]) -> Name {
    let mut parts = skein_lib::List::with_capacity(LIMITS.authority_segments);
    let mut start = 0;
    for index in 0..=branch.len() {
        if index == branch.len() || branch.get(index) == Some(&b'/') {
            parts.push(Box::from(branch.get(start..index).unwrap())).unwrap();
            start = index.checked_add(1).unwrap();
        }
    }
    Name { forge: REPO.forge, repository: REPO.repository, what: What::Branch(parts.into_boxed()) }
}

fn entry() -> skein_forge_client::Entry {
    skein_forge_client::Entry {
        number: TAKING,
        task: GOAL,
        repository: REPO,
        effect: skein_forge_client::Effect {
            write: Write::CreateBranch { branch: GOAL_BRANCH.into(), commit: TIP },
            condition: skein_forge_client::Condition::None,
        },
        start: None,
        attempt: None,
        failures: 0,
        queued: false,
    }
}
fn assert_kept_making(requests: &[Request]) {
    assert!(
        requests.contains(&Request::Save {
            release: Some(TAKING),
            read_afresh: None,
            record: Stored::Entry { entry: entry(), held: false }
        }),
        "{requests:?}"
    );
}
fn assert_no_making(requests: &[Request]) {
    for request in requests {
        if let Request::Save { record: Stored::Entry { .. }, .. } | Request::MakeFailed { .. } = request {
            panic!("no making expected: {request:?}");
        }
    }
}
fn made() -> Request {
    Request::Outcome {
        entry: TAKING,
        task: GOAL,
        account: None,
        outcome: skein_forge_client::Outcome::Made { made: skein_forge_client::Made::Branch(TIP), found: false },
    }
}

fn fresh() -> Domain {
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    restore_done(&mut d);
    d
}
fn fresh_with_home_read() -> Domain {
    let mut d = fresh();
    fixtures::settle_home_reads(&mut d, &env(), TIP);
    d
}
fn restore_done(d: &mut Domain) {
    outputs(d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(d, Event::CatchUp);
}
fn take(d: &mut Domain) {
    outputs(d, Event::Hold { entry: TAKING, task: GOAL, resource: name(GOAL_BRANCH), from: None });
}
fn missing(d: &mut Domain) -> Box<[Request]> {
    take(d);
    fixtures::answer_next(d, Err(Error::Missing));
    let (call, _) = fixtures::next_call(d);
    answer_landing(d, &env(), call, TIP)
}
fn making(d: &mut Domain) -> (Token, Op) {
    missing(d);
    outputs(d, Event::Committed { entry: TAKING });
    fixtures::answer_next(d, Ok(Answer::Items { cut: false, items: Box::new([]), more: false, now: env().now }));
    fixtures::next_call(d)
}

#[test]
fn goal_branch_names_are_canonical_and_distinct_from_other_own_branches() {
    for (branch, expected) in [
        (b"temper/7/g7".as_slice(), Some((7, 7))),
        (b"temper/12/g34", Some((12, 34))),
        (b"temper/0/g0", Some((0, 0))),
        (b"temper/7/c7", None),
        (b"temper/7/r7", None),
        (b"temper/7/s7", None),
        (b"temper/7/l7", None),
        (b"temper/07/g7", None),
        (b"temper/7/g07", None),
        (b"temper/7/g", None),
        (b"temper//g7", None),
        (b"temper/7/g7/extra", None),
        (b"temper/7/g7x", None),
        (b"temper/7/g-7", None),
        (b"temper/+7/g7", None),
        (b"other/7/g7", None),
        (b"temper/18446744073709551616/g7", None),
        (b"temper/7/g18446744073709551616", None),
    ] {
        assert_eq!(items::goal_branch(&name(branch), b"temper/"), expected, "{branch:?}");
    }
    assert_eq!(items::goal_branch(&name(b"team/temper/12/g34"), b"team/temper/"), Some((12, 34)));
    assert_eq!(items::goal_branch(&Name { forge: 1, repository: 2, what: What::Repository }, b"temper/"), None);
}

fn run_watch(restored: bool, goal: bool) {
    let mut d = domain();
    let run = name(b"temper/7/r7");
    let resources: Box<[Name]> =
        if goal { Box::from([run.clone(), name(GOAL_BRANCH)]) } else { Box::from([run.clone()]) };
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    if restored {
        // Store key order can restore names before the goal's holding.
        outputs(&mut d, Event::Restore { record: Stored::Names { task: GOAL, resources: resources.clone() } });
    }
    outputs(
        &mut d,
        Event::Restore {
            record: Stored::Hold(Hold {
                name: run.clone(),
                task: GOAL,
                writer: None,
                beside: None,
                caught_up: None,
                start_head: None,
                dot_goal: DotGoal::Unrecorded,
                design_writers: Box::new([]),
                drift: None,
            }),
        },
    );
    if goal {
        outputs(
            &mut d,
            Event::Restore {
                record: Stored::Hold(Hold {
                    name: name(GOAL_BRANCH),
                    task: GOAL,
                    writer: None,
                    beside: None,
                    caught_up: None,
                    start_head: None,
                    dot_goal: DotGoal::Unrecorded,
                    design_writers: Box::new([]),
                    drift: None,
                }),
            },
        );
        outputs(
            &mut d,
            Event::Restore {
                record: Stored::BranchHead(BranchHead { name: name(GOAL_BRANCH), commit: TIP, owned: true }),
            },
        );
    }
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    let mut log = Queue::uncapped();
    step(&mut d, &env(), Event::CatchUp, &mut log);

    if !restored {
        step(&mut d, &env(), Event::Names { task: GOAL, resources }, &mut log);
    }
    let mut later = env();
    later.now = later.now.saturating_add(CLIENT.poll_max);
    fire(&mut d, &later, &mut log);
    let mut run_reads = 0_usize;
    let mut goal_reads = 0_usize;
    for _ in 0..CLIENT.calls {
        resume(&mut d, &later, &mut log);
        while let Some(request) = log.pop() {
            if let Request::Call { call, op: Op::Read(Read::Branch { branch }), .. } = request {
                run_reads = run_reads.saturating_add(usize::from(branch.as_ref() == b"temper/7/r7"));
                goal_reads = goal_reads.saturating_add(usize::from(branch.as_ref() == GOAL_BRANCH));
                step(
                    &mut d,
                    &later,
                    Event::Client(skein_forge_client::Event::Answered {
                        call,
                        cost: 1,
                        free: 0,
                        rate: None,
                        result: Ok(Answer::Commit(TIP)),
                    }),
                    &mut log,
                );
            }
        }
    }
    assert_eq!(run_reads, usize::from(!goal), "goal={goal}, restored={restored}");
    assert_eq!(d.names(GOAL).unwrap().contains(&run), !goal);
    assert!(d.hold(&run).is_some(), "the run branch stays held, watched or not: goal={goal}, restored={restored}");
    if goal {
        assert!(goal_reads > 0, "g stays watched");
    }
}

#[test]
fn naming_a_goals_run_branch_watches_only_g_but_a_chat_still_watches_r() {
    run_watch(false, true);
    run_watch(false, false);
}

#[test]
fn restored_goal_names_drop_r_even_when_names_precede_holds() {
    run_watch(true, true);
    run_watch(true, false);
}

#[test]
fn a_goal_branch_hold_is_exclusive_and_refusing() {
    let mut d = fresh();
    take(&mut d);
    assert_eq!(d.resource_facts(&name(GOAL_BRANCH)), Some((Access::Owned, resources::GOAL_BRANCH_HOLD)));
    for branch in [b"temper/7/c7".as_slice(), b"temper/7/r7", b"temper/7/s7", b"temper/7/l7"] {
        assert_eq!(d.resource_facts(&name(branch)), Some((Access::Owned, resources::BRANCH_HOLD)));
    }
    assert_eq!(
        outputs(&mut d, Event::Hold { entry: CLOSING, task: OTHER, resource: name(GOAL_BRANCH), from: None }).as_ref(),
        &[Request::Taken { task: OTHER, resource: name(GOAL_BRANCH), by: GOAL }]
    );
}

#[test]
fn taking_a_missing_goal_branch_makes_it_at_the_default_branchs_tip() {
    let mut d = fresh_with_home_read();
    take(&mut d);
    let (call, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(Read::Branch { branch: GOAL_BRANCH.into() }));
    fixtures::answer(&mut d, call, Err(Error::Missing));
    let (call, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(Read::Branch { branch: b"main".as_slice().into() }));
    let saved = answer_landing(&mut d, &env(), call, TIP);
    assert_kept_making(&saved);
    assert_eq!(d.hold(&name(GOAL_BRANCH)).unwrap().writer, Some(Writer::Entry(TAKING)));
    for request in ready(&mut d) {
        if let Request::Call { op: Op::Write(_), .. } = request {
            panic!("write before commit: {request:?}");
        }
    }
    outputs(&mut d, Event::Committed { entry: TAKING });
    fixtures::answer_next(&mut d, Ok(Answer::Items { cut: false, items: Box::new([]), more: false, now: env().now }));
    let (_, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Write(Write::CreateBranch { branch: GOAL_BRANCH.into(), commit: TIP }));
}

#[test]
fn taking_a_missing_goal_branch_makes_it_at_the_adopted_landing_tip() {
    let mut d = fresh();
    d.repositories.get_mut(&REPO).unwrap().landing = b"staging".as_slice().into();
    take(&mut d);
    let (call, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(Read::Branch { branch: GOAL_BRANCH.into() }));
    fixtures::answer(&mut d, call, Err(Error::Missing));
    let (call, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(Read::Branch { branch: b"staging".as_slice().into() }));
    let saved = answer_landing(&mut d, &env(), call, TIP);
    assert_kept_making(&saved);
    assert_eq!(d.hold(&name(GOAL_BRANCH)).unwrap().writer, Some(Writer::Entry(TAKING)));
    for request in ready(&mut d) {
        if let Request::Call { op: Op::Write(_), .. } = request {
            panic!("write before commit: {request:?}");
        }
    }
    outputs(&mut d, Event::Committed { entry: TAKING });
    fixtures::answer_next(&mut d, Ok(Answer::Items { cut: false, items: Box::new([]), more: false, now: env().now }));
    let (_, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Write(Write::CreateBranch { branch: GOAL_BRANCH.into(), commit: TIP }));
}

fn answer_landing(d: &mut Domain, env: &Env<Limits>, call: Token, head: Commit) -> Box<[Request]> {
    at_answer_call(d, env, call, Ok(Answer::Commit(head)))
}

fn assert_saved_ownership(requests: &[Request], ownership: DotGoal) {
    for request in requests {
        if let Request::Save { record: Stored::Hold(hold), .. } = request {
            assert_eq!(hold.dot_goal, ownership, "the entry's decision saves the assessed hold");
            return;
        }
    }
    panic!("the decision did not save the hold: {requests:?}");
}

#[test]
fn making_a_goal_records_documents_in_its_creation_decision() {
    let mut d = fresh_with_home_read();
    take(&mut d);
    at_answer(&mut d, &env(), Err(Error::Missing));
    let saved = at_answer(&mut d, &env(), Ok(Answer::Commit(TIP)));
    assert_kept_making(&saved);
    assert_saved_ownership(&saved, DotGoal::Documents);
    assert_eq!(d.dot_goal(&name(GOAL_BRANCH)), DotGoal::Documents);
}

/// Making a goal asks the forge for its branch and the base alone: no `.goal` file or listing, whether or not the
/// project keeps one.
#[test]
#[expect(clippy::disallowed_types, reason = "the test builds its words and rows from owned text")]
fn making_a_goal_asks_for_no_dot_goal_plan() {
    let mut d = fresh_with_home_read();
    take(&mut d);
    let mut asked = Vec::new();
    let (call, op) = fixtures::next_call(&mut d);
    asked.push(op);
    fixtures::answer(&mut d, call, Err(Error::Missing));
    let (call, op) = fixtures::next_call(&mut d);
    asked.push(op);
    answer_landing(&mut d, &env(), call, TIP);
    outputs(&mut d, Event::Committed { entry: TAKING });
    fixtures::answer_next(&mut d, Ok(Answer::Items { cut: false, items: Box::new([]), more: false, now: env().now }));
    let (_, op) = fixtures::next_call(&mut d);
    asked.push(op);
    assert_eq!(
        asked,
        [
            Op::Read(Read::Branch { branch: GOAL_BRANCH.into() }),
            Op::Read(Read::Branch { branch: b"main".as_slice().into() }),
            Op::Write(Write::CreateBranch { branch: GOAL_BRANCH.into(), commit: TIP }),
        ]
    );
}

#[test]
fn a_restart_before_the_entry_makes_the_goal_at_the_new_tip() {
    const NEW_TIP: Commit = [5; 32];
    let mut before = fresh_with_home_read();
    take(&mut before);
    let hold = before.hold(&name(GOAL_BRANCH)).unwrap().clone();
    at_answer(&mut before, &env(), Err(Error::Missing));
    at_answer(&mut before, &env(), Ok(Answer::Commit(TIP)));

    // Only the hold taken before the creation decision survives the cut.
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    outputs(&mut d, Event::Restore { record: Stored::Hold(hold) });
    restore_done(&mut d);
    at_answer(&mut d, &env(), Err(Error::Missing));
    outputs(&mut d, Event::ContinueGoalBranch { task: GOAL, entry: CLOSING });
    let saved = at_answer(&mut d, &env(), Ok(Answer::Commit(NEW_TIP)));
    let mut expected = entry();
    expected.number = CLOSING;
    expected.effect.write = Write::CreateBranch { branch: GOAL_BRANCH.into(), commit: NEW_TIP };
    assert!(saved.contains(&Request::Save {
        record: Stored::Entry { entry: expected, held: false },
        read_afresh: None,
        release: Some(CLOSING),
    }));
    assert_saved_ownership(&saved, DotGoal::Documents);
}

#[test]
fn a_branch_without_a_hold_has_unrecorded_ownership() {
    assert_eq!(fresh().dot_goal(&name(GOAL_BRANCH)), DotGoal::Unrecorded);
}

#[test]
fn a_room_bound_gives_up_a_making_before_its_write() {
    let mut d = fresh();
    take(&mut d);
    fixtures::answer_next(&mut d, Err(Error::Missing));
    let (call, _) = fixtures::next_call(&mut d);
    for number in 1..=u64::from(LIMITS.entries) {
        outputs(&mut d, Event::Enqueue { entry: status(number, OTHER) });
    }
    let waiting = answer_landing(&mut d, &env(), call, TIP);
    assert_no_making(&waiting);
    assert!(d.making_waits(GOAL));
    let ended = outbox_room::later(&env(), Duration::from_secs(1));
    at_step(&mut d, &ended, Event::ChangeEnding { task: OTHER, ending: Ending::Cancelled });
    let due = outbox_room::later(&ended, ended.limits.waits.room);
    assert_eq!(d.next_wall_deadline(), Some(due.wall));
    let mut out = Queue::uncapped();
    fire(&mut d, &due, &mut out);
    let requests = collected(out);
    let reason = format!(
        "no progress at making for 30 minutes: waiting for room in the forge's outbox, held by entry 1 of ended task {OTHER}"
    );
    assert!(
        requests.contains(&Request::MakeFailed {
            task: GOAL,
            resource: name(GOAL_BRANCH),
            reason: reason.into_bytes().into_boxed_slice()
        }),
        "{requests:?}"
    );
    assert!(!d.making_waits(GOAL));
    assert_eq!(d.hold(&name(GOAL_BRANCH)).unwrap().writer, None);
    assert_eq!(d.entries.len(), LIMITS.entries);
}

#[test]
#[expect(clippy::too_many_lines, reason = "one table checks outbox admission after the making's reads")]
fn a_goal_branch_making_waits_for_room_but_holds_for_each_unmendable_cause() {
    for (case, count, number, access, branch, reason) in [
        ("full", LIMITS.entries, 5, Some(Role::Owned), true, None),
        ("released before answer", LIMITS.entries, TAKING, None, true, None),
        (
            "read only",
            LIMITS.entries,
            TAKING,
            Some(Role::Context),
            true,
            Some(b"the repository is adopted to be read, not written".as_slice()),
        ),
        (
            "no branch writes",
            LIMITS.entries,
            TAKING,
            Some(Role::Owned),
            false,
            Some(b"the repository's adoption takes no branch writes".as_slice()),
        ),
        (
            "entry in use",
            LIMITS.entries,
            1,
            Some(Role::Owned),
            true,
            Some(b"its outbox entry 1 is already in use".as_slice()),
        ),
    ] {
        let mut d = fresh_with_home_read();
        outputs(&mut d, Event::Hold { entry: number, task: GOAL, resource: name(GOAL_BRANCH), from: None });
        fixtures::answer_next(&mut d, Err(Error::Missing));
        let (call, _) = fixtures::next_call(&mut d);
        let first = if case == "full" { number + 1 } else { 1 };
        for n in first..first + u64::from(count) {
            outputs(&mut d, Event::Enqueue { entry: status(n, OTHER) });
        }
        match access {
            Some(role) => {
                let repository = d.repositories.get_mut(&REPO).unwrap();
                repository.role = role;
                repository.kinds.branch = branch;
            }
            None => {
                d.repositories.remove(&REPO);
            }
        }
        let tip = fixtures::answer(&mut d, call, Ok(Answer::Commit(TIP)));
        if access.is_none() {
            assert!(tip.is_empty(), "a released repository's answer makes no new work");
            assert_eq!(d.entries.len(), count);
            continue;
        }
        let requests = tip;
        match reason {
            Some(reason) => assert_eq!(
                requests.as_ref(),
                &[Request::MakeFailed { task: GOAL, resource: name(GOAL_BRANCH), reason: reason.into() }],
                "{case}"
            ),
            None => {
                assert_no_making(&requests);
                assert!(!d.is_ready(), "{case}: no busy loop");
                let report = env().now.saturating_add(WAIT_REPORT);
                assert_eq!(d.next_deadline(), Some(report), "{case}: only a report, no polling");
                assert_no_making(&ready(&mut d));
                assert_eq!(
                    outputs(
                        &mut d,
                        Event::Claim {
                            designs: Box::new([]),
                            task: OTHER,
                            attempt: 1,
                            writes: Box::new([name(GOAL_BRANCH)]),
                            holders: Box::new([GOAL]),
                        }
                    )
                    .as_ref(),
                    &[Request::Taken { task: OTHER, resource: name(GOAL_BRANCH), by: GOAL }]
                );
            }
        }
        assert_eq!(d.entries.len(), count, "{case}: no entry replaced or added");
        for (n, row) in &d.entries {
            assert_eq!(row.entry, status(*n, OTHER), "{case}");
        }
        assert_eq!(d.hold(&name(GOAL_BRANCH)).unwrap().writer, None, "{case}");
        for request in requests {
            if let Request::Call { .. } = request {
                panic!("{case}: no call: {request:?}");
            }
        }
        if case == "full" {
            outputs(&mut d, Event::Committed { entry: first });
            fixtures::answer_next(
                &mut d,
                Ok(Answer::Items { cut: false, items: Box::new([]), more: false, now: env().now }),
            );
            let (_, op) = fixtures::next_call(&mut d);
            assert_eq!(op, Op::Write(status(first, OTHER).effect.write), "a higher entry hands off");
        }
    }
}

#[test]
#[expect(clippy::too_many_lines, reason = "one table follows each entry-freeing cause through a fresh-number creation")]
fn a_goal_branch_making_is_kept_and_sent_when_an_entry_frees() {
    for cause in ["made", "withdrawn", "not made"] {
        let mut environment = env();
        environment.limits.entries = 1;
        let mut d = domain_with_limits(&environment.limits);
        at_step(&mut d, &environment, Event::Restore { record: Stored::Repository(adopted()) });
        if cause == "not made" {
            at_step(
                &mut d,
                &environment,
                Event::Restore { record: Stored::Entry { entry: status(1, OTHER), held: true } },
            );
        }
        at_step(&mut d, &environment, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        at_step(&mut d, &environment, Event::CatchUp);

        if cause != "not made" {
            at_step(&mut d, &environment, Event::Enqueue { entry: status(1, OTHER) });
        }
        let completing = if cause == "made" {
            at_step(&mut d, &environment, Event::Committed { entry: 1 });
            at_answer(
                &mut d,
                &environment,
                Ok(Answer::Items { cut: false, items: Box::new([]), more: false, now: environment.now }),
            );
            let (call, op) = at_call(&mut d, &environment);
            assert_eq!(op, Op::Write(status(1, OTHER).effect.write));
            Some(call)
        } else {
            None
        };
        at_step(
            &mut d,
            &environment,
            Event::Hold { entry: TAKING, task: GOAL, resource: name(GOAL_BRANCH), from: None },
        );
        at_answer(&mut d, &environment, Err(Error::Missing));
        let (call, _) = at_call(&mut d, &environment);
        assert_no_making(&answer_landing(&mut d, &environment, call, TIP));
        let freed = if let Some(call) = completing {
            at_step(
                &mut d,
                &environment,
                Event::Client(skein_forge_client::Event::Answered {
                    free: 0,
                    rate: None,
                    call,
                    cost: 1,
                    result: Ok(Answer::Done),
                }),
            )
        } else if cause == "withdrawn" {
            at_step(&mut d, &environment, Event::Withdraw { entry: 1 })
        } else {
            at_step(&mut d, &environment, Event::Resolve { entry: 1, again: false })
        };
        assert!(freed.contains(&Request::Erase { key: Key::Entry(1) }), "{cause}: {freed:?}");
        assert!(
            freed.contains(&Request::ContinueGoalBranch { task: GOAL }),
            "{cause}: freed room asks without polling"
        );
        let mut resumed = Queue::uncapped();
        resume(&mut d, &environment, &mut resumed);
        let mut saved = skein_lib::List::with_capacity(u32::try_from(freed.len()).unwrap() + resumed.len());
        for request in freed {
            saved.push(request).unwrap();
        }
        while let Some(request) = resumed.pop() {
            saved.push(request).unwrap();
        }
        let saved = saved.into_boxed();
        let mut asks = 0_u32;
        for request in &saved {
            if let Request::ContinueGoalBranch { task } = request {
                assert_eq!(*task, GOAL, "{cause}");
                asks = asks.checked_add(1).unwrap();
            }
        }
        assert_eq!(asks, 1, "{cause}: fresh number asked once: {saved:?}");
        assert_no_making(&saved);
        at_step(&mut d, &environment, Event::ContinueGoalBranch { task: GOAL, entry: CLOSING });
        let tip = [5; 32];
        let (call, _) = at_call(&mut d, &environment);
        let saved = answer_landing(&mut d, &environment, call, tip);
        let mut expected = entry();
        expected.number = CLOSING;
        expected.effect.write = Write::CreateBranch { branch: GOAL_BRANCH.into(), commit: tip };
        assert!(
            saved.contains(&Request::Save {
                read_afresh: None,
                release: Some(CLOSING),
                record: Stored::Entry { entry: expected.clone(), held: false },
            }),
            "{cause}: fresh number and fresh tip: {saved:?}"
        );
        assert_eq!(d.entries.get(&CLOSING).unwrap().entry, expected);
        assert!(!d.entries.contains_key(&TAKING), "{cause}: old number given up");
        at_step(&mut d, &environment, Event::Committed { entry: CLOSING });
        at_answer(
            &mut d,
            &environment,
            Ok(Answer::Items { cut: false, items: Box::new([]), more: false, now: environment.now }),
        );
        let (_, op) = at_call(&mut d, &environment);
        assert_eq!(op, Op::Write(expected.effect.write), "{cause}");
    }
}

fn assert_room_ask(requests: &[Request], expected: u64) {
    let mut asks = 0_u32;
    for request in requests {
        if let Request::ContinueGoalBranch { task } = request {
            assert_eq!(*task, expected, "room goes to the first place");
            asks = asks.checked_add(1).unwrap();
        }
    }
    assert_eq!(asks, 1, "one ask for the freed room");
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one table checks FIFO re-waits and inverted fresh-tip answers through handoff"
)]
fn goal_branch_room_waiters_ask_in_wait_order_and_keep_their_place() {
    for (case, entries) in [("reserved while rereading", 1), ("inverted tip answers", 2)] {
        let mut environment = env();
        environment.limits.entries = entries;
        let mut d = domain_with_limits(&environment.limits);
        at_step(&mut d, &environment, Event::Restore { record: Stored::Repository(adopted()) });
        at_step(&mut d, &environment, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        at_step(&mut d, &environment, Event::CatchUp);
        fixtures::settle_home_reads(&mut d, &environment, TIP);

        for number in 1..=u64::from(entries) {
            at_step(&mut d, &environment, Event::Enqueue { entry: status(number, 9) });
        }
        // G2 starts reading first, but G1 meets the full outbox first.
        let other_branch = b"temper/7/g8";
        at_step(
            &mut d,
            &environment,
            Event::Hold { entry: CLOSING, task: OTHER, resource: name(other_branch), from: None },
        );
        assert!(d.hold(&name(other_branch)).is_some(), "G2 held");
        at_answer(&mut d, &environment, Err(Error::Missing));
        let (later, _) = at_call(&mut d, &environment);
        // Distinct landing reads keep the client from coalescing the two answers.
        d.repositories.get_mut(&REPO).unwrap().landing = b"other-main".as_slice().into();
        at_step(
            &mut d,
            &environment,
            Event::Hold { entry: TAKING, task: GOAL, resource: name(GOAL_BRANCH), from: None },
        );
        assert!(d.hold(&name(GOAL_BRANCH)).is_some(), "G1 held");
        at_answer(&mut d, &environment, Err(Error::Missing));
        let (call, _) = at_call(&mut d, &environment);
        assert_no_making(&answer_landing(&mut d, &environment, call, TIP));
        assert_no_making(&answer_landing(&mut d, &environment, later, TIP));
        let asked = at_step(&mut d, &environment, Event::Withdraw { entry: 1 });
        assert_room_ask(&asked, GOAL);
        assert!(!d.is_ready(), "one freed entry asks only one waiter, even before the answer");
        let mut again = Queue::uncapped();
        resume(&mut d, &environment, &mut again);
        assert!(again.is_empty());
        at_step(&mut d, &environment, Event::ContinueGoalBranch { task: GOAL, entry: 30 });
        let (reread, _) = at_call(&mut d, &environment);
        assert_eq!(d.inspection_reservations().as_ref(), &[GOAL], "the default-branch read keeps its owner's ask");
        if case == "inverted tip answers" {
            let asked = at_step(&mut d, &environment, Event::Withdraw { entry: 2 });
            assert_room_ask(&asked, OTHER);
            d.repositories.get_mut(&REPO).unwrap().landing = b"new-main".as_slice().into();
            at_step(&mut d, &environment, Event::ContinueGoalBranch { task: OTHER, entry: 31 });
            assert!(d.is_ready(), "before the younger reread");
            let (younger, _) = at_call(&mut d, &environment);
            answer_landing(&mut d, &environment, younger, TIP);
            assert_eq!(d.inspection_reservations().as_ref(), &[GOAL], "the younger making took only its own ask");
            at_step(&mut d, &environment, Event::Committed { entry: 31 });
            assert!(!d.is_ready(), "a higher fresh entry waits for the older tip read");
            answer_landing(&mut d, &environment, reread, TIP);
            let mut log = Queue::uncapped();
            let mut calls = Queue::uncapped();
            step(&mut d, &environment, Event::Committed { entry: 30 }, &mut log);
            for branch in [GOAL_BRANCH, other_branch.as_slice()] {
                let mut sent = false;
                for _ in 0_u8..4 {
                    resume(&mut d, &environment, &mut log);
                    while let Some(request) = log.pop() {
                        if let Request::Call { call, op, .. } = request {
                            calls.push((call, op));
                        }
                    }
                    let Some((call, op)) = calls.pop() else { continue };
                    match op {
                        Op::Read(Read::Items { .. }) => {
                            step(
                                &mut d,
                                &environment,
                                Event::Client(skein_forge_client::Event::Answered {
                                    call,
                                    cost: 1,
                                    free: 0,
                                    rate: None,
                                    result: Ok(Answer::Items {
                                        cut: false,
                                        items: Box::new([]),
                                        more: false,
                                        now: environment.now,
                                    }),
                                }),
                                &mut log,
                            );
                            d.reclaim();
                        }
                        Op::Write(Write::CreateBranch { branch: actual, commit }) => {
                            assert_eq!(actual.as_ref(), branch, "{case}: wait order is send order");
                            assert_eq!(commit, TIP);
                            step(
                                &mut d,
                                &environment,
                                Event::Client(skein_forge_client::Event::Answered {
                                    call,
                                    cost: 1,
                                    free: 0,
                                    rate: None,
                                    result: Ok(Answer::Branch(BranchCreation::Created)),
                                }),
                                &mut log,
                            );
                            d.reclaim();
                            sent = true;
                            break;
                        }
                        other @ (Op::Read(_) | Op::Write(_)) => panic!("{case}: unexpected call: {other:?}"),
                    }
                }
                assert!(sent, "{case}: {branch:?} branch sent");
            }
            continue;
        }
        // An asked making owns its room while it reads its fresh tip.
        let refused = at_step(&mut d, &environment, Event::Enqueue { entry: status(31, 9) });
        assert!(refused.contains(&Request::Outcome {
            entry: 31,
            task: 9,
            account: None,
            outcome: skein_forge_client::Outcome::Failed(Error::Busy),
        }));
        let kept = answer_landing(&mut d, &environment, reread, TIP);
        let mut expected = entry();
        expected.number = 30;
        assert!(kept.contains(&Request::Save {
            record: Stored::Entry { entry: expected, held: false },
            release: Some(30),
            read_afresh: None,
        }));
        let asked = at_step(&mut d, &environment, Event::Withdraw { entry: 30 });
        assert_room_ask(&asked, OTHER);
    }
}

/// The operations a batch of requests sends.
fn sent_ops(requests: &[Request]) -> Box<[Op]> {
    let mut ops = skein_lib::List::uncapped();
    for request in requests {
        if let Request::Call { op, .. } = request {
            ops.push(op.clone()).expect("uncapped");
        }
    }
    ops.into_boxed()
}

#[test]
fn a_goal_branch_making_keeps_its_entry_ahead_of_a_later_projection() {
    const PROJECTION: u64 = TAKING + 1;
    let mut d = fresh_with_home_read();
    // The goal's branch is taken while its default-branch tip is still being read: the taking
    // holds its outbox number, so a projection committed after it sends nothing yet.
    take(&mut d);
    let projected =
        outputs(&mut d, Event::Project { entry: PROJECTION, repository: REPO, view: projection::goal_view() });
    let mut staged = None;
    for request in projected {
        if let Request::ProjectionEffect { row, entry, .. } = request {
            staged = Some((row, entry));
        }
    }
    let (row, entry) = staged.expect("projection stages its entry");
    outputs(&mut d, Event::KeepProjection { row, entry });
    outputs(&mut d, Event::Committed { entry: PROJECTION });
    let first = ready(&mut d);
    assert_eq!(
        sent_ops(&first).as_ref(),
        [Op::Read(Read::Branch { branch: GOAL_BRANCH.into() })],
        "only the taking's own read goes out"
    );
    let mut taking = None;
    for request in &first {
        if let Request::Call { call, .. } = request {
            taking = Some(*call);
        }
    }
    let call = taking.expect("the taking's read");
    fixtures::answer(&mut d, call, Err(Error::Missing));
    let (call, _) = fixtures::next_call(&mut d);
    answer_landing(&mut d, &env(), call, TIP);
    outputs(&mut d, Event::Committed { entry: TAKING });
    fixtures::answer_next(&mut d, Ok(Answer::Items { cut: false, items: Box::new([]), more: false, now: env().now }));
    let (call, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Write(Write::CreateBranch { branch: GOAL_BRANCH.into(), commit: TIP }), "the making goes first");
    let sent = fixtures::answer(&mut d, call, Ok(Answer::Branch(BranchCreation::Created)));
    assert!(sent.contains(&made()), "the branch completes first: {sent:?}");
    let later = ready(&mut d);
    assert!(
        !sent_ops(&sent).is_empty() || !sent_ops(&later).is_empty(),
        "then the projection goes on: {sent:?} {later:?}"
    );
}

#[test]
fn an_offered_start_makes_the_branch_without_reading_its_base() {
    let mut d = fresh_with_home_read();
    outputs(
        &mut d,
        Event::HoldGoal { entry: TAKING, task: GOAL, resource: name(GOAL_BRANCH), base: GoalBase::Offered(TIP) },
    );
    let (call, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(Read::Branch { branch: GOAL_BRANCH.into() }));
    // The offer names the commit: the default branch is not read, and the making is kept at it.
    let saved = fixtures::answer(&mut d, call, Err(Error::Missing));
    assert_kept_making(&saved);
    outputs(&mut d, Event::Committed { entry: TAKING });
    fixtures::answer_next(&mut d, Ok(Answer::Items { cut: false, items: Box::new([]), more: false, now: env().now }));
    let (call, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Write(Write::CreateBranch { branch: GOAL_BRANCH.into(), commit: TIP }));
    let made = fixtures::answer(&mut d, call, Ok(Answer::Branch(BranchCreation::Created)));
    assert!(made.contains(&self::made()), "{made:?}");
    assert_eq!(d.close_base(REPO, GOAL_BRANCH, &LIMITS).as_deref(), Some(b"main".as_slice()));
}

#[test]
fn a_goal_branch_started_at_its_read_base_marks_that_tip_caught_up() {
    const READ_TIP: Commit = [9; 32];
    let mut d = fresh_with_home_read();
    for (branch, task, entry, offered, caught_up) in
        [(GOAL_BRANCH, GOAL, TAKING, true, None), (b"temper/8/g8".as_slice(), OTHER, CLOSING, false, Some(READ_TIP))]
    {
        let resource = name(branch);
        let hold = if offered {
            Event::HoldGoal { entry, task, resource: resource.clone(), base: GoalBase::Offered(TIP) }
        } else {
            Event::Hold { entry, task, resource: resource.clone(), from: None }
        };
        outputs(&mut d, hold);
        assert_eq!(d.hold(&resource).expect("a hold before the branch is made").caught_up, None);
        let (call, op) = fixtures::next_call(&mut d);
        assert_eq!(op, Op::Read(Read::Branch { branch: branch.into() }));
        let missing = fixtures::answer(&mut d, call, Err(Error::Missing));
        let saved = if offered {
            missing
        } else {
            let (call, op) = fixtures::next_call(&mut d);
            assert_eq!(op, Op::Read(Read::Branch { branch: b"main".as_slice().into() }));
            answer_landing(&mut d, &env(), call, READ_TIP)
        };
        let mut saved_hold = None;
        for request in &saved {
            if let Request::Save { record: Stored::Hold(hold), .. } = request
                && hold.name == resource
            {
                saved_hold = Some(hold);
            }
        }
        assert_eq!(saved_hold.expect("the making saves its hold").caught_up, caught_up, "offered: {offered}");
    }
}

#[test]
fn taking_an_existing_goal_branch_makes_nothing() {
    let mut d = fresh_with_home_read();
    take(&mut d);
    let answered = fixtures::answer_next(&mut d, Ok(Answer::Commit(TIP)));
    assert_no_making(&answered);
    assert_eq!(d.branch_head(&name(GOAL_BRANCH)), Some(TIP));
    assert_eq!(d.hold(&name(GOAL_BRANCH)).unwrap().writer, None);
    assert!(!d.is_ready());
}

#[test]
fn a_goal_branch_making_that_fails_for_good_says_why() {
    let mut d = fresh();
    let (call, _) = making(&mut d);
    let failed = fixtures::answer(&mut d, call, Err(Error::Forbidden));
    assert!(
        failed.contains(&Request::MakeFailed {
            task: GOAL,
            resource: name(GOAL_BRANCH),
            reason: b"forge refused permission".as_slice().into()
        }),
        "{failed:?}"
    );
    assert_eq!(d.hold(&name(GOAL_BRANCH)).unwrap().writer, None);
}

#[test]
fn a_change_into_a_goal_branch_being_made_reads_it_once_made() {
    use temper_engine_domain_forge_change as change;
    let mut d = fresh();
    outputs(
        &mut d,
        Event::Connection { forge: 1, state: Connection::Connected { id: 7, login: b"bot".as_slice().into() } },
    );
    let (making_call, _) = making(&mut d);
    let mut row = fixtures::opening_row();
    row.base = GOAL_BRANCH.into();
    row.pending = None;
    row.effect = change::EffectResult::None;
    outputs(&mut d, Event::Change { row });
    fixtures::step_change(&mut d);
    let waiting = fixtures::answer_next(&mut d, Ok(Answer::Commit(fixtures::HEAD)));
    assert!(waiting.contains(&Request::ChangeDecision {
        task: fixtures::CHANGE,
        decision: change::Decision::Wait {
            until: Some(Wall::from_nanos(env().wall.as_nanos().saturating_add(LIMITS.change_policy.stall.as_nanos())))
        },
        entry: None,
        evidence: None,
        close_at: None,
        close_refusal: None,
    }));
    let made = fixtures::answer(&mut d, making_call, Ok(Answer::Branch(BranchCreation::Created)));
    assert!(made.contains(&self::made()), "{made:?}");
    let wake = ready(&mut d);
    assert!(wake.contains(&Request::WakeProcedure { task: fixtures::CHANGE }), "{wake:?}");
    fixtures::step_change(&mut d);
    fixtures::answer_next(&mut d, Ok(Answer::Commit(fixtures::HEAD)));
    let (_, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(Read::Branch { branch: GOAL_BRANCH.into() }));
}

#[test]
fn a_change_waiting_for_its_base_to_be_made_is_bounded_by_its_stall() {
    use temper_engine_domain_forge_change as change;
    let mut d = fresh();
    fixtures::connect(&mut d);
    making(&mut d);
    let mut row = fixtures::opening_row();
    row.base = GOAL_BRANCH.into();
    row.pending = None;
    row.effect = change::EffectResult::None;
    let since = row.change.since;
    outputs(&mut d, Event::Change { row });
    fixtures::step_change(&mut d);
    let waiting = fixtures::answer_next(&mut d, Ok(Answer::Commit(fixtures::HEAD)));
    let until = Wall::from_nanos(since.as_nanos().saturating_add(LIMITS.change_policy.stall.as_nanos()));
    assert!(waiting.contains(&Request::ChangeDecision {
        task: fixtures::CHANGE,
        decision: change::Decision::Wait { until: Some(until) },
        entry: None,
        evidence: None,
        close_at: None,
        close_refusal: None,
    }));
    d.wait_change(&env(), fixtures::CHANGE, Some(until));
    let mut later = env();
    let wake = fixtures::advance(&mut d, &mut later, LIMITS.change_policy.stall);
    let mut signalled = false;
    let mut held = false;
    for request in &wake {
        signalled |= *request == Request::WakeProcedure { task: fixtures::CHANGE };
        if let Request::ChangeDecision {
            task: fixtures::CHANGE,
            decision: change::Decision::Hold(change::Cause::Stalled),
            evidence: Some(_),
            ..
        } = request
        {
            held = true;
        }
    }
    assert!(signalled);
    assert!(held, "the read session expires without another forge answer: {wake:?}");
    assert!(matches!(
        d.change(fixtures::CHANGE).expect("change").change.state,
        change::State::Held { hold: change::Hold { cause: change::Cause::Stalled, .. }, .. }
    ));
}

#[test]
fn a_closing_goal_keeps_its_branch_when_no_change_landed_it() {
    for ending in [ReleaseEnding::Done, ReleaseEnding::Failed, ReleaseEnding::Cancelled] {
        let mut d = fresh();
        take(&mut d);
        fixtures::answer_next(&mut d, Ok(Answer::Commit(TIP)));
        let released =
            outputs(&mut d, Event::Release { task: GOAL, root: OTHER, ending, reason: None, entry: CLOSING });
        assert!(
            released.contains(&Request::Up(contract::Up::Effects(contract::effects::Up::Released { task: GOAL }))),
            "{released:?}"
        );
        assert_no_making(&released);
        for request in &released {
            if let Request::Retained { .. } = request {
                panic!("a goal keeps its branch without retaining a hold: {request:?}");
            }
        }
        assert_eq!(d.hold(&name(GOAL_BRANCH)), None);
        assert_eq!(d.branch_head(&name(GOAL_BRANCH)), None);
        assert!(released.contains(&Request::Erase { key: Key::BranchHead(name(GOAL_BRANCH)) }));
    }
}

#[test]
fn a_closing_goal_releases_its_unused_run_branch_without_deleting_it() {
    let run = name(b"temper/7/r7");
    for ending in [ReleaseEnding::Done, ReleaseEnding::Failed, ReleaseEnding::Cancelled] {
        let mut d = fresh();
        take(&mut d);
        fixtures::answer_next(&mut d, Ok(Answer::Commit(TIP)));
        outputs(&mut d, Event::Hold { entry: 0, task: GOAL, resource: run.clone(), from: None });
        assert!(d.hold(&run).is_some(), "the goal's workspace holds its run branch");
        let released =
            outputs(&mut d, Event::Release { task: GOAL, root: OTHER, ending, reason: None, entry: CLOSING });
        assert!(released.contains(&Request::Erase { key: Key::Hold(run.clone()) }), "{released:?}");
        for request in &released {
            if let Request::Call { op: Op::Write(Write::DeleteBranch { .. }), .. } = request {
                panic!("a run branch is released, never deleted: {request:?}");
            }
        }
        assert_eq!(d.hold(&run), None);
    }
}

fn landed_row(head: Option<Commit>) -> ChangeRow {
    let mut row = fixtures::opening_row();
    row.branch = GOAL_BRANCH.into();
    row.pending = None;
    row.effect = temper_engine_domain_forge_change::EffectResult::None;
    row.change.state = temper_engine_domain_forge_change::State::Landed { merge: MERGED, since: env().wall };
    row.result.head = head;
    row
}

fn held_goal_with_change(row: ChangeRow) -> Domain {
    let mut d = fresh_with_home_read();
    take(&mut d);
    fixtures::answer_next(&mut d, Ok(Answer::Commit(TIP)));
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
    d
}

fn release(d: &mut Domain, ending: ReleaseEnding) -> Box<[Request]> {
    outputs(d, Event::Release { task: GOAL, root: OTHER, ending, reason: None, entry: CLOSING })
}

fn assert_kept_goal(d: &mut Domain) {
    let released = release(d, ReleaseEnding::Failed);
    assert!(
        released.contains(&Request::Up(contract::Up::Effects(contract::effects::Up::Released { task: GOAL }))),
        "{released:?}"
    );
    assert!(released.contains(&Request::Erase { key: Key::Hold(name(GOAL_BRANCH)) }), "{released:?}");
    for request in &released {
        if let Request::Retained { .. }
        | Request::Save { record: Stored::Entry { .. }, .. }
        | Request::Call { op: Op::Write(Write::DeleteBranch { .. }), .. } = request
        {
            panic!("a kept goal branch has no delete or retained hold: {request:?}");
        }
    }
    assert_eq!(d.hold(&name(GOAL_BRANCH)), None);
    assert!(!d.is_ready());
}

fn deleting_goal(d: &mut Domain, ending: ReleaseEnding) -> Token {
    let requests = release(d, ending);
    assert!(
        !requests.contains(&Request::Up(contract::Up::Effects(contract::effects::Up::Released { task: GOAL }))),
        "delete must settle first: {requests:?}"
    );
    assert!(d.hold(&name(GOAL_BRANCH)).is_some());
    outputs(d, Event::Committed { entry: CLOSING });
    fixtures::answer_next(d, Ok(Answer::Items { cut: false, items: Box::new([]), more: false, now: env().now }));
    let (call, op) = fixtures::next_call(d);
    assert_eq!(op, Op::Write(Write::DeleteBranch { branch: GOAL_BRANCH.into() }));
    call
}

fn complete_goal_delete(d: &mut Domain, call: Token, result: Result<Answer, Error>) {
    let deleted = fixtures::answer(d, call, result);
    assert!(deleted.contains(&Request::ContinueRelease { task: GOAL }), "{deleted:?}");
    assert_eq!(d.hold(&name(GOAL_BRANCH)), None);
    let released = outputs(d, Event::ContinueRelease { task: GOAL, entry: CLOSING });
    assert!(
        released.contains(&Request::Up(contract::Up::Effects(contract::effects::Up::Released { task: GOAL }))),
        "{released:?}"
    );
}

#[test]
fn a_closing_goal_deletes_its_branch_once_a_change_landed_it_whatever_way_it_ended() {
    for ending in [ReleaseEnding::Done, ReleaseEnding::Failed, ReleaseEnding::Cancelled] {
        let mut d = held_goal_with_change(landed_row(Some(TIP)));
        let call = deleting_goal(&mut d, ending);
        complete_goal_delete(&mut d, call, Ok(Answer::Done));
    }
}

#[test]
fn a_goal_branch_landed_before_or_after_verification_is_deleted() {
    use temper_engine_domain_forge_change as change;
    for state in [
        change::State::Landed { merge: MERGED, since: env().wall },
        change::State::Red { merge: MERGED, since: env().wall },
        change::State::Cleared { merge: MERGED },
        change::State::Uncleared { merge: MERGED },
    ] {
        let mut row = landed_row(Some(TIP));
        row.change.state = state;
        let mut d = held_goal_with_change(row);
        let call = deleting_goal(&mut d, ReleaseEnding::Done);
        complete_goal_delete(&mut d, call, Ok(Answer::Done));
    }
}

#[test]
fn a_closing_goal_keeps_its_branch_moved_past_its_landing() {
    let mut d = held_goal_with_change(landed_row(Some(fixtures::HEAD)));
    assert_kept_goal(&mut d);
    assert_eq!(d.branch_head(&name(GOAL_BRANCH)), None);
}

#[test]
fn a_closing_goal_keeps_its_branch_when_its_tip_is_unknown() {
    for head in [Some(TIP), None] {
        let mut d = held_goal_with_change(landed_row(head));
        d.heads.remove(&name(GOAL_BRANCH));
        assert_kept_goal(&mut d);
    }
}

#[test]
fn a_closing_goal_keeps_its_branch_without_a_matching_landed_change() {
    use temper_engine_domain_forge_change as change;
    let matching = landed_row(Some(TIP));
    let mut other_forge = matching.clone();
    other_forge.repository.forge = 3;
    let mut other_repository = matching.clone();
    other_repository.repository.repository = 3;
    let mut other_branch = matching.clone();
    other_branch.branch = b"temper/7/c7".as_slice().into();
    let mut unlanded = matching.clone();
    unlanded.change.state = change::State::Landing { head: TIP };
    let mut unknown_head = matching;
    unknown_head.result.head = None;
    let cases = [
        Box::new(other_forge),
        Box::new(other_repository),
        Box::new(other_branch),
        Box::new(unlanded),
        Box::new(unknown_head),
    ];
    for row in cases {
        let mut d = held_goal_with_change(*row);
        assert_kept_goal(&mut d);
    }
}

#[test]
fn a_goal_branchs_refused_delete_fails_the_release() {
    let mut d = held_goal_with_change(landed_row(Some(TIP)));
    let call = deleting_goal(&mut d, ReleaseEnding::Done);
    let failed = fixtures::answer(&mut d, call, Err(Error::Protected));
    let mut release_failed = false;
    for request in &failed {
        if let Request::ReleaseFailed { task: GOAL, .. } = request {
            release_failed = true;
        }
    }
    assert!(release_failed, "{failed:?}");
    assert!(
        !failed.contains(&Request::Up(contract::Up::Effects(contract::effects::Up::Released { task: GOAL }))),
        "{failed:?}"
    );
    assert!(d.hold(&name(GOAL_BRANCH)).is_some());
}

#[test]
fn a_goal_branch_already_gone_completes_its_release() {
    let mut d = held_goal_with_change(landed_row(Some(TIP)));
    let call = deleting_goal(&mut d, ReleaseEnding::Done);
    complete_goal_delete(&mut d, call, Err(Error::Missing));
}

const ONE_READ: u32 = 1; // The first goal fills the client's read table.
const TWO_READS: u32 = 2; // Both goals' reads fit at once.
const READ_ATTEMPTS: u32 = 1; // The first transport refusal reaches the connector.
const FIRST_GOAL: u64 = 6;
const FIRST_GOAL_BRANCH: &[u8] = b"temper/6/g6";
const FIRST_REPO: skein_forge::api::Repository = skein_forge::api::Repository { forge: REPO.forge, repository: 1 };

fn restore_goal(d: &mut Domain, env: &Env<Limits>, task: u64, name: Name) {
    at_step(
        d,
        env,
        Event::Restore {
            record: Stored::Hold(Hold {
                name,
                task,
                writer: None,
                beside: None,
                caught_up: None,
                start_head: None,
                dot_goal: DotGoal::Unrecorded,
                design_writers: Box::new([]),
                drift: None,
            }),
        },
    );
}

fn restart_makings(read_room: u32) -> (Domain, Env<Limits>) {
    let mut env = env();
    env.limits.client.pending = read_room;
    env.limits.client.calls = read_room;
    env.limits.client.read_attempts = READ_ATTEMPTS;
    let mut d = domain_with_limits(&env.limits);
    for repository in [adopted(), Repository { provider: FIRST_REPO, home: false, ..adopted() }] {
        at_step(&mut d, &env, Event::Restore { record: Stored::Repository(repository) });
    }
    restore_goal(&mut d, &env, FIRST_GOAL, Name { repository: FIRST_REPO.repository, ..name(FIRST_GOAL_BRANCH) });
    restore_goal(&mut d, &env, GOAL, name(GOAL_BRANCH));
    at_step(
        &mut d,
        &env,
        Event::Restore { record: Stored::BranchHead(BranchHead { name: name(GOAL_BRANCH), commit: TIP, owned: true }) },
    );
    fixtures::connect(&mut d);
    at_step(&mut d, &env, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    at_step(&mut d, &env, Event::CatchUp);
    (d, env)
}

#[test]
fn restart_finishes_while_a_making_waits_for_read_room() {
    let (mut d, env) = restart_makings(ONE_READ);
    let answered = at_answer(&mut d, &env, Ok(Answer::Commit(TIP)));
    assert!(
        answered.contains(&Request::Up(contract::Up::Lifecycle(contract::lifecycle::Up::Done {
            stage: RestartStage::ReadAfresh
        }))),
        "{answered:?}"
    );
    assert!(d.repository_fresh(REPO));
    assert!(d.goal_branch_waiting(&name(GOAL_BRANCH)));

    let (call, op) = at_call(&mut d, &env);
    assert_eq!(op, Op::Read(Read::Branch { branch: GOAL_BRANCH.into() }));
    let missing = at_answer_call(&mut d, &env, call, Err(Error::Missing));
    assert!(missing.contains(&Request::ContinueGoalBranch { task: GOAL }), "{missing:?}");
    let (call, op) = send_restarted_making(&mut d, &env);
    assert_eq!(op, Op::Write(Write::CreateBranch { branch: GOAL_BRANCH.into(), commit: TIP }));
    let made = at_answer_call(&mut d, &env, call, Ok(Answer::Branch(BranchCreation::Created)));
    assert!(made.contains(&self::made()), "{made:?}");
}

fn missing_after_read_room_frees() -> (Domain, Env<Limits>) {
    let (mut d, env) = restart_makings(ONE_READ);
    at_answer(&mut d, &env, Ok(Answer::Commit(TIP)));
    at_answer(&mut d, &env, Err(Error::Missing));
    (d, env)
}

fn send_restarted_making(d: &mut Domain, env: &Env<Limits>) -> (Token, Op) {
    at_step(d, env, Event::ContinueGoalBranch { task: GOAL, entry: TAKING });
    let (call, _) = at_call(d, env);
    answer_landing(d, env, call, TIP);
    at_step(d, env, Event::Committed { entry: TAKING });
    at_answer(d, env, Ok(Answer::Items { cut: false, items: Box::new([]), more: false, now: env.now }));
    at_call(d, env)
}

fn finish_restarted_making(d: &mut Domain, env: &Env<Limits>) -> Box<[Request]> {
    let (call, _) = send_restarted_making(d, env);
    at_answer_call(d, env, call, Ok(Answer::Branch(BranchCreation::Created)))
}

#[test]
fn repository_finishes_while_a_making_waits_for_read_room() {
    let (d, _) = restart_makings(ONE_READ);
    assert!(d.repository_fresh(REPO));
    assert!(!d.repository_fresh(FIRST_REPO));
    assert!(!d.fresh_reads_in());
}

#[test]
fn only_out_making_reads_appear_in_catch_up() {
    for (room, count, words) in [
        (ONE_READ, ONE_READ, b"1 goal branch (task 6)".as_slice()),
        (TWO_READS, TWO_READS, b"2 goal branches (task 6, task 7)".as_slice()),
    ] {
        let (d, _) = restart_makings(room);
        assert_eq!(d.catching_up(REPO.forge).expect("a making's read is out").goal_branches, count);
        assert_eq!(d.restart_waits(RestartStage::ReadAfresh).as_ref(), words);
    }
}

#[test]
fn restart_does_not_wait_for_a_makings_forge() {
    for error in [Error::Unavailable, Error::Timeout, Error::NotConnected] {
        let (mut d, env) = restart_makings(TWO_READS);
        let (first, _) = at_call(&mut d, &env);
        at_answer(&mut d, &env, Err(error));
        assert!(d.repository_fresh(REPO), "{error:?}");
        let answered = at_answer_call(&mut d, &env, first, Ok(Answer::Commit(TIP)));
        assert!(
            answered.contains(&Request::Up(contract::Up::Lifecycle(contract::lifecycle::Up::Done {
                stage: RestartStage::ReadAfresh
            }))),
            "{answered:?}"
        );
        assert!(d.goal_branch_waiting(&name(GOAL_BRANCH)));
    }
}

#[test]
fn a_change_waits_for_making_after_read_afresh() {
    use temper_engine_domain_forge_change as change;
    let (mut d, env) = missing_after_read_room_frees();
    let mut row = fixtures::opening_row();
    row.base = GOAL_BRANCH.into();
    row.pending = None;
    row.effect = change::EffectResult::None;
    at_step(&mut d, &env, Event::Change { row });
    at_step(&mut d, &env, fixtures::change_step());
    let waiting = at_answer(&mut d, &env, Ok(Answer::Commit(fixtures::HEAD)));
    let until = Wall::from_nanos(env.wall.as_nanos().saturating_add(env.limits.change_policy.stall.as_nanos()));
    assert!(waiting.contains(&Request::ChangeDecision {
        task: fixtures::CHANGE,
        decision: change::Decision::Wait { until: Some(until) },
        entry: None,
        evidence: None,
        close_at: None,
        close_refusal: None,
    }));

    finish_restarted_making(&mut d, &env);
    let mut woke = Queue::uncapped();
    resume(&mut d, &env, &mut woke);
    let mut change_woke = false;
    for request in &woke {
        change_woke |= *request == Request::WakeProcedure { task: fixtures::CHANGE };
    }
    assert!(change_woke);
}

const DESIGN_ATTEMPT: u64 = 1;

fn claim_design(d: &mut Domain, env: &Env<Limits>) -> Box<[Request]> {
    at_step(
        d,
        env,
        Event::Claim {
            task: GOAL,
            attempt: DESIGN_ATTEMPT,
            writes: Box::new([]),
            designs: Box::new([name(GOAL_BRANCH)]),
            holders: Box::new([]),
        },
    )
}

#[test]
fn a_design_claim_waits_for_making_after_read_afresh() {
    let (mut d, env) = missing_after_read_room_frees();
    let refused = claim_design(&mut d, &env);
    assert!(refused.contains(&Request::Refused { task: GOAL }), "{refused:?}");

    finish_restarted_making(&mut d, &env);
    claim_design(&mut d, &env);
    assert_eq!(
        d.hold(&name(GOAL_BRANCH)).unwrap().design_writers.as_ref(),
        &[DesignWriter { task: GOAL, attempt: DESIGN_ATTEMPT, rereading: false }]
    );
}

#[test]
fn a_goal_workspace_waits_for_making_after_read_afresh() {
    for (modify, start) in
        [(false, items::Start::Branch(GOAL_BRANCH.into())), (true, items::Start::Base(GOAL_BRANCH.into()))]
    {
        let (mut d, env) = missing_after_read_room_frees();
        let seed = items::Seed {
            project: adopted().project,
            modify,
            task: GOAL,
            parent: None,
            repository: REPO,
            run_branch: b"temper/7/r7".as_slice().into(),
            saved_branch: None,
        };
        assert!(d.goal_workspace_waiting(GOAL, modify));
        assert!(d.workspace_item(seed.clone()).is_none());

        finish_restarted_making(&mut d, &env);
        assert!(!d.goal_workspace_waiting(GOAL, modify));
        assert_eq!(d.workspace_item(seed).expect("goal workspace ready").start, start);
    }
}

#[test]
fn a_producer_workspace_waits_for_its_goal_branch() {
    use temper_engine_domain_forge_change as change;
    const SAVED: &[u8] = b"temper/8/s8";
    const CHANGE_BRANCH: &[u8] = b"temper/51";
    for (branch, base, early, saved_branch, start) in [
        (GOAL_BRANCH, b"main".as_slice(), change::Early::None, None, items::Start::Branch(GOAL_BRANCH.into())),
        (
            CHANGE_BRANCH,
            GOAL_BRANCH,
            change::Early::Started(Box::new([])),
            Some(Box::from(SAVED)),
            items::Start::Merge { branch: SAVED.into(), base: TIP },
        ),
    ] {
        let (mut d, env) = missing_after_read_room_frees();
        let mut row = fixtures::opening_row();
        row.pending = None;
        row.branch = branch.into();
        row.base = base.into();
        row.change.early = early;
        row.change.state = change::State::Producing { requested: true };
        row.delegate = Some((OTHER, change::Delegate::Produce));
        at_step(&mut d, &env, Event::Restore { record: Stored::Change(Box::new(row)) });
        let seed = items::Seed {
            project: adopted().project,
            modify: true,
            task: OTHER,
            parent: Some(fixtures::CHANGE),
            repository: REPO,
            run_branch: b"temper/8/r8".as_slice().into(),
            saved_branch,
        };
        assert!(d.producer_workspace_waiting(OTHER, fixtures::CHANGE));
        assert!(d.workspace_item(seed.clone()).is_none());
        finish_restarted_making(&mut d, &env);
        assert!(!d.producer_workspace_waiting(OTHER, fixtures::CHANGE));
        assert_eq!(d.workspace_item(seed).expect("producer workspace ready").start, start);
    }
}

#[test]
fn goal_release_waits_to_judge_its_branchs_head() {
    let (mut d, env) = restart_makings(ONE_READ);
    at_answer(&mut d, &env, Ok(Answer::Commit(TIP)));
    at_step(&mut d, &env, Event::Restore { record: Stored::Change(Box::new(landed_row(Some(TIP)))) });
    let released = release(&mut d, ReleaseEnding::Done);
    assert_eq!(d.releases.get(&GOAL).expect("release still pending").pending, None, "{released:?}");

    let found = at_answer(&mut d, &env, Ok(Answer::Commit(TIP)));
    assert!(found.contains(&Request::ContinueRelease { task: GOAL }), "{found:?}");
    at_step(&mut d, &env, Event::ContinueRelease { task: GOAL, entry: CLOSING });
    assert_eq!(d.releases.get(&GOAL).expect("delete kept").pending, Some((CLOSING, Some(name(GOAL_BRANCH)))));
}

#[test]
fn completing_a_making_wakes_the_goals_closer() {
    use jig_domain_core_vocabulary::waits::{AtBound, ReportedBound, WaitKind, WaitObject};
    const CLOSER: u64 = 9;
    let (mut d, env) = missing_after_read_room_frees();
    let row = closer::closer(CLOSER, GOAL, false);
    at_step(&mut d, &env, Event::Closer { row });
    let parked = at_step(&mut d, &env, Event::ParkCloser { task: CLOSER, wait: CloserPark::Making(name(GOAL_BRANCH)) });
    let [wait] = wait_report(&parked, CLOSER).expect("goal branch making wait") else { panic!("one closer wait") };
    assert_eq!(
        wait.object,
        WaitObject::Procedure {
            step: temper_client_protocol_wire::waits::CLOSER_MAKING,
            things: skein_lib::List::with_capacity(0),
        }
    );
    assert_eq!(wait.since, env.wall);
    assert_eq!(wait.kind, WaitKind::Step);
    assert_eq!(wait.bound, ReportedBound::Figure(AtBound::Hold));
    let made = finish_restarted_making(&mut d, &env);
    assert!(made.contains(&Request::WakeProcedure { task: CLOSER }), "{made:?}");
    assert_eq!(wait_report(&made, CLOSER), Some([].as_slice()));
}

#[test]
fn a_goal_branch_found_missing_after_restart_is_asked_as_its_read_ends() {
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    outputs(
        &mut d,
        Event::Restore {
            record: Stored::Hold(Hold {
                beside: None,
                caught_up: None,
                start_head: None,
                dot_goal: DotGoal::Unrecorded,
                design_writers: Box::new([]),
                name: name(GOAL_BRANCH),
                task: GOAL,
                writer: None,
                drift: None,
            }),
        },
    );
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    let started = outputs(&mut d, Event::CatchUp);
    assert!(started.contains(&Request::Up(contract::Up::Lifecycle(contract::lifecycle::Up::Done {
        stage: RestartStage::Settled
    }))));
    let missing = fixtures::answer_next(&mut d, Err(Error::Missing));
    assert!(
        missing.contains(&Request::Up(contract::Up::Lifecycle(contract::lifecycle::Up::Done {
            stage: RestartStage::ReadAfresh
        }))),
        "{missing:?}"
    );
    assert_no_making(&missing);
    assert!(missing.contains(&Request::ContinueGoalBranch { task: GOAL }), "{missing:?}");
    outputs(&mut d, Event::ContinueGoalBranch { task: GOAL, entry: TAKING });
    let (call, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(Read::Branch { branch: b"main".as_slice().into() }));
    assert_kept_making(&answer_landing(&mut d, &env(), call, TIP));
    assert_eq!(d.hold(&name(GOAL_BRANCH)).unwrap().writer, Some(Writer::Entry(TAKING)));
    // Restart twice after the entry committed but before its first attempt.
    for _ in 0_u8..2 {
        d = restored_making(entry(), false);
    }
    fixtures::answer_next(&mut d, Ok(Answer::Items { cut: false, items: Box::new([]), more: false, now: env().now }));
    let (call, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Write(Write::CreateBranch { branch: GOAL_BRANCH.into(), commit: TIP }));
    assert!(fixtures::answer(&mut d, call, Ok(Answer::Branch(BranchCreation::Created))).contains(&made()));
}

fn restored_making(entry: skein_forge_client::Entry, held: bool) -> Domain {
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    outputs(
        &mut d,
        Event::Restore {
            record: Stored::Hold(Hold {
                name: name(GOAL_BRANCH),
                task: GOAL,
                writer: Some(Writer::Entry(TAKING)),
                beside: None,
                caught_up: None,
                start_head: None,
                dot_goal: DotGoal::Unrecorded,
                design_writers: Box::new([]),
                drift: None,
            }),
        },
    );
    outputs(&mut d, Event::Restore { record: Stored::Entry { entry, held } });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);
    fixtures::answer_next(&mut d, Err(Error::Missing));

    d
}

#[test]
fn a_restored_goal_branch_not_found_past_its_deadline_is_made_again() {
    let mut attempted = entry();
    attempted.start = held_issue().start;
    attempted.attempt = held_issue().attempt;
    attempted.failures = 1;
    let mut d = restored_making(attempted.clone(), false);
    for restart in 0_u8..2 {
        if restart != 0 {
            d = restored_making(attempted.clone(), false);
        }
        let missing = fixtures::answer_next(&mut d, Err(Error::Missing));
        for request in &missing {
            if let Request::MakeFailed { .. } | Request::Outcome { outcome: skein_forge_client::Outcome::Held, .. } =
                request
            {
                panic!("a goal is not held for a missing branch: {request:?}");
            }
        }
        // The connector reads again before remaking. A second restart cuts
        // after this save and before the remade entry's first attempt.
        let remade = fixtures::answer_next(&mut d, Err(Error::Missing));
        assert!(
            remade.contains(&Request::Save {
                read_afresh: None,
                release: None,
                record: Stored::Entry { entry: attempted.clone(), held: false },
            }),
            "{remade:?}"
        );
    }
    // Remake looks first too; it retains the old entry's commit.
    fixtures::answer_next(&mut d, Err(Error::Missing));
    let (call, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Write(Write::CreateBranch { branch: GOAL_BRANCH.into(), commit: TIP }));
    let made = fixtures::answer(&mut d, call, Ok(Answer::Branch(BranchCreation::Created)));
    assert!(made.contains(&self::made()), "{made:?}");
    assert_eq!(d.hold(&name(GOAL_BRANCH)).unwrap().writer, None);
    // A crash can also retain the connector's held entry before its reread.
    let mut d = restored_making(attempted, true);
    fixtures::answer_next(&mut d, Err(Error::Missing));
    let (call, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Write(Write::CreateBranch { branch: GOAL_BRANCH.into(), commit: TIP }));
    assert!(fixtures::answer(&mut d, call, Ok(Answer::Branch(BranchCreation::Created))).contains(&self::made()));
}

#[test]
fn a_restored_goal_branch_found_at_its_commit_is_made_and_at_another_fails() {
    for after_held in [false, true] {
        for found in [TIP, fixtures::HEAD] {
            let mut attempted = entry();
            attempted.start = held_issue().start;
            attempted.attempt = held_issue().attempt;
            let mut d = restored_making(attempted, false);
            if after_held {
                fixtures::answer_next(&mut d, Err(Error::Missing));
            }
            let requests = fixtures::answer_next(&mut d, Ok(Answer::Commit(found)));
            if found == TIP {
                assert!(
                    requests.contains(&Request::Outcome {
                        entry: TAKING,
                        task: GOAL,
                        account: None,
                        outcome: skein_forge_client::Outcome::Made {
                            made: skein_forge_client::Made::Branch(TIP),
                            found: true
                        },
                    }),
                    "{requests:?}"
                );
                assert_eq!(d.branch_head(&name(GOAL_BRANCH)), Some(TIP));
            } else {
                assert!(
                    requests.contains(&Request::MakeFailed {
                        task: GOAL,
                        resource: name(GOAL_BRANCH),
                        reason: b"target already exists".as_slice().into(),
                    }),
                    "{requests:?}"
                );
            }
            assert_eq!(d.hold(&name(GOAL_BRANCH)).unwrap().writer, None);
        }
    }
}

fn at_step(d: &mut Domain, env: &Env<Limits>, event: Event) -> Box<[Request]> {
    if let Event::Restore { .. } = &event {
        d.restore_begin(Wall::EPOCH);
    }
    let mut out = Queue::uncapped();
    step(d, env, event, &mut out);
    let mut requests = skein_lib::List::with_capacity(out.len());
    while let Some(request) = out.pop() {
        requests.push(request).unwrap();
    }
    requests.into_boxed()
}
fn at_call(d: &mut Domain, env: &Env<Limits>) -> (Token, Op) {
    let mut out = Queue::uncapped();
    for _ in 0_u8..2 {
        resume(d, env, &mut out);
        while let Some(request) = out.pop() {
            if let Request::Call { call, op, .. } = request {
                return (call, op);
            }
        }
    }
    panic!("one goal branch call at {:?}, ready={}, due={:?}", env.now, d.is_ready(), d.next_deadline());
}
fn at_answer(d: &mut Domain, env: &Env<Limits>, result: Result<Answer, Error>) -> Box<[Request]> {
    let (call, _) = at_call(d, env);
    at_answer_call(d, env, call, result)
}
fn at_answer_call(d: &mut Domain, env: &Env<Limits>, call: Token, result: Result<Answer, Error>) -> Box<[Request]> {
    let requests = at_step(
        d,
        env,
        Event::Client(skein_forge_client::Event::Answered { free: 0, rate: None, call, cost: 1, result }),
    );
    d.reclaim();
    requests
}

#[test]
fn goal_branch_reads_wait_out_an_outage_with_capped_backoff_reset_by_an_answer() {
    for (error, waits) in [
        (Error::Unavailable, &[1, 2][..]),
        (Error::Unavailable, &[1, 2, 4, 8, 16, 32, 40, 40][..]),
        (Error::Timeout, &[1, 2, 4, 8, 16, 32, 40, 40][..]),
    ] {
        let mut env = env();
        env.limits.client.read_attempts = 1;
        let mut d = domain_with_limits(&env.limits);
        at_step(&mut d, &env, Event::Restore { record: Stored::Repository(adopted()) });
        at_step(&mut d, &env, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        at_step(&mut d, &env, Event::CatchUp);
        fixtures::settle_home_reads(&mut d, &env, TIP);

        at_step(&mut d, &env, Event::Hold { entry: TAKING, task: GOAL, resource: name(GOAL_BRANCH), from: None });
        for seconds in waits {
            let requests = at_answer(&mut d, &env, Err(error));
            assert_no_making(&requests);
            assert!(!d.is_ready());
            let due = env.now.saturating_add(Duration::from_secs(*seconds));
            assert_eq!(d.next_deadline(), Some(due));
            env.now = due;
            let mut out = Queue::uncapped();
            fire(&mut d, &env, &mut out);
        }
        // Missing answers the branch read and resets the wait for the default tip.
        let requests = at_answer(&mut d, &env, Err(Error::Missing));
        assert_no_making(&requests);
        let requests = at_answer(&mut d, &env, Err(error));
        assert_no_making(&requests);
        assert_eq!(d.next_deadline(), Some(env.now.saturating_add(CLIENT.backoff)));
        env.now = env.now.saturating_add(CLIENT.backoff);
        let mut out = Queue::uncapped();
        fire(&mut d, &env, &mut out);
        let (call, _) = at_call(&mut d, &env);
        assert_kept_making(&answer_landing(&mut d, &env, call, TIP));
    }
}

#[test]
fn a_goal_branch_making_reads_past_a_restored_default_tip() {
    const CURRENT: Commit = [5; 32];
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    outputs(
        &mut d,
        Event::Restore { record: Stored::BranchHead(BranchHead { name: name(b"main"), commit: TIP, owned: false }) },
    );
    restore_done(&mut d);
    fixtures::settle_home_reads(&mut d, &env(), CURRENT);
    take(&mut d);
    let missing = fixtures::answer_next(&mut d, Err(Error::Missing));
    assert_no_making(&missing);
    let (call, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(Read::Branch { branch: b"main".as_slice().into() }));
    let made = answer_landing(&mut d, &env(), call, CURRENT);
    let mut expected = entry();
    expected.effect.write = Write::CreateBranch { branch: GOAL_BRANCH.into(), commit: CURRENT };
    assert!(
        made.contains(&Request::Save {
            release: Some(TAKING),
            read_afresh: None,
            record: Stored::Entry { entry: expected, held: false }
        }),
        "{made:?}"
    );
    assert!(!d.is_ready(), "the effect still waits for its durable commit");
}

#[test]
fn a_goal_branch_read_failure_names_the_resource_and_forge_answer() {
    for read_default in [false, true] {
        let mut d = fresh();
        take(&mut d);
        if read_default {
            fixtures::answer_next(&mut d, Err(Error::Missing));
        }
        let failed = fixtures::answer_next(&mut d, Err(Error::Forbidden));
        assert!(
            failed.contains(&Request::MakeFailed {
                task: GOAL,
                resource: name(GOAL_BRANCH),
                reason: b"forge refused permission".as_slice().into()
            }),
            "{failed:?}"
        );
        assert!(d.hold(&name(GOAL_BRANCH)).is_some());
    }
}

#[test]
fn a_goal_branch_taking_blocks_a_writer_during_its_reads() {
    let mut d = fresh();
    take(&mut d);
    assert_eq!(
        outputs(
            &mut d,
            Event::Claim {
                designs: Box::new([]),
                task: OTHER,
                attempt: 1,
                writes: Box::new([name(GOAL_BRANCH)]),
                holders: Box::new([GOAL])
            }
        )
        .as_ref(),
        &[Request::Taken { task: OTHER, resource: name(GOAL_BRANCH), by: GOAL }]
    );
    fixtures::answer_next(&mut d, Ok(Answer::Commit(TIP)));
    outputs(
        &mut d,
        Event::Claim {
            designs: Box::new([]),
            task: OTHER,
            attempt: 1,
            writes: Box::new([name(GOAL_BRANCH)]),
            holders: Box::new([GOAL]),
        },
    );
    assert_eq!(d.hold(&name(GOAL_BRANCH)).unwrap().writer, Some(Writer::Run { task: OTHER, attempt: 1 }));
}

#[test]
fn a_goal_branch_taking_waits_for_its_forge_to_connect() {
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(Repository { home: false, ..adopted() }) });
    restore_done(&mut d);
    take(&mut d);
    let (call, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(Read::Branch { branch: GOAL_BRANCH.into() }));
    fixtures::answer(&mut d, call, Err(Error::NotConnected));
    assert!(!d.is_ready());
    outputs(
        &mut d,
        Event::Connection {
            forge: REPO.forge,
            state: Connection::Connected { id: GOAL, login: b"bot".as_slice().into() },
        },
    );
    ready(&mut d);
    let (call, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(Read::Branch { branch: GOAL_BRANCH.into() }));
    let found = fixtures::answer(&mut d, call, Ok(Answer::Commit(TIP)));
    assert_no_making(&found);
    fixtures::settle_home_reads(&mut d, &env(), TIP);
    assert!(d.repository_revision(REPO).is_some(), "the queued startup read runs after connection");
}

#[test]
fn a_goal_branch_making_restored_before_sending_keeps_its_taking_entry() {
    let mut before = fresh();
    let saved = missing(&mut before);
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    for request in saved {
        if let Request::Save { record, .. } = request {
            outputs(&mut d, Event::Restore { record });
        }
    }
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);
    let missing = fixtures::answer_next(&mut d, Err(Error::Missing));
    assert!(missing.contains(&Request::Up(contract::Up::Lifecycle(contract::lifecycle::Up::Done {
        stage: RestartStage::ReadAfresh
    }))));
    assert_no_making(&missing);

    fixtures::answer_next(&mut d, Ok(Answer::Items { cut: false, items: Box::new([]), more: false, now: env().now }));
    let (call, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Write(Write::CreateBranch { branch: GOAL_BRANCH.into(), commit: TIP }));
    let made = fixtures::answer(&mut d, call, Ok(Answer::Branch(BranchCreation::Created)));
    assert!(made.contains(&self::made()), "{made:?}");
    assert_eq!(d.hold(&name(GOAL_BRANCH)).unwrap().writer, None);
    assert_eq!(d.dot_goal(&name(GOAL_BRANCH)), DotGoal::Documents);
}

const MERGING: u64 = 23;
const MERGED: Commit = [9; 32];
const MERGE_CALLS: u32 = 8; // Inbox, pull and branch reads, merge, then its proof.

fn merge_into_goal(d: &mut Domain) -> Box<[Request]> {
    let mut row = fixtures::opening_row();
    row.base = GOAL_BRANCH.into();
    row.pull = Some(1);
    row.pending = Some(MERGING);
    row.change.state = temper_engine_domain_forge_change::State::Landing { head: fixtures::HEAD };
    d.changes.insert(row.task, row).expect("fixture change");
    let mut entry = entry();
    entry.number = MERGING;
    entry.task = fixtures::CHANGE;
    entry.effect = skein_forge_client::Effect {
        write: Write::Merge { number: 1, head: fixtures::HEAD, how: skein_forge::api::MergeHow::Style },
        condition: skein_forge_client::Condition::Merge { base: GOAL_BRANCH.into() },
    };
    outputs(d, Event::Enqueue { entry });
    outputs(d, Event::Committed { entry: MERGING });
    let mut merged = false;
    for _ in 0..MERGE_CALLS {
        let (call, op) = fixtures::next_call(d);
        let answer = match op {
            Op::Read(Read::Items { .. }) => {
                Answer::Items { cut: false, items: Box::new([]), more: false, now: env().now }
            }
            Op::Read(Read::Branch { branch }) if branch.as_ref() == GOAL_BRANCH => Answer::Commit(TIP),
            Op::Read(Read::Branch { branch }) if branch.as_ref() == b"temper/51" => Answer::Commit(fixtures::HEAD),
            Op::Read(Read::Pull { number: 1, ci: false }) => {
                let mut pull = fixtures::open_pull();
                pull.base = GOAL_BRANCH.into();
                if merged {
                    pull.state = skein_forge::api::State::Closed;
                    pull.merged = Some(MERGED);
                }
                Answer::Pull(pull)
            }
            Op::Write(Write::Merge { head, .. }) => {
                assert_eq!(head, fixtures::HEAD);
                merged = true;
                Answer::Merged(MERGED)
            }
            other @ (Op::Read(_) | Op::Write(_)) => panic!("unexpected goal merge call: {other:?}"),
        };
        let requests = fixtures::answer(d, call, Ok(answer));
        if requests.contains(&Request::Outcome {
            entry: MERGING,
            task: fixtures::CHANGE,
            account: None,
            outcome: skein_forge_client::Outcome::Made { made: skein_forge_client::Made::Merged(MERGED), found: false },
        }) {
            assert!(merged, "outcome follows the merge write");
            return requests;
        }
    }
    panic!("goal merge did not settle")
}

#[test]
fn a_merge_into_a_held_goal_branch_saves_its_head_whatever_the_previous_record() {
    for owned in [Some(true), Some(false), None] {
        let mut d = fresh();
        take(&mut d);
        fixtures::answer_next(&mut d, Ok(Answer::Commit(TIP)));
        if let Some(owned) = owned {
            d.heads.get_mut(&name(GOAL_BRANCH)).expect("goal head").owned = owned;
        } else {
            d.heads.remove(&name(GOAL_BRANCH));
        }
        let requests = merge_into_goal(&mut d);
        let advanced = BranchHead { name: name(GOAL_BRANCH), commit: MERGED, owned: true };
        assert!(
            requests.contains(&Request::Save {
                read_afresh: None,
                release: None,
                record: Stored::BranchHead(advanced.clone())
            }),
            "owned={owned:?}: {requests:?}"
        );
        assert_eq!(d.heads.get(&name(GOAL_BRANCH)), Some(&advanced), "owned={owned:?}");
        for request in &requests {
            if let Request::Save { record: Stored::BranchHead(head), .. } = request {
                assert_eq!(head, &advanced);
            }
        }
        let mut landing = fixtures::opening_row();
        landing.task = OTHER;
        landing.change.task = OTHER;
        landing.branch = GOAL_BRANCH.into();
        landing.pending = None;
        landing.effect = temper_engine_domain_forge_change::EffectResult::None;
        landing.change.state = temper_engine_domain_forge_change::State::Checking { head: TIP };
        landing.change.last_head = Some(TIP);
        outputs(&mut d, Event::Change { row: landing });
        fixtures::connect(&mut d);
        held_branch::step_at_head_for(&mut d, OTHER, MERGED);
        assert_eq!(
            d.change(OTHER).unwrap().change.state,
            temper_engine_domain_forge_change::State::Checking { head: MERGED }
        );
        assert_eq!(d.change(OTHER).unwrap().drift, None);
    }
}

#[test]
fn a_merge_into_a_watched_goal_branch_saves_the_clients_advanced_tip() {
    let mut d = fresh();
    take(&mut d);
    fixtures::answer_next(&mut d, Ok(Answer::Commit(TIP)));
    outputs(&mut d, Event::Names { task: GOAL, resources: Box::new([name(GOAL_BRANCH)]) });
    let (call, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(Read::Branch { branch: GOAL_BRANCH.into() }));
    let watched = fixtures::answer(&mut d, call, Ok(Answer::Commit(TIP)));
    assert_saved_goal_tip(&watched, TIP);
    let requests = merge_into_goal(&mut d);
    assert_saved_goal_tip(&requests, MERGED);
}

#[test]
fn a_merge_beside_a_design_writer_leaves_its_next_admitted_push_owned() {
    let mut d = watched_design_goal();
    merge_into_goal(&mut d);
    assert_eq!(d.branch_head(&name(GOAL_BRANCH)), Some(MERGED));
    assert_eq!(d.hold(&name(GOAL_BRANCH)).unwrap().writer, None);
    admit_design(&mut d, MERGED);
    assert_no_goal_drift(&observe_goal(&mut d, DESIGN, 7));
    finish_design(&mut d);
    assert_goal_head(&d, DESIGN);
}

#[test]
fn a_keep_read_started_before_a_merge_reads_g_again() {
    let mut d = watched_design_goal();
    let merge = delayed_goal_merge(&mut d);
    let (stale, op) = goal_read(&mut d);
    assert_eq!(op, Op::Read(Read::Branch { branch: GOAL_BRANCH.into() }));
    finish_goal_merge(&mut d, merge);
    assert_no_goal_drift(&fixtures::answer(&mut d, stale, Ok(Answer::Commit(TIP))));
    let (fresh, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(Read::Branch { branch: GOAL_BRANCH.into() }));
    assert_no_goal_drift(&fixtures::answer(&mut d, fresh, Ok(Answer::Commit(MERGED))));
    finish_design(&mut d);
    assert_goal_head(&d, MERGED);
}

fn assert_saved_goal_tip(requests: &[Request], tip: Commit) {
    let resource =
        skein_forge_client::Resource { repository: REPO, what: skein_forge_client::What::Branch(GOAL_BRANCH.into()) };
    let mut saved = false;
    for request in requests {
        if let Request::Save { record: Stored::Client(skein_forge_client::Stored::Live(row)), .. } = request
            && row.watch.resource == resource
        {
            assert_eq!(row.cached.tip, Some(tip));
            saved = true;
        }
    }
    assert!(saved, "the client's advanced tip is durable: {requests:?}");
}

const DESIGN: Commit = [8; 32];

fn watched_design_goal() -> Domain {
    let mut d = fresh();
    take(&mut d);
    fixtures::answer_next(&mut d, Ok(Answer::Commit(TIP)));
    outputs(&mut d, Event::Names { task: GOAL, resources: Box::new([name(GOAL_BRANCH)]) });
    fixtures::answer_next(&mut d, Ok(Answer::Commit(TIP)));
    outputs(
        &mut d,
        Event::Claim {
            task: GOAL,
            attempt: 3,
            writes: Box::new([]),
            designs: Box::new([name(GOAL_BRANCH)]),
            holders: Box::new([]),
        },
    );
    d
}

fn enqueue_goal_merge(d: &mut Domain) {
    let mut row = fixtures::opening_row();
    row.base = GOAL_BRANCH.into();
    row.pull = Some(1);
    row.pending = Some(MERGING);
    row.change.state = temper_engine_domain_forge_change::State::Landing { head: fixtures::HEAD };
    d.changes.insert(row.task, row).expect("fixture change");
    let mut entry = entry();
    entry.number = MERGING;
    entry.task = fixtures::CHANGE;
    entry.effect = skein_forge_client::Effect {
        write: Write::Merge { number: 1, head: fixtures::HEAD, how: skein_forge::api::MergeHow::Style },
        condition: skein_forge_client::Condition::Merge { base: GOAL_BRANCH.into() },
    };
    outputs(d, Event::Enqueue { entry });
}

fn delayed_goal_merge(d: &mut Domain) -> Token {
    enqueue_goal_merge(d);
    outputs(d, Event::Committed { entry: MERGING });
    for _ in 0..MERGE_CALLS {
        let (call, op) = fixtures::next_call(d);
        let answer = match op {
            Op::Read(Read::Items { .. }) => {
                Answer::Items { cut: false, items: Box::new([]), more: false, now: env().now }
            }
            Op::Read(Read::Branch { branch }) if branch.as_ref() == GOAL_BRANCH => Answer::Commit(TIP),
            Op::Read(Read::Branch { branch }) if branch.as_ref() == b"temper/51" => Answer::Commit(fixtures::HEAD),
            Op::Read(Read::Pull { number: 1, ci: false }) => {
                let mut pull = fixtures::open_pull();
                pull.base = GOAL_BRANCH.into();
                Answer::Pull(pull)
            }
            Op::Write(Write::Merge { .. }) => return call,
            other @ (Op::Read(_) | Op::Write(_)) => panic!("unexpected delayed merge call: {other:?}"),
        };
        assert_no_goal_drift(&fixtures::answer(d, call, Ok(answer)));
    }
    panic!("merge was not handed")
}

fn finish_goal_merge(d: &mut Domain, call: Token) -> Box<[Request]> {
    let mut requests = fixtures::answer(d, call, Ok(Answer::Merged(MERGED)));
    if !requests.contains(&merge_outcome()) {
        let (call, op) = fixtures::next_call(d);
        assert_eq!(op, Op::Read(Read::Pull { number: 1, ci: false }));
        let mut pull = fixtures::open_pull();
        pull.base = GOAL_BRANCH.into();
        pull.state = skein_forge::api::State::Closed;
        pull.merged = Some(MERGED);
        requests = fixtures::answer(d, call, Ok(Answer::Pull(pull)));
    }
    assert!(requests.contains(&merge_outcome()), "{requests:?}");
    assert_no_goal_drift(&requests);
    requests
}

fn admit_design(d: &mut Domain, before: Commit) {
    d.admit_push(
        &env(),
        &name(GOAL_BRANCH),
        Some(before),
        DESIGN,
        Sender::Attempt { task: GOAL, attempt: 3 },
        &mut Queue::uncapped(),
    )
    .unwrap();
}

fn finish_design(d: &mut Domain) {
    assert_no_goal_drift(&outputs(d, Event::Finished { task: GOAL, attempt: 3, lost: false }));
    assert_no_goal_drift(&outputs(d, Event::Answered { task: GOAL, attempt: 3, pushed: Box::new([]) }));
}

fn observe_goal(d: &mut Domain, tip: Commit, actor: u64) -> Box<[Request]> {
    goal_hint(d, skein_forge::api::Change::BranchMoved { branch: GOAL_BRANCH.into(), head: tip, actor });
    let (call, op) = next_goal_read(d);
    assert_eq!(op, Op::Read(Read::Branch { branch: GOAL_BRANCH.into() }));
    fixtures::answer(d, call, Ok(Answer::Commit(tip)))
}

fn goal_read(d: &mut Domain) -> (Token, Op) {
    goal_hint(d, skein_forge::api::Change::Branch(GOAL_BRANCH.into()));
    next_goal_read(d)
}

fn goal_hint(d: &mut Domain, change: skein_forge::api::Change) {
    outputs(d, Event::Hint { hint: skein_forge::api::Hint { repository: REPO, change, key: None } });
}

fn next_goal_read(d: &mut Domain) -> (Token, Op) {
    let mut later = env();
    later.now = later.now.saturating_add(LIMITS.client.hinted);
    fire(d, &later, &mut Queue::uncapped());
    fixtures::next_call(d)
}

fn assert_no_goal_drift(requests: &[Request]) {
    for request in requests {
        if let Request::Drift { .. } = request {
            panic!("no drift on temper's own writes: {request:?}");
        }
    }
}

#[test]
fn a_late_merge_record_never_moves_g_back_from_its_design_push() {
    let mut d = watched_design_goal();
    let merge = delayed_goal_merge(&mut d);
    admit_design(&mut d, MERGED);
    assert_no_goal_drift(&observe_goal(&mut d, DESIGN, 7));
    assert_eq!(d.branch_head(&name(GOAL_BRANCH)), Some(TIP), "the delivery owes the merge's readback");
    answer_merge_readback(&mut d);
    assert_eq!(d.branch_head(&name(GOAL_BRANCH)), Some(DESIGN));
    finish_design(&mut d);
    let merged = finish_goal_merge(&mut d, merge);
    assert_goal_head(&d, DESIGN);
    for request in &merged {
        if let Request::Save { record: Stored::Client(skein_forge_client::Stored::Live(row)), .. } = request
            && row.watch.resource == goal_resource()
        {
            assert_eq!(row.pushed, Some(DESIGN), "no late Pushed(MERGED)");
        }
    }
    assert_no_goal_drift(&observe_goal(&mut d, DESIGN, 7));
    assert_goal_head(&d, DESIGN);
}

#[test]
fn an_open_merge_readback_does_not_make_a_later_design_push_drift() {
    use crate::writes::{Operation, WriteState};
    const TURNED: Commit = [23; 32];
    let mut d = watched_design_goal();
    let goal = name(GOAL_BRANCH);
    enqueue_goal_merge(&mut d);
    fixtures::send_write(&mut d, MERGING);

    // The keep sees the train tip advance while the pull view is still open.
    let mut out = Queue::uncapped();
    assert_no_goal_drift(&observe_goal(&mut d, MERGED, 7));
    let (call, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(Read::Pull { number: 1, ci: false }));
    domain::scripted_outcome(
        &mut d,
        &env(),
        MERGING,
        fixtures::CHANGE,
        skein_forge_client::Outcome::Uncertain,
        &mut out,
    );

    let mut verifying = fixtures::open_pull();
    verifying.base = GOAL_BRANCH.into();
    assert_no_goal_drift(&fixtures::answer(&mut d, call, Ok(Answer::Pull(verifying.clone()))));
    let merge = &d.writes.get(&goal).unwrap().entries[0];
    assert_eq!(merge.state, WriteState::Uncertain);
    assert!(d.inspection_write_readback(&goal, merge.order));
    // The head half catches up while the base half is waiting to retry.
    answer_merge_readback(&mut d);

    // The turn's fast-forward is known but its before is not yet connected.
    let turn = Sender::Entry { task: 61, entry: 91 };
    d.admit(&goal, Operation::MergedInto { pull: 2, before: Some(MERGED), after: Some(TURNED) }, turn, &mut out)
        .unwrap();
    domain::writes::outbox::merge_readback(&mut d, &goal, 61, 2, TURNED, true, &mut out);
    admit_design(&mut d, TURNED);
    // The keep's observation must be rejudged once the disputed merge reads
    // back at its own commit, not the turn's tip or the design commit.
    assert_no_goal_drift(&observe_goal(&mut d, DESIGN, 7));
    assert_eq!(d.branch_head(&goal), Some(TIP));
    let mut later = env();
    later.now = later.now.saturating_add(LIMITS.client.poll);
    let (call, op) = at_call(&mut d, &later);
    assert_eq!(op, Op::Read(Read::Pull { number: 1, ci: false }));
    verifying.state = skein_forge::api::State::Closed;
    verifying.merged = Some(MERGED);
    assert_no_goal_drift(&at_answer_call(&mut d, &later, call, Ok(Answer::Pull(verifying))));
    assert_eq!(d.branch_head(&goal), Some(DESIGN));
    let row = d.writes.get(&goal).unwrap();
    assert_eq!(row.entries[0].state, WriteState::Confirmed);
    assert_eq!(row.entries.last().unwrap().state, WriteState::Confirmed);
    assert!(d.hold(&goal).unwrap().drift.is_none());
}

fn answer_merge_readback(d: &mut Domain) {
    let (call, op) = fixtures::next_call(d);
    assert_eq!(op, Op::Read(Read::Pull { number: 1, ci: false }));
    let mut pull = fixtures::open_pull();
    pull.base = GOAL_BRANCH.into();
    pull.state = skein_forge::api::State::Closed;
    pull.merged = Some(MERGED);
    assert_no_goal_drift(&fixtures::answer(d, call, Ok(Answer::Pull(pull))));
}

fn goal_resource() -> skein_forge_client::Resource {
    skein_forge_client::Resource { repository: REPO, what: skein_forge_client::What::Branch(GOAL_BRANCH.into()) }
}

fn assert_goal_head(d: &Domain, commit: Commit) {
    let name = name(GOAL_BRANCH);
    assert_eq!(d.heads.get(&name), Some(&BranchHead { name: name.clone(), commit, owned: true }));
    assert_eq!(d.writes.get(&name).unwrap().head, Some(commit));
    if let Some(expected) = d.test_expected(&goal_resource()) {
        assert_eq!(expected, commit);
    }
    let hold = d.hold(&name).unwrap();
    assert_eq!(hold.drift, None);
    assert_eq!(hold.writer, None);
    assert!(hold.design_writers.is_empty());
}

fn merge_outcome() -> Request {
    Request::Outcome {
        entry: MERGING,
        task: fixtures::CHANGE,
        account: None,
        outcome: skein_forge_client::Outcome::Made { made: skein_forge_client::Made::Merged(MERGED), found: false },
    }
}

#[test]
fn either_forge_order_and_record_order_keeps_the_latest_owned_goal_head() {
    for (merge_first, answer_first) in [(true, true), (true, false), (false, true), (false, false)] {
        let mut d = watched_design_goal();
        if merge_first {
            let merge = delayed_goal_merge(&mut d);
            admit_design(&mut d, MERGED);
            if answer_first {
                finish_goal_merge(&mut d, merge);
                assert_no_goal_drift(&observe_goal(&mut d, DESIGN, 7));
            } else {
                assert_no_goal_drift(&observe_goal(&mut d, DESIGN, 7));
                answer_merge_readback(&mut d);
                finish_goal_merge(&mut d, merge);
            }
        } else {
            admit_design(&mut d, TIP);
            if answer_first {
                finish_design(&mut d);
                fixtures::answer_next(&mut d, Ok(Answer::Commit(DESIGN)));
            } else {
                assert_no_goal_drift(&observe_goal(&mut d, DESIGN, 7));
            }
            merge_into_goal(&mut d);
        }
        finish_design(&mut d);
        assert_goal_head(&d, if merge_first { DESIGN } else { MERGED });
    }
}

#[test]
fn outside_pushes_and_unrecorded_backward_moves_still_drift_after_a_late_merge() {
    for (observed, actor) in [([6; 32], 8), ([16; 32], 7)] {
        let mut d = watched_design_goal();
        let merge = delayed_goal_merge(&mut d);
        admit_design(&mut d, MERGED);
        finish_goal_merge(&mut d, merge);
        assert_no_goal_drift(&observe_goal(&mut d, DESIGN, 7));
        let requests = observe_goal(&mut d, observed, actor);
        assert!(requests.contains(&Request::Drift { task: GOAL, resource: name(GOAL_BRANCH) }), "{requests:?}");
        assert_eq!(
            d.hold(&name(GOAL_BRANCH)).unwrap().drift.as_ref().unwrap().change,
            DriftChange::Branch { expected: DESIGN, observed: Some(observed) }
        );
        assert_eq!(d.branch_head(&name(GOAL_BRANCH)), Some(DESIGN));
    }
}

#[test]
fn the_restored_record_orders_the_same_late_merge_and_delivery() {
    let mut d = watched_design_goal();
    let merge = delayed_goal_merge(&mut d);
    admit_design(&mut d, MERGED);
    assert_no_goal_drift(&observe_goal(&mut d, DESIGN, 7));
    answer_merge_readback(&mut d);
    finish_design(&mut d);
    finish_goal_merge(&mut d, merge);
    assert_goal_head(&d, DESIGN);
    let name = name(GOAL_BRANCH);
    let mut restored = domain();
    for record in [
        Stored::Repository(adopted()),
        Stored::Hold(d.hold(&name).unwrap().clone()),
        Stored::BranchHead(d.heads.get(&name).unwrap().clone()),
        Stored::Writes(d.writes.get(&name).unwrap().clone()),
        Stored::Names { task: GOAL, resources: Box::new([name]) },
    ] {
        outputs(&mut restored, Event::Restore { record });
    }
    restore_done(&mut restored);
    // The keep may lag the restored record on its first read. The next read
    // catches up; neither rewrites the record or holds the goal.
    assert_no_goal_drift(&fixtures::answer_next(&mut restored, Ok(Answer::Commit(MERGED))));
    assert_goal_head(&restored, DESIGN);
    assert_no_goal_drift(&observe_goal(&mut restored, DESIGN, 7));
    assert_goal_head(&restored, DESIGN);
}

#[test]
fn a_merge_without_a_later_write_records_at_once_without_comparison() {
    let mut d = fresh();
    take(&mut d);
    fixtures::answer_next(&mut d, Ok(Answer::Commit(TIP)));
    let requests = merge_into_goal(&mut d);
    assert_goal_head(&d, MERGED);
    for request in requests.iter().chain(ready(&mut d).iter()) {
        if let Request::Call { op: Op::Read(Read::Compare { .. } | Read::Commits { .. }), .. } = request {
            panic!("no ancestry read when the merge follows the record: {request:?}");
        }
    }
}

fn making_read_outage(d: &mut Domain, start: &Env<Limits>, error: Error) -> (Env<Limits>, Token) {
    let (call, _) = at_call(d, start);
    let probe = fixtures::outage_probe(d, start);
    let mut away = outbox_room::later(start, Duration::from_secs(1));
    away.limits.client.read_attempts = 1;
    at_answer_call(d, &away, call, Err(error));
    (away, probe)
}

#[test]
fn a_makings_branch_read_gives_up_after_the_outage_gap() {
    let mut d = fresh_with_home_read();
    let start = env();
    take(&mut d);
    assert_making_bound(
        &mut d,
        &start,
        Error::Unavailable,
        b"no progress at making for 30 minutes: waiting for branch temper/7/g7; the last answer: forge unavailable",
    );
}

#[test]
fn a_new_making_step_gets_a_full_read_bound() {
    let mut d = fresh_with_home_read();
    let start = env();
    take(&mut d);
    let (call, _) = at_call(&mut d, &start);
    let advanced = outbox_room::later(&start, Duration::from_secs(1));
    at_answer_call(&mut d, &advanced, call, Err(Error::Missing));
    assert_making_bound(
        &mut d,
        &advanced,
        Error::Timeout,
        b"no progress at making for 30 minutes: waiting for branch main; the last answer: forge timed out",
    );
}

fn assert_making_bound(d: &mut Domain, start: &Env<Limits>, error: Error, words: &[u8]) {
    let (away, probe) = making_read_outage(d, start, error);
    let original = advanced_wall(start.wall, start.limits.waits.step);
    assert_no_making(&fire_at(d, &away, original));
    assert!(d.goal_branch_waiting(&name(GOAL_BRANCH)));
    let gap = start.limits.waits.step.saturating_add(Duration::from_secs(1));
    let back = outbox_room::later(&away, gap);
    at_answer_call(d, &back, probe, Err(Error::Missing));
    let at = advanced_wall(original, gap);
    assert_eq!(d.next_wall_deadline(), Some(at));
    assert_no_making(&fire_at(d, &back, Wall::from_nanos(at.as_nanos().saturating_sub(1))));
    let failed = fire_at(d, &back, at);
    let expected = Request::MakeFailed { task: GOAL, resource: name(GOAL_BRANCH), reason: words.into() };
    assert!(failed.contains(&expected), "{failed:?}");
    assert!(!d.goal_branch_waiting(&name(GOAL_BRANCH)));
}

#[test]
fn a_creating_branch_keeps_its_in_flight_making() {
    let mut d = fresh();
    let (call, _) = making(&mut d);
    outputs(&mut d, Event::RetryGoalBranch { task: GOAL });
    let clock = env();
    let out = fire_at(&mut d, &clock, advanced_wall(clock.wall, clock.limits.waits.step));
    assert_no_making(&out);
    let found = fixtures::answer(&mut d, call, Ok(Answer::Branch(BranchCreation::Created)));
    assert!(found.contains(&made()), "{found:?}");
}

#[test]
fn a_release_waiting_for_goal_making_rides_the_outage() {
    let mut d = fresh_with_home_read();
    let start = env();
    take(&mut d);
    at_step(
        &mut d,
        &start,
        Event::Release { task: GOAL, root: OTHER, ending: ReleaseEnding::Done, reason: None, entry: CLOSING },
    );
    let (away, probe) = making_read_outage(&mut d, &start, Error::Timeout);
    let original = advanced_wall(start.wall, start.limits.waits.step);
    let during = fire_at(&mut d, &away, original);
    assert!(!release_failed(&during, GOAL), "{during:?}");

    let gap = start.limits.waits.step.saturating_add(Duration::from_secs(1));
    let back = outbox_room::later(&away, gap);
    at_answer_call(&mut d, &back, probe, Err(Error::Missing));
    let at = advanced_wall(original, gap);
    let before = fire_at(&mut d, &back, Wall::from_nanos(at.as_nanos().saturating_sub(1)));
    assert!(!release_failed(&before, GOAL), "{before:?}");
    let failed = fire_at(&mut d, &back, at);
    let expected = Request::ReleaseFailed { task: GOAL, entry: None, words: b"no progress at release for 30 minutes: waiting for the goal branch's making; the last answer: forge timed out".as_slice().into() };
    assert!(failed.contains(&expected), "{failed:?}");
    assert!(d.hold(&name(GOAL_BRANCH)).is_some());
}

#[test]
fn closing_a_goal_matches_the_prepared_landings_source_tip_not_its_head() {
    let mut row = landed_row(Some(fixtures::HEAD));
    row.branch = b"temper/7/c51".as_slice().into();
    row.source = Some(GOAL_BRANCH.into());
    row.source_head = Some(TIP);
    let mut d = held_goal_with_change(row.clone());
    let call = deleting_goal(&mut d, ReleaseEnding::Done);
    complete_goal_delete(&mut d, call, Ok(Answer::Done));

    row.source_head = Some(fixtures::HEAD);
    let mut d = held_goal_with_change(row);
    assert_kept_goal(&mut d);
}

/// What a goal's hold made of its first reads: the branch written at a commit, with the branch read to find it, or
/// the failure told to its task.
#[derive(Debug, PartialEq, Eq)]
enum Start {
    Made { at: Commit, read: Option<Box<[u8]>> },
    Failed(Box<[u8]>),
}

fn failure(requests: &[Request]) -> Option<Box<[u8]>> {
    for request in requests {
        if let Request::MakeFailed { task: GOAL, reason, .. } = request {
            return Some(reason.clone());
        }
        if let Request::Up(contract::Up::Procedures(contract::procedures::Up::Control {
            control: contract::procedures::Control::Fail(contract::procedures::Fail { task: GOAL, reason }),
            ..
        })) = request
        {
            return Some(reason.clone());
        }
    }
    None
}

fn started_from(base: Option<GoalBase>, source: Result<Commit, Error>) -> Start {
    let mut d = fresh_with_home_read();
    take(&mut d);
    if let Some(base) = base {
        d.bind_goal_base(name(GOAL_BRANCH), base);
    }
    let (call, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(Read::Branch { branch: GOAL_BRANCH.into() }));
    let mut out = fixtures::answer(&mut d, call, Err(Error::Missing));
    let mut read = None;
    // The one read the making asks for, if any, until it has a commit to write or has failed.
    for _ in 0_u8..2 {
        if let Some(reason) = failure(&out) {
            return Start::Failed(reason);
        }
        if d.hold(&name(GOAL_BRANCH)).unwrap().writer == Some(Writer::Entry(TAKING)) {
            break;
        }
        let (call, op) = fixtures::next_call(&mut d);
        let Op::Read(Read::Branch { branch }) = op else { panic!("a branch read: {op:?}") };
        let result = if branch.as_ref() == b"main" {
            Ok(Answer::Commit(TIP))
        } else {
            match source {
                Ok(commit) => Ok(Answer::Commit(commit)),
                Err(error) => Err(error),
            }
        };
        read = Some(branch);
        out = fixtures::answer(&mut d, call, result);
    }
    if let Some(reason) = failure(&out) {
        return Start::Failed(reason);
    }
    outputs(&mut d, Event::Committed { entry: TAKING });
    fixtures::answer_next(&mut d, Ok(Answer::Items { cut: false, items: Box::new([]), more: false, now: env().now }));
    let (_, op) = fixtures::next_call(&mut d);
    let Op::Write(Write::CreateBranch { branch, commit }) = op else { panic!("the branch is made: {op:?}") };
    assert_eq!(branch.as_ref(), GOAL_BRANCH);
    Start::Made { at: commit, read }
}

type StartRow = (&'static str, Option<GoalBase>, Result<Commit, Error>, Start);

#[test]
fn a_missing_goal_branch_is_made_at_its_offered_commit_its_sources_head_or_the_landing_tip() {
    const OFFERED: Commit = [5; 32];
    const PUSHED: Commit = [6; 32];
    const MOVED: Commit = [7; 32];
    let source = |at| Some(GoalBase::Source { project: 1, branch: b"person-edit".as_slice().into(), at });
    let made = |at, read: Option<&[u8]>| match read {
        Some(branch) => Start::Made { at, read: Some(branch.into()) },
        None => Start::Made { at, read: None },
    };
    let repository = adopted();
    let moved = skein_lib::bytes::concat(&[
        b"person-edit is at ",
        &commit_text(&PUSHED),
        b", not ",
        &commit_text(&MOVED),
        b": push it and open again",
    ]);
    let gone = skein_lib::bytes::concat(&[b"person-edit is not in ", &repository.owner, b"/", &repository.name]);
    let foreign: Box<[u8]> = b"its start belongs to another repository".as_slice().into();
    let rows: [StartRow; 7] = [
        ("no base: the landing tip", None, Ok(PUSHED), made(TIP, Some(b"main"))),
        ("an offered commit, not the tip", Some(GoalBase::Offered(OFFERED)), Ok(PUSHED), made(OFFERED, None)),
        ("a source's head", source(None), Ok(PUSHED), made(PUSHED, Some(b"person-edit"))),
        ("a source's head at the commit named", source(Some(PUSHED)), Ok(PUSHED), made(PUSHED, Some(b"person-edit"))),
        ("a source moved off the commit named", source(Some(MOVED)), Ok(PUSHED), Start::Failed(moved)),
        ("a source that is gone", source(None), Err(Error::Missing), Start::Failed(gone)),
        ("a refused base", Some(GoalBase::Refused(foreign.clone())), Ok(PUSHED), Start::Failed(foreign)),
    ];
    for (what, base, head, expected) in rows {
        assert_eq!(started_from(base, head), expected, "{what}");
    }
}
