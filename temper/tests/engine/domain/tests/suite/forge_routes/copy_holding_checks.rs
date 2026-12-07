//! Checks shared by the repair and documents stories (temper/docs/design/domain/copies/holdings.md, 4–6).
use super::*;
use forge_top::{FindingHolding, HoldingState};
use skein_lib::Wall;

const PACE: Duration = Duration::from_secs(30 * 60);
const WHY: &str = "waiting for checks";

pub(super) struct Held {
    pub subject: String,
    pub record: fn(&World, u64) -> &FindingHolding,
}

impl Held {
    pub fn jig<'a>(&self, world: &'a World, task: u64) -> Option<&'a tasks::ConnectorHolding> {
        live_task(world, task).connector_holdings().iter().find(|hold| hold.subject.as_ref() == self.subject.as_bytes())
    }

    fn hear(&self, world: &mut World, run: &engine::Assignment) -> HoldingState {
        let holding = (self.record)(world, run.task);
        assert_eq!(holding.state, HoldingState::Delivered);
        assert!(self.jig(world, run.task).expect("jig has the offer").state.heard.is_none());
        world.scripted_read_inbox(run);
        let state = &(self.record)(world, run.task).state;
        let HoldingState::Heard { attempt, at } = *state else { panic!("the fence owes {}", self.subject) };
        assert_eq!(u64::from(attempt), run.attempt);
        assert_eq!((self.record)(world, run.task).due, None);
        let heard = self.jig(world, run.task).expect("jig keeps the owed holding").state.heard.expect("jig's receipt");
        assert_eq!((heard.attempt, heard.at), (attempt, at));
        state.clone()
    }

    pub fn reminders(&self, world: &mut World, run: &engine::Assignment) {
        // Take each reminder at the same clock instant as its wake. The park's
        // reminder leaves the hearing's mark unchanged, and the next one moves it.
        world.tick_interval = Duration::ZERO;
        let owed = self.hear(world, run);
        park(world, run);
        let park_reminder = self.reminder(world, run.task);
        let mut run = self.take_reminder(world, run, park_reminder);
        let mut previous = park_reminder;
        let HoldingState::Heard { at: mut mark, .. } = owed else { unreachable!("fence heard the holding") };
        for round in 0..2 {
            if round == 1 {
                // Leave the second paced entry pending, with no worker to claim it
                // during the teardown's restart comparison.
                disconnect(world);
            }
            assert_eq!(self.jig(world, run.task).expect("still owed").state.mark, Some(mark));
            let due = plus(mark, PACE);
            at(world, Wall::from_nanos(due.as_nanos() - 1));
            assert_eq!(live_task(world, run.task).phase, tasks::Phase::Active(tasks::Active::Idle));
            assert_eq!(self.jig(world, run.task).expect("still owed").state.reminder, None);
            at(world, due);
            let reminder = self.reminder(world, run.task);
            assert!(reminder > previous, "a new entry at each pace");
            let inbox = &live_task(world, run.task).inbox;
            assert!(inbox.iter().all(|word| !word.words.starts_with(b"You hold ")), "no copy backstop signal");
            assert_eq!((self.record)(world, run.task).state, owed);
            let entry = projected(world, run.task, reminder);
            self.assert_reminder(&entry);
            if round == 0 {
                run = self.take_reminder(world, &run, reminder);
                previous = reminder;
                mark = due;
            } else {
                assert_eq!(live_task(world, run.task).phase, tasks::Phase::Active(tasks::Active::Due));
            }
        }
    }

    fn reminder(&self, world: &World, task: u64) -> u64 {
        self.jig(world, task).expect("still owed").state.reminder.expect("jig numbered a reminder")
    }

    fn take_reminder(&self, world: &mut World, before: &engine::Assignment, number: u64) -> engine::Assignment {
        let run = next_run(world, before);
        let entry = run.messages.iter().find(|item| item.number == number).expect("reminder offered at the wake");
        self.assert_reminder(entry);
        world.scripted_read_inbox(&run);
        let holding = self.jig(world, run.task).expect("still owed");
        assert_eq!(holding.state.reminder, None, "the reminder was taken at the fence");
        park(world, &run);
        run
    }

    fn assert_reminder(&self, word: &tasks::Word) {
        assert_eq!(word.kind, tasks::MessageKind::HoldingReminder);
        assert!(word.eligible);
        assert_eq!(
            word.words.as_ref(),
            format!("You heard {} and left it: settle it or defer it.", self.subject).as_bytes()
        );
    }

    pub fn defer_met(&self, world: &mut World, run: &engine::Assignment, handover: Option<u64>) {
        let owed = self.hear(world, run);
        let watched = handover.unwrap_or_else(|| super::finding_deferrals::watch_delegate(world, run));
        self.defer(world, run, watched, &owed);
        park(world, run);
        disconnect(world);
        at(world, plus(world.env.wall, PACE));
        let jig = self.jig(world, run.task).expect("deferred on jig's side");
        assert!(jig.state.reminder.is_none());
        assert_eq!(live_task(world, run.task).phase, tasks::Phase::Active(tasks::Active::Idle));
        if handover.is_some() {
            world.renew_sign_in();
            super::cancel_task(world, watched);
        } else {
            super::finding_deferrals::finish_watch(world, watched);
        }
        let jig = self.jig(world, run.task).expect("jig keeps the holding");
        let met = jig.state.deferral.as_ref().and_then(|defer| defer.met).expect("numbered met entry");
        assert_eq!((self.record)(world, run.task).state, owed, "forge receives deferral_ended when met");
        assert_eq!(live_task(world, run.task).phase, tasks::Phase::Active(tasks::Active::Due));
        let entry = projected(world, run.task, met);
        assert_eq!(entry.kind, tasks::MessageKind::HoldingMet);
        assert!(entry.eligible);
        assert!(entry.words.starts_with(format!("Your deferral of {} is met: ", self.subject).as_bytes()));
    }

    pub fn defer_dead(&self, world: &mut World, run: &engine::Assignment) {
        let owed = self.hear(world, run);
        self.defer(world, run, run.task, &owed);
        let jig = self.jig(world, run.task).expect("the deferred holding");
        let since = jig.state.deferral.as_ref().expect("live deferral").since;
        let expires = plus(since, Duration::from_secs(6 * 60 * 60));
        at(world, Wall::from_nanos(expires.as_nanos() - 1));
        assert!(self.jig(world, run.task).expect("the deferred holding").state.deferral.is_some());
        at(world, expires);
        let jig = self.jig(world, run.task).expect("jig keeps the owed holding");
        assert!(jig.state.deferral.is_none());
        assert_eq!((self.record)(world, run.task).state, owed, "forge receives deferral_ended when dead");
    }

    fn defer(&self, world: &mut World, run: &engine::Assignment, task: u64, owed: &HoldingState) {
        // Only a kept worker contract decodes a time and reaches the deferral refusal.
        let too_late = plus(world.env.wall, Duration::from_secs(7 * 60 * 60));
        let subject = &self.subject;
        let timed = format!(
            r#"{{"form":"defer","holding":"{subject}","words":"{WHY}","until":{{"at":{}}}}}"#,
            too_late.as_nanos()
        );
        let (error, words) = question_deferrals::host_write_for_contract(world, run, b"message", timed, 1, 28);
        assert_eq!(
            (error, words.as_ref()),
            (true, b"Refused: until at: a deferral waits for an answer or a task's end, never a time".as_slice())
        );
        assert_eq!(&(self.record)(world, run.task).state, owed);
        assert!(self.jig(world, run.task).expect("still owed").state.deferral.is_none());

        let (error, words) = self.defer_until(world, run, &format!(r#"{{"task":{task}}}"#), 2);
        assert_eq!((error, words.as_ref()), (false, format!("{} deferred", self.subject).as_bytes()));
        let holding = (self.record)(world, run.task);
        let expected = tasks::DeferUntil::Task { task };
        assert_eq!(holding.state, HoldingState::Deferred { until: expected, words: WHY.as_bytes().into() });
        assert_eq!(holding.due, None);
        let jig = self.jig(world, run.task).expect("deferral's jig holding");
        let defer = jig.state.deferral.as_ref().expect("jig admitted the deferral");
        assert_eq!((defer.until, defer.words.as_ref()), (expected, WHY.as_bytes()));
        assert!(defer.condition.is_some(), "the deferral installed a watch");
    }

    fn defer_until(
        &self,
        world: &mut World,
        run: &engine::Assignment,
        until: &str,
        position: u32,
    ) -> (bool, Box<[u8]>) {
        let subject = &self.subject;
        let input = format!(r#"{{"form":"defer","holding":"{subject}","words":"{WHY}","until":{until}}}"#);
        question_deferrals::host_write(world, run, b"message", input, position)
    }
}

fn projected(world: &World, task: u64, number: u64) -> tasks::Word {
    let core = jig_domain_core::test_access::core(world.root.test_engine());
    let context = core.tasks.task_context(task).expect("live holder context");
    context.inbox.into_vec().into_iter().find(|word| word.number == number).expect("holding entry on the holder's read")
}

fn disconnect(world: &mut World) {
    world.send(protocol::lost(Token::new(7)));
    world.until(Until::Ready);
}

fn park(world: &mut World, run: &engine::Assignment) {
    park_after_turn(world, run, run.messages.last().map(|word| word.number), live_task(world, run.task).turn());
    world.until(Until::Ready);
}

fn next_run(world: &mut World, before: &engine::Assignment) -> engine::Assignment {
    for _ in 0..96 {
        if let Some(run) = world.assigned.iter().find(|run| run.task == before.task && run.attempt > before.attempt) {
            return run.clone();
        }
        world.tick();
    }
    let core = jig_domain_core::test_access::core(world.root.test_engine());
    let worker = core.fleet.channel_worker(Token::new(7));
    panic!(
        "no run after {}.{} at {:?}: {:?}, worker {worker:?}",
        before.task,
        before.attempt,
        world.env.wall,
        live_task(world, before.task).phase
    );
}

pub(super) fn at(world: &mut World, when: Wall) {
    let interval = world.tick_interval;
    world.tick_interval = Duration::ZERO;
    world.jump(Duration::from_nanos(when.as_nanos() - world.env.wall.as_nanos()));
    world.until(Until::Ready);
    world.tick_interval = interval;
}

pub(super) fn plus(wall: Wall, duration: Duration) -> Wall {
    Wall::from_nanos(wall.as_nanos() + duration.as_nanos())
}
