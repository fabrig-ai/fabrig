//! Joined tour milestones use ordinary chat, work, and forge receipts.
use super::*;
use crate::playground::{arrival, history};
use jig_domain_tasks as tasks;
use skein_forge::api;
use temper_engine_domain_forge_change as change;
use temper_protocol_worker_wire::v1 as worker;

const MILESTONE: &[u8] = b"milestone";
const COMMENTS: &[u8] = b"Add comments to boards";
const OFFLINE: &[u8] = b"Plan offline mode";
const OFFLINE_QUESTION: &str =
    "Two people moved the same shape while offline: keep the last move, or keep both and flag it?";
const COMMENT_QUESTION: &str = "Resolved comments: hide them for everyone, or only for whoever resolved them?";
const OFFER: u32 = 1; // Each test chat offers once.
const SLOTS: u32 = 3; // Two Offline goals plus the tour's chat or a goal.
const BRANCHES: u32 = 12; // Main, two copies and offer refs, four goals, and writable change refs.
const PINS: &[u8] = b"Pin comments on the canvas";
const MENTIONS: &[u8] = b"Mention people by email and webhook";
const PINS_LAND: &[u8] = b"Land the pins branch";
const OFFLINE_PATCH: &[u8] = b"Merge conflicting offline moves";
const DRAW_PINS: &[u8] = b"Draw comment pins";
const REPAIR_PINS: &[u8] = b"Fix drawing comment pins";
const RED_HEAD: api::Commit = [11; 32];
const OTHER_HEAD: api::Commit = [12; 32];
// Retained forge facts have no live Jig task in this cut. Keep their identities
// outside the task numbers the joined fixture will allocate.
const CLOSE: u64 = 100;
const SIBLING_LAND: u64 = 101;
const PINS_CLOSER: u64 = 102;
const MENTIONS_CLOSER: u64 = 103;
const UNRELATED_CHANGE: u64 = 104;

struct Tour {
    demo: Demo,
    driver: Driver,
    person: u64,
    project: u32,
    name: &'static [u8],
    armed: u32,
    chat: u64,
}

impl Tour {
    fn arm(name: &'static [u8], words: &[u8]) -> Self {
        let demo = fixture();
        let (mut driver, person) = history::history_driver(&demo);
        driver.forge = Some(seeded_peer_with_branches(&demo.story, Some(BRANCHES)));
        start(&mut driver, person);
        let project = row(&driver).expect("playground").project.expect("project");
        let answer = apply(&mut driver, &demo, person, project, 110, 110, arm(project, name));
        assert_eq!(answer, engine::ApplicationAnswer::StartTour(TourStart::Started));
        let armed = driver.root.playground_revision();
        let chat = chat_task(apply(&mut driver, &demo, person, project, 111, 111, chat(project, words, Box::new([]))));
        Self { demo, driver, person, project, name, armed, chat }
    }

    fn apply(&mut self, key: u8, request: w::Request) -> engine::ApplicationAnswer {
        apply(&mut self.driver, &self.demo, self.person, self.project, key, key, request)
    }

    fn accept(&mut self, key: u8, task: u64) -> (u64, Box<[u64]>) {
        let answer = self.apply(
            key,
            w::Request::AcceptOffer(w::AcceptOffer {
                project: self.project,
                task,
                offer: OFFER,
                budget: w::OpenBudget::AsAllowed,
            }),
        );
        let engine::ApplicationAnswer::Adopt(forge::ApplicationOutcome::OfferStarted { task, goals, .. }) = answer
        else {
            panic!("the ordinary accept did not succeed: {answer:?}");
        };
        (task, goals)
    }

    #[track_caller]
    fn reached(&mut self, step: u8, focus: Option<client::TourFocus>) {
        let revision = self.armed + u32::from(step);
        assert_eq!(self.driver.root.playground_revision(), revision, "reached step {step}");
        let page = read(&mut self.driver, &self.demo, self.person).expect("running playground");
        let tour = page.tours.iter().find(|row| row.name.as_ref() == self.name).expect("named tour");
        assert_eq!(tour.reached, Some(client::TourReached { step, revision, focus }));
    }
}

fn work(tasks: &[u64]) -> client::TourFocus {
    client::TourFocus::Work { tasks: tasks.into() }
}

fn phase(d: &Driver, task: u64) -> bool {
    d.task(task).is_some_and(|row| matches!(row.phase, tasks::Phase::Active(tasks::Active::Running { .. })))
}

fn park(d: &mut Driver, task: u64, spent: u64) {
    let run = arrival::assignment(d, |assignment| assignment.task == task);
    d.answer(history::CHANNEL, task, run.attempt, spent, tasks::End::Parked, engine::Parts::none());
    d.settle();
}

struct Milestone {
    tour: Tour,
    task: u64,
    pins: u64,
    mentions: u64,
    offline: u64,
    offline_chat: u64,
    conflict: u64,
    cache: u64,
}

fn accepted_milestone() -> Milestone {
    let mut tour = Tour::arm(MILESTONE, COMMENTS);
    let other = chat_task(tour.apply(112, chat(tour.project, OFFLINE, Box::new([]))));
    history::connect_worker(&mut tour.driver, SLOTS);
    history::milestone_offer(
        &mut tour.driver,
        other,
        [
            (b"Merge edits made offline on reconnect", b"Replay moves.\nAsks: always"),
            (b"Keep boards in the browser's storage", b"Store board snapshots in IndexedDB."),
        ],
    );
    tour.reached(1, None);
    let (offline, goals) = tour.accept(114, other);
    let [conflict, cache] = *goals else { panic!("the fixture offered two Offline goals") };
    assert!(phase(&tour.driver, conflict) && phase(&tour.driver, cache), "two unrelated goals running");

    let (task, [pins, mentions]) = accept_comments(&mut tour);
    assert!(phase(&tour.driver, pins) ^ phase(&tour.driver, mentions), "only one bound goal has a slot");
    tour.reached(3, Some(work(&[task])));
    let offline_chat = other;
    Milestone { tour, task, pins, mentions, offline, offline_chat, conflict, cache }
}

fn accept_comments(tour: &mut Tour) -> (u64, [u64; 2]) {
    history::milestone_offer(
        &mut tour.driver,
        tour.chat,
        [(PINS, b"Place a pin in board coordinates."), (MENTIONS, b"Notify people of mentions.\nAsks: always")],
    );
    tour.reached(2, Some(client::TourFocus::Offer { chat: tour.chat, offer: OFFER }));
    let (task, goals) = tour.accept(115, tour.chat);
    let [pins, mentions] = *goals else { panic!("the fixture offered two comments goals") };
    (task, [pins, mentions])
}

#[test]
fn a_milestone_tour_follows_only_its_accepted_work() {
    let Milestone { mut tour, task, pins, mentions, offline, offline_chat, conflict, cache } = accepted_milestone();
    park(&mut tour.driver, cache, 0);
    assert!(phase(&tour.driver, pins) && phase(&tour.driver, mentions), "both bound goals now have slots");
    tour.reached(4, Some(work(&[pins, mentions])));

    let question = arrival::held_question(&mut tour.driver, conflict, offline, offline_chat, OFFLINE_QUESTION);
    let unbound = arrival::start_change(&mut tour.driver, conflict, 2, "recipe", OFFLINE_PATCH);
    retained_ci(&mut tour.driver, unbound, RED_HEAD, change::Status::Failed);
    tour.reached(4, Some(work(&[pins, mentions])));
    park(&mut tour.driver, conflict, 0);
    arrival::pass_question(&mut tour.driver, offline_chat, question, OFFLINE_QUESTION);

    let (landing, sibling) = ci_tasks(&mut tour.driver, tour.project, pins, mentions);
    tour.reached(4, Some(work(&[pins, mentions])));
    let red = Some(client::TourFocus::FailedCheck { task: landing });
    retained_ci(&mut tour.driver, landing, RED_HEAD, change::Status::Failed);
    tour.reached(5, red.clone());

    retained_ci(&mut tour.driver, sibling, RED_HEAD, change::Status::Passed);
    retained_ci(&mut tour.driver, landing, OTHER_HEAD, change::Status::Passed);
    tour.reached(5, red);
    retained_ci(&mut tour.driver, landing, RED_HEAD, change::Status::Passed);
    tour.reached(6, Some(work(&[pins])));

    park(&mut tour.driver, pins, 0);
    let question = arrival::held_question(&mut tour.driver, mentions, task, tour.chat, COMMENT_QUESTION);
    tour.reached(6, Some(work(&[pins]))); // The chat holds it; it has not reached the person yet.
    park(&mut tour.driver, mentions, 0);
    arrival::pass_question(&mut tour.driver, tour.chat, question, COMMENT_QUESTION);
    let need = Some(client::TourFocus::Need { task: tour.chat, message: question });
    tour.reached(7, need.clone());

    // The milestone projection already produces this terminal in the full walk.
    // Use its typed outcomes here instead of replaying every goal's closer.
    milestone_end(&mut tour.driver, task, forge::MilestoneOutcome::Ended);
    tour.reached(7, need);
    milestone_end(&mut tour.driver, task, forge::MilestoneOutcome::Complete);
    tour.reached(8, Some(work(&[task])));
    end(&mut tour.driver, tour.person);
}

#[test]
fn a_tour_follows_ci_on_the_goals_own_change() {
    let mut tour = Tour::arm(MILESTONE, COMMENTS);
    history::connect_worker(&mut tour.driver, SLOTS);
    let (_, [pins, _]) = accept_comments(&mut tour);
    let task = arrival::start_change(&mut tour.driver, pins, 1, "recipe", DRAW_PINS);
    arrival::produce(&mut tour.driver, task, DRAW_PINS, api::Check::Failed);
    tour.reached(5, Some(client::TourFocus::FailedCheck { task }));

    let failed_head = tour.driver.root.forge().change_ci(task).expect("failed CI").head;
    let repaired_head = repair_pins(&mut tour.driver, task);
    assert_ne!(repaired_head, failed_head, "the repair pushed a new head");
    assert_eq!(
        tour.driver.root.forge().change_ci(task),
        Some(change::Ci { head: repaired_head, status: change::Status::Passed }),
    );
    tour.reached(6, Some(work(&[pins])));
    end(&mut tour.driver, tour.person);
}

fn repair_pins(d: &mut Driver, task: u64) -> api::Commit {
    let repair_task = *d.root.forge().change(task).expect("pins change").repair_tasks.last().expect("CI repair");
    let run = arrival::assignment(d, |assignment| assignment.task == repair_task);
    let repo = &run.workspace.repositories[0];
    let branch = repo.push.as_ref().expect("repair's writable branch");
    let repository = repo.provider.repository;
    let (expected, head) = d.forge.as_mut().expect("fake peer").prepare_checked_push(repository, branch, true);
    let commit = temper_engine_forge_world::translate::commit(head);
    let (number, event) = d.protocol.admit(
        (history::CHANNEL, run.task, run.attempt),
        worker::Admit {
            documents: None,
            documents_parent: None,
            offer: None,
            rewind: false,
            tag: repo.tag,
            branch: branch.clone(),
            expected: expected.map(temper_engine_forge_world::translate::commit),
            commit,
        },
    );
    d.send(event);
    d.settle();
    let admitted = temper_protocol_worker_wire::answer(&worker::Answer::Admitted);
    assert!(d.delivered.iter().any(|out| matches!(
        out,
        Delivery::Link {
            down: jig_domain_link::LinkDown::Asked { number: answered, answer: jig_domain_link::AskAnswer::Bytes(bytes), .. },
            ..
        } if *answered == number && *bytes == admitted
    )), "repair's push was admitted");
    d.forge.as_mut().expect("fake peer").push_prepared(repository, branch, expected, head, true);
    arrival::finish_patch(d, &run, REPAIR_PINS);
    commit
}

fn ci_tasks(d: &mut Driver, project: u32, pins: u64, mentions: u64) -> (u64, u64) {
    // Admit the Land task used by the focus read. Use the retained forge
    // projections for leaf CI and closer provenance rather than replaying
    // the whole history of each goal branch.
    let landing = arrival::start_change(d, pins, 1, "recipe", PINS_LAND);
    let mut change = d.root.forge().change(landing).expect("ordinary change").clone();
    let mut child = change.clone();
    child.task = CLOSE;
    child.change.task = CLOSE;
    child.close = Some(Box::new([]));
    observed_ci(d, child, RED_HEAD, change::Status::Failed);
    change.base.clone_from(&d.root.forge().home(project).expect("playground home").landing);
    observed_ci(d, change.clone(), RED_HEAD, change::Status::Pending);
    let mut unrelated = change.clone();
    unrelated.task = UNRELATED_CHANGE;
    unrelated.change.task = UNRELATED_CHANGE;
    unrelated.goal = None;
    observed_ci(d, unrelated, RED_HEAD, change::Status::Failed);
    let mut other = change;
    other.task = SIBLING_LAND;
    other.change.task = SIBLING_LAND;
    other.goal = Some(mentions);
    observed_ci(d, other, OTHER_HEAD, change::Status::Pending);
    observe_forge(
        d,
        forge::Event::Restore {
            record: forge::Stored::Closer(closer_fact(PINS_CLOSER, pins, landing, Box::new([CLOSE]))),
        },
    );
    observe_forge(
        d,
        forge::Event::Restore {
            record: forge::Stored::Closer(closer_fact(MENTIONS_CLOSER, mentions, SIBLING_LAND, Box::new([]))),
        },
    );
    (landing, SIBLING_LAND)
}

fn closer_fact(task: u64, goal: u64, land: u64, close_changes: Box<[u64]>) -> forge::CloserRow {
    forge::CloserRow {
        task,
        goal,
        closer: temper_engine_domain_forge_closer::Closer::new(),
        making: None,
        close_changes,
        catch_up_changes: Box::new([]),
        superseded: Box::new([]),
        landing_changes: Box::new([land]),
        done: false,
        relay: temper_engine_domain_forge_closer::relay::Relay::new(),
    }
}

fn retained_ci(d: &mut Driver, task: u64, head: api::Commit, status: change::Status) {
    let row = d.root.forge().change(task).expect("ordinary change").clone();
    observed_ci(d, row, head, status);
}

fn observed_ci(d: &mut Driver, mut row: forge::ChangeRow, head: api::Commit, status: change::Status) {
    row.change.last_head = Some(head);
    row.change.state = change::State::Ended;
    row.ci = Some(change::Ci { head, status });
    observe_forge(d, forge::Event::Restore { record: forge::Stored::Change(Box::new(row)) });
}

fn observe_forge(d: &mut Driver, event: forge::Event) {
    d.send(engine::Event::Forge(Box::new(event)));
    d.settle();
}

fn milestone_end(d: &mut Driver, task: u64, outcome: forge::MilestoneOutcome) {
    let mut row = d.root.forge().milestone(task).expect("ordinary milestone projection").clone();
    row.ended = Some(forge::MilestoneEnd { at: d.env.wall, outcome, done: 2, failed: 0, closed: 0, spent: 0 });
    observe_forge(d, forge::Event::Restore { record: forge::Stored::Milestone(row) });
}

fn accepted_pair() -> (Tour, u64) {
    let mut tour = Tour::arm(PAIR, ASK);
    history::connect_worker(&mut tour.driver, SLOTS);
    history::commit_offer(
        &mut tour.driver,
        tour.chat,
        worker::OfferFacts {
            way: Some(b"change".as_slice().into()),
            title: b"Snap dragged shapes to the grid".as_slice().into(),
            body: b"Snap to the grid in board units.".as_slice().into(),
            hook: None,
            finish: worker::FinishHook::None,
            goals: worker::DeliveryGoals::None,
        },
        None,
    );
    tour.reached(2, Some(client::TourFocus::Offer { chat: tour.chat, offer: OFFER }));
    let (task, goals) = tour.accept(115, tour.chat);
    assert!(goals.is_empty());
    (tour, task)
}

#[test]
fn a_pair_tour_ends_at_its_home_landing() {
    let (mut tour, task) = accepted_pair();
    let change = Some(client::TourFocus::ChatWork { task });
    tour.reached(3, change.clone());
    let intermediate = landing_fact(&tour.driver, task, b"goal-branch");
    observe_forge(&mut tour.driver, intermediate);
    tour.reached(3, change.clone());
    let home = landing_fact(&tour.driver, task, b"main");
    observe_forge(&mut tour.driver, home);
    tour.reached(4, change);
    end(&mut tour.driver, tour.person);
}

#[test]
fn reset_retires_an_unlanded_tour_before_late_evidence() {
    let (mut tour, task) = accepted_pair();
    let late = landing_fact(&tour.driver, task, b"main");
    let before = tour.driver.root.playground_revision();
    application(&mut tour.driver, tour.person, 82, forge::Ask::EndPlayground, false);
    tour.driver.settle();
    observe_forge(&mut tour.driver, late);
    let resetting = read(&mut tour.driver, &tour.demo, tour.person).expect("the forge is still being removed");
    assert_eq!(resetting.state, client::PlaygroundState::Resetting);
    assert!(resetting.tours.iter().all(|tour| !tour.started && tour.reached.is_none()));
    assert_eq!(tour.driver.root.playground_revision(), before + 1, "reset alone invalidates the read");
    finish_forge_removal(&mut tour.driver);
}

fn landing_fact(d: &Driver, task: u64, branch: &[u8]) -> forge::Event {
    let row = d.root.forge().change(task).expect("ordinary change");
    let entry = forge::LoggedChange {
        work: row.work.clone(),
        fixes: Box::new([]),
        signed: Box::new([]),
        task,
        pull: row.pull,
        title: row.title.clone(),
        goal: row.goal,
        milestone: row.milestone,
        person: row.person,
        goal_title: row.goal_title.clone(),
        draft: row.draft.clone(),
    };
    let record = forge::Stored::LandingLog(forge::LandingLog {
        repository: row.repository,
        landings: Box::new([forge::LoggedLanding {
            commit: OTHER_HEAD,
            branch: branch.into(),
            at: d.env.wall,
            changes: Box::new([entry]),
            tiers: Box::new([]),
            checks: None,
        }]),
        recent_main: None,
    });
    forge::Event::Restore { record }
}
