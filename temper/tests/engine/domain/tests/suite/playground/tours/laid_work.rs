//! Tour work on the opened Whiteboard (temper/docs/design/protocol/setup/playground-laying.md, 6).
//!
//! These walks arm the tours on the opened playground and read each step
//! as its ordinary work reaches it.
use super::*;
use crate::playground::{arrival, history, laid, whiteboard, whiteboard_continues};
use jig_domain_tasks as tasks;

use skein_forge::api;
use skein_lib::{Time, Wall};
use temper_engine_domain_forge_change::{self as change, Status};
use temper_protocol_worker_wire::v1 as worker;

const SLOTS: u32 = 8; // Tour goals, their producers and reviewers, and arrival work.
const WALK: Duration = Duration::from_secs(2 * 3 * 60 + 7 * 60); // Two arrival check sequences beside a tour.
const PRODUCER: u32 = 2;
const REVIEWER: u32 = 4;
const DRAG: &[u8] = b"client/src/shapes/drag.ts";
const CENTRE: &[u8] =
    b"export const dragX = (pointer, offset, width) => snap(pointer - offset + width / 2) - width / 2;\n";
const CORNER: &[u8] = b"export const dragX = (pointer, offset) => snap(pointer - offset);\n";
const GRID: &[u8] = b"Snap dragged shapes to the grid";
const REVIEW: &[u8] = b"Snap the shape's corner, not its centre, so aligned shapes line up.";
const MILESTONE: &[u8] = b"milestone";
const COMMENTS: &[u8] = b"Add comments to boards";
const THREADS: &[u8] = b"Keep comment threads in the board's document";
const PINS: &[u8] = b"Pin comments on the canvas";
const MENTIONS: &[u8] = b"Mention people by email and webhook";
const RESOLVE: &[u8] = b"Resolve comments and keep their history";
const COMMENT_QUESTION: &str = "Resolved comments: hide them for everyone, or only for whoever resolved them?";
const ANSWER: &str = "Hide them for everyone";
const PIN_SOURCE: &[u8] = b"client/src/canvas/pins.ts";
const PIN_WRONG: &[u8] = b"export const pinX = (shape, offset, zoom) => shape * zoom + offset;\n";
const PIN_FIXED: &[u8] = b"export const pinX = (shape, offset, zoom) => (shape + offset) * zoom;\n";
const RED: (&[u8], &[u8]) = (b".ci/e2e", b"fail\nA pin drifts from its shape when zoomed.\n");
const RESOLVE_SOURCE: &[u8] = b"client/src/ui/threads.ts";
const RESOLVE_PATCH: &[u8] =
    b"export const visible = (resolved, policy = 'everyone') => !resolved || policy !== 'everyone';\n";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Translations {
    Checking,
    Landed,
}

struct Walk {
    driver: Driver,
    demo: Demo,
    chat: u64,
    tour: &'static [u8],
    armed: u32,
    repository: api::Repository,
    cursor: u64,
    translations: u64,
    started: Time,
    deadline: Time,
    sent: Wall,
    reply_pace: Duration,
    review_cursor: bool,
}

impl Walk {
    fn ask(tour: &'static [u8], request: &[u8], arrival: Translations) -> (Self, temper_fake::whiteboard::Screenplay) {
        let (mut driver, numbers, screenplay) = whiteboard::load_whiteboard();
        let repository = driver.root.project_home(laid::PROJECT).expect("laid Whiteboard home").provider;
        let demo = demo(screenplay.story().clone());
        assert_eq!(row(&driver).expect("opened playground").state, forge::PlaygroundState::Running);
        let opened = driver.env.now;
        let cursor = laid::task(&numbers, b"cursor");
        let translations = laid::task(&numbers, b"japanese");
        for task in [cursor, translations] {
            assert_eq!(driver.root.forge().change_ci(task).expect("laid CI").status, Status::Pending);
        }
        // Keep the worker's credential available across the arrival's serial CI.
        history::connect_worker_for(&mut driver, SLOTS, WALK);
        driver.settle();
        if arrival == Translations::Landed {
            // Read the tour's own pace and heads without the translations moving its base.
            drive_until(&mut driver, Some(cursor), opened.saturating_add(WALK), None, "translations land", |d| {
                landing(d, repository, translations)
            });
        }
        let started = driver.env.now;
        let sign_in = driver.session();
        let answer = apply(&mut driver, &demo, sign_in, laid::PROJECT, 109, 109, arm(laid::PROJECT, tour));
        assert_eq!(answer, engine::ApplicationAnswer::StartTour(TourStart::Started));
        let armed = driver.root.playground_revision();
        let sent = driver.env.wall;
        let chat = chat_task(apply(
            &mut driver,
            &demo,
            sign_in,
            laid::PROJECT,
            110,
            110,
            chat(laid::PROJECT, request, Box::new([])),
        ));
        assert!(chat > numbers.deployments().1.tasks, "tour chat follows every laid task");
        assert_eq!(driver.task(chat).expect("requested chat").spec.words.as_ref(), request);
        let mut walk = Self {
            driver,
            demo,
            chat,
            tour,
            armed,
            repository,
            cursor,
            translations,
            started,
            deadline: started.saturating_add(WALK),
            sent,
            reply_pace: Duration::ZERO,
            review_cursor: false,
        };
        walk.reached(1, None);
        (walk, screenplay)
    }

    #[track_caller]
    fn reached(&mut self, step: u8, focus: Option<client::TourFocus>) {
        let sign_in = self.driver.session();
        let page = read(&mut self.driver, &self.demo, sign_in).expect("running playground");
        let tour = page.tours.into_iter().find(|row| row.name.as_ref() == self.tour).expect("armed tour");
        assert!(tour.started);
        assert_eq!(tour.chat, Some(self.chat));
        let reached = tour.reached.expect("observed step");
        assert_eq!((reached.step, reached.revision, reached.focus), (step, self.armed + u32::from(step), focus));
        assert!(reached.since.expect("observation wall time") <= self.driver.env.wall.as_nanos());
    }

    fn make_and_accept_offer(&mut self, way: &[u8], title: &[u8], goals: worker::DeliveryGoals) -> (u64, Box<[u64]>) {
        let chat = self.chat;
        // Read two files, write the plan and offer it.
        self.worker_turns(4);
        history::commit_offer(
            &mut self.driver,
            chat,
            worker::OfferFacts {
                wake: false,
                way: Some(way.into()),
                title: title.into(),
                body: title.into(),
                hook: None,
                finish: worker::FinishHook::None,
                goals,
            },
            None,
        );
        let offer = self.until("standing offer", |d| d.root.forge().copy(chat)?.newest_for_way(way).cloned());
        assert_eq!(offer.state, forge::CopyOfferState::Standing);
        assert_eq!(offer.title.as_ref(), title);
        let number = offer.number;
        self.reached(2, Some(client::TourFocus::Offer { chat, offer: number }));
        assert!(self.driver.task(self.cursor).is_some(), "cursor work continues beside the tour");
        let sign_in = self.driver.session();
        let accepted = accept_offer(&mut self.driver, &self.demo, sign_in, 115, laid::PROJECT, chat, number);
        self.review_cursor = self.tour == MILESTONE;
        let offer = self.driver.root.forge().copy(chat).and_then(|row| row.offer(number)).expect("accepted offer");
        assert_eq!(offer.state.started(), Some(accepted.0));
        accepted
    }

    #[track_caller]
    fn until<T>(&mut self, what: &str, observe: impl FnMut(&Driver) -> Option<T>) -> T {
        self.until_with_worker(what, None, observe)
    }

    #[track_caller]
    fn until_with_worker<T>(
        &mut self,
        what: &str,
        ready: Option<Time>,
        observe: impl FnMut(&Driver) -> Option<T>,
    ) -> T {
        let cursor = self.review_cursor.then_some(self.cursor);
        drive_until(&mut self.driver, cursor, self.deadline, ready, what, observe)
    }

    fn assignment(&mut self, task: u64, charter: u32) -> engine::Assignment {
        self.until("assignment", |d| active_child(d, task, charter))
    }

    // Advance the direct fixture's scripted worker, which supplies receipts
    // in place of the model. The hosted tour measures the real script draws.
    fn worker_turns(&mut self, turns: u64) {
        let ready = self.driver.env.now.saturating_add(self.reply_pace.saturating_mul(turns));
        self.until_with_worker("scripted worker is ready", Some(ready), |d| (d.env.now >= ready).then_some(()));
    }

    fn patch(&mut self, run: &engine::Assignment, title: &[u8], edits: &[(&[u8], &[u8])]) -> api::Commit {
        self.worker_turns(3); // Read, write and finish.
        sync_forge(&mut self.driver);
        let head = push_files(&mut self.driver, run, title, edits);
        arrival::finish_patch(&mut self.driver, run, title);
        head
    }

    #[track_caller]
    fn ci(&mut self, task: u64, head: api::Commit, status: Status) {
        self.until(&format!("CI on the tour's head {task}: {head:?} {status:?}"), |d| {
            (d.root.forge().change_ci(task) == Some(change::Ci { head, status })).then_some(())
        });
    }

    fn start_goal_change(&mut self, goal: u64, call: u32, title: &[u8]) -> (u64, engine::Assignment) {
        let task = arrival::start_change(&mut self.driver, goal, call, "recipe", title);
        let row = self.driver.root.forge().change(task).expect("goal's change");
        assert_eq!(row.goal, Some(goal));
        assert_ne!(row.base.as_ref(), laid::MAIN);
        (task, self.assignment(task, PRODUCER))
    }

    fn goal_change(&mut self, goal: u64, call: u32, title: &[u8], edits: &[(&[u8], &[u8])]) -> u64 {
        let (task, run) = self.start_goal_change(goal, call, title);
        let head = self.patch(&run, title, edits);
        self.ci(task, head, Status::Passed);
        task
    }

    fn land_goal(&mut self, goal: u64, change: u64, answer: Option<u64>) -> api::Commit {
        let (run, result) = self.until("running goal receives the result of its child", |d| {
            let result = d.task(goal)?.inbox.iter().find(|word| {
                word.from == tasks::Party::Task(change) && matches!(word.kind, tasks::MessageKind::Result(_))
            })?;
            Some((arrival::assignment(d, |run| run.task == goal), result.number))
        });
        let report = "The goal's change landed.";
        self.driver.send(temper_engine_domain_world::protocol::turn(
            history::CHANNEL,
            run.task,
            run.attempt,
            1,
            0,
            Some(result),
            report.as_bytes(),
        ));
        self.driver.settle();
        let run = arrival::assignment(&self.driver, |run| run.task == goal);
        let input = serde_json::json!({
            "scope": {"kind": "goal", "project": laid::PROJECT, "goal": goal},
            "description": "report", "body": report, "records": answer.into_iter().collect::<Vec<_>>(),
        });
        let (body, error) = temper_engine_domain_world::host_tool::host_tool(
            &mut self.driver,
            &run,
            5,
            b"note",
            input.to_string().as_bytes(),
        );
        assert!(!error, "goal report: {}", String::from_utf8_lossy(&body));
        let run = arrival::assignment(&self.driver, |run| run.task == goal);
        arrival::finish_run(
            &mut self.driver,
            &run,
            tasks::TaskResult::Report { raised: Box::new([]), words: report.as_bytes().into() },
        );
        let landing = self.until(&format!("goal T{goal} creates its main change"), |d| {
            d.root
                .forge()
                .changes()
                .find_map(|(&task, row)| (row.goal == Some(goal) && row.base.as_ref() == laid::MAIN).then_some(task))
        });
        let row = self.driver.root.forge().change(landing).expect("closer's landing change");
        assert_eq!(row.goal, Some(goal));
        assert_eq!(row.base.as_ref(), laid::MAIN);
        self.main_landing(landing)
    }

    fn main_landing(&mut self, task: u64) -> api::Commit {
        let repository = self.repository;
        self.until("tour work landed on main", |d| landing(d, repository, task))
    }

    fn file(&mut self, head: api::Commit, path: &[u8], expected: &[u8]) {
        let answer = self
            .driver
            .forge
            .as_mut()
            .expect("Whiteboard forge")
            .read(self.repository, api::Read::File { head, path: path.into(), max_bytes: 4096 });
        assert!(
            matches!(&answer, api::Answer::File { bytes, truncated: false, .. } if bytes.as_ref() == expected),
            "{} at the landed head should contain the fix: {answer:?}",
            String::from_utf8_lossy(path)
        );
    }

    fn elapsed(&self, name: &str) {
        eprintln!(
            "{name} from laid arrival: {} ns simulated",
            self.driver.env.now.saturating_since(self.started).as_nanos()
        );
    }
}

fn landing(d: &Driver, repository: api::Repository, task: u64) -> Option<api::Commit> {
    d.root.forge().landing_log(repository)?.landings.iter().find_map(|landing| {
        (landing.branch.as_ref() == laid::MAIN && landing.changes.iter().any(|change| change.task == task))
            .then_some(landing.commit)
    })
}

fn sync_forge(d: &mut Driver) {
    let (_, env) = d.forge.as_mut().expect("Whiteboard forge").laying();
    env.now = d.env.now;
    env.wall = d.env.wall;
}

#[track_caller]
fn drive_until<T>(
    d: &mut Driver,
    cursor: Option<u64>,
    deadline: Time,
    ready: Option<Time>,
    what: &str,
    mut observe: impl FnMut(&Driver) -> Option<T>,
) -> T {
    loop {
        if let Some(cursor) = cursor
            && let Some(run) = active_child(d, cursor, REVIEWER)
        {
            review(d, &run, 1, b"The cursor fix is ready.");
        }
        if let Some(value) = observe(d) {
            return value;
        }
        let (fake, _) = d.forge.as_mut().expect("Whiteboard forge").laying();
        let next =
            fake.next_deadline().into_iter().chain(d.root.next_deadline(&d.env)).chain(ready).min().unwrap_or(deadline);
        if next <= d.env.now || next > deadline {
            let changes: Vec<_> = d
                .root
                .forge()
                .changes()
                .filter(|(task, _)| d.task(**task).is_some())
                .map(|(task, row)| (task, &row.change.state, d.root.forge().change_ci(*task)))
                .collect();
            panic!("{what} at {:?}; no later event inside the walk; changes: {changes:?}", d.env.now);
        }
        d.advance_to(next);
        sync_forge(d);
        d.settle_before(deadline);
    }
}

fn active_child(d: &Driver, task: u64, charter: u32) -> Option<engine::Assignment> {
    d.delivered.iter().rev().find_map(|out| match out {
        Delivery::Assigned { assignment, .. }
            if assignment.charter == charter
                && d.task(assignment.task).is_some_and(|row| {
                    row.requester == tasks::Party::Task(task)
                        && row.open_attempt().is_some_and(|open| open.attempt == assignment.attempt)
                }) =>
        {
            Some(assignment.as_ref().clone())
        }
        _ => None,
    })
}

fn review(d: &mut Driver, run: &engine::Assignment, code: u32, words: &[u8]) {
    arrival::finish_run(
        d,
        run,
        tasks::TaskResult::Verdict { raised: Box::new([]), code, fields: Box::new([]), words: words.into() },
    );
}

#[test]
fn pair_work_lands_the_review_fix_from_laid_whiteboard() {
    let (mut walk, _) = Walk::ask(PAIR, ASK, Translations::Landed);
    let (task, goals) = walk.make_and_accept_offer(b"change", GRID, worker::DeliveryGoals::None);
    assert!(goals.is_empty());
    walk.reached(3, Some(client::TourFocus::ChatWork { task }));

    let producer = walk.assignment(task, PRODUCER);
    let first = walk.patch(&producer, GRID, &[(DRAG, CENTRE)]);
    walk.ci(task, first, Status::Passed);
    let reviewer = walk.assignment(task, REVIEWER);
    let named = temper_engine_domain_forge::change_way::way_gate_number(0);
    let row = walk.driver.root.forge().change(task).expect("change under review");
    assert_eq!(row.delegate, Some((reviewer.task, change::Delegate::Gate { number: named, head: first })));
    assert!(row.change.review_capped(named));
    review(&mut walk.driver, &reviewer, 2, REVIEW);
    let repair = walk.assignment(task, PRODUCER);
    let row = walk.driver.root.forge().change(task).expect("rejected change");
    assert!(row.verdicts.iter().any(|report| report.head == first && report.status == Status::Failed));
    assert!(row.repair_tasks.contains(&repair.task));

    let fixed = walk.patch(&repair, GRID, &[(DRAG, CORNER)]);
    assert_ne!(fixed, first);
    let landed = walk.main_landing(task);
    let peer = walk.driver.forge.as_mut().expect("Whiteboard forge");
    let api::Answer::Checks(checks) = peer.read(walk.repository, api::Read::Checks { commit: fixed }) else {
        panic!("CI on the worker's repair push");
    };
    assert_eq!(checks.len(), 3); // The Whiteboard's lint, unit, and e2e sequence.
    assert!(checks.iter().all(|check| check.check == api::Check::Passed));
    walk.reached(4, Some(client::TourFocus::ChatWork { task }));
    let row = walk.driver.store.change(task).expect("landed change");
    let [verdict] = row.verdicts.as_ref() else { panic!("one real verdict: {:?}", row.verdicts) };
    assert_eq!((verdict.number, verdict.head, verdict.status), (named, first, Status::Failed));
    assert!(row.gate_remarks.iter().any(|r| r.number == named && r.head == first && r.words.as_ref() == REVIEW));
    assert!(row.result.reviews.bytes.starts_with(b"changes requested at "));
    assert_eq!(
        row.child_recipes
            .iter()
            .filter(|child| child.name.as_ref() == b"review")
            .map(|child| child.task)
            .collect::<Vec<_>>(),
        [reviewer.task]
    );
    let source = row.change.last_head.expect("admitted repaired head");
    assert_eq!(row.ci, Some(change::Ci { head: source, status: Status::Passed }));
    assert!(row.change.review_finished(named, row.spec_revision, source));
    assert_eq!(row.repair_tasks.as_ref(), [repair.task]);
    assert_eq!(row.result.repair_count, 1);
    let repaired = format!("successful repair task {}: The patch is pushed.", repair.task);
    assert!(skein_lib::bytes::find(&row.result.repairs.bytes, repaired.as_bytes()).is_some(), "{:?}", row.result);
    walk.file(source, DRAG, CORNER);
    walk.file(landed, DRAG, CORNER);
    walk.elapsed("Pair on a change");
    // End the other review only after witnessing both of the pair's exact heads.
    walk.review_cursor = true;
    walk.main_landing(walk.cursor);
}

fn comments_plan(screenplay: &temper_fake::whiteboard::Screenplay) -> (worker::DeliveryGoals, Duration) {
    use skein_fake_llm_domain::api::Line;
    const CONFIG: &[u8] = br#"{"listen":{"socket":"127.0.0.1:0"},"key":"/whiteboard/model-key","tls":null,"models":[{"name":"demo","window":1048576,"output":8192}],"cued":[],"asked":[],"otherwise":[]}"#;
    let model = temper_fake::llm::Document::decode_with_scripts(CONFIG, Some(screenplay.scripts()))
        .expect("the authored tour scripts");
    let chat = model.asked().iter().find(|script| script.cue.as_ref() == COMMENTS).expect("Comments script");
    let plan = chat
        .turns
        .iter()
        .flat_map(|turn| &turn.lines)
        .find_map(|line| {
            let Line::Call { name, arguments } = line else { return None };
            if name.as_ref() != b"write" {
                return None;
            }
            let value: serde_json::Value = serde_json::from_slice(arguments).expect("scripted write arguments");
            (value["path"].as_str() == Some("/documents/goals.md")).then(|| {
                temper_protocol_ways::goals::read(value["content"].as_str().expect("goals text").as_bytes())
                    .expect("the tour's four-goal plan")
            })
        })
        .expect("the chat writes its plan before offering it");
    assert_eq!(
        plan.goals.iter().map(|goal| goal.title.as_ref()).collect::<Vec<_>>(),
        [THREADS, PINS, MENTIONS, RESOLVE]
    );
    let goals = plan
        .goals
        .into_vec()
        .into_iter()
        .map(|goal| worker::Goal {
            name: goal.name,
            title: goal.title,
            after: List::from_boxed(goal.after),
            budget: goal.budget,
            words: goal.words,
            line: goal.line,
            budget_line: goal.budget_line,
        })
        .collect();
    let pace = chat.pace.expect("paced milestone");
    let midpoint = Duration::from_nanos(u64::midpoint(pace.min.as_nanos(), pace.max.as_nanos()));
    (worker::DeliveryGoals::Read(worker::Goals { goals: List::from_boxed(goals) }), midpoint)
}

fn answer_comments(walk: &mut Walk, milestone: u64, resolve: u64) -> u64 {
    let question = arrival::ask_at_chat(&mut walk.driver, resolve, milestone, walk.chat, COMMENT_QUESTION);
    let run = arrival::assignment(&walk.driver, |run| run.task == resolve);
    walk.driver.answer(history::CHANNEL, resolve, run.attempt, 0, tasks::End::Parked, engine::Parts::none());
    walk.driver.settle();
    let card = arrival::ask_by_card(&mut walk.driver, walk.chat, resolve, question);
    let row = walk.driver.task(card).expect("the person can answer the chat's card");
    assert_eq!(row.card, Some(tasks::CardLink { asker: resolve, question }));
    assert!(row.spec.words.windows(COMMENT_QUESTION.len()).any(|words| words == COMMENT_QUESTION.as_bytes()));
    let chat_run = arrival::assignment(&walk.driver, |run| run.task == walk.chat);
    // The script reads the question before parking on the person's card.
    let input = serde_json::json!({"messages": [question]});
    let (body, error) = temper_engine_domain_world::host_tool::host_tool(
        &mut walk.driver,
        &chat_run,
        20,
        b"mark_read",
        input.to_string().as_bytes(),
    );
    assert!(!error, "mark the chat question read: {}", String::from_utf8_lossy(&body));
    walk.driver.answer(history::CHANNEL, walk.chat, chat_run.attempt, 0, tasks::End::Parked, engine::Parts::none());
    walk.driver.settle();
    assert!(
        !running(&walk.driver, walk.chat),
        "chat parked for the person's answer: {:?}",
        walk.driver.task(walk.chat).map(|row| &row.phase)
    );
    walk.reached(7, Some(client::TourFocus::Need { task: walk.chat, message: question }));
    let choice_at = walk.driver.env.wall;
    laid::answer_person_card(&mut walk.driver, 116, card, ANSWER.as_bytes());
    assert_eq!(walk.driver.env.wall, choice_at, "the person's answer takes no simulated time");
    walk.reached(8, Some(work(&[milestone])));
    let sign_in = walk.driver.session();
    let page = read(&mut walk.driver, &walk.demo, sign_in).expect("playground");
    assert_eq!(
        page.tours[1].answered_question,
        Some(client::TourQuestion { task: walk.chat, message: question, card: Some(card) })
    );
    let chat = walk.chat;
    walk.until("the chat wakes with the person's answer", |d| {
        running(d, chat).then(|| {
            let holder = arrival::assignment(d, |a| a.task == chat);
            assert!(holder.messages.iter().any(|message| message.kind == tasks::MessageKind::DeferralMet { question }));
        })
    });
    arrival::relay_answer(&mut walk.driver, chat, resolve, question, ANSWER);
    let run = walk.until("the goal wakes with the relayed answer", |d| {
        running(d, resolve).then(|| arrival::assignment(d, |run| run.task == resolve))
    });
    run.messages
        .iter()
        .find(|word| word.kind == tasks::MessageKind::Answer { question } && word.words.as_ref() == ANSWER.as_bytes())
        .expect("the goal was woken with the selected answer")
        .number
}

fn work(tasks: &[u64]) -> client::TourFocus {
    client::TourFocus::Work { tasks: tasks.into() }
}

fn running(d: &Driver, task: u64) -> bool {
    d.task(task).is_some_and(|row| matches!(row.phase, tasks::Phase::Active(tasks::Active::Running { .. })))
}

fn assert_milestone_pace(walk: &Walk, goals: &[u64]) {
    // The stand-in worker uses the midpoint of the milestone's 1.2–1.8 s reply pace.
    const TARGET_SECS: u64 = 85;
    const TOLERANCE: Duration = Duration::from_secs(30);
    let last = walk
        .driver
        .root
        .forge()
        .landing_log(walk.repository)
        .expect("Whiteboard landings")
        .landings
        .iter()
        .filter(|row| row.branch.as_ref() == laid::MAIN)
        .filter(|row| row.changes.iter().any(|change| change.goal.is_some_and(|goal| goals.contains(&goal))))
        .map(|row| row.at.as_nanos())
        .max()
        .expect("milestone goal landing");
    // The person's choice is delivered without advancing the virtual clock.
    let elapsed = last.checked_sub(walk.sent.as_nanos()).expect("the final landing follows Send");
    eprintln!("Milestone Send to last main landing, with no person wait: {elapsed} ns simulated");
    assert!(
        elapsed.abs_diff(Duration::from_secs(TARGET_SECS).as_nanos()) <= TOLERANCE.as_nanos(),
        "expected about {TARGET_SECS} s; got {elapsed} ns"
    );
}

#[test]
fn milestone_work_lands_four_goals_from_laid_whiteboard() {
    milestone_work(Translations::Landed);
}

#[test]
fn milestone_goals_and_laid_changes_land_when_the_first_goal_moves_main() {
    milestone_work(Translations::Checking);
}

fn milestone_work(arrival: Translations) {
    let (mut walk, screenplay) = Walk::ask(MILESTONE, COMMENTS, arrival);
    assert_eq!(walk.driver.env.limits.forge.client.poll_max, Duration::from_secs(30), "stock box polling");
    let (plan, midpoint) = comments_plan(&screenplay);
    walk.reply_pace = midpoint;
    let (milestone, goals) = walk.make_and_accept_offer(b"milestone", b"Comments on boards", plan);
    let [threads, pins, mentions, resolve] = *goals else { panic!("four offered goals: {goals:?}") };
    walk.reached(3, Some(work(&[milestone])));
    let d = &walk.driver;
    for (goal, after) in [(threads, &[][..]), (pins, &[threads]), (mentions, &[threads]), (resolve, &[pins])] {
        let row = d.task(goal).expect("accepted milestone goal");
        assert_eq!(row.requester, tasks::Party::Task(milestone));
        assert_eq!(row.dependencies.as_ref(), after);
        if after.is_empty() {
            assert!(matches!(row.phase, tasks::Phase::Active(_)), "goal T{goal}: {:?}", row.phase);
        } else {
            assert_eq!(row.phase, tasks::Phase::Waiting, "goal T{goal} waits for {after:?}");
        }
    }
    walk.until("the independent threads goal runs", |d| running(d, threads).then_some(()));
    let change = walk.goal_change(
        threads,
        1,
        b"Store comment threads",
        &[(b"client/src/sync/comments.ts", b"export const threads = new Map();\n")],
    );
    if arrival == Translations::Checking {
        assert!(
            matches!(
                walk.driver.store.change(walk.translations).expect("laid translations").change.state,
                change::State::Checking { .. }
            ),
            "the first goal moves main under the translations' checks"
        );
    }
    let moved = walk.land_goal(threads, change, None);
    if arrival == Translations::Checking {
        walk.deadline = walk.driver.env.now.saturating_add(Duration::from_secs(120));
    }
    walk.until("pins and mentions run side by side", |d| (running(d, pins) && running(d, mentions)).then_some(()));
    assert!(!running(&walk.driver, resolve));
    walk.reached(4, Some(work(&[pins, mentions])));

    let title = b"Draw comment pins";
    let (change, run) = walk.start_goal_change(pins, 1, title);
    let failed = walk.patch(&run, title, &[(PIN_SOURCE, PIN_WRONG), RED]);
    walk.ci(change, failed, Status::Failed);
    walk.reached(5, Some(client::TourFocus::FailedCheck { task: change }));
    let repair = walk.assignment(change, PRODUCER);
    assert!(walk.driver.root.forge().change(change).expect("red pins change").repair_tasks.contains(&repair.task));
    assert!(!running(&walk.driver, resolve));
    let fixed = walk.patch(&repair, title, &[(PIN_SOURCE, PIN_FIXED), (RED.0, b"pass\n")]);
    assert_ne!(fixed, failed);
    walk.ci(change, fixed, Status::Passed);
    walk.reached(6, Some(work(&[pins])));
    walk.land_goal(pins, change, None);

    walk.until("resolve goal starts after pins land", |d| running(d, resolve).then_some(()));
    let answer = answer_comments(&mut walk, milestone, resolve);
    let change = walk.goal_change(
        mentions,
        1,
        b"Queue mention notifications",
        &[(b"server/src/mentions.rs", b"pub enum Target { Email(String), Webhook(String) }\n")],
    );
    walk.land_goal(mentions, change, None);
    let change = walk.goal_change(resolve, 3, b"Hide resolved comment pins", &[(RESOLVE_SOURCE, RESOLVE_PATCH)]);
    walk.land_goal(resolve, change, Some(answer));

    let ended = walk.until("milestone ended", |d| d.root.forge().milestone(milestone)?.ended.clone());
    assert_eq!((ended.outcome, ended.done, ended.failed, ended.closed), (forge::MilestoneOutcome::Complete, 4, 0, 0));
    walk.reached(9, Some(work(&[milestone])));
    let main = laid::main_tip(&mut walk.driver, walk.repository);
    walk.file(main, PIN_SOURCE, PIN_FIXED);
    walk.file(main, RESOLVE_SOURCE, RESOLVE_PATCH);
    match arrival {
        Translations::Landed => {
            assert_milestone_pace(&walk, &goals);
            walk.elapsed("Run a milestone");
            walk.main_landing(walk.cursor);
        }
        Translations::Checking => {
            let translated = walk.main_landing(walk.translations);
            assert_ne!(translated, moved);
            whiteboard_continues::assert_pull_update(&walk.driver, walk.translations, moved);
            walk.main_landing(walk.cursor);
            assert!(
                walk.driver.env.now <= walk.deadline,
                "the milestone and arrival work land within two minutes of main's move"
            );
            whiteboard_continues::assert_no_holds(&walk.driver, "milestone beside laid changes");
        }
    }
}
