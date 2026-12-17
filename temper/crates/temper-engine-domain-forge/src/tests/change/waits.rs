//! Change wait reports (temper/docs/design/domain/forge/waits.md, 4).
use super::*;
use fixtures::{BASE, CHANGE, HEAD, OPEN};
use jig_domain_core_vocabulary::waits::{AtBound, ReportedBound, Thing, Unbounded};
use skein_forge::api::{Answer, Check, Ci, Error, Op, Read, RunState};
use temper_client_protocol_wire::waits as code;
use temper_engine_domain_forge_change::{self as change, Cause, Decision, Delegate, State, Status};

const CHILD: u64 = CHANGE + 1;
const DEPENDENCY: u64 = CHILD + 1;
const PULL: u64 = 1;
const RUN: u64 = 7;
const EARLIER: Duration = Duration::from_secs(5);

pub(super) fn started() -> Domain {
    let mut d = fixtures::connected_domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);
    d
}

fn row(state: State) -> ChangeRow {
    let mut row = fixtures::opening_row();
    row.change.state = state;
    row.effect = change::EffectResult::None;
    row.pending = None;
    row
}

pub(super) fn opened(state: State) -> ChangeRow {
    let mut row = row(state);
    row.pull = Some(PULL);
    row
}

fn at(start: Wall, duration: Duration, then: AtBound) -> ReportedBound {
    ReportedBound::At { at: Wall::from_nanos(start.as_nanos().saturating_add(duration.as_nanos())), then }
}

fn earlier() -> Wall {
    Wall::from_nanos(env().wall.as_nanos().saturating_sub(EARLIER.as_nanos()))
}

fn outputs_at(d: &mut Domain, clock: &Env<Limits>, event: Event) -> Box<[Request]> {
    let mut out = Queue::uncapped();
    step(d, clock, event, &mut out);
    take(out)
}

fn take(mut out: Queue<Request>) -> Box<[Request]> {
    let mut requests = skein_lib::List::with_capacity(out.len());
    for _ in 0..out.len() {
        requests.push(out.pop().expect("counted request")).expect("room for queued requests");
    }
    requests.into_boxed()
}

#[test]
fn opening_reports_the_in_flight_entries_stall() {
    let mut d = started();
    let mut clock = env();
    let row = fixtures::opening_row();
    let ReportedBound::At { at: bound, .. } = at(row.change.since, clock.limits.change_policy.stall, AtBound::Hold)
    else {
        panic!("an opening stall")
    };
    let since = row.change.since;
    let initial = outputs(&mut d, Event::Change { row });
    clock.now = clock.now.saturating_add(clock.limits.change_policy.stall);
    clock.wall = bound;
    outputs_at(&mut d, &clock, fixtures::change_step());
    let finished = answer_gather(&mut d, &clock, None);

    assert_eq!(
        wait_report(&initial, CHANGE),
        Some(
            [step_wait(
                code::CHANGE_OPENING,
                since,
                ReportedBound::At { at: bound, then: AtBound::Hold },
                &[Thing { what: code::THING_ENTRY, number: OPEN, owner: Some(CHANGE) }],
            )]
            .as_slice()
        )
    );
    let mut held = false;
    for request in &finished {
        if let Request::ChangeDecision { task: CHANGE, decision: Decision::Hold(Cause::Stalled), .. } = request {
            held = true;
        }
    }
    assert!(held, "the reported instant holds at opening");
    assert_eq!(wait_report(&finished, CHANGE), Some([].as_slice()));
}

#[test]
fn a_silent_reset_holds_at_its_original_read_bound_after_restart() {
    const OLD: skein_forge::api::Commit = [2; 32];
    const STALL: Duration = Duration::from_secs(20);
    const RESTART_AFTER: Duration = Duration::from_secs(7);
    const TICK: Duration = Duration::from_secs(1);
    const ALMOST: Duration = Duration::from_nanos(STALL.as_nanos() - RESTART_AFTER.as_nanos() - TICK.as_nanos());
    let mut d = fixtures::connected_domain();
    let row = opened(State::Checking { head: HEAD });
    let branch = row.branch.clone();
    let name = crate::tiers::name(row.repository, &branch);
    let (_, mut saved) = row.clone().split();
    let head = Stored::BranchHead(BranchHead { name: name.clone(), commit: HEAD, owned: true });
    let writes = Stored::Writes(Writes {
        name,
        head: Some(HEAD),
        next: 3,
        entries: Box::new([
            Written {
                delivery: None,
                copy: None,
                order: 1,
                operation: writes::Operation::Push { before: None, after: OLD },
                sender: Sender::Attempt { task: CHANGE, attempt: 1 },
                state: WriteState::Confirmed,
            },
            Written {
                delivery: None,
                copy: None,
                order: 2,
                operation: writes::Operation::Push { before: Some(OLD), after: HEAD },
                sender: Sender::Attempt { task: CHANGE, attempt: 2 },
                state: WriteState::Confirmed,
            },
        ]),
    });
    d.restore_begin(env().wall);
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    outputs(&mut d, Event::Restore { record: head.clone() });
    outputs(&mut d, Event::Restore { record: writes.clone() });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);
    outputs(&mut d, Event::Change { row });
    let mut clock = env();
    clock.limits.change_policy.stall = STALL;
    let ReportedBound::At { at: original_bound, .. } = at(clock.wall, clock.limits.change_policy.stall, AtBound::Hold)
    else {
        panic!("a read stall")
    };
    let waiting = reads_reset(&mut d, &clock, &branch, OLD);
    assert_eq!(d.inspection_change_behind(CHANGE), Some(original_bound));
    for request in waiting {
        if let Request::Save { record: Stored::ChangeHot(row), .. } = request {
            saved = *row;
        }
    }
    let cold = d.change_cold.get(&CHANGE).expect("saved cold change").clone();

    fixtures::advance(&mut d, &mut clock, RESTART_AFTER);
    let mut restored = fixtures::connected_domain();
    restored.restore_begin(clock.wall);
    for record in [
        Stored::Repository(adopted()),
        head,
        writes,
        Stored::ChangeCold(Box::new(cold)),
        Stored::ChangeHot(Box::new(saved)),
    ] {
        outputs_at(&mut restored, &clock, Event::Restore { record });
    }
    outputs_at(&mut restored, &clock, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs_at(&mut restored, &clock, Event::CatchUp);
    fixtures::settle_landing_watch(&mut restored, &clock, fixtures::BASE);
    assert!(restored.fresh_reads_in());
    reads_reset(&mut restored, &clock, &branch, OLD);
    fixtures::advance(&mut restored, &mut clock, ALMOST);
    assert_eq!(restored.change(CHANGE).expect("restored change").change.state, State::Checking { head: HEAD });

    let expired = take(fixtures::advance(&mut restored, &mut clock, TICK));
    assert_eq!(clock.wall, original_bound);
    let mut behind = None;
    for request in &expired {
        if let Request::ChangeDecision {
            task: CHANGE,
            decision: Decision::Hold(Cause::Stalled),
            entry: None,
            evidence: Some(evidence),
            ..
        } = request
        {
            behind = evidence.behind;
        }
    }
    assert_eq!(
        behind,
        Some(ReadBehind { read: BehindRead::Branch, expected: Some(HEAD), found: Some(OLD) }),
        "a read that may be stale or another writer's reset must hold at its original bound: {expired:?}"
    );
}

fn reads_reset(d: &mut Domain, clock: &Env<Limits>, branch: &[u8], old: skein_forge::api::Commit) -> Box<[Request]> {
    outputs_at(d, clock, fixtures::change_step());
    let (call, op) = fixtures::next_at(d, clock);
    assert_eq!(op, Op::Read(Read::Branch { branch: branch.into() }));
    take(fixtures::answer_at(d, clock, call, Ok(Answer::Commit(old))))
}

pub(super) fn answer_gather(d: &mut Domain, clock: &Env<Limits>, execution: Option<RunState>) -> Box<[Request]> {
    let pull = if execution.is_some() {
        let mut pull = fixtures::open_pull();
        pull.ci = Ci::Pending;
        Some(pull)
    } else {
        None
    };
    answer_gather_with_pull(d, clock, execution, pull)
}

fn answer_gather_with_pull(
    d: &mut Domain,
    clock: &Env<Limits>,
    execution: Option<RunState>,
    pull: Option<skein_forge::api::Pull>,
) -> Box<[Request]> {
    const GATHER_READS: u32 = 9; // branch, base, pull, checks, execution run, base CI, ancestry, paths, reviews
    const STALL_READS: u32 = 2; // fresh checks and the linked job's state when checking stalls
    let link = skein_forge::api::JobAttempt { head: HEAD, run: RUN, job: 41, attempt: 2 };
    for _ in 0..GATHER_READS + STALL_READS {
        let (call, op) = fixtures::next_at(d, clock);
        let answer = match op {
            Op::Read(Read::Branch { branch }) => {
                Ok(Answer::Commit(if branch.as_ref() == b"main" { BASE } else { HEAD }))
            }
            Op::Read(Read::Pull { .. } | Read::PullFor { .. }) => match &pull {
                Some(pull) => Ok(Answer::Pull(pull.clone())),
                None => Err(Error::Missing),
            },
            Op::Read(Read::Checks { commit }) if commit == HEAD && execution.is_some() => {
                let Answer::Checks(mut rows) = fixtures::checks(Check::Pending) else { panic!("check rows") };
                rows[0].job = Some(link);
                Ok(Answer::Checks(rows))
            }
            Op::Read(Read::Checks { .. }) => Ok(fixtures::checks(Check::Passed)),
            Op::Read(Read::Run { run: RUN }) => {
                let mut run = fixtures::failed_run(link, None);
                run.jobs[0].state = execution.expect("an execution reading");
                Ok(Answer::Run(run))
            }
            Op::Read(Read::JobState { attempt }) if attempt == link => Err(Error::Missing),
            Op::Read(Read::Commits { .. }) => Ok(Answer::Commits { commits: Box::new([]), more: false }),
            Op::Read(Read::Reviews { .. }) => Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }),
            other @ (Op::Read(_) | Op::Write(_)) => panic!("unexpected gather operation {other:?}"),
        };
        let step = take(fixtures::answer_at(d, clock, call, answer));
        for request in &step {
            if let Request::ChangeDecision { .. } = request {
                return step;
            }
        }
    }
    panic!("a finished gather")
}

#[test]
fn checking_reports_the_bound_of_its_latest_execution_reading() {
    let mut d = started();
    let since = earlier();
    let mut row = opened(State::Checking { head: HEAD });
    row.change.since = since;
    outputs(&mut d, Event::Change { row });
    let mut clock = env();
    let things = [wait_thing(code::THING_PULL, PULL), wait_thing(code::THING_RUN, RUN)];
    for (reading, remaining) in
        [(RunState::Running, LIMITS.change_policy.stall), (RunState::Waiting, LIMITS.change_policy.runner_wait)]
    {
        outputs_at(&mut d, &clock, fixtures::change_step());
        let decided = answer_gather(&mut d, &clock, Some(reading));
        assert_eq!(
            wait_report(&decided, CHANGE),
            Some(
                [step_wait(code::CHANGE_CHECKING, since, at(clock.wall, remaining, AtBound::Hold), &things,)]
                    .as_slice()
            )
        );
        fixtures::advance(&mut d, &mut clock, EARLIER);
    }
}

#[test]
fn released_gating_holds_at_its_reported_stall_bound() {
    use change::{Freshness, Gate, GateKind, GateReport};
    const GATE: u64 = 9;
    const STALL: Duration = Duration::from_secs(60);
    let mut d = started();
    standing::without_standing_gate(&mut d, 5);
    let mut clock = env();
    clock.limits.change_policy.stall = STALL;
    let mut row = fence::gating();
    row.change.gates = Box::new([Gate {
        number: GATE,
        kind: GateKind::Agent,
        blocking: true,
        freshness: Freshness::Exact,
        eager: false,
    }]);
    row.verdicts = Box::new([GateReport { revision: 0, number: GATE, head: HEAD, status: Status::Pending }]);
    outputs_at(&mut d, &clock, Event::Change { row });
    outputs_at(&mut d, &clock, fixtures::change_step());
    let _old = fixtures::next_at(&mut d, &clock);

    let since = advanced_wall(clock.wall, EARLIER);
    clock = at_wall(&clock, since);
    let bound = advanced_wall(since, STALL);
    let released = outputs_at(&mut d, &clock, fence::release(since));
    assert_eq!(d.inspection_change_read_bound(CHANGE), Some(bound));
    let waited = answer_gather_with_pull(&mut d, &clock, None, Some(fixtures::open_pull()));
    assert_wait_until(&waited, bound);
    let expected =
        step_wait(code::CHANGE_GATING, since, at(since, STALL, AtBound::Hold), &[wait_thing(code::THING_PULL, PULL)]);
    // The policy wait and the gather report the same bound, so the latter
    // is kept unless the policy produces a different report.
    let reported = wait_report(&waited, CHANGE).or(wait_report(&released, CHANGE));
    assert_eq!(reported, Some([expected].as_slice()));

    d.wait_change(&clock, CHANGE, Some(bound));
    let wake = Request::WakeProcedure { task: CHANGE };
    assert!(!fire_at(&mut d, &clock, Wall::from_nanos(bound.as_nanos() - 1)).contains(&wake));
    assert!(fire_at(&mut d, &clock, bound).contains(&wake));
    clock = at_wall(&clock, bound);
    outputs_at(&mut d, &clock, fixtures::change_step());
    let held = answer_gather_with_pull(&mut d, &clock, None, Some(fixtures::open_pull()));
    let State::Held { was, hold } = &d.change(CHANGE).expect("change").change.state else { panic!("{held:?}") };
    assert!(matches!(was.as_ref(), State::Gating { head: HEAD, .. }));
    assert_eq!((hold.cause, hold.since), (Cause::Stalled, bound));
    assert_eq!(wait_report(&held, CHANGE), Some([].as_slice()));
    assert_eq!(
        hold_account::account(&d, &clock.limits, CHANGE, Cause::Stalled, None).as_deref(),
        Some(b"no progress at gating for 1 minutes: waiting for its gates at 030303030303".as_slice())
    );
}

#[test]
fn a_gather_reports_its_own_clock_even_at_queued() {
    let mut d = started();
    let since = earlier();
    let mut row = opened(State::Queued { head: HEAD, ready_since: since });
    row.change.since = since;
    row.change.ready_since = Some(since);
    outputs(&mut d, Event::Change { row });
    let gathering = outputs(&mut d, fixtures::change_step());
    assert_eq!(
        wait_report(&gathering, CHANGE),
        Some(
            [step_wait(
                code::CHANGE_QUEUED,
                env().wall,
                at(env().wall, LIMITS.change_policy.stall, AtBound::Hold),
                &[wait_thing(code::THING_PULL, PULL)],
            )]
            .as_slice()
        )
    );
}

#[test]
fn producing_reports_the_first_pending_dependency() {
    let mut d = started();
    outputs(&mut d, Event::Change { row: row(State::Producing { requested: false }) });
    let mut event = fixtures::change_step();
    let Event::StepChange { pending, kept, .. } = &mut event else { panic!("change step") };
    *pending = Box::new([change::Pending { task: DEPENDENCY, kind: change::PendingKind::Other }]);
    *kept = true;
    let wait = outputs(&mut d, event);
    let met = outputs(&mut d, Event::DependenciesMet { task: CHANGE });
    assert_eq!(
        wait_report(&wait, CHANGE),
        Some(
            [step_wait(
                code::CHANGE_PRODUCING,
                env().wall,
                ReportedBound::None(Unbounded::Behind(DEPENDENCY)),
                &[wait_thing(code::THING_TASK, DEPENDENCY)],
            )]
            .as_slice()
        )
    );
    assert_eq!(
        wait_report(&met, CHANGE),
        Some(
            [step_wait(
                code::CHANGE_PRODUCING,
                env().wall,
                at(env().wall, LIMITS.change_policy.stall, AtBound::Hold),
                &[],
            )]
            .as_slice()
        )
    );
}

#[test]
fn live_children_clear_the_report_until_their_ends() {
    let gate = Delegate::Gate { head: HEAD, number: 1 };
    for kind in [
        Delegate::Produce,
        Delegate::Repair(change::Repair::Ci),
        Delegate::Resolve { base: BASE },
        Delegate::Merge { base: BASE, from: Some(HEAD) },
        gate,
    ] {
        let mut d = started();
        outputs(&mut d, Event::Change { row: opened(State::Checking { head: HEAD }) });
        let admitted = outputs(
            &mut d,
            Event::Delegated { task: CHANGE, child: CHILD, kind: kind.clone(), close_at: None, recipe: None },
        );
        let ended = outputs(&mut d, terminal(CHILD));
        assert_eq!(wait_report(&admitted, CHANGE), Some([].as_slice()), "{kind:?}");
        assert_eq!(
            wait_report(&ended, CHANGE),
            Some(
                [step_wait(
                    code::CHANGE_CHECKING,
                    env().wall,
                    at(env().wall, LIMITS.change_policy.stall, AtBound::Hold),
                    &[wait_thing(code::THING_PULL, PULL)],
                )]
                .as_slice()
            ),
            "{kind:?}"
        );
    }
}

fn terminal(child: u64) -> Event {
    Event::DelegateResult {
        task: CHANGE,
        child,
        ended_at: Some(env().wall),
        status: Status::Passed,
        review_verdict: false,
        no_change: false,
        flake: false,
        no_test: false,
        failed: false,
        lost: false,
        cancelled: false,
        words: Box::new([]),
    }
}

#[test]
fn a_live_asker_and_the_held_change_report_none() {
    let mut d = started();
    outputs(&mut d, Event::Change { row: row(State::Producing { requested: true }) });
    let questions = change::Questions {
        open: Box::new([change::Open {
            asker: CHILD,
            number: 1,
            line: b"Which branch?".as_slice().into(),
            words: b"Which branch?".as_slice().into(),
            person: None,
            stands: change::Stands::Asked,
        }]),
        ..change::Questions::default()
    };
    outputs(&mut d, Event::Relayed { task: CHANGE, questions: questions.clone() });
    let opened = outputs(
        &mut d,
        Event::Delegated { task: CHANGE, child: CHILD, kind: Delegate::Produce, close_at: None, recipe: None },
    );
    let answered = outputs(&mut d, Event::Relayed { task: CHANGE, questions: change::Questions::default() });
    outputs(&mut d, terminal(CHILD));
    let held = outputs(&mut d, Event::RelayRefused { task: CHANGE, questions, words: b"Refused".as_slice().into() });
    assert_eq!(wait_report(&opened, CHANGE), Some([].as_slice()), "a live child asking");
    assert_eq!(wait_report(&answered, CHANGE), None, "answering doesn't end the asker");
    assert_eq!(wait_report(&held, CHANGE), Some([].as_slice()));
}

const RELAY_QUESTION: u64 = 30;

fn held_answer(number: u64, question: u64, blocked: Option<change::Blocked>) -> change::Open {
    change::Open {
        asker: CHILD,
        number,
        line: b"Which branch?".as_slice().into(),
        words: b"Which branch?".as_slice().into(),
        person: None,
        stands: change::Stands::Held { answer: b"Use main".as_slice().into(), question, blocked },
    }
}

fn live_producer() -> Domain {
    let mut d = started();
    outputs(&mut d, Event::Change { row: row(State::Producing { requested: true }) });
    outputs(
        &mut d,
        Event::Delegated { task: CHANGE, child: CHILD, kind: Delegate::Produce, close_at: None, recipe: None },
    );
    d
}

#[test]
fn a_held_answer_reports_its_current_blocker_beside_the_live_producer() {
    const NEXT_DEPENDENCY: u64 = DEPENDENCY + 1;
    let mut d = live_producer();
    let clock = env();
    let later = advanced_wall(clock.wall, EARLIER);
    for (since, dependency, blocker, bound) in [
        (
            earlier(),
            Some(DEPENDENCY),
            wait_thing(code::THING_TASK, DEPENDENCY),
            ReportedBound::None(Unbounded::Behind(DEPENDENCY)),
        ),
        (
            clock.wall,
            Some(NEXT_DEPENDENCY),
            wait_thing(code::THING_TASK, NEXT_DEPENDENCY),
            ReportedBound::None(Unbounded::Behind(NEXT_DEPENDENCY)),
        ),
        (later, None, wait_thing(code::THING_MESSAGE_ROOM, CHANGE), at(later, clock.limits.waits.step, AtBound::Hold)),
    ] {
        // These are the committed relay records from successive steps. The asker's
        // number (1) and the change's step origin are not the wait's question or since.
        let questions = change::Questions {
            route: change::Route::Up,
            open: Box::new([held_answer(1, RELAY_QUESTION, Some(change::Blocked { dependency, since }))]),
            ..change::Questions::default()
        };
        let report =
            outputs_at(&mut d, &at_wall(&clock, clock.wall.max(since)), Event::Relayed { task: CHANGE, questions });
        assert_eq!(
            wait_report(&report, CHANGE),
            Some(
                [step_wait(
                    code::CHANGE_PRODUCING,
                    since,
                    bound,
                    &[wait_thing(code::THING_HELD_ANSWER, RELAY_QUESTION), blocker],
                )]
                .as_slice()
            )
        );
    }
    let deadline = advanced_wall(later, clock.limits.waits.step);
    let before = Wall::from_nanos(deadline.as_nanos() - 1);
    assert_eq!(d.next_wall_deadline(), Some(deadline));
    assert!(!fire_at(&mut d, &clock, before).contains(&Request::ChangeRelayStalled { task: CHANGE }));
    let relay = change::relay(
        &d.change(CHANGE).expect("live change").questions,
        &change::RelayHeard {
            revision: 0,
            amended: &[],
            message_bytes: 4096,
            asked: &[],
            answer: None,
            can_ask: false,
            ended: &[],
            released: false,
            dependency: None,
            now: before,
        },
        &clock.limits.change_policy,
        2,
    );
    assert_eq!(
        relay.acts.as_ref(),
        [
            change::RelayAct::Answer { asker: CHILD, number: 1, words: b"Use main".as_slice().into() },
            change::RelayAct::Delivered { question: RELAY_QUESTION, since: later, asker: CHILD },
        ]
    );
    let delivered =
        outputs_at(&mut d, &at_wall(&clock, before), Event::Relayed { task: CHANGE, questions: relay.questions });
    assert_eq!(wait_report(&delivered, CHANGE), Some([].as_slice()));
    assert!(!fire_at(&mut d, &clock, deadline).contains(&Request::ChangeRelayStalled { task: CHANGE }));
}

#[test]
fn only_the_four_oldest_blocked_answers_are_reported_and_a_held_change_reports_none() {
    let mut d = live_producer();
    let legacy = change::Questions { open: Box::new([held_answer(1, 0, None)]), ..change::Questions::default() };
    assert_eq!(wait_report(&outputs(&mut d, Event::Relayed { task: CHANGE, questions: legacy }), CHANGE), None);
    let since = env().wall;
    let held = [(6, since), (5, since), (4, since), (3, since), (2, since), (7, earlier())];
    let open = held
        .map(|(question, since)| held_answer(question, question, Some(change::Blocked { dependency: None, since })));
    let questions = change::Questions { open: Box::new(open), ..change::Questions::default() };
    let report = outputs(&mut d, Event::Relayed { task: CHANGE, questions: questions.clone() });
    let clock = env();
    let origin = d.change(CHANGE).expect("live change").change.since;
    let expected = [(7, earlier()), (2, since), (3, since), (4, since)].map(|(question, since)| {
        step_wait(
            code::CHANGE_PRODUCING,
            since,
            at(since.max(origin), clock.limits.waits.step, AtBound::Hold),
            &[wait_thing(code::THING_HELD_ANSWER, question), wait_thing(code::THING_MESSAGE_ROOM, CHANGE)],
        )
    });
    assert_eq!(wait_report(&report, CHANGE), Some(expected.as_slice()));
    let deadline = advanced_wall(earlier().max(origin), clock.limits.waits.step);
    assert_eq!(d.next_wall_deadline(), Some(deadline));
    let held = fire_at(&mut d, &clock, deadline);
    assert!(held.contains(&Request::ChangeRelayStalled { task: CHANGE }));
    assert_eq!(wait_report(&held, CHANGE), Some([].as_slice()));
    let saved = d.change(CHANGE).expect("held change");
    let State::Held { hold, .. } = &saved.change.state else { panic!("the live producer's change is held") };
    assert_eq!(hold.cause, Cause::Stalled);
    assert_eq!(hold.since, deadline);
    assert_eq!(
        hold.words.as_ref(),
        b"no progress at producing for 30 minutes: waiting for message room to relay the answer to question 7"
    );
    assert_eq!(saved.questions, questions);
    assert_eq!(saved.delegate, Some((CHILD, Delegate::Produce)));
}

#[test]
fn a_room_held_change_counts_from_start_and_release_without_moving_for_outages() {
    let start = env();
    let since = earlier();
    let figure = start.limits.waits.step;
    let questions = change::Questions {
        open: Box::new([held_answer(1, RELAY_QUESTION, Some(change::Blocked { dependency: None, since }))]),
        ..change::Questions::default()
    };
    let mut row = row(State::Producing { requested: true });
    row.change.since = since;
    row.delegate = Some((CHILD, Delegate::Produce));
    row.questions = questions.clone();
    let (cold, hot) = row.split();
    let mut d = fixtures::connected_domain();
    d.restore_begin(start.wall);
    for record in [Stored::Repository(adopted()), Stored::ChangeCold(Box::new(cold)), Stored::ChangeHot(Box::new(hot))]
    {
        outputs(&mut d, Event::Restore { record });
    }
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    let report = outputs(&mut d, Event::CatchUp);
    let answer_wait = |origin| {
        step_wait(
            code::CHANGE_PRODUCING,
            since,
            at(origin, figure, AtBound::Hold),
            &[wait_thing(code::THING_HELD_ANSWER, RELAY_QUESTION), wait_thing(code::THING_MESSAGE_ROOM, CHANGE)],
        )
    };
    assert_eq!(wait_report(&report, CHANGE), Some([answer_wait(start.wall)].as_slice()));
    fire_at(&mut d, &start, start.wall); // Consume the restored procedure's immediate wake.
    let deadline = advanced_wall(start.wall, figure);
    let forge = REPO.forge;
    let lost = advanced_wall(start.wall, EARLIER);
    outputs_at(&mut d, &at_wall(&start, lost), Event::Connection { forge, state: Connection::NotConnected });
    assert_eq!(d.next_wall_deadline(), Some(deadline));
    let almost = Wall::from_nanos(deadline.as_nanos() - 1);
    assert!(!fire_at(&mut d, &start, almost).contains(&Request::ChangeRelayStalled { task: CHANGE }));
    assert!(fire_at(&mut d, &start, deadline).contains(&Request::ChangeRelayStalled { task: CHANGE }));

    let released = advanced_wall(deadline, EARLIER);
    let release = outputs_at(&mut d, &at_wall(&start, released), Event::ReleaseChange { task: CHANGE, release: None });
    let saved = d.change(CHANGE).expect("released change");
    assert_eq!(saved.change.since, released);
    assert_eq!(saved.questions, questions);
    assert_eq!(wait_report(&release, CHANGE), Some([answer_wait(released)].as_slice()));
    let recovered = advanced_wall(released, EARLIER);
    let found = outputs_at(
        &mut d,
        &at_wall(&start, recovered),
        Event::Connection { forge, state: Connection::Connected { id: 7, login: b"bot".as_slice().into() } },
    );
    assert_eq!(wait_report(&found, CHANGE), None, "recovery did not move the wait");
    let next = advanced_wall(released, figure);
    let almost = Wall::from_nanos(next.as_nanos() - 1);
    assert!(!fire_at(&mut d, &start, almost).contains(&Request::ChangeRelayStalled { task: CHANGE }));
    assert!(fire_at(&mut d, &start, next).contains(&Request::ChangeRelayStalled { task: CHANGE }));
}

#[test]
fn forge_connection_loss_reports_the_outage_until_recovery() {
    let mut d = started();
    let mut clock = env();
    let mut row = fixtures::opening_row();
    row.change.since = earlier();
    outputs(&mut d, Event::Change { row });
    let forge = REPO.forge;
    let lost = outputs_at(&mut d, &clock, Event::Connection { forge, state: Connection::NotConnected });
    let start = clock.wall;
    let gap = Duration::from_secs(20);
    fixtures::advance(&mut d, &mut clock, gap);
    let found = outputs_at(
        &mut d,
        &clock,
        Event::Connection { forge, state: Connection::Connected { id: 7, login: b"bot".as_slice().into() } },
    );
    assert_eq!(wait_report(&lost, CHANGE), Some([outage_wait(code::CHANGE_OPENING, start)].as_slice()));
    let moved = Wall::from_nanos(earlier().as_nanos() + gap.as_nanos());
    assert_eq!(
        wait_report(&found, CHANGE),
        Some(
            [step_wait(
                code::CHANGE_OPENING,
                moved,
                at(moved, LIMITS.change_policy.stall, AtBound::Hold),
                &[Thing { what: code::THING_ENTRY, number: OPEN, owner: Some(CHANGE) }],
            )]
            .as_slice()
        )
    );
}

#[test]
fn a_change_reports_no_hold_bound_until_its_connection_wait_ends() {
    const BEFORE_RECONNECT: Duration = Duration::from_secs(5);
    // Connecting outlasts a gather's entire stall.
    const CONNECTING: Duration = LIMITS.change_policy.stall;
    const TICK: Duration = Duration::from_nanos(1);
    let mut d = started();
    let mut clock = env();
    let started = clock.wall;
    let phase = code::CHANGE_OPENING;
    let forge = REPO.forge;
    outputs(&mut d, Event::Change { row: opened(State::Opening { requested: true }) });
    outputs_at(&mut d, &clock, fixtures::change_step());
    let (call, _) = fixtures::next_at(&mut d, &clock);
    fixtures::advance(&mut d, &mut clock, EARLIER);
    let lost_at = clock.wall;
    let lost = outputs_at(&mut d, &clock, Event::Connection { forge, state: Connection::NotConnected });
    fixtures::answer_at(&mut d, &clock, call, Err(Error::NotConnected));
    fixtures::advance(&mut d, &mut clock, BEFORE_RECONNECT);
    let connecting = outputs_at(&mut d, &clock, Event::Connection { forge, state: Connection::Connecting });

    assert_eq!(wait_report(&lost, CHANGE), Some([outage_wait(phase, lost_at)].as_slice()));
    assert_eq!(wait_report(&connecting, CHANGE), None, "the published pause is unchanged: {connecting:?}");
    fixtures::advance(&mut d, &mut clock, CONNECTING);
    let found = outputs_at(
        &mut d,
        &clock,
        Event::Connection { forge, state: Connection::Connected { id: 7, login: b"bot".as_slice().into() } },
    );
    let remaining = Duration::from_nanos(LIMITS.change_policy.stall.as_nanos() - EARLIER.as_nanos());
    let deadline = advanced_wall(clock.wall, remaining);
    let expected = step_wait(
        phase,
        started,
        ReportedBound::At { at: deadline, then: AtBound::Hold },
        &[wait_thing(code::THING_PULL, PULL)],
    );
    assert_eq!(wait_report(&found, CHANGE), Some([expected].as_slice()));
    fixtures::advance(&mut d, &mut clock, Duration::from_nanos(remaining.as_nanos() - TICK.as_nanos()));
    assert_eq!(d.change(CHANGE).unwrap().change.state, State::Opening { requested: true });
    let held = take(fixtures::advance(&mut d, &mut clock, TICK));
    let State::Held { hold, .. } = &d.change(CHANGE).unwrap().change.state else { panic!("gather must hold") };
    assert_eq!((hold.cause, hold.since), (Cause::Stalled, deadline));
    assert_eq!(wait_report(&held, CHANGE), Some([].as_slice()));
}

fn outage_wait(phase: u32, since: Wall) -> WaitReport {
    step_wait(phase, since, ReportedBound::None(Unbounded::Outage), &[wait_thing(code::THING_FORGE, 1)])
}

#[test]
fn an_unreachable_repository_reports_its_gather_behind_the_outage() {
    let mut d = started();
    outputs(&mut d, Event::Change { row: opened(State::Opening { requested: true }) });
    fixtures::step_change(&mut d);
    let (call, _) = fixtures::next_call(&mut d);
    let mut clock = env();
    let started = clock.wall;
    fixtures::advance(&mut d, &mut clock, EARLIER);
    clock.limits.client.read_attempts = 1;
    let lost = take(fixtures::answer_at(&mut d, &clock, call, Err(Error::Unavailable)));
    assert_eq!(wait_report(&lost, CHANGE), Some([outage_wait(code::CHANGE_OPENING, clock.wall)].as_slice()));
    fixtures::advance(&mut d, &mut clock, LIMITS.client.backoff);
    let (retry, _) = fixtures::next_at(&mut d, &clock);
    let recovered = take(fixtures::answer_at(&mut d, &clock, retry, Ok(Answer::Commit(HEAD))));
    assert_eq!(
        wait_report(&recovered, CHANGE),
        Some(
            [step_wait(
                code::CHANGE_OPENING,
                started,
                at(started, LIMITS.change_policy.stall.saturating_add(LIMITS.client.backoff), AtBound::Hold),
                &[wait_thing(code::THING_PULL, PULL)],
            )]
            .as_slice()
        )
    );
}

#[test]
fn queued_reports_the_change_that_owns_its_turn() {
    let mut d = started();
    let since = env().wall;
    let mut owner = opened(State::Checking { head: HEAD });
    owner.task = CHILD;
    owner.change.task = CHILD;
    owner.change.owns_turn = true;
    outputs(&mut d, Event::Change { row: owner });
    let result = outputs(&mut d, Event::Change { row: opened(State::Queued { head: HEAD, ready_since: since }) });
    assert_eq!(
        wait_report(&result, CHANGE),
        Some(
            [step_wait(
                code::CHANGE_QUEUED,
                since,
                ReportedBound::None(Unbounded::Behind(CHILD)),
                &[wait_thing(code::THING_TASK, CHILD)],
            )]
            .as_slice()
        )
    );
}

#[test]
fn a_ready_change_reports_the_first_four_settling_changes_of_its_free_train() {
    let mut d = started();
    assert!(d.project_landing(
        5,
        change::Way::Turn,
        Box::new([]),
        temper_engine_domain_forge_landing::Project::DEFAULT,
        AfterLanding {
            wait: change::Wait::Cleared,
            verdict: temper_engine_domain_forge_tiers::Settings {
                retries: 2,
                suspects: temper_engine_domain_forge_tiers::Suspects::Bisect,
            },
            bound: Duration::from_secs(7200),
        },
    ));
    let since = env().wall;
    let mut ready = opened(State::Ready { head: HEAD, ready_since: since });
    ready.change.way = change::Way::Turn;
    let mut out = Queue::uncapped();
    // Install out of order, with the lowest task's release into another train.
    for (task, base) in [
        (CHILD + 5, b"main".as_slice()),
        (CHILD, b"other".as_slice()),
        (CHILD + 3, b"main".as_slice()),
        (CHILD + 2, b"main".as_slice()),
        (CHILD + 1, b"main".as_slice()),
        (CHILD + 4, b"main".as_slice()),
    ] {
        let mut member = opened(State::Gating { head: HEAD, asked: Box::new([]) });
        member.change.way = change::Way::Turn;
        member.change.last_head = Some(HEAD);
        member.change.task = task;
        member.task = task;
        member.base = base.into();
        outputs(&mut d, Event::Change { row: member });
        d.set_settling(task, true, &mut out);
    }
    let result = outputs(&mut d, Event::Change { row: ready });
    assert_eq!(
        wait_report(&result, CHANGE),
        Some(
            [step_wait(
                code::CHANGE_READY,
                since,
                ReportedBound::None(Unbounded::Behind(CHILD + 1)),
                &[
                    wait_thing(code::THING_TASK, CHILD + 1),
                    wait_thing(code::THING_TASK, CHILD + 2),
                    wait_thing(code::THING_TASK, CHILD + 3),
                    wait_thing(code::THING_TASK, CHILD + 4),
                ]
            )]
            .as_slice()
        )
    );
}

#[test]
fn landed_verification_gives_up_but_a_red_verdict_has_a_hold_bound() {
    const VERIFICATION: Duration = Duration::from_secs(7200); // Stock default (temper/docs/design/domain/after-landing.md, 6).
    let since = earlier();
    let pull = [wait_thing(code::THING_PULL, PULL)];
    for (red, bound, things) in [
        (false, at(since, VERIFICATION, AtBound::GiveUp), pull.as_slice()),
        (true, at(since, LIMITS.waits.step, AtBound::Hold), [].as_slice()),
    ] {
        let mut d = started();
        d.verifications
            .insert(
                (REPO, HEAD),
                Verification {
                    repository: REPO,
                    commit: HEAD,
                    changes: Box::new([CHANGE]),
                    tiers: Box::new([TierVerification {
                        tier: b"tests".as_slice().into(),
                        verdict: red.then_some(TierVerdict {
                            run: RUN,
                            blame: temper_engine_domain_forge_tiers::Blame::Owns(
                                temper_engine_domain_forge_tiers::Failures::Many,
                            ),
                        }),
                        repaired: None,
                    }]),
                },
            )
            .expect("the change's verification");
        let mut row = opened(State::Landed { merge: HEAD, since });
        row.change.since = since;
        let report = outputs(&mut d, Event::Change { row });
        assert_eq!(
            wait_report(&report, CHANGE),
            Some([step_wait(code::CHANGE_LANDED, since, bound, things)].as_slice())
        );
        if red {
            let now = env().wall;
            let stepped = outputs(&mut d, fixtures::change_step());
            let wait = step_wait(code::CHANGE_RED, now, at(now, LIMITS.waits.step, AtBound::Hold), &[]);
            assert_eq!(wait_report(&stepped, CHANGE), Some([wait].as_slice()));
            assert_eq!(d.change(CHANGE).unwrap().change.since, now);
        }
    }
}

#[test]
fn a_restored_red_change_counts_from_the_start_but_reports_its_stored_since() {
    let since = earlier();
    let start = advanced_wall(env().wall, LIMITS.waits.step);
    let clock = at_wall(&env(), start);
    let mut d = fixtures::connected_domain();
    d.restore_begin_at(&clock);
    outputs_at(&mut d, &clock, Event::Restore { record: Stored::Repository(adopted()) });
    let mut row = opened(State::Red { merge: HEAD, since });
    row.change.since = since;
    outputs_at(&mut d, &clock, Event::Restore { record: Stored::Change(Box::new(row)) });
    outputs_at(&mut d, &clock, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    let caught_up = outputs_at(&mut d, &clock, Event::CatchUp);
    let bound = advanced_wall(start, LIMITS.waits.step);
    let expected = step_wait(code::CHANGE_RED, since, ReportedBound::At { at: bound, then: AtBound::Hold }, &[]);
    assert_eq!(wait_report(&caught_up, CHANGE), Some([expected].as_slice()));
    fixtures::settle_landing_watch(&mut d, &clock, fixtures::BASE);
    let first = outputs_at(&mut d, &clock, fixtures::change_step());
    assert_wait_until(&first, bound);
    let before = at_wall(&clock, Wall::from_nanos(bound.as_nanos() - 1));
    assert_wait_until(&outputs_at(&mut d, &before, fixtures::change_step()), bound);
    let held = outputs_at(&mut d, &at_wall(&clock, bound), fixtures::change_step());
    assert_eq!(wait_report(&held, CHANGE), Some([].as_slice()));
    let State::Held { hold, was } = &d.change(CHANGE).unwrap().change.state else { panic!("red change holds") };
    assert_eq!((hold.cause, hold.since), (Cause::Stalled, bound));
    assert_eq!(was.as_ref(), &State::Red { merge: HEAD, since });
    assert_eq!(hold.words.as_ref(), b"no progress at red for 30 minutes: waiting for a run that passes the failures blamed on its merge 030303030303");
}

fn assert_wait_until(out: &[Request], bound: Wall) {
    assert!(
        out.contains(&Request::ChangeDecision {
            task: CHANGE,
            decision: Decision::Wait { until: Some(bound) },
            entry: None,
            evidence: None,
            close_at: None,
            close_refusal: None,
        }),
        "the change waits until {bound:?}: {out:?}"
    );
}

#[test]
fn a_red_changes_outage_pauses_its_hold_timer_without_advancing_its_since() {
    let mut d = started();
    let mut clock = env();
    let since = clock.wall;
    let figure = clock.limits.waits.step;
    let original_bound = advanced_wall(since, figure);
    outputs_at(&mut d, &clock, Event::Change { row: opened(State::Red { merge: HEAD, since }) });
    let waiting = outputs_at(&mut d, &clock, fixtures::change_step());
    assert_wait_until(&waiting, original_bound);
    d.wait_change(&clock, CHANGE, Some(original_bound));
    fixtures::advance(&mut d, &mut clock, EARLIER);
    let forge = REPO.forge;
    let lost = outputs_at(&mut d, &clock, Event::Connection { forge, state: Connection::NotConnected });
    assert_eq!(wait_report(&lost, CHANGE), Some([outage_wait(code::CHANGE_RED, clock.wall)].as_slice()));
    let gap = figure.saturating_add(figure);
    let away = fixtures::advance(&mut d, &mut clock, gap);
    assert!(!take(away).contains(&Request::WakeProcedure { task: CHANGE }));
    assert_eq!(d.change(CHANGE).unwrap().change.state, State::Red { merge: HEAD, since });
    let found = outputs_at(
        &mut d,
        &clock,
        Event::Connection { forge, state: Connection::Connected { id: 7, login: b"bot".as_slice().into() } },
    );
    let moved = advanced_wall(original_bound, gap);
    assert_eq!(
        wait_report(&found, CHANGE),
        Some(
            [step_wait(code::CHANGE_RED, since, ReportedBound::At { at: moved, then: AtBound::Hold }, &[])].as_slice()
        ),
    );
    let early = fire_at(&mut d, &clock, Wall::from_nanos(moved.as_nanos() - 1));
    assert!(!early.contains(&Request::WakeProcedure { task: CHANGE }));
    let due = fire_at(&mut d, &clock, moved);
    assert!(due.contains(&Request::WakeProcedure { task: CHANGE }));
    outputs_at(&mut d, &at_wall(&clock, moved), fixtures::change_step());
    assert!(
        matches!(&d.change(CHANGE).unwrap().change.state, State::Held { hold, .. } if hold.cause == Cause::Stalled)
    );
}

#[test]
fn a_linked_owner_ask_reports_its_own_opening_and_overdue_bound() {
    let mut d = started();
    let mut row = opened(State::Queued { head: HEAD, ready_since: env().wall });
    row.change.last_head = Some(HEAD);
    // An ordinary live delegate must not suppress the ask's wait.
    row.delegate = Some((CHILD, Delegate::Gate { number: 1, head: HEAD }));
    outputs(&mut d, Event::Change { row });
    let ask = OwnerAsk { task: CHILD + 1, head: HEAD, revision: 1, since: earlier() };
    let requests = outputs(&mut d, Event::OwnerAskLinked { change: CHANGE, ask });
    let expected = WaitReport {
        kind: WaitKind::SignOff,
        ..step_wait(
            code::CHANGE_QUEUED,
            ask.since,
            ReportedBound::Figure(AtBound::Overdue),
            &[
                wait_thing(code::THING_OWNER_SIGN_OFF, u64::from(adopted().project)),
                wait_thing(code::THING_TASK, ask.task),
            ],
        )
    };
    assert_eq!(wait_report(&requests, CHANGE), Some([expected].as_slice()));
}
