//! What a standing role or recipe agent can start (temper/docs/design/domain/agent/tools-start.md, 5).
use super::*;
use crate::forge_routes::questions::next_producer;

const CHANGE: &str = "Change. Describe a change. One agent writes it, another reviews it, and temper lands it. Starts with a change; takes repository, priority.";
const GOAL_WAY: &[u8] = br"
headline = 'Goal'
line = 'Build one goal on its own branch and land it when done.'
start = 'goal'
takes = ['words', 'documents']

[tasks.goal]
executor = { agent = 'goal' }
contract = 'report'
holds = ['branch']
lands = 'whole'
into = 'base'
gates = []
landing = { ci = true, up_to_date = true }
delegates = { change = {} }

[tasks.change]
executor = 'change'
into = 'parent'
producer = 'build'
landing = { ci = false, up_to_date = false }

[tasks.build]
executor = { agent = 'implementer' }
contract = 'change'
";
const GOAL_PATH: &[u8] = b".temper/ways/goal.toml";
const NEST_PATH: &[u8] = b".temper/ways/nest.toml";

fn section(run: &engine::Assignment, title: &[u8]) -> Option<Box<[u8]>> {
    let charter = temper_engine_smith::charter(run);
    let mut sections = charter.brief.sections.iter().filter(|section| section.title.as_ref() == title);
    let text = sections.next().map(|section| section.text.clone());
    assert!(sections.next().is_none(), "only one section with this title");
    text
}

fn no_start_section(run: &engine::Assignment) {
    assert_eq!(section(run, b"Ways"), None);
    assert_eq!(section(run, b"Recipes"), None);
}

#[test]
fn a_roles_ways_in_stock_follow_grant_order_or_list_the_default_alone() {
    let mut world = world();
    worker(&mut world);
    let ordered = format!(
        "- `goal`, your default: Goal. Build one goal on its own branch and land it when done. Starts with an agent; takes repository, priority.\n- `change`: {CHANGE}"
    );
    let default = format!("- `change`, your default: {CHANGE}");
    for (key, words, expected) in
        [(151, b"Watch\n\nWays: goal, change\n".as_slice(), ordered), (152, b"Watch", default)]
    {
        let run = role_with(&mut world, key, 25_000, words);
        assert_eq!(section(&run, b"Ways").as_deref(), Some(expected.as_bytes()));
        assert_eq!(section(&run, b"Recipes"), None);
        copies::reply(&mut world, &run, engine::Parts::none());
    }
    world.close();
}

#[test]
fn a_roles_brief_lists_granted_delegate_exits_taking_diff() {
    let mut world = delegate_diff_ways(unadopted(), DELEGATE_DIFF_OFFER);
    worker(&mut world);
    let run = role_with(&mut world, 151, 190_000, b"Watch\n\nWays: land, milestone, goal\n");
    let expected = b"- `milestone`, your default: Bring the pieces together. Starts with a gathering, which start proposes to your person; takes priority.\n- `goal`: Build on the change. Starts with an agent; takes priority.";
    assert_eq!(section(&run, b"Ways").as_deref(), Some(expected.as_slice()));
    copies::reply(&mut world, &run, engine::Parts::none());
    world.close();
}

#[test]
fn a_roles_brief_explains_empty_and_malformed_grants() {
    const EMPTY: &[u8] = b"- None: no way your grant names is offered here; ask your person.";
    const FAULT: &[u8] = b"- None: your grant doesn't read: line 4: `May tighten:` names `llm`, which only `May set:` gives; ask your person.";
    let mut world =
        method_world(unadopted(), &[(WAY_FILE, b"offer = ['land']"), (copies::EXIT_FILE, copies::LAND_AT_ONCE)]);
    worker(&mut world);
    for (key, words, expected) in [
        (151, b"Watch\n\nWays: missing\n".as_slice(), EMPTY),
        (152, b"Watch\n\nWays: land\n", EMPTY),
        (153, b"Watch\n\nWays: change\nMay tighten: llm\n", FAULT),
        (154, b"Watch", b"- None: this project offers no way a start can name; ask your person."),
    ] {
        let run = role_with(&mut world, key, 25_000, words);
        assert_eq!(section(&run, b"Ways").as_deref(), Some(expected));
        copies::reply(&mut world, &run, engine::Parts::none());
    }
    world.close();
}

#[test]
fn a_roles_ways_follow_the_latest_revision_on_its_next_turn() {
    let mut world = method_world(
        unadopted(),
        &[
            (WAY_FILE, b"offer = ['give', 'land', 'ship', 'gather']\ndefault = 'give'"),
            (CHARTER, CHARTER_WORDS),
            (b".temper/ways/give.toml", GIVE),
            (b".temper/ways/gather.toml", super::super::GATHER),
            (copies::EXIT_FILE, copies::LAND_AT_ONCE),
            (SHIP_FILE, SHIP),
            (REVIEWER_FILE, REVIEWER_CHARTER),
        ],
    );
    worker(&mut world);
    let run = role_with(&mut world, 151, 190_000, b"Watch\n\nWays: land, ship, missing, gather, give\n");
    assert_eq!(section(&run, b"Ways").as_deref(), Some(b"- `gather`, your default: Bring the pieces together. Starts with a gathering, which start proposes to your person; takes priority.\n- `give`: Give it. Starts with a change; takes repository, priority.".as_slice()));
    copies::reply(&mut world, &run, engine::Parts::none());
    copies::observe_revision(&mut world, &[(WAY_FILE, b"offer = ['land', 'ship', 'give']")]);
    let next = copies::say(&mut world, run.task, 152);
    assert!(next.attempt > run.attempt);
    assert_eq!(
        section(&next, b"Ways").as_deref(),
        Some(b"- `give`, your default: Give it. Starts with a change; takes repository, priority.".as_slice())
    );
    copies::reply(&mut world, &next, engine::Parts::none());
    world.close();
}

#[test]
fn a_roles_ways_say_when_temper_is_unread() {
    let mut world = world();
    world.drain_cut();
    world.store.seed(Box::new([]), Box::new([Key::Forge(forge_top::Key::DotTemperRevision { project: PROJECT })]));
    put_files(&mut world, &[(WAY_FILE, b"offer = []")]);
    world.restart_same();
    world.sign_in();
    for _ in 0..BOUND {
        if world.root.project_temper_revision(PROJECT).is_some_and(|row| row.refused.is_some()) {
            break;
        }
        world.tick();
    }
    let unread = world.root.project_temper_revision(PROJECT).expect("last observation");
    assert!(unread.refused.is_some() && unread.commit.is_none());
    worker(&mut world);
    let run = role(&mut world);
    assert_eq!(
        section(&run, b"Ways").as_deref(),
        Some(b"- Ways unavailable: this project's `.temper/` could not be read.".as_slice())
    );
    copies::reply(&mut world, &run, engine::Parts::none());
    world.close();
}

#[test]
fn fabrigs_goal_brief_lists_its_change_recipe() {
    let mut world = method_world(
        unadopted(),
        &[
            (WAY_FILE, b"offer = ['goal']"),
            (GOAL_PATH, GOAL_WAY),
            (b".temper/charters/goal.md", b"+++\nsettings = 'goal'\n+++\nPlan and delegate.\n"),
            (b".temper/charters/implementer.md", CHARTER_WORDS),
        ],
    );
    worker(&mut world);
    let mut request = call(Some(b"goal"));
    request.values.budget = Some(tasks::TemplateBudget::Amount(190_000));
    let (goal, _, _) = started(start(&mut world, 151, request), b"goal");
    let run = assigned(&mut world, goal);
    assert_eq!(section(&run, b"Recipes").as_deref(), Some(b"- `change`, a change.".as_slice()));
    assert_eq!(section(&run, b"Ways"), None);
    world.close();
}

fn mixed() -> String {
    std::str::from_utf8(NESTED).expect("nested fixture").replace(
        "inner = { at_most = 1 }, change = {}, other = {}",
        "inner = {}, change = { at_most = 2 }, consult = {}",
    ) + "\n[tasks.consult]\nexecutor = 'person'\n"
}

#[test]
fn a_work_brief_lists_its_recorded_edges_not_the_latest_ways() {
    let mut world = nested_world(unadopted(), mixed().as_bytes());
    let task = start_outer(&mut world, None);
    let current = copies::observe_revision(&mut world, &[(NEST_PATH, NESTED)]);
    let held = test_access::core(world.root.test_engine()).work(task).expect("held recipes");
    assert!(held.revision < current);
    worker(&mut world);
    let run = assigned(&mut world, task);
    assert_eq!(
        section(&run, b"Recipes").as_deref(),
        Some(b"- `inner`, an agent.\n- `change`, a change, at most 2.\n- `consult`, a person.".as_slice())
    );
    let inner = delegated(&mut world, &run, 91, goal_tool(Some(b"inner"), false));
    let inner = assigned(&mut world, inner);
    assert_eq!(section(&inner, b"Recipes").as_deref(), Some(b"- None: your recipe delegates no recipe.".as_slice()));
    world.close();
}

#[test]
fn chats_advisors_and_change_producers_have_no_start_section() {
    let (mut world, goal) = nested();
    let advisor = delegated(&mut world, &goal, 91, goal_tool(None, true));
    no_start_section(&assigned(&mut world, advisor));
    let change = delegated(&mut world, &goal, 92, one_change(change(Some(b"other"))));
    no_start_section(&next_producer(&mut world, change));
    let plain = plain_chat(&mut world, 152, b"Read without a copy");
    no_start_section(&plain);
    assert_eq!(section(&plain, b"Exits"), None);
    copies::observe_revision(&mut world, &[(b".temper/charters/chat.md", CHARTER_WORDS)]);
    let (chat, _, _) = started(begin_chat(&mut world, 153, copies::chat_request()), b"chat");
    let chat = assigned(&mut world, chat);
    no_start_section(&chat);
    assert!(section(&chat, b"Exits").is_some());
    world.close();
}

#[test]
fn ways_and_recipes_are_cut_at_the_brief_read_bound() {
    const READ_BYTES: u32 = 64;
    let mut limits = temper_engine_domain_world::forge_routes::box_limits();
    limits.brief.read_bytes = READ_BYTES;
    let mut world = World::configured_stock_limits(&goal_branch::stock_defaults(), &stock::box_model(), &limits);
    world.fake_env.limits.limits.content_bytes = 2048;
    world.fake_env.limits.limits.files = 16;
    let mut world = nested_world(world, mixed().as_bytes());
    worker(&mut world);
    let role = role_with(&mut world, 152, 25_000, b"Watch");
    let goal = start_outer(&mut world, None);
    let goal = assigned(&mut world, goal);
    for (run, title, prefix) in [
        (&role, b"Ways".as_slice(), b"- `nest`, your default: Nested goals.".as_slice()),
        (&goal, b"Recipes", b"- `inner`, an agent.\n- `change`, a change"),
    ] {
        let text = section(run, title).expect("the section survives the cut");
        assert!(text.starts_with(prefix), "{}", String::from_utf8_lossy(&text));
        assert!(text.ends_with(b" bytes cut]\n"));
        assert!(text.len() <= usize::try_from(READ_BYTES).expect("brief read bounds"));
    }
    world.close();
}
