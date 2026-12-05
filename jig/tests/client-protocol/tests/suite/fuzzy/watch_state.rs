//! Level-triggered watches over native HTTP (jig/docs/design/client/domain/contract/watches.md, 1.2).
use jig_client::{Answered, Ask, Asker, Handle, Key, Latest, Link, Outcome, Readable, State, Watchable, contract as c};
use jig_client_protocol_world::{client::Story, fixtures};
use jig_domain_core::{MadePart, PartFailure, PartsAsk};
use skein_lib::{Duration, List, Rng};
use skein_world::{sweep::cases, this_test};
use std::convert::Infallible;

mod referee;
use referee::Referee;

const FIRST_SEED: u64 = 13_900;
const SEEDS: u64 = 8;
const WAIT: Duration = Duration::from_secs(1);
const COMMITS: u32 = 10;
const REPORT_MAX: u32 = 2 * jig_domain_tasks::REPORT_FLOOR;
// Split HTTP's 1024-byte chunks without spending ~64 fragments on each one.
const WIRE_FRAGMENT: usize = 512;
const PROJECT: u32 = fixtures::PROJECT;
const ROOT: u64 = fixtures::FIRST_QUERY_TASK;
const OTHER: u64 = fixtures::SECOND_QUERY_TASK;
const HANDLES: [Handle; 6] = [handle(1), handle(2), handle(3), handle(4), handle(5), handle(6)];
const TASK: usize = 0;
const TREE: usize = 1;
const QUERY: usize = 2;
const WHOLE_INBOX: usize = 3;
const PROJECT_INBOX: usize = 4;
const ME: usize = 5;

const fn handle(number: u64) -> Handle {
    Handle { asker: Asker::JIG, number }
}

fn parts() -> List<c::PartAsk> {
    List::from_boxed(Box::new([c::PartAsk { owner: 7, kind: 1, version: 12 }]))
}

fn query() -> c::TaskQuery {
    c::TaskQuery { parts: parts(), ..fixtures::task_query(PROJECT) }
}

fn subjects() -> [c::Subject; 6] {
    [
        c::Subject::Task { task: ROOT },
        c::Subject::Tree { task: ROOT, window: 2 },
        c::Subject::Tasks { query: query(), window: 2 },
        c::Subject::Inbox { project: None, window: 2, parts: List::with_capacity(0) },
        c::Subject::Inbox { project: Some(PROJECT), window: 2, parts: parts() },
        c::Subject::Me,
    ]
}

fn text(words: &[u8]) -> c::Text {
    c::Text::new(words.into(), 32).expect("bounded fixture text")
}

fn amend(task: u64, tracking: c::Tracking) -> c::Ask {
    c::Ask::Amend {
        project: PROJECT,
        task,
        revision: None,
        change: Box::new(c::Amendment { tracked: Some(tracking), ..fixtures::tracked_amendment(0) }),
        reason: text(b"refresh work order"),
    }
}

fn part_value(task: u64, generation: u32) -> [u8; 8] {
    (task ^ (u64::from(generation) << 32)).to_le_bytes()
}

struct World {
    story: Story,
    judge: Referee,
    rng: Rng,
    generation: u32,
    request: u64,
}

impl World {
    fn start(seed: u64) -> Self {
        let mut story = Story::person_parts(seed, |limits| {
            limits.engine.people.requests = COMMITS;
            limits.engine.tasks.result_bytes = REPORT_MAX;
            limits.engine.views.watchers_per_party = 2 * u32::try_from(HANDLES.len()).expect("watch count");
        });
        story.fragments_up_to(WIRE_FRAGMENT);
        story.trace_watches(Box::new(HANDLES));
        story.watch(HANDLES[ME], Watchable::Jig(c::Subject::Me));
        story.sign_in();
        assert!(story.run_until(|s| s.client.link().state == Link::Live, WAIT), "seed {seed}: sign in");
        let mut world = Self { story, judge: Referee::new(seed), rng: Rng::new(seed), generation: 1, request: 0 };
        world.check();
        world.judge.digest(&world.story, ME);
        let mut tasks = fixtures::person_tasks();
        let mut reports =
            skein_world::streams::Streams::new(seed).rng(skein_world::streams::Stream::Workload, "report bounds");
        for task in tasks.iter_mut() {
            task.executor = c::Executor::Person(c::PersonAddress::Party(fixtures::FIRST_OWNER));
            let words =
                u32::try_from(reports.between(u64::from(jig_domain_tasks::REPORT_FLOOR), u64::from(REPORT_MAX)))
                    .expect("report bound draw");
            task.contract = c::NewContract::Report { words };
            task.dependencies.truncate(0);
        }
        assert!(matches!(
            world.commit(c::Ask::Create { project: PROJECT, tasks }),
            c::DocumentOutcome::Created { first: ROOT, last: OTHER, .. }
        ));
        let mut openings: Vec<_> = HANDLES.into_iter().zip(subjects()).take(ME).collect();
        while !openings.is_empty() {
            let index = usize::try_from(world.rng.between(0, skein_lib::length::len_u64(openings.len() - 1)))
                .expect("watch index");
            let (handle, subject) = openings.swap_remove(index);
            world.story.watch(handle, Watchable::Jig(subject));
        }
        world.drain();
        world.quiet();
        world.parts_current();
        world
    }

    fn commit(&mut self, ask: c::Ask) -> c::DocumentOutcome {
        self.request += 1;
        let key = Key { asker: Asker::JIG, number: self.request };
        self.story.send(key, Ask::Jig(Box::new(ask)));
        let seed = self.judge.seed;
        assert!(self.story.run_until(|s| !s.answered(key).is_empty(), WAIT), "seed {seed}: commit {key:?}");
        self.check();
        let answers = self.story.answered(key);
        let [Outcome::Answered(Answered::Jig(c::Answer::Done(c::Outcome::Document(answer))))] = answers.as_slice()
        else {
            panic!("seed {seed}: commit {key:?}: {answers:?}")
        };
        answer.clone()
    }

    fn change_task(&mut self, base: u32, words: bool) {
        let priority = base + u32::try_from(self.rng.between(0, 7)).expect("priority draw");
        let mut ask = amend(ROOT, c::Tracking::Tracked { priority });
        if words {
            let c::Ask::Amend { change, revision, .. } = &mut ask else { unreachable!("amendment") };
            let Latest::Jig(c::Delivery::Task(task)) = self.held(TASK) else { panic!("task document") };
            *revision = Some(task.spec_revision);
            change.spec = Some(c::Specification {
                words: text(format!("Work at {priority}").as_bytes()),
                parameters: List::with_capacity(0),
                inputs: List::with_capacity(0),
                asks: false,
            });
        }
        assert_eq!(self.commit(ask), c::DocumentOutcome::Amended { task: ROOT });
    }

    fn rename(&mut self, name: c::Text) {
        assert_eq!(
            self.commit(c::Ask::Rename { project: PROJECT, name }),
            c::DocumentOutcome::Renamed { project: PROJECT }
        );
    }

    fn finish_need(&mut self) {
        let Latest::Jig(c::Delivery::Inbox(inbox)) = self.held(WHOLE_INBOX) else { panic!("inbox with open needs") };
        let row = inbox.needs.iter().find(|row| row.task_number() == OTHER).expect("second need");
        let Some(c::Card::PersonTask(card)) = &row.card else { panic!("person task card") };
        let on =
            c::AnswerOn::Person { task: OTHER, revision: card.revision, answer: c::PersonAnswer::Words(text(b"done")) };
        assert_eq!(
            self.commit(c::Ask::Answer { project: PROJECT, on }),
            c::DocumentOutcome::PersonAnswered { task: OTHER }
        );
    }

    fn check(&mut self) {
        self.judge.observe(self.story.take_watch_traffic());
    }

    fn take_ask(&mut self) -> (u16, PartsAsk) {
        let ask = self.story.part_ask(WAIT).unwrap_or_else(|| panic!("seed {}: parts ask", self.judge.seed));
        self.check();
        ask
    }

    fn answer(&mut self, (connector, ask): (u16, PartsAsk), busy: bool) {
        let mut answer = jig_test_domain::parts::make(&ask);
        assert_eq!(ask.kinds.len(), 1, "ask names owner 7's records part");
        assert_eq!(connector, 1);
        for (row, part) in ask.rows.iter().zip(answer.iter_mut()) {
            assert!(matches!(part, MadePart::Made(_)), "owner 7 makes this part");
            *part = if busy {
                MadePart::Failed(PartFailure::Busy)
            } else {
                MadePart::Made(Box::from(part_value(row.chip.number, self.generation)))
            };
        }
        self.story.answer_parts(connector, ask.token, answer);
    }

    fn drain(&mut self) {
        // Schedule only asks already released, without advancing the clock or
        // making a missing retry more likely to pass by marking anything else.
        for _ in 0..32 {
            let ask = self.story.part_ask(Duration::ZERO);
            self.check();
            let Some(ask) = ask else { return };
            self.answer(ask, false);
        }
        panic!("seed {}: making did not settle", self.judge.seed);
    }

    fn ready(story: &Story) -> bool {
        story.watches_quiet()
            && HANDLES.iter().all(|h| story.client.document(*h).is_some_and(|d| d.state == State::Live))
    }

    #[track_caller]
    fn quiet(&mut self) {
        let quiet = self.story.run_until(Self::ready, WAIT);
        self.check();
        assert!(
            quiet,
            "seed {}: watches not quiet; link {:?}, handles {:?}, deliveries taken {}",
            self.judge.seed,
            self.story.client.link().state,
            HANDLES.map(|h| self.story.client.document(h).map(|d| d.state)),
            self.story.deliveries_taken(),
        );
        self.judge.quiet(&self.story);
    }

    fn held(&self, slot: usize) -> &Latest {
        self.story.client.document(HANDLES[slot]).and_then(|d| d.latest).expect("watch holds a document")
    }

    fn parts_current(&self) {
        let Latest::Jig(c::Delivery::Tasks(tasks)) = self.held(QUERY) else { panic!("task list") };
        let Latest::Jig(c::Delivery::Inbox(inbox)) = self.held(PROJECT_INBOX) else { panic!("project inbox") };
        assert!(!tasks.rows.is_empty() && !inbox.needs.is_empty());
        let rows = tasks.rows.iter().map(|row| (row.chip.task, &row.parts));
        let needs = inbox.needs.iter().map(|row| (row.task_number(), &row.parts));
        for (task, parts) in rows.chain(needs) {
            let [c::RowPart::Value(part)] = parts.as_slice() else { panic!("made part for {task}: {parts:?}") };
            assert_eq!((part.family, part.version), (7, 12));
            assert_eq!(
                part.bytes.as_ref(),
                &part_value(task, self.generation),
                "seed {}: task {task}'s part",
                self.judge.seed
            );
        }
    }

    fn mark_during_equal_making(&mut self) {
        let before = self.judge.wholes(QUERY);
        // A commit on the untracked need marks the tracked query, whose
        // only row is unchanged. Leave both makes open across a real change.
        assert_eq!(self.commit(amend(OTHER, c::Tracking::Untracked)), c::DocumentOutcome::Amended { task: OTHER });
        let equal = self.take_ask();
        let inbox = self.take_ask();
        self.change_task(10, true);
        self.answer(equal, false);
        self.answer(inbox, false);
        let next = self.take_ask();
        assert_eq!(self.judge.wholes(QUERY), before, "equal making not sent");
        self.answer(next, false);
        self.drain();
        self.quiet();
        assert_eq!(self.judge.wholes(QUERY), before + 1, "mark survived the equal making");
    }

    fn core_busy(&mut self) {
        let mut held = Vec::new();
        for slot in 0..fixtures::owner_limits().engine.load_slots {
            self.story.read(
                handle(10 + u64::from(slot)),
                Readable::Jig(c::Read::Tasks { query: query(), live: None, ended: None }),
            );
            held.push(self.take_ask());
        }
        let before = self.judge.busy();
        self.generation += 1;
        self.change_task(20, true);
        assert!(self.story.part_ask(Duration::ZERO).is_none(), "all core slots still held by reads");
        self.check();
        assert!(self.judge.busy() > before, "a changed document carried core-busy parts");
        for ask in held {
            self.answer(ask, false);
        }
        self.drain();
        self.quiet();
        self.parts_current();
        self.finish_need();
        self.drain();
        self.quiet();
    }

    fn connector_busy(&mut self) {
        self.generation += 1;
        self.story.mark_parts(1, ROOT);
        let first = self.take_ask();
        let second = self.take_ask();
        let before = (self.judge.wholes(QUERY), self.judge.wholes(PROJECT_INBOX));
        self.answer(first, true);
        self.answer(second, true);
        self.quiet();
        assert_eq!((self.judge.wholes(QUERY), self.judge.wholes(PROJECT_INBOX)), before, "busy-only making is equal");
        self.story.free_parts(1);
        self.drain();
        self.quiet();
        self.parts_current();
    }

    fn reopen(&mut self) {
        let stream = self.judge.stream();
        self.story.cut_stream();
        assert!(self.story.run_until(|s| s.client.link().state == Link::Offline, WAIT), "stream cut reached client");
        for h in HANDLES {
            assert_eq!(self.story.client.document(h).map(|d| d.state), Some(State::Behind));
        }
        // No resync read: both part-bearing openings are made afresh.
        for _ in 0..2 {
            let ask = self.take_ask();
            self.answer(ask, false);
        }
        self.drain();
        self.quiet();
        assert_ne!(self.judge.stream(), stream);
    }

    fn rest_and_resume(&mut self) {
        let stream = self.judge.stream();
        let links = self.story.told_links();
        let notices = HANDLES.map(|h| self.story.changed(h));
        let documents = HANDLES.map(|h| self.story.client.document(h).expect("held handle").latest.cloned());
        let before = self.judge.wholes(TASK);
        self.generation += 1; // Parts are made again at the new openings.
        self.story.let_go_stream();
        let words = self.rng.chance(500);
        self.change_task(28, words);
        assert_eq!(self.story.told_links(), links);
        for ((handle, held), count) in HANDLES.into_iter().zip(documents).zip(notices) {
            let document = self.story.client.document(handle).expect("resting handle");
            assert_eq!(document.state, State::Live);
            assert_eq!(document.latest, held.as_ref());
            assert_eq!(self.story.changed(handle), count);
        }
        let exchanges = self.story.exchanges();
        self.story.resume_stream();
        for _ in 0..32 {
            let ask = self.story.part_ask_until(WAIT, Self::ready);
            self.check();
            let Some(ask) = ask else { break };
            self.answer(ask, false);
        }
        self.quiet();
        assert_eq!(self.story.exchanges() - exchanges, 1, "one batch of watch openings");
        assert_ne!(self.judge.stream(), stream);
        assert_eq!(self.story.told_links(), links, "the link never went offline");
        assert_eq!(self.judge.wholes(TASK), before + 1, "the task changed while resting");
    }

    fn slow_takes(&mut self) {
        let previous = self.judge.wholes(TASK);
        let slow = Duration::from_millis(self.rng.between(15, 35));
        self.story.slow_watches(slow);
        let name = text(format!("Work-{}", self.rng.between(10, 99)).as_bytes());
        if self.rng.chance(500) {
            self.rename(name.clone());
            self.change_task(30, true);
        } else {
            self.change_task(30, true);
            self.rename(name.clone());
        }
        self.drain();
        self.change_task(40, false);
        self.drain();
        assert_eq!(self.judge.wholes(TASK), previous, "commits outran the slow stream");
        if self.rng.chance(500) {
            self.reopen();
        } else {
            // A slow take can be what releases a deferred making. Keep
            // answering the connector until the stream has caught up.
            for _ in 0..32 {
                let ask = self.story.part_ask_until(WAIT, Self::ready);
                self.check();
                let Some(ask) = ask else { break };
                self.answer(ask, false);
            }
            self.quiet();
        }
        assert!(self.judge.wholes(TASK) > previous, "the slow stream caught up");
        let before = self.judge.wholes(ME);
        self.rename(name);
        self.drain();
        self.quiet();
        assert_eq!(self.judge.wholes(ME), before, "same-name project commit did not stream an equal me");
    }

    fn fresh(mut self) {
        self.parts_current();
        for slot in [TASK, TREE, QUERY, WHOLE_INBOX, PROJECT_INBOX, ME] {
            assert!(self.judge.wholes(slot) > 1, "seed {}: handle {slot} never changed", self.judge.seed);
        }
        self.story.same_sign_in_client(WAIT);
        self.drain();
        self.quiet();
        // A separate client on the same engine and party cannot share the
        // first client's watches or carry their digests into these openings.
        for (handle, subject) in HANDLES.into_iter().zip(subjects()) {
            self.story.watch_second(handle, Watchable::Jig(subject));
        }
        self.drain();
        assert!(
            self.story.run_until(
                |s| s.watches_quiet()
                    && HANDLES.iter().all(|h| s.second().client.document(*h).is_some_and(|d| d.state == State::Live)),
                WAIT
            ),
            "seed {}: fresh watches not quiet; handles {:?}",
            self.judge.seed,
            HANDLES.map(|h| self.story.second().client.document(h).map(|d| d.state))
        );
        self.quiet();
        self.parts_current();
        for handle in HANDLES {
            assert_eq!(
                self.story.client.document(handle),
                self.story.second().client.document(handle),
                "seed {}: last taken differs from a first delivery for {handle:?}",
                self.judge.seed
            );
            assert_eq!(
                self.story.client.inspection_watch_digest(handle),
                self.story.second().client.inspection_watch_digest(handle),
                "seed {}: fresh digest for {handle:?}",
                self.judge.seed
            );
        }
    }
}

#[test]
fn the_last_taken_documents_are_the_quiet_subjects() {
    cases(this_test!("the_last_taken_documents_are_the_quiet_subjects"), FIRST_SEED..FIRST_SEED + SEEDS, |seed| {
        let mut world = World::start(seed);
        world.mark_during_equal_making();
        if world.rng.chance(500) {
            world.core_busy();
            world.connector_busy();
        } else {
            world.connector_busy();
            world.core_busy();
        }
        let before = world.judge.unchanged();
        world.reopen();
        assert_eq!(world.judge.unchanged() - before, ME, "all explicit openings kept their digests");
        world.rest_and_resume();
        world.slow_takes();
        world.fresh();
        Ok::<(), Infallible>(())
    })
    .expect("last-taken watch documents agree with fresh watches");
}
