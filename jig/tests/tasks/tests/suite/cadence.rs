//! A standing task’s scheduled turns (jig/docs/design/domain/tasks/cadence.md, 3 and 5).
use super::standing_lifecycle::{cancel, read, standing};
use jig_core_kit::{fixtures, stories::per_wake as story, world::World as CoreWorld};
use jig_domain_contract::{
    ops::{Batch, Op},
    requests::ApplicationScope,
};
use jig_domain_people as people;
use jig_domain_tasks::{self as tasks, Accepted, Active, Cadence, End, EndedBy, MessageKind, Party, Phase, Reasons};
use jig_tasks_world::{LIMITS, Reply, World};
use skein_lib::{Civil, Duration, Time, Wall};

const SEED: u64 = 864;
const DAY: Duration = Duration::from_secs(24 * 3_600);
const WEEK: Duration = Duration::from_secs(7 * 24 * 3_600);
const TASK: u64 = 1;
const PERSON: u64 = 1;
const CHARTER: u32 = 2;

fn december(day: u8, hour: u64) -> Wall {
    let midnight = Civil { year: 2026, month: 12, day }.wall().expect("December 2026");
    Wall::from_nanos(midnight.as_nanos() + Duration::from_secs(hour * 3_600).as_nanos())
}

fn weekly() -> Cadence {
    Cadence { anchor: december(7, 6), period: WEEK }
}

fn span(from: Wall, to: Wall) -> Duration {
    Duration::from_nanos(to.as_nanos() - from.as_nanos())
}

fn batch(world: &CoreWorld) -> Box<[people::Member]> {
    let intent = fixtures::chat(world, 1, b"keep watch".as_slice().into());
    let Some(Op::Create { batch: Batch::People(mut batch) }) = intent.ops.into_boxed().into_iter().next() else {
        unreachable!("create fixture");
    };
    let member = &mut batch[0];
    member.executor = people::TaskExecutor::Agent { charter: CHARTER };
    member.flags.conversation = false;
    member.flags.ended_by = people::EndedBy::Standing;
    member.authority.spend = 60;
    member.budget = people::Budget::Named;
    member.cadence = Some(weekly());
    batch
}

fn create(world: &mut CoreWorld, key: u8, batch: Box<[people::Member]>) {
    fixtures::ask(
        world,
        key,
        people::PartyIntent::one(ApplicationScope::Project(1), Op::Create { batch: Batch::People(batch) }),
    );
}

#[test]
fn weekly_turns_select_the_cadence_part_and_offer_its_message() {
    const CADENCE_INSTRUCTIONS: &[u8] = b"Write the weekly report.";
    const JOINED: &[u8] = b"S\n\nWrite the weekly report.";
    let made = december(8, 0);
    let mut setup = story::setup(SEED, false);
    setup.clock = Some((Time::ZERO, made));
    let charter = &mut setup.configuration.as_mut().expect("charters").core.defaults.charters[1];
    charter.parts =
        Box::new([jig_domain_core::CharterPart { on: Reasons::CADENCE, instructions: CADENCE_INSTRUCTIONS.into() }]);
    let mut world = CoreWorld::new(setup);
    let caller = fixtures::run(&world);
    story::park(&mut world, caller, None);
    let batch = batch(&world);
    create(&mut world, 90, batch);
    let Some(people::Reply::Outcome(people::Outcome::Created { first: task, .. })) = world.people_answers.last() else {
        panic!("standing batch not made: {:?}", world.people_answers.last());
    };
    let task = *task;
    let row = fixtures::live_row(&world, task);
    assert_eq!(row.cadence().expect("weekly cadence").last_turn, made);
    assert_eq!(world.assigned.as_ref().expect("first assignment").run.policy.instructions.as_ref(), b"S");
    let initial = (task, row.attempt);
    story::park_on_wakes(&mut world, initial, None);

    let mut previous = made;
    for turn in [december(14, 6), december(21, 6)] {
        let early = Wall::from_nanos(turn.as_nanos() - 1);
        world.advance(span(previous, early));
        assert_eq!(fixtures::live_row(&world, task).phase, Phase::Active(Active::Idle));
        world.advance(Duration::from_nanos(1));
        let row = fixtures::live_row(&world, task);
        assert_eq!(row.cadence().expect("weekly cadence").last_turn, turn);
        assert_eq!(row.run().expect("agent run").reasons, Reasons::CADENCE);
        assert_eq!(row.offered(), Reasons::CADENCE);
        let [message] = row.inbox.as_ref() else { panic!("one cadence message: {:?}", row.inbox) };
        assert_eq!(message.kind, MessageKind::Cadence { turn });
        let assignment = world.assigned.as_ref().expect("cadence assignment");
        assert_eq!(assignment.task, task);
        assert_eq!(assignment.run.policy.instructions.as_ref(), JOINED);
        assert_eq!(
            world.assignment_transcripts.last().expect("cadence transcript").messages.as_ref(),
            std::slice::from_ref(message)
        );
        let run = (task, row.attempt);
        let fence = Some(message.number);
        story::turn(&mut world, run, fence);
        story::park_on_wakes(&mut world, run, fence);
        previous = turn;
    }
}

fn parked_weekly() -> World {
    parked_with(&LIMITS, true)
}

fn parked_with(limits: &tasks::Limits, timers: bool) -> World {
    let mut world = World::new(SEED, *limits);
    world.env.wall = december(8, 0);
    let mut member = standing();
    member.cadence = Some(weekly());
    member.wake.timers = timers;
    assert_eq!(world.make(Party::Person(PERSON), vec![member]), Reply::Made(vec![TASK]));
    park(&mut world, 1);
    world
}

fn park(world: &mut World, attempt: u64) {
    world.claim(TASK, attempt);
    read(world);
    assert_eq!(world.terminal(TASK, End::Parked), Reply::Acknowledged(Accepted::New));
    assert_eq!(world.record(TASK).phase, Phase::Active(Active::Idle));
}

fn move_while_stopped(world: &mut World, wall: Wall) {
    world.env.now = world.env.now.saturating_add(span(world.env.wall, wall));
    world.env.wall = wall;
    world.restart();
    world.elapse(Duration::ZERO);
}

fn last_turn(world: &World) -> Wall {
    world.record(TASK).cadence().expect("weekly cadence").last_turn
}

#[test]
fn a_turn_reached_but_not_committed_before_stop_wakes_once_on_restore() {
    let mut world = parked_weekly();
    let made = last_turn(&world);
    let turn = december(14, 6);
    world.stage_elapse(span(made, turn));
    assert!(
        world.staged_requests().iter().any(|request| {
            matches!(request, tasks::Request::Save { record: tasks::Stored::Live(row) }
            if row.cadence().expect("weekly cadence").last_turn == turn
                && row.inbox.iter().any(|word| word.kind == MessageKind::Cadence { turn }))
        }),
        "the message and turn are staged together"
    );
    assert_eq!(last_turn(&world), made);
    assert_eq!(world.activations(TASK), 1, "uncommitted wake stayed inside its decision");
    world.restart();
    assert_eq!(last_turn(&world), made);
    world.elapse(Duration::ZERO);
    assert_eq!(last_turn(&world), turn);
    assert_eq!(world.activations(TASK), 2);
    assert_eq!(world.record(TASK).inbox[0].kind, MessageKind::Cadence { turn });
    park(&mut world, 2);
    world.elapse(Duration::ZERO);
    assert_eq!(world.activations(TASK), 2);
    cancel(&mut world);
}

#[test]
fn a_committed_turn_is_not_replayed_after_restore() {
    let mut world = parked_weekly();
    let turn = december(14, 6);
    world.elapse(span(world.env.wall, turn));
    assert_eq!(world.activations(TASK), 2);
    park(&mut world, 2);
    move_while_stopped(&mut world, turn);
    assert_eq!(world.activations(TASK), 2);
    assert_eq!(last_turn(&world), turn);
    assert!(world.record(TASK).inbox.is_empty());
    cancel(&mut world);
}

#[test]
fn several_missed_turns_wake_once_for_the_latest_and_keep_the_phase() {
    let mut world = parked_weekly();
    let restore = december(29, 0); // The 14th, 21st and 28th all passed while stopped.
    let latest = december(28, 6);
    let january = Civil { year: 2027, month: 1, day: 4 }.wall().expect("January 2027");
    let next = Wall::from_nanos(january.as_nanos() + Duration::from_secs(6 * 3_600).as_nanos());
    move_while_stopped(&mut world, restore);
    assert_eq!(world.activations(TASK), 2);
    assert_eq!(last_turn(&world), latest);
    let [message] = world.record(TASK).inbox.as_ref() else { panic!("one coalesced wake") };
    assert_eq!(message.kind, MessageKind::Cadence { turn: latest });
    let due = world.env.now.checked_add(span(restore, next));
    assert_eq!(world.next_deadline(), due);
    park(&mut world, 2);
    cancel(&mut world);
}

#[test]
fn a_quiet_cadence_keeps_one_reserved_inbox_slot_and_merges_later_turns() {
    const ONLY_SLOT: u32 = 1;
    let mut world = parked_with(&tasks::Limits { run_inbox: ONLY_SLOT, inbox_messages: ONLY_SLOT, ..LIMITS }, false);
    let reply_to = world.to();

    world.send(tasks::Event::Message {
        reply_to,
        project: 1,
        operation: tasks::Message {
            task: TASK,
            word: tasks::Word {
                forced: false,
                number: 1,
                from: Party::Person(PERSON),
                kind: MessageKind::Words,
                words: b"check now".as_slice().into(),
                at: world.env.wall,
                hits: 1,
                eligible: false,
                each: false,
                passed: None,
            },
        },
    });
    assert!(
        matches!(world.replies.last_key_value(), Some((_, Reply::Refused(problem))) if problem.why == tasks::Refusal::Busy)
    );
    assert!(world.record(TASK).inbox.is_empty());
    for (hits, turn) in [(1, december(14, 6)), (2, december(21, 6))] {
        world.elapse(span(world.env.wall, turn));
        let [message] = world.record(TASK).inbox.as_ref() else { panic!("one reserved cadence notice") };
        assert_eq!((message.kind.clone(), message.hits), (MessageKind::Cadence { turn }, hits));
        assert_eq!(world.activations(TASK), 1, "timer policy keeps the standing task idle");
    }
    world.restart();
    assert_eq!(world.record(TASK).inbox.len(), 1);
    cancel(&mut world);
}

#[test]
fn a_batch_refuses_a_cadence_on_nonstanding_work_or_outside_the_period_bounds() {
    const HOUR: u64 = 3_600_000_000_000;
    const LONGEST: u64 = 366 * 24 * HOUR;
    let mut world = CoreWorld::new(story::setup(SEED, false));
    for (key, ended_by, nanos) in
        [(90, EndedBy::Result, HOUR), (91, EndedBy::Standing, HOUR - 1), (92, EndedBy::Standing, LONGEST + 1)]
    {
        let mut batch = batch(&world);
        batch[0].flags.ended_by =
            if ended_by == EndedBy::Standing { people::EndedBy::Standing } else { people::EndedBy::Result };
        batch[0].cadence.as_mut().expect("cadence fixture").period = Duration::from_nanos(nanos);
        let live = world
            .store
            .rows
            .keys()
            .filter(|key| matches!(key, jig_test_domain::Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(_)))))
            .count();
        create(&mut world, key, batch);
        fixtures::refusal(&world, people::Refusal::NotWellFormed { at: 0, why: people::Malformed::Cadence });
        assert_eq!(
            world
                .store
                .rows
                .keys()
                .filter(|key| matches!(
                    key,
                    jig_test_domain::Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(_)))
                ))
                .count(),
            live
        );
    }
}

fn daily() -> Cadence {
    Cadence { anchor: december(7, 9), period: DAY }
}

fn amend_at(world: &mut World, wall: Wall, cadence: Option<Cadence>) -> Reply {
    world.elapse(span(world.env.wall, wall));
    let message = world.record(TASK).last_message + 1;
    jig_tasks_world::response(world, |reply_to| tasks::Event::Amend {
        reads_project: false,
        operation: tasks::Amend {
            funder: None,
            task: TASK,
            message,
            stop_run: false,
            amendment: Box::new(tasks::Amendment {
                wake_mark: None,
                cadence,
                name: None,
                tracked: None,
                addressed: None,
                instructions: None,
                release: None,
                spec: None,
                wake: None,
                dependencies: None,
                authority: None,
                llm: None,
                reason: b"change the report schedule".as_slice().into(),
            }),
        },
        places: Box::new([]),
        reply_to,
        by: Party::Person(PERSON),
    })
}

#[test]
fn a_replacement_counts_from_the_decision_and_retires_the_old_alarm() {
    let mut world = parked_weekly();
    let decision = december(9, 12);
    assert_eq!(amend_at(&mut world, decision, Some(daily())), Reply::Done);
    assert_eq!(world.record(TASK).cadence(), Some(tasks::CadenceState { cadence: daily(), last_turn: decision }));
    park(&mut world, 2); // The amendment's own message, not a cadence turn.
    let next = december(10, 9);
    assert_eq!(world.next_deadline(), world.env.now.checked_add(span(decision, next)));
    for (attempt, day) in (3..).zip(10..=13) {
        let turn = december(day, 9);
        world.elapse(span(world.env.wall, turn));
        let [notice] = world.record(TASK).inbox.as_ref() else { panic!("one cadence message") };
        assert_eq!(notice.kind, MessageKind::Cadence { turn });
        park(&mut world, attempt);
    }
    let wakes = world.activations(TASK);
    world.elapse(span(world.env.wall, december(14, 6)));
    assert_eq!(world.activations(TASK), wakes);
    assert_eq!(last_turn(&world), december(13, 9));
    cancel(&mut world);
}

#[test]
fn an_amendment_without_cadence_keeps_its_turn_and_alarm() {
    let mut world = parked_weekly();
    let state = world.record(TASK).cadence();
    let due = world.next_deadline();
    assert_eq!(amend_at(&mut world, december(9, 12), None), Reply::Done);
    park(&mut world, 2);
    assert_eq!((world.record(TASK).cadence(), world.next_deadline()), (state, due));
    cancel(&mut world);
}

#[test]
fn malformed_cadence_amendments_leave_the_task_unchanged() {
    const SHORT: Duration = Duration::from_secs(3_599);
    const LONG: Duration = Duration::from_secs(367 * 24 * 3_600);
    for (ending, period) in [(EndedBy::Result, WEEK), (EndedBy::Standing, SHORT), (EndedBy::Standing, LONG)] {
        let mut world = World::new(SEED, LIMITS);
        world.env.wall = december(8, 0);
        let mut member = standing();
        member.flags.ended_by = ending;
        if ending == EndedBy::Standing {
            member.cadence = Some(weekly());
        }
        assert_eq!(world.make(Party::Person(PERSON), vec![member]), Reply::Made(vec![TASK]));
        let old = world.record(TASK).clone();
        let due = world.next_deadline();
        let replacement = Cadence { anchor: daily().anchor, period };
        let decision = world.env.wall;
        assert!(matches!(amend_at(&mut world, decision, Some(replacement)), Reply::Refused(problem)
            if problem.why == tasks::Refusal::Cadence));
        assert_eq!(world.record(TASK), &old);
        assert_eq!(world.next_deadline(), due);
    }
}
