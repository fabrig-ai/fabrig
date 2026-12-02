//! A worker's model call goes through the engine to an encodable link answer.
use jig_domain_core::{self as core, settings};
use jig_domain_host::{LinkDown, LinkUp, ModelAnswer};
use skein_lib::{List, ReplyTo, Token};
use smith_domain_run::charter::{Endpoint, Llm};
use smith_protocol_translate::{Endpoints, decode_llm};
use temper_engine_domain as engine;
use temper_engine_domain_world::{direct::Driver, fixtures::FIRST_LLM_SOURCE, protocol, store::Store, walking};
use temper_engine_service_vocabulary::assignment;

const CHANNEL: Token = Token::new(7);
const NAME: &[u8] = b"research";
const CALL: &[u8] = b"start-research";

fn config() -> engine::Config {
    let mut config = walking::config(191);
    let main = config.core.settings.models[0].clone();
    let research = core::Model { name: NAME.into(), window: 768, output: 256, output_price: 2, ..main.clone() };
    config.core.defaults.charters[0].rest = true;
    config.core.defaults.models = [(1, main.clone()), (2, research.clone())]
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

fn start() -> (Driver, engine::Assignment) {
    let mut driver = Driver::configured(Store::new(), [config(), config()], &walking::limits());
    let mut event = protocol::hello(CHANNEL, Box::new([]));
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello, .. }, .. }) = &mut event
    else {
        unreachable!("worker hello fixture");
    };
    hello.models = true;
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
    let started = driver.last_assignment();
    (driver, started)
}

#[test]
fn a_worker_gets_the_llm_for_a_model_beyond_its_charter() {
    let (mut driver, started) = start();
    assert_eq!(started.run.carried_models, core::CarriedModels::Named { omitted: 1, more: true });
    let (run, attempt) = (Token::new(started.task), Token::new(started.attempt));
    let model = started.run.policy.alternatives.first().expect("the omitted model");
    assert_eq!(model.name.as_ref(), NAME);
    let encoding = assignment::Encoding {
        limits: temper_protocol_worker_wire::v1::CEILINGS,
        endpoints: Endpoints::new(List::from_boxed(Box::new([smith_protocol_translate::Endpoint {
            number: 1,
            dialect: 3,
            name: b"scripted-endpoint".as_slice().into(),
        }]))),
        deployment: [31; 16],
        charter_bytes: assignment::WORKER_CHARTER_BYTES,
        reply_bytes: 4096,
        forge_reads: temper_engine_smith::ForgeReadBounds::STOCK,
    };
    driver.send(protocol::up(
        CHANNEL,
        LinkUp::Model { run, attempt, call: CALL.into(), model: NAME.into() },
        engine::Parts::none(),
    ));
    driver.pump();
    let engine::Delivery::ModelGiven { channel, given } = driver.delivered.pop().expect("worker answer") else {
        panic!("the engine gives the model");
    };
    assert_eq!(channel, CHANNEL);
    let reply = assignment::model_given(*given, &encoding);
    let LinkDown::ModelGiven { run: task, attempt: active, call, answer: ModelAnswer::Llm(bytes) } = reply else {
        panic!("model record for the worker: {reply:?}");
    };
    assert_eq!((task, active, call.as_ref()), (run, attempt, CALL));
    assert_eq!(
        decode_llm(&bytes, &encoding.endpoints).expect("worker can decode the model"),
        Llm {
            endpoint: Endpoint(1),
            dialect: 3,
            account: Some(FIRST_LLM_SOURCE),
            model: NAME.into(),
            effort: None,
            speed: None,
            window: 768,
            output: 256,
            prices: smith_domain_run::Prices { input: 1, cached: 1, cache_write: None, output: 2, unit: 1000 },
        }
    );
}
