//! Hello refusals retain the live settings' shortfall (protocol/cluster.md, 3).
use jig_domain_core::{documents, reads, settings as s};
use jig_domain_fleet::{AgentShortfall, Figures, HelloRefusal, HelloRefused};
use skein_lib::{ReplyTo, Token};
use temper_engine_domain::{Delivery, Event, PartyInput};
use temper_engine_domain_world::{budget, direct::Driver, protocol, store::Store, walking};

#[test]
fn a_charter_set_after_start_refuses_with_its_new_figures() {
    let mut driver = Driver::new(Store::new());
    driver.settle();
    driver.sign_in();
    driver.settle();
    let mut charter = walking::charter();
    charter.policy.turns = 9;
    driver.send(Event::Party({
        let change = Box::new(s::Change {
            against: 1,
            items: Box::new([s::Item {
                setting: s::Setting::Charter(1),
                edit: s::Edit::Set(s::Value::Charter(Box::new(charter))),
            }]),
            running: s::Running::Stays,
        });
        PartyInput::Act {
            act: Box::new(jig_domain_contract::ops::Act::one(
                jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(20)),
                    sign_in: driver.session(),
                    key: [20; 16],
                },
                jig_domain_contract::requests::ApplicationScope::Deployment,
                jig_domain_contract::ops::Op::ChangeSettings {
                    against: change.against,
                    digest: [20; 32],
                    projects: jig_domain_core::settings::application::projects(&change.items),
                },
            )),
            carrying: Some(jig_domain_core::Carrying::Settings(change)),
            models: Box::new([]),
            kinds: Box::default(),
        }
    }));
    driver.settle();
    assert!(
        driver.delivered.iter().any(|delivery| matches!(
            delivery,
            Delivery::WebReply {
                reply: jig_domain_people::Reply::Outcome(jig_domain_people::Outcome::SettingsChanged { revision: 2 }),
                ..
            }
        )),
        "the new charter was committed after startup"
    );
    driver.send(protocol::hello(Token::new(7), Box::new([])));
    driver.settle();
    let refusal = driver.delivered.iter().find_map(|delivery| match delivery {
        Delivery::Refuse { channel, hello } if *channel == Token::new(7) => Some(*hello),
        _ => None,
    });
    assert_eq!(
        refusal,
        Some(Some(HelloRefused {
            why: HelloRefusal::Agent { why: AgentShortfall::Turns { charter: 1 } },
            figures: Some(Figures { required: 9, offered: 8 }),
        }))
    );
    assert!(!driver.stopped);
}

#[test]
fn a_worker_with_less_output_runs_the_catalogue_model() {
    // Same window, different outputs, as in domain/agent/charter.md, 5.
    const WINDOW: u32 = 1_048_576;
    const CATALOGUE_OUTPUT: u32 = 128_000;
    const AGENT_OUTPUT: u32 = 48_000;
    // Per-million rates keep the fixture's existing budget adequate at this window.
    const PRICE_UNIT: u32 = 1_000_000;
    const WORKER: Token = Token::new(7);
    const PROJECT: u32 = 1;
    const ASK: u8 = 21;
    const REPORT: &[u8] = b"The requested run finished.";

    let configuration = || {
        let mut config = walking::config(91);
        let model = &mut config.core.defaults.charters[0].policy.model;
        model.window = WINDOW;
        model.output = CATALOGUE_OUTPUT;
        model.price_unit = PRICE_UNIT;
        config.core.settings.models[0] = model.clone();
        config
    };
    let mut driver = Driver::configured(Store::new(), [configuration(), configuration()], &walking::limits());
    driver.settle();
    let mut bounds = protocol::bounds();
    bounds.endpoints[0].window = WINDOW;
    bounds.endpoints[0].output = AGENT_OUTPUT;
    driver.send(protocol::hello_with(WORKER, 0, 1, bounds, Box::new([])));
    driver.sign_in();
    driver.settle();
    let ask = walking::as_report(driver.chat_ask(PROJECT, b"Report the result."));
    budget::ask_person(&mut driver, ASK, ask);
    let (channel, run) = driver
        .delivered
        .iter()
        .find_map(|delivery| match delivery {
            Delivery::Assigned { channel, assignment } => Some((*channel, assignment.clone())),
            _ => None,
        })
        .expect("the only worker receives the assignment from its first hello");
    let model = &run.run.policy.model;
    assert_eq!((channel, model.endpoint, model.output), (WORKER, 1, CATALOGUE_OUTPUT));
    assert!(!driver.delivered.iter().any(|d| matches!(d, Delivery::Refuse { channel: WORKER, .. })));

    driver.send(protocol::turn(WORKER, run.task, run.attempt, 1, 0, None, REPORT));
    driver.settle();
    budget::report(&mut driver, &run, REPORT);
    let answer = budget::read(&mut driver, reads::Read::Task { task: run.task });
    let reads::Answer::Ended(ended) = answer else { panic!("expected a finished task: {answer:?}") };
    let reads::EndedValue::Task { result, .. } = ended.value else { panic!("expected a task receipt") };
    let documents::Ending::Done(documents::ResultValue::Report(words)) = result.ending else {
        panic!("expected a successful report: {:?}", result.ending)
    };
    assert_eq!(words.bytes.as_ref(), REPORT);
}
