use jig_domain_core::reads::{Answer, Read};
use skein_lib::{ReplyTo, Token};
use temper_engine_domain::{Delivery, Event, PartyInput};
use temper_engine_domain_world::{direct::Driver, store::Store, walking};
const DOCUMENT_READ: Token = Token::new(7);
const ROWS: &[(u32, u32)] = &[(1, 1), (2, 2)];

#[test]
fn configured_document_rows_reach_the_cores_limits() {
    for &(rows, expected) in ROWS {
        let mut jig = jig_protocol_config_fixtures::small();
        jig.core.documents.rows = rows;
        let own = temper_limits_fixtures::small();
        let configured = temper_engine_service_vocabulary::limits::engine(&jig, &own).expect("configured root bounds");
        let mut limits = walking::limits();
        limits.documents = configured.documents;
        let mut driver = Driver::configured(Store::new(), [walking::config(91), walking::config(91)], &limits);
        advance(&mut driver);
        driver.sign_in();
        advance(&mut driver);
        for key in [31, 32] {
            driver.send(Event::Party(PartyInput::Act {
                act: Box::new({
                    let intent = chat();
                    jig_domain_contract::ops::Act {
                        by: jig_domain_contract::ops::Actor::Party {
                            reply: ReplyTo::new(Token::new(u64::from(key))),
                            sign_in: driver.session(),
                            key: [key; 16],
                        },
                        scope: intent.scope,
                        ops: intent.ops,
                        compound: intent.compound,
                    }
                }),
                carrying: None,
                models: Box::new([]),
                kinds: Box::new([]),
            }));
            advance(&mut driver);
        }
        driver.send(Event::Party(PartyInput::Read {
            reply_to: ReplyTo::new(DOCUMENT_READ),
            sign_in: driver.session(),
            read: Box::new(Read::Tasks { query: jig_test_profile::fixtures::own_tasks(), live: None, ended: None }),
        }));
        advance(&mut driver);
        let document = driver.delivered.iter().find_map(|delivery| {
            let Delivery::Read { reply, answer } = delivery else { return None };
            (*reply == ReplyTo::new(DOCUMENT_READ)).then_some(answer)
        });
        let Some(Answer::Tasks(page)) = document else { panic!("rows {rows}: conversation page") };
        assert_eq!(page.live.len(), expected, "rows {rows}: core builds the configured number of document rows");
    }
}

fn chat() -> jig_domain_people::PartyIntent {
    let intent = walking::chat(1, b"hello");
    let project = intent.project();
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(mut batch) }) =
        intent.ops.into_boxed().into_iter().next()
    else {
        unreachable!()
    };
    batch[0].budget = jig_domain_people::Budget::AsAllowed { cap: Some(200) };
    jig_domain_people::PartyIntent::one(
        jig_domain_contract::requests::ApplicationScope::Project(project),
        jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) },
    )
}

fn advance(driver: &mut Driver) {
    for _ in 0..40 {
        driver.advance(true);
    }
}
