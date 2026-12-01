//! The shared question reminder pace (jig/docs/design/domain/tasks/holdings.md, 6).
use super::*;
use skein_lib::Duration;

pub(super) const TICK: Duration = Duration::from_nanos(1);
pub(super) const PACE: Duration = Duration::from_secs(30 * 60);
pub(super) const BEFORE_PACE: Duration = Duration::from_nanos(PACE.as_nanos() - TICK.as_nanos());
const DELAY: Duration = Duration::from_secs(60);
const WATCH: u64 = 1;
const ENTRY: &[u8] = b"Question 1 is still open: answer it, or defer it naming what you wait for.";

pub(super) fn paced_reminder(world: &World) -> u64 {
    let number = assert_reminder(world, REQUESTER, QUESTION);
    let context = world.run_context(REQUESTER);
    let entry = context.inbox.iter().find(|word| word.number == number).expect("reminder offered");
    assert_eq!(entry.words.as_ref(), ENTRY);
    number
}

pub(super) fn wait_for_pace(world: &mut World) -> u64 {
    world.elapse(BEFORE_PACE);
    assert_idle_without_tries(world, REQUESTER);
    world.elapse(TICK);
    paced_reminder(world)
}

fn took_park_reminder() -> World {
    let mut world = parked();
    read_and_park_requester(&mut world, ATTEMPT);
    read_and_park_requester(&mut world, ATTEMPT + 1);
    world
}

#[test]
fn a_spent_park_reminder_returns_on_each_fence_mark() {
    let mut world = parked();
    read_and_park_requester(&mut world, ATTEMPT);
    let mut previous = paced_reminder(&world);
    for attempt in [ATTEMPT + 1, ATTEMPT + 2] {
        world.elapse(DELAY); // The next mark is the fence, not the making of the entry.
        read_and_park_requester(&mut world, attempt);
        assert_idle_without_tries(&world, REQUESTER);
        let next = wait_for_pace(&mut world);
        assert!(next > previous);
        previous = next;
    }
}

#[test]
fn a_live_watch_allows_a_reminder_from_the_hearing() {
    let mut world = goal_waits_for_a_live_asker();
    wait_for_pace(&mut world);
}

#[test]
fn simultaneously_owed_questions_share_one_paced_activation() {
    let mut world = pair_with_limits(false, &Limits { inbox_bytes: 2048, ..LIMITS });
    watch(&mut world, REQUESTER, WATCH, ASKER, true);
    for question in [QUESTION, LATER_QUESTION] {
        assert_eq!(message(&mut world, Party::Task(ASKER), REQUESTER, question, MessageKind::Question), Reply::Done);
    }
    read_and_park_requester(&mut world, ATTEMPT);
    let activations = world.activations(REQUESTER);
    assert_eq!(world.next_deadline(), Some(world.env.now.saturating_add(PACE)));
    world.elapse(PACE);
    assert_eq!(world.activations(REQUESTER), activations + 1);
    let first = assert_reminder(&world, REQUESTER, QUESTION);
    let second = assert_reminder(&world, REQUESTER, LATER_QUESTION);
    assert!(LATER_QUESTION < first && first < second);
    assert_eq!(world.contexts[&REQUESTER].inbox.len(), 2, "the activation carries both reminders");
}

#[test]
fn a_paced_reminder_waits_for_the_live_runs_park() {
    let mut world = goal_waits_for_a_live_asker();
    assert_eq!(message(&mut world, Party::Task(ASKER), REQUESTER, ANSWER, MessageKind::Words), Reply::Done);
    let attempt = ATTEMPT + 1;
    world.claim(REQUESTER, attempt);
    let relays = world.relays.clone();
    world.elapse(PACE);
    assert_eq!(world.relays, relays, "the live run hears no reminder");
    assert!(
        world
            .run_context(REQUESTER)
            .inbox
            .iter()
            .all(|word| word.kind != MessageKind::QuestionReminder { question: QUESTION })
    );
    read_run_inbox(&mut world, REQUESTER, attempt);
    world.terminal(REQUESTER, End::Parked);
    paced_reminder(&world);
}

#[test]
fn a_restored_alarm_uses_the_saved_fence_mark() {
    let mut world = took_park_reminder();
    world.env.wall = Wall::from_nanos(world.env.wall.as_nanos() + DELAY.as_nanos());
    world.restart();
    world.elapse(Duration::from_nanos(BEFORE_PACE.as_nanos() - DELAY.as_nanos()));
    assert_idle_without_tries(&world, REQUESTER);
    world.elapse(TICK);
    paced_reminder(&world);
}

#[test]
fn an_overdue_reminder_is_due_at_restore_without_waiting() {
    let mut world = took_park_reminder();
    world.env.wall = Wall::from_nanos(world.env.wall.as_nanos() + PACE.as_nanos() + TICK.as_nanos());
    world.restart();
    assert_eq!(world.next_deadline(), Some(world.env.now));
    world.elapse(Duration::ZERO);
    paced_reminder(&world);
}
