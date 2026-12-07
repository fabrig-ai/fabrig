use super::*;

const TRAIN: u64 = 61;
const BATCH: [u64; 3] = [fixtures::CHANGE, SECOND, THIRD];
const TRAIN_LIMITS: Limits = Limits { landing_members: 3, ..LIMITS }; // BATCH fills the train.
const WAITER: u64 = FOURTH;
const PROVING_AT: Wall = Wall::from_nanos(30);
const SAVED_AT: Wall = Wall::from_nanos(40);

fn train() -> (Domain, LandingRow) {
    let mut d = setup_with_limits(&TRAIN_LIMITS);
    let mut landing = row(TRAIN, policy::Phase::Preparing);
    let first = &landing.landing.members[0];
    landing.landing.members = BATCH.map(|task| policy::Member { change: task, ..first.clone() }).into();
    for task in BATCH.into_iter().chain([WAITER]) {
        let change = turn_ready(task);
        outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(change)) });
    }
    (d, landing)
}

pub(super) fn turn_ready(task: u64) -> ChangeRow {
    let mut change = queued(task, 0, 0);
    change.change.way = change::Way::Turn;
    change.change.state = change::State::Ready { head: fixtures::HEAD, ready_since: env().wall };
    change
}

fn save(d: &mut Domain, wall: Wall, row: &LandingRow) -> Queue<Request> {
    let mut out = Queue::uncapped();
    landing::save(d, &Env { wall, ..env().with(TRAIN_LIMITS) }, row.clone(), &mut out);
    out
}

fn proving_train() -> (Domain, LandingRow) {
    let (mut d, mut row) = train();
    save(&mut d, EARLY, &row);
    row.landing.phase = policy::Phase::Proving;
    (d, row)
}

fn flight(d: &Domain) -> TrainLanding {
    changes(d).queues[0].in_flight.clone().expect("one in-flight train")
}

#[test]
fn a_new_train_starts_its_clock_on_first_save() {
    let (mut d, row) = train();
    save(&mut d, EARLY, &row);
    let got = flight(&d);
    assert_eq!((got.step, got.since), (LandingStep::Preparing, EARLY));
}

#[test]
fn proving_starts_at_the_save_that_moves_the_step() {
    let (mut d, row) = proving_train();
    save(&mut d, PROVING_AT, &row);
    let got = flight(&d);
    assert_eq!((got.step, got.since), (LandingStep::Proving, PROVING_AT));
}

#[test]
fn a_gate_event_in_the_same_step_keeps_its_start() {
    use crate::history::{GateVerdict, InLanding, Operation, Step, What};
    let (mut d, row) = proving_train();
    save(&mut d, PROVING_AT, &row);
    let step = Step {
        what: What::GateEnded { gate: 0, key: [7; 32], verdict: GateVerdict::Passed },
        landing: Some(InLanding { task: TRAIN, round: 1, unit: 0 }),
        head: None,
        base: None,
        operation: Operation::Own,
        attempt: 0,
        source_at: None,
        destination: None,
    };
    d.write_event(SAVED_AT, fixtures::CHANGE, step, &mut Queue::uncapped()).expect("gate event saved");
    assert_eq!(flight(&d).since, PROVING_AT);
}

#[test]
fn a_hold_starts_the_clock_at_the_hold_save() {
    let (mut d, mut row) = proving_train();
    save(&mut d, PROVING_AT, &row);
    row.landing.phase = policy::Phase::Held { was: Box::new(policy::Phase::Proving), why: policy::Hold::Prepare };
    save(&mut d, SAVED_AT, &row);
    let got = flight(&d);
    assert_eq!((got.step, got.since), (LandingStep::Held, SAVED_AT));
}

#[test]
fn a_row_without_a_step_start_shows_zero() {
    let (mut d, row) = train();
    restore(&mut d, Stored::Landing(row), &TRAIN_LIMITS);
    d.landing.restore_memberships().unwrap();
    assert_eq!(flight(&d).since.as_nanos(), 0);
}

#[test]
fn restarting_keeps_the_saved_start_of_an_unchanged_step() {
    let (mut d, row) = proving_train();
    let mut out = save(&mut d, PROVING_AT, &row);
    let mut saved = None;
    while let Some(request) = out.pop() {
        if let Request::Save { record: Stored::Landing(row), .. } = request {
            saved = Some(row);
        }
    }
    let saved = saved.expect("stored landing");
    let (mut restarted, _) = train();
    restore(&mut restarted, Stored::Landing(saved.clone()), &TRAIN_LIMITS);
    restarted.fit_restored(&TRAIN_LIMITS).unwrap();
    save(&mut restarted, SAVED_AT, &saved);
    assert_eq!(flight(&restarted).since, PROVING_AT);
}

#[test]
fn the_in_flight_count_drops_when_a_member_leaves() {
    use temper_client_protocol_wire::v1::GoalClosing::{Landing, Resolving};
    use temper_engine_domain_forge_change::State;
    const GOAL: u64 = 7;
    const CLOSER: u64 = 23;
    let batch_size = u16::try_from(BATCH.len()).unwrap();
    let remaining = batch_size - 1;
    let (mut d, mut row) = train();
    let land = row.landing.members.last().unwrap().change;
    d.changes.get_mut(&land).unwrap().change.state =
        State::Preparing { from: fixtures::HEAD, main: fixtures::BASE, ready_since: EARLY };
    let mut closer = closer::closer(CLOSER, GOAL, false);
    closer.closer.landing = Some(land);
    outputs(&mut d, Event::Closer { row: closer });
    let mut out = save(&mut d, EARLY, &row);
    status::recount_marked(&mut d, &TRAIN_LIMITS, 0, &mut out);
    let full = flight(&d).members;
    assert_eq!(d.goal_closing(GOAL), Landing, "the Land change is in flight, not the waiting rows");
    row.landing.members.last_mut().unwrap().left = Some(policy::Leave::Conflict);
    d.changes.get_mut(&land).unwrap().change.state = State::Resolving { requested: true, base: fixtures::BASE };
    let mut out = save(&mut d, LATE, &row);
    status::recount_marked(&mut d, &TRAIN_LIMITS, 0, &mut out);
    assert_eq!((full, flight(&d).members), (batch_size, remaining));
    assert_eq!(d.goal_closing(GOAL), Resolving);
    assert!(collected(out).contains(&Request::PartMarked { task: GOAL }));
}

#[test]
fn a_turn_queue_counts_waiters_not_the_in_flight_batch() {
    const WAITING: u32 = 1; // WAITER alone is outside BATCH.
    let (mut d, row) = train();
    save(&mut d, EARLY, &row);
    let got = changes(&d);
    assert_eq!(got.queues[0].waiting, WAITING);
    assert_eq!(tasks(&got).as_ref(), &[WAITER]);
}

#[test]
fn a_step_starts_at_the_first_save_after_external_judgement() {
    const GATE: u64 = 3;
    let (mut d, mut row) = proving_train();
    row.landing.members[0].judging = true;
    let change = d.changes.get_mut(&fixtures::CHANGE).unwrap();
    change.change.gates = Box::new([change::Gate {
        number: GATE,
        kind: change::GateKind::Agent,
        blocking: true,
        freshness: change::Freshness::Exact,
        eager: false,
    }]);
    save(&mut d, PROVING_AT, &row);
    d.changes.get_mut(&fixtures::CHANGE).unwrap().verdicts = Box::new([change::GateReport {
        revision: 0,
        number: GATE,
        head: fixtures::HEAD,
        status: change::Status::Passed,
    }]);
    let before_save = flight(&d).since;
    save(&mut d, SAVED_AT, &row);
    let after_save = flight(&d);
    assert_eq!((before_save, after_save.step, after_save.since), (PROVING_AT, LandingStep::Proving, SAVED_AT));
}

#[test]
fn a_forge_queue_counts_past_the_rows_it_lists() {
    const WAITING: u32 = 3; // First plus two queued changes.
    const ROW_LIMIT: u32 = 2;
    const MORE: u32 = WAITING - ROW_LIMIT;
    let mut d = changes_setup(&BATCH.map(|task| (task, 0_i32, 0)));
    let first = d.changes.get_mut(&fixtures::CHANGE).unwrap();
    first.change.state = change::State::First { head: fixtures::HEAD, ready_since: env().wall };
    first.change.owns_turn = true;
    let limits = Limits { changes_rows: ROW_LIMIT, ..LIMITS };
    let got = d.changes_view(PROJECT, env().wall, &limits).unwrap();
    assert_eq!(got.queues[0].waiting, WAITING);
    assert_eq!(tasks(&got).as_ref(), &[fixtures::CHANGE, SECOND]);
    assert_eq!(got.more, MORE);
}

const HOME_BRANCH: &[u8] = b"staging";

pub(super) fn restore(d: &mut Domain, record: Stored, limits: &Limits) {
    d.restore_begin(Wall::EPOCH);
    step(d, &env().with(*limits), Event::Restore { record }, &mut Queue::uncapped());
}

fn queue_on(d: &mut Domain, task: u64, repository: skein_forge::api::Repository, branch: &[u8], limits: &Limits) {
    let mut change = turn_ready(task);
    change.repository = repository;
    change.base = branch.into();
    restore(d, Stored::Change(Box::new(change)), limits);
}

fn home_queues(limits: &Limits) -> Domain {
    let mut d = domain_with_limits(limits);
    let mut home = adopted();
    home.landing = HOME_BRANCH.into();
    outputs(&mut d, Event::Restore { record: Stored::Repository(home) });
    queue_on(&mut d, fixtures::CHANGE, REPO, HOME_BRANCH, limits);
    d
}

#[test]
fn only_the_home_repositorys_landing_queue_is_home() {
    let mut d = home_queues(&LIMITS);
    let mut other = adopted();
    other.home = false;
    other.provider = OTHER_REPO;
    other.name = b"other".as_slice().into();
    other.landing = HOME_BRANCH.into();
    outputs(&mut d, Event::Restore { record: Stored::Repository(other) });
    queue_on(&mut d, SECOND, REPO, b"main", &LIMITS);
    queue_on(&mut d, THIRD, OTHER_REPO, HOME_BRANCH, &LIMITS);
    d.changes.get_mut(&fixtures::CHANGE).unwrap().base_repair = true;
    let got = changes(&d);
    let status = d.status_view(PROJECT, 1, env().wall, &LIMITS);
    let [other, goal, home] = got.queues.as_ref() else { panic!("the three queued branches") };
    assert_eq!(
        (other.repository.as_ref(), other.branch.as_ref(), other.home),
        (b"org/other".as_slice(), HOME_BRANCH, false)
    );
    assert_eq!(
        (goal.repository.as_ref(), goal.branch.as_ref(), goal.home),
        (b"org/repo".as_slice(), b"main".as_slice(), false)
    );
    assert_eq!(
        (home.repository.as_ref(), home.branch.as_ref(), home.home),
        (b"org/repo".as_slice(), HOME_BRANCH, true)
    );
    assert_eq!((&home.branch, home.red), (&status.branch, status.red));
}

#[test]
fn the_queue_cut_keeps_home_when_it_sorts_last() {
    const QUEUE_LIMIT: u32 = 32; // records.md, 9.
    const QUEUE_COUNT: u32 = QUEUE_LIMIT + 1;
    const MORE: u32 = QUEUE_COUNT - QUEUE_LIMIT; // One change per branch.
    let limits = Limits { changes: QUEUE_COUNT, changes_rows: QUEUE_LIMIT, ..LIMITS };
    let mut d = home_queues(&limits);
    for number in 0..QUEUE_LIMIT {
        let branch = format!("goal/{number:02}");
        queue_on(&mut d, SECOND + u64::from(number), REPO, branch.as_bytes(), &limits);
    }
    let got = d.changes_view(PROJECT, env().wall, &limits).unwrap();
    let (last, goals) = got.queues.split_last().unwrap();
    assert_eq!(got.queues.len(), usize::try_from(QUEUE_LIMIT).unwrap());
    for (number, queue) in goals.iter().enumerate() {
        assert_eq!(queue.branch.as_ref(), format!("goal/{number:02}").as_bytes());
    }
    assert_eq!((last.home, last.branch.as_ref(), last.changes[0].task), (true, HOME_BRANCH, fixtures::CHANGE));
    assert_eq!(got.more, MORE);
}
