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
