//! The project's ways watch reaches both pages through the client and engine.
//! (temper/docs/design/client/pages/README.md and temper/docs/design/client/pages/settings.md, 2; temper/docs/design/testing/tiers.md, 1.1).
use jig_client_kit::harness::{ClientId, Settings, Until, World};
use skein_ui::{Node, Role};
use skein_world::domain::Verdict;
use temper_client_domain::{
    Action, Address, Event,
    pages::Act,
    pages::project_ways::{ProjectWays, State},
};
use temper_client_view::look;
use temper_client_world::{
    app::Temper,
    fixtures,
    front::{
        Joint,
        ways::{self, Reader, Repository},
    },
};
use temper_engine_domain_world::kinds;

const PROJECT: u32 = 1;
type Clients = World<Temper, Joint>;

fn world(reader: Reader) -> (Clients, ClientId) {
    with_repository(reader, None)
}
fn with_repository(reader: Reader, repository: Option<Repository>) -> (Clients, ClientId) {
    let mut world = World::new(
        Settings { seed: fixtures::SEED, words: fixtures::decision_words(), ..Settings::default() },
        ways::with_repository(fixtures::SEED, &ways::limits(), reader, repository),
    );
    world.randomness(0, 0, 0);
    let caller = world.front().caller;
    let person = ways::person(&mut world, caller, Address::Ask { project: PROJECT });
    settle(&mut world);
    (world, person)
}
fn settle(world: &mut Clients) {
    let outcome = world.run(Until::Time(world.now().saturating_add(fixtures::WITHIN)));
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
}
fn page(world: &Clients, person: ClientId) -> &ProjectWays {
    world.root(person).person().pages().project_ways().expect("project ways are watched")
}
fn panel(world: &Clients, person: ClientId) -> &temper_client_protocol_wire::v1::WaysPanel {
    let State::Shown(panel) = page(world, person).state() else { panic!("ways shown: {:?}", page(world, person)) };
    panel
}
fn act(world: &mut Clients, person: ClientId, act: Act) {
    world.event(person, Event::Act { action: Action::Pages(act) }.into());
    settle(world);
}
fn subtree(nodes: &[Node], at: usize) -> &[Node] {
    &nodes[at..at + usize::try_from(nodes[at].size).expect("subtree size")]
}
fn under<'a>(nodes: &'a [Node], role: Role, name: &[u8]) -> &'a [Node] {
    let at = nodes
        .iter()
        .position(|node| node.role == role && node.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("{role:?} {} drawn", String::from_utf8_lossy(name)));
    subtree(nodes, at)
}
fn words(nodes: &[Node]) -> String {
    nodes
        .iter()
        .flat_map(|node| node.text.as_slice())
        .map(|run| std::str::from_utf8(&run.text).expect("page words"))
        .collect()
}
fn named(nodes: &[Node], role: Role, name: &[u8]) -> bool {
    nodes.iter().any(|node| node.role == role && node.name.as_deref() == Some(name))
}
fn no_acts(nodes: &[Node]) {
    assert!(!named(nodes, Role::Button, b"Use this"), "no Use this");
    assert!(!named(nodes, Role::Button, b"Keep it"), "no Keep it");
    assert!(!named(nodes, Role::List, b"Stock ways:"));
    assert!(!named(nodes, Role::Menu, b"Stock ways"));
}
fn drawn_path(nodes: &[Node]) -> String {
    under(nodes, Role::List, b"The way a change goes")
        .iter()
        .filter(|node| node.role == Role::Item)
        .map(|node| std::str::from_utf8(node.name.as_deref().expect("named stop")).expect("stop words"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn roles_fixture() -> Joint {
    use temper_engine_domain_world::{direct::Driver, oracle, store::Store};
    let limits = fixtures::domain_limits();
    let mut bounds = temper_client_world::front::engine_limits();
    // Fixture room for the stock kinds beside these six charters.
    bounds.tasks.charters = 16;
    let mut config = kinds::configuration(&bounds);
    let mut charters = config.core.defaults.charters.into_vec();
    for number in [9, 11, 12] {
        let mut charter = charters[0].clone();
        charter.number = number;
        charters.push(charter);
    }
    config.core.defaults.charters = charters.into_boxed_slice();
    let mut templates = config.core.defaults.templates.into_vec();
    for (number, charter, name) in [(5, 11, b"ask-temper".as_slice()), (6, 12, b"design-session")] {
        let mut template = templates[0].clone();
        template.number = number;
        template.name = Some(name.into());
        template.executor = jig_domain_people::TemplateExecutor::Charter(charter);
        templates.push(template);
    }
    config.core.defaults.templates = templates.into_boxed_slice();
    let bootstrap = oracle::config::copy(&config);
    let mut driver = Driver::cold(Store::with_limits(&bounds), bootstrap, &bounds);
    driver.settle();
    let store = driver.take_store();
    let restart = oracle::config::copy(&config);
    Joint::with_engine(fixtures::SEED, &limits, store, [config, restart], &bounds, 1)
}

#[test]
fn how_work_runs_draws_the_project_roles() {
    let mut stock = World::new(
        Settings { seed: fixtures::SEED, words: fixtures::decision_words(), ..Settings::default() },
        roles_fixture(),
    );
    stock.randomness(0, 0, 0);
    let caller = stock.front().caller;
    let person = stock.client(caller, Address::Settings { project: PROJECT });
    settle(&mut stock);
    let nodes = stock.tree(person).nodes();
    assert!(named(nodes, Role::Heading { level: 2 }, b"Roles"));
    let roles = nodes.iter().filter(|node| node.styles.as_slice().contains(&look::HOW_ROLE)).collect::<Vec<_>>();
    assert_eq!(
        roles.iter().map(|node| node.name.as_deref().expect("role name")).collect::<Vec<_>>(),
        [b"Chat".as_slice(), b"Ask temper", b"Coding agent", b"Reviewer", b"Status agent"]
    );
    assert_eq!(
        roles.last().expect("status agent").description.as_deref(),
        Some(b"When you look at Home after landings or findings: writes the few lines at the top of Home, from what landed and what waits".as_slice())
    );
}

const WITH_CHECKS: &str = "you ask, a person\nproduce, an agent\ncheck, code\nreview, an agent\nrepair, an agent, when needed (tests, review)\ncheck, code\nconflict, code, when needed\nresolve, an agent, when needed\nmerge, code\nverify, code\nmain, a branch";
const WITHOUT_CHECKS: &str = "you ask, a person\nproduce, an agent\nreview, an agent\nrepair, an agent, when needed (review)\nconflict, code, when needed\nresolve, an agent, when needed\nmerge, code\nmain, a branch";

#[test]
fn ask_and_how_work_runs_draw_the_projects_path_with_or_without_checks() {
    for (repository, expected) in [(Repository::CiAndTiers, WITH_CHECKS), (Repository::Neither, WITHOUT_CHECKS)] {
        let (mut world, person) = with_repository(Reader::Owner, Some(repository));
        assert_eq!(panel(&world, person).own.repository.as_deref(), Some(b"acme/shop".as_slice()));
        for address in [Address::Ask { project: PROJECT }, Address::Settings { project: PROJECT }] {
            let is_settings = matches!(address, Address::Settings { .. });
            act(&mut world, person, Act::Go { address });
            let nodes = world.tree(person).nodes();
            let shown = under(nodes, Role::Group, b"How work runs");
            assert_eq!(drawn_path(shown), expected);
            let line = nodes.iter().position(|node| node.styles.as_slice().contains(&look::WAY_LINE)).unwrap();
            assert_eq!(words(subtree(nodes, line)), "Project 1 runs settings of its own.");
            assert_eq!(named(nodes, Role::Heading { level: 1 }, b"A way of its own"), is_settings);
            no_acts(nodes);
        }
    }
}

#[test]
fn a_custom_rule_draws_yours_without_checks_or_acts() {
    let (world, person) = with_repository(Reader::Owner, Some(Repository::Yours));
    let nodes = world.tree(person).nodes();
    assert!(!nodes.iter().any(|node| node.role == Role::Tabs));
    let own = under(nodes, Role::Group, b"How work runs");
    assert!(!drawn_path(own).lines().any(|line| line == "check, code"));
    no_acts(nodes);
}

#[test]
fn a_review_stop_links_to_its_role_and_closes_when_leaving() {
    let (mut world, person) = world(Reader::Owner);
    act(&mut world, person, Act::WayStop { project: PROJECT, stop: 2 });
    let review = under(world.tree(person).nodes(), Role::Region, b"Review");
    for label in [b"Model".as_slice(), b"Can", b"Asked to"] {
        assert!(named(review, Role::Term, label));
    }
    let open = review
        .iter()
        .find(|node| node.role == Role::Link && node.name.as_deref() == Some("Open the reviewer ›".as_bytes()))
        .expect("reviewer's role link")
        .id;
    world.act(person, open, skein_ui::Act::Press);
    settle(&mut world);
    let nodes = world.tree(person).nodes();
    let at = nodes.iter().position(|node| node.role == Role::Main).expect("role page's main");
    let main = subtree(nodes, at);
    assert!(named(main, Role::Heading { level: 1 }, b"The reviewer"));
    assert!(named(main, Role::Term, b"Asked to"));
    act(&mut world, person, Act::Go { address: Address::Ask { project: PROJECT } });
    assert!(!named(world.tree(person).nodes(), Role::Region, b"Review"));
}

#[test]
fn a_member_reads_the_ways_without_an_act() {
    let (world, person) = world(Reader::Member);
    assert!(!panel(&world, person).may_change);
    let nodes = world.tree(person).nodes();
    assert_eq!(drawn_path(under(nodes, Role::Group, b"How work runs")), WITHOUT_CHECKS);
    no_acts(nodes);
}
