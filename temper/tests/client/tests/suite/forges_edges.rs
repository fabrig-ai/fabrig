//! Adversarial scenarios: client/forge/deployment.md; client/pages/README.md and client/forge/records.md and client/forge/family.md, 7 and client/view.md, 1–2, and client/view-navigation.md, 1 and client/pages/welcome.md, 2
//! ; client/web/addresses.md 1.
use jig_client_kit::harness::{ClientId, Until, World};
use skein_fake_person::{Find, Step as PersonStep};
use skein_lib::Duration;
use skein_ui::{Act, Role, State};
use skein_world::domain::Verdict;
use temper_client_domain::ChatsFilter;
use temper_client_domain::{Address, Choice, Step};
use temper_client_world::{app::Temper, fixtures as f, front::Joint};
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge;
use temper_engine_domain_world::{direct::Driver, walking};

type Pages = World<Temper, Joint>;
const OWNED: u16 = 1;
const GITHUB: u16 = 2;
const REMOTE: u16 = 3;
const FAKE: u16 = 4;
// walking::config gives each fake writer user 1.
const BOT_ID: u64 = 1;
// Enough for several 1–3 ms shell deliveries; below the 2 s request obligation.
const PENDING_WINDOW: Duration = Duration::from_millis(100);
const BOT: &[u8] = b"qa-bot";

fn flow(choice: Option<Choice>) -> Address {
    Address::ConnectForge { forge: choice }
}
fn at(forge: u16) -> Address {
    flow(Some(Choice::Forge(forge)))
}
fn see(role: Role, name: &[u8]) -> PersonStep<Address> {
    PersonStep::See { find: Find::exactly_named(role, name), within: f::WITHIN }
}
fn gone(role: Role, name: &[u8]) -> PersonStep<Address> {
    PersonStep::Gone { find: Find::exactly_named(role, name), within: f::WITHIN }
}
fn follow(world: &mut Pages, client: ClientId, steps: Vec<PersonStep<Address>>) {
    world.person(client, steps);
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
}
fn owned_details() -> forge::Owned {
    forge::Owned {
        forgejo: b"17.0.0".as_slice().into(),
        runner: Some(b"13.2.0".as_slice().into()),
        password: b"/fake/forge/person_password".as_slice().into(),
    }
}
fn configured(owner: bool, under_box: bool, mode: forge::Mode) -> Pages {
    configured_with(
        owner,
        under_box,
        &[
            forge::Configured {
                admin_connect: false,
                bot: Box::new([]),
                owned: (mode == forge::Mode::Owned).then(owned_details),
                git: Box::new([]),
                web: None,
                read_only: false,
                number: OWNED,
                kind: forge::Kind::Forgejo,
                mode,
                asked: true,
            },
            forge::Configured {
                admin_connect: false,
                bot: Box::new([]),
                owned: None,
                git: Box::new([]),
                web: None,
                read_only: false,
                number: GITHUB,
                kind: forge::Kind::GitHub,
                mode: forge::Mode::Connected,
                asked: false,
            },
        ],
    )
}
fn configured_with(owner: bool, under_box: bool, rows: &[forge::Configured]) -> Pages {
    configured_accounts(owner, under_box, rows, true)
}
fn configured_accounts(owner: bool, under_box: bool, rows: &[forge::Configured], account: bool) -> Pages {
    let mut world = if owner { f::accounts_world(f::SEED) } else { f::world(f::SEED) };
    let front = world.front();
    let mut store = front.engine.take_store();
    if !account {
        // The charter keeps its model; the restored deployment account goes.
        let accounts = store
            .rows
            .iter()
            .filter(|(_, row)| matches!(row, engine::Record::Core(jig_domain_core::Record::Accounts(_))))
            .map(|(key, _)| key.clone())
            .collect();
        store.seed(Box::new([]), accounts);
    }
    // temper/docs/design/client/forge/deployment.md: kept records supply the fixture's forges.
    let forges = store
        .rows
        .iter()
        .filter(|(_, row)| matches!(row, engine::Record::Forge { .. }))
        .map(|(key, _)| key.clone())
        .collect();
    store.seed(Box::new([]), forges);
    let mut records = Vec::new();
    let mut last = 0;
    for row in rows {
        last = last.max(row.number);
        let record = forge::ForgeRecord {
            person: None,
            git_program: None,
            link_client: None,
            number: row.number,
            kind: row.kind,
            mode: row.mode,
            state: forge::ForgeState::Kept,
            place: forge::Place {
                api: forge::Address { host: f::FORGE_HOST.into(), port: 443, tls: None },
                git: row.git.clone(),
                web: row.web.clone(),
            },
            read_only: row.read_only,
            bot: forge::Bot { login: row.bot.clone(), name: Box::new([]), email: Box::new([]) },
            asked: row.asked,
            first: None,
        };
        records.push(engine::Record::Forge { row: Box::new(forge::Stored::Forge(record)) });
    }
    if last != 0 {
        records.push(engine::Record::Forge { row: Box::new(forge::Stored::ForgeNumber { last }) });
    }
    if !records.is_empty() {
        store.seed(records.into_boxed_slice(), Box::new([]));
    }
    let mut limits = front.engine.env.limits;
    let configs = std::array::from_fn(|_| {
        let mut config = walking::config(f::SEED);
        config.core.connectors = Box::new([temper_client_protocol_wire::FORGE]);
        config.forge.writers = rows
            .iter()
            .map(|row| {
                let mut writer = config.forge.writers[0];
                writer.forge = row.number;
                writer.author = BOT_ID;
                writer
            })
            .collect();
        config.forges = rows.to_vec().into_boxed_slice();
        config.under_box = under_box;
        if rows.iter().any(|row| row.admin_connect) {
            temper_client_world::front::first_run_projects(&mut config, &mut limits);
        }
        config
    });
    front.engine = Driver::configured(store, configs, &limits);
    front.engine.settle();
    world
}
fn world() -> Pages {
    configured(true, true, forge::Mode::Owned)
}
fn world_for(number: u16) -> Pages {
    match number {
        REMOTE => configured_with(
            true,
            true,
            &[
                forge::Configured {
                    admin_connect: false,
                    bot: Box::new([]),
                    owned: None,
                    git: Box::new([]),
                    web: None,
                    read_only: false,
                    number: GITHUB,
                    kind: forge::Kind::GitHub,
                    mode: forge::Mode::Connected,
                    asked: false,
                },
                forge::Configured {
                    admin_connect: false,
                    bot: Box::new([]),
                    owned: None,
                    git: Box::new([]),
                    web: None,
                    read_only: false,
                    number: REMOTE,
                    kind: forge::Kind::Forgejo,
                    mode: forge::Mode::Managed,
                    asked: false,
                },
            ],
        ),
        FAKE => configured_with(
            true,
            true,
            &[
                forge::Configured {
                    admin_connect: false,
                    bot: Box::new([]),
                    owned: None,
                    git: Box::new([]),
                    web: None,
                    read_only: false,
                    number: OWNED,
                    kind: forge::Kind::Forgejo,
                    mode: forge::Mode::Owned,
                    asked: true,
                },
                forge::Configured {
                    admin_connect: false,
                    bot: Box::new([]),
                    owned: None,
                    git: Box::new([]),
                    web: None,
                    read_only: false,
                    number: FAKE,
                    kind: forge::Kind::Forgejo,
                    mode: forge::Mode::Fake,
                    asked: false,
                },
            ],
        ),
        _ => world(),
    }
}
fn connection(world: &mut Pages, number: u16, state: forge::Connection) {
    world.front().engine.send(engine::Event::Forge(Box::new(forge::Event::Connection { forge: number, state })));
}
fn connected() -> forge::Connection {
    forge::Connection::Connected { id: BOT_ID, login: BOT.into() }
}
// Welcome hides Live. Establish the world's Online observation before entering it.
fn open(world: &mut Pages, address: Address) -> ClientId {
    let client = world.client(f::PARTY, Address::Chats { filter: ChatsFilter::All });
    follow(world, client, vec![see(Role::Heading { level: 1 }, b"Talk to an agent.")]);
    follow(world, client, vec![PersonStep::Go { address }]);
    client
}
fn rendered(nodes: &[skein_ui::Node]) -> String {
    nodes
        .iter()
        .flat_map(|node| {
            node.name
                .iter()
                .map(AsRef::as_ref)
                .chain(node.description.iter().map(AsRef::as_ref))
                .chain(node.text.as_slice().iter().map(|run| run.text.as_ref()))
        })
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        .collect::<Vec<_>>()
        .join("\n")
}
fn text(world: &Pages, client: ClientId) -> String {
    rendered(world.tree(client).nodes())
}
fn pending(world: &mut Pages) {
    let _ = world.run(Until::Time(world.now().saturating_add(PENDING_WINDOW)));
}
fn press_pending(world: &mut Pages, client: ClientId, button: &[u8]) {
    let button = node(world, client, Role::Button, button).id;
    world.act(client, button, Act::Press);
    pending(world);
}
fn node<'a>(world: &'a Pages, client: ClientId, role: Role, name: &[u8]) -> &'a skein_ui::Node {
    world
        .tree(client)
        .nodes()
        .iter()
        .find(|node| node.role == role && node.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("missing {role:?} {}: {}", String::from_utf8_lossy(name), text(world, client)))
}

const ADMIN_TOKEN: &[u8] = b"admin-token-placeholder-0123";
pub(super) fn admin_world(mode: forge::Mode) -> Pages {
    // The original deployment's durable store is cold-restored with the new
    // configuration, as after changing the configuration and restarting.
    let mut world = configured_accounts(
        true,
        false,
        &[
            forge::Configured {
                owned: None,
                admin_connect: mode == forge::Mode::Managed,
                bot: Box::new([]),
                git: Box::new([]),
                web: Some(b"https://git.example.org".as_slice().into()),
                read_only: false,
                number: OWNED,
                kind: forge::Kind::Forgejo,
                mode,
                asked: false,
            },
            forge::Configured {
                owned: None,
                admin_connect: false,
                bot: Box::new([]),
                git: Box::new([]),
                web: None,
                read_only: false,
                number: GITHUB,
                kind: forge::Kind::GitHub,
                mode: forge::Mode::Connected,
                asked: false,
            },
        ],
        false,
    );
    world.front().engine.forge =
        Some(temper_engine_domain_world::forge_stand::ForgeStand::with(&[(b"work", b"hello", 42)]));
    world
}
fn admin_input(world: &mut Pages, client: ClientId, field: &[u8], value: &[u8]) {
    let id = node(world, client, Role::TextField, field).id;
    world.act(client, id, Act::Input { value: value.into() });
    pending(world);
}
fn admin_private(world: &mut Pages, client: ClientId) {
    let tree = world.tree(client);
    for node in tree.nodes() {
        for value in [node.name.as_deref(), node.description.as_deref(), node.value.as_ref().map(|v| v.text.as_ref())]
            .into_iter()
            .flatten()
        {
            assert!(skein_lib::bytes::find(value, ADMIN_TOKEN).is_none());
        }
        for run in &node.text {
            assert!(skein_lib::bytes::find(&run.text, ADMIN_TOKEN).is_none());
        }
    }
    let engine = &world.front().engine;
    // Includes durable notes and all engine answers and output logs retained
    // by the fake driver; no real token, forge or process participates.
    for captured in [
        format!("{:?}", engine.store.rows),
        format!("{:?}", engine.transactions),
        format!("{:?}", engine.delivered),
        format!("{:?}", engine.immediate),
    ] {
        assert!(skein_lib::bytes::find(captured.as_bytes(), ADMIN_TOKEN).is_none());
    }
}
#[test]
fn elsewhere_welcome_after_restart_connects_retries_and_leaves_the_repository_unadopted() {
    let mut world = admin_world(forge::Mode::Managed);
    // Enter by address: the welcome draws no admin card (client/forge/deployment.md).
    let client = open(&mut world, Address::Welcome { step: Step::Forge { forge: Some(Choice::Forge(OWNED)) } });
    follow(&mut world, client, vec![see(Role::TextField, "The site admin’s token".as_bytes())]);
    admin_input(&mut world, client, b"Runner label", b"linux-arm");
    admin_input(&mut world, client, "The site admin’s token".as_bytes(), ADMIN_TOKEN);
    admin_private(&mut world, client);
    press_pending(&mut world, client, b"Connect as its admin");
    follow(&mut world, client, vec![see(Role::Heading { level: 2 }, b"Connecting forge 1 as its admin.")]);
    admin_private(&mut world, client);
    let (_, request) = *world.front().admin_connects.last().expect("admin Connect sent");
    world.front().engine.send(engine::Event::Forge(Box::new(forge::Event::ConnectEnded {
        forge: OWNED,
        request,
        connected: false,
        why: Some(b"NotAdmin".as_slice().into()),
        stop: Some(forge::AdminStop::NotAdmin),
    })));
    follow(
        &mut world,
        client,
        vec![see(Role::TextField, "The site admin’s token".as_bytes()), see(Role::Button, b"Connect as its admin")],
    );
    assert!(text(&world, client).contains("temper kept nothing of the token."));
    assert_eq!(
        node(&world, client, Role::TextField, b"Runner label").value.as_ref().expect("field value").text.as_ref(),
        b"linux-arm"
    );
    assert_eq!(
        node(&world, client, Role::TextField, "The site admin’s token".as_bytes())
            .value
            .as_ref()
            .expect("field value")
            .text
            .as_ref(),
        b""
    );
    admin_private(&mut world, client);
    admin_input(&mut world, client, "The site admin’s token".as_bytes(), ADMIN_TOKEN);
    press_pending(&mut world, client, b"Connect as its admin");
    follow(&mut world, client, vec![see(Role::Heading { level: 2 }, b"Connecting forge 1 as its admin.")]);
    let (_, request) = *world.front().admin_connects.last().expect("admin Connect sent");
    assert_eq!(world.front().admin_connects.len(), 2);
    world.front().engine.send(engine::Event::Forge(Box::new(forge::Event::FirstMade { forge: OWNED, id: 42 })));
    connection(&mut world, OWNED, connected());
    world.front().engine.send(engine::Event::Forge(Box::new(forge::Event::ConnectEnded {
        forge: OWNED,
        request,
        connected: true,
        why: None,
        stop: None,
    })));
    // Connection advances welcome to Model (client/pages/README.md); the durable
    // runner label belongs to this forge's Ready (client/forge/deployment.md).
    follow(
        &mut world,
        client,
        vec![
            see(Role::Heading { level: 1 }, b"Connect a model"),
            PersonStep::Go { address: at(OWNED) },
            see(Role::Description, "qa-bot · user 1".as_bytes()),
            see(
                Role::Paragraph,
                "Made work/hello. Its CI runs on your forge’s runners labelled linux-arm; with none, a change’s checks wait.".as_bytes(),
            ),
            PersonStep::Go { address: Address::Welcome { step: Step::Ready } },
            see(Role::Heading { level: 1 }, b"Almost ready"),
            see(Role::TextField, b"Your first project"),
            see(Role::Button, b"Create your project"),
        ],
    );
    admin_private(&mut world, client);
    assert!(node(&world, client, Role::Button, b"Create your project").states.as_slice().contains(&State::Disabled));
    admin_private(&mut world, client);
    assert!(!world.front().engine_adopted(OWNED, 42));
}

#[test]
fn forges_list_kept_unstarted_rows_and_omit_fakes() {
    let mut world = world_for(FAKE);
    connection(&mut world, OWNED, forge::Connection::NotSetUp);
    connection(&mut world, FAKE, connected());
    let client = open(&mut world, Address::Forges);
    follow(
        &mut world,
        client,
        vec![
            see(Role::Link, b"+ Connect a forge"),
            see(Role::Disclosure, b"Forgejo on this machine"),
            gone(Role::Disclosure, b"GitHub"),
            gone(Role::Disclosure, b"Playground forge"),
        ],
    );
}

#[test]
#[ignore = "needs: forges row wire fields carrying unreadable/mismatched record reasons; today's Connection::NotConnected has no reason"]
fn unreadable_not_connected_row_is_listed_and_sets_red_dot() {
    let mut world = world();
    connection(&mut world, OWNED, forge::Connection::NotConnected);
    let client = open(&mut world, Address::Forges);
    follow(
        &mut world,
        client,
        vec![see(Role::Disclosure, b"Forgejo on this machine"), see(Role::Text, b"a forge needs you")],
    );
}
