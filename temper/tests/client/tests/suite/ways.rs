//! Ways and their previews reach the client's pages from the engine
//! (temper/docs/design/client/pages/settings-workflow.md, 1; temper/docs/design/testing/tiers.md, 1.1).
use jig_client_kit::harness::{ClientId, Settings, Until, World};
use skein_ui::{Node, Role, Style};
use skein_world::domain::Verdict;
use temper_client_domain::{
    Action, Address, Event,
    pages::{
        Act, home,
        project_ways::{Edit, ProjectWays, State},
    },
};
use temper_client_protocol_wire::v1 as w;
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
fn panel(world: &Clients, person: ClientId) -> &w::WaysPanel {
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
fn styled(nodes: &[Node], style: Style) -> &[Node] {
    let at = nodes.iter().position(|node| node.styles.as_slice().contains(&style)).expect("styled subtree");
    subtree(nodes, at)
}
fn press(world: &mut Clients, person: ClientId, role: Role, name: &[u8]) {
    let action = &under(world.tree(person).nodes(), role, name)[0];
    assert!(action.binding.is_some(), "{action:?} is actionable");
    world.act(person, action.id, skein_ui::Act::Press);
    settle(world);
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

fn offered<'a>(world: &'a Clients, person: ClientId, name: &[u8]) -> &'a w::WayRow {
    panel(world, person).offered.iter().find(|row| row.name.as_ref() == name).expect("engine offers the way")
}

fn rail_slot(nodes: &[Node]) -> &Node {
    styled(nodes, look::CATALOGUE_PANE)
        .iter()
        .find(|node| node.role == Role::Slot && node.key.is_some())
        .expect("the selected rail has a keyed slot")
}

fn assert_rail(nodes: &[Node], row: &w::WayRow) {
    let pane = styled(nodes, look::CATALOGUE_PANE);
    assert_eq!(pane[0].name.as_deref(), Some(row.headline.as_ref()));
    let rails: Vec<_> = nodes.iter().filter(|n| n.styles.as_slice().contains(&look::WAY_RAIL_FIGURE)).collect();
    let figure = styled(pane, look::WAY_RAIL_FIGURE);
    assert_eq!(rails, [&figure[0]], "only the selected way draws a rail");
    assert!(figure[0].drawing.is_some());
    assert!(figure.iter().all(|node| node.binding.is_none()), "no project acts in the rail");
    let list = under(figure, Role::List, b"The way a change goes");
    let items = list.iter().enumerate().filter(|(_, n)| n.role == Role::Item);
    let path = row.path.as_ref().expect("engine draws this way");
    assert_eq!(items.clone().count(), path.stops.as_slice().len());
    for ((i, _), stop) in items.zip(&path.stops) {
        let item = subtree(list, i);
        if stop.actor == w::Actor::Bar {
            assert_eq!(words(item).as_bytes(), stop.words.as_ref());
        } else {
            let label = item
                .iter()
                .find(|n| n.role == Role::Disclosure)
                .and_then(|n| n.name.as_deref())
                .expect("a stop disclosure");
            let suffix = label.strip_prefix(stop.words.as_ref()).expect("the engine's words at this stop");
            assert!(suffix.is_empty() || suffix.starts_with(b" ("), "only small words can follow a label");
        }
    }
}

fn roles_fixture() -> Joint {
    use temper_engine_domain_world::{direct::Driver, oracle, store::Store};
    let limits = fixtures::domain_limits();
    let mut bounds = temper_client_world::front::engine_limits();
    bounds.tasks.charters = kinds::STOCK_CHARTER_NUMBER;
    let mut config = kinds::configuration(&bounds);
    let mut charters = config.core.defaults.charters.into_vec();
    for number in [9, 11, 17] {
        let mut charter = charters[0].clone();
        charter.number = number;
        charters.push(charter);
    }
    config.core.defaults.charters = charters.into_boxed_slice();
    let mut templates = config.core.defaults.templates.into_vec();
    let chat = &mut templates[0];
    chat.executor = jig_domain_people::TemplateExecutor::Charter(17);
    let ask = jig_domain_core::Template {
        number: 5,
        name: Some(b"ask-temper".as_slice().into()),
        executor: jig_domain_people::TemplateExecutor::Charter(11),
        ..chat.clone()
    };
    templates.push(ask);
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
fn ask_and_how_work_runs_draw_their_own_starts_with_or_without_checks() {
    for (repository, expected, checks) in
        [(Repository::CiAndTiers, WITH_CHECKS, true), (Repository::Neither, WITHOUT_CHECKS, false)]
    {
        let (mut world, person) = with_repository(Reader::Owner, Some(repository));
        assert_eq!(panel(&world, person).own.repository.as_deref(), Some(b"acme/shop".as_slice()));
        let nodes = world.tree(person).nodes();
        assert_eq!(drawn_path(under(nodes, Role::Group, b"How work runs")), expected);
        assert_eq!(words(styled(nodes, look::WAY_LINE)), "project-1 runs settings of its own.");
        assert!(!named(nodes, Role::Heading { level: 1 }, b"A way of its own"));
        no_acts(nodes);

        act(&mut world, person, Act::Go { address: Address::Settings { project: PROJECT } });
        let land = offered(&world, person, b"land");
        let stops = land.path.as_ref().expect("the handed change's offered path").stops.as_slice();
        let starts: Vec<_> = stops.iter().take(3).map(|s| (&s.actor, &s.step, s.words.as_ref())).collect();
        assert_eq!(
            starts,
            [
                (&w::Actor::Person, &w::PathStep::Ask, b"you talk".as_slice()),
                (&w::Actor::Agent, &w::PathStep::Produce, b"it makes"),
                (&w::Actor::Person, &w::PathStep::Approve, b"you accept"),
            ]
        );
        assert_eq!(stops.iter().any(|stop| stop.words.as_ref() == b"CI"), checks);
        assert_eq!(stops.iter().any(|stop| stop.step == w::PathStep::Verify), checks);
        let nodes = world.tree(person).nodes();
        assert_rail(nodes, land);
        assert!(!named(nodes, Role::Group, b"How work runs"));
        assert!(named(nodes, Role::Heading { level: 1 }, b"Talk first, then pick how it runs"));
        no_acts(nodes);
    }
}

#[test]
fn selection_swaps_one_rail_and_keeps_all_line_rows() {
    let (mut world, person) = with_repository(Reader::Owner, Some(Repository::Neither));
    act(&mut world, person, Act::Go { address: Address::Settings { project: PROJECT } });
    let first = offered(&world, person, b"land");
    // Swap two ways whose words fit the rail. The milestone still has a line row,
    // but its gathered path crowds both judgement lines and uses the stop list.
    let next = offered(&world, person, b"change");
    assert_ne!(first.path, next.path);
    assert_rail(world.tree(person).nodes(), first);
    let nodes = world.tree(person).nodes();
    let before = styled(nodes, look::WAY_RAIL_FIGURE)[0].drawing.clone();
    let slot = rail_slot(nodes).key;
    let headline = next.headline.clone();
    press(&mut world, person, Role::Tab, &headline);

    let nodes = world.tree(person).nodes();
    let selected = offered(&world, person, b"change");
    assert_rail(nodes, selected);
    assert_ne!(styled(nodes, look::WAY_RAIL_FIGURE)[0].drawing, before);
    assert_ne!(rail_slot(nodes).key, slot, "the former rail's local card does not carry over");
    assert!(under(nodes, Role::Tab, &headline)[0].states.as_slice().contains(&skein_ui::State::Selected));

    let limits = ways::limits();
    let bounds = fixtures::view_bounds(&limits, &fixtures::phrasebooks(&limits));
    let mut print = skein_ui_text::Print::new(&bounds.tree).expect("line client limits");
    skein_ui_text::render(world.tree(person), b"temper", None, &mut print);
    let mut output = std::str::from_utf8(print.text.as_slice()).expect("line client words");
    for row in &panel(&world, person).offered {
        let headline = std::str::from_utf8(&row.headline).expect("offered headline");
        let line = std::str::from_utf8(row.line.as_deref().expect("stock way's line")).expect("line");
        let (_, after_headline) = output.split_once(headline).expect("offered headline printed in order");
        let (_, after_tab) = after_headline.split_once('\n').expect("end of the tab's line");
        output = after_tab.trim_start().strip_prefix(line).expect("the offered way's line follows its headline");
    }
}

#[test]
fn an_edit_draws_the_engine_previews_paths_and_faults() {
    let (mut world, person) = with_repository(Reader::Owner, Some(Repository::Neither));
    act(&mut world, person, Act::Go { address: Address::Settings { project: PROJECT } });
    let goal = offered(&world, person, b"goal");
    assert!(goal.path.is_some(), "the watched goal has a stock path");
    let headline = goal.headline.clone();
    let clean = panel(&world, person).clone();
    press(&mut world, person, Role::Tab, &headline);
    press(&mut world, person, Role::Button, b"Move goal earlier");
    let Edit::Draft(draft) = page(&world, person).edit() else { panic!("the edit leaves a draft") };
    assert_eq!(draft.offer().get(1).map(AsRef::as_ref), Some(b"goal".as_slice()));
    let answer = draft.answer().expect("the engine answers the preview");
    let nodes = world.tree(person).nodes();
    assert_eq!(panel(&world, person), &clean, "preview does not change the watch");
    let goal = answer.ways.iter().find(|row| row.name.as_ref() == b"goal").expect("preview includes the moved row");
    assert!(goal.path.is_none());
    let faults: Vec<_> = goal.faults.iter().map(AsRef::as_ref).collect();
    assert_eq!(
        faults,
        [
            b".temper/ways/goal.toml:7: `goal` has no file: .temper/charters/goal.md".as_slice(),
            b".temper/ways/goal.toml:23: `implementer` has no file: .temper/charters/implementer.md",
        ]
    );
    assert!(!styled(nodes, look::CATALOGUE_PANE).iter().any(|node| node.drawing.is_some()));
    let tabs = styled(nodes, look::CATALOGUE_TABS);
    for fault in faults {
        assert!(named(tabs, Role::Paragraph, fault));
    }
    let review = &under(nodes, Role::Button, b"Review the change")[0];
    assert!(review.states.as_slice().contains(&skein_ui::State::Disabled));

    let land = answer.ways.iter().find(|row| row.name.as_ref() == b"land").expect("preview includes the handed way");
    let path = land.path.as_ref().expect("the handed way still has a path");
    assert_eq!(path.stops.get(0).map(|stop| stop.words.as_ref()), Some(b"you talk".as_slice()));
    let headline = land.headline.clone();
    let land = land.clone();
    press(&mut world, person, Role::Tab, &headline);
    assert_rail(world.tree(person).nodes(), &land);
}

#[test]
fn keep_without_edits_returns_home_and_only_completes_the_ways_step() {
    use temper_engine_domain::Key;
    use temper_engine_domain_forge as forge;

    let (mut world, person) = with_repository(Reader::Owner, Some(Repository::Neither));
    let home_address = Address::Home { project: PROJECT };
    let settings = Address::Settings { project: PROJECT };
    act(&mut world, person, Act::Go { address: home_address.clone() });
    let before = home::facts(world.root(person).person(), PROJECT, skein_lib::Wall::EPOCH);
    assert!(before.to_begin());
    assert_eq!(before.ways, Some(false));
    assert_eq!(before.chat, Some(false));
    assert_eq!(before.skip, home::Skip::NotSkipped);

    press(&mut world, person, Role::Link, b"See the ways");
    assert_eq!(world.root(person).person().pages().address(), &settings);
    let clean = panel(&world, person).clone();
    assert!(matches!(page(&world, person).edit(), Edit::Clean));
    press(&mut world, person, Role::Button, b"Keep these");
    assert_eq!(world.root(person).person().pages().address(), &home_address);
    let caller = world.front().caller;
    let facts: Vec<_> = world
        .front()
        .engine
        .store
        .rows
        .keys()
        .filter_map(|key| {
            if let Key::Forge(forge::Key::Dismissed { party, what }) = key { Some((*party, *what)) } else { None }
        })
        .collect();
    assert_eq!(facts, [(caller, forge::PersonFact::Ways { project: PROJECT })]);

    act(&mut world, person, Act::SignOut);
    let fresh = ways::person(&mut world, caller, home_address);
    settle(&mut world);
    let after = home::facts(world.root(fresh).person(), PROJECT, skein_lib::Wall::EPOCH);
    assert_eq!(after.ways, Some(true));
    assert_eq!(after.chat, before.chat);
    assert_eq!(after.repository, before.repository);
    assert_eq!(after.skip, before.skip);
    assert!(after.to_begin(), "the other steps are not skipped");
    assert!(!named(world.tree(fresh).nodes(), Role::Link, b"See the ways"));
    assert!(named(world.tree(fresh).nodes(), Role::Button, b"Skip"));
    act(&mut world, fresh, Act::Go { address: settings });
    assert_eq!(panel(&world, fresh), &clean, "Keep writes no ways");
    let nodes = world.tree(fresh).nodes();
    assert!(named(nodes, Role::Navigation, b"How work runs"));
    assert!(!named(nodes, Role::Heading { level: 1 }, b"Talk first, then pick how it runs"));
    assert!(!named(nodes, Role::Button, b"Keep these"));
    assert!(!named(nodes, Role::Button, b"Later"));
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
