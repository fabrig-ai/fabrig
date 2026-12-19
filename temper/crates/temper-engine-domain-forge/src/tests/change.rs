use super::*;

pub(super) mod amended_review;
mod close;
pub(super) mod empty_repair;
mod ended_askers;
mod execution;
mod fence;
mod flake;
mod gather_retry;
mod no_test;
mod prepared;
mod released_resolution;
pub(super) mod waits;

/// A change keeps the landing mode it registered with, including before readiness.
#[test]
fn an_in_flight_change_keeps_its_registered_way_before_becoming_ready() {
    use skein_forge::api::Answer;
    use temper_engine_domain_forge_change as c;
    for (state, since, way) in [
        (c::State::Opening { requested: true }, None, c::Way::Turn),
        (c::State::Checking { head: fixtures::HEAD }, None, c::Way::Turn),
        (c::State::Gating { head: fixtures::HEAD, asked: Box::new([]) }, None, c::Way::Turn),
        (c::State::Checking { head: fixtures::HEAD }, Some(env().wall), c::Way::Queue),
        (c::State::Queued { head: fixtures::HEAD, ready_since: env().wall }, Some(env().wall), c::Way::Queue),
    ] {
        let mut d = fixtures::connected_domain();
        outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
        let mut row = fixtures::opening_row();
        row.pending = None;
        row.effect = c::EffectResult::None;
        row.pull = Some(1);
        let checking = matches!(state, c::State::Checking { .. });
        row.change.state = state.clone();
        row.change.way = way;
        row.change.ready_since = since;
        outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        outputs(&mut d, Event::CatchUp);
        fixtures::settle_home_reads(&mut d, &env(), fixtures::BASE);
        standing::without_standing_gate(&mut d, 5);
        assert!(d.project_landing(
            5,
            match way {
                c::Way::Turn => c::Way::Queue,
                c::Way::Queue => c::Way::Turn,
            },
            Box::new([]),
            temper_engine_domain_forge_landing::Project::DEFAULT,
            AfterLanding {
                wait: temper_engine_domain_forge_change::Wait::Cleared,
                verdict: temper_engine_domain_forge_tiers::Settings {
                    retries: 2,
                    suspects: temper_engine_domain_forge_tiers::Suspects::Bisect,
                },
                bound: Duration::from_secs(7200),
            },
        ));

        // A turn change already checking its head takes that result before its gating step.
        let finishing_check = checking && way == c::Way::Turn;
        for offset in 0..=u64::from(finishing_check) {
            let mut step = fixtures::change_step();
            let Event::StepChange { entry, .. } = &mut step else { unreachable!("change step fixture") };
            *entry += offset;
            outputs(&mut d, step);
            let mut pull = fixtures::open_pull();
            let check = if finishing_check {
                skein_forge::api::Check::Passed
            } else {
                pull.ci = skein_forge::api::Ci::Pending;
                skein_forge::api::Check::Pending
            };
            for answer in [Answer::Commit(fixtures::HEAD), Answer::Commit(fixtures::BASE), Answer::Pull(pull)] {
                fixtures::answer_next(&mut d, Ok(answer));
            }
            if checking && offset == 0 {
                fixtures::answer_next(&mut d, Ok(fixtures::checks(check)));
            }
            fixtures::answer_next(&mut d, Ok(fixtures::checks(check)));
            fixtures::answer_next(&mut d, Ok(Answer::Commits { commits: Box::new([]), more: false }));
            fixtures::answer_next_without_method(
                &mut d,
                Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }),
            );
        }
        let row = d.change(fixtures::CHANGE).expect("ready change");
        assert_eq!(row.change.way, way);
        if way == c::Way::Turn {
            assert_eq!(
                row.change.state,
                c::State::Ready { head: fixtures::HEAD, ready_since: env().wall },
                "from {state:?}"
            );
        }
    }
}

#[test]
fn a_restart_wakes_a_change_with_words_to_pass_or_a_requester_to_tell() {
    use temper_engine_domain_forge_change::{State, Waiting};
    for passed in [None, Some(42)] {
        let mut row = fixtures::opening_row();
        row.change.state = State::Producing { requested: true };
        row.change.last_head = None;
        row.pending = None;
        row.questions.waiting = Box::new([Waiting {
            from: 40,
            number: 7,
            words: if passed.is_some() { Box::new([]) } else { b"Go on".as_slice().into() },
            passed,
        }]);
        let mut d = domain();
        outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        let out = outputs(&mut d, Event::CatchUp);
        let mut wakes: u32 = 0;
        for request in &out {
            if *request == (Request::WakeProcedure { task: fixtures::CHANGE }) {
                wakes = wakes.saturating_add(1);
            }
        }
        assert_eq!(wakes, 1, "waiting words make the next step due at restart");
    }
}

#[test]
fn ending_a_held_change_keeps_its_hold_without_a_cancelling_step() {
    use temper_engine_domain_forge_change::{Cause, State};
    for (why, prior) in [(Cause::Repairs, None), (Cause::Resolutions, Some(Cause::Rejected))] {
        let mut row = fixtures::opening_row();
        row.pending = None;
        row.change.state = State::Held {
            was: Box::new(State::Producing { requested: false }),
            hold: temper_engine_domain_forge_change::Hold::new(why, Wall::EPOCH),
        };
        row.change.ended_held = prior;
        let mut d = active_domain();
        outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
        outputs(
            &mut d,
            Event::Release {
                task: fixtures::CHANGE,
                root: fixtures::CHANGE,
                ending: ReleaseEnding::Cancelled,
                reason: None,
                entry: fixtures::OPEN,
            },
        );
        let saved = d.change(fixtures::CHANGE).expect("ended row kept");
        assert_eq!(saved.change.state, State::Ended);
        assert_eq!(saved.change.ended_held, prior.or(Some(why)));
    }
}

#[test]
fn ending_landed_or_no_change_keeps_no_ending_hold() {
    use temper_engine_domain_forge_change::State;
    for (state, ended) in [
        (
            State::Landed { merge: fixtures::HEAD, since: Wall::from_nanos(1) },
            State::Uncleared { merge: fixtures::HEAD },
        ),
        (State::Uncleared { merge: fixtures::HEAD }, State::Uncleared { merge: fixtures::HEAD }),
        (
            State::NoChange { words: b"nothing applies".as_slice().into() },
            State::NoChange { words: b"nothing applies".as_slice().into() },
        ),
    ] {
        let mut row = fixtures::opening_row();
        row.pending = None;
        row.change.state = state;
        let mut d = active_domain();
        outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
        outputs(
            &mut d,
            Event::Release {
                task: fixtures::CHANGE,
                root: fixtures::CHANGE,
                ending: ReleaseEnding::Cancelled,
                reason: None,
                entry: fixtures::OPEN,
            },
        );
        let saved = d.change(fixtures::CHANGE).expect("ended row kept");
        assert_eq!(saved.change.state, ended);
        assert_eq!(saved.change.ended_held, None);
    }
}

#[test]
fn a_relay_cannot_hold_an_ended_change() {
    use temper_engine_domain_forge_change::{Cause, Questions, State};
    for ended_held in [None, Some(Cause::Repairs)] {
        let mut row = fixtures::opening_row();
        row.change.state = State::Ended;
        row.change.ended_held = ended_held;
        let mut d = domain();
        outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
        outputs(
            &mut d,
            Event::RelayRefused {
                task: fixtures::CHANGE,
                questions: Questions::default(),
                words: b"relay failed".as_slice().into(),
            },
        );
        let saved = d.change(fixtures::CHANGE).expect("ended row kept");
        assert_eq!(saved.change.state, State::Ended);
        assert_eq!(saved.change.ended_held, ended_held);
    }
}

#[test]
fn a_refused_relay_keeps_the_existing_hold() {
    use temper_engine_domain_forge_change as change;
    let mut row = fixtures::opening_row();
    let was = row.change.state;
    let hold = change::Hold {
        cause: change::Cause::BranchMoved,
        since: Wall::from_nanos(31),
        words: b"its branch moved".as_slice().into(),
        judged: None,
    };
    let state = change::State::Held { was: Box::new(was), hold };
    row.change.state = state.clone();
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
    outputs(
        &mut d,
        Event::RelayRefused {
            task: fixtures::CHANGE,
            questions: change::Questions::default(),
            words: b"relay failed".as_slice().into(),
        },
    );
    assert_eq!(d.change(fixtures::CHANGE).expect("held change").change.state, state);
}

/// Reverse ancestry is read once per pair, including uncertain answers.
#[test]
fn a_head_contained_in_its_base_ends_without_rereading_the_pair() {
    use skein_forge::api::{Answer, CommitMessage, Op, Read};
    use temper_engine_domain_forge_change as change;
    let mut env = env();
    env.limits.client.read_attempts = 1;
    for (answer, status) in fixtures::ancestry_cases() {
        // Connection failures have their own retry chain; the ancestry fold covers them separately.
        if matches!(
            answer,
            Err(skein_forge::api::Error::Unavailable
                | skein_forge::api::Error::Forbidden
                | skein_forge::api::Error::Missing)
        ) {
            continue;
        }
        let mut d = fixtures::connected_domain();
        outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
        let mut row = fixtures::opening_row();
        row.pending = None;
        row.effect = change::EffectResult::None;
        row.pull = Some(1);
        row.change.state = change::State::Checking { head: fixtures::HEAD };
        // A previously updated head waits for CI instead of updating before it concludes.
        row.change.clean = Box::new([fixtures::HEAD]);
        outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        outputs(&mut d, Event::CatchUp);

        for (tip, read, live) in [
            (fixtures::BASE, true, true),
            (fixtures::BASE, false, true),
            ([5; 32], true, true),
            ([5; 32], false, false),
        ] {
            seen_base(&mut d, tip);
            outputs(&mut d, waiting_step(live, false));
            let mut pull = fixtures::open_pull();
            pull.base_commit = Some(tip);
            pull.ci = skein_forge::api::Ci::Pending;
            for answer in [
                Answer::Commit(fixtures::HEAD),
                Answer::Commit(tip),
                Answer::Pull(pull),
                fixtures::checks(skein_forge::api::Check::Pending),
                fixtures::checks(skein_forge::api::Check::Passed),
            ] {
                let (call, _) = fixtures::next_at(&mut d, &env);
                fixtures::answer_ordinary_at(&mut d, &env, call, Ok(answer));
            }
            let (call, op) = fixtures::next_at(&mut d, &env);
            assert_eq!(op, Op::Read(Read::Commits { before: fixtures::HEAD, after: tip, page: 1 }));
            fixtures::answer_ordinary_at(
                &mut d,
                &env,
                call,
                Ok(Answer::Commits {
                    commits: Box::new([CommitMessage {
                        time: 0,
                        id: tip,
                        parents: Box::new([]),
                        message: Box::new([]),
                    }]),
                    more: false,
                }),
            );
            if read {
                let (call, op) = fixtures::next_at(&mut d, &env);
                assert_eq!(op, Op::Read(Read::Commits { before: tip, after: fixtures::HEAD, page: 1 }));
                fixtures::answer_ordinary_at(&mut d, &env, call, answer.clone());
            }
            let (call, op) = fixtures::next_at(&mut d, &env);
            assert_eq!(op, Op::Read(Read::Reviews { number: 1, page: 1, skip: 0 }), "no second ancestry read");
            fixtures::answer_ordinary_at(
                &mut d,
                &env,
                call,
                Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }),
            );
            let state = &d.change(fixtures::CHANGE).expect("change").change.state;
            if !live && status == change::Status::Passed {
                assert_eq!(state, &change::State::NoChange { words: Box::from(b"The landing branch already contains its head 0303030303030303030303030303030303030303030303030303030303030303.".as_slice()) });
            } else {
                assert_eq!(state, &change::State::Checking { head: fixtures::HEAD });
            }
        }
    }
}

/// Keep workflow discovery outside the change's fresh-read chain.
fn seen_base(d: &mut Domain, commit: skein_forge::api::Commit) {
    let name = Name {
        forge: REPO.forge,
        repository: REPO.repository,
        what: What::Branch(Box::new([Box::from(b"main".as_slice())])),
    };
    d.heads.insert(name.clone(), BranchHead { name, commit, owned: false }).expect("fixture head room");
}

// env() starts at 100 s; the change policy stalls for another 30 s.
const WAIT_UNTIL: Wall = Wall::from_nanos(130_000_000_000);

const LATER_CHANGE: u64 = fixtures::CHANGE + 1;
const FIRST_ENTRY: u64 = fixtures::OPEN + 1;
const LATER_ENTRY: u64 = FIRST_ENTRY + 1;
const LATER_BRANCH: &[u8] = b"temper/52";

#[test]
fn a_follow_changes_saved_row_and_restored_row_keep_its_landings() {
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let mut row = fixtures::opening_row();
    let follows = ChangeFollows { follow: 3, commits: Box::new([fixtures::HEAD, fixtures::BASE]) };
    row.follows = Some(follows.clone());
    let mut saved = None;
    for request in outputs(&mut d, Event::Change { row }) {
        if let Request::Save { record: Stored::ChangeCold(row), .. } = request {
            saved = Some(row);
        }
    }
    let saved = saved.expect("saved change");
    assert_eq!(saved.follows, Some(follows.clone()));
    let stored = Stored::ChangeCold(saved);
    let meter = skein_world::domain::heap::Meter::new();
    meter.start();
    let cloned = stored.clone();
    let held = meter.end().held();
    assert_eq!(stored_bytes(&cloned), Some(held));
    drop(cloned);
    let mut restored = domain();
    outputs(&mut restored, Event::Restore { record: Stored::Repository(adopted()) });
    outputs(&mut restored, Event::Restore { record: stored });
    let (_, hot) = d.change(fixtures::CHANGE).unwrap().clone().split();
    outputs(&mut restored, Event::Restore { record: Stored::ChangeHot(Box::new(hot)) });
    restored.fit_restored(&LIMITS).unwrap();
    assert_eq!(restored.change(fixtures::CHANGE).unwrap().follows, Some(follows));
}

#[test]
fn a_ci_outage_excludes_unanswered_time_but_keeps_prior_stall_time() {
    use skein_forge::api::{Answer, Ci, Error};
    use temper_engine_domain_forge_change::{Cause, Decision, State};
    // Ten minutes of running spend half the stall. The outage alone lasts longer than the stall.
    const COUNTED: Duration = Duration::from_secs(10 * 60);
    const STALL: Duration = Duration::from_secs(20 * 60);
    const OUTAGE: Duration = Duration::from_secs(30 * 60);
    let mut clock = fixtures::gather_clock();
    clock.limits.change_policy.stall = STALL;
    let mut d = waits::started();
    let mut row = waits::opened(State::Checking { head: fixtures::HEAD });
    row.change.since = clock.wall;
    let moved_since = fixtures::wall_after(&clock, OUTAGE);
    outputs(&mut d, Event::Change { row });
    running_ci(&mut d, &clock);
    fixtures::advance(&mut d, &mut clock, COUNTED);
    running_ci(&mut d, &clock);

    step(&mut d, &clock, fixtures::change_step(), &mut Queue::uncapped());
    for commit in [fixtures::HEAD, fixtures::BASE] {
        let (call, _) = fixtures::next_at(&mut d, &clock);
        fixtures::answer_ordinary_at(&mut d, &clock, call, Ok(Answer::Commit(commit)));
    }
    let (call, pull_read) = fixtures::next_at(&mut d, &clock);
    fixtures::answer_ordinary_at(&mut d, &clock, call, Err(Error::Unavailable));
    fixtures::advance(&mut d, &mut clock, OUTAGE);
    let (retry, op) = fixtures::next_at(&mut d, &clock);
    assert_eq!(op, pull_read);
    let mut pull = fixtures::open_pull();
    pull.ci = Ci::Pending;
    fixtures::answer_ordinary_at(&mut d, &clock, retry, Ok(Answer::Pull(pull)));

    let next_read = fixtures::wall_after(&clock, clock.limits.client.poll_max);
    assert_eq!(answer_running_ci(&mut d, &clock), Decision::Wait { until: Some(next_read) });
    let change = &d.change(fixtures::CHANGE).expect("checking").change;
    let execution = change.clock.expect("running CI");
    assert_eq!(change.since, moved_since);
    assert_eq!(execution.since, moved_since);
    assert_eq!(execution.ran, COUNTED);

    fixtures::advance(&mut d, &mut clock, COUNTED);
    assert_eq!(running_ci(&mut d, &clock), Decision::Hold(Cause::Stalled));
}

fn running_ci(d: &mut Domain, clock: &Env<Limits>) -> temper_engine_domain_forge_change::Decision {
    step(d, clock, fixtures::change_step(), &mut Queue::uncapped());
    answer_running_ci(d, clock)
}

fn answer_running_ci(d: &mut Domain, clock: &Env<Limits>) -> temper_engine_domain_forge_change::Decision {
    let out = waits::answer_gather(d, clock, Some(skein_forge::api::RunState::Running));
    for request in &out {
        if let Request::ChangeDecision { task: fixtures::CHANGE, decision, .. } = request {
            return decision.clone();
        }
    }
    panic!("the CI gather should decide: {out:?}");
}

fn unadvanced_change(clock: &Env<Limits>) -> Domain {
    use temper_engine_domain_forge_change as c;
    let mut d = fixtures::adopted_domain();
    let mut row = fixtures::opening_row();
    row.pending = None;
    row.effect = c::EffectResult::None;
    row.pull = Some(1);
    row.title = Box::new([]);
    row.change.state = c::State::Producing { requested: true };
    row.change.since = clock.wall;
    outputs(&mut d, Event::Change { row });
    fixtures::settle_home_reads(&mut d, clock, fixtures::BASE);
    d
}

fn decide_without_a_title(d: &mut Domain, clock: &Env<Limits>) -> temper_engine_domain_forge_change::Decision {
    use skein_forge::api::Answer;
    let mut out = Queue::uncapped();
    step(d, clock, fixtures::change_step(), &mut out);
    for answer in [
        Answer::Commit(fixtures::HEAD),
        Answer::Commit(fixtures::BASE),
        Answer::Pull(fixtures::open_pull()),
        fixtures::checks(skein_forge::api::Check::Passed),
        Answer::Commits { commits: Box::new([]), more: false },
        Answer::Reviews { reviews: Box::new([]), more: false, cut: false },
    ] {
        let (call, _) = fixtures::next_at(d, clock);
        out = fixtures::answer_ordinary_at(d, clock, call, Ok(answer));
    }
    for request in &out {
        if let Request::ChangeDecision { task: fixtures::CHANGE, decision, .. } = request {
            return decision.clone();
        }
    }
    panic!("the gather should decide: {out:?}");
}

#[test]
fn an_away_wait_keeps_the_stall_time_already_counted() {
    use temper_engine_domain_forge_change::{Cause, Decision};
    let mut clock = fixtures::gather_clock();
    let mut d = unadvanced_change(&clock);
    let counted = Duration::from_secs(10);
    fixtures::advance(&mut d, &mut clock, counted);
    fixtures::away_and_back(&mut d, &mut clock, Duration::from_secs(100));
    let remaining = clock.limits.change_policy.stall.as_nanos() - counted.as_nanos();
    let bound = Wall::from_nanos(clock.wall.as_nanos() + remaining);
    fixtures::advance(&mut d, &mut clock, Duration::from_nanos(remaining - 1));
    assert_eq!(decide_without_a_title(&mut d, &clock), Decision::Wait { until: Some(bound) });
    fixtures::advance(&mut d, &mut clock, Duration::from_nanos(1));
    assert_eq!(decide_without_a_title(&mut d, &clock), Decision::Hold(Cause::Stalled));
}

#[test]
fn a_blinking_forge_still_bounds_a_stall() {
    use temper_engine_domain_forge_change::{Cause, Decision};
    let mut clock = fixtures::gather_clock();
    let stall = Duration::from_secs(12 * 60);
    clock.limits.change_policy.stall = stall;
    let mut d = unadvanced_change(&clock);
    let started = clock.wall;
    for _ in 0_u32..3 {
        let Decision::Wait { .. } = decide_without_a_title(&mut d, &clock) else {
            panic!("the stall is still counting through the blinks");
        };
        fixtures::advance(&mut d, &mut clock, Duration::from_secs(60));
        fixtures::away_and_back(&mut d, &mut clock, Duration::from_secs(60));
        fixtures::advance(&mut d, &mut clock, Duration::from_secs(3 * 60));
    }
    assert_eq!(clock.wall, Wall::from_nanos(started.as_nanos() + stall.as_nanos() * 5 / 4));
    assert_eq!(decide_without_a_title(&mut d, &clock), Decision::Hold(Cause::Stalled));
}

#[test]
fn taking_keeps_its_stall_through_an_away_forge() {
    use skein_forge::api::{Answer, Error, Op, Read};
    use temper_engine_domain_forge_change::{Cause, State};
    let mut clock = fixtures::gather_clock();
    let mut d = fixtures::adopted_domain();
    let mut row = fixtures::opening_row();
    let branch = b"pushed".as_slice();
    row.opened_source = Some(ChangeSource { branch: branch.into(), at: None, finish: None });
    row.change.state = State::Taking { requested: false };
    row.change.since = clock.wall;
    row.pending = None;
    outputs(&mut d, Event::Change { row });
    fixtures::settle_home_reads(&mut d, &clock, fixtures::BASE);
    let mut out = Queue::uncapped();
    step(&mut d, &clock, fixtures::change_step(), &mut out);
    let (call, op) = fixtures::next_at(&mut d, &clock);
    assert_eq!(op, Op::Read(Read::Branch { branch: branch.into() }));
    let counted = Duration::from_secs(10);
    fixtures::advance(&mut d, &mut clock, counted);
    let lost = collected(fixtures::answer_at(&mut d, &clock, call, Err(Error::Unavailable)));
    let behind = step_wait(
        temper_client_protocol_wire::waits::CHANGE_TAKING,
        clock.wall,
        ReportedBound::None(jig_domain_core_vocabulary::waits::Unbounded::Outage),
        &[wait_thing(temper_client_protocol_wire::waits::THING_FORGE, 1)],
    );
    assert_eq!(wait_report(&lost, fixtures::CHANGE), Some([behind].as_slice()));
    let gap = Duration::from_secs(100);
    fixtures::advance(&mut d, &mut clock, gap);
    assert!(matches!(d.change(fixtures::CHANGE).unwrap().change.state, State::Taking { .. }));
    let probe = fixtures::outage_probe(&mut d, &clock);
    fixtures::answer_at(&mut d, &clock, probe, Ok(Answer::Commit(fixtures::BASE)));
    let remaining = clock.limits.change_policy.stall.as_nanos() - counted.as_nanos();
    fixtures::advance(&mut d, &mut clock, Duration::from_nanos(remaining - 1));
    assert!(matches!(d.change(fixtures::CHANGE).unwrap().change.state, State::Taking { .. }));
    fixtures::advance(&mut d, &mut clock, Duration::from_nanos(1));
    assert!(matches!(
        d.change(fixtures::CHANGE).unwrap().change.state,
        State::Held { hold: temper_engine_domain_forge_change::Hold { cause: Cause::Stalled, .. }, .. }
    ));
}

#[test]
#[expect(clippy::too_many_lines, reason = "the connection wait and resumed stall share one read session")]
fn a_connection_wait_excludes_unanswered_time_but_keeps_prior_stall_time() {
    use skein_forge::api::{Answer, Ci, Error};
    use temper_engine_domain_forge_change as c;
    for (titled, restart_stall) in [(false, false), (true, false), (false, true)] {
        let mut d = fixtures::connected_domain();
        let mut env = env();
        outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
        let mut row = fixtures::opening_row();
        row.pending = None;
        row.effect = c::EffectResult::None;
        row.pull = Some(1);
        row.change.state = if titled {
            row.title = Box::new([]);
            c::State::Producing { requested: true }
        } else {
            c::State::Checking { head: fixtures::HEAD }
        };
        row.change.since = Wall::from_nanos(env.wall.as_nanos() - Duration::from_secs(10).as_nanos());
        outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        outputs(&mut d, Event::CatchUp);

        outputs(&mut d, Event::Connection { forge: 1, state: Connection::Connecting });
        fixtures::step_change(&mut d);
        fixtures::answer_next(&mut d, Ok(Answer::Commit(fixtures::HEAD)));
        fixtures::answer_next(&mut d, Err(Error::NotConnected));
        fixtures::advance(&mut d, &mut env, Duration::from_secs(50));
        if restart_stall {
            // A delegate ending during the wait starts a later stall.
            d.changes.get_mut(&fixtures::CHANGE).expect("change").change.since = env.wall;
        }
        let mut out = Queue::uncapped();
        step(&mut d, &env, fixtures::change_step(), &mut out);
        fixtures::advance(&mut d, &mut env, Duration::from_secs(50));
        step(
            &mut d,
            &env,
            Event::Connection { forge: 1, state: Connection::Connected { id: 7, login: b"bot".as_slice().into() } },
            &mut out,
        );
        let since = d.change(fixtures::CHANGE).expect("waiting change").change.since;
        let counted = if restart_stall { 0 } else { 10 };
        assert_eq!(env.wall.as_nanos() - since.as_nanos(), Duration::from_secs(counted).as_nanos());
        let mut saved = false;
        for request in &out {
            if let Request::Save { record: Stored::ChangeHot(row), .. } = request {
                saved |= row.change.since == since;
            }
        }
        assert!(saved, "the excluded wait is saved: {out:?}");
        let remaining = 30 - counted;
        let until = Wall::from_nanos(env.wall.as_nanos() + Duration::from_secs(remaining).as_nanos());
        let waits: Box<[(u64, c::Decision)]> = if titled {
            Box::new([
                (remaining - 1, c::Decision::Wait { until: Some(until) }),
                (1, c::Decision::Hold(c::Cause::Stalled)),
            ])
        } else {
            // The first execution reading after the exemption starts its own clock.
            let execution = env.limits.change_policy.stall.saturating_add(env.limits.change_policy.unknown_grace);
            let due = Wall::from_nanos(env.wall.as_nanos() + execution.as_nanos());
            let poll = Wall::from_nanos(env.wall.as_nanos() + env.limits.client.poll_max.as_nanos());
            Box::new([
                (0, c::Decision::Wait { until: Some(poll) }),
                (execution.as_nanos() / 1_000_000_000 - 1, c::Decision::Wait { until: Some(due) }),
                (1, c::Decision::Hold(c::Cause::Stalled)),
            ])
        };
        for (elapsed, decision) in waits {
            fixtures::advance(&mut d, &mut env, Duration::from_secs(elapsed));
            step(&mut d, &env, fixtures::change_step(), &mut out);
            let mut pull = fixtures::open_pull();
            pull.ci = Ci::Pending;
            for answer in [Answer::Commit(fixtures::HEAD), Answer::Commit(fixtures::BASE), Answer::Pull(pull)] {
                let (call, _) = fixtures::next_at(&mut d, &env);
                fixtures::answer_ordinary_at(&mut d, &env, call, Ok(answer));
            }
            if !titled {
                let (call, _) = fixtures::next_at(&mut d, &env);
                fixtures::answer_ordinary_at(
                    &mut d,
                    &env,
                    call,
                    Ok(fixtures::checks(skein_forge::api::Check::Pending)),
                );
            }
            for answer in [
                fixtures::checks(skein_forge::api::Check::Passed),
                Answer::Commits { commits: Box::new([]), more: false },
                Answer::Reviews { reviews: Box::new([]), more: false, cut: false },
            ] {
                let (call, _) = fixtures::next_at(&mut d, &env);
                out = fixtures::answer_ordinary_at(&mut d, &env, call, Ok(answer));
            }
            if !titled && decision == c::Decision::Hold(c::Cause::Stalled) {
                let (call, read) = fixtures::next_at(&mut d, &env);
                assert_eq!(read, skein_forge::api::Op::Read(skein_forge::api::Read::Checks { commit: fixtures::HEAD }));
                out = fixtures::answer_ordinary_at(&mut d, &env, call, Ok(Answer::Checks(Box::new([]))));
            }
            let mut decided = false;
            for request in &out {
                decided |= *request
                    == Request::ChangeDecision {
                        task: fixtures::CHANGE,
                        decision: decision.clone(),
                        entry: None,
                        evidence: None,
                        close_at: None,
                        close_refusal: None,
                    };
            }
            assert!(decided, "{out:?}");
            assert_eq!(d.change(fixtures::CHANGE).expect("change").change.since, since);
        }
    }
}

fn producing_with_history(known: bool, pushed: bool, merged: bool) -> Domain {
    use skein_forge::api::{Answer, State};
    use temper_engine_domain_forge_change as change;
    let mut d = fixtures::connected_domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let mut row = fixtures::opening_row();
    row.pending = None;
    row.effect = change::EffectResult::None;
    row.pull = if known { Some(1) } else { None };
    row.change.state = change::State::Producing { requested: false };
    row.change.last_head = if pushed { Some(fixtures::HEAD) } else { None };
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);

    fixtures::step_change(&mut d);
    fixtures::answer_next(
        &mut d,
        if pushed { Ok(Answer::Commit(fixtures::HEAD)) } else { Err(skein_forge::api::Error::Missing) },
    );
    // With neither a recorded pull nor a pushed head, no history is read.
    if !known && !pushed {
        return d;
    }
    fixtures::answer_next(&mut d, Ok(Answer::Commit(fixtures::BASE)));
    let mut pull = fixtures::open_pull();
    pull.state = State::Closed;
    pull.merged = if merged { Some(fixtures::BASE) } else { None };
    let (call, op) = fixtures::next_call(&mut d);
    let expected = if known {
        skein_forge::api::Read::Pull { number: 1, ci: true }
    } else {
        skein_forge::api::Read::PullFor {
            head: Box::from(b"temper/51".as_slice()),
            base: Box::from(b"main".as_slice()),
        }
    };
    assert_eq!(op, skein_forge::api::Op::Read(expected));
    fixtures::answer(&mut d, call, Ok(Answer::Pull(pull)));
    fixtures::answer_next(&mut d, Ok(fixtures::checks(skein_forge::api::Check::Passed)));
    d
}

#[test]
fn foreign_pull_history_does_not_land_or_name_a_producing_change() {
    use skein_forge::api::{Answer, Op, Read};
    use temper_engine_domain_forge_change as change;
    for merged in [true, false] {
        let mut d = producing_with_history(false, false, merged);
        let row = d.change(fixtures::CHANGE).expect("producing change");
        assert_eq!(row.pull, None, "another deployment's number is never recorded");
        assert_eq!(row.change.state, change::State::Producing { requested: true });
        assert_eq!(row.drift, None, "foreign history is missing, not drift");
        // The producer pushes its new head on the reused branch name.
        fixtures::step_change(&mut d);
        fixtures::answer_next(&mut d, Ok(Answer::Commit(fixtures::HEAD)));
        fixtures::answer_next(&mut d, Ok(Answer::Commit(fixtures::BASE)));
        let (call, op) = fixtures::next_call(&mut d);
        assert_eq!(
            op,
            Op::Read(Read::PullFor { head: Box::from(b"temper/51".as_slice()), base: Box::from(b"main".as_slice()) })
        );
        let mut pull = fixtures::open_pull();
        pull.state = skein_forge::api::State::Closed;
        pull.commit = [9; 32];
        pull.merged = if merged { Some(fixtures::BASE) } else { None };
        fixtures::answer(&mut d, call, Ok(Answer::Pull(pull)));
        let finished = fixtures::finish_missing(&mut d);
        let mut opens = false;
        for request in &finished {
            if let Request::ChangeDecision { decision: change::Decision::Effect(change::Effect::Open), .. } = request {
                opens = true;
            }
        }
        assert!(opens, "the pushed change opens its own pull: {finished:?}");
        assert_eq!(d.change(fixtures::CHANGE).expect("opening change").pull, None);
    }
}

#[test]
fn a_recorded_merged_pull_lands_without_a_matching_pushed_head() {
    let d = producing_with_history(true, false, true);
    assert_eq!(
        d.change(fixtures::CHANGE).expect("known change").change.state,
        temper_engine_domain_forge_change::State::Landed { merge: fixtures::BASE, since: env().wall }
    );
}

#[test]
fn closed_pull_history_at_the_pushed_head_is_not_taken_after_restart() {
    use skein_forge::api::{Answer, Op, Read, Write};
    use temper_engine_domain_forge_change as change;
    for merged in [false, true] {
        let mut d = producing_with_history(false, true, merged);
        let row = d.change(fixtures::CHANGE).expect("recovered change");
        assert_eq!(row.pull, None, "closed history at the same head is not owned");
        assert_eq!(row.drift, None);
        let (call, op) = fixtures::next_call(&mut d);
        assert_eq!(op, Op::Read(Read::Checks { commit: fixtures::BASE }));
        fixtures::answer(&mut d, call, Ok(fixtures::checks(skein_forge::api::Check::Passed)));
        let (call, _) = fixtures::next_call(&mut d);
        let finished = fixtures::answer(&mut d, call, Ok(Answer::Commits { commits: Box::new([]), more: false }));
        assert!(
            decided(&finished, change::Decision::Effect(change::Effect::Open)),
            "opens without holding: {finished:?}"
        );
        outputs(&mut d, Event::Committed { entry: fixtures::OPEN + 1 });
        answer_entry_clock(&mut d);
        let (call, op) = fixtures::next_call(&mut d);
        assert!(matches!(op, Op::Write(Write::OpenPull { .. })), "one opening: {op:?}");
        let settled = fixtures::answer(&mut d, call, Ok(Answer::Created(2)));
        assert_eq!(d.change(fixtures::CHANGE).expect("opened change").pull, Some(2));
        assert!(saved_pull(&settled, 2), "the settlement saves its number");
    }
}

fn decided(requests: &[Request], expected: temper_engine_domain_forge_change::Decision) -> bool {
    for request in requests {
        if let Request::ChangeDecision { decision, .. } = request
            && *decision == expected
        {
            return true;
        }
    }
    false
}

fn saved_pull(requests: &[Request], number: u64) -> bool {
    for request in requests {
        if let Request::Save { record: Stored::ChangeHot(row), .. } = request
            && row.pull == Some(number)
        {
            return true;
        }
    }
    false
}

#[test]
fn an_opening_stores_its_number_in_its_settlement() {
    let (mut d, call) = fixtures::opening();
    let settled = fixtures::answer(&mut d, call, Ok(skein_forge::api::Answer::Created(7)));
    assert_eq!(d.change(fixtures::CHANGE).expect("opened change").pull, Some(7));
    assert!(saved_pull(&settled, 7));
}

#[test]
fn an_uncertain_opening_found_closed_opens_its_own_next_step() {
    use skein_forge::api::{Answer, Error, Op, Read};
    use temper_engine_domain_forge_change as change;
    let (mut d, call) = fixtures::opening();
    fixtures::answer(&mut d, call, Err(Error::Timeout));
    let (call, op) = fixtures::next_call(&mut d);
    assert!(matches!(op, Op::Read(Read::PullFor { .. })), "recover uncertain opening: {op:?}");
    let mut pull = fixtures::open_pull();
    pull.state = skein_forge::api::State::Closed;
    fixtures::answer(&mut d, call, Ok(Answer::Pull(pull)));
    let row = d.change(fixtures::CHANGE).expect("unnumbered change");
    assert_eq!(row.pull, None);
    assert_eq!(row.drift, None, "a closed recovery match is not ours");
    fixtures::missing_pull(&mut d);
    let finished = fixtures::finish_missing(&mut d);
    assert!(
        decided(&finished, change::Decision::Effect(change::Effect::Open)),
        "opens again without holding: {finished:?}"
    );
}

#[test]
fn a_numbered_missing_pull_holds_instead_of_opening_another() {
    use skein_forge::api::{Answer, Error, Op, Read};
    use temper_engine_domain_forge_change as change;
    for released in [false, true] {
        let mut d = fixtures::connected_domain();
        outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
        let mut row = fixtures::opening_row();
        row.pending = None;
        row.effect = change::EffectResult::None;
        row.pull = Some(7);
        row.change.state = if released {
            change::State::Checking { head: fixtures::HEAD }
        } else {
            change::State::Opening { requested: false }
        };
        row.change.released = released.then_some(change::Cause::Stalled);
        outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        outputs(&mut d, Event::CatchUp);

        fixtures::step_change(&mut d);
        fixtures::answer_next(&mut d, Ok(Answer::Commit(fixtures::HEAD)));
        fixtures::answer_next(&mut d, Ok(Answer::Commit(fixtures::BASE)));
        let (call, op) = fixtures::next_call(&mut d);
        assert!(matches!(op, Op::Read(Read::Pull { number: 7, .. })), "own pull by number: {op:?}");
        let held = fixtures::answer(&mut d, call, Err(Error::Missing));
        assert!(
            decided(&held, change::Decision::Hold(change::Cause::PullClosed)),
            "numbered Missing holds before policy: {held:?}"
        );
        let row = d.change(fixtures::CHANGE).expect("held change");
        assert_eq!(row.pull, Some(7));
        assert!(matches!(
            row.change.state,
            change::State::Held { hold: change::Hold { cause: change::Cause::PullClosed, .. }, .. }
        ));
    }
}

#[test]
fn a_pending_prepare_rebase_is_not_branch_drift() {
    use skein_forge::api::{Answer, Hint, Op, Read, UpdateStyle, Write};
    use temper_engine_domain_forge_change as change;
    for pending in [true, false] {
        let mut d = fixtures::connected_domain();
        outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
        let name = run_branch(b"51");
        outputs(&mut d, Event::Hold { entry: 0, task: fixtures::CHANGE, resource: name.clone(), from: None });
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        outputs(&mut d, Event::CatchUp);

        outputs(&mut d, Event::Names { task: fixtures::CHANGE, resources: Box::new([name.clone()]) });
        fixtures::answer_next(&mut d, Ok(Answer::Commit(fixtures::HEAD)));
        outputs(
            &mut d,
            Event::Client(skein_forge_client::Event::Pushed {
                resource: skein_forge_client::Resource {
                    repository: REPO,
                    what: skein_forge_client::What::Branch(Box::from(b"temper/51".as_slice())),
                },
                commit: fixtures::HEAD,
            }),
        );
        let mut row = fixtures::opening_row();
        row.change.way = change::Way::Turn;
        row.change.state =
            change::State::Preparing { from: fixtures::HEAD, main: fixtures::BASE, ready_since: env().wall };
        row.pending = if pending { Some(FIRST_ENTRY) } else { None };
        outputs(&mut d, Event::Change { row });
        outputs(
            &mut d,
            Event::Enqueue {
                entry: skein_forge_client::Entry {
                    number: FIRST_ENTRY,
                    task: fixtures::CHANGE,
                    repository: REPO,
                    effect: skein_forge_client::Effect {
                        write: Write::Update { number: 1, style: UpdateStyle::Rebase },
                        condition: skein_forge_client::Condition::Update { head: fixtures::HEAD, base: fixtures::BASE },
                    },
                    start: None,
                    attempt: None,
                    failures: 0,
                    queued: false,
                },
            },
        );
        outputs(
            &mut d,
            Event::Hint {
                hint: Hint {
                    repository: REPO,
                    change: skein_forge::api::Change::Branch(Box::from(b"temper/51".as_slice())),
                    key: None,
                },
            },
        );
        if pending {
            fixtures::send_write(&mut d, FIRST_ENTRY);
        }
        let mut later = env();
        later.now = later.now.saturating_add(LIMITS.client.hinted);
        let mut out = Queue::uncapped();
        fire(&mut d, &later, &mut out);
        let (call, op) = fixtures::next_call(&mut d);
        assert_eq!(op, Op::Read(Read::Branch { branch: Box::from(b"temper/51".as_slice()) }));
        fixtures::answer(&mut d, call, Ok(Answer::Commit(fixtures::BASE)));
        assert_eq!(d.hold(&name).expect("held branch").drift.is_none(), pending);
        assert_eq!(d.change(fixtures::CHANGE).expect("preparing change").drift.is_none(), pending);
    }
}

fn start_opening(d: &mut Domain, task: u64, entry: u64) {
    start_opening_kept(d, task, entry, false);
}

fn start_opening_kept(d: &mut Domain, task: u64, entry: u64, kept: bool) {
    use temper_engine_domain_forge_change as change;
    outputs(
        d,
        Event::StepChange {
            merge_job: false,
            task,
            entry,
            heard: change::Heard {
                delegate_running: false,
                flake: false,
                no_test: false,
                delegate_live: false,
                review_request: None,
                closer_waiting: false,
                start_conflict: None,
                lacking: None,
                spend: None,
                delegate: change::Status::Passed,
                effect: change::EffectResult::None,
                released: false,
                cancelled: false,
            },
            gates: Box::new([]),
            queue_repair_active: false,
            pending: Box::new([]),
            kept,
        },
    );
}

/// Leave the lower chain's last read in flight while the higher entry commits.
fn reversed_openings(lower_requested: bool) -> (Domain, Token) {
    use temper_engine_domain_forge_change as change;
    let mut d = fixtures::connected_domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);
    fixtures::settle_home_reads(&mut d, &env(), fixtures::BASE);
    standing::without_standing_gate(&mut d, 5);

    let mut row = fixtures::opening_row();
    row.pending = None;
    row.pull = None;
    row.effect = change::EffectResult::None;
    row.change.state = change::State::Opening { requested: lower_requested };
    outputs(&mut d, Event::Change { row: row.clone() });
    row.task = LATER_CHANGE;
    row.change.task = LATER_CHANGE;
    row.change.state = change::State::Opening { requested: false };
    row.branch = Box::from(LATER_BRANCH);
    outputs(&mut d, Event::Change { row });
    start_opening(&mut d, fixtures::CHANGE, FIRST_ENTRY);
    fixtures::missing_pull_reads(&mut d);
    let green = fixtures::checks(skein_forge::api::Check::Passed);
    fixtures::answer_next(&mut d, Ok(green.clone()));
    fixtures::answer_next(&mut d, Ok(green));
    let (lower, _) = fixtures::next_call(&mut d);
    start_opening(&mut d, LATER_CHANGE, LATER_ENTRY);
    fixtures::missing_pull_reads(&mut d);
    let built = fixtures::finish_missing(&mut d);
    assert!(built_entry(&built, LATER_ENTRY), "higher effect: {built:?}");
    outputs(&mut d, Event::Committed { entry: LATER_ENTRY });
    (d, lower)
}

fn answer_entry_clock(d: &mut Domain) {
    fixtures::answer_next(
        d,
        Ok(skein_forge::api::Answer::Items { cut: false, items: Box::new([]), more: false, now: env().now }),
    );
}

fn built_entry(requests: &[Request], number: u64) -> bool {
    for request in requests {
        if let Request::ChangeDecision { entry: Some(entry), .. } = request
            && *entry == number
        {
            return true;
        }
    }
    false
}

#[test]
fn changes_finishing_in_reverse_order_reach_the_client_in_number_order() {
    use skein_forge::api::{Answer, Op, Write};
    let (mut d, lower) = reversed_openings(false);
    let built = finish_lower(&mut d, lower);
    assert!(built_entry(&built, FIRST_ENTRY), "lower effect: {built:?}");
    outputs(&mut d, Event::Committed { entry: FIRST_ENTRY });
    answer_entry_clock(&mut d);
    let (first, op) = fixtures::next_call(&mut d);
    let Op::Write(Write::OpenPull { head, .. }) = op else { panic!("first opening") };
    assert_eq!(head.as_ref(), b"temper/51");
    fixtures::answer(&mut d, first, Ok(Answer::Created(2)));
    answer_entry_clock(&mut d);
    let (_, op) = fixtures::next_call(&mut d);
    let Op::Write(Write::OpenPull { head, .. }) = op else { panic!("later opening") };
    assert_eq!(head.as_ref(), LATER_BRANCH);
}

fn finish_lower(d: &mut Domain, lower: Token) -> Box<[Request]> {
    fixtures::answer(d, lower, Ok(skein_forge::api::Answer::Commits { commits: Box::new([]), more: false }))
}

#[test]
fn a_woken_chain_restarts_with_its_newest_entry_number() {
    use skein_forge::api::{Answer, Op, Read, Write};
    let (mut d, lower) = reversed_openings(false);
    let newest = LATER_ENTRY + 2;
    start_opening(&mut d, fixtures::CHANGE, newest - 1);
    start_opening(&mut d, fixtures::CHANGE, newest);
    assert!(finish_lower(&mut d, lower).is_empty(), "the woken chain restarts");
    let (branch, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(Read::Branch { branch: Box::from(b"temper/51".as_slice()) }));
    // Leave the restarted chain's first read unanswered while B writes.
    answer_entry_clock(&mut d);
    let (later, op) = fixtures::next_call(&mut d);
    let Op::Write(Write::OpenPull { head, .. }) = op else { panic!("later opening before restarted reads finish") };
    assert_eq!(head.as_ref(), LATER_BRANCH);
    fixtures::answer(&mut d, later, Ok(Answer::Created(2)));
    fixtures::answer(&mut d, branch, Ok(Answer::Commit(fixtures::HEAD)));
    fixtures::answer_next(&mut d, Ok(Answer::Commit(fixtures::BASE)));
    fixtures::answer_next(&mut d, Err(skein_forge::api::Error::Missing));
    let built = fixtures::finish_missing(&mut d);
    assert!(built_entry(&built, newest), "restarted effect uses the newest reservation: {built:?}");
}

#[test]
fn a_wake_that_unkeeps_an_inflight_chain_is_not_lost() {
    use skein_forge::api::Answer;
    use temper_engine_domain_forge_change as change;
    let mut d = fixtures::connected_domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    standing::without_standing_gate(&mut d, 5);
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);

    let mut row = fixtures::opening_row();
    row.pending = None;
    row.effect = change::EffectResult::None;
    row.pull = Some(1);
    row.change.state = change::State::Gating { head: fixtures::HEAD, asked: Box::new([]) };
    outputs(&mut d, Event::Change { row });
    start_opening_kept(&mut d, fixtures::CHANGE, FIRST_ENTRY, true);
    fixtures::answer_next(&mut d, Ok(Answer::Commit(fixtures::HEAD)));
    fixtures::answer_next(&mut d, Ok(Answer::Commit(fixtures::BASE)));
    fixtures::answer_next(&mut d, Ok(Answer::Pull(fixtures::open_pull())));
    start_opening(&mut d, fixtures::CHANGE, LATER_ENTRY);
    fixtures::finish_open(&mut d);
    assert!(
        fixtures::answer_next_ordinary(&mut d, Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }))
            .is_empty(),
        "the kept chain restarts"
    );
    fixtures::answer_next(&mut d, Ok(Answer::Commit(fixtures::HEAD)));
    fixtures::answer_next(&mut d, Ok(Answer::Commit(fixtures::BASE)));
    fixtures::answer_next(&mut d, Ok(Answer::Pull(fixtures::open_pull())));
    fixtures::finish_open(&mut d);
    let finished =
        fixtures::answer_next_ordinary(&mut d, Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }));
    assert!(
        finished.contains(&Request::ChangeDecision {
            task: fixtures::CHANGE,
            decision: change::Decision::Ready,
            entry: None,
            evidence: None,
            close_at: None,
            close_refusal: None,
        }),
        "the newest wake unkeeps the change: {finished:?}"
    );
}

#[test]
fn a_lower_chain_waiting_without_an_entry_releases_the_later_entry() {
    let (mut d, lower) = reversed_openings(true);
    assert!(ready(&mut d).is_empty(), "the later entry waits for the lower chain");
    let waited = finish_lower(&mut d, lower);
    assert!(
        waited.contains(&Request::ChangeDecision {
            task: fixtures::CHANGE,
            decision: temper_engine_domain_forge_change::Decision::Wait { until: Some(WAIT_UNTIL) },
            entry: None,
            evidence: None,
            close_at: None,
            close_refusal: None,
        }),
        "lower wait: {waited:?}"
    );
    assert!(d.is_ready(), "the committed entry keeps the connector ready");
    answer_entry_clock(&mut d);
    let (_, op) = fixtures::next_call(&mut d);
    let skein_forge::api::Op::Write(skein_forge::api::Write::OpenPull { head, .. }) = op else {
        panic!("later opening")
    };
    assert_eq!(head.as_ref(), LATER_BRANCH);
}

#[test]
fn a_committed_entry_waiting_for_a_lower_chain_can_be_withdrawn() {
    let (mut d, _) = reversed_openings(false);
    let withdrawn = outputs(&mut d, Event::Withdraw { entry: LATER_ENTRY });
    let mut found = false;
    for request in withdrawn {
        if let Request::Outcome {
            entry: LATER_ENTRY,
            task: LATER_CHANGE,
            outcome: skein_forge_client::Outcome::Withdrawn,
            ..
        } = request
        {
            found = true;
        }
    }
    assert!(found, "withdrawal reports the committed entry's outcome");
    assert!(ready(&mut d).is_empty(), "withdrawal releases no forge call");
}

#[test]
fn an_overtaking_open_outcome_restarts_the_fresh_chain() {
    use jig_domain_core_vocabulary::waits::Unbounded;
    use skein_forge::api::{Answer, Op, Read};
    use temper_client_protocol_wire::waits::CHANGE_QUEUED;
    use temper_engine_domain_forge_change as change;
    let mut d = fixtures::opened_during_chain();
    fixtures::step_change(&mut d);
    let overtaken = fixtures::finish_missing(&mut d);
    let (branch, branch_read) = fixtures::next_call(&mut d);
    fixtures::answer(&mut d, branch, Ok(Answer::Commit(fixtures::HEAD)));
    let (base, base_read) = fixtures::next_call(&mut d);
    fixtures::answer(&mut d, base, Ok(Answer::Commit(fixtures::BASE)));
    let (pull, pull_read) = fixtures::next_call(&mut d);
    fixtures::answer(&mut d, pull, Ok(Answer::Pull(fixtures::open_pull())));
    fixtures::finish_open(&mut d);
    let finished =
        fixtures::answer_next_ordinary(&mut d, Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }));
    assert_eq!(overtaken.as_ref(), &[]);
    assert_eq!(
        [branch_read, base_read, pull_read],
        [
            Op::Read(Read::Branch { branch: Box::from(b"temper/51".as_slice()) }),
            Op::Read(Read::Branch { branch: Box::from(b"main".as_slice()) }),
            Op::Read(Read::Pull { number: 1, ci: true }),
        ]
    );
    let tail = finished.last_chunk::<5>();
    let Some(
        [
            Request::Save { .. },
            Request::Marked { tasks },
            Request::ChangeDecision { task, decision, entry, evidence, .. },
            Request::Waits { .. },
            Request::Marked { tasks: status },
        ],
    ) = tail
    else {
        panic!("the saved decision follows its history and precedes the wait report: {tail:?}")
    };
    assert_eq!(tasks.as_ref(), &[fixtures::CHANGE, changes_subject(5), APPROVALS_SUBJECT]);
    assert_eq!(status.as_ref(), &[status_subject(5)]);
    assert_eq!((*task, decision, entry, evidence), (fixtures::CHANGE, &change::Decision::Ready, &None, &None));
    assert_eq!(
        wait_report(&finished, fixtures::CHANGE),
        Some([step_wait(CHANGE_QUEUED, env().wall, ReportedBound::None(Unbounded::NoDeadline), &[])].as_slice())
    );
    assert_eq!(ready(&mut d).as_ref(), &[]);
}

#[test]
fn an_unwoken_chain_finishes_with_its_single_decision() {
    use temper_engine_domain_forge_change as change;
    let mut d = fixtures::opened_during_chain();
    let finished = fixtures::finish_missing(&mut d);
    let [Request::Save { .. }, Request::Marked { tasks }, decision] = finished.as_ref() else {
        panic!("one saved decision")
    };
    assert_eq!(tasks.as_ref(), &[fixtures::CHANGE]);
    assert_eq!(
        decision,
        &Request::ChangeDecision {
            task: fixtures::CHANGE,
            decision: change::Decision::Wait { until: Some(WAIT_UNTIL) },
            entry: None,
            evidence: None,
            close_at: None,
            close_refusal: None,
        }
    );
    assert_eq!(ready(&mut d).as_ref(), &[]);
}

fn merging_change(protection: Protection, pull_ci: skein_forge::api::Ci) -> Domain {
    first_change(protection, pull_ci, true, false)
}

fn first_change(protection: Protection, pull_ci: skein_forge::api::Ci, mergeable: bool, queued: bool) -> Domain {
    use skein_forge::api::Answer;
    use temper_engine_domain_forge_change as change;
    let mut d = fixtures::connected_domain();
    let mut repository = adopted();
    repository.protection = protection;
    outputs(&mut d, Event::Restore { record: Stored::Repository(repository) });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);
    fixtures::settle_home_reads(&mut d, &env(), fixtures::BASE);
    standing::without_standing_gate(&mut d, 5);

    let mut row = fixtures::opening_row();
    row.pending = None;
    row.effect = change::EffectResult::None;
    row.pull = Some(1);
    row.change.state = if queued {
        change::State::Queued { head: fixtures::HEAD, ready_since: env().wall }
    } else {
        change::State::First { head: fixtures::HEAD, ready_since: env().wall }
    };
    row.change.owns_turn = !queued;
    outputs(&mut d, Event::Change { row });
    fixtures::step_change(&mut d);
    fixtures::answer_next(&mut d, Ok(Answer::Commit(fixtures::HEAD)));
    fixtures::answer_next(&mut d, Ok(Answer::Commit(fixtures::BASE)));
    let mut pull = fixtures::open_pull();
    pull.ci = pull_ci;
    pull.mergeable = mergeable;
    fixtures::answer_next(&mut d, Ok(Answer::Pull(pull)));
    d
}

fn merge_after_base_reads(d: &mut Domain) {
    use skein_forge::api::{Answer, Check, Op, Read};
    use temper_engine_domain_forge_change as change;
    let (call, op) = fixtures::next_call(d);
    assert_eq!(op, Op::Read(Read::Checks { commit: fixtures::BASE }));
    fixtures::answer(d, call, Ok(fixtures::checks(Check::Passed)));
    fixtures::answer_next(d, Ok(Answer::Commits { commits: Box::new([]), more: false }));
    let finished =
        fixtures::answer_next_without_method(d, Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }));
    let mut merging = false;
    for request in &finished {
        if let Request::ChangeDecision {
            decision: change::Decision::Effect(change::Effect::Merge { head, .. }), ..
        } = request
        {
            assert_eq!(*head, fixtures::HEAD);
            merging = true;
        }
    }
    assert!(merging, "merge at the checked head: {finished:?}");
}

#[test]
fn passed_pull_ci_reads_the_head_contexts_for_its_landed_result() {
    use skein_forge::api::{Answer, Check, Ci, Op, Read};
    use temper_engine_domain_forge_change as change;
    for queued in [false, true] {
        let mut d = first_change(Protection::Absent, Ci::Passed, true, queued);
        let (call, op) = fixtures::next_call(&mut d);
        assert_eq!(op, Op::Read(Read::Checks { commit: fixtures::HEAD }));
        fixtures::answer(&mut d, call, Ok(fixtures::checks(Check::Passed)));
        let (call, op) = fixtures::next_call(&mut d);
        assert_eq!(op, Op::Read(Read::Checks { commit: fixtures::BASE }));
        fixtures::answer(&mut d, call, Ok(fixtures::checks(Check::Passed)));
        fixtures::answer_next(&mut d, Ok(Answer::Commits { commits: Box::new([]), more: false }));
        let finished = fixtures::answer_next_without_method(
            &mut d,
            Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }),
        );
        let mut proposed = None;
        for request in &finished {
            if let Request::ChangeDecision {
                decision: change::Decision::Effect(change::Effect::Merge { head, .. }),
                entry: Some(entry),
                evidence: Some(evidence),
                ..
            } = request
            {
                assert_eq!(*head, fixtures::HEAD);
                proposed = Some((*entry, evidence.prior.clone()));
            }
        }
        let (entry, prior) = proposed.expect("merge at the checked head");
        outputs(&mut d, Event::VetoChange { task: fixtures::CHANGE, entry, prior, leaves_queue: false });
        let row = d.change(fixtures::CHANGE).expect("change waiting for approval");
        assert_eq!(
            row.change.state,
            change::State::First { head: fixtures::HEAD, ready_since: env().wall },
            "a veto without short review evidence keeps its proposed state, queued: {queued}"
        );
        assert!(row.change.owns_turn, "no approval facts have made this turn short, queued: {queued}");
        assert_eq!(row.pending, None);
        assert_eq!(row.effect, change::EffectResult::None);
        assert!(!d.entries.contains_key(&entry), "a veto removes the uncommitted merge");
    }
}

#[test]
fn a_persons_request_is_taken_by_one_step_and_not_restored() {
    use skein_forge::api::{Answer, Ci};
    use temper_engine_domain_forge_change as change;
    for restart in [false, true] {
        let mut d = first_change(Protection::Absent, Ci::Passed, true, false);
        let row = d.change(fixtures::CHANGE).expect("first change").clone();
        let requested = outputs(&mut d, Event::ReviewRequested { task: fixtures::CHANGE, head: fixtures::BASE });
        let mut ended_turn = false;
        for request in &requested {
            if let Request::Save { record: Stored::ChangeHot(row), .. } = request {
                ended_turn |= !row.change.owns_turn;
            }
        }
        assert!(ended_turn, "the request ends the turn without storing its review facts");
        assert!(d.procedure_wakes.contains_key(&fixtures::CHANGE));
        if restart {
            // The same durable change starts without the volatile request.
            d = first_change(Protection::Absent, Ci::Passed, true, false);
        }
        fixtures::finish_open(&mut d);
        let finished = fixtures::answer_next_without_method(
            &mut d,
            Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }),
        );
        let expected = if restart {
            change::Decision::Effect(change::Effect::Merge { head: fixtures::HEAD, base: fixtures::BASE })
        } else {
            change::Decision::Delegate(change::Delegate::Repair(change::Repair::Review { head: fixtures::BASE }))
        };
        let mut decided = false;
        for request in &finished {
            if let Request::ChangeDecision { decision, .. } = request {
                assert_eq!(*decision, expected, "restart {restart}");
                decided = true;
            }
        }
        assert!(decided, "{restart}: {finished:?}");
        if !restart {
            // Put the procedure at First again: the previous step already took its input.
            d.changes.insert(fixtures::CHANGE, row).expect("retained change");
            fixtures::step_change(&mut d);
            fixtures::answer_next(&mut d, Ok(Answer::Commit(fixtures::HEAD)));
            fixtures::answer_next(&mut d, Ok(Answer::Commit(fixtures::BASE)));
            fixtures::answer_next(&mut d, Ok(Answer::Pull(fixtures::open_pull())));
            fixtures::finish_open(&mut d);
            let finished = fixtures::answer_next_without_method(
                &mut d,
                Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }),
            );
            let mut merging = false;
            for request in &finished {
                if let Request::ChangeDecision {
                    decision: change::Decision::Effect(change::Effect::Merge { .. }),
                    ..
                } = request
                {
                    merging = true;
                }
            }
            assert!(merging, "a request is read once: {finished:?}");
        }
    }
}

#[test]
fn required_head_checks_ignore_a_failed_non_required_row() {
    use skein_forge::api::{Answer, Check, Op, Read};
    let protection = Protection::Rule(skein_forge::api::Protection {
        queue: false,
        signatures: false,
        linear: false,
        code_owners: false,
        bypass: skein_forge::api::Bypass::Never,
        branch: Box::from(b"main".as_slice()),
        contexts: Box::new([Box::from(b"ci".as_slice())]),
        approvals: 0,
        dismiss_stale: false,
    });
    // The failed lint row makes the pull's aggregate fail, too.
    let mut d = merging_change(protection, skein_forge::api::Ci::Failed);
    let (call, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(Read::Checks { commit: fixtures::HEAD }));
    let Answer::Checks(rows) = fixtures::checks(Check::Passed) else { unreachable!() };
    let mut lint = rows[0].clone();
    lint.context = Box::from(b"lint".as_slice());
    lint.check = Check::Failed;
    fixtures::answer(&mut d, call, Ok(Answer::Checks(Box::new([lint, rows[0].clone()]))));
    merge_after_base_reads(&mut d);
}

fn named_pull_verdict(number: u64) -> Box<[Request]> {
    use skein_forge::api::{Answer, Ci, Kind, Op, Read, State, Summary};
    let mut d = fixtures::connected_domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let mut row = fixtures::opening_row();
    row.pull = Some(1);
    outputs(&mut d, Event::Change { row: row.clone() });
    // Another change in the same repository must not wake with this pull.
    row.task = LATER_CHANGE;
    row.change.task = LATER_CHANGE;
    row.pull = Some(2);
    row.branch = Box::from(LATER_BRANCH);
    outputs(&mut d, Event::Change { row });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);
    outputs(
        &mut d,
        Event::Names {
            task: fixtures::CHANGE,
            resources: Box::new([Name { forge: REPO.forge, repository: REPO.repository, what: What::Pull(number) }]),
        },
    );
    let mut seen = Queue::uncapped();
    // At most a repository listing, the item, and the pull itself.
    for _ in 0_u32..3 {
        let (call, op) = fixtures::next_call(&mut d);
        if op == Op::Read(Read::Pull { number, ci: true }) {
            let mut pull = fixtures::open_pull();
            pull.number = number;
            pull.ci = Ci::Passed;
            for request in fixtures::answer(&mut d, call, Ok(Answer::Pull(pull))) {
                seen.push(request);
            }
            for request in ready(&mut d) {
                seen.push(request);
            }
            let mut values = skein_lib::List::with_capacity(seen.len());
            for _ in 0..seen.len() {
                values.push(seen.pop().expect("counted request")).expect("sized from observed passes");
            }
            return values.into_boxed();
        }
        let answer = if let Op::Read(Read::Items { .. }) = op {
            Answer::Items { cut: false, items: Box::new([]), more: false, now: env().now }
        } else {
            let Op::Read(Read::Item { number: read_number, .. }) = op else { panic!("{op:?}") };
            assert_eq!(read_number, number);
            Answer::Item {
                item: Summary {
                    labels: Box::new([]),
                    number,
                    kind: Kind::Pull,
                    state: State::Open,
                    author: 7,
                    key: None,
                    title: Box::new([]),
                    body: Box::new([]),
                    updated: env().now,
                },
                comments: Box::new([]),
                more: false,
            }
        };
        for request in fixtures::answer(&mut d, call, Ok(answer)) {
            seen.push(request);
        }
    }
    panic!("the named pull must be read");
}

#[test]
fn a_named_pulls_ci_changed_wakes_only_its_own_change() {
    let seen = named_pull_verdict(1);
    let mut wakes = 0_u32;
    for request in &seen {
        if let Request::WakeProcedure { task } = request {
            assert_eq!(*task, fixtures::CHANGE, "CI Changed: {seen:?}");
            wakes += 1;
        }
    }
    assert_eq!(wakes, 1, "one owning change wakes: {seen:?}");
}

#[test]
fn a_named_pulls_changed_without_an_owning_change_wakes_nothing() {
    let seen = named_pull_verdict(99);
    for request in &seen {
        if let Request::WakeProcedure { .. } = request {
            panic!("unowned Changed: {seen:?}");
        }
    }
}

#[test]
fn a_settling_change_relies_on_its_own_pull_watch_but_keeps_its_deadline() {
    use skein_forge::api::{Answer, Ci, Op, Read};
    use temper_engine_domain_forge_change as change;
    for (watch, compared, delay) in [
        (Some(1), true, LIMITS.client.settle),
        (Some(1), false, LIMITS.client.hinted),
        (Some(2), true, LIMITS.client.hinted),
        (None, true, LIMITS.client.hinted),
    ] {
        let mut d = first_change(Protection::Absent, Ci::Passed, false, false);
        fixtures::answer_next(&mut d, Ok(fixtures::checks(skein_forge::api::Check::Passed)));
        fixtures::answer_next(&mut d, Ok(fixtures::checks(skein_forge::api::Check::Passed)));
        fixtures::answer_next(
            &mut d,
            if compared {
                Ok(Answer::Commits { commits: Box::new([]), more: false })
            } else {
                Err(skein_forge::api::Error::Missing)
            },
        );
        let (reviews, op) = fixtures::next_call(&mut d);
        assert_eq!(op, Op::Read(Read::Reviews { number: 1, page: 1, skip: 0 }));
        if let Some(number) = watch {
            outputs(
                &mut d,
                Event::Names {
                    task: fixtures::CHANGE,
                    resources: Box::new([Name {
                        forge: REPO.forge,
                        repository: REPO.repository,
                        what: What::Pull(number),
                    }]),
                },
            );
        }
        let finished = fixtures::answer_ordinary(
            &mut d,
            reviews,
            Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }),
        );
        let until = Wall::from_nanos(env().wall.as_nanos() + delay.as_nanos());
        assert!(
            finished.contains(&Request::ChangeDecision {
                task: fixtures::CHANGE,
                decision: change::Decision::Wait { until: Some(until) },
                entry: None,
                evidence: None,
                close_at: None,
                close_refusal: None,
            }),
            "watch {watch:?}, compared {compared}: the pull wake replaces complete gathers, with a deadline: {finished:?}"
        );
    }
}

// Exercise admission, retained title and body, and the operation handed to the client.
fn projected_words(explicit_title: &[u8], words: &[u8]) -> skein_forge::api::Write {
    projected_words_at(explicit_title, words, CLIENT.op_bytes)
}

fn projected_words_at(explicit_title: &[u8], words: &[u8], op_bytes: u32) -> skein_forge::api::Write {
    let mut configured = env();
    configured.limits.client.op_bytes = op_bytes;
    let mut d = domain_with_limits(&configured.limits);
    fixtures::connect(&mut d);
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);

    let mut row = fixtures::opening_row();
    row.pending = None;
    row.effect = temper_engine_domain_forge_change::EffectResult::None;
    row.change.state = temper_engine_domain_forge_change::State::Opening { requested: false };
    row.title = explicit_title.into();
    row.body = words.into();
    let registered = outputs(&mut d, Event::Change { row });
    for request in &registered {
        if let Request::Refused { .. } | Request::ResourceRefused { .. } = request {
            panic!("change registration refused: {request:?}");
        }
    }
    assert_eq!(d.change(fixtures::CHANGE).unwrap().title.as_ref(), explicit_title);
    assert_eq!(d.change(fixtures::CHANGE).unwrap().body.as_ref(), words);
    start_opening(&mut d, fixtures::CHANGE, FIRST_ENTRY);
    fixtures::missing_pull_reads(&mut d);
    let green = fixtures::checks(skein_forge::api::Check::Passed);
    fixtures::answer_next(&mut d, Ok(green.clone()));
    fixtures::answer_next(&mut d, Ok(green));
    let (call, _) = fixtures::next_call(&mut d);
    let mut built = Queue::uncapped();
    // The final fresh read builds the effect using this row's operation bound.
    step(
        &mut d,
        &configured,
        Event::Client(skein_forge_client::Event::Answered {
            free: 0,
            rate: None,
            call,
            cost: 1,
            result: Ok(skein_forge::api::Answer::Commits { commits: Box::new([]), more: false }),
        }),
        &mut built,
    );
    let mut entry_built = false;
    for _ in 0..built.len() {
        if let Request::ChangeDecision { entry: Some(entry), .. } = built.pop().expect("counted output") {
            entry_built |= entry == FIRST_ENTRY;
        }
    }
    assert!(entry_built);
    step(&mut d, &configured, Event::Committed { entry: FIRST_ENTRY }, &mut Queue::uncapped());
    let (call, _) = fixtures::next_call(&mut d);
    step(
        &mut d,
        &configured,
        Event::Client(skein_forge_client::Event::Answered {
            free: 0,
            rate: None,
            call,
            cost: 1,
            result: Ok(skein_forge::api::Answer::Items {
                cut: false,
                items: Box::new([]),
                more: false,
                now: configured.now,
            }),
        }),
        &mut Queue::uncapped(),
    );
    let mut calls = Queue::uncapped();
    resume(&mut d, &configured, &mut calls);
    for _ in 0..calls.len() {
        if let Request::Call { op, .. } = calls.pop().expect("counted output") {
            let skein_forge::api::Op::Write(write) = op else { panic!("open write") };
            assert!(skein_forge::measure::write(&write).unwrap() <= u64::from(op_bytes));
            return write;
        }
    }
    panic!("projected forge call");
}

#[test]
fn change_words_past_operation_bound_register_whole_and_open_with_marked_cuts() {
    let words = "界".repeat(700);
    let skein_forge::api::Write::OpenPull { title, body, .. } = projected_words(words.as_bytes(), words.as_bytes())
    else {
        panic!("open pull")
    };
    assert!(title.len() <= 256);
    let title_prefix = title.strip_suffix("…".as_bytes()).expect("marked title");
    assert_eq!(title_prefix, "界".repeat(title_prefix.len() / 3).as_bytes());
    let body_prefix =
        body.strip_suffix("…\nThe change's full words are on its task in temper.".as_bytes()).expect("marked body");
    assert_eq!(body_prefix, "界".repeat(body_prefix.len() / 3).as_bytes());
}

#[test]
fn pull_bodies_fit_the_forge_bound_without_cutting_retained_words() {
    const OP_BYTES: u32 = 131_070; // call-room's reference payload less its separator.
    const BODY_BYTES: usize = 65_536;
    const MARKER: &[u8] = "…\nThe change's full words are on its task in temper.".as_bytes();
    // All three rows, including the reference-sized body, measured 5.9 ms of CPU together.
    for (bytes, cut) in [(BODY_BYTES, false), (BODY_BYTES + 1, true), (131_070, true)] {
        let mut words = skein_lib::bytes::zeroed(bytes);
        words.fill(b'r');
        let skein_forge::api::Write::OpenPull { body, .. } = projected_words_at(b"Small fix", &words, OP_BYTES) else {
            panic!("open pull")
        };
        assert_eq!(body.len(), BODY_BYTES, "{bytes} supplied bytes");
        if cut {
            let prefix = body.strip_suffix(MARKER).expect("marked body cut");
            assert_eq!(prefix, &words[..BODY_BYTES - MARKER.len()], "{bytes} supplied bytes");
        } else {
            assert_eq!(body, words, "{bytes} supplied bytes");
        }
    }
}

#[test]
fn change_words_within_operation_bound_keep_the_explicit_title() {
    let words = b"Small fix\nKeep the full specification.";
    let skein_forge::api::Write::OpenPull { title, body, .. } = projected_words(b"Small fix", words) else {
        panic!("open pull")
    };
    assert_eq!(title.as_ref(), b"Small fix");
    assert_eq!(body.as_ref(), words);
}

#[test]
fn change_paragraph_keeps_title_punctuation_and_whole_body() {
    let words = b"Add CSV export to the widget. Read src/main.rs to see how the widget works. Keep the export simple.";
    let skein_forge::api::Write::OpenPull { title, body, .. } = projected_words(b"Add CSV v1.2. export!", words) else {
        panic!("open pull")
    };
    assert_eq!(title.as_ref(), b"Add CSV v1.2. export!");
    assert_eq!(body.as_ref(), words);
}

/// The pull is titled by what the producer sent, never by the words its brief opened with.
#[test]
#[expect(clippy::disallowed_types, reason = "the test builds its words and rows from owned text")]
fn a_producers_title_is_its_pulls_whatever_its_brief_opened_with() {
    use temper_engine_domain_forge_change as change;
    for (brief, title) in [
        (b"CSV has landed on main (PR #2, acd48a6). Add JSON export.".as_slice(), b"Add JSON export".as_slice()),
        (b"In src/main.rs (which has `const TABLE`), add CSV export.", b"Add CSV export"),
        (b"Context. Add a versioned export.", b"Add v1.2. JSON export! Keep CSV."),
    ] {
        let mut d = delegate_waiting(change::State::Producing { requested: true }, change::Delegate::Produce);
        outputs(
            &mut d,
            Event::ProducedTitle {
                task: fixtures::CHANGE,
                child: 52,
                title: title.into(),
                report: b"pushed".as_slice().into(),
            },
        );
        let kept = d.change(fixtures::CHANGE).expect("change").title.clone();
        assert_eq!(kept.as_ref(), title, "{}", String::from_utf8_lossy(brief));
        let skein_forge::api::Write::OpenPull { title: opened, body, .. } = projected_words(&kept, brief) else {
            panic!("open pull")
        };
        assert_eq!(opened.as_ref(), title, "{}", String::from_utf8_lossy(brief));
        assert_eq!(body.as_ref(), brief);
    }
}

#[test]
fn a_pull_opens_with_its_title_fitted_to_the_bound_or_the_default_when_empty() {
    let x = |count: usize| "x".repeat(count);
    for (title, opened) in [
        (x(255), x(255)),
        (x(256), x(256)),
        (x(257), format!("{}…", x(253))),
        ("é".repeat(129), format!("{}…", "é".repeat(126))),
    ] {
        let skein_forge::api::Write::OpenPull { title: written, .. } = projected_words(title.as_bytes(), b"Words")
        else {
            panic!("open pull")
        };
        assert_eq!(written.as_ref(), opened.as_bytes(), "{} bytes", title.len());
    }
    let skein_forge::api::Write::OpenPull { title, .. } = projected_words(b"", b"Words") else { panic!("open pull") };
    assert_eq!(title.as_ref(), b"Update repository", "an empty title opens as the default");
}

#[test]
fn change_long_explicit_title_fits_the_byte_bound() {
    const WORDS: usize = 50; // Eight bytes per word exceed the pull's 256-byte title bound.
    let words = "Exports ".repeat(WORDS) + "widgets. Keep the full specification.";
    let skein_forge::api::Write::OpenPull { title, .. } = projected_words(words.as_bytes(), words.as_bytes()) else {
        panic!("open pull")
    };
    assert_eq!(title.len(), 256);
    assert_eq!(title.strip_suffix("…".as_bytes()).expect("marked cut"), &words.as_bytes()[..253]);
}

#[test]
fn oversized_gate_remarks_are_marked_before_they_are_saved() {
    use temper_engine_domain_forge_change as change;
    let mut d = fixtures::connected_domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let mut row = fixtures::opening_row();
    row.change.last_head = Some(fixtures::HEAD);
    row.delegate = Some((52, change::Delegate::Gate { number: 1, head: fixtures::HEAD }));
    row.delegate_status = change::Status::Pending;
    outputs(&mut d, Event::Change { row });
    let words = "Please include the pull request's number and address. ".repeat(100);
    outputs(
        &mut d,
        Event::DelegateResult {
            ended_at: None,
            task: fixtures::CHANGE,
            child: 52,
            status: change::Status::Failed,
            review_verdict: false,
            no_change: false,
            flake: false,
            no_test: false,
            failed: false,
            lost: false,
            cancelled: false,
            words: words.as_bytes().into(),
        },
    );
    let saved = &d.change(fixtures::CHANGE).expect("test fixture").gate_remarks[0].words;
    let mut kept = None;
    for (at, pair) in saved.windows(2).enumerate() {
        if pair == b"\n[" {
            kept = Some(at);
        }
    }
    let kept = kept.expect("marked stored cut");
    assert!(words.as_bytes().starts_with(&saved[..kept]));
    let count = skein_lib::Decimal::of(u64::try_from(words.len() - kept).expect("test fixture"));
    assert_eq!(&saved[kept + 2..saved.len() - b" bytes cut]\n".len()], count.as_bytes());
    assert!(saved.ends_with(b" bytes cut]\n"));
    assert!(saved.len() <= usize::try_from(LIMITS.client.answer_bytes).expect("test fixture"));
}

#[test]
fn awaiting_a_producer_title_keeps_the_changes_stall_deadline() {
    use temper_engine_domain_forge_change as change;
    for expired in [false, true] {
        let mut d = fixtures::connected_domain();
        outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        outputs(&mut d, Event::CatchUp);

        let mut row = fixtures::opening_row();
        row.pending = None;
        row.effect = change::EffectResult::None;
        row.title = Box::new([]);
        row.delegate = Some((52, change::Delegate::Produce));
        row.change.state = change::State::Producing { requested: true };
        row.change.since = if expired {
            Wall::from_nanos(env().wall.as_nanos().saturating_sub(LIMITS.change_policy.stall.as_nanos()))
        } else {
            env().wall
        };
        outputs(&mut d, Event::Change { row });
        fixtures::missing_pull(&mut d);
        let finished = fixtures::finish_missing(&mut d);
        let decision = if expired {
            change::Decision::Hold(change::Cause::Stalled)
        } else {
            change::Decision::Wait { until: Some(WAIT_UNTIL) }
        };
        assert!(
            finished.contains(&Request::ChangeDecision {
                task: fixtures::CHANGE,
                decision,
                entry: None,
                evidence: None,
                close_at: None,
                close_refusal: None,
            }),
            "title wait: {finished:?}"
        );
        if expired {
            assert_eq!(
                d.change(fixtures::CHANGE).expect("change").change.state,
                change::State::Held {
                    was: Box::new(change::State::Producing { requested: true }),
                    hold: change::Hold::new(change::Cause::Stalled, env().wall),
                }
            );
        }
    }
}

#[test]
fn only_ci_and_landing_repairs_that_change_nothing_keep_their_successful_delegate_status() {
    use temper_engine_domain_forge_change as change;
    for (why, expected) in [
        (change::Repair::Ci, change::Status::Passed),
        (change::Repair::Semantic, change::Status::Passed),
        (change::Repair::Gate(9), change::Status::Failed),
        (change::Repair::Review { head: fixtures::HEAD }, change::Status::Failed),
        (change::Repair::Landing { gate: 9 }, change::Status::Passed),
        (
            change::Repair::LandingAt { gate: 9, candidate: fixtures::HEAD, settled: None, below: None },
            change::Status::Passed,
        ),
    ] {
        let mut d = delegate_waiting(
            change::State::Repairing { requested: true, why: why.clone() },
            change::Delegate::Repair(why),
        );
        producer_terminal(&mut d, true);
        assert_eq!(d.change(fixtures::CHANGE).expect("change").delegate_status, expected);
    }
}

#[test]
fn only_the_active_successful_repair_supplies_an_account() {
    use temper_engine_domain_forge_change as change;
    for (child, status, no_change, failed, cancelled, retained) in [
        (52, change::Status::Passed, false, false, false, true),
        (52, change::Status::Failed, false, true, false, false),
        (52, change::Status::Failed, false, false, true, false),
        (52, change::Status::Passed, true, false, false, true),
        (52, change::Status::Passed, false, true, false, false),
        (52, change::Status::Passed, false, false, true, false),
        (53, change::Status::Passed, false, false, false, false),
    ] {
        let mut d = fixtures::connected_domain();
        outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
        let mut row = fixtures::opening_row();
        row.delegate = Some((52, change::Delegate::Repair(change::Repair::Ci)));
        row.delegate_status = change::Status::Pending;
        row.change.state = change::State::Repairing { requested: true, why: change::Repair::Ci };
        row.result.repaired(&change::Repair::Ci, Some(fixtures::HEAD), LIMITS.client.answer_bytes);
        row.report = b"exports CSV".as_slice().into();
        outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
        outputs(
            &mut d,
            Event::ProducedTitle {
                task: fixtures::CHANGE,
                child,
                title: b"repair title".as_slice().into(),
                report: b"ignored title account".as_slice().into(),
            },
        );
        outputs(
            &mut d,
            Event::DelegateResult {
                review_verdict: false,
                ended_at: None,
                task: fixtures::CHANGE,
                child,
                status,
                no_change,
                flake: false,
                no_test: false,
                failed,
                lost: false,
                cancelled,
                words: b"Adds changes/2.md".as_slice().into(),
            },
        );
        let row = d.change(fixtures::CHANGE).expect("retained change");
        let account = match row.delegate_words.as_ref() {
            Some(words) => Some(words.bytes.as_ref()),
            None => None,
        };
        assert_eq!(account, if retained { Some(b"Adds changes/2.md".as_slice()) } else { None });
        assert!(
            skein_lib::bytes::find(&row.result.repairs.bytes, b"successful repair task").is_none(),
            "not yet classified at a fresh head"
        );
        assert_eq!(row.title.as_ref(), b"Small fix");
        assert_eq!(row.report.as_ref(), b"exports CSV");
    }
}

fn delegate_waiting(
    state: temper_engine_domain_forge_change::State,
    kind: temper_engine_domain_forge_change::Delegate,
) -> Domain {
    use temper_engine_domain_forge_change as change;
    let mut d = fixtures::connected_domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);

    let mut row = fixtures::opening_row();
    row.pending = None;
    row.effect = change::EffectResult::None;
    row.delegate = Some((52, kind));
    row.delegate_head = row.change.last_head;
    row.delegate_status = change::Status::Pending;
    row.title = Box::new([]);
    row.change.state = state;
    row.change.since = Wall::EPOCH;
    outputs(&mut d, Event::Change { row });
    d
}

fn verdict_terminal(d: &mut Domain, child: u64, words: &[u8]) -> Box<[Request]> {
    outputs(
        d,
        Event::DelegateResult {
            task: fixtures::CHANGE,
            child,
            ended_at: None,
            status: temper_engine_domain_forge_change::Status::Passed,
            review_verdict: false,
            no_change: false,
            flake: true,
            no_test: false,
            failed: false,
            lost: false,
            cancelled: false,
            words: words.into(),
        },
    )
}

fn producer_terminal(d: &mut Domain, no_change: bool) -> Box<[Request]> {
    outputs(
        d,
        Event::DelegateResult {
            review_verdict: false,
            ended_at: None,
            task: fixtures::CHANGE,
            child: 52,
            status: temper_engine_domain_forge_change::Status::Passed,
            no_change,
            flake: false,
            no_test: false,
            failed: false,
            lost: false,
            cancelled: false,
            words: b"Nothing applies".as_slice().into(),
        },
    )
}

fn waiting_step(live: bool, released: bool) -> Event {
    use temper_engine_domain_forge_change as change;
    Event::StepChange {
        task: fixtures::CHANGE,
        entry: fixtures::OPEN + 1,
        heard: change::Heard {
            review_request: None,
            closer_waiting: false,
            start_conflict: None,
            lacking: None,
            spend: None,
            delegate: change::Status::Pending,
            delegate_running: false,
            flake: false,
            no_test: false,
            delegate_live: live,
            effect: change::EffectResult::None,
            released,
            cancelled: false,
        },
        gates: Box::new([]),
        queue_repair_active: false,
        kept: false,
        merge_job: false,
        pending: Box::new([]),
    }
}

fn dependency_step() -> Event {
    use temper_engine_domain_forge_change as change;
    let Event::StepChange { task, entry, heard, gates, queue_repair_active, merge_job, .. } =
        waiting_step(false, false)
    else {
        panic!("change step")
    };
    Event::StepChange {
        task,
        entry,
        heard,
        gates,
        queue_repair_active,
        merge_job,
        kept: true,
        pending: Box::new([change::Pending { task: 11, kind: change::PendingKind::Other }]),
    }
}

#[test]
fn a_producer_title_wait_past_the_stall_waits_for_dependencies() {
    use temper_engine_domain_forge_change as change;
    let mut d = delegate_waiting(change::State::Producing { requested: true }, change::Delegate::Produce);
    outputs(&mut d, dependency_step());
    fixtures::missing_pull_reads(&mut d);
    let finished = fixtures::finish_missing(&mut d);
    assert!(
        finished.contains(&Request::ChangeDecision {
            task: fixtures::CHANGE,
            decision: change::Decision::Wait { until: None },
            entry: None,
            evidence: None,
            close_at: None,
            close_refusal: None,
        }),
        "{finished:?}"
    );
    let row = d.change(fixtures::CHANGE).expect("change");
    assert_eq!(row.change.state, change::State::Producing { requested: true });
    assert_eq!(row.change.since, env().wall);
}

#[test]
fn unknown_catch_up_retries_at_backoff_even_with_pending_dependencies() {
    use temper_engine_domain_forge_change as change;
    let clock = fixtures::gather_clock();
    let mut out = Queue::uncapped();
    let mut d = delegate_waiting(change::State::Producing { requested: false }, change::Delegate::Produce);
    d.changes.get_mut(&fixtures::CHANGE).expect("change").catch_up = Some(fixtures::HEAD);
    let since = d.change(fixtures::CHANGE).expect("change").change.since;
    step(&mut d, &clock, dependency_step(), &mut out);
    fixtures::answer_next_at(&mut d, &clock, Err(skein_forge::api::Error::Missing));
    fixtures::answer_next_at(&mut d, &clock, Ok(skein_forge::api::Answer::Commit(fixtures::BASE)));
    let finished = fixtures::answer_next_at(
        &mut d,
        &clock,
        Ok(skein_forge::api::Answer::Commits { commits: Box::new([]), more: true }),
    );
    let retry = fixtures::wall_after(&clock, fixtures::GATHER_BACKOFF);
    assert!(
        finished.contains(&Request::ChangeDecision {
            task: fixtures::CHANGE,
            decision: change::Decision::Wait { until: Some(retry) },
            entry: None,
            evidence: None,
            close_at: None,
            close_refusal: None,
        }),
        "{finished:?}"
    );
    let row = d.change(fixtures::CHANGE).expect("change");
    assert_eq!(row.change.state, change::State::Producing { requested: false });
    assert_eq!(row.change.since, since, "an undecided gather cannot move the policy clock");
}

#[test]
fn a_catch_up_without_a_merge_job_holds_on_the_reason() {
    use temper_engine_domain_forge_change as change;
    for (spec_bound, authorized, words) in [
        (None, true, b"change's merge: job kind 3 is not declared.".as_slice()),
        (Some(4096), false, b"change's merge: its authority does not delegate to the merge job."),
        (Some(32), true, b"change's merge: the job cannot be described within its spec bound."),
    ] {
        let clock = fixtures::gather_clock();
        let mut d = delegate_waiting(change::State::Producing { requested: false }, change::Delegate::Produce);
        if let Some(bound) = spec_bound {
            d.merge_kind(bound, 512);
        }
        let row = d.changes.get_mut(&fixtures::CHANGE).expect("change");
        row.catch_up = Some(fixtures::HEAD);
        row.change.last_head = None;
        row.delegate = None;
        row.delegate_status = change::Status::Unknown;
        let mut input = waiting_step(false, false);
        let Event::StepChange { merge_job, .. } = &mut input else { panic!("change step") };
        *merge_job = authorized;
        step(&mut d, &clock, input, &mut Queue::uncapped());
        fixtures::answer_next_at(&mut d, &clock, Err(skein_forge::api::Error::Missing));
        fixtures::answer_next_at(&mut d, &clock, Ok(skein_forge::api::Answer::Commit(fixtures::BASE)));
        let finished = fixtures::answer_next_at(
            &mut d,
            &clock,
            Ok(skein_forge::api::Answer::Commits {
                commits: Box::new([skein_forge::api::CommitMessage {
                    time: 0,
                    id: fixtures::HEAD,
                    parents: Box::new([]),
                    message: Box::new([]),
                }]),
                more: false,
            }),
        );
        assert!(
            finished.contains(&Request::ChangeDecision {
                task: fixtures::CHANGE,
                decision: change::Decision::Hold(change::Cause::Failed),
                entry: None,
                evidence: None,
                close_at: None,
                close_refusal: None,
            }),
            "{finished:?}"
        );
        assert_eq!(d.change(fixtures::CHANGE).expect("change").producer_failure.as_deref(), Some(words));
    }
}

#[test]
fn a_dependency_end_refreshes_producing_and_ends_only_its_unrequested_stall() {
    use change::{Cause, State};
    use temper_engine_domain_forge_change as change;
    let unrequested = State::Producing { requested: false };
    let requested = State::Producing { requested: true };
    for (state, refresh, end) in [
        (unrequested.clone(), true, false),
        (requested.clone(), true, false),
        (
            State::Held {
                was: Box::new(unrequested.clone()),
                hold: temper_engine_domain_forge_change::Hold::new(Cause::Stalled, Wall::EPOCH),
            },
            true,
            true,
        ),
        (
            State::Held {
                was: Box::new(requested),
                hold: temper_engine_domain_forge_change::Hold::new(Cause::Stalled, Wall::EPOCH),
            },
            false,
            false,
        ),
        (
            State::Held {
                was: Box::new(unrequested.clone()),
                hold: temper_engine_domain_forge_change::Hold::new(Cause::Questions, Wall::EPOCH),
            },
            false,
            false,
        ),
        (
            State::Held {
                was: Box::new(State::Checking { head: fixtures::HEAD }),
                hold: temper_engine_domain_forge_change::Hold::new(Cause::Stalled, Wall::EPOCH),
            },
            false,
            false,
        ),
        (State::Checking { head: fixtures::HEAD }, false, false),
    ] {
        let mut d = delegate_waiting(state.clone(), change::Delegate::Produce);
        d.changes.get_mut(&fixtures::CHANGE).expect("change").change.owns_turn = end;
        d.refresh_task_hold(fixtures::CHANGE, Some(TaskHold::Change { revision: 3 }));
        let before = d.change(fixtures::CHANGE).expect("change").clone();
        let finished = outputs(&mut d, Event::DependenciesMet { task: fixtures::CHANGE });
        let row = d.change(fixtures::CHANGE).expect("change");
        assert_eq!(row.change.since, if refresh { env().wall } else { before.change.since }, "{state:?}");
        assert_eq!(row.change.state, if end { unrequested.clone() } else { state });
        assert!(!row.change.owns_turn);
        assert_eq!(
            finished.contains(&Request::ChangeDecision {
                task: fixtures::CHANGE,
                decision: change::Decision::EndHold,
                entry: None,
                evidence: None,
                close_at: None,
                close_refusal: None,
            }),
            end
        );
        let mut saved = false;
        for request in &finished {
            if let Request::Save { record: Stored::ChangeHot(_), .. } = request {
                saved = true;
            }
            if let Request::ChangeDecision { decision: change::Decision::EndHold, .. } = request {
                assert!(saved, "the restored row is saved before its task's release");
            }
        }
        assert_eq!(saved, refresh);
        if !refresh {
            assert_eq!(*row, before);
        }
        if end {
            assert_engine_release_taken(&mut d);
        }
    }
}

#[test]
fn a_live_producer_title_wait_rearms_the_stall() {
    use temper_engine_domain_forge_change as change;
    let mut d = delegate_waiting(change::State::Producing { requested: true }, change::Delegate::Produce);
    // Refresh a step already reading, so restart must retain the live-task fact.
    fixtures::step_change(&mut d);
    outputs(&mut d, waiting_step(true, false));
    fixtures::missing_pull_reads(&mut d);
    fixtures::finish_missing(&mut d);
    // The overlapping wake restarts its reads before deciding.
    fixtures::missing_pull_reads(&mut d);
    let finished = fixtures::finish_missing(&mut d);
    assert!(
        finished.contains(&Request::ChangeDecision {
            task: fixtures::CHANGE,
            decision: change::Decision::Wait { until: Some(WAIT_UNTIL) },
            entry: None,
            evidence: None,
            close_at: None,
            close_refusal: None,
        }),
        "{finished:?}"
    );
    assert_eq!(d.change(fixtures::CHANGE).expect("change").change.since, env().wall);
    assert_eq!(d.change(fixtures::CHANGE).expect("change").change.state, change::State::Producing { requested: true });
}

#[test]
fn a_delegate_result_starts_the_stall_at_its_end_but_a_gate_does_not() {
    use temper_engine_domain_forge_change as change;
    for kind in [
        change::Delegate::Produce,
        change::Delegate::Repair(change::Repair::Ci),
        change::Delegate::Resolve { base: fixtures::BASE },
        change::Delegate::Merge { base: fixtures::BASE, from: Some(fixtures::HEAD) },
        change::Delegate::Gate { number: 1, head: fixtures::HEAD },
    ] {
        let mut d = delegate_waiting(change::State::Producing { requested: true }, kind.clone());
        producer_terminal(&mut d, false);
        let expected =
            if kind == (change::Delegate::Gate { number: 1, head: fixtures::HEAD }) { Wall::EPOCH } else { env().wall };
        assert_eq!(d.change(fixtures::CHANGE).expect("change").change.since, expected, "{kind:?}");
    }
    let mut d = delegate_waiting(change::State::Producing { requested: true }, change::Delegate::Produce);
    producer_terminal(&mut d, false);
    fixtures::missing_pull(&mut d);
    let finished = fixtures::finish_missing(&mut d);
    assert!(finished.contains(&Request::ChangeDecision {
        task: fixtures::CHANGE,
        decision: change::Decision::Wait { until: Some(WAIT_UNTIL) },
        entry: None,
        evidence: None,
        close_at: None,
        close_refusal: None,
    }));
    fixtures::missing_pull(&mut d);
    fixtures::answer_next(&mut d, Ok(fixtures::checks(skein_forge::api::Check::Passed)));
    fixtures::answer_next(&mut d, Ok(fixtures::checks(skein_forge::api::Check::Passed)));
    let (call, _) = fixtures::next_call(&mut d);
    let mut late = env();
    late.wall = WAIT_UNTIL;
    late.now = Time::from_nanos(WAIT_UNTIL.as_nanos());
    let mut out = Queue::uncapped();
    step(
        &mut d,
        &late,
        Event::Client(skein_forge_client::Event::Answered {
            call,
            free: 0,
            rate: None,
            cost: 1,
            result: Ok(skein_forge::api::Answer::Commits { commits: Box::new([]), more: false }),
        }),
        &mut out,
    );
    assert_eq!(
        d.change(fixtures::CHANGE).expect("change").change.state,
        change::State::Held {
            was: Box::new(change::State::Producing { requested: true }),
            hold: change::Hold::new(change::Cause::Stalled, late.wall)
        }
    );
}

#[test]
fn a_result_ends_only_a_stall_at_its_delegate_wait() {
    use temper_engine_domain_forge_change as change;
    for (was, kind, ends) in [
        (change::State::Producing { requested: true }, change::Delegate::Produce, true),
        (
            change::State::Repairing { requested: true, why: change::Repair::Ci },
            change::Delegate::Repair(change::Repair::Ci),
            true,
        ),
        (
            change::State::Resolving { requested: true, base: fixtures::BASE },
            change::Delegate::Resolve { base: fixtures::BASE },
            true,
        ),
        (
            change::State::Resolving { requested: true, base: fixtures::BASE },
            change::Delegate::Merge { base: fixtures::BASE, from: None },
            true,
        ),
        (change::State::Checking { head: fixtures::HEAD }, change::Delegate::Produce, false),
        (
            change::State::Gating { head: fixtures::HEAD, asked: Box::new([1]) },
            change::Delegate::Gate { number: 1, head: fixtures::HEAD },
            false,
        ),
        (change::State::Producing { requested: false }, change::Delegate::Produce, false),
    ] {
        let held = change::State::Held {
            was: Box::new(was.clone()),
            hold: change::Hold::new(change::Cause::Stalled, Wall::EPOCH),
        };
        let mut d = delegate_waiting(held.clone(), kind);
        d.refresh_task_hold(fixtures::CHANGE, Some(TaskHold::Change { revision: 3 }));
        let result = producer_terminal(&mut d, false);
        assert_eq!(d.change(fixtures::CHANGE).expect("change").change.state, if ends { was } else { held });
        assert_eq!(
            result.contains(&Request::ChangeDecision {
                task: fixtures::CHANGE,
                decision: change::Decision::EndHold,
                entry: None,
                evidence: None,
                close_at: None,
                close_refusal: None,
            }),
            ends
        );
        if ends {
            assert_engine_release_taken(&mut d);
            assert!(ready(&mut d).contains(&Request::WakeProcedure { task: fixtures::CHANGE }));
        }
    }
}

#[test]
fn a_stopped_task_keeps_its_hold_when_its_dependency_ends() {
    use change::{Cause, State};
    use temper_engine_domain_forge_change as change;
    let held = State::Held {
        was: Box::new(State::Producing { requested: false }),
        hold: change::Hold::new(Cause::Stalled, Wall::EPOCH),
    };
    for (task_hold, ends) in [(TaskHold::Change { revision: 3 }, true), (TaskHold::Blocked, false)] {
        let mut d = delegate_waiting(held.clone(), change::Delegate::Produce);
        d.refresh_task_hold(fixtures::CHANGE, Some(task_hold));
        let finished = outputs(&mut d, Event::DependenciesMet { task: fixtures::CHANGE });
        let end = Request::ChangeDecision {
            task: fixtures::CHANGE,
            decision: change::Decision::EndHold,
            entry: None,
            evidence: None,
            close_at: None,
            close_refusal: None,
        };
        let ended = finished.contains(&end);
        assert_eq!(ended, ends, "{task_hold:?}");
        let row = d.change(fixtures::CHANGE).expect("change");
        assert_eq!(matches!(row.change.state, State::Held { .. }), !ends, "{task_hold:?}");
    }
}

fn assert_engine_release_taken(d: &mut Domain) {
    let task = fixtures::CHANGE;
    let before = d.change(task).expect("released").clone();
    assert_eq!(before.task_release, Some(TaskRelease { revision: 3, at: env().wall, measure: false }));
    let repeated = outputs(d, Event::ReleaseChange { task, release: before.task_release.clone() });
    assert!(repeated.is_empty(), "no reset or read on deployment's release: {repeated:?}");
    assert_eq!(d.change(task), Some(&before));
}

#[test]
fn a_stalled_producers_title_and_result_open_its_pull_without_release() {
    use temper_engine_domain_forge_change as change;
    let mut d = delegate_waiting(
        change::State::Held {
            was: Box::new(change::State::Producing { requested: true }),
            hold: change::Hold::new(change::Cause::Stalled, Wall::EPOCH),
        },
        change::Delegate::Produce,
    );
    outputs(
        &mut d,
        Event::ProducedTitle {
            task: fixtures::CHANGE,
            child: 52,
            title: b"Delivered fix".as_slice().into(),
            report: b"Whole report".as_slice().into(),
        },
    );
    producer_terminal(&mut d, false);
    assert_eq!(d.change(fixtures::CHANGE).expect("change").title.as_ref(), b"Delivered fix");
    assert_eq!(d.change(fixtures::CHANGE).expect("change").report.as_ref(), b"Whole report");
    fixtures::missing_pull(&mut d);
    let finished = fixtures::finish_missing(&mut d);
    assert!(opens_pull(&finished), "{finished:?}");
}

#[test]
fn a_no_change_result_ends_a_stalled_producer_with_its_words() {
    use temper_engine_domain_forge_change as change;
    let mut d = delegate_waiting(
        change::State::Held {
            was: Box::new(change::State::Producing { requested: true }),
            hold: change::Hold::new(change::Cause::Stalled, Wall::EPOCH),
        },
        change::Delegate::Produce,
    );
    let result = producer_terminal(&mut d, true);
    assert!(result.contains(&Request::ChangeDecision {
        task: fixtures::CHANGE,
        decision: change::Decision::EndHold,
        entry: None,
        evidence: None,
        close_at: None,
        close_refusal: None,
    }));
    assert_eq!(
        d.change(fixtures::CHANGE).expect("change").change.state,
        change::State::NoChange { words: b"Nothing applies".as_slice().into() }
    );
    let finished = outputs(&mut d, waiting_step(false, false));
    assert!(finished.contains(&Request::ChangeDecision {
        task: fixtures::CHANGE,
        decision: change::Decision::NoChange,
        entry: None,
        evidence: None,
        close_at: None,
        close_refusal: None,
    }));
}

#[test]
fn a_questions_hold_keeps_the_result_until_release_and_says_no_change_words() {
    use temper_engine_domain_forge_change as change;
    for no_change in [false, true] {
        let held = change::State::Held {
            was: Box::new(change::State::Producing { requested: true }),
            hold: change::Hold::new(change::Cause::Questions, Wall::EPOCH),
        };
        let mut d = delegate_waiting(held.clone(), change::Delegate::Produce);
        outputs(
            &mut d,
            Event::ProducedTitle {
                task: fixtures::CHANGE,
                child: 52,
                title: b"Delivered fix".as_slice().into(),
                report: b"Whole report".as_slice().into(),
            },
        );
        let result = producer_terminal(&mut d, no_change);
        assert!(!result.contains(&Request::ChangeDecision {
            task: fixtures::CHANGE,
            decision: change::Decision::EndHold,
            entry: None,
            evidence: None,
            close_at: None,
            close_refusal: None,
        }));
        let row = d.change(fixtures::CHANGE).expect("change");
        assert_eq!(row.change.state, held);
        assert_eq!(row.title.as_ref(), b"Delivered fix");
        assert_eq!(row.report.as_ref(), b"Whole report");
        if no_change {
            assert_eq!(row.producer_failure.as_deref(), Some(b"Nothing applies".as_slice()));
            outputs(&mut d, waiting_step(false, true));
            fixtures::missing_pull_reads(&mut d);
            let finished = fixtures::finish_missing(&mut d);
            assert!(decided(&finished, change::Decision::NoChange), "{finished:?}");
            assert_eq!(
                d.change(fixtures::CHANGE).unwrap().change.state,
                change::State::NoChange { words: b"Nothing applies".as_slice().into() }
            );
        } else {
            outputs(&mut d, waiting_step(false, true));
            fixtures::missing_pull_reads(&mut d);
            let finished = fixtures::finish_missing(&mut d);
            assert!(opens_pull(&finished), "{finished:?}");
        }
    }
}

fn opens_pull(requests: &[Request]) -> bool {
    use temper_engine_domain_forge_change as change;
    for request in requests {
        if let Request::ChangeDecision { decision: change::Decision::Effect(change::Effect::Open), .. } = request {
            return true;
        }
    }
    false
}

// A settled update is interpreted by the top.
fn updating_entry(preparing: bool) -> (Domain, skein_forge_client::Entry) {
    let clock = env();
    updating_entry_with_attempt(
        preparing,
        Some(skein_forge_client::Attempt {
            sent: clock.now,
            deadline: clock.now,
            wall: clock.wall,
            expires: clock.wall,
        }),
    )
}

fn updating_entry_with_attempt(
    preparing: bool,
    attempt: Option<skein_forge_client::Attempt>,
) -> (Domain, skein_forge_client::Entry) {
    use skein_forge::api::{UpdateStyle, Write};
    use temper_engine_domain_forge_change as change;
    let mut d = fixtures::connected_domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);

    let mut row = fixtures::opening_row();
    row.pull = Some(1);
    row.change.updates = 1;
    row.change.state = if preparing {
        row.change.way = change::Way::Turn;
        change::State::Preparing { from: fixtures::HEAD, main: fixtures::BASE, ready_since: env().wall }
    } else {
        change::State::Updating { from: fixtures::HEAD, base: fixtures::BASE, ready_since: env().wall }
    };
    let mut entry = status(fixtures::OPEN, fixtures::CHANGE);
    entry.effect.write =
        Write::Update { number: 1, style: if preparing { UpdateStyle::Rebase } else { UpdateStyle::Merge } };
    entry.effect.condition = skein_forge_client::Condition::Update { head: fixtures::HEAD, base: fixtures::BASE };
    entry.attempt = attempt;
    outputs(&mut d, Event::Change { row });
    outputs(&mut d, Event::Enqueue { entry: entry.clone() });
    (d, entry)
}

fn settled_change(d: &mut Domain, outcome: skein_forge_client::Outcome) -> Box<[Request]> {
    let mut out = Queue::uncapped();
    domain::change_outcome(d, &env(), fixtures::OPEN, outcome, &mut out);
    let mut requests = skein_lib::List::uncapped();
    for _ in 0..out.len() {
        requests.push(out.pop().expect("counted output")).expect("uncapped test output");
    }
    requests.into_boxed()
}

fn assert_settled_account(d: &Domain, entry: &skein_forge_client::Entry, outcome: skein_forge_client::Outcome) {
    let row = d.change(fixtures::CHANGE).expect("settled change");
    assert_eq!(row.pending, None);
    assert_eq!(
        row.effect_account,
        Some(EffectAccount {
            entry: entry.number,
            words: effect_words::account(entry, Some(&adopted()), outcome).expect("failure's words"),
        })
    );
}

#[test]
fn an_update_lost_or_overtaken_is_let_go_with_its_account() {
    use skein_forge::api::Error;
    use skein_forge_client::Outcome;
    use temper_engine_domain_forge_change::EffectResult;
    for preparing in [false, true] {
        for error in [
            Error::Timeout,
            Error::Unavailable,
            Error::Stale,
            Error::BaseMoved { base: Some([6; 32]) },
            Error::BaseMoved { base: None },
        ] {
            let (mut d, entry) = updating_entry(preparing);
            settled_change(&mut d, Outcome::Failed(error));
            let row = d.change(fixtures::CHANGE).expect("settled update");
            assert_eq!(row.effect, EffectResult::None, "preparing={preparing}, {error:?}");
            assert!(row.effect_account.as_ref().expect("account").words.starts_with(b"update pull request: "));
            assert_settled_account(&d, &entry, Outcome::Failed(error));
        }
    }
}

fn decide_update_again(d: &mut Domain, preparing: bool, updates: u32) {
    use skein_forge::api::{Answer, CommitMessage, Op, Read};
    use temper_engine_domain_forge_change as change;
    fixtures::step_change(d);
    fixtures::answer_next(d, Ok(Answer::Commit(fixtures::HEAD)));
    fixtures::answer_next(d, Ok(Answer::Commit(fixtures::BASE)));
    fixtures::answer_next(d, Ok(Answer::Pull(fixtures::open_pull())));
    fixtures::answer_next(d, Ok(fixtures::checks(skein_forge::api::Check::Passed)));
    let (call, op) = fixtures::next_call(d);
    assert_eq!(op, Op::Read(Read::Commits { before: fixtures::HEAD, after: fixtures::BASE, page: 1 }));
    fixtures::answer(
        d,
        call,
        Ok(Answer::Commits {
            commits: Box::new([CommitMessage {
                time: 0,
                id: fixtures::BASE,
                parents: Box::new([fixtures::HEAD]),
                message: b"base ahead".as_slice().into(),
            }]),
            more: false,
        }),
    );
    let (call, op) = fixtures::next_call(d);
    assert_eq!(op, Op::Read(Read::Commits { before: fixtures::BASE, after: fixtures::HEAD, page: 1 }));
    fixtures::answer(d, call, Err(skein_forge::api::Error::TooLarge(skein_forge::api::Excess::unnamed())));
    let decided = fixtures::answer_next(d, Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }));
    let effect = if preparing {
        change::Effect::Prepare { head: fixtures::HEAD, main: fixtures::BASE }
    } else {
        change::Effect::Update { head: fixtures::HEAD, base: fixtures::BASE }
    };
    let mut found = false;
    for request in &decided {
        if let Request::ChangeDecision {
            task: fixtures::CHANGE,
            decision: change::Decision::Effect(chosen),
            entry: Some(FIRST_ENTRY),
            ..
        } = request
        {
            assert_eq!(*chosen, effect);
            found = true;
        }
    }
    assert!(found, "new effect {effect:?} under a fresh entry");
    let row = d.change(fixtures::CHANGE).expect("new update");
    assert_eq!(row.pending, Some(FIRST_ENTRY));
    assert_eq!(row.change.updates, updates);
    let state = if preparing {
        change::State::Preparing { from: fixtures::HEAD, main: fixtures::BASE, ready_since: env().wall }
    } else {
        change::State::Updating { from: fixtures::HEAD, base: fixtures::BASE, ready_since: env().wall }
    };
    assert_eq!(row.change.state, state);
    assert!(built_entry(&decided, FIRST_ENTRY));
}

#[test]
fn a_let_go_update_reads_the_base_it_asked_for_after_main_moves_on() {
    use skein_forge::api::{Answer, Error, Op, Read};
    use temper_engine_domain_forge_change as change;
    const NEW: skein_forge::api::Commit = [5; 32];
    const BASE2: skein_forge::api::Commit = [6; 32];
    for error in [Error::Timeout, Error::Unavailable, Error::Stale] {
        let (mut d, _) = updating_entry_with_attempt(false, None);
        let name = run_branch(b"51");
        outputs(
            &mut d,
            Event::Restore { record: Stored::BranchHead(BranchHead { name, commit: fixtures::HEAD, owned: true }) },
        );
        // The outbox admitted the update; persist its first send before letting it go.
        fixtures::send_write(&mut d, fixtures::OPEN);
        // Apply the let-go outcome after the client's retry policy has finished.
        let outcome = skein_forge_client::Outcome::Failed(error);
        domain::writes::outbox::outcome(&mut d, fixtures::CHANGE, fixtures::OPEN, outcome, &mut Queue::uncapped());
        settled_change(&mut d, outcome);
        let base = Name {
            forge: REPO.forge,
            repository: REPO.repository,
            what: What::Branch(Box::new([b"main".as_slice().into()])),
        };
        d.heads.insert(base.clone(), BranchHead { name: base, commit: BASE2, owned: false }).unwrap();
        let mut clock = env();
        fixtures::step_change(&mut d);
        fixtures::answer_next(&mut d, Ok(Answer::Commit(NEW)));
        let (call, op) = fixtures::next_call(&mut d);
        assert_eq!(op, Op::Read(Read::Commits { before: NEW, after: fixtures::HEAD, page: 1 }));
        fixtures::answer(&mut d, call, Ok(Answer::Commits { commits: Box::new([]), more: false }));
        let (call, op) = fixtures::next_call(&mut d);
        assert_eq!(op, Op::Read(Read::Commits { before: NEW, after: fixtures::BASE, page: 1 }));
        fixtures::answer(&mut d, call, Ok(Answer::Commits { commits: Box::new([]), more: false }));
        fixtures::advance(&mut d, &mut clock, Duration::from_secs(1));
        outputs(&mut d, fixtures::change_step());
        fixtures::answer_next(&mut d, Ok(Answer::Commit(NEW)));
        fixtures::answer_next(&mut d, Ok(Answer::Commit(BASE2)));
        let mut pull = fixtures::open_pull();
        pull.commit = NEW;
        pull.ci = skein_forge::api::Ci::Pending;
        fixtures::answer_next(&mut d, Ok(Answer::Pull(pull)));
        fixtures::answer_next(&mut d, Ok(fixtures::checks(skein_forge::api::Check::Passed)));
        let (call, op) = fixtures::next_call(&mut d);
        assert_eq!(op, Op::Read(Read::Commits { before: NEW, after: fixtures::BASE, page: 1 }), "{error:?}");
        fixtures::answer(&mut d, call, Ok(Answer::Commits { commits: Box::new([]), more: false }));
        fixtures::answer_next(&mut d, Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }));
        let row = d.change(fixtures::CHANGE).unwrap();
        assert_eq!(row.change.state, change::State::Checking { head: NEW });
        assert_eq!(row.change.clean.as_ref(), &[fixtures::HEAD]);
        assert_eq!(
            d.branch_head(&Name {
                forge: REPO.forge,
                repository: REPO.repository,
                what: What::Branch(Box::new([b"temper".as_slice().into(), b"51".as_slice().into()]))
            }),
            Some(NEW)
        );
    }
}

#[test]
fn a_let_go_update_is_decided_again() {
    for preparing in [false, true] {
        for error in [
            skein_forge::api::Error::Timeout,
            skein_forge::api::Error::BaseMoved { base: Some([6; 32]) },
            skein_forge::api::Error::BaseMoved { base: None },
        ] {
            let (mut d, _) = updating_entry(preparing);
            let settled = settled_change(&mut d, skein_forge_client::Outcome::Failed(error));
            assert!(settled.contains(&Request::ChangeDecision {
                task: fixtures::CHANGE,
                decision: temper_engine_domain_forge_change::Decision::None,
                entry: None,
                evidence: None,
                close_at: None,
                close_refusal: None,
            }));
            decide_update_again(&mut d, preparing, 2);
        }
    }
}

#[test]
fn a_let_go_update_restored_is_decided_again() {
    for preparing in [false, true] {
        let (mut d, _) = updating_entry(preparing);
        let settled = settled_change(&mut d, skein_forge_client::Outcome::Failed(skein_forge::api::Error::Stale));
        let mut saved = None;
        for request in settled {
            if let Request::Save { record: Stored::ChangeHot(row), .. } = request {
                saved = Some(row);
            }
        }
        let saved = saved.expect("saved let-go");
        assert_eq!(saved.pending, None);
        assert_eq!(saved.effect, temper_engine_domain_forge_change::EffectResult::None);
        let mut restored = fixtures::connected_domain();
        outputs(&mut restored, Event::Restore { record: Stored::Repository(adopted()) });
        let cold = d.change_cold.get(&saved.task).unwrap().clone();
        outputs(&mut restored, Event::Restore { record: Stored::ChangeCold(Box::new(cold)) });
        outputs(&mut restored, Event::Restore { record: Stored::ChangeHot(saved) });
        assert_eq!(restored.restore_fit_failure(), None);
        outputs(&mut restored, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        outputs(&mut restored, Event::CatchUp);

        decide_update_again(&mut restored, preparing, 2);
    }
}

#[test]
fn an_update_refused_for_good_still_fails() {
    use skein_forge::api::Error;
    use temper_engine_domain_forge_change::EffectResult;
    for (error, expected) in [
        (Error::Protected, EffectResult::Failed),
        (Error::Forbidden, EffectResult::Failed),
        (Error::Closed, EffectResult::Failed),
        (Error::Refused, EffectResult::Failed),
        (Error::Conflict, EffectResult::Conflict),
    ] {
        for preparing in [false, true] {
            let (mut d, entry) = updating_entry(preparing);
            let outcome = skein_forge_client::Outcome::Failed(error);
            settled_change(&mut d, outcome);
            assert_eq!(d.change(fixtures::CHANGE).expect("refused update").effect, expected, "{error:?}");
            assert_settled_account(&d, &entry, outcome);
        }
    }
}

#[test]
fn only_an_update_is_let_go() {
    use skein_forge::api::{Error, Write};
    for write in [
        Write::Merge { number: 1, head: fixtures::HEAD, how: skein_forge::api::MergeHow::Style },
        Write::OpenPull {
            title: b"fix".as_slice().into(),
            body: Box::new([]),
            head: b"temper/51".as_slice().into(),
            base: b"main".as_slice().into(),
        },
    ] {
        for error in [Error::Stale, Error::Timeout] {
            let (mut d, mut entry) = updating_entry(false);
            entry.effect.write = write.clone();
            // Keep the pending identity while choosing another operation.
            d.entries.get_mut(&entry.number).expect("pending entry").entry = entry.clone();
            let outcome = skein_forge_client::Outcome::Failed(error);
            settled_change(&mut d, outcome);
            assert_eq!(
                d.change(fixtures::CHANGE).expect("failed write").effect,
                temper_engine_domain_forge_change::EffectResult::Failed
            );
            assert_settled_account(&d, &entry, outcome);
        }
    }
}

#[test]
fn a_merge_refused_by_protection_fails_with_the_protection_words() {
    use skein_forge::api::{Error, Write};
    let (mut d, mut entry) = updating_entry(false);
    entry.effect.write = Write::Merge { number: 1, head: fixtures::HEAD, how: skein_forge::api::MergeHow::Style };
    // Keep the pending identity while choosing another operation.
    d.entries.get_mut(&entry.number).expect("pending entry").entry = entry.clone();
    let outcome = skein_forge_client::Outcome::Failed(Error::Protected);
    settled_change(&mut d, outcome);
    assert_eq!(
        d.change(fixtures::CHANGE).expect("refused merge").effect,
        temper_engine_domain_forge_change::EffectResult::Failed
    );
    assert_settled_account(&d, &entry, outcome);
    let words = &d.change(fixtures::CHANGE).expect("refused merge").effect_account.as_ref().expect("account").words;
    assert!(skein_lib::bytes::find(words, b"forge protection refused the write").is_some(), "{words:?}");
}

#[test]
fn a_release_of_a_failed_update_drops_its_result() {
    use temper_engine_domain_forge_change as change;
    for preparing in [false, true] {
        for (effect, update_state, expected) in [
            (change::EffectResult::Failed, true, change::EffectResult::None),
            (change::EffectResult::Stale, true, change::EffectResult::None),
            (change::EffectResult::Conflict, true, change::EffectResult::Conflict),
            (change::EffectResult::Failed, false, change::EffectResult::Failed),
        ] {
            let (mut d, _) = updating_entry(preparing);
            let mut row = d.change(fixtures::CHANGE).expect("update").clone();
            row.pending = None;
            row.effect = effect;
            let was = if update_state { row.change.state } else { change::State::Opening { requested: true } };
            row.change.state =
                change::State::Held { was: Box::new(was), hold: change::Hold::new(change::Cause::Failed, Wall::EPOCH) };
            d.changes.insert(row.task, row).expect("existing change slot");
            outputs(&mut d, Event::ReleaseChange { task: fixtures::CHANGE, release: None });
            assert_eq!(d.change(fixtures::CHANGE).expect("released").effect, expected);
            if expected == change::EffectResult::None {
                decide_update_again(&mut d, preparing, 2);
            }
        }
    }
}

#[test]
fn a_stored_held_update_keeps_its_hold_and_its_words() {
    use temper_engine_domain_forge_change as change;
    for preparing in [false, true] {
        let (mut d, entry) = updating_entry(preparing);
        settled_change(&mut d, skein_forge_client::Outcome::Held);
        assert_eq!(d.change(fixtures::CHANGE).expect("held entry").effect, change::EffectResult::Failed);
        assert_settled_account(&d, &entry, skein_forge_client::Outcome::Held);
        assert!(
            d.change(fixtures::CHANGE)
                .expect("held entry")
                .effect_account
                .as_ref()
                .expect("account")
                .words
                .starts_with(b"update pull request: uncertain: it may or may not have been made; ")
        );
        // A fresh snapshot puts the failed update on hold.
        let was = d.change(fixtures::CHANGE).expect("update").change.state.clone();
        fixtures::step_change(&mut d);
        fixtures::answer_next(&mut d, Ok(skein_forge::api::Answer::Commit(fixtures::HEAD)));
        fixtures::answer_next(&mut d, Ok(skein_forge::api::Answer::Commit(fixtures::BASE)));
        fixtures::answer_next(&mut d, Ok(skein_forge::api::Answer::Pull(fixtures::open_pull())));
        fixtures::finish_open(&mut d);
        fixtures::answer_next(
            &mut d,
            Ok(skein_forge::api::Answer::Reviews { reviews: Box::new([]), more: false, cut: false }),
        );
        assert_eq!(
            d.change(fixtures::CHANGE).expect("held change").change.state,
            change::State::Held { was: Box::new(was), hold: change::Hold::new(change::Cause::Failed, env().wall) }
        );
        outputs(&mut d, Event::ReleaseChange { task: fixtures::CHANGE, release: None });
        // Failed is not an Updates hold, so releasing it keeps the first attempt's count.
        assert_eq!(d.change(fixtures::CHANGE).expect("released update").change.updates, 1);
        decide_update_again(&mut d, preparing, 2);
    }
}

#[test]
fn a_release_keeps_the_repair_and_resolution_tasks_made_before_it() {
    use temper_engine_domain_forge_change as change;
    let mut d = delegate_waiting(
        change::State::Repairing { requested: true, why: change::Repair::Gate(1) },
        change::Delegate::Repair(change::Repair::Gate(1)),
    );
    outputs(
        &mut d,
        Event::Delegated {
            task: fixtures::CHANGE,
            child: 90,
            kind: change::Delegate::Resolve { base: fixtures::BASE },
            close_at: None,
            recipe: None,
        },
    );
    outputs(
        &mut d,
        Event::Delegated {
            task: fixtures::CHANGE,
            child: 52,
            kind: change::Delegate::Repair(change::Repair::Gate(1)),
            close_at: None,
            recipe: None,
        },
    );
    let row = d.changes.get_mut(&fixtures::CHANGE).expect("live change");
    row.change.repairs = 1;
    row.change.resolutions = 1;
    row.change.state = change::State::Held {
        was: Box::new(row.change.state.clone()),
        hold: change::Hold::new(change::Cause::Failed, Wall::EPOCH),
    };
    outputs(&mut d, Event::ReleaseChange { task: fixtures::CHANGE, release: None });
    assert_eq!(d.change(fixtures::CHANGE).expect("released").change.repairs, 1);
    outputs(&mut d, waiting_step(false, true));
    fixtures::missing_pull_reads(&mut d);
    let made = fixtures::finish_missing(&mut d);
    assert!(
        made.contains(&Request::ChangeDecision {
            task: fixtures::CHANGE,
            decision: change::Decision::Delegate(change::Delegate::Repair(change::Repair::Gate(1))),
            entry: None,
            evidence: None,
            close_at: None,
            close_refusal: None,
        }),
        "{made:?}"
    );
    outputs(
        &mut d,
        Event::Delegated {
            task: fixtures::CHANGE,
            child: 53,
            kind: change::Delegate::Repair(change::Repair::Gate(1)),
            close_at: None,
            recipe: None,
        },
    );
    let row = d.change(fixtures::CHANGE).expect("second repair");
    assert_eq!(row.change.repairs, 2);
    assert_eq!(row.repair_tasks.as_ref(), &[52, 53]);
    assert_eq!(row.resolution_tasks.as_ref(), &[90]);
}

/// One required context gives the gather a reason to read rows, not the pull's verdict.
fn ci_protection(required: bool) -> Protection {
    if !required {
        return Protection::Absent;
    }
    Protection::Rule(skein_forge::api::Protection {
        queue: false,
        signatures: false,
        linear: false,
        code_owners: false,
        bypass: skein_forge::api::Bypass::Never,
        branch: Box::from(b"main".as_slice()),
        contexts: Box::new([Box::from(b"ci".as_slice())]),
        approvals: 0,
        dismiss_stale: false,
    })
}

#[test]
fn head_ci_contexts_are_read_once_per_gather() {
    use skein_forge::api::{Answer, Check, Ci, Op, Read};
    use temper_engine_domain_forge_change as change;
    for (name, required, same_base) in [
        ("pending pull needs job links", false, false),
        ("required context rows serve execution", true, false),
        ("equal base reuses head checks", false, true),
    ] {
        let mut d = fixtures::connected_domain();
        let mut repository = adopted();
        repository.protection = ci_protection(required);
        outputs(&mut d, Event::Restore { record: Stored::Repository(repository) });
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        outputs(&mut d, Event::CatchUp);

        let mut row = fixtures::opening_row();
        row.pending = None;
        row.effect = change::EffectResult::None;
        row.pull = Some(1);
        row.change.state = change::State::Checking { head: fixtures::HEAD };
        outputs(&mut d, Event::Change { row });
        if same_base {
            seen_base(&mut d, fixtures::HEAD);
        }
        fixtures::step_change(&mut d);
        fixtures::answer_next(&mut d, Ok(Answer::Commit(fixtures::HEAD)));
        let base = if same_base { fixtures::HEAD } else { fixtures::BASE };
        fixtures::answer_next(&mut d, Ok(Answer::Commit(base)));
        let (call, op) = fixtures::next_call(&mut d);
        let expected = Read::Pull { number: 1, ci: !required };
        assert_eq!(op, Op::Read(expected), "{name}");
        let mut pull = fixtures::open_pull();
        pull.ci = if required { Ci::None } else { Ci::Pending };
        fixtures::answer(&mut d, call, Ok(Answer::Pull(pull)));
        let (call, op) = fixtures::next_call(&mut d);
        assert_eq!(op, Op::Read(Read::Checks { commit: fixtures::HEAD }));
        fixtures::answer(&mut d, call, Ok(fixtures::checks(Check::Pending)));
        if !same_base {
            let (call, op) = fixtures::next_call(&mut d);
            assert_eq!(op, Op::Read(Read::Checks { commit: base }));
            fixtures::answer(&mut d, call, Ok(fixtures::checks(Check::Passed)));
        }
        assert_eq!(d.panel_ci.get(&fixtures::CHANGE).unwrap().status, change::Status::Pending, "{name}: head verdict");
        if !same_base {
            let (call, op) = fixtures::next_call(&mut d);
            assert_eq!(op, Op::Read(Read::Commits { before: fixtures::HEAD, after: base, page: 1 }));
            fixtures::answer(&mut d, call, Ok(Answer::Commits { commits: Box::new([]), more: false }));
        }
        let (call, op) = fixtures::next_call(&mut d);
        assert_eq!(
            op,
            Op::Read(Read::Reviews { number: 1, page: 1, skip: 0 }),
            "{name}: equality needs no ancestry read"
        );
        let finished = fixtures::answer_ordinary(
            &mut d,
            call,
            Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }),
        );
        let mut decided = false;
        for request in &finished {
            if let Request::ChangeDecision { decision: change::Decision::NoChange, .. } = request {
                decided |= same_base;
            }
            if let Request::ChangeDecision { decision: change::Decision::Wait { .. }, .. } = request {
                decided |= !same_base;
            }
        }
        assert!(decided, "{name}: {finished:?}");
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one table checks failed-job reads, classification, bounds and the emitted write"
)]
fn failed_head_jobs_are_read_once_and_only_runner_faults_run_again() {
    use change::{Cause, Decision, Delegate, Effect, Repair};
    use skein_forge::api::{Answer, Check, Ci, CommitMessage, Conclusion, JobAttempt, Op, Read, Status, Write};
    use temper_engine_domain_forge_change as change;
    let again = Decision::Effect(Effect::Rerun { head: fixtures::HEAD });
    let repair = Decision::Delegate(Delegate::Repair(Repair::Ci));
    let hold = Decision::Hold(Cause::Runner);
    for (name, failed_step, attempt, bound, check_state, cancelled, mixed, missing, expected, account) in [
        ("set-up", Some(0), 1, 1, Check::Failed, false, false, false, again.clone(), Some("set-up failed")),
        ("distinct runs", Some(0), 1, 1, Check::Failed, false, false, false, again.clone(), Some("set-up failed")),
        ("one job exhausted", Some(0), 1, 1, Check::Failed, false, false, false, hold.clone(), None),
        ("completion", Some(3), 1, 1, Check::Failed, false, false, false, again.clone(), Some("completion failed")),
        ("no step", None, 1, 1, Check::Failed, false, false, false, again.clone(), Some("no step failed")),
        ("unreadable", Some(0), 1, 1, Check::Failed, false, false, false, repair.clone(), None),
        ("workflow", Some(1), 1, 1, Check::Failed, false, false, false, repair.clone(), None),
        ("mixed", Some(0), 1, 1, Check::Failed, false, true, false, repair.clone(), None),
        ("bound", Some(0), 2, 1, Check::Failed, false, false, false, hold.clone(), None),
        ("disabled", Some(0), 1, 0, Check::Failed, false, false, false, hold, None),
        ("cancelled", Some(0), 1, 1, Check::Failed, true, false, false, again.clone(), Some("cancelled")),
        ("no job", Some(0), 1, 1, Check::Failed, false, false, true, repair, None),
        ("passed", Some(0), 2, 1, Check::Passed, false, false, false, Decision::Ready, None),
        ("pending", Some(0), 1, 1, Check::Pending, false, false, false, Decision::Wait { until: None }, None),
    ] {
        let mut clock = env();
        clock.limits.change_policy.reruns = bound;
        let mut d = fixtures::connected_domain();
        let mut repository = adopted();
        repository.protection = ci_protection(false);
        outputs(&mut d, Event::Restore { record: Stored::Repository(repository) });
        standing::without_standing_gate(&mut d, 5);
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        outputs(&mut d, Event::CatchUp);

        let mut row = fixtures::opening_row();
        row.pending = None;
        row.effect = change::EffectResult::None;
        row.pull = Some(1);
        row.change.state = change::State::Checking { head: fixtures::HEAD };
        outputs(&mut d, Event::Change { row });
        let job = JobAttempt { head: fixtures::HEAD, run: 7, job: 41, attempt };
        let mut checks = skein_lib::List::with_capacity(3);
        for (context, job) in [
            (b"ci/test".as_slice(), job),
            (
                b"ci/other",
                JobAttempt {
                    job: 42,
                    run: if name == "distinct runs" { 8 } else { 7 },
                    attempt: if name == "one job exhausted" { 2 } else { attempt },
                    ..job
                },
            ),
            (b"ci/duplicate", job),
        ] {
            checks
                .push(Status {
                    at: Time::ZERO,
                    context: context.into(),
                    check: check_state,
                    description: Box::new([]),
                    url: Box::new([]),
                    job: if missing { None } else { Some(job) },
                })
                .expect("three checks");
        }
        let mut run = fixtures::failed_run(job, failed_step);
        if cancelled {
            run.jobs[0].conclusion = Some(Conclusion::Cancelled);
        }
        let mut other = run.jobs[0].clone();
        other.id = 42;
        if name == "one job exhausted" {
            other.attempt = 2;
        }
        if mixed {
            other.step = Some(skein_forge::api::Step { number: 1, name: Box::new([]) });
        }
        run.jobs = Box::new([run.jobs[0].clone(), other]);
        let mut out = Queue::uncapped();
        step(&mut d, &clock, fixtures::change_step(), &mut out);
        let mut runs = 0_u32;
        let mut decision = None;
        for _ in 0_u32..20 {
            if decision.is_some() {
                break;
            }
            let (call, op) = fixtures::next_call(&mut d);
            let unreadable = name == "unreadable" && matches!(&op, Op::Read(Read::Run { .. }));
            let answer = match op {
                Op::Read(Read::Branch { branch }) => {
                    Answer::Commit(if branch.as_ref() == b"main" { fixtures::BASE } else { fixtures::HEAD })
                }
                Op::Read(Read::Pull { .. }) => {
                    let mut pull = fixtures::open_pull();
                    pull.ci = match check_state {
                        Check::Failed => Ci::Failed,
                        Check::Passed => Ci::Passed,
                        Check::Pending => Ci::Pending,
                    };
                    Answer::Pull(pull)
                }
                Op::Read(Read::Checks { commit }) if commit == fixtures::HEAD => {
                    Answer::Checks(checks.clone().into_boxed())
                }
                Op::Read(Read::Checks { .. }) => fixtures::checks(Check::Passed),
                Op::Read(Read::Run { run: id }) => {
                    assert!(id == 7 || id == 8);
                    runs += 1;
                    let mut answer = run.clone();
                    answer.id = id;
                    Answer::Run(answer)
                }
                Op::Read(Read::Commits { before, .. }) => Answer::Commits {
                    commits: if before == fixtures::HEAD {
                        Box::new([])
                    } else {
                        Box::new([CommitMessage {
                            time: 0,
                            id: fixtures::HEAD,
                            parents: Box::new([]),
                            message: Box::new([]),
                        }])
                    },
                    more: false,
                },
                Op::Read(Read::Reviews { .. }) => Answer::Reviews { reviews: Box::new([]), more: false, cut: false },
                Op::Read(Read::Compare { before, after }) => {
                    Answer::Compare { base: None, before, after, ahead: 1, behind: 0, changed: 0, files: Box::new([]) }
                }
                other @ (Op::Read(_) | Op::Write(_)) => panic!("{name}: unexpected {other:?}"),
            };
            let mut answered = Queue::uncapped();
            step(
                &mut d,
                &clock,
                Event::Client(skein_forge_client::Event::Answered {
                    call,
                    free: 0,
                    rate: None,
                    cost: 1,
                    result: if unreadable { Err(skein_forge::api::Error::Missing) } else { Ok(answer) },
                }),
                &mut answered,
            );
            d.reclaim();
            while let Some(request) = answered.pop() {
                if let Request::ChangeDecision { decision: choice, .. } = request {
                    decision = Some(choice);
                }
            }
        }
        assert_eq!(
            runs,
            u32::from(check_state != Check::Passed && !missing) + u32::from(name == "distinct runs"),
            "{name}"
        );
        let decision = decision.expect("gather decided");
        if check_state == Check::Pending {
            assert_ne!(decision, again, "{name}");
        } else {
            assert_eq!(decision, expected, "{name}");
        }
        if let Some(reason) = account {
            let row = d.change(fixtures::CHANGE).expect("change");
            assert_eq!(row.change.repairs, 0);
            assert!(row.ci_recheck.is_none(), "runner reruns do not owe a repair measurement");
            assert_eq!(
                d.entries.get(&row.pending.expect("entry")).expect("entry").entry.effect.write,
                Write::Rerun { attempt: job }
            );
            let words = &row.effect_account.as_ref().expect("account").words;
            assert_eq!(words.as_ref(), format!("ran job 41 of ci/test again at 030303030303: {reason}").as_bytes());
        }
        if check_state == Check::Passed {
            assert_eq!(
                d.change(fixtures::CHANGE).expect("change").result.checks.bytes.as_ref(),
                b"",
                "passed CI without requested contexts keeps today's read path"
            );
        }
    }
}

/// A landing branch's move wakes the change's own merge states.
#[test]
fn a_moved_base_wakes_a_change_from_its_turn() {
    use skein_forge::api::Answer;
    use temper_engine_domain_forge_change as change;
    for state in [
        change::State::First { head: fixtures::HEAD, ready_since: env().wall },
        change::State::Landing { head: fixtures::HEAD },
    ] {
        let mut d = fixtures::connected_domain();
        outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
        let mut row = fixtures::opening_row();
        row.pending = None;
        row.change.state = state;
        outputs(&mut d, Event::Change { row });
        seen_base(&mut d, fixtures::BASE);
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        outputs(&mut d, Event::CatchUp);

        fixtures::step_change(&mut d);
        fixtures::answer_next(&mut d, Ok(Answer::Commit(fixtures::HEAD)));
        d.procedure_wakes.remove(&fixtures::CHANGE);
        fixtures::answer_next(&mut d, Ok(Answer::Commit([5; 32])));
        assert_eq!(d.procedure_wakes.get(&fixtures::CHANGE), Some(&true));
    }
}

fn held_landing(effect: temper_engine_domain_forge_change::EffectResult) -> (Domain, ChangeRow) {
    use temper_engine_domain_forge_change as change;
    let mut d = fixtures::adopted_domain();
    fixtures::settle_home_reads(&mut d, &env(), fixtures::BASE);
    standing::without_standing_gate(&mut d, 5);
    seen_base(&mut d, fixtures::BASE);
    let mut row = fixtures::opening_row();
    row.pull = Some(1);
    row.pending = None;
    row.effect = effect;
    if effect == change::EffectResult::Failed {
        row.effect_account = Some(EffectAccount { entry: fixtures::OPEN, words: b"merge failed".as_slice().into() });
    }
    row.change.ready_since = Some(Wall::EPOCH);
    row.change.state = change::State::Held {
        was: Box::new(change::State::Landing { head: fixtures::HEAD }),
        hold: change::Hold::new(change::Cause::Failed, Wall::EPOCH),
    };
    (d, row)
}

fn gather_open_landing(d: &mut Domain) -> Box<[Request]> {
    use skein_forge::api::{Answer, Op, Read};
    fixtures::step_change(d);
    for (branch, commit) in [(b"temper/51".as_slice(), fixtures::HEAD), (b"main".as_slice(), fixtures::BASE)] {
        let (call, op) = fixtures::next_call(d);
        assert_eq!(op, Op::Read(Read::Branch { branch: branch.into() }));
        fixtures::answer(d, call, Ok(Answer::Commit(commit)));
    }
    let (call, op) = fixtures::next_call(d);
    assert!(matches!(op, Op::Read(Read::Pull { number: 1, .. })));
    fixtures::answer(d, call, Ok(Answer::Pull(fixtures::open_pull())));
    fixtures::finish_open(d);
    fixtures::answer_next_without_method(d, Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }))
}

#[test]
fn releasing_a_failed_merge_retires_its_result_before_the_next_turn() {
    use temper_engine_domain_forge_change as change;
    let task = fixtures::CHANGE;
    let (mut d, row) = held_landing(change::EffectResult::Failed);
    outputs(&mut d, Event::Change { row });
    outputs(&mut d, Event::ReleaseChange { task, release: None });
    gather_open_landing(&mut d);
    let row = d.change(task).expect("released change");
    assert_eq!(row.effect, change::EffectResult::None);
    assert!(row.effect_account.is_none());
    assert_eq!(row.change.state, change::State::Queued { head: fixtures::HEAD, ready_since: Wall::EPOCH });
    assert!(row.pending.is_none());

    let proposed = gather_open_landing(&mut d);
    let mut merge = None;
    for request in &proposed {
        if let Request::ChangeDecision { decision, entry, .. } = request {
            assert_eq!(
                *decision,
                change::Decision::Effect(change::Effect::Merge { head: fixtures::HEAD, base: fixtures::BASE })
            );
            merge = *entry;
        }
    }
    let entry = merge.expect("fresh merge at the checked head");
    assert_ne!(entry, fixtures::OPEN);
    assert_eq!(d.change(task).expect("new merge").pending, Some(entry));
}

fn assert_release_keeps_unsettled_merge(d: &mut Domain, held: ChangeRow) {
    use temper_engine_domain_forge_change as change;
    let task = held.task;
    outputs(d, Event::Change { row: held.clone() });
    outputs(d, Event::ReleaseChange { task, release: None });
    let released = d.change(task).expect("released change");
    assert_eq!(released.change.state, held.change.state, "readback keeps the predecessor at release");
    assert_eq!(released.change.released, Some(change::Cause::Failed));

    gather_open_landing(d);
    let waiting = d.change(task).expect("readback change");
    assert_eq!(waiting.effect, held.effect);
    assert_eq!(waiting.effect_account, held.effect_account);
    assert_eq!(waiting.pending, held.pending);
    assert_eq!(waiting.change.state, held.change.state, "an open pull is not a settled merge");
    assert_eq!(waiting.change.released, Some(change::Cause::Failed));
}

#[test]
fn releasing_a_pending_merge_keeps_its_readback() {
    use temper_engine_domain_forge_change::EffectResult;
    let (mut d, mut row) = held_landing(EffectResult::Pending);
    row.pending = Some(fixtures::OPEN);
    assert_release_keeps_unsettled_merge(&mut d, row);
}

#[test]
fn releasing_an_uncertain_merge_keeps_its_readback() {
    use crate::writes::{Operation, WriteState};
    use temper_engine_domain_forge_change::EffectResult;
    // A lost outcome can outlive the outbox entry as an uncertain write.
    let (mut d, row) = held_landing(EffectResult::Failed);
    let name = run_branch(b"51");
    let operation = Operation::Merge { pull: 1, head: fixtures::HEAD };
    let sender = Sender::Entry { task: row.task, entry: fixtures::OPEN };
    let order = d.admit(&name, operation, sender, &mut Queue::uncapped()).expect("merge intent");
    d.writes.get_mut(&name).expect("write record").entries.last_mut().expect("merge").state = WriteState::Uncertain;

    assert_release_keeps_unsettled_merge(&mut d, row);
    assert_eq!(d.write_entry(&name, order).expect("retained merge").state, WriteState::Uncertain);
}

/// Withdrawal retires the client's pending write before its answer can hold the landed change.
#[test]
fn a_containment_landing_withdraws_its_pending_merge() {
    use skein_forge::api::{Answer, CommitMessage, Write};
    use temper_engine_domain_forge_change as change;
    let (mut d, mut entry) = updating_entry(false);
    entry.effect.write = Write::Merge { number: 1, head: fixtures::HEAD, how: skein_forge::api::MergeHow::Style };
    entry.effect.condition = skein_forge_client::Condition::Merge { base: b"main".as_slice().into() };
    entry.attempt = None;
    d.entries.get_mut(&entry.number).expect("pending entry").entry = entry.clone();
    let row = d.changes.get_mut(&fixtures::CHANGE).expect("change");
    row.change.state = change::State::Landing { head: fixtures::HEAD };
    row.change.owns_turn = true;
    seen_base(&mut d, fixtures::BASE);
    fixtures::step_change(&mut d);
    for answer in [
        Answer::Commit(fixtures::HEAD),
        Answer::Commit(fixtures::BASE),
        Answer::Pull(fixtures::open_pull()),
        fixtures::checks(skein_forge::api::Check::Passed),
        Answer::Commits {
            commits: Box::new([CommitMessage {
                time: 0,
                id: fixtures::BASE,
                parents: Box::new([fixtures::HEAD]),
                message: Box::new([]),
            }]),
            more: false,
        },
        Answer::Commits { commits: Box::new([]), more: false },
    ] {
        fixtures::answer_next(&mut d, Ok(answer));
    }
    let decided = fixtures::answer_next(&mut d, Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }));
    let landed = d.change(fixtures::CHANGE).expect("landed change").clone();
    assert_eq!(landed.change.state, change::State::Landed { merge: fixtures::BASE, since: env().wall });
    assert_eq!(landed.pending, None);
    assert!(!d.entries.contains_key(&entry.number), "the unsent entry was withdrawn");
    let mut withdrawn = false;
    for request in &decided {
        if let Request::Outcome { entry: number, outcome: skein_forge_client::Outcome::Withdrawn, .. } = request {
            withdrawn |= *number == entry.number;
        }
    }
    assert!(withdrawn, "the pending entry was answered withdrawn");
    assert!(settled_change(&mut d, skein_forge_client::Outcome::Failed(skein_forge::api::Error::Timeout)).is_empty());
    assert_eq!(d.change(fixtures::CHANGE), Some(&landed));
}

/// Even a retained pending identity cannot apply a late outcome to a landed change.
#[test]
fn a_late_merge_outcome_changes_nothing_after_landing() {
    use skein_forge_client::{Made, Outcome};
    use temper_engine_domain_forge_change::State;
    for outcome in [
        Outcome::Failed(skein_forge::api::Error::Timeout),
        Outcome::Held,
        Outcome::Withdrawn,
        Outcome::Made { made: Made::Merged(fixtures::HEAD), found: true },
    ] {
        let (mut d, _) = updating_entry(false);
        let row = d.changes.get_mut(&fixtures::CHANGE).expect("change");
        row.change.state = State::Landed { merge: fixtures::BASE, since: env().wall };
        let landed = row.clone();
        assert!(settled_change(&mut d, outcome).is_empty());
        assert_eq!(d.change(fixtures::CHANGE), Some(&landed));
    }
}

#[test]
fn a_released_rerun_reads_again_instead_of_reusing_its_failed_answer() {
    use temper_engine_domain_forge_change as change;
    for was in [
        change::State::Checking { head: fixtures::HEAD },
        change::State::Gating { head: fixtures::HEAD, asked: Box::new([9]) },
        change::State::CancellingGates { head: fixtures::HEAD },
    ] {
        let mut d = fixtures::connected_domain();
        outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        outputs(&mut d, Event::CatchUp);

        let mut row = fixtures::opening_row();
        row.pending = None;
        row.effect = change::EffectResult::Failed;
        row.change.state = change::State::Held {
            was: Box::new(was.clone()),
            hold: change::Hold::new(change::Cause::Failed, Wall::EPOCH),
        };
        outputs(&mut d, Event::Change { row });
        outputs(&mut d, Event::ReleaseChange { task: fixtures::CHANGE, release: None });
        let row = d.change(fixtures::CHANGE).expect("released change");
        assert_eq!(row.change.state, was);
        assert_eq!(row.effect, change::EffectResult::None);
        fixtures::step_change(&mut d);
        assert_eq!(
            fixtures::next_call(&mut d).1,
            skein_forge::api::Op::Read(skein_forge::api::Read::Branch { branch: b"temper/51".as_slice().into() })
        );
    }
}

#[test]
fn a_met_dependency_wakes_an_idle_gating_change() {
    use temper_engine_domain_forge_change as change;
    let mut d = delegate_waiting(
        change::State::Gating { head: fixtures::HEAD, asked: Box::new([]) },
        change::Delegate::Produce,
    );
    let row = d.changes.get_mut(&fixtures::CHANGE).expect("gating change");
    row.delegate = None;
    row.delegate_status = change::Status::Passed;
    row.change.way = change::Way::Turn;
    let out = outputs(&mut d, Event::DependenciesMet { task: fixtures::CHANGE });
    assert!(
        out.contains(&Request::WakeProcedure { task: fixtures::CHANGE }),
        "last dependency must refresh readiness before forming: {out:?}"
    );
}

fn restarted_producing() -> Domain {
    use temper_engine_domain_forge_change as change;
    let mut d = fixtures::connected_domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);

    let mut row = fixtures::opening_row();
    row.pending = None;
    row.effect = change::EffectResult::None;
    row.change.state = change::State::Producing { requested: true };
    row.change.since = Wall::EPOCH;
    outputs(&mut d, Event::Change { row });
    fixtures::step_change(&mut d);
    for _ in 0_u32..3 {
        fixtures::missing_pull_reads(&mut d);
        outputs(
            &mut d,
            Event::Hint {
                hint: skein_forge::api::Hint {
                    repository: REPO,
                    change: skein_forge::api::Change::Branch(b"temper/51".as_slice().into()),
                    key: None,
                },
            },
        );
        // The root's activation after branch news replaces this gather's input.
        fixtures::step_change(&mut d);
        assert!(fixtures::finish_missing(&mut d).is_empty(), "the woken gather restarts, not decides");
    }
    d
}

#[test]
fn a_gather_restarted_by_news_still_spends_its_steps_stall() {
    use temper_engine_domain_forge_change as change;
    let mut d = restarted_producing();
    let mut env = env();
    let until = Wall::from_nanos(env.wall.as_nanos().saturating_add(env.limits.change_policy.stall.as_nanos()));
    let halfway = Duration::from_nanos(env.limits.change_policy.stall.as_nanos() / 2);
    env.now = env.now.saturating_add(halfway);
    env.wall = Wall::from_nanos(env.wall.as_nanos().saturating_add(halfway.as_nanos()));
    let mut out = Queue::uncapped();
    step(&mut d, &env, fixtures::change_step(), &mut out);
    assert_eq!(d.next_wall_deadline(), Some(until), "a later wake keeps the original deadline");
    env.wall = Wall::from_nanos(until.as_nanos().saturating_add(1));
    fire(&mut d, &env, &mut out);
    let mut held = false;
    for request in &out {
        if let Request::ChangeDecision { task, decision, .. } = request
            && *task == fixtures::CHANGE
            && *decision == change::Decision::Hold(change::Cause::Stalled)
        {
            held = true;
        }
    }
    assert!(held, "restarting is not progress: {out:?}");
    assert!(matches!(
        d.change(fixtures::CHANGE).unwrap().change.state,
        change::State::Held { hold: change::Hold { cause: change::Cause::Stalled, .. }, .. }
    ));
}

#[test]
fn a_gather_that_finishes_after_news_decides_before_its_stall() {
    let mut d = restarted_producing();
    fixtures::missing_pull_reads(&mut d);
    let finished = fixtures::finish_missing(&mut d);
    assert!(built_entry(&finished, fixtures::OPEN + 1), "the fresh gather decides: {finished:?}");
}

#[test]
fn a_release_supersedes_an_outstanding_gather_and_ignores_its_late_answer() {
    use skein_forge::api::{Answer, Op, Read};
    use temper_engine_domain_forge_change as change;
    let mut d = restarted_producing();
    let (old, _) = fixtures::next_call(&mut d);
    let row = d.changes.get_mut(&fixtures::CHANGE).expect("producing");
    row.change.state = change::State::Held {
        was: Box::new(row.change.state.clone()),
        hold: change::Hold::new(change::Cause::Stalled, Wall::EPOCH),
    };
    outputs(&mut d, waiting_step(false, true));
    let (fresh, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(Read::Branch { branch: b"temper/51".as_slice().into() }));
    assert_ne!(fresh, old);
    assert!(fixtures::answer(&mut d, old, Ok(Answer::Commit([9; 32]))).is_empty());
    fixtures::answer(&mut d, fresh, Ok(Answer::Commit(fixtures::HEAD)));
    fixtures::answer_next(&mut d, Ok(Answer::Commit(fixtures::BASE)));
    fixtures::answer_next(&mut d, Err(skein_forge::api::Error::Missing));
    let finished = fixtures::finish_missing(&mut d);
    assert!(built_entry(&finished, fixtures::OPEN + 1), "fresh reads decide: {finished:?}");
}

#[test]
fn a_release_reads_back_an_uncertain_update_before_adopting_its_head() {
    use crate::writes::{Operation, WriteState};
    use skein_forge::api::{Answer, Op, Read};
    use temper_engine_domain_forge_change::{Cause, GateFailure, Hold, State};

    let task = fixtures::CHANGE;
    let mut d = restarted_producing();
    let (old, _) = fixtures::next_call(&mut d);
    let name = run_branch(b"51");
    let mut writes = Queue::uncapped();
    let head = fixtures::HEAD;
    let newer = [41; 32];
    let sender = Sender::Entry { task, entry: fixtures::OPEN };
    d.admit(&name, Operation::Create { after: head }, sender, &mut writes).expect("first head");
    assert!(matches!(
        d.observe(&name, Some(head), Actor::Unknown, env().wall, &mut writes),
        Seen::Current | Seen::Explained { .. }
    ));
    let update = Operation::Update { pull: 1, before: head, base: fixtures::BASE, after: None };
    let order = d.admit(&name, update, sender, &mut writes).expect("update intent");
    let record = d.writes.get_mut(&name).unwrap();
    let written = record.entries.last_mut().expect("admitted write");
    assert_eq!(written.order, order);
    written.state = WriteState::Uncertain;
    let row = d.changes.get_mut(&task).unwrap();
    row.change.state = State::Held {
        was: Box::new(State::Gating { head, asked: Box::new([1]) }),
        hold: Hold::new(Cause::BranchMoved, env().wall),
    };
    row.change.gate_failures = Box::new([GateFailure { number: 1, count: 2 }]);
    row.change.repairs = 5;
    outputs(&mut d, waiting_step(false, true));
    let (fresh, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(Read::Branch { branch: b"temper/51".as_slice().into() }));
    assert_ne!(fresh, old);
    fixtures::answer(&mut d, old, Ok(Answer::Commit(head)));
    let out = fixtures::answer(&mut d, fresh, Ok(Answer::Commit(newer)));
    assert!(!opens_pull(&out));
    let row = d.change(task).unwrap();
    assert!(matches!(row.change.state, State::Held { .. }));
    assert_eq!(row.change.last_head, Some(head));
    assert_eq!(row.change.gate_failures.as_ref(), &[GateFailure { number: 1, count: 2 }]);
    assert!(d.inspection_write_readback(&name, order), "the changed head owes ancestry before re-entry");

    for after in [head, fixtures::BASE] {
        let (call, op) = fixtures::next_call(&mut d);
        assert_eq!(op, Op::Read(Read::Commits { before: newer, after, page: 1 }));
        fixtures::answer(&mut d, call, Ok(Answer::Commits { commits: Box::new([]), more: false }));
    }
    let written = d.write_entry(&name, order).unwrap();
    assert_eq!(written.state, WriteState::Confirmed);
    assert_eq!(
        written.operation,
        Operation::Update { pull: 1, before: head, base: fixtures::BASE, after: Some(newer) }
    );
}

#[test]
fn an_ended_writers_slot_stops_waiting_after_its_branch_is_read() {
    use temper_engine_domain_forge_change as change;
    let mut d = delegate_waiting(change::State::Producing { requested: true }, change::Delegate::Produce);
    outputs(
        &mut d,
        Event::ProducedTitle {
            task: fixtures::CHANGE,
            child: 52,
            title: b"Pushed".as_slice().into(),
            report: b"Done".as_slice().into(),
        },
    );
    producer_terminal(&mut d, false);
    outputs(
        &mut d,
        Event::Restore {
            record: Stored::Hold(Hold {
                name: Name {
                    forge: REPO.forge,
                    repository: REPO.repository,
                    what: What::Branch(Box::new([b"temper".as_slice().into(), b"51".as_slice().into()])),
                },
                task: fixtures::CHANGE,
                writer: Some(Writer::Run { task: 52, attempt: 1 }),
                beside: None,
                caught_up: None,
                start_head: None,
                dot_goal: DotGoal::Unrecorded,
                design_writers: Box::new([]),
                drift: None,
            }),
        },
    );
    outputs(&mut d, waiting_step(false, false));
    fixtures::missing_pull_reads(&mut d);
    let finished = fixtures::finish_missing(&mut d);
    assert!(built_entry(&finished, fixtures::OPEN + 1), "an ended writer cannot hide its pushed head: {finished:?}");
}

#[test]
fn only_a_live_askers_question_exempts_a_title_wait() {
    use temper_engine_domain_forge_change as change;
    for live in [false, true] {
        let mut d = delegate_waiting(change::State::Producing { requested: true }, change::Delegate::Produce);
        d.changes.get_mut(&fixtures::CHANGE).expect("change").questions.open = Box::new([change::Open {
            asker: 52,
            number: 1,
            line: b"Question".as_slice().into(),
            words: b"Question".as_slice().into(),
            person: None,
            stands: change::Stands::Asked,
        }]);
        outputs(&mut d, waiting_step(live, false));
        fixtures::missing_pull_reads(&mut d);
        let finished = fixtures::finish_missing(&mut d);
        let expected =
            if live { change::Decision::Wait { until: None } } else { change::Decision::Hold(change::Cause::Stalled) };
        assert!(
            finished.contains(&Request::ChangeDecision {
                task: fixtures::CHANGE,
                decision: expected,
                entry: None,
                evidence: None,
                close_at: None,
                close_refusal: None,
            }),
            "live={live}: {finished:?}"
        );
    }
}

#[test]
fn an_unanswered_gather_keeps_live_agent_and_dependency_exemptions() {
    use temper_engine_domain_forge_change as change;
    for dependency in [false, true] {
        let mut d = delegate_waiting(change::State::Producing { requested: true }, change::Delegate::Produce);
        let since = d.change(fixtures::CHANGE).unwrap().change.since;
        outputs(&mut d, if dependency { dependency_step() } else { waiting_step(true, false) });
        let mut clock = env();
        clock.wall = Wall::from_nanos(
            clock.wall.as_nanos().saturating_add(clock.limits.change_policy.stall.as_nanos()).saturating_add(1),
        );
        let mut out = Queue::uncapped();
        fire(&mut d, &clock, &mut out);
        assert!(
            !matches!(d.change(fixtures::CHANGE).unwrap().change.state, change::State::Held { .. }),
            "exemption={dependency}: {out:?}"
        );
        assert_eq!(
            d.change(fixtures::CHANGE).unwrap().change.since,
            since,
            "the gather cannot move the policy's clock"
        );
    }
}

#[test]
fn capacity_retries_keep_the_offered_gather_without_parking_its_procedure() {
    use crate::domain::read_session::client_refusals;
    use temper_engine_domain_forge_change as change;
    let mut d = delegate_waiting(change::State::Producing { requested: true }, change::Delegate::Produce);
    for owner in 0_u64..u64::from(CLIENT.pending) {
        outputs(
            &mut d,
            Event::Client(skein_forge_client::Event::Read {
                owner: Token::new(8000_u64.saturating_add(owner)),
                repository: REPO,
                read: skein_forge::api::Read::Settings,
            }),
        );
    }
    assert_eq!(client_refusals(&mut d), 0);
    let first = outputs(&mut d, waiting_step(false, false));
    for request in &first {
        assert!(
            !matches!(request, Request::ChangeDecision { decision: change::Decision::Wait { .. }, .. }),
            "a live gather cannot park: {first:?}"
        );
    }
    assert_eq!(client_refusals(&mut d), 1);
    let mut clock = env();
    for _ in 0_u32..3 {
        let retried = fixtures::advance(&mut d, &mut clock, Duration::from_secs(1));
        assert_eq!(client_refusals(&mut d), 1, "the client is asked again");
        for request in &retried {
            assert!(
                !matches!(request, Request::ChangeDecision { decision: change::Decision::Wait { .. }, .. }),
                "a retry retains the offered step: {retried:?}"
            );
        }
        assert_eq!(d.steps.len(), 1);
    }
}

// Leave the pull read refused after the branch and base have answered.
fn pull_refused_for_capacity() -> Domain {
    use crate::domain::read_session::client_refusals;
    use skein_forge::api::{Answer, Op, Read};
    use temper_engine_domain_forge_change as change;
    let mut d = delegate_waiting(
        change::State::Ready { head: fixtures::HEAD, ready_since: env().wall },
        change::Delegate::Produce,
    );
    let row = d.changes.get_mut(&fixtures::CHANGE).expect("ready change");
    row.change.way = change::Way::Turn;
    row.change.ready_since = Some(env().wall);
    row.pull = Some(1);
    row.delegate = None;
    row.title = b"Small fix".as_slice().into();
    outputs(&mut d, fixtures::change_step());
    let (branch, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(Read::Branch { branch: b"temper/51".as_slice().into() }));
    fixtures::answer(&mut d, branch, Ok(Answer::Commit(fixtures::HEAD)));
    let (base, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(Read::Branch { branch: b"main".as_slice().into() }));
    for owner in 1_u64..u64::from(CLIENT.pending) {
        outputs(
            &mut d,
            Event::Client(skein_forge_client::Event::Read {
                owner: Token::new(8000_u64.saturating_add(owner)),
                repository: REPO,
                read: Read::Settings,
            }),
        );
    }
    assert_eq!(client_refusals(&mut d), 0);
    fixtures::answer(&mut d, base, Ok(Answer::Commit(fixtures::BASE)));
    assert_eq!(client_refusals(&mut d), 1, "the later pull read was refused");
    for _ in 1..CLIENT.pending {
        let (filler, op) = fixtures::next_call(&mut d);
        assert_eq!(op, Op::Read(Read::Settings));
        fixtures::answer(&mut d, filler, Ok(Answer::Settings(adopted().settings)));
    }
    d
}

#[test]
fn a_capacity_refusal_retries_only_the_unanswered_read_and_keeps_the_gather() {
    use skein_forge::api::{Answer, Op, Read};
    use temper_engine_domain_forge_change as change;
    let mut d = pull_refused_for_capacity();
    let mut clock = fixtures::gather_clock();
    assert!(fixtures::advance(&mut d, &mut clock, Duration::from_millis(999)).is_empty());
    fixtures::advance(&mut d, &mut clock, Duration::from_millis(1));
    let (pull, op) = fixtures::next_at(&mut d, &clock);
    assert_eq!(op, Op::Read(Read::Pull { number: 1, ci: true }), "retry the refused pull, not the branch");
    let mut decisions = skein_lib::List::uncapped();
    let answered = fixtures::answer_ordinary_at(&mut d, &clock, pull, Ok(Answer::Pull(fixtures::open_pull())));
    for request in &answered {
        if let Request::ChangeDecision { decision, .. } = request {
            decisions.push(decision.clone()).expect("uncapped decisions");
        }
    }
    for _ in 0_u32..8 {
        if d.steps.is_empty() {
            break;
        }
        let (call, op) = fixtures::next_at(&mut d, &clock);
        let answer = match op {
            Op::Read(Read::Checks { .. }) => fixtures::checks(skein_forge::api::Check::Passed),
            Op::Read(Read::Commits { .. }) => Answer::Commits { commits: Box::new([]), more: false },
            Op::Read(Read::Reviews { .. }) => Answer::Reviews { reviews: Box::new([]), more: false, cut: false },
            Op::Read(Read::Compare { before, after }) => {
                Answer::Compare { base: None, before, after, ahead: 1, behind: 0, changed: 0, files: Box::new([]) }
            }
            Op::Read(_) | Op::Write(_) => panic!("the gather keeps its first reads: {op:?}"),
        };
        for request in &fixtures::answer_ordinary_at(&mut d, &clock, call, Ok(answer)) {
            if let Request::ChangeDecision { decision, .. } = request {
                decisions.push(decision.clone()).expect("uncapped decisions");
            }
        }
    }
    assert!(d.steps.is_empty(), "one gather ends");
    assert_eq!(decisions.as_slice(), [change::Decision::Wait { until: None }], "one decision from one branch read");
    assert!(matches!(d.change(fixtures::CHANGE).expect("ready change").change.state, change::State::Ready { .. }));
}

#[test]
fn invalidation_during_a_capacity_retry_restarts_from_the_branch() {
    use skein_forge::api::{Hint, Op, Read};
    let mut d = pull_refused_for_capacity();
    outputs(
        &mut d,
        Event::Hint {
            hint: Hint {
                repository: REPO,
                change: skein_forge::api::Change::Branch(b"temper/51".as_slice().into()),
                key: None,
            },
        },
    );
    // The root offers the activation caused by that hint while the gather waits.
    fixtures::step_change(&mut d);
    let mut clock = env();
    fixtures::advance(&mut d, &mut clock, Duration::from_secs(1));
    let (_, op) = fixtures::next_at(&mut d, &clock);
    assert_eq!(
        op,
        Op::Read(Read::Branch { branch: b"temper/51".as_slice().into() }),
        "invalidation discards the gather"
    );
}

#[test]
fn capacity_retries_spend_the_gathers_original_stall_deadline() {
    use crate::domain::read_session::client_refusals;
    use temper_engine_domain_forge_change as change;
    let mut d = pull_refused_for_capacity();
    for owner in 0_u64..u64::from(CLIENT.pending) {
        outputs(
            &mut d,
            Event::Client(skein_forge_client::Event::Read {
                owner: Token::new(9000_u64.saturating_add(owner)),
                repository: REPO,
                read: skein_forge::api::Read::Settings,
            }),
        );
    }
    let until = d.next_wall_deadline().expect("gather stall");
    let mut clock = env();
    for _ in 0_u32..3 {
        fixtures::advance(&mut d, &mut clock, Duration::from_secs(1));
        assert_eq!(client_refusals(&mut d), 1);
        assert_eq!(d.next_wall_deadline(), Some(until), "a refusal is not progress");
    }
    let stalled = fixtures::advance(&mut d, &mut clock, LIMITS.change_policy.stall);
    assert!(
        matches!(
            d.change(fixtures::CHANGE).expect("stalled change").change.state,
            change::State::Held { hold: change::Hold { cause: change::Cause::Stalled, .. }, .. }
        ),
        "the original deadline bounds retries: {stalled:?}"
    );
    assert!(d.steps.is_empty());
}

#[test]
fn a_producer_keeps_the_finish_check_and_base_of_its_admitted_head() {
    use temper_engine_domain_forge_change as c;
    for (finish_hook, finish) in [(true, FinishCheck::Passed), (false, FinishCheck::NoHook)] {
        let mut d = delegate_waiting(c::State::Producing { requested: true }, c::Delegate::Produce);
        let name = run_branch(b"51");
        let child = 52;
        let attempt = 1;
        outputs(&mut d, Event::Hold { entry: 0, task: fixtures::CHANGE, resource: name.clone(), from: None });
        outputs(
            &mut d,
            Event::Claim {
                task: child,
                attempt,
                writes: Box::new([name.clone()]),
                designs: Box::new([]),
                holders: Box::new([fixtures::CHANGE]),
            },
        );
        let head = [9; 32];
        let merge_base = [8; 32];
        d.admit_worker_push(
            &env(),
            &name,
            Some(fixtures::HEAD),
            head,
            Sender::Attempt { task: child, attempt },
            CopyPush::default(),
            Some(writes::DeliveryFacts { merge_base, finish_hook }),
            &mut Queue::uncapped(),
        )
        .expect("admitted proposed head");
        assert_eq!(d.change(fixtures::CHANGE).unwrap().checks, None, "admission alone has not delivered");
        let requests =
            outputs(&mut d, Event::Answered { task: child, attempt, pushed: Box::new([(name, head, true)]) });
        let expected = Some(HeadChecks { head, finish, base: Some(merge_base) });
        let row = d.change(fixtures::CHANGE).unwrap();
        assert_eq!(row.change.last_head, Some(head));
        assert_eq!(row.checks, expected);
        let mut saved = false;
        for request in &requests {
            if let Request::Save { record: Stored::ChangeHot(hot), .. } = request {
                saved |= hot.checks == expected;
            }
        }
        assert!(saved, "the decision saves the new evidence");
    }
}

#[test]
fn a_repair_claiming_during_a_change_read_keeps_its_own_delivery() {
    use skein_forge::api::{Answer, Op, Read};
    use temper_engine_domain_forge_change as c;
    let state = c::State::Repairing { requested: true, why: c::Repair::Ci };
    let mut d = delegate_waiting(state.clone(), c::Delegate::Repair(c::Repair::Ci));
    let mut row = d.change(fixtures::CHANGE).expect("repairing change").clone();
    row.title = b"Small fix".as_slice().into();
    row.pull = Some(1);
    row.delegate_status = c::Status::Unknown;
    outputs(&mut d, Event::Change { row });
    let name = Name {
        forge: REPO.forge,
        repository: REPO.repository,
        what: What::Branch(Box::new([b"temper".as_slice().into(), b"51".as_slice().into()])),
    };
    outputs(&mut d, Event::Hold { entry: 0, task: fixtures::CHANGE, resource: name.clone(), from: None });
    outputs(&mut d, waiting_step(true, false));
    // The branch read predates the repair's run and its push.
    let (call, _) = fixtures::next_call(&mut d);
    outputs(
        &mut d,
        Event::Claim {
            task: 52,
            attempt: 1,
            writes: Box::new([name.clone()]),
            designs: Box::new([]),
            holders: Box::new([fixtures::CHANGE]),
        },
    );
    let pushed = [9; 32];
    outputs(
        &mut d,
        Event::Restore {
            record: Stored::BranchHead(BranchHead { name: name.clone(), commit: fixtures::HEAD, owned: true }),
        },
    );
    fixtures::admit_push(&mut d, &name, 52, 1, Some(fixtures::HEAD), pushed);
    outputs(&mut d, Event::Answered { task: 52, attempt: 1, pushed: Box::new([(name, pushed, true)]) });
    fixtures::answer(&mut d, call, Ok(Answer::Commit(fixtures::HEAD)));
    for _ in 0_u32..16 {
        if d.steps.is_empty() {
            break;
        }
        let (call, op) = fixtures::next_call(&mut d);
        let answer = match op {
            Op::Read(Read::Branch { .. }) => Answer::Commit(fixtures::BASE),
            Op::Read(Read::Pull { .. } | Read::PullFor { .. }) => Answer::Pull(fixtures::open_pull()),
            Op::Read(Read::Checks { .. }) => fixtures::checks(skein_forge::api::Check::Passed),
            Op::Read(Read::Commits { .. }) => Answer::Commits { commits: Box::new([]), more: false },
            Op::Read(Read::Compare { before, after }) => {
                Answer::Compare { base: None, before, after, ahead: 0, behind: 1, files: Box::new([]), changed: 0 }
            }
            Op::Read(Read::Reviews { .. }) => Answer::Reviews { reviews: Box::new([]), more: false, cut: false },
            Op::Read(_) | Op::Write(_) => panic!("change read: {op:?}"),
        };
        fixtures::answer(&mut d, call, Ok(answer));
    }
    assert!(d.steps.is_empty(), "the old read completed");
    let row = d.change(fixtures::CHANGE).expect("repairing change");
    assert_eq!(row.change.state, state, "an old read cannot cancel the repair's own delivery");
    assert_eq!(row.change.last_head, Some(pushed));
}

fn drain_parts(out: &mut Queue<Request>) -> (usize, usize) {
    let mut requests = skein_lib::List::uncapped();
    while let Some(request) = out.pop() {
        requests.push(request).expect("uncapped requests");
    }
    saved_parts(requests.as_slice())
}
fn saved_parts(requests: &[Request]) -> (usize, usize) {
    let mut cold = 0_usize;
    let mut hot = 0_usize;
    for request in requests {
        if let Request::Save { record: Stored::ChangeCold(_), .. } = request {
            cold = cold.checked_add(1).unwrap();
        }
        if let Request::Save { record: Stored::ChangeHot(_), .. } = request {
            hot = hot.checked_add(1).unwrap();
        }
        assert!(!matches!(request, Request::Save { record: Stored::Change(_), .. }));
    }
    (cold, hot)
}

#[test]
fn change_saves_put_hot_alone_until_a_cold_field_changes() {
    let mut d = fixtures::connected_domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);

    let mut row = fixtures::opening_row();
    row.task = 12;
    row.change.task = 12;
    row.body = Box::new([b'b'; 6144]);
    row.delegate = Some((13, temper_engine_domain_forge_change::Delegate::Produce));
    row.title = Box::new([]);
    assert_eq!(saved_parts(&outputs(&mut d, Event::Change { row })), (1, 2));
    let mut out = Queue::uncapped();
    d.priority(&env(), 12, -3, &mut out);
    assert_eq!(drain_parts(&mut out), (0, 1));
    let mut row = d.change(12).unwrap().clone();
    row.result.checked(fixtures::HEAD, &[], LIMITS.client.answer_bytes);
    domain::save_change_parts(&mut d, &mut out, row.clone());
    assert_eq!(drain_parts(&mut out), (0, 1));
    // Queue panels and policy steps use the same last-put cold comparison.
    domain::save_change(&mut d, &mut out, row);
    assert_eq!(drain_parts(&mut out), (0, 1));
    let produced = outputs(
        &mut d,
        Event::ProducedTitle {
            task: 12,
            child: 13,
            title: b"title".as_slice().into(),
            report: b"report".as_slice().into(),
        },
    );
    assert_eq!(saved_parts(&produced), (1, 1));
    let mut observed = fixtures::opening_row();
    observed.task = 12;
    observed.change.task = 12;
    observed.body = Box::new([b'b'; 6144]);
    let (mut reading, _) = fixtures::opening_with(observed);
    let mut event = fixtures::change_step();
    if let Event::StepChange { task, .. } = &mut event {
        *task = 12;
    }
    let starting = outputs(&mut reading, event);
    assert_eq!(saved_parts(&starting).0, 0);
    fixtures::missing_pull_reads(&mut reading);
    let ci = fixtures::answer_next(&mut reading, Ok(fixtures::checks(skein_forge::api::Check::Pending)));
    assert_eq!(saved_parts(&ci), (0, 1));
    fixtures::answer_next(&mut reading, Ok(fixtures::checks(skein_forge::api::Check::Passed)));
    let policy = fixtures::answer_next(
        &mut reading,
        Ok(skein_forge::api::Answer::Commits { commits: Box::new([]), more: false }),
    );
    assert_eq!(saved_parts(&policy).0, 0);
    assert!(saved_parts(&policy).1 > 0);
    let amended = outputs(
        &mut d,
        Event::FollowChangeAmended {
            task: 12,
            follows: ChangeFollows { follow: 1, commits: Box::new([fixtures::HEAD]) },
            words: b"amended\nbody".as_slice().into(),
        },
    );
    assert_eq!(saved_parts(&amended), (1, 1));
    let mut out = Queue::uncapped();
    let row = d.change(12).unwrap().clone();
    domain::save_change_parts(&mut d, &mut out, row);
    assert_eq!(drain_parts(&mut out), (0, 1));
}

#[test]
fn a_changes_raised_lines_survive_restoring_its_saved_parts() {
    let mut before = domain();
    let row = fixtures::opening_row();
    let task = row.task;
    let cold = row.clone().split().0;
    outputs(&mut before, Event::Restore { record: Stored::Change(Box::new(row)) });
    let saved = outputs(
        &mut before,
        Event::ProducedRaised { task, lines: b"heard before restart".as_slice().into(), bound: 128 },
    );
    let mut hot = None;
    for request in saved {
        if let Request::Save { record: part @ Stored::ChangeHot(_), .. } = request {
            hot = Some(part);
        }
    }
    let hot = hot.expect("the producing result saved the hot part");
    let mut after = domain();
    for record in [Stored::ChangeCold(Box::new(cold)), hot] {
        outputs(&mut after, Event::Restore { record });
    }
    after.fit_restored(&LIMITS).unwrap();
    assert_eq!(after.change(task).unwrap().raised.result(128).as_ref(), b"heard before restart");
}

#[test]
fn change_parts_restore_in_either_order_without_saves_and_orphans_name_the_present_part() {
    for cold_first in [true, false] {
        let mut row = fixtures::opening_row();
        row.checks = Some(HeadChecks {
            head: row.change.last_head.expect("opening head"),
            finish: FinishCheck::Passed,
            base: Some(fixtures::BASE),
        });
        let (cold, hot) = row.clone().split();
        let parts = [Stored::ChangeCold(Box::new(cold)), Stored::ChangeHot(Box::new(hot))];
        let mut d = domain();
        for part in if cold_first { parts.clone() } else { [parts[1].clone(), parts[0].clone()] } {
            assert!(outputs(&mut d, Event::Restore { record: part }).is_empty());
        }
        assert_eq!(d.unjoined_change(), None);
        assert!(d.change(row.task).is_none());
        d.fit_restored(&LIMITS).unwrap();
        assert_eq!(d.change(row.task), Some(&row));
        assert_eq!(d.unjoined_change(), None);
        for part in parts {
            let mut d = domain();
            let key = stored_key(&part);
            assert!(outputs(&mut d, Event::Restore { record: part }).is_empty());
            assert_eq!(d.unjoined_change(), Some(key));
            assert!(
                outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic }).is_empty()
            );
            assert!(d.change(row.task).is_none());
        }
    }
}

#[test]
fn failed_delegates_retain_their_task_ending_and_recovery_without_a_live_slot() {
    use temper_engine_domain_forge_change as c;
    let judging = c::State::Judging {
        head: fixtures::HEAD,
        ready_since: Wall::EPOCH,
        asked: Box::new([1]),
        target: c::Judgement {
            rule_paths: None,
            landing: 60,
            round: 1,
            pull: 2,
            branch: b"candidate".as_slice().into(),
            base: b"main".as_slice().into(),
            prefix: fixtures::HEAD,
        },
    };
    let fresh_review = ". Release to request a fresh review of this commit.";
    for (state, kind, prefix, recovery) in [
        (
            c::State::Repairing { requested: true, why: c::Repair::Gate(1) },
            c::Delegate::Repair(c::Repair::Gate(1)),
            "its repair, task 52, failed for good: ",
            "; resolve this failure, then release this change to ask for a fresh repair; or cancel it",
        ),
        (
            c::State::Resolving { requested: true, base: fixtures::BASE },
            c::Delegate::Resolve { base: fixtures::BASE },
            "its resolution, task 52, failed for good: ",
            "; resolve this failure, then release this change to read the branch and base afresh; or cancel it",
        ),
        (
            c::State::Resolving { requested: true, base: fixtures::BASE },
            c::Delegate::Merge { base: fixtures::BASE, from: Some(fixtures::HEAD) },
            "its merge job, task 52, failed for good: ",
            "; resolve this failure, then release this change to read the branch and base afresh; or cancel it",
        ),
        (
            c::State::Gating { head: fixtures::HEAD, asked: Box::new([1]) },
            c::Delegate::Gate { number: 1, head: fixtures::HEAD },
            "No verdict was recorded after 1 attempt. The last review task 52 reported ",
            fresh_review,
        ),
        (
            judging,
            c::Delegate::Gate { number: 1, head: fixtures::HEAD },
            "No verdict was recorded after 1 attempt. The last judgement task 52 reported ",
            fresh_review,
        ),
    ] {
        for reason in [b"the delegate cannot finish".as_slice(), b"".as_slice(), &[b'x'; 8192]] {
            let mut d = delegate_waiting(state.clone(), kind.clone());
            outputs(
                &mut d,
                Event::DelegateResult {
                    ended_at: None,
                    task: fixtures::CHANGE,
                    child: 52,
                    status: c::Status::Failed,
                    review_verdict: false,
                    no_change: false,
                    flake: false,
                    no_test: false,
                    failed: true,
                    lost: false,
                    cancelled: false,
                    words: reason.into(),
                },
            );
            let row = d.change(fixtures::CHANGE).expect("change");
            let words = row.producer_failure.as_deref().expect("retained failed delegate");
            assert!(words.len() <= usize::try_from(jig_domain_tasks::HOLD_ACCOUNT_BYTES).unwrap());
            assert!(words.starts_with(prefix.as_bytes()), "{words:?} should start with {prefix:?}");
            assert!(words.ends_with(recovery.as_bytes()), "{words:?} should end with {recovery:?}");
            let expected =
                if reason.is_empty() { b"gave no account".as_slice() } else { &reason[..reason.len().min(24)] };
            assert!(skein_lib::bytes::find(words, expected).is_some());
            let saved = row.clone();
            let mut restored = fixtures::connected_domain();
            outputs(&mut restored, Event::Restore { record: Stored::Change(Box::new(saved)) });
            assert_eq!(restored.change(fixtures::CHANGE).unwrap().producer_failure.as_deref(), Some(words));
        }
    }
}

#[test]
fn an_update_refused_before_sending_reports_stale_not_a_lost_write() {
    use skein_forge::api::Error;
    use skein_forge_client::Outcome;
    use temper_engine_domain_forge_change::EffectResult;
    for preparing in [false, true] {
        for error in [Error::Stale, Error::BaseMoved { base: Some([6; 32]) }, Error::BaseMoved { base: None }] {
            let (mut d, mut entry) = updating_entry(preparing);
            entry.attempt = None;
            d.entries.get_mut(&entry.number).unwrap().entry = entry.clone();
            settled_change(&mut d, Outcome::Failed(error));
            assert_eq!(d.change(fixtures::CHANGE).unwrap().effect, EffectResult::Stale);
            assert_settled_account(&d, &entry, Outcome::Failed(error));
        }
    }
}

#[test]
fn a_stale_preparation_reads_the_new_base_beside_its_pin_and_replans() {
    use skein_forge::api::{Answer, CommitMessage, Op, Read};
    use temper_engine_domain_forge_change as change;
    const NEW: skein_forge::api::Commit = [6; 32];
    let (mut d, entry) = updating_entry(true);
    d.entries.get_mut(&entry.number).unwrap().entry.attempt = None;
    settled_change(&mut d, skein_forge_client::Outcome::Failed(skein_forge::api::Error::BaseMoved { base: Some(NEW) }));
    seen_base(&mut d, NEW);
    fixtures::step_change(&mut d);
    fixtures::answer_next(&mut d, Ok(Answer::Commit(fixtures::HEAD)));
    fixtures::answer_next(&mut d, Ok(Answer::Commit(NEW)));
    let mut pull = fixtures::open_pull();
    pull.base_commit = Some(NEW);
    fixtures::answer_next(&mut d, Ok(Answer::Pull(pull)));
    fixtures::answer_next(&mut d, Ok(fixtures::checks(skein_forge::api::Check::Passed)));
    let (call, op) = fixtures::next_call(&mut d);
    assert_eq!(op, Op::Read(Read::Commits { before: fixtures::HEAD, after: fixtures::BASE, page: 1 }));
    fixtures::answer(
        &mut d,
        call,
        Ok(Answer::Commits {
            commits: Box::new([CommitMessage {
                time: 0,
                id: fixtures::BASE,
                parents: Box::new([]),
                message: b"pin ahead".as_slice().into(),
            }]),
            more: false,
        }),
    );
    fixtures::answer_next(&mut d, Err(skein_forge::api::Error::TooLarge(skein_forge::api::Excess::unnamed())));
    let decided = fixtures::answer_next(&mut d, Ok(Answer::Reviews { reviews: Box::new([]), more: false, cut: false }));
    let mut replanned = false;
    for request in &decided {
        if let Request::ChangeDecision {
            decision: change::Decision::Effect(change::Effect::Prepare { head: fixtures::HEAD, main: NEW }),
            evidence: Some(evidence),
            ..
        } = request
        {
            assert_eq!(evidence.base_tip, fixtures::BASE);
            replanned = true;
        }
    }
    assert!(replanned, "new base observed beside the preparation's pin");
    assert_eq!(d.change(fixtures::CHANGE).unwrap().change.updates, 1);
}
