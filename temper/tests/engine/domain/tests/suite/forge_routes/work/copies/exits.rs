//! Exits in the chat's assigned brief (temper/docs/design/domain/copies/README.md, 4).
use super::*;
use jig_domain_core::test_access;

const STOCK: &[u8] = b"- `land`, a landing exit: Land. The change you made together, checked by CI, lands in main. Deliver with way `land`.\n\
- `change`, a delegate exit: Change. Describe a change. One agent writes it, another reviews it, and temper lands it. Deliver with way `change`.\n\
- `goal`, a delegate exit: Goal. Build one goal on its own branch and land it when done. Accepting it lands what you made through `land` first, then starts the work. Deliver with way `goal`.\n\
- `milestone`, a delegate exit: Milestone. Design first. Each goal is built on its own branch and lands when done. Accepting it lands what you made through `land` first, then starts the work. Write its goals in `documents/goals.md` first: a line `## name: Title` for each; straight under it, before its words, `After: name, name` where it waits for goals above it; then its words. Deliver with way `milestone`.";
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
    let (task, _, _) = started(begin_chat(world, 181, chat_request()), b"chat");
    first_turn(world, task)
}

#[test]
fn only_copy_chat_briefs_list_the_stock_exits() {
    let mut world = world();
    let chat = start_chat(&mut world);
    assert_eq!(section(&chat).as_deref(), Some(STOCK));
    reply(&mut world, &chat, engine::Parts::none());

    let ask = ask_temper(&world, b"Explain how our work runs");
    let other = assigned_chat(&mut world, 182, ask);
    assert!(other.workspace.repositories.is_empty());
    assert_eq!(section(&other), None);
    park_chat(&mut world, &other);
    world.close();
}

#[test]
fn a_project_with_direct_only_hand_it_over_and_milestone_lists_land_alone() {
    let mut world = method_world(
        unadopted(),
        &[
            (WAY_FILE, b"offer = ['land', 'hand-it-over', 'milestone']"),
            (EXIT_FILE, LAND_AT_ONCE),
            (b".temper/ways/hand-it-over.toml", b"headline='Hand it over'\nstart='change'\n[tasks.change]\nexecutor='change'\ninto='base'\nproducer='build'\n[tasks.build]\nexecutor={agent='careful'}\ncontract='change'"),
            (b".temper/ways/milestone.toml", b"headline='Milestone'\nstart='milestone'\n[tasks.milestone]\nexecutor='gathering'\ngathers='goal'\n[tasks.goal]\nexecutor={agent='careful'}"),
            (CHAT_CHARTER, CHARTER_WORDS),
            (CHARTER, CHARTER_WORDS),
        ],
    );
    let chat = start_chat(&mut world);
    assert_eq!(
        section(&chat).as_deref(),
        Some(b"- `land`, a landing exit: Land it. Deliver with way `land`.".as_slice())
    );
    reply(&mut world, &chat, engine::Parts::none());
    world.close();
}

#[test]
fn a_delegate_exit_taking_diff_names_the_landing_exit_it_lands_through() {
    let ship = format!("headline = 'Ship the patch'\n{LANDING}");
    let mut world = method_world(
        unadopted(),
        &[
            (WAY_FILE, b"offer = ['milestone', 'ship']"),
            (b".temper/ways/milestone.toml", b"headline='Milestone'\nline='Design first.'\nstart='milestone'\ntakes=['diff', 'words']\n[tasks.milestone]\nexecutor='gathering'\ngathers='goal'\n[tasks.goal]\nexecutor={agent='careful'}"),
            (SHIP, ship.as_bytes()),
            (CHAT_CHARTER, CHARTER_WORDS),
            (CHARTER, CHARTER_WORDS),
        ],
    );
    let chat = start_chat(&mut world);
    assert_eq!(
        section(&chat).as_deref(),
        Some(
            b"- `milestone`, a delegate exit: Milestone. Design first. Accepting it lands what you made through `ship` first, then starts the work. Write its goals in `documents/goals.md` first: a line `## name: Title` for each; straight under it, before its words, `After: name, name` where it waits for goals above it; then its words. Deliver with way `milestone`.\n\
- `ship`, a landing exit: Ship the patch. Deliver with way `ship`."
                .as_slice()
        )
    );
    reply(&mut world, &chat, engine::Parts::none());
    world.close();
}

#[test]
fn a_chats_next_turn_reads_the_deployments_budget_switch() {
    const BUDGET_LINE: &[u8] = b", and `Budget: AMOUNT`";
    const TURN_KEY: u8 = 182;
    const BUDGET_KEY: u8 = 183;
    let mut world = adopted(unadopted().with_budgets_on());
    let first = start_chat(&mut world);
    let on = section(&first).expect("first turn's Exits");
    reply(&mut world, &first, engine::Parts::none());

    crate::forge_routes::budgets_off(&mut world, BUDGET_KEY);
    let next = say(&mut world, first.task, TURN_KEY);
    let off = section(&next).expect("next turn's Exits");
    assert!(skein_lib::bytes::find(&on, BUDGET_LINE).is_some());
    assert_eq!(off.as_ref(), STOCK);
    reply(&mut world, &next, engine::Parts::none());
    world.close();
}

#[test]
fn a_restored_pair_lists_the_stock_exits() {
    let mut world = world();
    let chat = start_chat(&mut world);
    reply(&mut world, &chat, engine::Parts::none());
    world.drain_cut();

    seed_stock_pair(&mut world, chat.task);
    let pair = b"pair".as_slice();
    let next = say(&mut world, chat.task, 182);
    assert_eq!(test_access::core(world.root.test_engine()).work(chat.task).expect("restored Pair").name.as_ref(), pair);
    assert_eq!(section(&next).as_deref(), Some(STOCK));
    reply(&mut world, &next, engine::Parts::none());
    world.close();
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
    let started_at = test_access::core(world.root.test_engine()).work(first.task).expect("chat work").revision;
    reply(&mut world, &first, engine::Parts::none());

    let offered = observe_revision(
        &mut world,
        &[(WAY_FILE, b"offer = ['deliver', 'send']"), (b".temper/ways/send.toml", send.as_bytes())],
    );
    assert!(offered > started_at);
    let next = say(&mut world, first.task, 182);
    assert!(next.attempt > first.attempt);
    assert_eq!(
        test_access::core(world.root.test_engine()).work(first.task).expect("same chat work").revision,
        started_at
    );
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
    world.refuse_temper_reads(true);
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
    unadopted.fake_env.limits.limits.files = 16;
    let description = "x".repeat(160);
    let ship = format!("headline = 'Ship the patch'\nline = '{description}'\n{LANDING}");
    let deliver = format!("line = '{description}'\ntakes = ['words']\n{GOAL_FILE}");
    let mut world = method_world(
        unadopted,
        &[
            (WAY_FILE, b"offer = ['ship', 'deliver']"),
            (SHIP, ship.as_bytes()),
            (HANDOFF, deliver.as_bytes()),
            (CHARTER, CHARTER_WORDS),
            (CHAT_CHARTER, CHARTER_WORDS),
        ],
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
