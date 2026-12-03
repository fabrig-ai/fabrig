//! A stale client's filled design-session request against the stock settings.
use jig_domain_core::{documents::Document, reads, settings::Setting};
use jig_domain_people as people;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain::{Delivery, Event, PartyInput};
use temper_engine_domain_world::{direct::Driver, store::Store, walking};

#[test]
fn stock_refuses_a_stale_design_session_without_making_a_task() {
    const PROJECT: u32 = 1;
    const CREATE: ReplyTo = ReplyTo::new(Token::new(71));
    const SETTINGS: ReplyTo = ReplyTo::new(Token::new(72));
    let limits = super::settings::stock_limits();
    let mut config = super::settings::stock_config();
    config.core.seed_projects = walking::config(91).core.seed_projects;
    config.core.seed_projects[0].policy = config.core.defaults.policies.get(&1).expect("stock policy").clone();
    config.core.owners[0].project = PROJECT;
    let budget = config.core.seed_projects[0].policy.policy.period_spend;
    let bootstrap = temper_engine_domain_world::oracle::config::copy(&config);
    let mut driver = Driver::configured(Store::with_limits(&limits), [bootstrap, config], &limits);
    driver.period_sent = true;
    driver.settle();
    driver.send(Event::Party(PartyInput::Period { project: PROJECT, period: 1, budget, next: None }));
    driver.settle();
    driver.sign_in();
    driver.settle();

    // Jig's Create carries the filled shape, not the template number. A client
    // holding the old template 6 fills a chat with executor 12 and chat label 1.
    let mut intent = driver.chat_ask(PROJECT, b"Help design the work");
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) }) =
        intent.ops.get_mut(0)
    else {
        panic!("a chat starts through Create");
    };
    batch[0].executor = people::TaskExecutor::Agent { charter: 12 };
    batch[0].label = 1;
    batch[0].flags.ended_by = people::EndedBy::Requester;
    batch[0].wake = None;
    batch[0].budget = people::Budget::AsAllowed { cap: Some(100) };
    // This chat asks for no resources or delegates.
    batch[0].authority.grants = Box::new([]);
    batch[0].authority.delegation = people::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    batch[0].contract = people::Contract::Report { words: limits.tasks.result_bytes };
    let before = driver.store.header().tasks;
    driver.send(Event::Party(PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act {
            by: jig_domain_contract::ops::Actor::Party { reply: CREATE, sign_in: driver.session(), key: [71; 16] },
            scope: intent.scope,
            ops: intent.ops,
            compound: intent.compound,
        }),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    driver.settle();
    let answer = driver.delivered.iter().find_map(|entry| match entry {
        Delivery::WebReply { to, reply } if *to == CREATE => Some(reply),
        _ => None,
    });
    let refusal = people::Reply::Outcome(people::Outcome::refused(people::Refusal::NotOffered));
    assert_eq!(answer, Some(&refusal), "Jig must refuse the retired shape as not offered");
    assert_eq!(driver.store.header().tasks, before, "no task number issued");

    driver.send(Event::Party(PartyInput::Read {
        reply_to: SETTINGS,
        sign_in: driver.session(),
        read: Box::new(reads::Read::Settings),
    }));
    driver.settle();
    let settings = driver
        .delivered
        .iter()
        .find_map(|entry| match entry {
            Delivery::Read { reply, answer: reads::Answer::Document(document) } if *reply == SETTINGS => {
                match document.as_ref() {
                    Document::Settings(settings) => Some(settings),
                    _ => None,
                }
            }
            _ => None,
        })
        .expect("settings inventory");
    for (setting, offered) in [
        (Setting::Template(1), true),
        (Setting::Template(4), false),
        (Setting::Template(5), true),
        (Setting::Template(6), false),
        (Setting::Charter(1), false),
        (Setting::Charter(12), false),
        (Setting::Charter(17), true),
    ] {
        assert_eq!(settings.settings.iter().any(|line| line.setting == setting), offered, "{setting:?}");
    }
}
