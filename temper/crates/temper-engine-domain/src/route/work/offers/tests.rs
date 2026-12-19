//! A stored offer's exit, read again against the project's catalogue when it is accepted.
use super::super::{ExitCheck, check_exit};
use crate::tests::resume_fixture;
use alloc::boxed::Box;
use skein_lib::{List, Wall};
use temper_engine_domain_forge as forge;
use temper_engine_step_kit::temper_dir::{repository, restore_home};

const PROJECT: u32 = 1;
const PERSON: u64 = 1;
const LAND: &[u8] = b".temper/ways/land.toml";
const CHANGE: &[u8] = b".temper/ways/change.toml";
const LANDING: &[u8] = b"headline = 'Land it'\nline = 'Hand in a change.'\nstart = 'land'\ntakes = ['diff']\n[tasks.land]\nexecutor = 'change'\nproducer = 'handed'\ninto = 'base'\n";

/// The offer the chat kept under this way, as a hand-over that carries its recipe.
fn handover(way: &[u8]) -> forge::CopyOffer {
    forge::CopyOffer {
        wake: false,
        landing: None,
        kept_at: Wall::EPOCH,
        goals: Box::default(),
        documents: None,
        number: 3,
        commit: [2; 32],
        base: [1; 32],
        finish: forge::FinishHook::Other,
        title: b"Handover patch".as_slice().into(),
        body: b"Checked changes".as_slice().into(),
        repairs: None,
        state: forge::CopyOfferState::Standing,
        way: Some(way.into()),
        revision: 1,
        recipe: b"a recipe".as_slice().into(),
        spend: None,
        prompt: Box::new([]),
        hook: None,
        recipe_digest: Some([7; 32]),
    }
}

/// The creation templates the deployment holds for chats, goals and milestones.
fn template(number: u32) -> jig_domain_core::Template {
    jig_domain_core::Template {
        cadence: None,
        name: None,
        number,
        shown: b"template".as_slice().into(),
        executor: jig_domain_people::TemplateExecutor::Charter(1),
        contract: jig_domain_tasks::Contract::Report { words: 32 },
        shallower: 0,
        budget: jig_domain_people::TemplateBudget::AsAllowed { cap: None },
        deadline: jig_domain_people::TemplateDeadline::None,
        tracked: Some(1),
        flags: jig_domain_tasks::Flags::PLAIN,
        label: 0,
        grace: None,
        llm: None,
        resources: Box::new([]),
    }
}

/// A root whose project has these `.temper/` files in force at its home, or none: the stock catalogue.
fn root(files: Files<'_>) -> (crate::Domain, skein_lib::Env<crate::Limits>) {
    let mut limits = resume_fixture::limits();
    limits.forge.repositories = 4;
    limits.forge.client.repositories = 4;
    limits.tasks.spec_bytes = 1024;
    limits.tasks.charters = 8;
    let (mut domain, env) = resume_fixture::root_with_config_and_limits(resume_fixture::config(7), &limits);
    if files.is_some() {
        domain.forge.restore_begin(env.wall);
        restore_home(&mut domain.forge, &env.with(env.limits.forge), repository(PROJECT, true, 1, b"home"), files);
        forge::step(
            &mut domain.forge,
            &env.with(env.limits.forge),
            forge::Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic },
            &mut skein_lib::Queue::uncapped(),
        );
    }
    (domain, env)
}

/// What the deployment offers to work: the three creation templates and the charters the stock ways name.
fn deployment_settings(domain: &mut crate::Domain) {
    const NAMES: [&[u8]; 4] = [b"implementer", b"reviewer", b"chat", b"goal"];
    let mut facts = crate::tests::settings_facts(domain);
    facts.current.templates = Box::new([template(1), template(2), template(8)]);
    let base = facts.current.charters.first().expect("the fixture's charter").made.clone();
    let mut charters = List::with_capacity(4);
    let mut offered = List::with_capacity(4);
    for (number, name) in (1..).zip(NAMES) {
        let made = jig_domain_contract::settings::Charter { name: Some(name.into()), number, ..base.clone() };
        let facts = jig_domain_contract::settings::CharterFacts {
            made: made.clone(),
            offered: Some(Box::new(made)),
            overlay: None,
        };
        charters.push(facts).expect("room for the four charters");
        let room =
            forge::CharterRoom { name: name.into(), bytes: Some(100), parts: 0, wakes: forge::WakeRoom::UNBOUNDED };
        offered.push(room).expect("room for the four charters");
    }
    facts.current.charters = charters.into_boxed();
    domain.work_settings.revision(&facts);
    domain.forge.give_deployment_charters(forge::DeploymentCharters {
        reviewer: None,
        offered: offered.into_boxed(),
        limit: 4,
    });
}

fn check(files: Files<'_>, offer: &forge::CopyOffer) -> ExitCheck {
    let (mut domain, env) = root(files);
    deployment_settings(&mut domain);
    let mut decision = crate::Decision::decide(&mut domain.journal, &env.limits.journal);
    let checked = check_exit(&mut domain, &env, &mut decision, PROJECT, PERSON, offer);
    crate::tests::accept_test_decision(&mut domain, &env.limits.journal, decision, false);
    checked
}

fn names(exits: &[&[u8]]) -> Box<[Box<[u8]>]> {
    let mut list = List::with_capacity(4);
    for exit in exits {
        list.push(Box::from(*exit)).expect("room for the exits");
    }
    list.into_boxed()
}

type Files<'a> = Option<&'a [(&'a [u8], &'a [u8])]>;

/// A project's ways, the exits it names and the exit that offers the work again, if any.
struct Row<'a> {
    files: Files<'a>,
    exits: &'a [&'a [u8]],
    again: Option<&'a [u8]>,
}

#[test]
fn a_stored_hand_it_over_offer_is_no_longer_an_exit_and_is_offered_again_only_as_a_delegate_change() {
    let old = handover(b"hand-it-over");
    let rows = [
        // The stock catalogue's `change` is a delegate exit.
        Row { files: None, exits: &[b"land", b"change", b"goal", b"milestone"], again: Some(b"change") },
        // A project offering only `land`, or a `change` that lands code, leaves no delegate change to take its place.
        Row {
            files: Some(&[(b".temper/ways.toml", b"offer = ['land']"), (LAND, LANDING)]),
            exits: &[b"land"],
            again: None,
        },
        Row {
            files: Some(&[(b".temper/ways.toml", b"offer = ['change']"), (CHANGE, LANDING)]),
            exits: &[b"change"],
            again: None,
        },
    ];
    for Row { files, exits, again } in rows {
        let ExitCheck::Stale(stale) = check(files, &old) else { panic!("{files:?}: the old name is not an exit") };
        let reason =
            forge::LandRefusal::WayNotExit { way: b"hand-it-over".as_slice().into(), exits: names(exits), again: None };
        assert_eq!(stale.reason, reason, "{files:?}");
        let mut replacement = None;
        if let Some(exit) = &stale.replacement {
            replacement = Some((exit.way.as_ref(), exit.recipe_digest.is_some()));
        }
        let mut expected = None;
        if let Some(way) = again {
            expected = Some((way, true));
        }
        assert_eq!(replacement, expected, "{files:?}");
    }
}
