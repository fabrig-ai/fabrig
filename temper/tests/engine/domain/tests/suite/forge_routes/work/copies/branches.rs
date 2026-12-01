//! Accepted branch-taking ways use the checked commit, not either copy ref (copies/offers.md, 3.2).
use super::super::super::catch_ups::await_catch_up;
use super::super::super::goal_branch::forge_hold;
use super::super::super::goal_closer::wait_ended;
use super::{multiple::deliver_exit, *};

const TAKES_BRANCH: &str = "takes = ['words', 'branch']";
const GOAL: &str = "headline = 'A held goal'\nstart = 'goal'\n[tasks.goal]\nexecutor = { agent = 'careful' }\n";
const MILESTONE: &str =
    "headline = 'A held milestone'\nstart = 'milestone'\n[tasks.milestone]\nexecutor = 'gathering'\ngathers = 'goal'\n";
const HOLD: &str = "holds = ['branch']\ninto = 'base'\ncatch_up = 'after-each-landing'\n";
const GATHERS: &str = "[tasks.goal]\nexecutor = { agent = 'careful' }\nholds = ['branch']\ninto = 'parent'\n";
const MAIN: &[u8] = b"main";
const KEY: u8 = 184;
const BUDGET: u64 = 200_000;

fn method(takes: &str) -> World {
    let goal = format!("{takes}\n{GOAL}{HOLD}");
    let milestone = format!("{takes}\n{MILESTONE}{HOLD}{GATHERS}");
    let limits = temper_engine_domain_world::forge_routes::box_limits();
    let mut world = World::configured_stock_limits_with(
        &goal_branch::stock_defaults(),
        &stock::box_model(),
        &limits,
        StoryLimits { goal_closer: true, merge_kind: true, ..StoryLimits::default() },
    )
    .with_merge_job(b".temper/merge");
    world.fake_env.limits.limits.files = 16;
    world.fake_env.limits.limits.content_bytes = 2048;
    let mut world = method_world(
        world,
        &[
            (WAY_FILE, b"offer = ['deliver', 'milestone']"),
            (CHARTER, CHARTER_WORDS),
            (b".temper/charters/chat.md", CHARTER_WORDS),
            (b".temper/ways/deliver.toml", goal.as_bytes()),
            (b".temper/ways/milestone.toml", milestone.as_bytes()),
        ],
    );
    host_stock(&mut world);
    world
}

fn offer(world: &mut World, way: &[u8]) -> (u64, u64, u64) {
    let (chat, _, _) = started(start(world, 180, chat_request()), b"chat");
    let run = first_turn(world, chat);
    let offered = deliver_exit(world, &run, way, b"Only on the offered commit");
    let main = fake::advance(&mut world.fake, &world.fake_env, REPO_PATH, MAIN, b"main.txt", b"New base tip", 7)
        .expect("an independent edit on the landing branch");
    assert_ne!(main, offered);
    (chat, offered, main)
}

fn accept(chat: u64) -> Application {
    Application::AcceptOffer(forge_top::AcceptOffer {
        budget: forge_top::OpenBudget::Amount(BUDGET),
        ..accept_request(chat, 1)
    })
}

fn accepted_task(answer: &ApplicationAnswer) -> u64 {
    let ApplicationAnswer::Adopt(ApplicationOutcome::OfferStarted { task, .. }) = answer else {
        panic!("the offer did not start its work: {answer:?}");
    };
    *task
}

fn made_at(world: &mut World, branch: &[u8], expected: u64) {
    for _ in 0..BOUND {
        if let Some(found) = world.fake.branch(REPO_PATH, branch) {
            assert_eq!(found, expected, "commit at {}", String::from_utf8_lossy(branch));
            return;
        }
        world.tick();
    }
    panic!("the held branch {} was not made", String::from_utf8_lossy(branch));
}

fn restarts_before_making(way: &[u8], gathering: bool) {
    let mut world = method(TAKES_BRANCH);
    let (chat, offered, main) = offer(&mut world, way);
    let task = world.root.deployment().tasks + 1;
    let branch = format!("temper/{chat}/g{task}").into_bytes();
    // Stop the first read of the new branch. Its hold and the accept's key
    // are committed, but there is no creation entry to carry the commit yet.
    world.held_reads = Some(Vec::new());
    world.hold_read_for = Some(task);
    let answer = application(&mut world, KEY, 184, accept(chat));
    assert_eq!(accepted_task(&answer), task);
    let ApplicationAnswer::Adopt(ApplicationOutcome::OfferStarted { goals, .. }) = &answer else {
        unreachable!("the checked accept started work")
    };
    assert_eq!(goals.len(), if gathering { 3 } else { 0 });
    for _ in 0..BOUND {
        if world.held_reads.as_ref().is_some_and(|reads| !reads.is_empty()) {
            break;
        }
        world.tick();
    }
    let [
        engine::Request::Forge {
            op: skein_forge::api::Op::Read(skein_forge::api::Read::Branch { branch: read }), ..
        },
    ] = world.held_reads.as_deref().expect("branch read paused")
    else {
        panic!("expected one paused branch read for {task}: {:?}", world.held_reads)
    };
    assert_eq!(read.as_ref(), branch);
    let hold = forge_hold(&world, &branch).expect("committed goal hold");
    assert_eq!((hold.task, hold.writer), (task, None));
    assert_eq!(world.fake.branch(REPO_PATH, &branch), None);
    assert_eq!(application(&mut world, KEY, 185, accept(chat)), answer);
    world.hold_read_for = None;
    world.held_reads = None;
    world.crash_restart(task);
    // Reuse the restored session as soon as the journal opens. The gathering
    // can still have children waiting for the new branch at that cut.
    for _ in 0..BOUND {
        if world.root.ready() {
            break;
        }
        world.tick();
    }
    assert!(world.root.ready(), "restart stopped: {:?}, phase {:?}", world.root.start_stop(), world.root.start_phase());
    assert_eq!(application(&mut world, KEY, 186, accept(chat)), answer);
    made_at(&mut world, &branch, offered);
    assert_eq!(
        world.root.forge().close_base(forge_world::REPO, &branch, &world.env.limits.forge).as_deref(),
        Some(MAIN)
    );
    await_catch_up(&mut world, task, 0, MAIN, main);
    cancel_task(&mut world, task);
    wait_ended(&mut world, task);
    world.close();
}

#[test]
fn accepted_goal_recovers_its_offered_start_and_catches_up_from_main() {
    restarts_before_making(b"deliver", false);
}

#[test]
fn accepted_gathering_recovers_its_offered_start_and_catches_up_from_main() {
    restarts_before_making(b"milestone", true);
}

#[test]
fn direct_starts_and_accepts_without_branch_still_start_at_the_landing_tip() {
    let mut world = method(TAKES_BRANCH);
    let (_, _, main) = offer(&mut world, b"deliver");
    let (goal, _, _) = started(start(&mut world, KEY, call(Command::Goal, Some(b"deliver"))), b"deliver");
    made_at(&mut world, format!("temper/{goal}/g{goal}").as_bytes(), main);
    world.close();

    let mut world = method("takes = ['words']");
    let (chat, _, main) = offer(&mut world, b"deliver");
    let goal = accepted_task(&application(&mut world, KEY, 184, accept(chat)));
    made_at(&mut world, format!("temper/{chat}/g{goal}").as_bytes(), main);
    world.close();
}
