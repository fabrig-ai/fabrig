//! A copy chat follows the work named by its offers.
use super::super::super::super::{change_tool, goal_closer, goal_landing};
use super::*;
use engine::{ChangeCall, RedCall, Tool};

#[path = "hearing/holdings.rs"]
mod holdings;

const BOUND_BYTES: usize = 128;
const WORK_BUDGET: u64 = 200_000;
const HEAD: [u8; 20] = [0xab; 20];
const HEAD_TEXT: &str = "abababababababababababababababababababab";
const RED_KEY: &str = "test world restores";
const HOW_ENDED: &str = "Restoring now passes";
const GOAL_WITH_BRANCH: &[u8] = br"
takes = ['words']
headline = 'Improve the store'
start = 'goal'
[tasks.goal]
executor = { agent = 'goal' }
tracked = true
holds = ['branch']
delegates = { change = {} }
[tasks.change]
executor = 'change'
into = 'parent'
producer = 'build'
[tasks.build]
executor = { agent = 'implementer' }
contract = 'change'
";

fn small_messages() -> World {
    let mut limits = temper_engine_domain_world::forge_routes::box_limits();
    limits.tasks.message_bytes = u32::try_from(BOUND_BYTES).expect("fixture message bound");
    limits.people.words = limits.tasks.message_bytes;
    message_world(&limits, 200)
}

fn message_world(limits: &engine::Limits, title_bytes: u32) -> World {
    let timing = StoryLimits {
        forge_branches: Some(8),
        forge_commits: Some(32),
        forge_statuses: Some(8),
        ..StoryLimits::default()
    };
    let mut world =
        World::configured_stock_limits_with(&goal_branch::stock_defaults(), &stock::box_model(), limits, timing);
    world.fake_env.limits.limits.files = 16;
    world.fake_env.limits.limits.content_bytes = 2048;
    world.fake_env.limits.limits.title_bytes = title_bytes;
    world
}

pub(in super::super) fn notices(world: &World, task: u64) -> Vec<String> {
    let mut lines: Vec<_> = world
        .store
        .rows
        .values()
        .filter_map(|row| {
            let Record::Core(core::Record::Tasks(tasks::Stored::Activity(row))) = row else { return None };
            let tasks::Line::Heard(news) = &row.line else { return None };
            if row.task != task || !news.words.starts_with(b"Your work") {
                return None;
            }
            assert!(matches!(news.kind, tasks::MessageKind::News { class: tasks::NewsClass::Kept, .. }));
            Some((row.position, String::from_utf8(news.words.to_vec()).expect("UTF-8 news")))
        })
        .collect();
    lines.sort_by_key(|(position, _)| *position);
    lines.into_iter().map(|(_, line)| line).collect()
}

pub(in super::super) fn landed(world: &mut World, change: u64) -> String {
    goal_landing::await_landed(world, change);
    let row = world.store.change(change).expect("landed change");
    let change::State::Landed { merge, .. } = row.change.state else { panic!("change landed") };
    let hex = forge_top::commit_text(&merge);
    String::from_utf8(hex[..12].to_vec()).expect("short merge commit")
}

pub(in super::super) fn accept_work(world: &mut World, chat: u64) -> u64 {
    accept_work_at(world, chat, 1, 181)
}

fn accept_work_at(world: &mut World, chat: u64, offer: u32, key: u8) -> u64 {
    let request =
        forge_top::AcceptOffer { budget: forge_top::OpenBudget::Amount(WORK_BUDGET), ..accept_request(chat, offer) };
    work_task(&application(world, key, u64::from(key), Application::AcceptOffer(request)), None)
}

pub(in super::super) fn handover(world: &mut World, title: &[u8]) -> (u64, u64) {
    let (chat, run) = chat(world);
    let branch = run.workspace.repositories[0].push.as_deref().expect("copy branch");
    let head = world.run_push_edit(&run, branch, b"chat.txt", b"Proposed handover", 1);
    let facts = wire::OfferFacts { title: title.into(), ..offer_facts(wire::FinishHook::Same, Some(HAND), Some(HOOK)) };
    assert_eq!(
        deliver_as(world, &run, head, facts),
        wire::Landing::Landed(wire::Commit { commit: translate::commit(head) })
    );
    let change = accept_work(world, chat);
    (chat, change)
}

pub(in super::super) fn producer(world: &mut World, change: u64) -> engine::Assignment {
    let producer = (0..BOUND)
        .find_map(|_| {
            world.tick();
            world.store.change_hot(change)?.delegate.clone().map(|(task, _)| task)
        })
        .unwrap_or_else(|| {
            panic!(
                "change {change} placed no producer: {:?}; {:?}; jobs {:?}",
                live_task(world, change).phase,
                world.store.change(change),
                world.jobs,
            )
        });
    first_turn(world, producer)
}

pub(in super::super) fn deliver_change(world: &mut World, change: u64, title: &[u8]) {
    let producer = producer(world, change);
    let row = world.store.change(change).expect("registered change");
    let base = world.fake.branch(REPO_PATH, &row.base).expect("change's base");
    change_tool::deliver_change_from(world, &producer, &row.branch, title, base);
}

pub(in super::super) fn review_is_live(world: &World, task: u64) -> bool {
    world.store.change_hot(task).is_some_and(|row| matches!(row.delegate, Some((_, change::Delegate::Gate { .. }))))
}

#[test]
fn a_copy_chat_hears_its_handover_land_with_a_fitted_title() {
    let mut world = adopted(small_messages());
    let title = "界".repeat(58);
    let (chat, change) = handover(&mut world, title.as_bytes());
    deliver_change(&mut world, change, title.as_bytes());
    for _ in 0..BOUND {
        if review_is_live(&world, change) {
            break;
        }
        world.tick();
    }
    assert!(review_is_live(&world, change), "the handover is waiting for its review");
    assert_eq!(world.party_copy(PROJECT, chat).unwrap().started[0].state.as_ref(), b"in review");
    let merge = landed(&mut world, change);
    assert_eq!(world.party_copy(PROJECT, chat).unwrap().started[0].state.as_ref(), b"landed");
    assert_eq!(world.store.change(change).expect("durable change").title.as_ref(), title.as_bytes());
    let before = format!("Your work landed: task {change}, `");
    let after = format!("`, into main at {merge} (offer 1).");
    let fitted = "界".repeat((BOUND_BYTES - before.len() - after.len()) / '界'.len_utf8());
    let expected = format!("{before}{fitted}{after}");
    assert_eq!(notices(&world, chat), std::slice::from_ref(&expected));
    for _ in 0..BOUND {
        if world.assigned.iter().any(|run| run.task == chat && run.attempt > 1) {
            break;
        }
        world.tick();
    }
    let run = world.assigned.iter().rev().find(|run| run.task == chat).expect("chat hears the change's result");
    assert!(run.messages.iter().any(|word| word.words.as_ref() == expected.as_bytes()));
    world.close();
}

#[test]
fn a_closed_copy_chat_does_not_hear_its_former_work_land() {
    let mut world = world();
    let (chat, change) = handover(&mut world, b"Change");
    // Keep the work with the person before closing, while close still cancels live delegates.
    let intent = people::PartyIntent::one(
        ApplicationScope::Project(PROJECT),
        Op::Move { task: change, reason: b"Keep the work with its person".as_slice().into() },
    );
    review_person(&mut world, 182, intent);
    world.until(Until::Ready);
    assert_eq!(live_task(&world, change).requester, tasks::Party::Person(1));
    cancel_task_with_key(&mut world, chat, 183);
    deliver_change(&mut world, change, b"Small fix");
    landed(&mut world, change);
    assert_eq!(notices(&world, chat), [] as [String; 0]);
    world.close();
}

#[test]
fn an_ordinary_chat_does_not_hear_a_delegates_landing_as_copy_news() {
    let (mut world, chat, producer, branch) = change_world(false, 1000, None);
    let tasks::Party::Task(change) = live_task(&world, producer.task).requester else {
        panic!("producer's requester is the change")
    };
    change_tool::deliver_change(&mut world, &producer, &branch, b"Small fix");
    landed(&mut world, change);
    assert_eq!(notices(&world, chat.task), [] as [String; 0]);
    world.close();
}

fn copy_goal_world(offers: &[u8], extra: &[(&[u8], &[u8])]) -> World {
    with_goal_way(small_messages(), offers, extra)
}

fn with_goal_way(world: World, offers: &[u8], extra: &[(&[u8], &[u8])]) -> World {
    let mut files = vec![
        (WAY_FILE, offers),
        (b".temper/charters/chat.md", CHARTER_WORDS),
        (b".temper/charters/goal.md", b"+++\nsettings = 'goal'\n+++\nPlan and delegate.\n"),
        (b".temper/charters/implementer.md", CHARTER_WORDS),
        (GOAL_PATH, GOAL_WITH_BRANCH),
    ];
    files.extend_from_slice(extra);
    method_world(world, &files)
}

pub(crate) fn accepted_goal() -> (World, u64, engine::Assignment) {
    let mut world = copy_goal_world(b"offer = ['deliver']", &[]);
    let (chat, run) = accept_goal(&mut world, 180, 181);
    (world, chat, run)
}

fn accept_goal(world: &mut World, start_key: u8, offer_key: u8) -> (u64, engine::Assignment) {
    host_stock(world);
    let (chat, _, _) = started(begin_chat(world, start_key, chat_request()), b"chat");
    let run = first_turn(world, chat);
    deliver_exit(world, &run, GOAL_WAY, b"Proposed goal");
    let goal = accept_work_at(world, chat, 1, offer_key);
    (chat, first_turn(world, goal))
}

pub(in super::super) fn red(world: &mut World, goal: &engine::Assignment, call: u64, act: RedCall) {
    let answer = world.scripted_call(goal, call, Tool::Red(act));
    let engine::CallAnswer::Red(answer) = answer else { panic!("red answer: {answer:?}") };
    assert!(matches!(*answer, engine::RedToolAnswer::Write(reply) if reply.result.is_ok()));
}

#[test]
fn a_copy_chat_keeps_both_goal_reds_in_activity_without_waking() {
    let (mut world, chat, goal) = accepted_goal();
    let before = world.assigned.len();
    let why = "é".repeat(120);
    red(
        &mut world,
        &goal,
        1,
        RedCall::Record { key: RED_KEY.as_bytes().into(), at: Box::new(HEAD), why: why.as_bytes().into() },
    );
    let view = world.party_copy(PROJECT, chat).expect("chat copy");
    let [work] = view.started.as_ref() else { panic!("one accepted goal") };
    assert_eq!(work.state.as_ref(), b"working");
    assert_eq!(work.reds.as_ref(), &[forge_top::CopyWorkRed { goal: goal.task, key: RED_KEY.as_bytes().into() }]);
    red(&mut world, &goal, 2, RedCall::End { key: RED_KEY.as_bytes().into(), why: HOW_ENDED.as_bytes().into() });
    assert!(world.party_copy(PROJECT, chat).unwrap().started[0].reds.is_empty());
    assert_eq!(live_task(&world, chat).phase, tasks::Phase::Active(tasks::Active::Idle));
    assert!(world.assigned[before..].iter().all(|run| run.task != chat));
    let prefix = format!("Your work's goal {} recorded red {RED_KEY} at {HEAD_TEXT} (offer 1): ", goal.task);
    let fitted = "é".repeat((BOUND_BYTES - prefix.len()) / 'é'.len_utf8());
    let ended = format!("Your work's goal {} ended red {RED_KEY} (offer 1): {HOW_ENDED}", goal.task);
    let expected = [format!("{prefix}{fitted}"), ended];
    assert_eq!(notices(&world, chat), expected);
    let next = say(&mut world, chat, 182);
    assert_eq!(heard_work(&next), expected.each_ref().map(String::as_bytes));
    world.close();
}

fn heard_work(run: &engine::Assignment) -> Vec<&[u8]> {
    run.messages.iter().filter(|word| word.words.starts_with(b"Your work")).map(|word| word.words.as_ref()).collect()
}

const HANDOVER: &[u8] = br"
takes = ['words']
headline = 'Change'
start = 'change'
[tasks.change]
executor = 'change'
into = 'base'
producer = 'build'
[tasks.build]
executor = { agent = 'implementer' }
contract = 'change'
";

#[test]
fn a_copy_chat_reads_a_handover_landing_then_its_goals_red() {
    const WHY: &str = "Still needs a retry";
    let mut world = copy_goal_world(b"offer = ['deliver', 'change']", &[(CHANGE_PATH, HANDOVER)]);
    let (chat, first) = chat(&mut world);
    deliver_exit(&mut world, &first, GOAL_WAY, b"Proposed goal");
    let second = say(&mut world, chat, 181);
    deliver_exit(&mut world, &second, HAND, b"Hand over a patch");
    let goal = accept_work_at(&mut world, chat, 1, 182);
    let goal = first_turn(&mut world, goal);
    let change = accept_work_at(&mut world, chat, 2, 183);
    let before = world.assigned.len();
    // The goal is still live, so the successful hand-over is not the last delegate result.
    deliver_change(&mut world, change, DELIVERY_TITLE);
    let merge = landed(&mut world, change);
    red(
        &mut world,
        &goal,
        1,
        RedCall::Record { key: RED_KEY.as_bytes().into(), at: Box::new(HEAD), why: WHY.as_bytes().into() },
    );
    assert_eq!(live_task(&world, chat).phase, tasks::Phase::Active(tasks::Active::Idle));
    assert!(world.assigned[before..].iter().all(|run| run.task != chat));
    let title = str::from_utf8(DELIVERY_TITLE).expect("offer title");
    let expected = [
        format!("Your work landed: task {change}, `{title}`, into main at {merge} (offer 2)."),
        format!("Your work's goal {} recorded red {RED_KEY} at {HEAD_TEXT} (offer 1): {WHY}", goal.task),
    ];
    let next = say(&mut world, chat, 184);
    assert_eq!(heard_work(&next), expected.each_ref().map(String::as_bytes));
    world.close();
}

#[test]
fn an_accepted_goal_reads_cancelled_or_failed_after_it_ends() {
    for cancelled in [true, false] {
        let mut world = goal_world(b"takes = ['words']\n");
        let (chat, run) = chat(&mut world);
        deliver_exit(&mut world, &run, GOAL_WAY, b"Proposed goal");
        let task = accept_work(&mut world, chat);
        let goal = first_turn(&mut world, task);
        if cancelled {
            cancel_task(&mut world, goal.task);
        } else {
            goal_landing::finish_run(
                &mut world,
                &goal,
                tasks::TaskResult::Failure { reason: b"No result".as_slice().into() },
            );
        }
        for _ in 0..BOUND {
            if goal_landing::ended(&world, goal.task).is_some() {
                break;
            }
            world.tick();
        }
        let ending = &goal_landing::ended(&world, goal.task).expect("goal ended").phase;
        if cancelled {
            assert!(matches!(ending, tasks::Phase::Ended(tasks::Ending::Cancelled { .. })));
        } else {
            assert!(matches!(ending, tasks::Phase::Ended(tasks::Ending::Failed { .. })));
        }
        let view = world.party_copy(PROJECT, chat).expect("chat copy");
        let [work] = view.started.as_ref() else { panic!("one accepted goal") };
        assert_eq!(work.state.as_ref(), if cancelled { b"cancelled".as_slice() } else { b"failed".as_slice() });
        world.close();
    }
}

#[test]
fn a_copy_chat_hears_the_closer_but_not_a_change_into_the_goal() {
    let (mut world, chat, goal) = accepted_goal();
    let call = ChangeCall {
        recipe: Some(b"change".as_slice().into()),
        ..ChangeCall::words(b"Fix the store".as_slice().into(), Some(REPO_PATH.into()))
    };
    let answer = world.scripted_call(&goal, 1, Tool::Change { changes: Box::new([call]) });
    let engine::CallAnswer::Delegated(made) = answer else { panic!("goal change: {answer:?}") };
    let change = made[0].task;
    let producer = producer(&mut world, change);
    let row = world.store.change(change).expect("durable change");
    let inside = format!("temper/{chat}/g{}", goal.task);
    assert_eq!(row.base.as_ref(), inside.as_bytes());
    let base = world.fake.branch(REPO_PATH, &row.base).expect("goal branch");
    let head = world.worker_commit(base, b"store.txt", b"Fixed");
    world.run_push(&producer, &row.branch, head, 1);
    goal_landing::status(&mut world, head, raw::Check::Passed);
    goal_landing::finish_goal_change(&mut world, change, &producer);
    assert_eq!(notices(&world, chat), [] as [String; 0]);

    world.scripted_read_inbox(&goal);
    let mut event = world.protocol.answer(
        CHANNEL,
        goal.task,
        goal.attempt,
        5,
        tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: b"Improved the store".as_slice().into() },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    let engine::Event::Worker(engine::WorkerInput::Link {
        link: engine::Link::Up { up: host::LinkUp::Answer { answer, .. }, .. },
        ..
    }) = &mut event
    else {
        panic!("worker answer")
    };
    answer.turns = live_task(&world, goal.task).turn();
    world.send(event);
    let closer = (0..BOUND)
        .find_map(|_| {
            world.tick();
            live_task(&world, goal.task).closer
        })
        .expect("goal's closer");
    let change = goal_closer::wait_landing(&mut world, closer);
    for _ in 0..BOUND {
        world.tick();
        if matches!(
            world.store.change_hot(change).expect("closer's change").change.state,
            change::State::Checking { .. }
        ) {
            break;
        }
    }
    let head = world.fake.branch(REPO_PATH, inside.as_bytes()).expect("closer's checked goal head");
    goal_landing::status(&mut world, head, raw::Check::Passed);
    let merge = landed(&mut world, change);
    let row = world.store.change(change).expect("durable change");
    assert_eq!(row.base.as_ref(), b"main");
    let title = str::from_utf8(&row.title).expect("closer's title");
    assert_eq!(
        notices(&world, chat),
        [format!("Your work landed: task {change}, `{title}`, into main at {merge} (offer 1).")]
    );
    world.close();
}
