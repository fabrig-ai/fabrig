//! Copy chats take the model and account the starting person sees (temper/docs/design/domain/copies/README.md, 6).
use super::{PROJECT, World, assigned, engine, live_task, tasks, work};
use crate::forge_routes::work::copies::chat_request;
use jig_domain_accounts::{self as accounts, Stored};
use jig_domain_core::{EndpointFacts, Record, documents, reads, settings};
use jig_domain_link::EndpointBound;
use skein_lib::{Duration, Token};
use temper_engine_domain_forge::user_key;
use temper_engine_domain_world::{protocol, starting::REPORT_GOAL, stock};

const CHAT_TEMPLATE: u32 = 1;
const SIGNED_IN_OWNER: u64 = 7;
const START_CHAT: u8 = 181;
const CHANNEL: Token = Token::new(7);
const SOL_ACCOUNT: u32 = 0;
const FIRST_OPUS_ACCOUNT: u32 = 3;
const SECOND_OPUS_ACCOUNT: u32 = 4;
const SECOND_OPUS_SOURCE: u32 = 5;
const SOL: &[u8] = b"gpt-6.2-sol";
const OPUS: &[u8] = b"claude-opus-5-5";
const HIGH: &[u8] = b"high";
const LOW: &[u8] = b"low";
const ULTRAFAST: &[u8] = b"ultrafast";
// The two fixture models in catalogue order, both declaring [low, high].
const SOL_LOW: tasks::ModelEffort = tasks::ModelEffort { model: 0, effort: Some(0), speed: None };
const OPUS_HIGH: tasks::ModelEffort = tasks::ModelEffort { model: 1, effort: Some(1), speed: None };
const PROJECT_WAYS: &[u8] = b"offer = ['goal']\n";
const CHAT_WAY: &[u8] = br"offer = ['goal']
[chat]
executor = { agent = 'chat', model = 'gpt-6.2-sol' }
holds = ['copy']
conversation = true
";

fn chat_world(ways: Option<&[u8]>, usable: bool, template_choice: Option<tasks::ModelEffort>) -> World {
    configured_chat_world(ways, usable, template_choice, false, false)
}

fn configured_chat_world(
    ways: Option<&[u8]>,
    usable: bool,
    template_choice: Option<tasks::ModelEffort>,
    bind_to_reviewer: bool,
    second_opus_account: bool,
) -> World {
    // Both models share the scripted dialect, but each has its own provider and payer account.
    let scripted = stock::box_model();
    let mut models = [(1, SOL, LOW), (2, OPUS, HIGH)].map(|(number, name, effort)| engine::Model {
        endpoint: number,
        provider: number,
        name: name.into(),
        effort: Some(effort.into()),
        efforts: Box::new([LOW.into(), HIGH.into()]),
        ..scripted.clone()
    });
    models[1].speeds = Box::new([jig_domain_core::Speed {
        name: ULTRAFAST.into(),
        also: Box::new([]),
        input_price: scripted.input_price,
        cached_price: scripted.cached_price,
        cache_write_price: scripted.cache_write_price,
        output_price: scripted.output_price,
    }]);
    let catalogue = models.each_ref().map(|model| settings::CatalogueModel {
        first_read: None,
        number: model.provider,
        model: model.clone(),
        shown: None,
        description: None,
        picker: true,
        withdrawn: false,
        source: settings::ModelSource::Stock,
        estimated: false,
    });
    let defaults = temper_engine_service_stock::stock::with_models(
        Box::new(catalogue),
        temper_engine_domain_world::forge_routes::box_limits().tasks.result_bytes,
    );
    let mut world = work::unadopted().with_settings_owner_configured(&user_key(1, SIGNED_IN_OWNER), |config| {
        config.core.defaults.charters = defaults.charters;
        if bind_to_reviewer {
            // The stock reviewer is Sol-first, unlike stock chat
            // (temper/docs/design/protocol/configuration/stock.md, 8).
            let reviewer = config
                .core
                .defaults
                .charters
                .iter_mut()
                .find(|row| row.name.as_deref() == Some(b"reviewer"))
                .expect("stock reviewer charter");
            assert_eq!(reviewer.policy.model.name.as_ref(), SOL);
            // A copy chat needs write access to its branch.
            reviewer.policy.modify = true;
        }
        if let Some(main) = template_choice {
            let chat = config
                .core
                .defaults
                .templates
                .iter_mut()
                .find(|row| row.number == CHAT_TEMPLATE)
                .expect("chat template");
            chat.llm =
                Some(tasks::LlmChoice { account: None, main: Some(main), subagents: Some(Box::new([])), later: None });
        }
        let settings = &mut config.core.settings;
        let base = &settings.llm_providers.providers[0];
        settings.llm_providers.providers = Box::new([
            jig_domain_accounts::Provider { name: b"openai".as_slice().into(), ..base.clone() },
            jig_domain_accounts::Provider { number: 2, name: b"anthropic".as_slice().into(), ..base.clone() },
        ]);
        settings.endpoints = Box::new(models.each_ref().map(|model| EndpointFacts {
            number: model.endpoint,
            direct: Box::new([model.provider]),
            providers: Box::new([model.provider]),
            dialect: model.dialect,
            program: None,
        }));
        settings.models = Box::new(models.clone());
        config.core.defaults.providers = jig_test_profile::fixtures::provider_references(settings);
    });
    if second_opus_account {
        add_second_opus_account(&mut world, models[1].provider);
    }
    let mut files = Vec::new();
    if let Some(ways) = ways {
        files.push((b".temper/ways.toml".as_slice(), ways));
        let chat: &[u8] = if bind_to_reviewer {
            b"+++\nsettings = 'reviewer'\n+++\nRead the code before giving advice.\n"
        } else {
            b"Read the code before giving advice.\n"
        };
        files.push((b".temper/charters/chat.md".as_slice(), chat));
        files.extend_from_slice(&REPORT_GOAL[1..]);
    }
    let mut world = work::method_world(world, &files);
    if usable {
        let mut bounds = jig_test_profile::fixtures::bounds();
        // Match a stock worker's run bounds, with both scripted endpoints connected.
        bounds.turns = 800;
        bounds.time = Duration::from_secs(28_800);
        bounds.endpoints = Box::new(models.each_ref().map(|model| EndpointBound {
            endpoint: model.endpoint,
            window: model.window,
            output: model.output,
        }));
        world.send(protocol::hello_with(CHANNEL, 0, 2, bounds, Box::new([])));
        world.oracle_settle();
    }
    world
}

fn add_second_opus_account(world: &mut World, provider: u32) {
    let rows = [
        Stored::Account {
            number: SECOND_OPUS_ACCOUNT,
            provider,
            holder: accounts::Holder::Deployment,
            place: 2,
            uses: None,
            subject: Box::new([]),
            display: Box::new([]),
            list: None,
        },
        Stored::Source {
            number: SECOND_OPUS_SOURCE,
            account: SECOND_OPUS_ACCOUNT,
            place: 0,
            kind: accounts::Kind::Key,
            name: Box::new([]),
            held: None,
        },
        Stored::Next { number: SECOND_OPUS_SOURCE + 1 },
    ];
    world.store.seed(Box::new(rows.map(|row| engine::Record::Core(Record::Accounts(row)))), Box::new([]));
}

fn me(world: &mut World) -> documents::FrameProjectRole {
    let reads::Answer::Document(document) = world.party_read(reads::Read::Frame) else { panic!("party frame") };
    let documents::Document::Frame(frame) = *document else { panic!("frame document") };
    frame.projects.into_boxed().into_iter().find(|row| row.project == PROJECT).expect("the person's project")
}

fn preview(project: &documents::FrameProjectRole) -> Option<tasks::ModelEffort> {
    project.defaults.iter().find(|(template, _)| *template == CHAT_TEMPLATE).and_then(|(_, choice)| choice.main)
}

fn start(world: &mut World, llm: Option<engine::WorkLlm>) -> u64 {
    let (task, _, ignored) =
        work::started(work::begin_chat(world, START_CHAT, engine::StartChat { llm, ..chat_request() }), b"chat");
    assert!(ignored.is_empty(), "{ignored:?}");
    task
}

fn selection(world: &World, task: u64) -> Option<tasks::ModelEffort> {
    live_task(world, task).llm().and_then(|choice| choice.main)
}

fn assert_run_model(world: &mut World, task: u64, name: &[u8], effort: &[u8], speed: Option<&[u8]>) {
    let run = assigned(world, task);
    let model = &run.run.policy.model;
    assert_eq!((model.name.as_ref(), model.effort.as_deref(), model.speed.as_deref()), (name, Some(effort), speed));
}

#[test]
fn a_copy_chat_starts_on_its_persons_preview() {
    for ways in [None, Some(PROJECT_WAYS), Some(CHAT_WAY)] {
        let mut world = chat_world(ways, true, None);
        let project = me(&mut world);
        let task = start(&mut world, None);
        let offered: Vec<_> = project.offer.iter().map(|offered| offered.model).collect();
        assert_eq!(offered, [SOL_LOW.model, OPUS_HIGH.model]);
        assert_eq!(preview(&project), Some(OPUS_HIGH));
        assert_eq!(selection(&world, task), Some(OPUS_HIGH));
        assert_run_model(&mut world, task, OPUS, HIGH, None);
        world.oracle_settle();
    }
}

#[test]
fn a_copy_chat_starts_on_its_projects_bound_template_preview() {
    let mut world = configured_chat_world(Some(PROJECT_WAYS), true, None, true, false);
    let project = me(&mut world);
    let offered: Vec<_> = project.offer.iter().map(|offered| offered.model).collect();
    assert_eq!(offered, [SOL_LOW.model, OPUS_HIGH.model]);
    assert_eq!(preview(&project), Some(SOL_LOW));

    let task = start(&mut world, None);
    assert_eq!(selection(&world, task), Some(SOL_LOW));
    assert_run_model(&mut world, task, SOL, LOW, None);
    world.oracle_settle();
}

#[test]
fn a_copy_chat_keeps_the_previews_named_effort_and_speed() {
    let low = tasks::ModelEffort {
        effort: SOL_LOW.effort,
        speed: Some(skein_lib::Name::from_checked(ULTRAFAST).expect("fixture speed")),
        ..OPUS_HIGH
    };
    let mut world = chat_world(None, true, Some(low));
    let project = me(&mut world);
    let task = start(&mut world, None);
    assert_eq!(preview(&project), Some(low));
    assert_eq!(selection(&world, task), Some(low));
    assert_run_model(&mut world, task, OPUS, LOW, Some(ULTRAFAST));
    world.oracle_settle();
}

#[test]
fn a_copy_chat_keeps_the_persons_named_model() {
    let mut world = chat_world(None, true, None);
    let task = start(
        &mut world,
        Some(engine::WorkLlm { model: Some(SOL.into()), effort: Some(LOW.into()), speed: None, account: None }),
    );
    assert_eq!(selection(&world, task), Some(SOL_LOW));
    assert_run_model(&mut world, task, SOL, LOW, None);
    world.oracle_settle();
}

fn offered_accounts(project: &documents::FrameProjectRole, model: u8) -> &[u32] {
    project.offer.iter().find(|row| row.model == model).expect("model in me").accounts.as_slice()
}

fn assert_account(world: &mut World, task: u64, preference: Option<u32>, taken: u32) {
    let row = live_task(world, task);
    assert_eq!(row.llm().and_then(|choice| choice.account), preference);
    let first = assigned(world, task);
    assert_eq!(first.run.accounts.first().expect("main account").account, taken);
}

#[test]
fn a_copy_chat_claims_its_named_account() {
    let mut world = configured_chat_world(None, true, None, false, true);
    let project = me(&mut world);
    assert_eq!(offered_accounts(&project, OPUS_HIGH.model), [FIRST_OPUS_ACCOUNT, SECOND_OPUS_ACCOUNT]);

    let llm = engine::WorkLlm {
        model: Some(OPUS.into()),
        effort: Some(HIGH.into()),
        speed: None,
        account: Some(SECOND_OPUS_ACCOUNT),
    };
    let task = start(&mut world, Some(llm));
    assert_eq!(selection(&world, task), Some(OPUS_HIGH));
    assert_account(&mut world, task, Some(SECOND_OPUS_ACCOUNT), SECOND_OPUS_ACCOUNT);
    world.oracle_settle();
}

#[test]
fn a_copy_chat_reports_an_account_not_offered_for_its_model() {
    let mut world = configured_chat_world(None, true, None, false, true);
    let project = me(&mut world);
    assert_eq!(offered_accounts(&project, SOL_LOW.model), [SOL_ACCOUNT]);
    assert_eq!(offered_accounts(&project, OPUS_HIGH.model), [FIRST_OPUS_ACCOUNT, SECOND_OPUS_ACCOUNT]);

    let llm = Some(engine::WorkLlm {
        model: Some(OPUS.into()),
        effort: Some(HIGH.into()),
        speed: None,
        account: Some(SOL_ACCOUNT),
    });
    let (task, _, ignored) =
        work::started(work::begin_chat(&mut world, START_CHAT, engine::StartChat { llm, ..chat_request() }), b"chat");
    assert_eq!(ignored.iter().map(Box::as_ref).collect::<Vec<_>>(), [b"account 0: not offered for the starting model"]);
    assert_eq!(selection(&world, task), Some(OPUS_HIGH));
    assert_account(&mut world, task, None, FIRST_OPUS_ACCOUNT);
    world.oracle_settle();
}

#[test]
fn a_copy_chat_with_an_account_but_no_model_uses_its_preview() {
    let mut world = configured_chat_world(Some(CHAT_WAY), true, None, false, true);
    let project = me(&mut world);
    assert_eq!(preview(&project), Some(OPUS_HIGH));
    let llm = engine::WorkLlm { model: None, effort: None, speed: None, account: Some(SECOND_OPUS_ACCOUNT) };
    let task = start(&mut world, Some(llm));
    assert_eq!(selection(&world, task), Some(OPUS_HIGH));
    assert_account(&mut world, task, Some(SECOND_OPUS_ACCOUNT), SECOND_OPUS_ACCOUNT);
    world.oracle_settle();
}

#[test]
fn a_work_start_checks_its_account_against_its_resolved_model() {
    for (model, account, preference, taken, run_model, notice) in [
        (Some(OPUS), SECOND_OPUS_ACCOUNT, Some(SECOND_OPUS_ACCOUNT), SECOND_OPUS_ACCOUNT, OPUS, None),
        (None, SECOND_OPUS_ACCOUNT, Some(SECOND_OPUS_ACCOUNT), SECOND_OPUS_ACCOUNT, OPUS, None),
        (None, SOL_ACCOUNT, Some(SOL_ACCOUNT), SOL_ACCOUNT, SOL, None),
        (
            Some(OPUS),
            SOL_ACCOUNT,
            None,
            FIRST_OPUS_ACCOUNT,
            OPUS,
            Some(b"account 0: not offered for the starting model".as_slice()),
        ),
        (None, 99, None, FIRST_OPUS_ACCOUNT, OPUS, Some(b"account 99: not offered for the starting model")),
    ] {
        let mut world = configured_chat_world(Some(PROJECT_WAYS), true, None, false, true);
        let request = engine::StartWork {
            llm: Some(engine::WorkLlm {
                model: model.map(Box::from),
                effort: None,
                speed: None,
                account: Some(account),
            }),
            ..work::call(Some(b"goal"))
        };
        let (task, _, ignored) = work::started(work::start(&mut world, START_CHAT, request), b"goal");
        assert_eq!(ignored.iter().map(Box::as_ref).collect::<Vec<_>>(), notice.as_slice());
        let expected =
            tasks::LlmChoice { account: preference, main: model.map(|_| OPUS_HIGH), subagents: None, later: None };
        assert_eq!(live_task(&world, task).llm(), tasks::LlmChoice::normalized(Some(expected)).as_ref());
        assert_account(&mut world, task, preference, taken);
        assert_eq!(assigned(&mut world, task).run.policy.model.name.as_ref(), run_model);
        world.oracle_settle();
    }
}

#[test]
fn a_copy_chat_without_a_preview_names_no_choice() {
    let mut world = chat_world(None, false, None);
    let project = me(&mut world);
    let task = start(&mut world, None);
    assert_eq!((preview(&project), selection(&world, task)), (None, None));
    world.oracle_settle();
}
