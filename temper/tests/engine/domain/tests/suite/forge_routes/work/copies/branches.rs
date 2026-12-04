//! Handed branches start the same goal holders, without changing their landing base (way-file.md, 4.4).
use super::super::super::catch_ups::await_catch_up;
use super::super::super::goal_branch::forge_hold;
use super::super::super::goal_closer::wait_ended;
use super::super::super::{goal_landing, opened::adopt_extra, ways::until};
use super::{multiple::deliver_exit, *};
use skein_forge::api::{Read, Write};
use temper_client_protocol_wire::v1 as client;

const TAKES_BRANCH: &str = "takes = ['words', 'branch']";
const GOAL: &str = "headline = 'A held goal'\nstart = 'goal'\n[tasks.goal]\nexecutor = { agent = 'careful' }\n";
const MILESTONE: &str =
    "headline = 'A held milestone'\nstart = 'milestone'\n[tasks.milestone]\nexecutor = 'gathering'\ngathers = 'goal'\n";
const HOLD: &str = "holds = ['branch']\ninto = 'base'\ncatch_up = 'after-each-landing'\n";
const GATHERS: &str = "[tasks.goal]\nexecutor = { agent = 'careful' }\nholds = ['branch']\ninto = 'parent'\n";
const MAIN: &[u8] = b"main";
const KEY: u8 = 184;
const BUDGET: u64 = 200_000;
const AGENT_WAY: &[u8] = b"deliver";
const GATHERING_WAY: &[u8] = b"milestone";
const SOURCE: &[u8] = b"person-edit";
const MISSING: &[u8] = b"not-pushed";
const PERSON_WRITER: u64 = 2;
const OTHER_NAME: &[u8] = b"other";
const OTHER_PATH: &[u8] = b"org/other";
const OTHER: skein_forge::api::Repository =
    skein_forge::api::Repository { forge: forge_world::REPO.forge, repository: 4 };

fn method(takes: &str) -> World {
    let goal = format!("{takes}\n{GOAL}{HOLD}");
    let milestone = format!("{takes}\n{MILESTONE}{HOLD}{GATHERS}");
    let limits = temper_engine_domain_world::forge_routes::box_limits();
    let mut world = World::configured_stock_limits_with(
        &goal_branch::stock_defaults(),
        &stock::box_model(),
        &limits,
        StoryLimits { goal_closer: true, merge_kind: true, forge_peer_repositories: Some(2), ..StoryLimits::default() },
    );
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
    let (chat, _, _) = started(begin_chat(world, 180, chat_request()), b"chat");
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

fn made_at(world: &mut World, repository: &[u8], branch: &[u8], expected: u64) {
    for _ in 0..BOUND {
        if let Some(found) = world.fake.branch(repository, branch) {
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
    restart_open(&mut world, task);
    assert_eq!(application(&mut world, KEY, 186, accept(chat)), answer);
    made_at(&mut world, REPO_PATH, &branch, offered);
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
    let (goal, _, _) = started(start(&mut world, KEY, call(Some(b"deliver"))), b"deliver");
    made_at(&mut world, REPO_PATH, format!("temper/{goal}/g{goal}").as_bytes(), main);
    world.close();

    let mut world = method("takes = ['words']");
    let (chat, _, main) = offer(&mut world, b"deliver");
    let goal = accepted_task(&application(&mut world, KEY, 184, accept(chat)));
    made_at(&mut world, REPO_PATH, format!("temper/{chat}/g{goal}").as_bytes(), main);
    world.close();
}

fn restart_open(world: &mut World, seed: u64) {
    world.crash_restart(seed);
    // Reuse the restored session as soon as the journal opens, before waiting for branch creation.
    let mut ready = false;
    for _ in 0..BOUND {
        if world.root.ready() {
            ready = true;
            break;
        }
        world.tick();
    }
    assert!(ready, "restart stopped: {:?}, phase {:?}", world.root.start_stop(), world.root.start_phase());
}

fn sourced_task(answer: &WorkOutcome, way: &[u8]) -> u64 {
    let WorkOutcome::Started { task, way: started, .. } = answer else { panic!("start: {answer:?}") };
    assert_eq!(started.as_ref(), way);
    *task
}

fn hex(commit: u64) -> Box<[u8]> {
    forge_top::commit_text(&translate::commit(commit))
}

fn start_with_other_repository(world: &mut World) -> u64 {
    adopt_extra(world, OTHER.repository, OTHER_NAME, forge_top::Role::Owned, KEY);
    fake::grant(&mut world.fake, OTHER_PATH, PERSON_WRITER, raw::Permission::Admin);
    let base = world.fake.branch(OTHER_PATH, MAIN).expect("the adopted repository's base");
    assert_eq!(
        world.external_at(
            OTHER_PATH,
            PERSON_WRITER,
            raw::Op::Git(raw::Git::Create { branch: SOURCE.into(), commit: base })
        ),
        raw::Answer::Branch(raw::Created::Created)
    );
    advance_source(world, OTHER_PATH, b"First tip in the selected repository")
}

fn advance_source(world: &mut World, repository: &[u8], words: &[u8]) -> u64 {
    fake::advance(&mut world.fake, &world.fake_env, repository, SOURCE, b"pushed.txt", words, PERSON_WRITER)
        .expect("the person's source push")
}

fn named_source(way: &[u8], at: Option<Box<[u8]>>) -> client::StartWork {
    let mut request = source_request(Some(way), SOURCE, at);
    request.repository = Some(client::DraftRepository { owner: b"org".as_slice().into(), name: OTHER_NAME.into() });
    request
}

fn goal_ref(root: u64, goal: u64) -> Vec<u8> {
    format!("temper/{root}/g{goal}").into_bytes()
}

fn assert_source_untouched(world: &World, repository: &[u8], expected: Option<u64>) {
    assert_eq!(world.fake.branch(repository, SOURCE), expected);
    assert!(
        world.writes.iter().all(|write| !matches!(write,
            Write::CreateBranch { branch, .. } | Write::DeleteBranch { branch }
                | Write::OpenPull { head: branch, .. } if branch.as_ref() == SOURCE
        )),
        "the engine never writes the person's branch"
    );
    let what = forge_top::routing::branch_what(SOURCE, world.env.limits.forge.name_bytes).expect("source name");
    for identity in [forge_world::REPO, OTHER] {
        let name = forge_top::Name { forge: identity.forge, repository: identity.repository, what: what.clone() };
        assert_eq!(world.root.forge().hold(&name), None, "no hold of the person's ref");
    }
}

#[test]
fn a_pushed_head_starts_the_agent_in_the_selected_repository() {
    let mut world = method(TAKES_BRANCH);
    let selected = start_with_other_repository(&mut world);
    let home_base = world.main_tip();
    let home_source = push_source(&mut world, SOURCE, home_base);
    let base = fake::advance(
        &mut world.fake,
        &world.fake_env,
        OTHER_PATH,
        MAIN,
        b"main.txt",
        b"Other base tip",
        PERSON_WRITER,
    )
    .expect("advance the selected repository's landing branch independently");
    let answer = start_source(&mut world, KEY + 1, named_source(AGENT_WAY, None));
    let task = sourced_task(&answer, AGENT_WAY);
    let branch = goal_ref(task, task);
    made_at(&mut world, OTHER_PATH, &branch, selected);
    assert_eq!(world.fake.branch(REPO_PATH, &branch), None);
    let run = first_turn(&mut world, task);
    let item = run.workspace.repositories.iter().find(|item| item.provider == OTHER).expect("selected checkout");
    assert_eq!(item.start, engine::ForgeStart::Base(branch.clone().into_boxed_slice()));
    assert_eq!(item.push.as_deref(), Some(branch.as_slice()));
    let catch_up = await_catch_up(&mut world, task, 0, MAIN, base);
    assert_eq!(world.store.change(catch_up).expect("catch-up record").repository, OTHER);
    assert_source_untouched(&world, REPO_PATH, Some(home_source));
    assert_source_untouched(&world, OTHER_PATH, Some(selected));
    world.close();
}

#[test]
fn a_matching_commit_starts_the_gathering_and_its_parent_based_goal() {
    let mut world = method(TAKES_BRANCH);
    let selected = start_with_other_repository(&mut world);
    let answer = start_source(&mut world, KEY + 1, named_source(GATHERING_WAY, Some(hex(selected))));
    let task = sourced_task(&answer, GATHERING_WAY);
    let branch = goal_ref(task, task);
    made_at(&mut world, OTHER_PATH, &branch, selected);
    assert!(live_task(&world, task).spec.parameters.is_empty());
    let mut request = call(None);
    request.into = Some(task);
    let (goal, _, _) = started(start(&mut world, KEY + 2, request), GATHERING_WAY);
    let gathered = goal_ref(task, goal);
    made_at(&mut world, OTHER_PATH, &gathered, selected);
    assert_eq!(
        world.root.forge().close_base(OTHER, &gathered, &world.env.limits.forge).as_deref(),
        Some(branch.as_slice())
    );
    assert_source_untouched(&world, OTHER_PATH, Some(selected));
    world.close();
}

#[test]
fn missing_and_moved_sources_fail_admitted_work_without_making_a_branch() {
    let mut world = method(TAKES_BRANCH);
    let base = world.main_tip();
    let requested = push_source(&mut world, SOURCE, base);
    let moved = advance_source(&mut world, REPO_PATH, b"Moved before taking");
    let moved_reason =
        [SOURCE, b" is at ", &hex(moved), b", not ", &hex(requested), b": push it and open again"].concat();
    for (key, way, source, at, reason) in [
        (KEY, AGENT_WAY, MISSING, None, b"not-pushed is not in org/repo".as_slice()),
        (KEY + 1, GATHERING_WAY, SOURCE, Some(hex(requested)), moved_reason.as_slice()),
    ] {
        let answer = start_source(&mut world, key, source_request(Some(way), source, at));
        let task = sourced_task(&answer, way);
        let ended = until(&mut world, "failed work", |world| goal_landing::ended(world, task).cloned());
        assert_eq!(ended.phase, tasks::Phase::Ended(tasks::Ending::Failed { reason: reason.into() }));
        let branch = goal_ref(task, task);
        assert_eq!(forge_hold(&world, &branch), None);
        assert!(world.writes.iter().all(|write| !matches!(write, Write::CreateBranch { branch: written, .. }
            if written.as_ref() == branch)));
    }
    assert_source_untouched(&world, REPO_PATH, Some(moved));
    assert_eq!(world.fake.branch(REPO_PATH, MISSING), None);
    world.close();
}

#[test]
fn direct_start_replay_keeps_one_head_across_two_restart_cuts() {
    let mut world = method(TAKES_BRANCH);
    let base = world.main_tip();
    push_source(&mut world, SOURCE, base);
    let task = world.root.deployment().tasks + 1;
    let branch = goal_ref(task, task);
    world.held_reads = Some(Vec::new());
    world.hold_read_for = Some(task);
    let call = source_request(Some(AGENT_WAY), SOURCE, None);
    let answer = start_source(&mut world, KEY, call.clone());
    assert_eq!(sourced_task(&answer, AGENT_WAY), task);
    assert_eq!(forge_hold(&world, &branch).expect("the task's held branch").start_head, None);
    let first = advance_source(&mut world, REPO_PATH, b"Moved before the first observation");
    world.hold_read_for = None;
    world.held_reads = None;
    // Let reads finish and journal the observation, but lose writes before the fake sees them.
    world.lose_writes = u32::MAX;
    restart_open(&mut world, task);
    assert_eq!(start_source(&mut world, KEY, call.clone()), answer);
    let kept = until(&mut world, "committed source head", |world| forge_hold(world, &branch)?.start_head);
    assert_eq!(kept, translate::commit(first));
    assert_eq!(world.fake.branch(REPO_PATH, &branch), None);
    let latest = advance_source(&mut world, REPO_PATH, b"Moved after the observation");
    world.lose_writes = 0;
    world.forge_reads = Some(Vec::new());
    restart_open(&mut world, task + 1);
    assert_eq!(start_source(&mut world, KEY, call), answer);
    made_at(&mut world, REPO_PATH, &branch, first);
    assert!(world.forge_reads.as_ref().unwrap().iter().all(|(_, read)| !matches!(read,
        Read::Branch { branch: read } if read.as_ref() == SOURCE
    )));
    assert_source_untouched(&world, REPO_PATH, Some(latest));
    world.close();
}
