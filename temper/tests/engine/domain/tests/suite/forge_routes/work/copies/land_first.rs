//! The checked offer pins the landing exit as well as the work that follows it
//! (temper/docs/design/domain/copies/offers.md, 3.4 and 9).
use super::super::super::{
    goal_landing,
    work_documents::{edit, record, save},
};
use super::{
    delegate::{chat, close_handover, refuse_finish},
    milestone::{act, unadopted_milestone},
    multiple::{GOALS, UNBUDGETED_GOALS, deliver_exit, deliver_milestone},
    *,
};
use forge_top::{CopyOfferState as State, LandRefusal};
use jig_domain_contract::{recipes::WorkOrigin, settings::Budgets};
use jig_domain_core::{Bound, Thing, Unbounded, Wait, WaitKind, WaitObject, documents, reads};
use temper_client_protocol_wire::waits::{COPY_LANDING, THING_OFFER};
use temper_protocol_temper_dir::{read_change, write_change};

const GOAL_WAY: &[u8] = b"goal";
const GOAL_PATH: &[u8] = b".temper/ways/goal.toml";
const LAND: &[u8] = b"land";
const GOAL_BUDGET: u64 = 700;
const LAND_BUDGET: u64 = 105;
const MILESTONE_BUDGET: u64 = 6_000;
const ACCEPT: u8 = 185;
const WORK_PROMPT: &[u8] = b"It lands nothing by itself.";
const FIRST_PROMPT: &[u8] = b"First this lands at once; then the work starts. It lands nothing by itself.";

fn stock_goal_chat() -> (World, u64, engine::Assignment) {
    let mut world = world();
    let (holder, run) = chat(&mut world);
    (world, holder, run)
}

#[test]
fn a_stock_goal_at_the_copy_base_starts_without_landing() {
    let (mut world, holder, run) = stock_goal_chat();
    let base = raw_commit(copy(&world, holder).base);
    deliver_as(&mut world, &run, base, offer_facts(wire::FinishHook::Same, Some(GOAL_WAY), None));
    assert!(copy(&world, holder).offer(1).expect("stock Goal offer").landing.is_none());

    let before = world.root.deployment().tasks;
    let answer = accept(&mut world, ACCEPT, accept_request(holder, 1));
    let (goal, _) = work_started(&answer, None);
    assert_eq!(goal, before + 1);
    assert_eq!(world.root.deployment().tasks, goal, "only the goal was opened");
    assert!(copy(&world, holder).change.is_none());
    assert_eq!(first_turn(&mut world, goal).task, goal);
    world.close();
}

#[test]
fn a_stock_goal_starts_at_main_after_its_offered_edit_lands() {
    const FILE: &[u8] = b"chat.txt";
    const EDIT: &[u8] = b"Checked edit";
    let (mut world, holder, run) = stock_goal_chat();
    let branch = run.workspace.repositories[0].push.as_deref().expect("copy branch");
    let head = world.run_push_edit(&run, branch, FILE, EDIT, 1);
    deliver_as(&mut world, &run, head, offer_facts(wire::FinishHook::Same, Some(GOAL_WAY), None));
    let offer = copy(&world, holder).offer(1).expect("stock Goal offer");
    assert_eq!(offer.landing.as_ref().expect("preliminary landing").way.as_ref(), LAND);
    assert_eq!(offer.commit, translate::commit(head));

    let answer = accept(&mut world, ACCEPT, accept_request(holder, 1));
    let change = copy(&world, holder).change.expect("linked landing").task;
    let (goal, _) = work_started(&answer, Some(change));
    let opened = world.store.change(change).expect("opened landing change");
    assert_eq!(opened.way_policy.as_ref().and_then(|policy| policy.way.as_deref()), Some(LAND));
    assert_eq!(opened.kept, Some(translate::commit(head)));
    assert_eq!(live_task(&world, goal).waiting_on.as_ref(), &[change]);
    assert!(!world.assigned.iter().any(|run| run.task == goal));

    wait_landed(&mut world, CHANNEL, holder, change, head);
    let run = first_turn(&mut world, goal);
    let branch = run.workspace.repositories[0].push.as_deref().expect("goal branch");
    let tip = world.main_tip();
    assert_eq!(world.fake.branch(REPO_PATH, branch), Some(tip));
    let landed = world.fake.object(tip).expect("landed tree");
    assert_eq!(landed.tree.get(FILE).map(Box::as_ref), Some(EDIT));
    world.close();
}

fn land_first_world() -> World {
    goal_world(unadopted_milestone(), LAND_AT_ONCE)
}

fn goal_world(world: World, land: &[u8]) -> World {
    let goal = [b"takes = ['diff', 'words']\n".as_slice(), GOAL].concat();
    method_world(
        world,
        &[
            (WAY_FILE, b"offer = ['land', 'goal']\n"),
            (CHARTER, CHARTER_WORDS),
            (b".temper/charters/chat.md", CHARTER_WORDS),
            (EXIT_FILE, land),
            (GOAL_PATH, &goal),
        ],
    )
}

#[test]
fn a_goal_offer_pins_the_projects_landing_exit_past_the_base() {
    let mut world = land_first_world();
    let (task, first) = chat(&mut world);
    let head = deliver_exit(&mut world, &first, GOAL_WAY, b"Checked edit");
    let goal = copy(&world, task).offer(1).unwrap().clone();
    assert_ne!(goal.commit, goal.base);
    assert!(goal.recipe_digest.is_some());
    assert_eq!(goal.prompt.as_ref(), FIRST_PROMPT);

    let next = say(&mut world, task, 182);
    deliver_as(&mut world, &next, head, offer_facts(wire::FinishHook::Same, Some(LAND), None));
    let land = copy(&world, task).offer(2).unwrap();
    let landing = goal.landing.as_ref().expect("landing pinned when the offer settled");
    assert_eq!(landing.way.as_ref(), LAND);
    assert_eq!(land.landing, None, "a landing exit never has a preliminary landing");
    assert_eq!(landing.recipe, land.recipe);
    assert_eq!(landing.spend, Some(105));
    assert_eq!(landing.spend, land.spend);
    world.close();
}

#[test]
fn a_goal_offer_at_the_copy_base_has_no_preliminary_landing() {
    let mut world = land_first_world();
    let (task, run) = chat(&mut world);
    let base = raw_commit(copy(&world, task).base);
    let facts = wire::OfferFacts { wake: true, ..offer_facts(wire::FinishHook::Same, Some(GOAL_WAY), None) };
    deliver_as(&mut world, &run, base, facts);
    let offer = copy(&world, task).offer(1).unwrap();
    assert!(offer.wake);
    assert_eq!(offer.commit, offer.base);
    assert_eq!(offer.landing, None);
    assert_eq!(offer.prompt.as_ref(), WORK_PROMPT);
    let before = world.root.deployment().tasks;
    let (goal, _) = work_started(&accept(&mut world, ACCEPT, goal_call(task, 1)), None);
    assert_eq!(goal, before + 1);
    assert!(live_task(&world, goal).dependencies.is_empty());
    assert_eq!(first_turn(&mut world, goal).task, goal);
    assert!(copy(&world, task).change.is_none());
    world.close();
}

#[test]
fn a_changed_preliminary_landing_reoffers_the_same_goal_commit() {
    let mut world = land_first_world();
    let (task, run) = chat(&mut world);
    let head = deliver_exit(&mut world, &run, GOAL_WAY, b"Checked edit");
    let old = copy(&world, task).offer(1).unwrap().clone();
    let revised = std::str::from_utf8(LAND_AT_ONCE).unwrap().replace("ci = false", "ci = true");
    let revision = observe_revision(&mut world, &[(EXIT_FILE, revised.as_bytes())]);
    assert!(revision > old.revision);
    assert_eq!(
        application(&mut world, 182, 182, Application::AcceptOffer(accept_request(task, 1))),
        ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused {
            task,
            offer: 1,
            reason: forge_top::LandRefusal::RecipeChanged {
                way: LAND.into(),
                offered_revision: old.revision,
                current_revision: revision,
                again: Some(2),
            },
        }),
    );
    let again = copy(&world, task).offer(2).unwrap();
    assert_eq!(again.way.as_deref(), Some(GOAL_WAY));
    assert_eq!((again.commit, again.base, again.recipe_digest), (old.commit, old.base, old.recipe_digest));
    assert_eq!(again.revision, revision);
    assert_eq!(again.prompt.as_ref(), b"First this lands after CI; then the work starts. It lands nothing by itself.");
    let old_landing = old.landing.unwrap();
    let mut changed = read_change(&old_landing.recipe).unwrap();
    changed.landing.ci = true;
    assert_eq!(again.landing, Some(forge_top::OfferLanding { recipe: write_change(&changed), ..old_landing }));
    assert_eq!(world.fake.branch(REPO_PATH, &run.workspace.repositories[0].copy.as_ref().unwrap().offer), Some(head));
    assert!(copy(&world, task).change.is_none());
    world.close();
}

#[test]
fn a_removed_exit_after_the_landing_refuses_the_work_and_leaves_the_offer_standing() {
    let mut world = goal_world(unadopted_milestone(), land_with_ci().as_bytes());
    let (holder, run) = chat(&mut world);
    deliver_exit(&mut world, &run, GOAL_WAY, b"Checked edit");
    let call = goal_call(holder, 1);
    let change = world.root.deployment().tasks + 1;
    world.held_milestone_starts = Some(Vec::new());
    send_application(&mut world, ACCEPT, u64::from(ACCEPT), Application::AcceptOffer(call));
    assert_eq!(wait_link(&mut world, holder, 1), change);
    let linked = copy(&world, holder).change;
    observe_revision(&mut world, &[(WAY_FILE, b"offer = ['land']\n")]);
    assert_eq!(world.root.deployment().tasks, change, "no work before the continuation");
    let held = world.held_milestone_starts.take().expect("holding the delegate's start");
    assert_eq!(held.len(), 1);
    for event in held {
        world.send(event);
    }
    let refusal = ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused {
        task: holder,
        offer: 1,
        reason: LandRefusal::WayNotExit { way: GOAL_WAY.into(), exits: Box::new([LAND.into()]), again: None },
    });
    assert_eq!(accept(&mut world, ACCEPT, call), refusal);
    assert_eq!(world.root.deployment().tasks, change, "only the change was created");
    let row = copy(&world, holder);
    assert_eq!(row.change, linked);
    assert_eq!(row.offer(1).unwrap().state, State::Standing);
    assert!(row.milestone_start(1).is_none());
    assert_eq!(application(&mut world, ACCEPT, u64::from(ACCEPT) + 1, Application::AcceptOffer(call)), refusal);
    super::super::super::cancel_task_with_key(&mut world, change, 188);
    world.close();
}

fn goal_call(holder: u64, offer: u32) -> forge_top::AcceptOffer {
    forge_top::AcceptOffer { budget: forge_top::OpenBudget::Amount(GOAL_BUDGET), ..accept_request(holder, offer) }
}

fn accept(world: &mut World, key: u8, call: forge_top::AcceptOffer) -> ApplicationAnswer {
    application(world, key, u64::from(key), Application::AcceptOffer(call))
}

fn work_started(answer: &ApplicationAnswer, landing: Option<u64>) -> (u64, &[u64]) {
    let ApplicationAnswer::Adopt(ApplicationOutcome::OfferStarted { task, after, goals }) = answer else {
        panic!("work did not start: {answer:?}");
    };
    assert_eq!(*after, landing);
    (*task, goals)
}

fn land_with_ci() -> String {
    std::str::from_utf8(LAND_AT_ONCE).expect("landing recipe text").replace("ci = false", "ci = true")
}

fn wait_link(world: &mut World, holder: u64, offer: u32) -> u64 {
    for _ in 0..BOUND {
        if let Some(start) = copy(world, holder).milestone_start(offer) {
            assert_eq!(start.milestone, 0, "cut at the saved landing, before starting the work");
            assert!(start.awaiting_work());
            let change = start.landing.expect("the committed landing is the first checkpoint");
            let copy = copy(world, holder);
            assert_eq!(copy.change.expect("linked landing").task, change);
            assert_eq!(copy.offer(offer).expect("selected offer").state, State::Starting { task: change });
            return change;
        }
        world.tick();
    }
    panic!("missing landing checkpoint: {:?}", world.work_answers);
}

#[test]
fn a_goal_waits_for_its_handed_change_and_the_chat_replays_from_the_offer() {
    let mut world = goal_world(unadopted_milestone(), land_with_ci().as_bytes());
    let (holder, run) = chat(&mut world);
    let copy_ref = run.workspace.repositories[0].push.as_deref().unwrap();
    let offer_ref = &run.workspace.repositories[0].copy.as_ref().unwrap().offer;
    let raw = world.run_push_edit(&run, copy_ref, b"chat.txt", b"Checked edit", 1);
    let facts = wire::OfferFacts { wake: true, ..offer_facts(wire::FinishHook::Same, Some(GOAL_WAY), None) };
    deliver_as(&mut world, &run, raw, facts);
    let head = translate::commit(raw);
    let (pool, before) = test_access::core(world.root.test_engine()).person_pool(PROJECT, 1);
    let change = world.root.deployment().tasks + 1;
    let accepting = world.env.wall;
    let answer = accept(&mut world, ACCEPT, goal_call(holder, 1));
    let (goal, goals) = work_started(&answer, Some(change));
    let no_goals: &[u64] = &[];
    assert_eq!(goals, no_goals);
    assert_eq!(goal, change + 1);
    let origin = WorkOrigin { task: holder, party: 1, title: b"Fix a typo in the docs".as_slice().into() };
    assert_origin(&world, change, &origin);
    assert_origin(&world, goal, &origin);

    let copy_row = copy(&world, holder);
    let offer = copy_row.offer(1).unwrap();
    assert_eq!(offer.state, State::Started { task: goal });
    assert_eq!(offer.prompt.as_ref(), b"First this lands after CI; then the work starts. It lands nothing by itself. The chat wakes when what lands first lands, or when it won't.");
    let linked = copy_row.change.unwrap();
    assert_eq!(
        (linked.task, linked.offer, linked.landed, linked.onto, linked.commit),
        (change, 1, false, None, Some(head))
    );
    assert!((accepting..=world.env.wall).contains(&linked.wake.expect("preliminary landing took wake")));
    let handed = live_task(&world, change);
    assert_eq!(handed.requester, tasks::Party::Person(1));
    assert_eq!(handed.funder, pool);
    assert_eq!(handed.numbers.budget, LAND_BUDGET);
    assert_eq!(test_access::core(world.root.test_engine()).work(change).unwrap().name.as_ref(), LAND);
    assert!(handed.spec.parameters.contains(&tasks::Parameter::Number { name: 20, value: holder }));
    assert!(handed.spec.parameters.contains(&tasks::Parameter::Bytes { name: 10, value: offer.title.clone() }));
    assert!(handed.spec.parameters.contains(&tasks::Parameter::Bytes {
        name: 19,
        value: [offer_ref.as_ref(), b":", &forge_top::commit_text(&head)].concat().into_boxed_slice(),
    }));
    assert_eq!(handed.spec.words.as_ref(), b"The chat's edit\n\nChecked changes");
    let task = live_task(&world, goal);
    assert_eq!((task.root, task.requester, task.funder), (holder, tasks::Party::Task(holder), pool));
    assert_eq!(task.spec.words.as_ref(), b"The chat's edit\n\nChecked changes");
    assert_eq!(task.numbers.budget, GOAL_BUDGET);
    assert_eq!(
        test_access::core(world.root.test_engine()).person_pool(PROJECT, 1).1.reserved,
        before.reserved + GOAL_BUDGET + LAND_BUDGET
    );
    assert_eq!(task.dependencies.as_ref(), &[change]);
    assert!(matches!(task.phase, tasks::Phase::Waiting));
    assert!(!world.assigned.iter().any(|run| run.task == goal));

    wait_landed(&mut world, CHANNEL, holder, change, raw);
    assert_eq!(first_turn(&mut world, goal).task, goal);
    let Some(forge_top::CopyDue::Replay { from, onto }) = copy(&world, holder).due else { panic!("replay due") };
    assert_eq!(from, head);
    assert_eq!(copy(&world, holder).offer(1).unwrap().state, State::Started { task: goal });
    let next = say(&mut world, holder, 188);
    assert_eq!(
        next.workspace.repositories[0].start,
        engine::ForgeStart::Replay { branch: copy_ref.into(), from: head, onto }
    );
    close_handover(&mut world, holder);
    goal_landing::finish_run(
        &mut world,
        &next,
        tasks::TaskResult::Report { raised: Box::new([]), words: b"Done".as_slice().into() },
    );
    for _ in 0..BOUND {
        if goal_landing::ended(&world, holder).is_some()
            && !world.store.rows.contains_key(&Key::Forge(forge_top::Key::Copy(holder)))
        {
            break;
        }
        world.tick();
    }
    assert!(goal_landing::ended(&world, holder).is_some(), "source chat closed");
    assert!(!world.store.rows.contains_key(&Key::Forge(forge_top::Key::Copy(holder))));
    assert_eq!(live_task(&world, goal).requester, tasks::Party::Person(1));
    let goal_way = [b"takes = ['diff', 'words']\n".as_slice(), GOAL, b"\n# Next revision\n"].concat();
    let revision = observe_revision(&mut world, &[(GOAL_PATH, &goal_way)]);
    assert_eq!(
        application(&mut world, 190, 190, Application::MoveWork { task: goal }),
        ApplicationAnswer::Work(WorkOutcome::Moved { revision })
    );
    assert_origin(&world, goal, &origin);
    let key = Key::Core(core::Key::Tasks(tasks::Key::Work(goal)));
    let Some(Record::Core(core::Record::Tasks(tasks::Stored::Work(saved)))) = world.store.rows.get(&key) else {
        panic!("the moved delegate's work was saved");
    };
    assert_eq!(saved.recipes.revision, revision);
    assert_eq!(saved.recipes.origin, Some(origin));
    world.close();
}

#[test]
fn a_chats_landing_wait_is_listed_while_parked_until_landing() {
    const OFFER: u32 = 1;
    const WORK_AGAIN: u8 = 187;
    let mut world = goal_world(unadopted_milestone(), land_with_ci().as_bytes());
    let (holder, run) = chat(&mut world);
    let copy_ref = run.workspace.repositories[0].push.as_deref().expect("copy ref");
    let head = world.run_push_edit(&run, copy_ref, b"chat.txt", b"Checked edit", 1);
    let facts = wire::OfferFacts { wake: true, ..offer_facts(wire::FinishHook::Same, Some(LAND), None) };
    deliver_as(&mut world, &run, head, facts);
    let ApplicationAnswer::Adopt(ApplicationOutcome::OfferLanding { task: change }) =
        accept(&mut world, ACCEPT, accept_request(holder, OFFER))
    else {
        panic!("the offer opens its landing change");
    };
    let since = copy(&world, holder).change.expect("linked change").wake.expect("waking offer");
    let landing_wait = Wait {
        task: holder,
        kind: WaitKind::Step,
        object: WaitObject::Procedure {
            step: COPY_LANDING,
            things: skein_lib::List::from_boxed(Box::new([Thing {
                what: THING_OFFER,
                number: u64::from(OFFER),
                owner: None,
            }])),
        },
        since,
        bound: Bound::None(Unbounded::Behind(change)),
        hears: Some(tasks::EscalationHolder::Person(jig_test_profile::fixtures::QUERY_REQUESTER)),
        deferral: None,
    };
    assert_chat_landing_wait(&mut world, &landing_wait, true);
    let next = say(&mut world, holder, WORK_AGAIN);
    assert_chat_landing_wait(&mut world, &landing_wait, false);
    reply(&mut world, &next, engine::Parts::none());
    assert_chat_landing_wait(&mut world, &landing_wait, true);
    wait_landed(&mut world, CHANNEL, holder, change, head);
    assert_chat_landing_wait(&mut world, &landing_wait, false);
    world.close();
}

fn assert_chat_landing_wait(world: &mut World, wait: &Wait, visible: bool) {
    let holder = wait.task;
    let reads::Answer::Document(document) = world.party_read(reads::Read::Task { task: holder }) else {
        panic!("chat document")
    };
    let documents::Document::Task(chat) = *document else { panic!("task document") };
    if visible {
        assert_eq!(chat.waits.as_slice().first(), Some(wait));
        assert_eq!(chat.wait.as_ref(), Some(wait));
    } else {
        assert!(!chat.waits.iter().any(|row| row.object == wait.object), "{:?}", chat.waits);
        assert!(chat.wait.as_ref().is_none_or(|row| row.object != wait.object));
    }
    let query = documents::TaskQuery { project: Some(PROJECT), ..jig_test_profile::fixtures::own_tasks() };
    let reads::Answer::Tasks(page) = world.party_read(reads::Read::Tasks { query, live: None, ended: None }) else {
        panic!("chat's project task lines")
    };
    let line = page.live.iter().find(|line| line.chip.number == holder).expect("chat line");
    assert_eq!(line.wait, chat.wait);
}

fn assert_origin(world: &World, task: u64, origin: &WorkOrigin) {
    let work = test_access::core(world.root.test_engine()).work(task).expect("live work");
    assert_eq!(work.origin.as_ref(), Some(origin), "start snapshot of work {task}");
}

fn set_left(world: &mut World, key: u8, left: u64) {
    let (_, pool) = test_access::core(world.root.test_engine()).person_pool(PROJECT, 1);
    act(world, key, Op::SetPool { person: 1, budget: pool.reserved + pool.spent + pool.spent_below + left });
    world.drain_cut();
}

#[test]
fn a_refused_goal_leaves_its_landing_and_the_next_accept_reuses_it() {
    const SHORT: u64 = GOAL_BUDGET - 1;
    let mut world = goal_world(unadopted_milestone().with_budgets_on(), land_with_ci().as_bytes());
    let (holder, run) = chat(&mut world);
    let head = deliver_exit(&mut world, &run, GOAL_WAY, b"Checked edit");
    let call = goal_call(holder, 1);
    let change = world.root.deployment().tasks + 1;
    set_left(&mut world, 181, LAND_BUDGET + SHORT);
    let refusal = accept(&mut world, ACCEPT, call);
    assert!(
        matches!(
            refusal,
            ApplicationAnswer::Adopt(ApplicationOutcome::CoreRefused(people::Refusal::Authority {
                lacking: people::Lack::Budget { needs: GOAL_BUDGET, left: SHORT },
                ..
            }))
        ),
        "{refusal:?}"
    );
    assert_eq!(world.root.deployment().tasks, change, "only the change was created");
    let linked = forge_top::CopyChange {
        wake: None,
        task: change,
        offer: 1,
        landed: false,
        onto: None,
        commit: Some(translate::commit(head)),
    };
    assert_eq!(copy(&world, holder).change, Some(linked));
    assert_eq!(copy(&world, holder).offer(1).unwrap().state, State::Standing);
    assert!(copy(&world, holder).milestone_start(1).is_none());

    set_left(&mut world, 186, GOAL_BUDGET);
    assert_eq!(accept(&mut world, ACCEPT, call), refusal, "the first key kept its refusal");
    let answer = accept(&mut world, 187, call);
    let (goal, _) = work_started(&answer, Some(change));
    assert_eq!(goal, change + 1);
    assert_eq!(copy(&world, holder).change, Some(linked));
    assert_eq!(live_task(&world, goal).waiting_on.as_ref(), &[change]);
    assert_eq!(accept(&mut world, 187, call), answer);
    assert_eq!(
        accept(&mut world, 188, call),
        ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused {
            task: holder,
            offer: 1,
            reason: LandRefusal::Started { task: goal },
        })
    );
    world.close();
}

#[test]
fn a_red_preliminary_change_is_held_for_the_chat_while_its_goal_waits() {
    let mut world = goal_world(unadopted_milestone(), land_with_ci().as_bytes());
    let (holder, run) = chat(&mut world);
    let head = deliver_exit(&mut world, &run, GOAL_WAY, b"Checked edit");
    goal_landing::status(&mut world, head, raw::Check::Failed);
    let change = world.root.deployment().tasks + 1;
    let answer = accept(&mut world, ACCEPT, goal_call(holder, 1));
    let (goal, _) = work_started(&answer, Some(change));
    wait_repair_hold(&mut world, holder, change, head);
    assert_eq!(live_task(&world, goal).waiting_on.as_ref(), &[change]);
    let next = say(&mut world, holder, 188);
    assert_eq!(
        next.messages.iter().filter(|word| word.words.starts_with(format!("Change {change}:").as_bytes())).count(),
        1
    );
    assert!(!world.assigned.iter().any(|run| run.task == goal));
    world.close();
}

#[test]
fn a_budgetless_landing_reserves_nothing_and_failure_or_close_holds_the_goal() {
    let land = land_with_ci().replace("budget = 1.05\n", "");
    for failed in [false, true] {
        let mut world = goal_world(unadopted_milestone().with_budgets_on().with_finish_job(), land.as_bytes());
        let (holder, run) = chat(&mut world);
        let branch = run.workspace.repositories[0].push.as_deref().unwrap();
        let head = world.run_push_edit(&run, branch, b"chat.txt", b"Checked edit", 1);
        let hook = if failed { wire::FinishHook::Other } else { wire::FinishHook::Same };
        deliver_as(&mut world, &run, head, offer_facts(hook, Some(GOAL_WAY), None));
        set_left(&mut world, 181, GOAL_BUDGET);
        let change = world.root.deployment().tasks + 1;
        let answer = accept(&mut world, ACCEPT, goal_call(holder, 1));
        let (goal, _) = work_started(&answer, Some(change));
        assert_eq!(live_task(&world, change).numbers.budget, 0);
        assert_eq!(live_task(&world, goal).numbers.budget, GOAL_BUDGET);
        assert_eq!(live_task(&world, goal).waiting_on.as_ref(), &[change]);
        if failed {
            refuse_finish(&mut world);
        } else {
            super::super::super::cancel_task_with_key(&mut world, change, 188);
        }
        for _ in 0..BOUND {
            if matches!(live_task(&world, goal).phase, tasks::Phase::Held { why: tasks::Hold::Dependency(task), .. } if task == change)
            {
                break;
            }
            world.tick();
        }
        assert!(
            matches!(live_task(&world, goal).phase, tasks::Phase::Held { why: tasks::Hold::Dependency(task), .. } if task == change)
        );
        assert!(!world.assigned.iter().any(|run| run.task == goal));
        world.close();
    }
}

fn offered_milestone() -> (World, forge_top::AcceptOffer, u64) {
    offered_milestone_with(Budgets::On, GOALS)
}

fn offered_milestone_with(budgets: Budgets, file: &[u8]) -> (World, forge_top::AcceptOffer, u64) {
    let method = [b"takes = ['diff', 'words', 'documents']\n".as_slice(), GATHER].concat();
    let mut world = method_world(
        unadopted_milestone().with_budgets_on(),
        &[
            (WAY_FILE, b"offer = ['land', 'milestone']\n"),
            (CHARTER, CHARTER_WORDS),
            (b".temper/charters/chat.md", CHARTER_WORDS),
            (EXIT_FILE, land_with_ci().as_bytes()),
            (b".temper/ways/milestone.toml", &method),
        ],
    );
    set_budgets(&mut world, 178, budgets);
    let (holder, run) = chat(&mut world);
    let documents = save(&mut world, &run, None, b"goals.md", file, edit(b"goals.md", wire::DocumentEdit::Added));
    deliver_milestone(&mut world, &run, file);
    let call =
        forge_top::AcceptOffer { budget: forge_top::OpenBudget::Amount(MILESTONE_BUDGET), ..accept_request(holder, 1) };
    (world, call, documents)
}

#[test]
fn an_unbudgeted_milestone_refuses_before_opening_its_preliminary_landing() {
    let (mut world, call, _) = offered_milestone_with(Budgets::Off, UNBUDGETED_GOALS);
    set_budgets(&mut world, 181, Budgets::On);
    world.drain_cut();
    let standing = copy(&world, call.task).clone();
    assert!(standing.offer(call.offer).unwrap().landing.is_some());
    let before = world.root.deployment().tasks;
    assert_eq!(
        accept(&mut world, ACCEPT, call),
        ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused {
            task: call.task,
            offer: call.offer,
            reason: LandRefusal::Words {
                words: b"offer 1's goal `reads` has no budget: it was offered while budgets were off; the chat delivers it again".as_slice().into(),
            },
        })
    );
    world.drain_cut();
    assert_eq!(world.root.deployment().tasks, before);
    assert_eq!(copy(&world, call.task), &standing);
    world.close();
}

#[test]
fn a_milestone_resumes_after_the_landing_and_keeps_each_goals_waits() {
    let (mut world, call, documents) = offered_milestone();
    let before = world.root.deployment().tasks;
    let short = forge_top::AcceptOffer { budget: forge_top::OpenBudget::Amount(MILESTONE_BUDGET - 1), ..call };
    let refused = accept(&mut world, 181, short);
    assert!(
        matches!(refused, ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused { reason: LandRefusal::Words { ref words }, .. }) if words.starts_with(b"offer 1's goals need 60;")),
        "{refused:?}"
    );
    assert_eq!(world.root.deployment().tasks, before);
    send_application(&mut world, ACCEPT, u64::from(ACCEPT), Application::AcceptOffer(call));
    let change = wait_link(&mut world, call.task, call.offer);
    assert_eq!(change, before + 1);
    world.crash_restart(1);
    let mut milestone = None;
    for _ in 0..BOUND {
        if let Some(progress) = copy(&world, call.task).milestone_start(call.offer)
            && let [first] = progress.made.as_ref()
        {
            assert_eq!(progress.landing, Some(change));
            assert!(!progress.awaiting_work());
            milestone = Some((progress.milestone, *first));
            break;
        }
        world.tick();
    }
    let (milestone, first) = milestone.expect("one goal committed after restart");
    world.crash_restart(2);
    for _ in 0..BOUND {
        if copy(&world, call.task).offer(call.offer).unwrap().state == (State::Started { task: milestone }) {
            break;
        }
        world.tick();
    }
    let answer = accept(&mut world, ACCEPT, call);
    let (task, goals) = work_started(&answer, Some(change));
    assert_eq!((task, first), (milestone, goals[0]));
    assert_eq!(milestone, change + 1);
    assert_eq!(goals, &[milestone + 1, milestone + 2, milestone + 3]);
    assert_eq!(world.root.deployment().tasks, goals[2]);
    let row = live_task(&world, milestone);
    assert_eq!(row.requester, tasks::Party::Task(call.task));
    assert_eq!(row.numbers.budget, MILESTONE_BUDGET);
    assert!(row.dependencies.is_empty());
    assert_eq!(row.concluded().unwrap().by, 1);
    assert_eq!(live_task(&world, change).numbers.budget, LAND_BUDGET);
    assert!(copy(&world, call.task).milestone_start(call.offer).is_none());
    for (index, &goal) in goals.iter().enumerate() {
        let row = live_task(&world, goal);
        let dependencies = [&goals[..index], &[change]].concat();
        assert_eq!(row.dependencies.as_ref(), dependencies);
        assert_eq!(row.numbers.budget, 2_000);
        assert_eq!(record(&world, goal).unwrap().head, Some(translate::commit(documents)));
    }
    let head = raw_commit(copy(&world, call.task).offer(call.offer).unwrap().commit);
    wait_landed(&mut world, CHANNEL, call.task, change, head);
    for (&goal, key) in goals.iter().zip([191, 192, 193]) {
        super::super::super::cancel_task_with_key(&mut world, goal, key);
    }
    world.close();
}

#[test]
fn a_refused_milestone_goal_cancels_the_work_but_not_its_landing() {
    let (mut world, call, _) = offered_milestone();
    send_application(&mut world, ACCEPT, u64::from(ACCEPT), Application::AcceptOffer(call));
    let change = wait_link(&mut world, call.task, call.offer);
    let mut made = None;
    for _ in 0..BOUND {
        if let Some(start) = copy(&world, call.task).milestone_start(call.offer)
            && let [first] = start.made.as_ref()
        {
            made = Some((start.milestone, *first));
            break;
        }
        world.tick();
    }
    let (milestone, first) = made.expect("first goal made");
    let role = policy_role(kept_policy(&world), 0).clone();
    let mut lower = role.clone();
    lower.authority.spend = 1_900;
    act(&mut world, 186, Op::ChangePolicy { change: people::PolicyChange::Role(lower) });
    let refusal = accept(&mut world, ACCEPT, call);
    assert!(
        matches!(refusal, ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused { reason: LandRefusal::Words { ref words }, .. }) if words.starts_with(b"offer 1's goal `reads` was refused: ")),
        "{refusal:?}"
    );
    for task in [milestone, first] {
        if let Some(ended) = goal_landing::ended(&world, task) {
            assert!(matches!(ended.phase, tasks::Phase::Ended(tasks::Ending::Cancelled { .. })));
        } else {
            let phase = &live_task(&world, task).phase;
            assert!(
                matches!(phase, tasks::Phase::Closing(closing) if matches!(closing.ending, tasks::Ending::Cancelled { .. })),
                "{task}: {phase:?}"
            );
        }
    }
    let linked = copy(&world, call.task).change.unwrap();
    assert_eq!((linked.task, linked.offer, linked.landed), (change, call.offer, false));
    assert_eq!(copy(&world, call.task).offer(call.offer).unwrap().state, State::Standing);
    act(&mut world, 188, Op::ChangePolicy { change: people::PolicyChange::Role(role) });
    let answer = accept(&mut world, 189, call);
    let (new, goals) = work_started(&answer, Some(change));
    assert_ne!(new, milestone);
    assert_eq!(goals.len(), 3);
    assert_eq!(copy(&world, call.task).change, Some(linked));
    wait_landed(&mut world, CHANNEL, call.task, change, raw_commit(linked.commit.unwrap()));
    for (&goal, key) in goals.iter().zip([191, 192, 193]) {
        super::super::super::cancel_task_with_key(&mut world, goal, key);
    }
    world.close();
}

#[test]
fn a_land_first_repair_updates_the_held_change_without_marking_the_work_landed() {
    let mut world = goal_world(unadopted_milestone().with_finish_job(), land_with_ci().as_bytes());
    host_chat_and_finish(&mut world);
    let (holder, _, _) = started(begin_chat(&mut world, 180, chat_request()), b"chat");
    let run = first_turn(&mut world, holder);
    let red = deliver_exit(&mut world, &run, LAND, b"First draft");
    goal_landing::status(&mut world, red, raw::Check::Failed);
    let answer = accept(&mut world, 181, accept_request(holder, 1));
    let ApplicationAnswer::Adopt(ApplicationOutcome::OfferLanding { task: change }) = answer else {
        panic!("initial landing: {answer:?}");
    };
    wait_repair_hold(&mut world, holder, change, red);
    let run = say(&mut world, holder, 182);
    let repaired = deliver_exit(&mut world, &run, GOAL_WAY, b"Fixed draft");
    assert_eq!(
        copy(&world, holder).offer(2).unwrap().repairs,
        Some(forge_top::CopyRepair { change, head: translate::commit(red) })
    );
    let before = world.root.deployment().tasks;
    let answer = accept(&mut world, ACCEPT, goal_call(holder, 2));
    let (goal, _) = work_started(&answer, Some(change));
    assert!(goal > before);
    for number in (before + 1)..=goal {
        assert!(world.store.change(number).is_none(), "a repair does not open a second change");
    }
    assert_eq!(live_task(&world, goal).waiting_on.as_ref(), &[change]);
    finish_repair(&mut world, red, repaired, false);
    for _ in 0..BOUND {
        if copy(&world, holder).change.unwrap().offer == 2 {
            break;
        }
        world.tick();
    }
    let linked = copy(&world, holder).change.unwrap();
    assert_eq!((linked.task, linked.offer, linked.commit), (change, 2, Some(translate::commit(repaired))));
    assert_eq!(copy(&world, holder).offer(2).unwrap().state, State::Started { task: goal });
    wait_landed(&mut world, CHANNEL, holder, change, repaired);
    assert_eq!(first_turn(&mut world, goal).task, goal);
    world.close();
}
