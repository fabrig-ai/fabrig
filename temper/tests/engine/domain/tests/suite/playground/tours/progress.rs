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
        Self::arm_with_landing_file(name, words, None)
    }

    fn arm_with_landing_file(name: &'static [u8], words: &[u8], landing_file: Option<&[u8]>) -> Self {
        let demo = fixture();
        let (mut driver, person) = history::history_driver(&demo);
        driver.forge = Some(seeded_peer_with_branches(&demo.story, Some(BRANCHES)));
        start_with_landing_file(&mut driver, person, landing_file);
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
        accept_offer(&mut self.driver, &self.demo, self.person, key, self.project, task, OFFER)
    }

    fn answer_card(&mut self, key: u8, card: u64) {
        let revision = self.driver.task(card).expect("live card").revisions.person;
        let token = Token::new(u64::from(key));
        send(
            &mut self.driver,
            engine::PartyInput::Act {
                act: Box::new(Act::one(
                    Actor::Party { reply: ReplyTo::new(token), sign_in: self.person, key: [key; 16] },
                    people::ApplicationScope::Project(self.project),
                    Op::AnswerPerson {
                        task: card,
                        revision,
                        result: jig_domain_contract::ops::party::PersonResult::Report {
                            words: b"Use the first policy".as_slice().into(),
                        },
                    },
                )),
                carrying: None,
                models: Box::new([]),
                kinds: Box::new([]),
            },
        );
        let outcome = self.driver.delivered.iter().find_map(|out| match out {
            Delivery::WebReply { to, reply: people::Reply::Outcome(outcome) } if *to == ReplyTo::new(token) => {
                Some(outcome)
            }
            _ => None,
        });
        assert_eq!(outcome, Some(&people::Outcome::PersonAnswered { task: card }));
    }

    #[track_caller]
    fn reached(&mut self, step: u8, focus: Option<client::TourFocus>) {
        let revision = self.armed + u32::from(step);
        assert_eq!(self.driver.root.playground_revision(), revision, "reached step {step}");
        let page = read(&mut self.driver, &self.demo, self.person).expect("running playground");
        let tour = page.tours.into_iter().find(|row| row.name.as_ref() == self.name).expect("named tour");
        assert_eq!(tour.chat, Some(self.chat));
        let reached = tour.reached.expect("tour reached a step");
        assert_eq!((reached.step, reached.revision, reached.focus), (step, revision, focus));
        assert!(reached.since.expect("observation wall time") <= self.driver.env.wall.as_nanos());
    }
}

fn work(tasks: &[u64]) -> client::TourFocus {
    client::TourFocus::Work { tasks: tasks.into() }
}

fn running(d: &Driver, task: u64) -> bool {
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
    assert!(running(&tour.driver, conflict) && running(&tour.driver, cache), "two unrelated goals running");

    let (task, [pins, mentions]) = accept_comments(&mut tour);
    for goal in [pins, mentions] {
        let row = tour.driver.task(goal).expect("accepted Comments goal");
        assert!(matches!(row.phase, tasks::Phase::Active(_)), "goal T{goal}: {:?}", row.phase);
    }
    // The Offline goals occupy the other slots; the Comments agent runs cannot overlap yet.
    assert!(running(&tour.driver, pins) ^ running(&tour.driver, mentions), "only one bound goal has a slot");
    tour.reached(4, Some(work(&[pins, mentions])));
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
    assert!(running(&tour.driver, pins) && running(&tour.driver, mentions), "both bound goals now have slots");
    tour.reached(4, Some(work(&[pins, mentions])));

    let unbound_question = arrival::ask_at_chat(&mut tour.driver, conflict, offline, offline_chat, OFFLINE_QUESTION);
    let unbound = arrival::start_change(&mut tour.driver, conflict, 2, "recipe", OFFLINE_PATCH);
    retained_ci(&mut tour.driver, unbound, RED_HEAD, change::Status::Failed);
    tour.reached(4, Some(work(&[pins, mentions])));
    park(&mut tour.driver, conflict, 0);
    let unrelated_card = arrival::ask_by_card(&mut tour.driver, offline_chat, conflict, unbound_question);
    park(&mut tour.driver, offline_chat, 0);

    let (landing_row, sibling) = ci_tasks(&mut tour.driver, tour.project, pins, mentions);
    let landing = landing_row.task;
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
    let question = arrival::ask_at_chat(&mut tour.driver, mentions, task, tour.chat, COMMENT_QUESTION);
    tour.reached(6, Some(work(&[pins])));
    let card = arrival::ask_by_card(&mut tour.driver, tour.chat, mentions, question);
    let need = Some(client::TourFocus::Need { task: tour.chat, message: question });
    tour.reached(7, need.clone());
    let (guest, session) = guest(&mut tour.driver);
    let outside = read(&mut tour.driver, &tour.demo, session).expect("playground without project membership");
    assert_eq!((outside.tours[1].chat, outside.tours[1].work), (None, None));
    let reached = outside.tours[1].reached.as_ref().expect("public tour progress");
    assert_eq!(reached.step, 7);
    assert_eq!(reached.focus, None);
    add_member(&mut tour.driver, tour.person, tour.project, guest);
    let member = read(&mut tour.driver, &tour.demo, session).expect("member's playground");
    assert_eq!((member.tours[1].chat, member.tours[1].work), (Some(tour.chat), Some(task)));
    assert_eq!(
        member.tours[1].reached.as_ref().unwrap().focus,
        None,
        "membership cannot show another person's question"
    );
    tour.answer_card(116, unrelated_card);
    tour.reached(7, need.clone());

    let answered_at = tour.driver.env.wall.as_nanos() + 1_000_000_000;
    tour.driver.env.wall = skein_lib::Wall::from_nanos(answered_at);
    tour.answer_card(117, card);
    tour.reached(8, Some(work(&[task])));
    let answered = Some(client::TourQuestion { task: tour.chat, message: question, card: Some(card) });
    let owner = read(&mut tour.driver, &tour.demo, tour.person).expect("owner's playground");
    assert_eq!(owner.tours[1].reached.as_ref().unwrap().since, Some(answered_at));
    assert_eq!(owner.tours[1].answered_question, answered);
    let member = read(&mut tour.driver, &tour.demo, session).expect("member's playground");
    assert_eq!(member.tours[1].answered_question, None);
    park(&mut tour.driver, mentions, 0);

    // The milestone projection already produces this terminal in the full walk.
    // Use its typed outcomes here instead of replaying every goal's closer.
    milestone_end(&mut tour.driver, task, forge::MilestoneOutcome::Ended);
    tour.reached(8, Some(work(&[task])));
    milestone_end(&mut tour.driver, task, forge::MilestoneOutcome::Complete);
    tour.reached(9, Some(work(&[task])));
    let owner = read(&mut tour.driver, &tour.demo, tour.person).expect("completed playground");
    assert_eq!(owner.tours[1].answered_question, answered);
    // Put the bound change's connector row back before the real reset and cold
    // comparison; only the guide reads above use its synthetic main-landing fact.
    observe_forge(&mut tour.driver, forge::Event::Restore { record: forge::Stored::Change(Box::new(landing_row)) });
    end(&mut tour.driver, tour.person);
}

#[test]
fn a_tour_follows_ci_on_the_goals_own_change() {
    const RULE: &[u8] = b"[[rules]]\npattern = { segments = ['branch'], last = 'open', value = '' }\n\
        enforce = true\nci = true\nup_to_date = true\npull_request = true\n";
    let mut tour = Tour::arm_with_landing_file(MILESTONE, COMMENTS, Some(RULE));
    history::connect_worker(&mut tour.driver, SLOTS);
    let (milestone, [pins, _]) = accept_comments(&mut tour);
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
    let before = tour.driver.root.playground_revision();
    milestone_end(&mut tour.driver, milestone, forge::MilestoneOutcome::Complete);
    let page = read(&mut tour.driver, &tour.demo, tour.person).expect("completed playground");
    assert_eq!(page.tours[1].answered_question, None, "no answer was made");
    let reach = page.tours[1].reached.as_ref().expect("completion passes the question and its answer");
    assert_eq!((reach.step, reach.revision, reach.focus.as_ref()), (9, before + 1, Some(&work(&[milestone]))));
    end(&mut tour.driver, tour.person);
}

#[test]
fn a_milestone_tour_reaches_its_accepted_milestone_before_two_goals_run_side_by_side() {
    let mut tour = Tour::arm(MILESTONE, COMMENTS);
    history::connect_worker(&mut tour.driver, SLOTS);
    let goal = |name: &[u8], title: &[u8], after: &[&[u8]], line| worker::Goal {
        name: name.into(),
        title: title.into(),
        after: skein_lib::List::from_boxed(after.iter().map(|name| Box::from(*name)).collect()),
        budget: Some(20),
        words: b"Place a pin in board coordinates.".as_slice().into(),
        line,
        budget_line: Some(line + 1),
    };
    let goals = [goal(b"pins", PINS, &[], 3), goal(b"mentions", MENTIONS, &[b"pins"], 8)];
    history::commit_offer(
        &mut tour.driver,
        tour.chat,
        worker::OfferFacts {
            wake: false,
            way: Some(MILESTONE.into()),
            title: b"The offered milestone".as_slice().into(),
            body: b"Two goals, the second after the first".as_slice().into(),
            hook: None,
            finish: worker::FinishHook::None,
            goals: worker::DeliveryGoals::Read(worker::Goals { goals: skein_lib::List::from_boxed(Box::new(goals)) }),
        },
        None,
    );
    tour.reached(2, Some(client::TourFocus::Offer { chat: tour.chat, offer: OFFER }));
    let (task, goals) = tour.accept(115, tour.chat);
    let [pins, mentions] = *goals else { panic!("the fixture offered two goals") };
    assert!(matches!(tour.driver.task(pins).expect("first goal").phase, tasks::Phase::Active(_)));
    assert_eq!(tour.driver.task(mentions).expect("dependent goal").phase, tasks::Phase::Waiting);
    tour.reached(3, Some(work(&[task])));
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
    let lease = expected.map(temper_engine_forge_world::translate::commit);
    admit_patch(d, (history::CHANNEL, run.task, run.attempt), repo, lease, commit);
    d.forge.as_mut().expect("fake peer").push_prepared(repository, branch, expected, head, true);
    arrival::finish_patch(d, &run, REPAIR_PINS);
    commit
}

fn ci_tasks(d: &mut Driver, project: u32, pins: u64, mentions: u64) -> (forge::ChangeRow, u64) {
    // Admit the Land task used by the focus read. Use the retained forge
    // projections for leaf CI and closer provenance rather than replaying
    // the whole history of each goal branch.
    let landing = arrival::start_change(d, pins, 1, "recipe", PINS_LAND);
    let original = d.root.forge().change(landing).expect("ordinary change").clone();
    let mut change = original.clone();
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
    (original, SIBLING_LAND)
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
            wake: false,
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
    // A wall reading deliberately distinct from the timer clock.
    tour.driver.env.wall = skein_lib::Wall::from_nanos(1_234_567_890);
    let (task, goals) = tour.accept(115, tour.chat);
    assert!(goals.is_empty());
    (tour, task)
}

#[test]
fn a_pair_tour_ends_at_its_home_landing() {
    let (mut tour, task) = accepted_pair();
    let change = Some(client::TourFocus::ChatWork { task });
    tour.reached(3, change.clone());
    let initial = read(&mut tour.driver, &tour.demo, tour.person).expect("accepted work");
    assert_eq!((initial.tours[0].chat, initial.tours[0].work), (Some(tour.chat), Some(task)));
    assert_eq!(initial.tours[0].reached.as_ref().unwrap().since, Some(1_234_567_890));
    let later = tour.driver.env.now.saturating_add(Duration::from_secs(2));
    tour.driver.advance_to(later);
    assert_eq!(
        read(&mut tour.driver, &tour.demo, tour.person),
        Some(initial),
        "a later read keeps the first observation"
    );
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
    assert!(resetting.tours.iter().all(|tour| tour.chat.is_none() && tour.work.is_none()));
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
        attempts: Box::new([]),
        recent_main: None,
    });
    forge::Event::Restore { record }
}
