use jig_domain_core::{AtBound, Bound, Reported, ReportedBound, Thing, Unbounded, WaitKind, WaitObject, reported_wait};
use jig_inspect::Taking;
use skein_lib::{List, Time, Wall};
use skein_world::inspect::Moment;
use temper_client_protocol_wire::waits::{
    CHANGE_CHECKING, CHANGE_PRODUCING, CHANGE_READY, THING_HELD_ANSWER, THING_RULE, THING_TASK,
};
use temper_engine_domain_forge as top;
use temper_engine_domain_forge_change as change;
use temper_engine_forge_world::{LIMITS, World, changes::change_row, check_wait_report};

const CHANGE: u64 = 51;
const SEED: u64 = 292;
const SINCE: Wall = Wall::from_nanos(10);
const BOUND: Wall = Wall::from_nanos(20);

fn step_wait() -> Reported {
    Reported {
        kind: WaitKind::Step,
        object: WaitObject::Procedure { step: CHANGE_CHECKING, things: List::with_capacity(0) },
        since: SINCE,
        bound: ReportedBound::At { at: BOUND, then: AtBound::Hold },
    }
}

fn judge(waits: &[Reported], wall: Wall) -> Result<(), String> {
    let moment = Moment { seed: 0, iteration: 1, at: Time::from_nanos(wall.as_nanos()) };
    check_wait_report(CHANGE, waits, LIMITS.waits, Taking::Now, moment, wall)
}

#[test]
fn an_unheld_change_past_its_bound_names_the_task_and_bound() {
    let mut world = adopted_world();
    world.event(top::Event::Change { row: change_row() });
    world.run_to(world.wall());
    let waits = world.wait_report(CHANGE);
    let [report] = waits else { panic!("one reported wait before the stall fires") };
    let ReportedBound::At { at: bound, then: AtBound::Hold } = report.bound else {
        panic!("the producing change has a hold bound: {report:?}");
    };
    let wall = Wall::from_nanos(bound.as_nanos() + 1);
    let finding = judge(waits, wall).expect_err("no hold was taken at the bound");
    assert!(finding.contains(&format!("task {CHANGE}")), "{finding}");
    assert!(finding.contains(&format!("passed its bound {} ns without taking hold", bound.as_nanos())), "{finding}");
}

#[test]
fn a_sign_off_can_stand_past_its_figure() {
    const RULE: u64 = 1;
    let waits = [Reported {
        kind: WaitKind::SignOff,
        object: WaitObject::Procedure {
            step: CHANGE_READY,
            things: List::from_boxed(Box::new([Thing { what: THING_RULE, number: RULE, owner: None }])),
        },
        since: SINCE,
        bound: ReportedBound::Figure(AtBound::Overdue),
    }];
    let wall = Wall::from_nanos(SINCE.as_nanos() + LIMITS.waits.sign_off.as_nanos() + 1);
    judge(&waits, wall).expect("an overdue sign-off is not a missed hold");
}

#[test]
fn a_five_wait_report_names_the_refusal() {
    const TOO_MANY_WAITS: usize = 5;
    let waits = [(); TOO_MANY_WAITS].map(|()| step_wait());
    let finding = judge(&waits, BOUND).expect_err("the core admits only four reports per task");
    assert!(finding.contains(&format!("task {CHANGE}")), "{finding}");
    assert!(finding.contains("TooManyWaits"), "{finding}");
}

pub(super) fn tier_runner_bound(seed: u64) -> Result<(), String> {
    use super::tiers;
    use skein_fake_forge_domain::api::JobRequirements;

    let mut workflow = tiers::workflow(Box::new([]), true);
    workflow.requirements = Box::new([JobRequirements {
        job: b"browser".as_slice().into(),
        labels: Box::new([b"docker".as_slice().into()]),
        needs: Box::new([]),
    }]);
    let mut world = tiers::configured_world(seed, workflow);
    world.runner_labels(Some(Box::new([])));
    tiers::start_baseline(&mut world);
    let task = tiers::BASELINE;
    let mut at = None;
    for entry in 2_000..2_040 {
        tiers::step(&mut world, task, entry);
        if let [wait] = world.wait_report(task)
            && let WaitObject::Procedure { step: 504, .. } = wait.object
            && let ReportedBound::At { at: bound, then: AtBound::Hold } = wait.bound
        {
            at = Some(bound);
            break;
        }
    }
    let at = at.expect("the world kept the runner-wait report");
    let seconds = at.as_nanos().saturating_sub(world.wall().as_nanos()).div_ceil(1_000_000_000);
    world.run_for(seconds + 1);
    let mut held = false;
    for entry in 2_040..2_080 {
        if let top::TierDecision::Held { words } = tiers::step(&mut world, task, entry) {
            assert!(words.starts_with(b"Tier browser run 1 held after 4 minutes waiting for a runner"));
            held = true;
            break;
        }
    }
    assert!(held, "the runner bound held the tier");
    assert_eq!(world.wait_report(task), []);
    world.check()
}

fn adopted_world() -> World {
    let mut world = World::new(SEED);
    world.adopt();
    world
}

#[test]
fn a_held_answer_reports_its_dependency_and_the_blockers_since() {
    const PRODUCER: u64 = 52;
    const DEPENDENCY: u64 = 53;
    const QUESTION: u64 = 3;
    const MESSAGE_BYTES: usize = 128;
    const MESSAGE_ROOM: usize = 2;
    let mut world = adopted_world();
    world.hold_task(DEPENDENCY);
    world.hold_task(PRODUCER);
    let mut row = change_row();
    row.change.state = change::State::Producing { requested: true };
    row.change.since = world.wall();
    row.delegate = Some((PRODUCER, change::Delegate::Produce));
    row.questions.route = change::Route::Up;
    row.questions.open = Box::new([change::Open {
        asker: PRODUCER,
        number: QUESTION,
        line: b"Which branch?".as_slice().into(),
        words: b"Which branch?".as_slice().into(),
        person: None,
        stands: change::Stands::Asked,
    }]);
    world.event(top::Event::Change { row });
    world.run_for(1);

    // This world scripts jig's inbox and hands the admitted relay to the forge.
    let since = world.wall();
    let relayed = change::relay(
        &world.change(CHANGE).questions,
        &change::RelayHeard {
            revision: 1,
            amended: &[],
            message_bytes: MESSAGE_BYTES,
            asked: &[],
            answer: Some(change::RelayAnswer { question: QUESTION, words: b"main" }),
            can_ask: true,
            ended: &[],
            released: false,
            dependency: Some(DEPENDENCY),
            now: since,
        },
        &LIMITS.change_policy,
        MESSAGE_ROOM,
    );
    world.event(top::Event::Relayed { task: CHANGE, questions: relayed.questions });
    world.run_for(1);
    let [report] = world.wait_report(CHANGE) else { panic!("one wait for the held answer") };
    let record = reported_wait(CHANGE, report, report.since, LIMITS.waits, None);
    let things = List::from_boxed(Box::new([
        Thing { what: THING_HELD_ANSWER, number: QUESTION, owner: None },
        Thing { what: THING_TASK, number: DEPENDENCY, owner: None },
    ]));
    assert_eq!(record.kind, WaitKind::Step);
    assert_eq!(record.object, WaitObject::Procedure { step: CHANGE_PRODUCING, things });
    assert_eq!(record.since, since);
    assert_eq!(record.bound, Bound::None(Unbounded::Behind(DEPENDENCY)));
    world.check().expect("whole at the relay's quiet point");
}

pub(super) fn a_follow_outlasts_sign_off_and_keeps_watching_after_skip() {
    use super::follows;
    use skein_lib::Duration;

    const FOLLOW_TASK: u64 = 70;
    const QUIET: u64 = 25 * 3600;
    const FOLLOW_WATCHING: u32 = 402;
    const FOLLOW_OWNER: u32 = 403;
    const SKIP: &[u8] = b"not needed on the target";
    let mut world = follows::world(16);
    let mut row = follows::row(&world).clone();
    row.task = Some(FOLLOW_TASK);
    world.event(top::Event::Follow { row });
    let watching = world.wait_report(FOLLOW_TASK).to_vec();
    world.run_for(QUIET);
    world.check().expect("a quiet source does not hold a follow");
    let [report] = world.wait_report(FOLLOW_TASK) else { panic!("a standing report for the quiet source") };
    assert_eq!(report.object, WaitObject::Procedure { step: FOLLOW_WATCHING, things: List::with_capacity(0) });
    assert_eq!(report.bound, ReportedBound::None(Unbounded::Standing));
    assert_eq!(world.wait_report(FOLLOW_TASK), watching);

    let after = follows::push(&mut world, b"src/update.c", b"new work");
    let mut row = follows::row(&world).clone();
    let entry = row.queue.first_mut().expect("queued source landing");
    entry.change = Some(CHANGE);
    entry.state = top::FollowState::Ended(b"cancelled without landing".as_slice().into());
    // In this world the root is scripted: deliver its step marking the entry ended.
    let since = world.wall();
    world.event(top::Event::Follow { row });
    let [report] = world.wait_report(FOLLOW_TASK) else { panic!("one owner wait") };
    assert_eq!(
        report.object,
        WaitObject::Procedure {
            step: FOLLOW_OWNER,
            things: List::from_boxed(Box::new([Thing { what: 17, number: 4, owner: None }])),
        }
    );
    assert_eq!(report.since, since);
    let at = Wall::from_nanos(since.as_nanos() + LIMITS.waits.sign_off.as_nanos());
    assert_eq!(report.bound, ReportedBound::At { at, then: AtBound::Overdue });
    let overdue = Wall::from_nanos(at.as_nanos() + Duration::from_secs(1).as_nanos());
    world.run_until_wall(overdue);
    assert!(world.wall() > at);
    world.check().expect("only the overdue owner wait may stand past its bound");
    assert_eq!(
        world.wait_report(FOLLOW_TASK).first().expect("owner still owes a word").bound,
        ReportedBound::At { at, then: AtBound::Overdue }
    );

    let request = skein_lib::Token::new(73);
    let mut row = follows::row(&world).clone();
    let act = top::FollowAct::Skip { after, reason: SKIP.into() };
    world.event(top::Event::FollowAct {
        request,
        token: request,
        retention: Some(Duration::from_secs(60)),
        project: row.project,
        follow: row.follow,
        act: act.clone(),
        authorized: true,
    });
    row = follows::row(&world).clone();
    assert_eq!(row.pending.take(), Some(act));
    row.queue = Box::new([]);
    row.skips = Box::new([top::follows::FollowSkip { after, reason: SKIP.into() }]);
    world.event(top::Event::Follow { row });
    let [report] = world.wait_report(FOLLOW_TASK) else { panic!("skip restores the standing wait") };
    assert_eq!(report.bound, ReportedBound::None(Unbounded::Standing));
    assert_eq!(world.follow_lag(1).count, 0);
    assert!(!world.take_seen().iter().any(|r| matches!(r, top::Request::FollowStalled { task: FOLLOW_TASK, .. })));
}
