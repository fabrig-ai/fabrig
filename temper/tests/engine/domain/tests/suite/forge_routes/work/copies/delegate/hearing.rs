//! A copy chat follows the work named by its offers.
use super::super::super::super::{change_tool, goal_landing};
use super::*;
use engine::{RedCall, Tool};

const BOUND_BYTES: usize = 128;
const WORK_BUDGET: u64 = 200_000;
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
