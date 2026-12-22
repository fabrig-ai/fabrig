//! A worker's model call goes through the engine to an encodable link answer.
use jig_domain_core::{self as core, settings};
use jig_domain_host::{LinkDown, LinkUp, ModelAnswer};
use jig_protocol_worker_agents::route;
use skein_fake_llm_domain::api::{Line, Part, Script};
use skein_lib::{List, ReplyTo, Token};
use smith_domain_run::charter::{Endpoint, Llm};
use smith_domain_run::{Answer, HostReply, ModelReply};
use smith_host_domain as host;
use smith_protocol_translate::{Endpoints, decode_llm};
use temper_engine_domain as engine;
use temper_engine_domain_world::observed_run::{ObservedRun, copy_charter};
use temper_engine_domain_world::{direct::Driver, fixtures::FIRST_LLM_SOURCE, protocol, store::Store, walking};
use temper_engine_service_vocabulary::assignment;

const CHANNEL: Token = Token::new(7);
const NAME: &[u8] = b"research";
const CALL: &[u8] = b"start-research";
const ENDPOINT_NAME: &[u8] = b"scripted-endpoint";
const RESEARCH: u32 = 2;
const SEED: u64 = 191;
// The two models leave room for their declarations while one maximum-cost
// completion fits in the chat's ordinary spend.
const MAIN_WINDOW: u32 = 16_384;
const RESEARCH_WINDOW: u32 = 12_288;
const RESEARCH_OUTPUT: u32 = 256;
const PRICE_UNIT: u32 = 1_000_000;
const SCRIPT_STEPS: u32 = 20_000;
const WITHDRAWN: &[u8] = b"model research is no longer offered";

fn config() -> engine::Config {
    let mut config = walking::config(SEED);
    config.charter_bindings.endpoints[0].name_bytes =
        u32::try_from(ENDPOINT_NAME.len()).expect("fixture endpoint name fits u32");
    let main = core::Model { window: MAIN_WINDOW, price_unit: PRICE_UNIT, ..config.core.settings.models[0].clone() };
    config.core.defaults.charters[0].policy.model = main.clone();
    let research = core::Model {
        name: NAME.into(),
        window: RESEARCH_WINDOW,
        output: RESEARCH_OUTPUT,
        output_price: 2,
        ..main.clone()
    };
    config.core.defaults.charters[0].rest = true;
    config.core.defaults.models = [(1, main.clone()), (RESEARCH, research.clone())]
        .into_iter()
        .map(|(number, model)| settings::CatalogueModel {
            number,
            model,
            shown: None,
            description: None,
            picker: true,
            withdrawn: false,
            source: settings::ModelSource::Stock,
            first_read: None,
            estimated: false,
        })
        .collect();
    config.core.settings.models = Box::new([main, research]);
    config
}

fn start() -> (Driver, ObservedRun) {
    let mut driver = Driver::configured(Store::new(), [config(), config()], &walking::limits());
    let mut event = protocol::hello(CHANNEL, Box::new([]));
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello, .. }, .. }) = &mut event
    else {
        unreachable!("worker hello fixture");
    };
    hello.models = true;
    hello.bounds.endpoints[0].window = MAIN_WINDOW;
    driver.send(event);
    driver.settle();
    driver.sign_in();
    driver.settle();
    let ask = driver.chat_ask(1, b"Ask a sub-agent to research");
    driver.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act {
            by: jig_domain_contract::ops::Actor::Party {
                reply: ReplyTo::new(Token::new(1001)),
                sign_in: driver.session(),
                key: [31; 16],
            },
            scope: ask.scope,
            ops: ask.ops,
            compound: ask.compound,
        }),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    driver.settle();
    let started = driver.last_run();
    (driver, started)
}

fn encoding() -> assignment::Encoding {
    assignment::Encoding {
        context_routes: assignment::ContextRoutes::configured(&[]),
        limits: temper_protocol_worker_wire::v1::CEILINGS,
        endpoints: Endpoints::new(List::from_boxed(Box::new([smith_protocol_translate::Endpoint {
            number: 1,
            dialect: 3,
            name: ENDPOINT_NAME.into(),
        }]))),
    }
}

#[test]
fn a_worker_gets_the_llm_for_a_model_beyond_its_charter() {
    let (mut driver, started) = start();
    assert_eq!(started.run.carried_models, core::CarriedModels::Named { omitted: 1, more: true });
    let (run, attempt) = (Token::new(started.task), Token::new(started.attempt));
    let model = started.run.policy.alternatives.first().expect("the omitted model");
    assert_eq!(model.name.as_ref(), NAME);
    let encoding = encoding();
    let reply = answer(&mut driver, LinkUp::Model { run, attempt, call: CALL.into(), model: NAME.into() }, &encoding);
    let LinkDown::ModelGiven { run: task, attempt: active, call, answer: ModelAnswer::Llm(bytes) } = reply else {
        panic!("model record for the worker: {reply:?}");
    };
    assert_eq!((task, active, call.as_ref()), (run, attempt, CALL));
    assert_eq!(
        decode_llm(&bytes, &encoding.endpoints).expect("worker can decode the model"),
        Llm {
            context_reference: None,
            endpoint: Endpoint(1),
            dialect: 3,
            account: Some(FIRST_LLM_SOURCE),
            model: NAME.into(),
            effort: None,
            speed: None,
            window: RESEARCH_WINDOW,
            output: RESEARCH_OUTPUT,
            prices: smith_domain_run::Prices { input: 1, cached: 1, cache_write: None, output: 2, unit: PRICE_UNIT },
        }
    );
}

fn answer(driver: &mut Driver, ask: LinkUp, encoding: &assignment::Encoding) -> LinkDown {
    driver.send(protocol::up(CHANNEL, ask, engine::Parts::none()));
    driver.pump();
    let (channel, down) = match driver.delivered.pop().expect("worker answer") {
        engine::Delivery::ModelGiven { channel, given } => (channel, assignment::model_given(*given, encoding)),
        engine::Delivery::Link { channel, down: down @ LinkDown::ModelGiven { .. } } => (channel, down),
        other => panic!("expected a model answer, got {other:?}"),
    };
    assert_eq!(channel, CHANNEL);
    down
}

fn turn(tool: &[u8], arguments: &[u8]) -> skein_fake_llm_domain::api::Turn {
    smith_agent_world::fixture::calls(Box::new([Line::Call { name: tool.into(), arguments: arguments.into() }]), 1)
}

fn agent(run: &ObservedRun) -> smith_agent_world::World {
    const PARENT: &[u8] = b"@model-parent";
    let scripts = Box::new([
        Script {
            pace: None,
            cue: PARENT.into(),
            turns: Box::new([
                turn(b"sub_agent", br#"{"brief":"@model-child","tools":[],"llm":"research"}"#),
                turn(b"finish", br#"{"report":"Done researching"}"#),
            ]),
        },
        Script {
            pace: None,
            cue: b"@model-child".as_slice().into(),
            turns: Box::new([smith_agent_world::fixture::says(
                Box::new([Line::Text { text: b"Research complete".as_slice().into() }]),
                1,
            )]),
        },
    ]);
    let mut settings = smith_agent_world::Settings::calm(SEED);
    let mut charter = copy_charter(run.charter());
    charter.instructions = PARENT.into();
    settings.endpoint = charter.llm.endpoint.0;
    settings.limits.run.host_tools = u32::try_from(charter.grants.host_tools.len()).expect("host tools");
    settings.limits.run.brief_sections = u32::try_from(charter.brief.sections.len()).expect("brief sections");
    let mut start = smith_agent_world::fixture::start(charter, true);
    start.activation = run.attempt;
    start.grants[0].name.account = FIRST_LLM_SOURCE;
    let mut agent = smith_agent_world::World::with_workspace_scripts_start(
        settings,
        temper_fake_checkout::Checkout::new(),
        scripts,
        smith_domain::Event::Start(start),
    );
    agent.enable_parent_host_calls();
    agent
}

/// Join Smith’s parent boundary to the engine link using the worker’s codecs.
fn model_for_child(withdraw: bool) -> (smith_agent_world::World, ModelAnswer) {
    let (mut driver, run) = start();
    let mut agent = agent(&run);
    if withdraw {
        super::settings::change(
            &mut driver,
            1,
            32,
            settings::Item { setting: settings::Setting::Model(RESEARCH), edit: settings::Edit::Removed },
        );
    }
    assert!(!agent.drive(SCRIPT_STEPS), "Smith waits for the lookup rather than ending: {:?}", agent.answer());
    let pending = agent.pending_model_calls();
    let [lookup] = pending.as_slice() else { panic!("Smith makes one model call: {pending:?}") };
    let name = host::CallName {
        activation: lookup.name.activation,
        completion: lookup.name.completion,
        position: lookup.name.position,
    };
    let name = route::encode_call_name(name, &smith_host_protocol_fixtures::small()).expect("bounded call name");
    let encoding = encoding();
    let link = LinkUp::Model {
        run: Token::new(run.task),
        attempt: Token::new(run.attempt),
        call: name.clone(),
        model: lookup.model.clone(),
    };
    let LinkDown::ModelGiven { run: task, attempt, call, answer } = answer(&mut driver, link, &encoding) else {
        panic!("the answer settles the agent's model lookup")
    };
    assert_eq!((task.raw(), attempt.raw(), call), (run.task, run.attempt, name));
    let reply = match &answer {
        ModelAnswer::Llm(bytes) => match route::decode_model(&lookup.model, bytes, &encoding.endpoints) {
            host::ModelReply::Llm(llm) => HostReply::Model(ModelReply::Llm(llm)),
            host::ModelReply::Refused(words) => HostReply::Model(ModelReply::Refused(words)),
        },
        ModelAnswer::Refused(words) => HostReply::Model(ModelReply::Refused(words.clone())),
        ModelAnswer::Busy => HostReply::Busy,
    };
    agent.return_host_reply(lookup.relay, reply).expect("settles the real agent's lookup");
    agent.run(SCRIPT_STEPS);
    (agent, answer)
}

#[test]
fn a_child_completes_on_a_model_beyond_its_charter() {
    let (agent, _) = model_for_child(false);
    let models: Vec<_> = agent.completions().iter().map(|completion| completion.model.as_ref()).collect();
    assert_eq!(models, [b"scripted".as_slice(), NAME, b"scripted".as_slice()]);
}

#[test]
fn a_withdrawn_model_is_refused_and_the_parent_finishes() {
    let (agent, answer) = model_for_child(true);
    assert_eq!(answer, ModelAnswer::Refused(WITHDRAWN.into()));
    assert!(matches!(agent.answer(), Answer::Accepted { .. }));
    let feedback: Vec<_> = agent
        .prompts()
        .iter()
        .flat_map(|query| &query.messages)
        .flat_map(|message| &message.parts)
        .filter_map(|part| match part {
            Part::ToolOutput { output, is_error: true, .. } => Some(output.as_ref()),
            _ => None,
        })
        .collect();
    assert_eq!(feedback, [b"refused reason=model\nmodel research: model research is no longer offered".as_slice()]);
}
