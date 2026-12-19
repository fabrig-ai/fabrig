//! Closer reclamation.
use super::*;
use skein_lib::List;
use temper_engine_domain_forge_closer::LandingCheck;

pub(super) fn closer(task: u64, goal: u64, done: bool) -> CloserRow {
    CloserRow {
        task,
        goal,
        closer: temper_engine_domain_forge_closer::Closer::new(),
        making: None,
        close_changes: Box::new([]),
        catch_up_changes: Box::new([]),
        superseded: Box::new([]),
        landing_changes: Box::new([]),
        done,
        relay: temper_engine_domain_forge_closer::relay::Relay::new(),
    }
}

#[test]
fn goal_closing_follows_the_live_closer_and_marks_only_figure_changes() {
    use temper_client_protocol_wire::v1::GoalClosing::{self, Closing, Landing};
    use temper_engine_domain_forge_closer::{Running, Step};

    let mut d = fixtures::adopted_domain();
    let goal = 7;
    let mut land = fixtures::opening_row();
    land.change.state =
        temper_engine_domain_forge_change::State::Queued { head: fixtures::HEAD, ready_since: env().wall };
    outputs(&mut d, Event::Change { row: land });
    assert_eq!(d.goal_closing(goal), GoalClosing::None);
    outputs(&mut d, Event::Closer { row: closer(1, 8, false) });
    outputs(&mut d, Event::Closer { row: closer(2, goal, true) });
    assert_eq!(d.goal_closing(goal), GoalClosing::None);

    let mut save = |row, expected, marked| {
        let out = outputs(&mut d, Event::Closer { row });
        assert_eq!(d.goal_closing(goal), expected);
        assert_eq!(out.contains(&Request::PartMarked { task: goal }), marked);
    };
    let settling = closer(3, goal, false);
    save(settling.clone(), Closing, true);
    let mut row = settling.clone();
    row.closer.retry = Some(Step::Land);
    save(row.clone(), Closing, false);
    row.making = Some(Step::Land);
    save(row.clone(), Closing, false);
    row.making = None;
    row.closer.retry = None;
    row.closer.running = Some(Running { step: Step::Land, change: fixtures::CHANGE });
    save(row.clone(), Landing, true);
    row.closer.running = None;
    row.closer.landing = Some(fixtures::CHANGE);
    save(row.clone(), Landing, false);
    for step in [Step::Close, Step::CatchUp] {
        let mut again = row.clone();
        again.making = Some(step);
        save(again.clone(), Closing, true);
        again.making = None;
        again.closer.running = Some(Running { step, change: 10 });
        save(again.clone(), Closing, false);
        again.closer.running = None;
        again.closer.retry = Some(step);
        save(again, Closing, false);
        save(row.clone(), Landing, true);
    }
    row.done = true;
    save(row, GoalClosing::None, true);
    let out = outputs(&mut d, Event::ForgetProjection { goal });
    assert!(!out.contains(&Request::PartMarked { task: goal }));
}

#[test]
fn a_goals_land_change_must_be_counted_in_the_home_queue() {
    use temper_client_protocol_wire::v1::GoalClosing::{Closing, Landing, Resolving};
    use temper_engine_domain_forge_change::State::{Checking, Opening, Queued, Resolving as ResolvingChange, Updating};
    use temper_engine_domain_forge_closer::AcceptanceStands;
    const GOAL_NUMBER: u64 = 7;
    const TASK: u64 = fixtures::CHANGE;
    const MAIN: &[u8] = b"release"; // The adoption, not a branch-name convention, says where main is.
    const OTHER: &[u8] = b"main";
    let clock = env();
    let mut d = fixtures::adopted_domain();
    d.repositories.get_mut(&REPO).unwrap().landing = MAIN.into();
    let mut closer = closer(3, GOAL_NUMBER, false);
    closer.closer.landing = Some(TASK);
    closer.closer.acceptance.stands = AcceptanceStands::Passed;
    closer.closer.acceptance.head = Some(fixtures::HEAD);
    outputs(&mut d, Event::Closer { row: closer });
    assert_eq!(d.goal_closing(GOAL_NUMBER), Closing);
    let mut land = fixtures::opening_row();
    land.pending = None;
    land.goal = Some(GOAL_NUMBER);
    let waiting = Queued { head: fixtures::HEAD, ready_since: clock.wall };
    let conflict = ResolvingChange { requested: true, base: fixtures::BASE };
    let turn = Updating { from: fixtures::HEAD, base: fixtures::BASE, ready_since: clock.wall };
    for (base, state, owns_turn, expected, waiting, marked) in [
        (MAIN, Opening { requested: true }, false, Closing, 0, false),
        (MAIN, conflict.clone(), false, Closing, 0, false),
        (OTHER, waiting.clone(), false, Closing, 0, false),
        (MAIN, waiting.clone(), false, Landing, 1, true),
        (MAIN, turn, true, Landing, 1, false),
        (MAIN, conflict.clone(), false, Resolving, 0, true),
        (MAIN, Checking { head: fixtures::HEAD }, false, Closing, 0, true),
        (MAIN, conflict, false, Resolving, 0, true),
        (MAIN, waiting, false, Landing, 1, true),
    ] {
        land.base = base.into();
        land.change.state = state;
        land.change.owns_turn = owns_turn;
        if base == MAIN
            && let Queued { ready_since, .. } = land.change.state
        {
            land.change.ready_since = Some(ready_since);
        }
        let mut out = Queue::uncapped();
        if let ResolvingChange { .. } = land.change.state
            && land.change.ready_since.is_none()
        {
            // A different change can refresh the queue during this preflight conflict.
            out.push(Request::Marked { tasks: Box::new([changes_subject(adopted().project)]) });
        }
        d.changes.insert(TASK, land.clone()).unwrap();
        domain::save_change(&mut d, &mut out, land.clone());
        status::recount_marked(&mut d, &clock.limits, 0, &mut out);
        assert_eq!(d.goal_closing(GOAL_NUMBER), expected, "{:?}", land.change.state);
        assert_eq!(collected(out).contains(&Request::PartMarked { task: GOAL_NUMBER }), marked);
        let view = d.changes_view(adopted().project, clock.wall, &Limits { changes_rows: 0, ..clock.limits }).unwrap();
        let mut counted = 0;
        for queue in &view.queues {
            if queue.home {
                assert!(queue.changes.is_empty(), "the counted row is beyond the cut");
                counted = queue.waiting;
                break;
            }
        }
        assert_eq!(counted, waiting);
    }
}

#[test]
fn a_forgotten_goal_reclaims_its_completed_closer_rows() {
    let mut d = domain();
    let live = closer(1, 7, false);
    let other = closer(2, 8, true);
    outputs(&mut d, Event::Closer { row: live.clone() });
    outputs(&mut d, Event::Closer { row: other.clone() });
    for task in 100..100 + u64::from(LIMITS.tasks) * 2 {
        outputs(&mut d, Event::Closer { row: closer(task, 7, true) });
        let erased = outputs(&mut d, Event::ForgetProjection { goal: 7 });
        assert!(d.closer(task).is_none(), "completed closer {task} retained");
        assert!(erased.contains(&Request::Erase { key: Key::Closer(task) }));
        assert_eq!(d.closer(1), Some(&live));
        assert_eq!(d.closer(2), Some(&other));
    }
}

const CLOSER: u64 = 3;
const GOAL: u64 = 7;
const STEP: u64 = 1;
const PULL: u64 = 11;

fn check(step: u64) -> Event {
    check_with_repair(step, None)
}

fn check_with_repair(step: u64, repair: Option<skein_forge::api::Commit>) -> Event {
    Event::CheckCloser {
        task: CLOSER,
        step,
        repository: REPO,
        branch: b"g".as_slice().into(),
        base: b"main".as_slice().into(),
        repair,
    }
}

fn checking(d: &mut Domain, step: u64) {
    outputs(d, check(step));
    answer_tips(d);
}

fn answer_tips(d: &mut Domain) {
    fixtures::answer_next(d, Ok(Answer::Commit(fixtures::HEAD)));
    fixtures::answer_next(d, Ok(Answer::Commit(fixtures::BASE)));
}

fn checking_domain() -> Domain {
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);

    outputs(&mut d, Event::Closer { row: closer(CLOSER, GOAL, false) });
    d
}

#[test]
fn closer_checks_the_reverse_ancestry_first_page() {
    use skein_forge::api::{Op, Read};
    use temper_engine_domain_forge_change::Status;
    for (result, status) in fixtures::ancestry_cases() {
        let mut d = checking_domain();
        checking(&mut d, 1);
        let (call, op) = fixtures::next_call(&mut d);
        assert_eq!(op, Op::Read(Read::Commits { before: fixtures::BASE, after: fixtures::HEAD, page: 1 }));
        fixtures::answer_once(&mut d, call, result);
        let contained = match status {
            Status::Passed => Some(&LandingCheck::Contained { head: fixtures::HEAD }),
            Status::Failed => Some(&LandingCheck::HeldBranch { head: fixtures::HEAD }),
            Status::Unknown | Status::Pending => None,
        };
        assert_eq!(d.closer_checked(3, 1).expect("checked").as_ref().ok(), contained);
    }
}

#[test]
fn an_unproved_repair_still_requests_the_normal_close() {
    use skein_forge::api::Error;
    use temper_engine_domain_forge_closer::{Child, CloseJob, Closer, Decision, Facts, ReportFields, ReportRead, Step};

    let head = fixtures::HEAD;
    let base = fixtures::BASE;
    let moved: &[_] = &[Ok(Answer::Commit(base))];
    let no_base: &[_] = &[Ok(Answer::Commit(head)), Err(Error::Missing)];
    let failed: &[_] = &[Ok(Answer::Commit(head)), Ok(Answer::Commit(base)), Err(Error::Unavailable)];
    for (case, answers) in [("moved", moved), ("no base", no_base), ("failed inspection", failed)] {
        let mut d = checking_domain();
        outputs(&mut d, check_with_repair(STEP, Some(head)));
        for answer in answers {
            let (call, _) = fixtures::next_call(&mut d);
            fixtures::answer_once(&mut d, call, answer.clone());
        }
        let landing = d.closer_checked(CLOSER, STEP).expect(case).as_ref().expect("fallback to the close");
        let facts = Facts {
            report: ReportRead::Read(ReportFields::empty()),
            goal_branch: true,
            acceptance: None,
            landing_acceptance: None,
            land_made: false,
            close_job: CloseJob::InspectRepair { head },
            catch_up: None,
            pending: false,
            landed: Box::new([]),
            landing: Some(landing.clone()),
            child: Child::Done,
            landing_child: Child::Done,
            released: false,
            close_ended: 0,
            land_ended: 0,
            bound: 1,
        };
        let stepped = temper_engine_domain_forge_closer::step(&Closer::new(), &facts);
        assert_eq!(stepped.decision, Decision::Make(Step::Close), "{case}");
    }
}

#[test]
fn unknown_closer_checks_double_their_wait_to_poll_max_and_known_resets() {
    use skein_forge::api::{Answer, CommitMessage, Error};
    for unknown in [Err(Error::Unavailable), Ok(Answer::Commits { commits: Box::new([]), more: true })] {
        for contained in [true, false] {
            let mut d = checking_domain();
            for (step, seconds) in [1, 2, 4, 8, 16, 30, 30].into_iter().enumerate() {
                d.offered_change(3);
                checking(&mut d, u64::try_from(step).unwrap());
                let (call, _) = fixtures::next_call(&mut d);
                fixtures::answer_once(&mut d, call, unknown.clone());
                assert_eq!(d.closer_checked(3, u64::try_from(step).unwrap()).expect("checked").as_ref().ok(), None);
                assert_eq!(
                    d.next_wall_deadline(),
                    Some(Wall::from_nanos(env().wall.as_nanos() + seconds * 1_000_000_000))
                );
            }
            d.offered_change(3);
            checking(&mut d, 8);
            let commits: Box<[_]> = if contained {
                Box::new([])
            } else {
                Box::new([CommitMessage { time: 0, id: fixtures::HEAD, parents: Box::new([]), message: Box::new([]) }])
            };
            fixtures::answer_next(&mut d, Ok(Answer::Commits { commits, more: false }));
            assert_eq!(
                d.closer_checked(3, 8),
                Some(&Ok(if contained {
                    LandingCheck::Contained { head: fixtures::HEAD }
                } else {
                    LandingCheck::HeldBranch { head: fixtures::HEAD }
                }))
            );
            assert_eq!(d.next_wall_deadline(), None);
            checking(&mut d, 9);
            let (call, _) = fixtures::next_call(&mut d);
            fixtures::answer_once(&mut d, call, unknown.clone());
            assert_eq!(d.next_wall_deadline(), Some(Wall::from_nanos(env().wall.as_nanos() + 1_000_000_000)));
        }
    }
}

#[test]
fn a_finished_closer_discards_its_containment_check() {
    let mut d = domain();
    outputs(&mut d, Event::Closer { row: closer(CLOSER, GOAL, false) });
    outputs(
        &mut d,
        Event::CheckCloser {
            task: 3,
            step: 1,
            repository: REPO,
            branch: b"g".as_slice().into(),
            base: b"main".as_slice().into(),
            repair: None,
        },
    );
    assert!(!d.closing.reads.is_empty() || d.closer_checked(3, 1).is_some());
    outputs(&mut d, Event::Closer { row: closer(3, 7, true) });
    assert!(d.closing.reads.is_empty());
    assert_eq!(d.closer_checked(3, 1), None);
}

use jig_domain_core_vocabulary::waits::{AtBound, ReportedBound, WaitKind, WaitObject};
use temper_client_protocol_wire::waits::{CLOSER_LANDING, CLOSER_REPORTING};

fn expect_step(requests: &[Request], code: u32, since: Wall, bound: ReportedBound) {
    let [wait] = wait_report(requests, CLOSER).expect("closer wait report") else { panic!("one closer wait") };
    assert_eq!(wait.kind, WaitKind::Step);
    let WaitObject::Procedure { step, .. } = wait.object else { panic!("procedure wait object") };
    assert_eq!((step, wait.since, wait.bound), (code, since, bound));
}

fn checking_containment(d: &mut Domain, clock: &Env<Limits>) -> Token {
    let out = outputs(d, check(STEP));
    expect_step(&out, CLOSER_LANDING, clock.wall, ReportedBound::Figure(AtBound::Hold));
    answer_tips(d);
    fixtures::next_call(d).0
}

fn assert_containment_hold(d: &mut Domain, clock: &Env<Limits>, at: Wall, why: &str) {
    fire_at(d, clock, Wall::from_nanos(at.as_nanos().saturating_sub(1)));
    assert_eq!(d.closer_stall_words(CLOSER), None);
    let out = fire_at(d, clock, at);
    assert!(out.contains(&Request::CloserChecked { task: CLOSER }));
    let words = format!(
        "no progress at landing for 30 minutes: waiting for whether main at 040404040404 holds the goal's tip 030303030303; the last answer: {why}"
    );
    assert_eq!(d.closer_stall_words(CLOSER), Some(words.as_bytes()));
}

#[test]
fn unknown_containment_holds_at_the_original_step_figure() {
    use skein_forge::api::Answer;
    let mut d = checking_domain();
    let clock = env();
    let call = checking_containment(&mut d, &clock);
    let retry = fixtures::answer_once(&mut d, call, Ok(Answer::Commits { commits: Box::new([]), more: true }));
    assert_eq!(wait_report(&retry, CLOSER), None, "a retry must not replace the wait");
    assert_containment_hold(&mut d, &clock, advanced_wall(clock.wall, clock.limits.waits.step), "not there yet");
}

#[test]
fn a_containment_outage_moves_the_closers_step_bound() {
    use jig_domain_core_vocabulary::waits::Unbounded;
    use skein_forge::api::Error;
    use temper_client_protocol_wire::waits::THING_FORGE;
    let mut d = checking_domain();
    let start = env();
    let call = checking_containment(&mut d, &start);
    let probe = fixtures::outage_probe(&mut d, &start);
    let before_outage = Duration::from_secs(1);
    let mut away = outbox_room::later(&start, before_outage);
    away.limits.client.read_attempts = 1;
    let retry = collected(fixtures::answer_at(&mut d, &away, call, Err(Error::Unavailable)));
    let expected = step_wait(
        CLOSER_LANDING,
        away.wall,
        ReportedBound::None(Unbounded::Outage),
        &[wait_thing(THING_FORGE, u64::from(REPO.forge))],
    );
    assert_eq!(wait_report(&retry, CLOSER), Some([expected].as_slice()));
    let original = advanced_wall(start.wall, start.limits.waits.step);
    fire_at(&mut d, &away, original);
    assert_eq!(d.closer_stall_words(CLOSER), None);

    let gap = start.limits.waits.step.saturating_add(before_outage);
    let back = outbox_room::later(&away, gap);
    let resumed = collected(fixtures::answer_at(&mut d, &back, probe, Err(Error::Missing)));
    let at = advanced_wall(original, gap);
    expect_step(&resumed, CLOSER_LANDING, start.wall, ReportedBound::At { at, then: AtBound::Hold });
    assert_eq!(d.next_wall_deadline(), Some(at));
    assert_containment_hold(&mut d, &back, at, "forge unavailable");
}

#[test]
fn an_identical_closer_row_does_not_renew_its_clock() {
    let mut d = checking_domain();
    let clock = env();
    outputs(&mut d, check(STEP));
    let row = d.closer(CLOSER).expect("live closer").clone();
    let later = at_wall(&clock, advanced_wall(clock.wall, Duration::from_secs(1)));
    let mut out = Queue::uncapped();
    step(&mut d, &later, Event::Closer { row }, &mut out);
    assert_eq!(d.next_wall_deadline(), Some(advanced_wall(clock.wall, clock.limits.waits.step)));
}

#[test]
fn a_closer_row_advance_renews_its_clock() {
    let mut d = checking_domain();
    let clock = env();
    outputs(&mut d, check(STEP));
    let mut row = d.closer(CLOSER).expect("live closer").clone();
    row.closer.closed = Some(Box::new([]));
    let later = at_wall(&clock, advanced_wall(clock.wall, Duration::from_secs(1)));
    let mut out = Queue::uncapped();
    step(&mut d, &later, Event::Closer { row }, &mut out);
    assert_eq!(d.next_wall_deadline(), Some(advanced_wall(later.wall, clock.limits.waits.step)));
}

#[test]
fn a_closer_starts_a_fresh_wait_after_release() {
    let mut d = checking_domain();
    let clock = env();
    outputs(&mut d, check(STEP));
    let released = advanced_wall(clock.wall, clock.limits.waits.step);
    fire_at(&mut d, &clock, released);
    d.release_closer_wait(CLOSER, released);
    let mut out = Queue::uncapped();
    step(&mut d, &at_wall(&clock, released), check(STEP + 1), &mut out);
    assert_eq!(d.next_wall_deadline(), Some(advanced_wall(released, clock.limits.waits.step)));
}

#[test]
fn a_restored_closer_counts_from_the_engines_start() {
    let mut d = domain();
    let clock = env();
    let started = Wall::from_nanos(clock.wall.as_nanos().saturating_sub(1));
    let mut out = Queue::uncapped();
    d.restore_begin(started);
    for record in [Stored::Repository(adopted()), Stored::Closer(closer(CLOSER, GOAL, false))] {
        step(&mut d, &clock, Event::Restore { record }, &mut out);
    }
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);
    d.offered_change(CLOSER);
    let out = outputs(&mut d, check(STEP));
    expect_step(&out, CLOSER_LANDING, started, ReportedBound::Figure(AtBound::Hold));
}

#[test]
fn a_closer_reports_and_bounds_its_report_reads() {
    use temper_engine_domain_forge_closer::{PullSelection, SelectionProgress};
    let job = skein_forge::api::JobAttempt { head: fixtures::HEAD, run: 1, job: 1, attempt: 1 };
    for (progress, what) in [
        (SelectionProgress::Pull, "pull request #11"),
        (SelectionProgress::Checks, "checks"),
        (SelectionProgress::Jobs { attempts: Box::new([job]), next: 0 }, "a job log"),
    ] {
        let mut d = checking_domain();
        let clock = env();
        let mut row = d.closer(CLOSER).expect("live closer").clone();
        row.closer.selections = Box::new([PullSelection { pull: PULL, head: Some(fixtures::HEAD), progress }]);
        outputs(&mut d, Event::Closer { row });
        let out = outputs(&mut d, Event::ReadCloserSelection { task: CLOSER, repository: REPO });
        expect_step(&out, CLOSER_REPORTING, clock.wall, ReportedBound::Figure(AtBound::Hold));
        fire_at(&mut d, &clock, advanced_wall(clock.wall, clock.limits.waits.step));
        let words = format!("no progress at reporting for 30 minutes: waiting for {what}; the last answer: no answer");
        assert_eq!(d.closer_stall_words(CLOSER), Some(words.as_bytes()));
    }
}

#[test]
fn a_closer_reports_no_wait_for_its_live_delegate() {
    use temper_engine_domain_forge_closer::{Running, Step};
    let mut d = checking_domain();
    outputs(&mut d, check(STEP));
    let mut row = d.closer(CLOSER).expect("live closer").clone();
    row.closer.running = Some(Running { step: Step::Land, change: fixtures::CHANGE });
    let out = outputs(&mut d, Event::Closer { row });
    assert_eq!(wait_report(&out, CLOSER), Some([].as_slice()));
}

const RELAY_QUESTION: u64 = 7;

fn closer_holding_answer(step: temper_engine_domain_forge_closer::Step, since: Wall) -> CloserRow {
    use temper_engine_domain_forge_closer::{
        Running,
        relay::{Held, Question, Stands},
    };
    let mut row = closer(CLOSER, GOAL, false);
    row.closer.running = Some(Running { step, change: fixtures::CHANGE });
    row.relay.open = Some(Question {
        asker: fixtures::CHANGE,
        number: 1,
        step,
        words: b"Which branch?".as_slice().into(),
        stands: Stands::Asked {
            question: RELAY_QUESTION,
            answer: Some(b"Use main".as_slice().into()),
            held: Some(Held { since, notified: true }),
        },
    });
    row
}

#[test]
fn a_closer_reports_the_answer_it_holds_for_its_live_change() {
    use temper_client_protocol_wire::waits::{CLOSER_CLOSING, THING_HELD_ANSWER, THING_MESSAGE_ROOM};
    use temper_engine_domain_forge_closer::{
        Step, Subject,
        relay::{self, Form, Room},
    };
    for (step, phase) in [(Step::Close, CLOSER_CLOSING), (Step::Land, CLOSER_LANDING), (Step::CatchUp, CLOSER_CLOSING)]
    {
        let mut d = checking_domain();
        let since = env().wall;
        let row = closer_holding_answer(step, since);
        let clock = at_wall(&env(), advanced_wall(since, Duration::from_secs(1)));
        let mut out = Queue::uncapped();
        super::step(&mut d, &clock, Event::Closer { row: row.clone() }, &mut out);
        let deadline = advanced_wall(clock.wall, clock.limits.waits.step);
        assert_eq!(
            wait_report(&collected(out), CLOSER),
            Some(
                [step_wait(
                    phase,
                    since,
                    ReportedBound::At { at: deadline, then: AtBound::Hold },
                    &[wait_thing(THING_HELD_ANSWER, RELAY_QUESTION), wait_thing(THING_MESSAGE_ROOM, CLOSER)],
                )]
                .as_slice()
            )
        );
        assert_eq!(d.next_wall_deadline(), Some(deadline));
        let before = Wall::from_nanos(deadline.as_nanos() - 1);
        fire_at(&mut d, &clock, before);
        assert_eq!(d.closer_stall_words(CLOSER), None);
        let relayed =
            relay::relay(&row.relay, Subject::Goal(GOAL), false, Room { left: 2, batch: 2 }, 4096, before, false);
        let [answer, delivery] = relayed.messages.as_ref() else { panic!("answer and delivery notice") };
        assert_eq!(
            (answer.target, &answer.form, answer.words.as_ref()),
            (fixtures::CHANGE, &Form::Answer { question: 1 }, b"Use main".as_slice())
        );
        assert_eq!((delivery.target, &delivery.form), (GOAL, &Form::Words));
        let mut out = Queue::uncapped();
        super::step(
            &mut d,
            &at_wall(&clock, before),
            Event::CloserRelayed { task: CLOSER, relay: relayed.relay },
            &mut out,
        );
        assert_eq!(wait_report(&collected(out), CLOSER), Some([].as_slice()));
        assert!(!fire_at(&mut d, &clock, deadline).contains(&Request::CloserChecked { task: CLOSER }));
    }
}

#[test]
fn a_closers_room_bound_survives_restart_release_and_outage() {
    use temper_client_protocol_wire::waits::CLOSER_CLOSING;
    use temper_engine_domain_forge_closer::Step;
    const TICK: Duration = Duration::from_secs(1);
    const WORDS: &[u8] =
        b"no progress at closing for 30 minutes: waiting for message room to relay the answer to question 7";
    let clock = env();
    let started = Wall::from_nanos(clock.wall.as_nanos() - TICK.as_nanos());
    let figure = clock.limits.waits.step;
    for since in [Wall::EPOCH, clock.wall] {
        let row = closer_holding_answer(Step::Close, since);
        let mut d = fixtures::connected_domain();
        d.restore_begin(started);
        for record in [Stored::Repository(adopted()), Stored::Closer(row.clone())] {
            outputs(&mut d, Event::Restore { record });
        }
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        let report = outputs(&mut d, Event::CatchUp);
        let deadline = advanced_wall(since.max(started), figure);
        expect_step(&report, CLOSER_CLOSING, since, ReportedBound::At { at: deadline, then: AtBound::Hold });
        fire_at(&mut d, &clock, clock.wall); // Consume the restored procedure's immediate wake.
        let forge = REPO.forge;
        let mut out = Queue::uncapped();
        let lost = at_wall(&clock, advanced_wall(clock.wall, TICK));
        step(&mut d, &lost, Event::Connection { forge, state: Connection::NotConnected }, &mut out);
        assert_eq!(d.next_wall_deadline(), Some(deadline));
        fire_at(&mut d, &clock, Wall::from_nanos(deadline.as_nanos() - 1));
        assert_eq!(d.closer_stall_words(CLOSER), None);
        let held = fire_at(&mut d, &clock, deadline);
        assert!(held.contains(&Request::CloserChecked { task: CLOSER }));
        assert_eq!(wait_report(&held, CLOSER), Some([].as_slice()));
        assert_eq!(d.closer_stall_words(CLOSER), Some(WORDS));
        assert_eq!(d.closer(CLOSER), Some(&row));

        let released = advanced_wall(deadline, TICK);
        d.release_closer_wait(CLOSER, released);
        let next = advanced_wall(released, figure);
        let mut out = Queue::uncapped();
        let found = at_wall(&clock, advanced_wall(released, TICK));
        step(
            &mut d,
            &found,
            Event::Connection { forge, state: Connection::Connected { id: 7, login: b"bot".as_slice().into() } },
            &mut out,
        );
        assert_eq!(d.closer_stall_words(CLOSER), None);
        expect_step(&collected(out), CLOSER_CLOSING, since, ReportedBound::At { at: next, then: AtBound::Hold });
        assert_eq!(d.next_wall_deadline(), Some(next));
        fire_at(&mut d, &clock, next);
        assert_eq!(d.closer_stall_words(CLOSER), Some(WORDS));
        assert_eq!(d.closer(CLOSER), Some(&row));
    }
}

#[test]
fn the_operator_hold_has_no_automatic_closer_bound() {
    use jig_domain_core_vocabulary::waits::Unbounded;
    let mut d = checking_domain();
    let out = outputs(&mut d, Event::ParkCloser { task: CLOSER, wait: CloserPark::OperatorHold });
    expect_step(&out, CLOSER_LANDING, env().wall, ReportedBound::None(Unbounded::OperatorHold));
    assert_eq!(d.next_wall_deadline(), None);
}

fn with_plan_hold(ownership: DotGoal) -> Domain {
    let mut d = checking_domain();
    outputs(
        &mut d,
        Event::Restore {
            record: Stored::Hold(Hold {
                name: branch_name(REPO, b"g"),
                task: GOAL,
                writer: None,
                design_writers: Box::new([]),
                beside: None,
                caught_up: None,
                start_head: None,
                dot_goal: ownership,
                drift: None,
            }),
        },
    );
    d
}

use skein_forge::api::{Answer, CommitMessage, Error, Op, Read};

fn not_contained(d: &mut Domain, step: u64) {
    checking(d, step);
    fixtures::answer_next(
        d,
        Ok(Answer::Commits {
            commits: Box::new([CommitMessage {
                time: 0,
                id: fixtures::HEAD,
                parents: Box::new([]),
                message: Box::new([]),
            }]),
            more: false,
        }),
    );
}

fn comparison(files: &[&[u8]], changed: u64) -> Answer {
    let mut names = List::with_capacity(u32::try_from(files.len()).expect("fixture files"));
    for file in files {
        names.push(Box::from(*file)).expect("room for the fixture names");
    }
    Answer::Compare {
        base: None,
        before: fixtures::BASE,
        after: fixtures::HEAD,
        files: names.into_boxed(),
        changed,
        ahead: 1,
        behind: 0,
    }
}

fn reply_to(d: &mut Domain, expected: Read, result: Result<Answer, Error>) -> Box<[Request]> {
    let (call, op) = fixtures::next_call(d);
    assert_eq!(op, Op::Read(expected));
    fixtures::answer_once(d, call, result)
}

fn goal_listing(at: skein_forge::api::Commit) -> Read {
    dot_goal::read_bounded(at, LIMITS.client.answer_bytes)
}

#[test]
fn only_a_whole_plan_diff_skips_the_landing() {
    const PLAN: &[u8] = b".goal/plan.md";
    for (files, changed, check) in [
        ([PLAN].as_slice(), 1, LandingCheck::OnlyPlan { head: fixtures::HEAD }),
        ([PLAN].as_slice(), 2, LandingCheck::HeldBranch { head: fixtures::HEAD }),
        ([PLAN, b".goal"].as_slice(), 2, LandingCheck::HeldBranch { head: fixtures::HEAD }),
        ([PLAN, b"code.rs"].as_slice(), 2, LandingCheck::HeldBranch { head: fixtures::HEAD }),
        ([].as_slice(), 0, LandingCheck::HeldBranch { head: fixtures::HEAD }),
    ] {
        let mut d = with_plan_hold(DotGoal::Goal);
        not_contained(&mut d, STEP);
        reply_to(
            &mut d,
            Read::Compare { before: fixtures::BASE, after: fixtures::HEAD },
            Ok(comparison(files, changed)),
        );
        if d.closer_checked(CLOSER, STEP).is_none() {
            reply_to(&mut d, goal_listing(fixtures::HEAD), Err(Error::Missing));
            reply_to(&mut d, goal_listing(fixtures::BASE), Err(Error::Missing));
        }
        assert_eq!(d.closer_checked(CLOSER, STEP), Some(&Ok(check)));
    }
}

#[test]
fn a_closes_goal_observations_apply_only_to_the_pinned_commits() {
    const UNSEEN: skein_forge::api::Commit = [0xff; 32];
    let mut d = with_plan_hold(DotGoal::Goal);
    not_contained(&mut d, STEP);
    reply_to(&mut d, Read::Compare { before: fixtures::BASE, after: fixtures::HEAD }, Ok(comparison(&[b"code.rs"], 1)));
    reply_to(&mut d, goal_listing(fixtures::HEAD), Err(Error::Missing));
    reply_to(
        &mut d,
        goal_listing(fixtures::BASE),
        Ok(Answer::File {
            head: fixtures::BASE,
            path: b".goal".as_slice().into(),
            bytes: Box::new([]),
            truncated: false,
        }),
    );
    for (commit, present) in [(fixtures::HEAD, Some(false)), (fixtures::BASE, Some(true)), (UNSEEN, None)] {
        assert_eq!(crate::closer::goal_root(&d, REPO, commit), present, "root of {commit:?}");
    }
}

#[test]
fn goal_reads_retry_at_the_same_backoff_as_containment() {
    const RETRY_SECONDS: [u64; 7] = [1, 2, 4, 8, 16, 30, 30];
    let compare = Read::Compare { before: fixtures::BASE, after: fixtures::HEAD };
    for blocked in [compare.clone(), goal_listing(fixtures::HEAD), goal_listing(fixtures::BASE)] {
        let mut d = with_plan_hold(DotGoal::Goal);
        for (step, seconds) in RETRY_SECONDS.into_iter().enumerate() {
            let step = u64::try_from(step).expect("small step");
            d.offered_change(CLOSER);
            not_contained(&mut d, step);
            if blocked != compare {
                reply_to(&mut d, compare.clone(), Ok(comparison(&[b"code.rs"], 1)));
            }
            if blocked == goal_listing(fixtures::BASE) {
                reply_to(&mut d, goal_listing(fixtures::HEAD), Err(Error::Missing));
            }
            reply_to(&mut d, blocked.clone(), Err(Error::Unavailable));
            assert_eq!(d.closer_checked(CLOSER, step), Some(&Err(Error::Unavailable)));
            assert_eq!(d.next_wall_deadline(), Some(advanced_wall(env().wall, Duration::from_secs(seconds))));
        }
    }
}

#[test]
fn only_the_base_holding_a_plan_still_prepares() {
    use skein_forge::api::{Entry, EntryKind};
    let mut d = with_plan_hold(DotGoal::Goal);
    not_contained(&mut d, STEP);
    reply_to(&mut d, Read::Compare { before: fixtures::BASE, after: fixtures::HEAD }, Ok(comparison(&[b"code.rs"], 1)));
    reply_to(&mut d, goal_listing(fixtures::HEAD), Err(Error::Missing));
    reply_to(
        &mut d,
        goal_listing(fixtures::BASE),
        Ok(Answer::Directory {
            head: fixtures::BASE,
            path: b".goal".as_slice().into(),
            entries: Box::new([Entry { name: b"project.md".as_slice().into(), kind: EntryKind::File }]),
            truncated: false,
        }),
    );
    let expected = LandingCheck::Prepared { head: fixtures::HEAD, files: Box::new([]), others: 0 };
    assert_eq!(d.closer_checked(CLOSER, STEP), Some(&Ok(expected)));
}

#[test]
fn only_a_goal_that_owns_its_plan_reads_plan_files() {
    // Where the plan is the project's, the goal's documents or unrecorded, a branch the base does not contain
    // lands as it is held: no comparison, no listing of `.goal`.
    for (ownership, read_next) in
        [(DotGoal::Unrecorded, false), (DotGoal::Project, false), (DotGoal::Documents, false), (DotGoal::Goal, true)]
    {
        let mut d = with_plan_hold(ownership);
        not_contained(&mut d, STEP);
        let checked = d.closer_checked(CLOSER, STEP);
        if read_next {
            assert_eq!(checked, None, "{ownership:?} compares before it judges");
            let (_, op) = fixtures::next_call(&mut d);
            assert_eq!(op, Op::Read(Read::Compare { before: fixtures::BASE, after: fixtures::HEAD }));
        } else {
            assert_eq!(checked, Some(&Ok(LandingCheck::HeldBranch { head: fixtures::HEAD })), "{ownership:?}");
        }
    }
}

#[test]
fn a_squashs_merge_proves_coverage_of_its_prepared_source() {
    const MERGE: skein_forge::api::Commit = [0x0d; 32];
    const MOVED: skein_forge::api::Commit = [0x0e; 32];
    // A landed change from the goal's branch covers the head it landed: the merge, not the head, is asked of
    // main. A change landed from another head, or from another branch, covers nothing of this one.
    for (source, head, asked) in [
        (b"g".as_slice(), fixtures::HEAD, MERGE),
        (b"g".as_slice(), MOVED, fixtures::HEAD),
        (b"other".as_slice(), fixtures::HEAD, fixtures::HEAD),
    ] {
        let mut d = checking_domain();
        let mut landed = fixtures::opening_row();
        landed.pending = None;
        landed.goal = Some(GOAL);
        landed.source = Some(source.into());
        landed.source_head = Some(head);
        landed.change.state = temper_engine_domain_forge_change::State::Landed { merge: MERGE, since: env().wall };
        outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(landed)) });
        checking(&mut d, STEP);
        let (call, op) = fixtures::next_call(&mut d);
        assert_eq!(
            op,
            Op::Read(Read::Commits { before: fixtures::BASE, after: asked, page: 1 }),
            "{source:?} {head:?}"
        );
        let covered = Answer::Commits { commits: Box::new([]), more: false };
        fixtures::answer_once(&mut d, call, Ok(covered));
        let contained = LandingCheck::Contained { head: fixtures::HEAD };
        assert_eq!(d.closer_checked(CLOSER, STEP), Some(&Ok(contained)), "{source:?} {head:?}");
    }
}

#[test]
fn an_unadmitted_replacement_keeps_and_marks_the_close_repair() {
    use temper_engine_domain_forge_closer::{Running, Step};
    const FIRST: u64 = fixtures::CHANGE;
    const NEXT: u64 = 20;
    let mut d = domain();
    let mut first = fixtures::opening_row();
    first.close = Some(b"close".as_slice().into());
    first.change.state = temper_engine_domain_forge_change::State::Ended;
    first.close_refresh = Some(CloseRefresh::Preparing { since: env().wall });
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(first)) });
    let mut row = closer(CLOSER, GOAL, false);
    row.close_changes = Box::new([FIRST]);
    row.superseded = Box::new([FIRST]);
    outputs(&mut d, Event::Closer { row: row.clone() });

    row.close_changes = Box::new([FIRST, NEXT]);
    row.closer.running = Some(Running { step: Step::Close, change: NEXT });
    let out = outputs(&mut d, Event::Closer { row });
    assert!(out.contains(&Request::PartMarked { task: GOAL }), "the close step moved without changing GoalClosing");
    assert_eq!(
        d.close_repair(CLOSER),
        Some(CloseRepair { goal: GOAL, closer: CLOSER, task: NEXT, source: FIRST, since: env().wall, current: false })
    );
}
