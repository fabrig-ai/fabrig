//! What a standing role or recipe agent can start (temper/docs/design/domain/agent/tools-start.md, 5).
use super::*;
use crate::forge_routes::questions::next_producer;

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
    world.refuse_temper_reads(true);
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
