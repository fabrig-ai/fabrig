//! Exits in the chat's assigned brief (temper/docs/design/domain/copies/contracts.md, 6).
use super::*;

const STOCK: &[u8] = b"- `land`, a landing exit: Land what you and the agent made. The change you made together, checked by CI, lands in main. Deliver with way `land`.";
const SHIP: &[u8] = b".temper/ways/ship.toml";
const HANDOFF: &[u8] = b".temper/ways/deliver.toml";
const CHAT_CHARTER: &[u8] = b".temper/charters/chat.md";
const LANDING: &str = "start = 'accept'\ntakes = ['diff']\n[tasks.accept]\nexecutor = 'change'\nproducer = 'handed'\ninto = 'base'\ngates = []\n";

fn section(run: &engine::Assignment) -> Option<Box<[u8]>> {
    let charter = temper_engine_smith::charter(run);
    let mut sections = charter.brief.sections.iter().filter(|section| section.title.as_ref() == b"Exits");
    let text = sections.next().map(|section| section.text.clone());
    assert!(sections.next().is_none(), "only one Exits section per brief");
    text
}

fn start_chat(world: &mut World) -> engine::Assignment {
    host_stock(world);
    let (task, _, _) = started(start(world, 181, chat_request()), b"chat");
    first_turn(world, task)
}

#[test]
fn only_copy_chat_briefs_list_the_stock_exit() {
    let mut world = world();
    let chat = start_chat(&mut world);
    assert_eq!(section(&chat).as_deref(), Some(STOCK));
    reply(&mut world, &chat, engine::Parts::none());

    let ask = world.chat(PROJECT, b"Read the code without opening a copy");
    let other = assigned_chat(&mut world, 182, ask);
    assert!(other.workspace.repositories.iter().all(|item| item.copy.is_none()));
    assert_eq!(section(&other), None);
    park_chat(&mut world, &other);
    world.close();
}

#[test]
fn a_restored_pair_lists_the_stock_exit() {
    let mut world = world();
    let chat = start_chat(&mut world);
    reply(&mut world, &chat, engine::Parts::none());
    world.drain_cut();

    // Give the parked holder the previous build's work name and landing link.
    let mut row = live_task(&world, chat.task).clone();
    let mut work = world.root.tasks().work_record(chat.task).expect("chat work record").clone();
    let pair = b"pair".as_slice();
    row.recipe = Some(pair.into());
    work.start = pair.into();
    work.recipes.name = pair.into();
    let [holder, land] = work.recipes.recipes.as_mut() else { panic!("stock holder and landing") };
    holder.name = pair.into();
    assert!(
        matches!(holder.parameters.as_ref(), [tasks::Parameter::Bytes { name: 3, value }] if value.as_ref() == b"land")
    );
    land.parameters = land
        .parameters
        .iter()
        .filter(|parameter| matches!(parameter, tasks::Parameter::Bytes { name: 1, .. }))
        .cloned()
        .collect();
    assert_eq!(land.parameters.len(), 1, "the old land recipe kept only the resolved change text");
    world.store.seed(
        Box::new([
            Record::Core(core::Record::Tasks(tasks::Stored::Live(Box::new(row)))),
            Record::Core(core::Record::Tasks(tasks::Stored::Work(Box::new(work)))),
        ]),
        Box::new([]),
    );
    world.restart_same();
    world.sign_in();
    host_stock(&mut world);
    let next = say(&mut world, chat.task, 182);
    assert_eq!(world.root.core().work(chat.task).expect("restored Pair").name.as_ref(), pair);
    assert_eq!(section(&next).as_deref(), Some(STOCK));
    reply(&mut world, &next, engine::Parts::none());
    world.close();
}

fn observe_revision(world: &mut World, files: &[(&[u8], &[u8])]) -> u64 {
    let tip = translate::commit(put_files(world, files));
    goal_branch::hint_goal_branch(world, b"main");
    for _ in 0..BOUND {
        world.tick();
        if let Some(row) = world.root.project_temper_revision(PROJECT)
            && row.commit == Some(tip)
        {
            return row.number;
        }
    }
    panic!("home did not take the new revision: {:?}", world.root.project_temper_revision(PROJECT));
}

#[test]
fn a_chats_exits_follow_the_latest_good_revision_each_turn() {
    let ship = format!("headline = 'Ship the patch'\nline = 'Use the release queue.'\n{LANDING}");
    let send = format!("headline = 'Send the patch'\n{LANDING}");
    let mut world = method_world(
        unadopted(),
        &[
            (WAY_FILE, b"offer = ['ship', 'deliver']"),
            (SHIP, ship.as_bytes()),
            (HANDOFF, GOAL),
            (CHARTER, CHARTER_WORDS),
            (CHAT_CHARTER, CHARTER_WORDS),
        ],
    );
    let first = start_chat(&mut world);
    assert_eq!(
        section(&first).as_deref(),
        Some(b"- `ship`, a landing exit: Ship the patch. Use the release queue. Deliver with way `ship`.".as_slice())
    );
    let started_at = world.root.core().work(first.task).expect("chat work").revision;
    reply(&mut world, &first, engine::Parts::none());

    let offered = observe_revision(
        &mut world,
        &[(WAY_FILE, b"offer = ['deliver', 'send']"), (b".temper/ways/send.toml", send.as_bytes())],
    );
    assert!(offered > started_at);
    let next = say(&mut world, first.task, 182);
    assert!(next.attempt > first.attempt);
    assert_eq!(world.root.core().work(first.task).expect("same chat work").revision, started_at);
    assert_eq!(
        section(&next).as_deref(),
        Some(b"- `send`, a landing exit: Send the patch. Deliver with way `send`.".as_slice())
    );
    reply(&mut world, &next, engine::Parts::none());

    assert!(observe_revision(&mut world, &[(WAY_FILE, b"offer = ['deliver']")]) > offered);
    let last = say(&mut world, first.task, 183);
    assert_eq!(
        section(&last).as_deref(),
        Some(b"- None: this project's ways offer no exit, so nothing you deliver can be offered.".as_slice())
    );
    reply(&mut world, &last, engine::Parts::none());
    world.close();
}

#[test]
fn a_chats_exits_say_when_temper_is_unread() {
    let mut world = world();
    let first = start_chat(&mut world);
    reply(&mut world, &first, engine::Parts::none());
    world.drain_cut();
    // Restore the copy, but simulate a first .temper read that is refused.
    world.store.seed(Box::new([]), Box::new([Key::Forge(forge_top::Key::DotTemperRevision { project: PROJECT })]));
    put_files(&mut world, &[(WAY_FILE, b"offer = []")]);
    world.restart_same();
    world.sign_in();
    host_stock(&mut world);
    for _ in 0..BOUND {
        if world.root.project_temper_revision(PROJECT).is_some_and(|row| row.refused.is_some()) {
            break;
        }
        world.tick();
    }
    let unread = world.root.project_temper_revision(PROJECT).expect("last observation");
    assert!(unread.refused.is_some() && unread.commit.is_none());
    let next = say(&mut world, first.task, 182);
    assert_eq!(
        section(&next).as_deref(),
        Some(b"- Exits unavailable: this project's `.temper/` could not be read.".as_slice())
    );
    reply(&mut world, &next, engine::Parts::none());
    world.close();
}

#[test]
fn a_chats_exits_are_cut_within_the_brief_budget() {
    const BRIEF_BYTES: u32 = 384;
    let mut limits = temper_engine_domain_world::forge_routes::box_limits();
    limits.brief.brief_bytes = BRIEF_BYTES;
    let mut unadopted = World::configured_stock_limits(&goal_branch::stock_defaults(), &stock::box_model(), &limits);
    unadopted.fake_env.limits.limits.content_bytes = 2048;
    let description = "x".repeat(480);
    let ship = format!("headline = 'Ship the patch'\nline = '{description}'\n{LANDING}");
    let mut world = method_world(
        unadopted,
        &[(WAY_FILE, b"offer = ['ship']"), (SHIP, ship.as_bytes()), (CHAT_CHARTER, CHARTER_WORDS)],
    );
    let chat = start_chat(&mut world);
    let exits = section(&chat).expect("the section survives the cut");
    assert!(exits.starts_with(b"- `ship`, a landing exit: Ship the patch. "));
    assert!(exits.ends_with(b" bytes cut]\n"));
    let total: usize = chat
        .sections
        .iter()
        .filter_map(|section| match &section.body {
            engine::BriefBody::Text(words) => Some(words.len()),
            engine::BriefBody::Missing(_) => None,
        })
        .sum();
    assert!(total <= usize::try_from(BRIEF_BYTES).expect("brief bounds"));
    reply(&mut world, &chat, engine::Parts::none());
    world.close();
}
