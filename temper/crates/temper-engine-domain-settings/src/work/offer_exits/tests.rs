use super::*;
use skein_lib::{Env, Queue, Time, Wall};
use temper_engine_step_kit::{start, temper_dir};

const PROJECT: u32 = 1;
const GOAL: &[u8] = b"goal";
const SHIP: &[u8] = b"ship";
const SHIP_BUDGET: u64 = 105;
const FILES: &[(&[u8], &[u8])] = &[
    (b".temper/ways.toml", b"offer = ['goal', 'ship']\n"),
    (b".temper/charters/careful.md", b"+++
settings = 'careful'
+++
Build the goal.
"),
    (
        b".temper/ways/goal.toml",
        b"headline = 'Build on the edit'\nstart = 'goal'\ntakes = ['diff', 'words']\n[tasks.goal]\nexecutor = { agent = 'careful' }\n",
    ),
    (
        b".temper/ways/ship.toml",
        b"headline = 'Ship it'\nstart = 'ship'\ntakes = ['diff']\n[tasks.ship]\nexecutor = 'change'\nproducer = 'handed'\ninto = 'base'\nbudget = 1.05\ngates = []\nlanding = { ci = false, up_to_date = false }\n",
    ),
];

fn project_with_a_landing_exit() -> forge::Domain {
    let env = Env { limits: start::limits().forge, now: Time::ZERO, wall: Wall::EPOCH };
    let config = forge::Config { namespace: b"offers".as_slice().into(), writers: Box::default(), push: None };
    let mut domain = forge::Domain::new(&env.limits, 7, config, &[], &start::configured_forges(), false).unwrap();
    domain.give_deployment_charters(forge::DeploymentCharters {
        offered: Box::new([forge::CharterRoom {
            name: b"careful".as_slice().into(),
            bytes: Some(4096),
            parts: 8,
            wakes: forge::WakeRoom::UNBOUNDED,
        }]),
        limit: 32,
        reviewer: None,
    });
    domain.restore_begin(env.wall);
    temper_dir::restore_home(&mut domain, &env, temper_dir::repository(PROJECT, true, 1, b"home"), Some(FILES));
    forge::step(
        &mut domain,
        &env,
        forge::Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic },
        &mut Queue::uncapped(),
    );
    domain
}

#[test]
fn only_the_delegate_past_the_base_pins_the_projects_landing_exit() {
    let forge = project_with_a_landing_exit();
    let in_force = forge.temper_in_force(PROJECT);
    let forge::InForce::Revision(revision) = in_force else {
        panic!("the project's method must be in force: {in_force:?}")
    };
    let mut defaults = jig_test_profile::config(1).core.defaults;
    defaults.charters[0].name = Some(b"careful".as_slice().into());
    let mut settings = WorkSettings::new(&defaults);
    let [chat, goal] = defaults.templates.as_ref() else { panic!("the fixture has chat and goal templates") };
    let milestone = jig_domain_core_vocabulary::Template { number: 8, ..goal.clone() };
    settings.templates = Box::new([chat.clone(), goal.clone(), milestone]);
    settings.accepted = true;
    settings.keep(crate::project_charters::read(&forge, revision, true).unwrap().expect("project charters"));
    let resolution = OfferResolution {
        forge: &forge,
        settings: &settings,
        roster: None,
        project: PROJECT,
        person: 1,
        connector: 1,
        text_bytes: 16_384,
        budgets: Budgets::Off,
    };
    for (name, at_base, preliminary) in [(GOAL, true, None), (GOAL, false, Some(SHIP)), (SHIP, false, None)] {
        let catalog = resolution.catalog().expect("the project's own ways");
        let way = select_exit(&catalog, name).expect("an offered exit");
        let exit = resolution.capture(catalog.origin(), way, Box::default(), at_base, false).unwrap();
        match (preliminary, exit.offer.landing.as_ref()) {
            (Some(way), Some(landing)) => {
                assert_eq!(landing.way.as_ref(), way);
                assert_eq!(landing.spend, Some(SHIP_BUDGET));
                let recipe = method::read_change(&landing.recipe).expect("the pinned landing recipe");
                assert!(!recipe.landing.ci && !recipe.landing.up_to_date && recipe.gates.is_empty());
            }
            (None, None) => {}
            (None, Some(_)) | (Some(_), None) => panic!("wrong preliminary landing for {name:?}, at_base: {at_base}"),
        }
        match exit.start {
            CapturedStart::Landing(_) => {
                assert_eq!(name, SHIP);
                assert_eq!(exit.offer.spend, Some(SHIP_BUDGET));
            }
            CapturedStart::Delegate(_) => {
                assert_eq!(name, GOAL);
                assert!(exit.offer.recipe_digest.is_some(), "the delegate's own recipes are pinned too");
            }
        }
    }
}
