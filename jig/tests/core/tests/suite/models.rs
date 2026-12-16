//! The current catalogue and revision-held resolutions (domain/engine/settings-catalogue.md, 1).
use crate::settings_support::*;
use jig_core_world::{
    client_peer::ClientPeer,
    fixtures, peers,
    world::{Boot, Setup, World},
};
use jig_domain_core::engine::Peer;
use jig_domain_core::engine::application;
use jig_domain_core::test_access;
use jig_domain_core::{self as core, settings as s};
use jig_domain_link::Hello;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_test_domain as root;
use jig_test_domain::test_support as domain_test;
use skein_lib::{Duration, Queue, ReplyTo, Token};

pub(super) mod effort_replay;

fn configured(count: u32) -> (root::Config, root::Limits) {
    let (mut config, mut limits) = configuration();
    limits.engine.settings.alternatives = 7;
    config.core.defaults.charters[0].rest = true;
    let first = config.core.settings.models[0].clone();
    config.core.defaults.models = (1..=count)
        .map(|number| {
            let mut model = first.clone();
            if number != 1 {
                model.name = format!("stock-{number}").into_bytes().into_boxed_slice();
            }
            s::CatalogueModel {
                first_read: None,
                number,
                model,
                shown: None,
                description: None,
                picker: true,
                withdrawn: false,
                source: s::ModelSource::Stock,
                estimated: false,
            }
        })
        .collect();
    config.core.settings.models = config.core.defaults.models.iter().map(|entry| entry.model.clone()).collect();
    peers::journal(&mut limits);
    (config, limits)
}
fn start_with(config: root::Config, limits: &root::Limits) -> (World, u64) {
    start_seeded(config, limits, SEED)
}

fn start_seeded(config: root::Config, limits: &root::Limits, seed: u64) -> (World, u64) {
    let mut world =
        World::new(Setup { seed, configuration: Some(config), limits: *limits, boot: Boot::Empty, ..Setup::default() });
    assert!(world.domain.ready(), "catalogue start refused: {:?}", world.domain.start_failure());
    world.client_peer = Some(ClientPeer::default());
    let signed = sign_in(&mut world);
    world.send(root::Event::Engine(jig_domain_core::Event::Application(application::In::Period {
        project: 1,
        period: 1,
        budget: 100,
        next: None,
    })));
    (world, signed)
}
fn setup(count: u32) -> (World, u64) {
    let (config, limits) = configured(count);
    start_with(config, &limits)
}
fn entry(world: &World, number: u32) -> s::CatalogueModel {
    let Some(s::Value::Model(value)) = world.domain.settings().value(s::Setting::Model(number)) else {
        panic!("catalogue row")
    };
    value.as_ref().clone()
}
fn added(world: &World, number: u32) -> s::CatalogueModel {
    let mut value = entry(world, 1);
    value.number = number;
    value.model.name = b"person-model".as_slice().into();
    value.source = s::ModelSource::Person;
    value
}
fn set(value: s::CatalogueModel) -> s::Item {
    s::Item { setting: s::Setting::Model(value.number), edit: s::Edit::Set(s::Value::Model(Box::new(value))) }
}
fn apply(world: &mut World, signed: u64, item: s::Item) {
    let before = world.domain.settings().newest();
    changed(
        &change(world, signed, u8::try_from(before + 20).expect("story key"), before, Box::new([item])),
        before + 1,
    );
}
fn make(world: &mut World, signed: u64, model: Option<u8>) -> u64 {
    let llm = model.map(|model| people::LlmChoice {
        later: None,
        account: None,
        main: Some(people::ModelEffort { model, effort: None, speed: None }),
        subagents: Some(Box::new([])),
    });
    make_choice(world, signed, 90, llm)
}

fn make_choice(world: &mut World, signed: u64, key: u8, llm: Option<people::LlmChoice>) -> u64 {
    let mut member = jig_test_profile::fixtures::people_member(b"catalogue task", 20);
    member.llm = llm;
    let reply = ask(
        world,
        signed,
        key,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(Box::new([member])) },
        ),
    );
    let people::Reply::Outcome(people::Outcome::Created { first, .. }) = reply else { panic!("created: {reply:?}") };
    first
}
pub(super) fn host(world: &mut World) {
    host_models(world, false);
}

fn host_models(world: &mut World, models: bool) {
    world.send(root::Event::Engine(jig_domain_core::Event::Host(
        jig_domain_core::engine::host::Channel(Token::new(7)),
        jig_domain_core::engine::host::In::Hello {
            worker: 0,
            hello: Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models,
                jobs: Box::default(),
                bounds: jig_test_profile::fixtures::bounds(),
                stop_bound: Duration::from_millis(1),
                slots: 1,
                workstreams: Box::new([]),
                hosting: Box::new([]),
            },
        },
    )));
}
fn versions(world: &World) -> usize {
    world
        .store
        .rows
        .keys()
        .filter(|key| matches!(key, root::Key::Core(core::Key::Core(core::CoreKey::Settings(s::Key::Charter { .. })))))
        .count()
}

const FIVE_MODELS: u32 = 5;
const LAST_UNNAMED: u32 = 5;

fn with_two_named(count: u32) -> (root::Config, root::Limits) {
    let (mut config, limits) = configured(count);
    config.core.defaults.charters[0].policy.alternatives = Box::new([config.core.defaults.models[1].model.clone()]);
    (config, limits)
}

fn model_choice(main: u8, subagents: &[u8]) -> people::LlmChoice {
    let plain = |model| people::ModelEffort { model, effort: None, speed: None };
    people::LlmChoice {
        later: None,
        account: None,
        main: Some(plain(main)),
        subagents: Some(subagents.iter().copied().map(plain).collect()),
    }
}

fn beyond(world: &World, task: u64) -> Vec<(u32, Box<[u8]>, bool)> {
    test_access::beyond(world.domain.core(), task)
        .into_boxed()
        .into_iter()
        .map(|(number, model, withdrawn)| (number, model.name, withdrawn))
        .collect()
}

const MODEL_CALL: &[u8] = b"model-call";
const MODEL_WORKER: Token = Token::new(7);
const BEYOND_NAME: &[u8] = b"stock-3";

pub(super) fn model_read(world: &mut World, name: &[u8]) {
    world.send(root::Event::Link {
        channel: MODEL_WORKER,
        link: root::link::Event::Model {
            run: Token::new(world.task()),
            attempt: Token::new(world.attempt()),
            call: MODEL_CALL.into(),
            model: name.into(),
        },
    });
}

pub(super) fn offered_run() -> World {
    let (config, mut limits) = with_two_named(3);
    limits.engine.fleet.calls = 1;
    let (mut world, signed) = start_with(config, &limits);
    host_models(&mut world, true);
    make(&mut world, signed, None);
    world
}

fn assert_model_refusal(world: &World, words: &[u8]) {
    assert_eq!(
        world.model_answers.last(),
        Some(&(
            MODEL_WORKER,
            jig_domain_link::LinkDown::ModelGiven {
                run: Token::new(world.task()),
                attempt: Token::new(world.attempt()),
                call: MODEL_CALL.into(),
                answer: jig_domain_link::ModelAnswer::Refused(words.into()),
            }
        ))
    );
    assert_eq!(world.given_models, []);
}

#[test]
fn a_model_read_gives_the_attempts_model_and_grant_source() {
    use jig_domain_core::engine::host::GivenModel;

    const SOURCE: u32 = 1; // The fixture lends source 1 of account 0.
    let (mut config, limits) = with_two_named(3);
    let model = &mut config.core.defaults.models[2].model;
    model.efforts = Box::new([b"low".as_slice().into(), b"high".as_slice().into()]);
    model.speeds = Box::new([catalogue_fast(model)]);
    config.core.settings.models[2] = model.clone();
    let mut choice = model_choice(0, &[1, 2]);
    choice.subagents.as_mut().unwrap()[1].effort = Some(1);
    choice.subagents.as_mut().unwrap()[1].speed = Some(skein_lib::Name::from_checked(b"fast").expect("fixture speed"));
    let (mut world, signed) = start_with(config, &limits);
    host_models(&mut world, true);
    make_choice(&mut world, signed, 90, Some(choice));
    let assigned = world.assigned.as_ref().expect("model-bearing assignment");
    assert_eq!(assigned.run.sources[2], Some(SOURCE));
    assert!(assigned.grants.iter().any(|grant| grant.account == SOURCE));
    let model = assigned.run.policy.alternatives[1].clone();
    assert_eq!(model.name.as_ref(), BEYOND_NAME);
    assert_eq!(model.effort.as_deref(), Some(b"high".as_slice()));
    assert_eq!(model.speed.as_deref(), Some(b"fast".as_slice()));
    let mut repriced = entry(&world, 3);
    repriced.model.output_price = model.output_price + 1;
    repriced.model.speeds[0].output_price = repriced.model.output_price;
    apply(&mut world, signed, set(repriced));
    model_read(&mut world, BEYOND_NAME);
    assert_eq!(
        world.given_models,
        [(
            MODEL_WORKER,
            GivenModel {
                run: Token::new(world.task()),
                attempt: Token::new(world.attempt()),
                call: MODEL_CALL.into(),
                model,
                account: SOURCE,
            }
        )]
    );
    assert_eq!(world.model_answers, []);
    fixtures::finish_chat(&mut world, 0, b"Done");
}

#[test]
fn a_model_read_refuses_unknown_and_carried_names() {
    let mut world = offered_run();
    for (name, words) in [
        (b"not-offered".as_slice(), b"model not-offered is not one this run may give a sub-agent".as_slice()),
        (b"stock-2".as_slice(), b"model stock-2 is not one this run may give a sub-agent".as_slice()),
    ] {
        model_read(&mut world, name);
        assert_model_refusal(&world, words);
    }
    assert_eq!(world.model_answers.len(), 2);
    fixtures::finish_chat(&mut world, 0, b"Done");
}

#[test]
fn a_model_read_refuses_a_withdrawn_model() {
    let (config, limits) = with_two_named(3);
    let (mut world, signed) = start_with(config, &limits);
    host_models(&mut world, true);
    make(&mut world, signed, None);
    apply(&mut world, signed, s::Item { setting: s::Setting::Model(3), edit: s::Edit::Removed });
    model_read(&mut world, BEYOND_NAME);
    assert_model_refusal(&world, b"model stock-3 is no longer offered");
    fixtures::finish_chat(&mut world, 0, b"Done");
}

#[test]
fn a_model_read_refuses_a_model_without_a_grant() {
    let (mut config, limits) = with_two_named(3);
    // This provider serves calls without credentials. A start needs no grant
    // for it; a model read must not invent an account for the provider.
    config.core.settings.llm_providers.providers[0].offers.key = false;
    config.core.defaults.providers[0].provider.keys = false;
    let (mut world, signed) = start_with(config, &limits);
    host_models(&mut world, true);
    make(&mut world, signed, None);
    assert_eq!(world.assigned.as_ref().expect("credentialless assignment").grants.as_ref(), &[]);
    model_read(&mut world, BEYOND_NAME);
    assert_model_refusal(&world, b"model stock-3 has no account this run may use");
    fixtures::finish_chat(&mut world, 0, b"Done");
}

#[test]
fn beyond_lists_only_unnamed_subagent_choices_in_number_order() {
    let (config, limits) = with_two_named(FIVE_MODELS);
    let (mut world, signed) = start_with(config, &limits);
    let third = (3, b"stock-3".as_slice(), false);
    let fourth = (4, b"stock-4".as_slice(), false);
    let fifth = (5, b"stock-5".as_slice(), false);
    for (key, choice, expected) in [
        (90, None, &[third, fourth, fifth][..]),
        (91, Some(model_choice(0, &[1, 4])), &[fifth][..]),
        (92, Some(model_choice(0, &[4, 1, 2])), &[third, fifth][..]),
        (93, Some(model_choice(2, &[0, 2, 3])), &[fourth][..]),
    ] {
        let task = make_choice(&mut world, signed, key, choice);
        let actual = beyond(&world, task);
        let rows: Vec<_> = actual.iter().map(|(n, name, withdrawn)| (*n, name.as_ref(), *withdrawn)).collect();
        assert_eq!(rows, expected);
    }
}

#[test]
fn beyond_uses_the_current_overlay_for_its_named_part() {
    let (config, limits) = with_two_named(FIVE_MODELS);
    let (mut world, signed) = start_with(config, &limits);
    let task = make(&mut world, signed, None);
    let third = entry(&world, 3).model;
    let overlay = s::Overlay { alternatives: Some(Box::new([third])), ..s::Overlay::empty() };
    apply(
        &mut world,
        signed,
        s::Item { setting: s::Setting::Charter(1), edit: s::Edit::Set(s::Value::Overlay(Box::new(overlay))) },
    );
    assert_eq!(
        beyond(&world, task),
        vec![
            (2, Box::from(b"stock-2".as_slice()), false),
            (4, Box::from(b"stock-4".as_slice()), false),
            (5, Box::from(b"stock-5".as_slice()), false),
        ]
    );
}

#[test]
fn beyond_lists_nothing_when_the_charter_has_no_rest() {
    let (config, limits) = with_two_named(FIVE_MODELS);
    let (mut world, signed) = start_with(config, &limits);
    let task = make(&mut world, signed, None);
    let overlay = s::Overlay { rest: Some(false), ..s::Overlay::empty() };
    apply(
        &mut world,
        signed,
        s::Item { setting: s::Setting::Charter(1), edit: s::Edit::Set(s::Value::Overlay(Box::new(overlay))) },
    );
    assert_eq!(beyond(&world, task), []);
}

#[test]
fn beyond_marks_a_models_withdrawal_after_the_runs_revision() {
    let (config, limits) = with_two_named(FIVE_MODELS);
    let (mut world, signed) = start_with(config, &limits);
    host_models(&mut world, true);
    let task = make_choice(&mut world, signed, 90, Some(model_choice(0, &[1, 4])));
    apply(&mut world, signed, s::Item { setting: s::Setting::Model(LAST_UNNAMED), edit: s::Edit::Removed });
    assert_eq!(beyond(&world, task), vec![(LAST_UNNAMED, Box::from(b"stock-5".as_slice()), true)]);
    fixtures::finish_chat(&mut world, 0, b"Done");
}

const MODELS_REPLY: Token = Token::new(800);
const MODELS_COMPLETION: u32 = 20;
const ALL_MODEL_LINES: u32 = 1024;
// Fixture models share the scripted prices and no effort or speed declarations.
const MODEL_LINE: &[u8] = b"`stock-3`: per 1,000 tokens: input 1, cached 1, output 1\n";
const MODEL_CURSOR: &[u8] = b"next: 4";

fn reading_run() -> (World, u64) {
    let (config, limits) = with_two_named(FIVE_MODELS);
    let (mut world, signed) = start_with(config, &limits);
    host_models(&mut world, true);
    make(&mut world, signed, None);
    (world, signed)
}

fn read_models(world: &mut World, from: u32, room: u32, cap: u32) -> core::reads::model_read::Page {
    use core::engine::host::{Assemble, Hosting};
    use core::reads::{Answer, Read, Reader, RunReadKind, Standing};
    let key = world.call_key(MODELS_COMPLETION);
    let input = core::Event::Hosting(Hosting::Read {
        reader: Reader::Run { to: ReplyTo::new(MODELS_REPLY), key, standing: Standing::Itself },
        read: Read::Models { from, room },
    });
    let env = world.env();
    let limits = core::Limits { call_answer_bytes: cap, ..env.limits.engine };
    let mut out = Queue::uncapped();
    core::engine::step(world.domain.engine_mut(), &env.with(limits), input, &mut out);
    let Some(core::Request::Now(Peer::Hosting(Assemble::Read {
        to,
        key: answered,
        kind: RunReadKind::Models,
        answer,
        ..
    }))) = out.pop()
    else {
        panic!("immediate models page: {out:?}");
    };
    assert_eq!((to.into_token(), answered), (MODELS_REPLY, key));
    assert!(out.is_empty(), "the read makes no write or load");
    let Answer::Models(page) = *answer else { panic!("models page: {answer:?}") };
    *page
}

fn numbers(page: &core::reads::model_read::Page) -> Vec<u32> {
    page.rows.iter().map(|row| row.number).collect()
}

#[test]
fn a_run_reads_its_three_unnamed_models_in_order() {
    let (mut world, _) = reading_run();
    let page = read_models(&mut world, 0, ALL_MODEL_LINES, ALL_MODEL_LINES);
    let rows: Vec<_> = page.rows.iter().map(|row| (row.number, row.model.name.as_ref())).collect();
    assert_eq!(
        (rows.as_slice(), page.next),
        (&[(3, b"stock-3".as_slice()), (4, b"stock-4"), (5, b"stock-5")][..], None)
    );
    fixtures::finish_chat(&mut world, 0, b"Done");
}

#[test]
fn a_model_read_skips_withdrawals_at_and_after_from() {
    const WITHDRAWN: u32 = 4;
    let (mut world, signed) = reading_run();
    apply(&mut world, signed, s::Item { setting: s::Setting::Model(WITHDRAWN), edit: s::Edit::Removed });
    for (from, expected) in [(0, &[3, 5][..]), (3, &[3, 5][..]), (WITHDRAWN, &[5][..]), (LAST_UNNAMED, &[5][..])] {
        let page = read_models(&mut world, from, ALL_MODEL_LINES, ALL_MODEL_LINES);
        assert_eq!((numbers(&page).as_slice(), page.next), (expected, None), "from {from}");
    }
    fixtures::finish_chat(&mut world, 0, b"Done");
}

#[test]
fn a_model_page_reserves_the_next_catalogue_number() {
    let (mut world, _) = reading_run();
    let line = u32::try_from(MODEL_LINE.len()).expect("model line fixture");
    let with_cursor = line + u32::try_from(MODEL_CURSOR.len()).expect("model continuation fixture");
    for (from, room, cap, expected, next) in [
        (0, ALL_MODEL_LINES, with_cursor, &[3][..], Some(4)),
        (0, with_cursor, ALL_MODEL_LINES, &[3][..], Some(4)),
        (0, with_cursor - 1, ALL_MODEL_LINES, &[][..], Some(3)),
        (4, with_cursor, ALL_MODEL_LINES, &[4][..], Some(5)),
        (5, line, ALL_MODEL_LINES, &[5][..], None),
    ] {
        let page = read_models(&mut world, from, room, cap);
        assert_eq!((numbers(&page).as_slice(), page.next), (expected, next), "room {room}, cap {cap}, from {from}");
    }
    fixtures::finish_chat(&mut world, 0, b"Done");
}

fn phased(rest: bool) -> (root::Config, root::Limits) {
    let (mut config, mut limits) = configured(2);
    // The parked task has room for the words that wake its next phase.
    limits.engine.tasks.inbox_bytes += limits.engine.tasks.message_bytes;
    let charter = &mut config.core.defaults.charters[0];
    charter.rest = rest;
    charter.policy.resume = false;
    charter.policy.agents = true;
    charter.policy.later = Some(Box::new(s::charters::CharterLater {
        model: charter.policy.model.clone(),
        alternatives: Box::new([config.core.defaults.models[1].model.clone()]),
        subagents: None,
    }));
    (config, limits)
}

fn next_phase(world: &mut World, signed: u64, task: u64) {
    use jig_core_world::stories::per_wake as story;

    let attempt = world.attempt();
    story::turn(world, (task, attempt), None);
    story::park(world, (task, attempt), None);
    assert_eq!(fixtures::live_row(world, task).phase, tasks::Phase::Active(tasks::Active::Idle));
    let reply = ask(
        world,
        signed,
        91,
        people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Message {
                task,
                words: b"Continue".as_slice().into(),
                kind: tasks::MessageKind::Words,
            },
        ),
    );
    assert!(matches!(reply, people::Reply::Outcome(people::Outcome::Said { .. })), "{reply:?}");
    assert_eq!(world.task(), task);
    assert!(world.attempt() > attempt);
    assert!(!fixtures::live_row(world, task).run().expect("hosted task").reasons.meets(tasks::Reasons::FIRST));
}

fn carried_subagents(world: &World) -> Vec<&[u8]> {
    let run = &world.assigned.as_ref().expect("assigned charter").run;
    run.policy
        .alternatives
        .iter()
        .enumerate()
        .filter_map(|(index, model)| run.carried_models.carries(index).then_some(model.name.as_ref()))
        .collect()
}

const LATER_MODEL: &[u8] = b"stock-2";
const LATER_MODEL_NUMBER: u32 = 2;
const LATER_MODEL_POSITION: u8 = 1;
const LATER_MODEL_REFUSAL: &[u8] = b"model stock-2 is not one this run may give a sub-agent";

fn assigned_choice(
    config: root::Config,
    limits: &root::Limits,
    seed: u64,
    choice: people::LlmChoice,
) -> (World, u64, u64) {
    let (mut world, signed) = start_seeded(config, limits, seed);
    host_models(&mut world, true);
    let task = make_choice(&mut world, signed, 90, Some(choice));
    (world, signed, task)
}

fn later_subagent() -> people::LlmChoice {
    model_choice(0, &[LATER_MODEL_POSITION])
}

#[test]
fn a_later_subagent_is_beyond_before_its_phase() {
    let (config, limits) = phased(true);
    let (mut world, signed, task) = assigned_choice(config, &limits, 4618, later_subagent());
    assert_eq!(carried_subagents(&world), [] as [&[u8]; 0]);
    let assigned = world.assigned.as_ref().expect("first run");
    assert_eq!(assigned.run.carried_models, core::CarriedModels::Named { omitted: 1, more: true });
    let record = assigned.run.policy.alternatives[0].clone();
    let source = assigned.run.sources[1].expect("source for the beyond model");
    let page = read_models(&mut world, 0, ALL_MODEL_LINES, ALL_MODEL_LINES);
    assert_eq!(numbers(&page), [LATER_MODEL_NUMBER]);
    assert_eq!(page.rows[0].model, record);
    model_read(&mut world, LATER_MODEL);
    assert_eq!(
        world.given_models,
        [(
            MODEL_WORKER,
            core::engine::host::GivenModel {
                run: Token::new(task),
                attempt: Token::new(world.attempt()),
                call: MODEL_CALL.into(),
                model: record,
                account: source,
            }
        )]
    );
    assert_eq!(world.model_answers, []);
    next_phase(&mut world, signed, task);
    assert_eq!(carried_subagents(&world), [LATER_MODEL]);
    assert!(read_models(&mut world, 0, ALL_MODEL_LINES, ALL_MODEL_LINES).rows.is_empty());
    fixtures::finish_chat(&mut world, 0, b"Done");
}

#[test]
fn without_the_rest_a_later_subagent_is_left_out_before_its_phase() {
    let (config, limits) = phased(false);
    assert_later_subagent_is_left_out(config, &limits, 4619);
}

#[test]
fn without_subagent_grants_the_rest_is_not_offered() {
    let (mut config, limits) = phased(true);
    config.core.defaults.charters[0].policy.agents = false;
    assert_later_subagent_is_left_out(config, &limits, 4623);
}

fn assert_later_subagent_is_left_out(config: root::Config, limits: &root::Limits, seed: u64) {
    let (mut world, signed, task) = assigned_choice(config, limits, seed, later_subagent());
    let run = &world.assigned.as_ref().expect("first run").run;
    assert!(run.policy.alternatives.is_empty());
    assert_eq!(run.sources.len(), 1);
    assert!(read_models(&mut world, 0, ALL_MODEL_LINES, ALL_MODEL_LINES).rows.is_empty());
    model_read(&mut world, LATER_MODEL);
    assert_model_refusal(&world, LATER_MODEL_REFUSAL);
    next_phase(&mut world, signed, task);
    assert_eq!(carried_subagents(&world), [LATER_MODEL]);
    fixtures::finish_chat(&mut world, 0, b"Done");
}

fn phased_speeds(first_names_x: bool) -> (root::Config, root::Limits) {
    let (mut config, limits) = phased(true);
    let x = &mut config.core.defaults.models[1].model;
    x.speeds = Box::new([catalogue_fast(x)]);
    config.core.settings.models[1] = x.clone();
    let policy = &mut config.core.defaults.charters[0].policy;
    if first_names_x {
        let mut standard = x.clone();
        standard.speed = Some(tasks::STANDARD_SPEED.into());
        policy.alternatives = Box::new([standard]);
    }
    let mut fast = x.clone();
    fast.speed = Some(b"fast".as_slice().into());
    policy.later.as_mut().expect("later order").alternatives = Box::new([fast]);
    (config, limits)
}

fn main_speed(world: &World) -> Option<&[u8]> {
    world.assigned.as_ref().expect("assigned charter").run.policy.model.speed.as_deref()
}

#[test]
fn an_unnamed_speed_follows_the_runs_phase() {
    let (config, limits) = phased_speeds(true);
    let (mut world, signed, task) = assigned_choice(config, &limits, 4620, model_choice(LATER_MODEL_POSITION, &[]));
    assert_eq!(main_speed(&world), None);
    next_phase(&mut world, signed, task);
    assert_eq!(main_speed(&world), Some(b"fast".as_slice()));
    fixtures::finish_chat(&mut world, 0, b"Done");
}

#[test]
fn an_unnamed_speed_uses_the_other_named_phase_before_the_rest() {
    let (config, limits) = phased_speeds(false);
    let (mut world, _, _) = assigned_choice(config, &limits, 4621, model_choice(LATER_MODEL_POSITION, &[]));
    assert_eq!(main_speed(&world), Some(b"fast".as_slice()));
    fixtures::finish_chat(&mut world, 0, b"Done");
}

#[test]
fn a_held_speed_uses_the_named_orders_after_restart() {
    let (config, limits) = phased_speeds(false);
    let (mut world, signed) = start_seeded(jig_core_world::clone_configuration(&config), &limits, 4622);
    let task = make_choice(&mut world, signed, 90, Some(model_choice(LATER_MODEL_POSITION, &[])));
    let mut standard = entry(&world, LATER_MODEL_NUMBER).model;
    standard.speed = Some(tasks::STANDARD_SPEED.into());
    let overlay = s::Overlay { alternatives: Some(Box::new([standard])), ..s::Overlay::empty() };
    apply(
        &mut world,
        signed,
        s::Item { setting: s::Setting::Charter(1), edit: s::Edit::Set(s::Value::Overlay(Box::new(overlay))) },
    );
    restart(&mut world, config);
    host_models(&mut world, true);
    assert_eq!(world.task(), task);
    assert_eq!(world.assigned.as_ref().expect("held assignment").run.revision, 1);
    assert_eq!(main_speed(&world), Some(b"fast".as_slice()));
    fixtures::finish_chat(&mut world, 0, b"Done");
}

#[test]
fn a_phases_named_order_takes_speed_before_its_subagents_list() {
    let (mut config, limits) = phased_speeds(false);
    let charter = &mut config.core.defaults.charters[0];
    charter.rest = false;
    let policy = &mut charter.policy;
    let later = policy.later.as_mut().expect("later order");
    let model = &mut later.alternatives[0];
    policy.subagents = Some(Box::new([model.clone()]));
    model.speed = Some(tasks::STANDARD_SPEED.into());
    let (mut world, signed, task) = assigned_choice(config, &limits, 4624, later_subagent());
    assert_subagent_speed(&world, Some(b"fast"));
    next_phase(&mut world, signed, task);
    assert_subagent_speed(&world, None);
    fixtures::finish_chat(&mut world, 0, b"Done");
}

fn assert_subagent_speed(world: &World, speed: Option<&[u8]>) {
    assert_eq!(carried_subagents(world), [LATER_MODEL]);
    let run = &world.assigned.as_ref().expect("assigned charter").run;
    assert_eq!(run.policy.alternatives[0].speed.as_deref(), speed);
}

fn assert_modern_projection(world: &mut World, signed: u64, key: u8, omitted: u64, count: u32) {
    make_choice(world, signed, key, None);
    let run = &world.assigned.as_ref().expect("modern assignment").run;
    // Alternatives in number order, position 0 names stock-2.
    // Grant slots account for the whole choice, including main.
    assert_eq!(run.carried_models, core::CarriedModels::Named { omitted, more: true });
    assert_eq!(run.sources.len(), skein_lib::length::usize_of(count));
    fixtures::finish_chat(world, 0, b"Done");
}

#[test]
fn a_modern_worker_omits_the_rest_but_keeps_its_bindings() {
    let (config, limits) = with_two_named(FIVE_MODELS);
    let (mut world, signed) = start_with(config, &limits);
    host_models(&mut world, true);
    assert_modern_projection(&mut world, signed, 90, 0b01110, FIVE_MODELS);
    let added_model = added(&world, 33);
    apply(&mut world, signed, set(added_model));
    assert_modern_projection(&mut world, signed, 91, 0b11110, FIVE_MODELS + 1);
}

#[test]
fn a_modern_worker_omits_withdrawn_ones_without_an_offer() {
    const ONLY_UNNAMED: u32 = 3;
    let (config, limits) = with_two_named(ONLY_UNNAMED);
    let (mut world, signed) = start_with(config, &limits);
    make(&mut world, signed, None);
    apply(&mut world, signed, s::Item { setting: s::Setting::Model(ONLY_UNNAMED), edit: s::Edit::Removed });
    host_models(&mut world, true);
    let run = &world.assigned.as_ref().expect("held task's assignment").run;
    assert_eq!(run.carried_models, core::CarriedModels::Named { omitted: 0b10, more: false });
    fixtures::finish_chat(&mut world, 0, b"Done");
}

#[test]
fn a_set_model_is_in_the_next_tasks_charter_with_no_charter_change() {
    let (mut world, signed) = setup(1);
    let original = world.domain.settings().charter(1).expect("set charter").clone();
    let value = added(&world, 33);
    apply(&mut world, signed, set(value.clone()));
    assert_eq!(world.domain.settings().charter(1), Some(&original));
    assert_eq!(
        domain_test::core_mut(&mut world.domain).charter(1).expect("resolution").policy.alternatives.as_ref(),
        &[value.model]
    );
    host(&mut world);
    let me = frame(&mut world, signed);
    assert!(me.projects.as_slice()[0].offer.as_slice().iter().any(|row| row.model == 32));
    let task = make(&mut world, signed, Some(32));
    assert_eq!(fixtures::live_row(&world, task).settings.task, 2);
    assert_eq!(world.assigned.as_ref().expect("new model run").run.policy.model.name.as_ref(), b"person-model");
    fixtures::finish_chat(&mut world, 0, b"Done");
}

#[test]
fn a_task_keeps_the_model_it_has() {
    let (mut world, signed) = setup(2);
    let task = make(&mut world, signed, Some(0));
    host(&mut world);
    let original = world.assigned.as_ref().expect("first run").run.policy.model.clone();
    world.end(tasks::End::Failed(tasks::Class::Transient), 0);
    let mut replacement = entry(&world, 1);
    replacement.model.input_price = 0;
    replacement.model.window -= 1024;
    apply(&mut world, signed, set(replacement));
    apply(&mut world, signed, s::Item { setting: s::Setting::Model(1), edit: s::Edit::Removed });
    assert_eq!(domain_test::core_mut(&mut world.domain).charter_of(task).policy.model, original);
    world.retry_due();
    assert_eq!(world.assigned.as_ref().expect("next run").run.policy.model, original);
    assert_eq!(world.assigned.as_ref().expect("next run").task, task);
    assert_eq!(versions(&world), 1, "only the revision the task holds survives");
    fixtures::finish_chat(&mut world, 0, b"Done");
}

#[test]
fn a_model_a_person_turned_off_stays_off_across_a_release() {
    let (mut world, signed) = setup(1);
    let mut off = entry(&world, 1);
    off.picker = false;
    apply(&mut world, signed, set(off.clone()));
    let (mut next, _) = configured(1);
    next.core.defaults.models[0].description = Some(b"new release".as_slice().into());
    restart(&mut world, next);
    assert_eq!(entry(&world, 1), off);
    assert_eq!(world.domain.settings().newest(), 2, "the person's overlay masks the default");
}

#[test]
fn a_release_adds_its_new_model_at_the_next_start() {
    let (mut world, signed) = setup(1);
    let task = make(&mut world, signed, None);
    let (next, _) = configured(2);
    restart(&mut world, next);
    assert_eq!(revision(&world, 2, false).head.by, s::Decider::Release);
    assert_eq!(entry(&world, 2).model.name.as_ref(), b"stock-2");
    assert_eq!(versions(&world), 1);
    assert!(domain_test::core_mut(&mut world.domain).charter_of(task).policy.alternatives.is_empty());
    assert_eq!(
        domain_test::core_mut(&mut world.domain).charter(1).expect("release resolution").policy.alternatives.len(),
        1
    );
    let signed = sign_in(&mut world);
    host(&mut world);
    assert!(frame(&mut world, signed).projects.as_slice()[0].offer.as_slice().iter().any(|row| row.model == 1));
    fixtures::finish_chat(&mut world, 0, b"Done");
}

#[test]
fn a_pickers_flip_makes_no_charter_version() {
    let (mut world, signed) = setup(1);
    make(&mut world, signed, None);
    let mut value = entry(&world, 1);
    value.picker = false;
    apply(&mut world, signed, set(value));
    assert_eq!(versions(&world), 0);
    assert_eq!(world.domain.settings().lookup(s::Setting::Charter(1)).1, Some((false, 1)));
}

#[test]
fn a_prices_change_makes_a_charter_version() {
    let (config, mut limits) = configured(1);
    limits.engine.settings.versions = 0;
    let (mut full, signed) = start_with(config, &limits);
    let task = make(&mut full, signed, None);
    let mut value = entry(&full, 1);
    value.model.input_price = 0;
    let reply = change(&mut full, signed, 21, 1, Box::new([set(value)]));
    assert!(
        matches!(reply, people::Reply::Outcome(people::Outcome::Refused(people::Refused { at: None, why: people::Why::Refusal(people::Refusal::Full {
        revision: 1, tasks, more: 0,
    }) })) if tasks.as_ref() == [task]),
        "a model edit prices the old resolution as a held version"
    );
    assert_eq!(full.domain.settings().newest(), 1);
    let (mut world, signed) = setup(1);
    let task = make(&mut world, signed, None);
    let original = domain_test::core_mut(&mut world.domain).charter_of(task).clone();
    let mut value = entry(&world, 1);
    value.model.input_price = 0;
    apply(&mut world, signed, set(value.clone()));
    assert_eq!(versions(&world), 1);
    assert_eq!(world.domain.settings().lookup(s::Setting::Charter(1)).1, Some((false, 2)));
    assert_eq!(domain_test::core_mut(&mut world.domain).charter_of(task), &original);
    assert_eq!(
        domain_test::core_mut(&mut world.domain).charter(1).expect("current resolution").policy.model,
        value.model
    );
}

#[test]
fn speeds_and_the_default_speed_version_only_the_charters_that_include_the_model() {
    let (mut config, limits) = configured(2);
    let mut other = config.core.defaults.charters[0].clone();
    other.number = 2;
    other.rest = false;
    other.policy.model = config.core.defaults.models[1].model.clone();
    other.policy.alternatives = Box::default();
    let mut charters = config.core.defaults.charters.into_vec();
    charters.push(other);
    config.core.defaults.charters = charters.into_boxed_slice();
    let (mut world, signed) = start_with(config, &limits);
    let task = make(&mut world, signed, None);
    let original = domain_test::core_mut(&mut world.domain).charter_of(task).clone();
    let other = domain_test::core_mut(&mut world.domain).charter(2).expect("another resolution").clone();
    let mut value = entry(&world, 1);
    let model = &mut value.model;
    model.speeds = Box::new([catalogue_fast(model)]);
    for revision in [2, 3] {
        apply(&mut world, signed, set(value.clone()));
        assert_eq!(world.domain.settings().lookup(s::Setting::Charter(1)).1, Some((false, revision)));
        assert_eq!(world.domain.settings().lookup(s::Setting::Charter(2)).1, Some((false, 1)));
        assert_eq!(
            domain_test::core_mut(&mut world.domain).charter(1).expect("new resolution").policy.model,
            value.model
        );
        assert_eq!(domain_test::core_mut(&mut world.domain).charter(2), Some(&other));
        assert_eq!(domain_test::core_mut(&mut world.domain).charter_of(task), &original);
        assert_eq!(versions(&world), 1);
        value.model.speed = Some(b"fast".as_slice().into());
    }
}

fn catalogue_fast(model: &core::Model) -> core::Speed {
    core::Speed {
        name: b"fast".as_slice().into(),
        also: Box::new([b"priority".as_slice().into()]),
        input_price: model.input_price,
        cached_price: model.cached_price,
        cache_write_price: model.cache_write_price,
        output_price: model.output_price,
    }
}

fn catalogue_with_speeds() -> (World, u64, s::CatalogueModel) {
    let (mut config, limits) = configured(1);
    config.core.defaults.charters[0].policy.resume = false;
    config.core.defaults.charters[0].policy.reserve_turns = 0;
    let (mut world, signed) = start_with(config, &limits);
    let mut value = entry(&world, 1);
    let fast = catalogue_fast(&value.model);
    let ultra = core::Speed {
        name: b"ultrafast".as_slice().into(),
        output_price: fast.output_price.checked_add(1).expect("fixture price"),
        also: Box::default(),
        ..fast.clone()
    };
    value.model.speeds = Box::new([fast, ultra]);
    apply(&mut world, signed, set(value.clone()));
    (world, signed, value)
}

fn selected_speed(name: Option<&[u8]>) -> people::LlmChoice {
    people::LlmChoice {
        account: None,
        later: None,
        main: Some(people::ModelEffort {
            model: 0,
            effort: None,
            speed: name.map(|name| skein_lib::Name::from_checked(name).expect("fixture speed")),
        }),
        subagents: Some(Box::new([])),
    }
}

#[test]
fn only_tasks_whose_named_speed_disappeared_stay_behind() {
    const BEFORE: u32 = 2;
    const AFTER: u32 = 3;
    let (mut world, signed, mut value) = catalogue_with_speeds();
    let mut only_later = selected_speed(None);
    only_later.later =
        Some(people::LlmLater { main: selected_speed(Some(b"ultrafast")).main, subagents: Some(Box::new([])) });
    let mut tasks = Vec::new();
    for (key, choice, revision) in [
        (91, selected_speed(Some(b"ultrafast")), BEFORE),
        (92, only_later, BEFORE),
        (93, selected_speed(Some(b"fast")), AFTER),
        (94, selected_speed(Some(tasks::STANDARD_SPEED)), AFTER),
        (95, selected_speed(None), AFTER),
    ] {
        tasks.push((make_choice(&mut world, signed, key, Some(choice)), revision));
    }
    value.model.speeds = Box::new([value.model.speeds[0].clone()]);
    apply(&mut world, signed, set(value));
    assert_eq!(
        ask(
            &mut world,
            signed,
            96,
            jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Deployment,
                jig_domain_contract::ops::Op::MoveToNewest { revision: BEFORE }
            )
        ),
        people::Reply::Outcome(people::Outcome::MovedToNewest { newest: AFTER, moved: 3, stayed: 2 })
    );
    for (task, revision) in tasks {
        assert_eq!(fixtures::live_row(&world, task).settings.task, revision);
    }
}

#[test]
fn a_reordered_speed_list_keeps_the_runs_named_speed() {
    const BEFORE: u32 = 2;
    let (mut world, signed, mut value) = catalogue_with_speeds();
    let task = make_choice(&mut world, signed, 91, Some(selected_speed(Some(b"ultrafast"))));
    value.model.speeds.reverse();
    let expected = value.model.speeds[0].clone();
    apply(&mut world, signed, set(value));
    let moved = ask(
        &mut world,
        signed,
        92,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Deployment,
            jig_domain_contract::ops::Op::MoveToNewest { revision: BEFORE },
        ),
    );
    assert_eq!(moved, people::Reply::Outcome(people::Outcome::MovedToNewest { newest: 3, moved: 1, stayed: 0 }));
    host(&mut world);
    let assigned = world.assigned.as_ref().expect("moved task runs");
    assert_eq!(assigned.task, task);
    assert_eq!(assigned.run.policy.model.run_speed(), Some(&expected));
    fixtures::finish_chat(&mut world, 0, b"Done");
}

fn effort_fixture() -> (root::Config, root::Limits) {
    let (mut config, limits) = configured(2);
    let model = &mut config.core.defaults.models[1].model;
    model.efforts = Box::new([Box::from(b"high".as_slice()), Box::from(b"low".as_slice())]);
    model.effort = Some(Box::from(b"high".as_slice()));
    let charter = &mut config.core.defaults.charters[0];
    charter.policy.alternatives = Box::new([model.clone()]);
    charter.policy.resume = false;
    charter.policy.reserve_turns = 0;
    config.core.settings.models = s::catalogue::rows(&config.core.defaults.models);
    (config, limits)
}

fn choose_high() -> people::LlmChoice {
    let mut choice = model_choice(1, &[]);
    choice.main.as_mut().expect("named main").effort = Some(0);
    choice
}

#[test]
fn reordering_efforts_moves_the_task_without_rebinding_its_token() {
    let (config, limits) = effort_fixture();
    let (mut world, signed) = start_with(jig_core_world::clone_configuration(&config), &limits);
    let choice = choose_high();
    let task = make_choice(&mut world, signed, 90, Some(choice.clone()));
    let admitted = fixtures::live_row(&world, task).llm().cloned();
    let saved = [tasks::SavedEffort {
        model: choice.main.unwrap().model,
        position: choice.main.unwrap().effort,
        name: skein_lib::Name::from_checked(b"high"),
        held_default: false,
    }];
    assert_eq!(fixtures::live_row(&world, task).effort_names(), Some(saved.as_slice()));
    let mut reordered = entry(&world, 2);
    reordered.model.efforts.reverse();
    apply(&mut world, signed, set(reordered));
    let reply = ask(
        &mut world,
        signed,
        91,
        people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Deployment,
            jig_domain_contract::ops::Op::MoveToNewest { revision: 1 },
        ),
    );
    assert_eq!(reply, people::Reply::Outcome(people::Outcome::MovedToNewest { newest: 2, moved: 1, stayed: 0 }));
    restart(&mut world, config);
    let core = domain_test::core_mut(&mut world.domain);
    let row = core.tasks.task(task).expect("restored task");
    assert_eq!(row.settings, tasks::SettingsRevision { task: 2, run: None });
    assert_eq!(row.llm(), admitted.as_ref());
    assert_eq!(row.effort_names(), Some(saved.as_slice()));
    let signed = sign_in(&mut world);
    let document = super::settings::settings_task_document(&mut world, signed, task);
    assert_eq!(document.settings.expect("task revision").task, 2);
    assert_eq!(document.llm.expect("admitted choice").first.main.effort, skein_lib::Name::from_checked(b"high"));
}

#[test]
fn running_moves_keep_revisions_held_by_a_later_effort_and_by_absence() {
    use super::settings::moving_change;

    let (config, limits) = effort_fixture();
    let (mut world, signed) = start_with(config, &limits);
    let mut choice = choose_high();
    choice.later = Some(people::LlmLater {
        main: choice.main,
        subagents: Some(Box::new([people::ModelEffort { effort: Some(1), ..choice.main.unwrap() }])),
    });
    let later = make_choice(&mut world, signed, 90, Some(choice));
    host(&mut world);
    let old = world.assigned.as_ref().expect("first run");
    assert_eq!((old.task, old.run.revision), (later, 1));
    let old_policy = old.run.policy.clone();
    let sibling = make_choice(&mut world, signed, 91, Some(choose_high()));
    let absent = make_choice(&mut world, signed, 92, Some(model_choice(0, &[])));

    let mut without_low = entry(&world, 2);
    without_low.model.efforts = Box::new([Box::from(b"high".as_slice())]);
    moving_change(&mut world, signed, 93, 1, set(without_low));
    for (number, revision) in [(later, 1), (sibling, 2), (absent, 2)] {
        assert_eq!(fixtures::live_row(&world, number).settings.task, revision);
    }
    let mut introduced = entry(&world, 1);
    introduced.model.efforts = Box::new([Box::from(b"low".as_slice())]);
    introduced.model.effort = Some(Box::from(b"low".as_slice()));
    moving_change(&mut world, signed, 94, 2, set(introduced));
    for (number, revision, run) in [(later, 1, Some(1)), (absent, 2, None), (sibling, 3, None)] {
        assert_eq!(fixtures::live_row(&world, number).settings, tasks::SettingsRevision { task: revision, run });
    }
    let held = inventory(&mut world, signed).held;
    assert_eq!(held.iter().map(|row| (row.head.number, row.holders)).collect::<Vec<_>>(), [(1, 1), (2, 1), (3, 1)]);
    assert_eq!(versions(&world), 2);
    let still_running = world.assigned.as_ref().expect("the held run continued");
    assert_eq!((still_running.task, still_running.run.revision), (later, 1));
    assert_eq!(still_running.run.policy, old_policy);
    let held = super::settings::settings_task_document(&mut world, signed, later).llm.expect("held choice");
    assert_eq!(held.later.expect("later choice").subagents[0].effort, skein_lib::Name::from_checked(b"low"));
    fixtures::finish_chat(&mut world, 0, b"Done under the held charter");
    for (task, revision, effort) in [(sibling, 3, Some(b"high".as_slice())), (absent, 2, None)] {
        let prepared = world.assigned.as_ref().expect("next assignment");
        assert_eq!((prepared.task, prepared.run.revision), (task, revision));
        assert_eq!(prepared.run.policy.model.effort.as_deref(), effort);
        let document = super::settings::settings_task_document(&mut world, signed, task);
        assert_eq!(document.settings.expect("task revision").task, revision);
        assert_eq!(
            document.llm.expect("explicit choice").first.main.effort,
            effort.and_then(skein_lib::Name::from_checked)
        );
        fixtures::finish_chat(&mut world, 0, b"Done");
    }
}

#[test]
fn a_withdrawn_model_leaves_the_offer_and_the_resolution() {
    for (source, withdrawn, expected) in [
        (s::ModelSource::Stock, false, s::ModelSource::Stock),
        (s::ModelSource::List, false, s::ModelSource::Person),
        (s::ModelSource::List, true, s::ModelSource::Person),
        (s::ModelSource::Person, false, s::ModelSource::Person),
    ] {
        let (mut config, limits) = configured(2);
        config.core.defaults.charters[0].policy.alternatives = Box::new([config.core.defaults.models[1].model.clone()]);
        config.core.defaults.models[0].source = source;
        config.core.defaults.models[0].withdrawn = withdrawn;
        let (mut world, signed) = start_with(config, &limits);
        apply(&mut world, signed, s::Item { setting: s::Setting::Model(1), edit: s::Edit::Removed });
        assert!(entry(&world, 1).withdrawn);
        assert_eq!(entry(&world, 1).source, expected);
        assert_eq!(
            domain_test::core_mut(&mut world.domain).charter(1).expect("next named model").policy.model.name.as_ref(),
            b"stock-2"
        );
        assert!(!frame(&mut world, signed).projects.as_slice()[0].offer.as_slice().iter().any(|row| row.model == 0));
    }
}

#[test]
fn a_charter_left_with_no_model_is_refused_as_a_reference() {
    let (mut world, signed) = setup(1);
    let before = settings_rows(&world);
    let reply = change(
        &mut world,
        signed,
        21,
        1,
        Box::new([s::Item { setting: s::Setting::Model(1), edit: s::Edit::Removed }]),
    );
    assert!(
        matches!(
            reply,
            people::Reply::Outcome(people::Outcome::Refused(people::Refused {
                at: None,
                why: people::Why::Refusal(people::Refusal::NotWellFormed {
                    why: people::Malformed::Settings {
                        setting: s::Setting::Charter(1),
                        fault: s::Fault::Reference,
                        ..
                    },
                    ..
                })
            }))
        ),
        "{reply:?}"
    );
    assert_eq!(settings_rows(&world), before);
}

#[test]
fn a_number_no_setting_has_is_a_hole() {
    let (mut world, signed) = setup(2);
    let value = added(&world, 64);
    apply(&mut world, signed, set(value));
    assert_eq!(domain_test::core_mut(&mut world.domain).settings.configured().models.len(), 64);
    assert!(
        domain_test::core_mut(&mut world.domain).settings.configured().models[2..63].iter().all(core::Model::is_hole)
    );
    host(&mut world);
    let me = frame(&mut world, signed);
    assert_eq!(
        me.projects.as_slice()[0].offer.as_slice().iter().map(|row| row.model).collect::<Vec<_>>(),
        vec![0, 1, 63]
    );
    let mut member = jig_test_profile::fixtures::people_member(b"hole", 20);
    member.llm = Some(people::LlmChoice {
        later: None,
        account: None,
        main: Some(people::ModelEffort { model: 31, effort: None, speed: None }),
        subagents: Some(Box::new([])),
    });
    let reply = ask(
        &mut world,
        signed,
        90,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(Box::new([member])) },
        ),
    );
    assert!(
        matches!(
            reply,
            people::Reply::Outcome(people::Outcome::Refused(people::Refused {
                at: None,
                why: people::Why::Refusal(people::Refusal::Llm {
                    model: 31,
                    why: people::LlmWhy::Unconfigured | people::LlmWhy::Charter,
                })
            }))
        ),
        "{reply:?}"
    );
    assert_eq!(world.assignments.len(), 0);
}

#[test]
fn past_its_bound_a_charter_leaves_models_out() {
    let (config, mut limits) = configured(5);
    limits.engine.settings.alternatives = 2;
    let (mut world, signed) = start_with(config, &limits);
    assert_eq!(
        domain_test::core_mut(&mut world.domain).charter(1).expect("bounded resolution").policy.alternatives.len(),
        2
    );
    assert_eq!(frame(&mut world, signed).projects.as_slice()[0].left_out, 2);
    let bytes = core::policy_owned_bytes(
        &domain_test::core_mut(&mut world.domain).charter(1).expect("bounded resolution").policy,
    )
    .expect("run bytes");
    for (room, alternatives, omitted) in [(bytes, 2, 2), (bytes - 1, 1, 3)] {
        let (mut config, mut limits) = configured(5);
        limits.engine.run_bytes = u32::try_from(room).expect("fixture run bound");
        limits.engine.tasks.charters = 2;
        let mut chat = config.core.defaults.charters[0].clone();
        chat.number = 2;
        config.core.defaults.charters[0].rest = false;
        config.core.defaults.charters = Box::new([config.core.defaults.charters[0].clone(), chat]);
        config.core.seed_projects[0].policy.templates = Box::new([people::TemplateOverride {
            template: 1,
            executor: Some(people::TemplateExecutor::Charter(2)),
            budget: None,
            deadline: None,
            priority: None,
        }]);
        let (mut bounded, owner) = start_with(config, &limits);
        assert_eq!(
            domain_test::core_mut(&mut bounded.domain).charter(2).expect("chat resolution").policy.alternatives.len(),
            alternatives
        );
        assert_eq!(frame(&mut bounded, owner).projects.as_slice()[0].left_out, omitted);
    }
}

fn settings_requests(world: &mut World, signed: u64, items: Box<[s::Item]>) -> Queue<core::Request> {
    let against = world.domain.settings().newest();
    let env = world.env().with(world.env().limits.engine);
    let mut out = Queue::uncapped();
    core::engine::step(
        world.domain.engine_mut(),
        &env,
        {
            let change = Box::new(s::Change { against, items, running: s::Running::Stays });
            jig_domain_core::Event::Party(jig_domain_core::engine::party::In::Act {
                act: Box::new(jig_domain_contract::ops::Act::one(
                    jig_domain_contract::ops::Actor::Party {
                        reply: ReplyTo::new(Token::new(SEED)),
                        sign_in: signed,
                        key: [21; 16],
                    },
                    jig_domain_contract::requests::ApplicationScope::Deployment,
                    jig_domain_contract::ops::Op::ChangeSettings {
                        against: change.against,
                        digest: [21; 32],
                        projects: core::settings::application::projects(&change.items),
                    },
                )),
                carrying: Some(core::Carrying::Settings(change)),
                models: Box::new([]),
            })
        },
        &mut out,
    );
    out
}

#[test]
fn a_change_asks_the_root_to_tell_the_catalogue_before_its_commit() {
    let (mut world, signed) = setup(1);
    let stock = entry(&world, 1);
    let value = added(&world, 33);
    let mut out = settings_requests(&mut world, signed, Box::new([set(value.clone())]));
    let mut told = 0;
    let mut head = None;
    let mut committed = false;
    while let Some(next) = out.pop() {
        match next {
            core::Request::Now(Peer::Application(application::Out::Catalogue { models })) => {
                assert!(!committed, "catalogue precedes the revision's commit writes");
                assert_eq!(models.as_ref(), &[stock.clone(), value.clone()]);
                told += 1;
            }
            core::Request::Now(Peer::Application(application::Out::SettingsHead { revision, .. })) => {
                assert!(!committed, "the accepted head is reported by the save decision");
                assert!(head.replace(revision).is_none());
            }
            core::Request::Write(core::Write::Save(core::Record::Core(core::CoreRecord::Settings(
                s::Record::Revision { .. },
            )))) => committed = true,
            _ => {}
        }
    }
    assert_eq!(told, 1);
    assert_eq!(head, Some(2));
    assert!(committed);
    world.broken(); // Inspecting the core's output bypasses the root's journal in this story.
}

const STOCK: u32 = 9;
const OWN: u32 = 64;
const STOCK_POSITION: u8 = 8;
const RETURN_KEY: u8 = 41;

#[derive(Clone, Copy)]
struct StockReturn {
    own: u32,
    withdrawn: bool,
    occupied: bool,
    charter_speed: Option<&'static [u8]>,
}

fn held_default(case: StockReturn) -> (World, root::Config, s::CatalogueModel) {
    let (mut release, limits) = configured(1);
    let mut world = crate::settings_support::start_with(64, jig_core_world::clone_configuration(&release), limits);
    let mut stock = entry(&world, 1);
    stock.number = STOCK;
    stock.model.name = b"shared-model".as_slice().into();
    let mut own = stock.clone();
    own.number = case.own;
    own.picker = false;
    own.source = s::ModelSource::Person;
    own.withdrawn = case.withdrawn;
    if let Some(speed) = case.charter_speed {
        let fast = catalogue_fast(&own.model);
        own.model.speeds = Box::new([fast]);
        let charter = &mut release.core.defaults.charters[0];
        charter.policy.model = stock.model.clone();
        charter.policy.model.speed = Some(speed.into());
    } else if !case.withdrawn && !case.occupied {
        release.core.defaults.charters[0].policy.model = stock.model.clone();
    }
    release.core.defaults.charters[0].rest = false;
    release.core.defaults.models = Box::new([entry(&world, 1), stock.clone()]);
    release.core.settings.models = s::catalogue::rows(&release.core.defaults.models);
    let mut rows = vec![stored_model(own)];
    if case.occupied {
        rows.push(stored_model(added(&world, STOCK)));
    }
    world.seed(rows.into_boxed_slice());
    restart(&mut world, jig_core_world::clone_configuration(&release));
    (world, release, stock)
}

fn stored_model(value: s::CatalogueModel) -> root::Record {
    record(s::Record::Changed {
        setting: s::Setting::Model(value.number),
        changed: s::Changed { revision: 1, value: Some(s::Value::Model(Box::new(value))) },
    })
}

fn return_item(number: u32, edit: s::Edit) -> s::Item {
    s::Item { setting: s::Setting::Model(number), edit }
}

#[test]
fn removing_or_resetting_the_holder_installs_the_stock_default() {
    for (own, withdrawn, edit) in [
        (OWN, false, s::Edit::Removed),
        (OWN, false, s::Edit::Reset),
        (STOCK, false, s::Edit::Removed),
        (STOCK, false, s::Edit::Reset),
        (OWN, true, s::Edit::Removed),
        (OWN, true, s::Edit::Reset),
    ] {
        let case = StockReturn { own, withdrawn, occupied: false, charter_speed: None };
        let (mut world, release, stock) = held_default(case);
        let against = world.domain.settings().newest();
        let next = against + 1;
        let signed = sign_in(&mut world);
        let asked = return_item(own, edit);
        let reply = change(&mut world, signed, RETURN_KEY, against, Box::new([asked.clone()]));
        changed(&reply, next);
        let stock_setting = s::Setting::Model(STOCK);
        let own_setting = s::Setting::Model(own);
        let saved = key(s::Key::Default(stock_setting));
        let stock_value = s::Value::Model(Box::new(stock));
        assert_eq!(world.domain.settings().lookup(stock_setting), (Some(&stock_value), Some((false, next))));
        assert!(!world.store.rows.contains_key(&key(s::Key::Changed(own_setting))));
        if own != STOCK {
            assert_eq!(world.domain.settings().value(own_setting), None);
            let items = &revision(&world, next, false).items;
            assert_eq!(items[0].setting, asked.setting);
            assert_eq!(items[0].edit, asked.edit);
            assert_eq!(
                items[1],
                s::RevisionItem { setting: stock_setting, edit: s::Edit::Reset, replaced: s::Replaced::NotOffered }
            );
        }
        if !withdrawn {
            let core = domain_test::core_mut(&mut world.domain);
            assert_eq!(core.tasks.charter_models(1, next), Some([STOCK_POSITION].as_slice()));
        }
        assert_eq!(
            world.store.rows.get(&saved),
            Some(&record(s::Record::Default {
                setting: stock_setting,
                default: s::Default { value: stock_value.clone(), revision: next },
            }))
        );
        restart(&mut world, release);
        assert_eq!(world.domain.settings().newest(), next);
        assert_eq!(world.domain.settings().lookup(stock_setting), (Some(&stock_value), Some((false, next))));
    }
}

const RETURN_TEMPLATE: s::Setting = s::Setting::Template(1);

fn template_for_own_model(world: &World) -> core::Template {
    const OWN_POSITION: u8 = 63;
    let mut template = world.domain.settings().template(1).expect("chat template").clone();
    let main = tasks::ModelEffort { model: OWN_POSITION, effort: None, speed: None };
    template.llm =
        Some(tasks::LlmChoice { main: Some(main), account: None, later: None, subagents: Some(Box::default()) });
    template
}

#[test]
fn the_revision_records_the_completed_set_and_its_previous_value() {
    let case = StockReturn { own: OWN, withdrawn: false, occupied: false, charter_speed: None };
    let (mut world, _, _) = held_default(case);
    let signed = sign_in(&mut world);
    let mut before = template_for_own_model(&world);
    let old = s::Value::Template(Box::new(before.clone()));
    apply(&mut world, signed, s::Item { setting: RETURN_TEMPLATE, edit: s::Edit::Set(old.clone()) });
    let against = world.domain.settings().newest();
    let removal = return_item(OWN, s::Edit::Removed);
    let reply = change(&mut world, signed, RETURN_KEY, against, Box::new([removal]));
    let next = against + 1;
    changed(&reply, next);
    before.llm.as_mut().expect("own model choice").main.as_mut().unwrap().model = STOCK_POSITION;
    assert_eq!(
        revision(&world, next, false).items.last(),
        Some(&s::RevisionItem {
            setting: RETURN_TEMPLATE,
            edit: s::Edit::Set(s::Value::Template(Box::new(before))),
            replaced: s::Replaced::Value(old),
        })
    );
}

#[test]
fn a_pending_return_keeps_its_choice_across_restart() {
    const PROPOSE_KEY: u8 = 42;
    let case = StockReturn { own: OWN, withdrawn: false, occupied: false, charter_speed: None };
    let (mut world, release, _) = held_default(case);
    let signed = sign_in(&mut world);
    let against = world.domain.settings().newest();
    let template = template_for_own_model(&world);
    let items = Box::new([
        return_item(OWN, s::Edit::Removed),
        s::Item { setting: RETURN_TEMPLATE, edit: s::Edit::Set(s::Value::Template(Box::new(template))) },
    ]);
    let reply = propose(&mut world, signed, PROPOSE_KEY, against, items);
    let proposal = proposed(&reply);
    restart(&mut world, release);
    let signed = sign_in(&mut world);
    let reply = decide(
        &mut world,
        signed,
        RETURN_KEY,
        OWNER,
        proposal,
        people::ProposalDecision::Accept,
        Some(people::Running::Stays),
    );
    assert!(
        matches!(
            reply,
            people::Reply::Outcome(people::Outcome::ProposalDecided { choice: people::ProposalChoice::Accepted, .. })
        ),
        "{reply:?}"
    );
    let configured = world.domain.settings().template(1).expect("chat template");
    assert_eq!(configured.llm.as_ref().expect("stock model choice").main.unwrap().model, STOCK_POSITION);
}

#[test]
fn an_occupied_stock_number_leaves_the_holder_withdrawn() {
    let case = StockReturn { own: OWN, withdrawn: false, occupied: true, charter_speed: None };
    let (mut world, _, _) = held_default(case);
    let other = entry(&world, STOCK);
    let signed = sign_in(&mut world);
    apply(&mut world, signed, return_item(OWN, s::Edit::Removed));
    assert!(entry(&world, OWN).withdrawn);
    assert_eq!(entry(&world, STOCK), other);
    assert!(!world.store.rows.contains_key(&key(s::Key::Default(s::Setting::Model(STOCK)))));
}

#[test]
fn returning_an_unsupported_speed_refuses_at_the_holder() {
    let case = StockReturn { own: OWN, withdrawn: false, occupied: false, charter_speed: Some(b"fast") };
    let (mut world, _, _) = held_default(case);
    let signed = sign_in(&mut world);
    let against = world.domain.settings().newest();
    let before = settings_rows(&world);
    let items = Box::new([template_edit(&world, 6), return_item(OWN, s::Edit::Removed)]);
    let reply = change(&mut world, signed, RETURN_KEY, against, items);
    assert_eq!(
        reply,
        people::Reply::Outcome(people::Outcome::refused(people::Refusal::NotWellFormed {
            at: 1,
            why: people::Malformed::Settings {
                setting: s::Setting::Charter(1),
                fault: s::Fault::Reference,
                detail: None
            },
        }))
    );
    assert_eq!(settings_rows(&world), before);
}

#[test]
fn the_return_tells_the_catalogue_only_the_stock_number() {
    let case = StockReturn { own: OWN, withdrawn: false, occupied: false, charter_speed: None };
    let (mut world, _, stock) = held_default(case);
    let signed = sign_in(&mut world);
    let items = Box::new([return_item(OWN, s::Edit::Removed)]);
    let mut out = settings_requests(&mut world, signed, items);
    let mut catalogue = None;
    while let Some(request) = out.pop() {
        if let core::Request::Now(Peer::Application(application::Out::Catalogue { models })) = request {
            assert!(catalogue.replace(models).is_none());
        }
    }
    assert_eq!(catalogue.as_deref(), Some([entry(&world, 1), stock].as_slice()));
    world.broken(); // The test observes the core's output before the root's journal.
}

#[test]
fn a_starts_restore_asks_once_with_a_persons_model() {
    let (mut world, signed) = setup(1);
    let value = added(&world, 64);
    apply(&mut world, signed, set(value.clone()));
    let (config, _) = configured(1);
    let env = world.env().with(world.env().limits.engine);
    let engine = jig_test_profile::new_engine(config.core, &env.limits).expect("restart engine");
    let mut restored = super::start_links::restored(engine, &world, env);
    restored.link();
    let mut told = 0;
    while let Some(request) = restored.out.pop() {
        if let core::Request::Now(Peer::Application(application::Out::Catalogue { models })) = request {
            assert!(models.contains(&value));
            told += 1;
        }
    }
    assert_eq!(told, 1);
    assert_eq!(test_access::core(&restored.engine).settings.configured().models[63], value.model);
}
