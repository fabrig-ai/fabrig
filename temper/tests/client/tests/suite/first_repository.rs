//! First-repository promises exercised through the person and ctl on the real engine.
//! The kept owned forge follows temper/docs/design/protocol/forge/engine.md, 1.
use jig_client_kit::harness::{ClientId, Until, World};
use skein_fake_person::{Find, Step};
use skein_lib::Token;
use temper_client_domain::{Address, Choice};
use temper_client_world::{app::Temper, fixtures, front::Joint};
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge;
use temper_engine_domain_world::{direct::Driver, store::Store, walking};

type ClientWorld = World<Temper, Joint>;
const FORGE: u16 = 1;
const REPOSITORY: u32 = 7;

fn configured(under_box: bool) -> ClientWorld {
    let mut world = fixtures::world(fixtures::SEED);
    world.randomness(0, 0, 0);
    let mut limits = world.front().engine.env.limits;
    let [bootstrap, config] = std::array::from_fn(|_| {
        let mut config = walking::config(fixtures::SEED);
        config.forges = Box::new([]);
        config.under_box = under_box;
        config.core.connectors = Box::new([temper_client_protocol_wire::FORGE]);
        temper_client_world::front::first_run_projects(&mut config, &mut limits);
        config
    });
    let mut store = temper_engine_domain_world::fixtures::restored_over(Store::new(), bootstrap, &limits);
    store.seed(
        Box::new([
            engine::Record::Forge {
                row: Box::new(forge::Stored::Forge(forge::ForgeRecord {
                    person: None,
                    git_program: None,
                    link_client: None,
                    number: FORGE,
                    kind: forge::Kind::Forgejo,
                    mode: forge::Mode::Owned,
                    state: forge::ForgeState::Kept,
                    place: forge::Place {
                        api: forge::Address { host: fixtures::FORGE_HOST.into(), port: 443, tls: None },
                        git: Box::new([]),
                        web: None,
                    },
                    read_only: false,
                    bot: forge::Bot { login: Box::new([]), name: Box::new([]), email: Box::new([]) },
                    asked: true,
                    first: None,
                })),
            },
            engine::Record::Forge { row: Box::new(forge::Stored::ForgeNumber { last: FORGE }) },
        ]),
        Box::new([]),
    );
    let mut driver = Driver::cold(store, config, &limits);
    driver.forge = Some(temper_engine_domain_world::forge_stand::ForgeStand::with(fixtures::REPOSITORIES));
    driver.hello(Token::new(7));
    driver.settle();
    world.front().engine = driver;
    connection(&mut world, forge::Connection::NotSetUp);
    world
}
fn connection(world: &mut ClientWorld, state: forge::Connection) {
    send(world, forge::Event::Connection { forge: FORGE, state });
}
fn send(world: &mut ClientWorld, event: forge::Event) {
    world.front().engine.send(engine::Event::Forge(Box::new(event)));
}
fn flow() -> Address {
    Address::ConnectForge { forge: Some(Choice::Forge(FORGE)) }
}
fn script(world: &mut ClientWorld, person: ClientId, steps: Vec<Step<Address>>) {
    world.person(person, steps);
    let outcome = world.run(Until::Steps(256));
    assert_eq!(outcome.verdict, skein_world::domain::Verdict::Passed, "{outcome:?}");
}
fn wait_for_setup(world: &mut ClientWorld) {
    for _ in 0..256 {
        if !world.front().set_ups().is_empty() {
            return;
        }
        let _ = world.run(Until::Steps(2));
    }
    panic!("the form did not send SetUp");
}
fn made(world: &mut ClientWorld) {
    let (forge, request) = *world.front().set_ups().last().expect("admitted setup");
    send(world, forge::Event::SetUpAnswered { forge, request, answer: forge::SetUpAnswer::SettingUp });
    send(world, forge::Event::FirstMade { forge, id: u64::from(REPOSITORY) });
}
fn connected(world: &mut ClientWorld) {
    connection(world, forge::Connection::Connected { id: 1, login: b"temper".as_slice().into() });
}

#[test]
fn a_second_tab_that_never_asked_does_not_adopt_the_made_repository() {
    // client/forge/deployment.md: the observer adopts nothing; ctl completes its own call.
    let mut world = configured(true);
    let agent = fixtures::agent(&mut world);
    let person = world.client(fixtures::PARTY, flow());
    let number =
        fixtures::give(&mut world, agent, &[b"forge", b"setup", b"1", b"--org", b"acme", b"--repository", b"shop"]);
    wait_for_setup(&mut world);
    made(&mut world);
    connected(&mut world);
    let answer = fixtures::answered(&mut world, agent, number);
    assert_eq!(answer.status, 0, "{answer:?}");
    script(
        &mut world,
        person,
        vec![Step::See { find: Find::text(b"Connected Forgejo on this machine."), within: fixtures::WITHIN }],
    );
    assert_eq!(
        world.front().applications_admitted(),
        2,
        "one SetUp and ctl's one Adopt; the observer tab must not adopt"
    );
}
