//! Model offers across engine, wire and client link (jig/docs/design/client/domain/contract/documents.md, 1).
use super::fixtures;
use jig_client_domain::contract as c;
use jig_client_protocol_wire as w;
use jig_client_protocol_wire::Record as _;
use jig_domain_people::{
    ApplicationScope,
    operations::{Actor, Op},
};
use skein_lib::{List, Reader};

fn list<T, const N: usize>(items: [T; N]) -> List<T> {
    List::from_boxed(Box::new(items))
}

fn me_with_offer(model: w::MeModel, defaults: List<w::MeDefault>) -> w::Me {
    let limits = fixtures::client_limits();
    let mut frame = fixtures::frame_two_projects();
    frame.projects.get_mut(0).unwrap().left_out = 7;
    let frame = crate::translate::owner::frame(&frame, fixtures::SIGN_IN_EXPIRES, &[], limits.wire()).unwrap();
    let first = skein_codec::piece::split(&mut Reader::new(frame.projects.as_ref())).unwrap().unwrap();
    let mut project = w::MeProject::decode(limits.wire(), &mut Reader::new(&first)).unwrap();
    project.defaults = defaults;
    project.models = list([model]);
    let project = project;
    let mut encoded = skein_lib::Writer::new(
        usize::try_from(project.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    project.write(&jig_client_protocol_wire::CEILINGS, &mut encoded).unwrap();
    let encoded = encoded.finish();
    let mut pieces = skein_lib::Writer::new(encoded.len().checked_add(4).unwrap());
    skein_codec::piece::write(&mut pieces, &encoded).unwrap();
    let mut me = frame;
    me.projects = pieces.finish();
    let me = me;
    let mut encoded = skein_lib::Writer::new(
        usize::try_from(me.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    me.write(&jig_client_protocol_wire::CEILINGS, &mut encoded).unwrap();
    w::Me::decode(limits.wire(), &mut Reader::new(&encoded.finish())).unwrap()
}

#[test]
#[expect(clippy::too_many_lines, reason = "one round trip checks the offer and template preview together")]
fn model_offers_and_template_previews_cross_engine_wire_and_link_whole() {
    use crate as engine;
    let limits = fixtures::client_limits();
    for (populated, source) in [
        (false, jig_domain_core_vocabulary::settings::ModelSource::Stock),
        (true, jig_domain_core_vocabulary::settings::ModelSource::List),
        (true, jig_domain_core_vocabulary::settings::ModelSource::Person),
    ] {
        let effort = if populated { Some(b"high".as_slice().into()) } else { None };
        let model = jig_domain_core_vocabulary::Model {
            provider: 3,
            name: b"chosen".as_slice().into(),
            window: 8192,
            output: 1024,
            efforts: if populated {
                Box::new([b"low".as_slice().into(), b"high".as_slice().into()])
            } else {
                Box::new([])
            },
            effort,
            input_price: 2,
            cached_price: 1,
            output_price: 7,
            price_unit: 1000,
            speeds: if populated {
                Box::new([
                    jig_domain_core_vocabulary::Speed {
                        name: b"fast".as_slice().into(),
                        also: Box::new([b"priority".as_slice().into()]),
                        input_price: 4,
                        cached_price: 2,
                        cache_write_price: Some(6),
                        output_price: 14,
                    },
                    jig_domain_core_vocabulary::Speed {
                        name: b"ultrafast".as_slice().into(),
                        also: Box::new([]),
                        input_price: 8,
                        cached_price: 4,
                        cache_write_price: None,
                        output_price: 28,
                    },
                ])
            } else {
                Box::new([])
            },
            speed: if populated { Some(b"fast".as_slice().into()) } else { None },
            ..jig_domain_core_vocabulary::Model::hole()
        };
        let catalogue = engine::translate::llm::catalogue(&[jig_domain_core_vocabulary::settings::CatalogueModel {
            number: 1,
            model,
            shown: if populated { Some(b"Shown model".as_slice().into()) } else { None },
            description: None,
            picker: !populated,
            withdrawn: false,
            source,
            estimated: populated,
            first_read: None,
        }]);
        let wire = engine::translate::llm::models(
            &[jig_domain_core_vocabulary::Offered { model: 0, accounts: List::with_capacity(0) }],
            &catalogue,
        )
        .unwrap();
        let mut wire = wire.get(0).unwrap().clone();
        assert!(wire.accounts.is_empty(), "surface leaves accounts empty");
        wire.accounts = if populated { list([42, 7]) } else { List::with_capacity(0) };
        let mut defaults = List::with_capacity(1);
        let preview = jig_domain_tasks::LlmChoice {
            later: None,
            account: None,
            main: Some(jig_domain_tasks::ModelEffort {
                model: 0,
                effort: if populated { Some(1) } else { None },
                speed: None,
            }),
            subagents: if populated {
                Some(Box::new([jig_domain_tasks::ModelEffort { model: 0, effort: Some(0), speed: None }]))
            } else {
                Some(Box::new([]))
            },
        };
        let choice = engine::translate::llm::choice(Some(&preview), &catalogue).unwrap().unwrap();
        defaults.push(w::MeDefault { template: 9, choice }).unwrap();
        let decoded =
            jig_client_protocol_link::translate::documents::frame(me_with_offer(wire, defaults), &limits).unwrap();
        let project = decoded.projects.get(0).unwrap();
        assert_eq!(project.left_out, 7);
        let text = |bytes: &[u8]| c::Text::new(bytes.into(), 4096).unwrap();
        assert_eq!(
            project.models.get(0).unwrap(),
            &c::MeModel {
                new_until: None,
                number: 1,
                source: match source {
                    jig_domain_core_vocabulary::settings::ModelSource::Stock => c::ModelSource::Stock,
                    jig_domain_core_vocabulary::settings::ModelSource::List => c::ModelSource::List,
                    jig_domain_core_vocabulary::settings::ModelSource::Person => c::ModelSource::Person,
                },
                estimated: populated,
                name: text(b"chosen"),
                provider: Some(3),
                window: 8192,
                output: 1024,
                efforts: if populated { list([text(b"low"), text(b"high")]) } else { List::with_capacity(0) },
                effort: if populated { Some(text(b"high")) } else { None },
                prices: c::ModelPrices { input: 2, cached: 1, cache_write: None, output: 7, unit: 1000 },
                description: None,
                shown: if populated { Some(text(b"Shown model")) } else { None },
                accounts: if populated { list([42, 7]) } else { List::with_capacity(0) },
                picker: !populated,
                speeds: if populated {
                    list([
                        c::SettingSpeed {
                            name: text(b"fast"),
                            also: list([text(b"priority")]),
                            input_price: 4,
                            cached_price: 2,
                            cache_write_price: Some(6),
                            output_price: 14,
                        },
                        c::SettingSpeed {
                            name: text(b"ultrafast"),
                            also: List::with_capacity(0),
                            input_price: 8,
                            cached_price: 4,
                            cache_write_price: None,
                            output_price: 28,
                        },
                    ])
                } else {
                    List::with_capacity(0)
                },
                speed: if populated { Some(text(b"fast")) } else { None },
            }
        );
        assert_eq!(
            project.defaults.get(0).unwrap(),
            &c::MeDefault {
                template: 9,
                choice: c::LlmChoice {
                    later: None,
                    account: None,
                    main: Some(c::ModelEffort {
                        model: text(b"chosen"),
                        effort: if populated { Some(text(b"high")) } else { None },
                        speed: None,
                    }),
                    subagents: Some(if populated {
                        list([c::ModelEffort { model: text(b"chosen"), effort: Some(text(b"low")), speed: None }])
                    } else {
                        List::with_capacity(0)
                    }),
                }
            }
        );
    }
}

#[test]
fn model_acts_cross_link_and_wire_with_their_keyed_digest() {
    use crate::{Message, Request};
    use jig_domain_core_vocabulary::settings::catalogue::ModelAct;
    use jig_domain_people as p;
    let limits = fixtures::client_limits();
    for ask in [
        c::Ask::ChangeModel(c::ChangeModel { act: c::ModelAct::Picker { number: 37, on: false } }),
        c::Ask::ChangeModel(c::ChangeModel {
            act: c::ModelAct::Add { provider: 3, name: c::Text::new(b"named:model".as_slice().into(), 4096).unwrap() },
        }),
        c::Ask::ReadLists { provider: 3 },
    ] {
        let wire = jig_client_protocol_link::translate::asks::ask(&ask, limits.wire()).unwrap();
        let encoded = fixtures::encode_ask(&wire);
        let decoded = w::Ask::decode(limits.wire(), &mut Reader::new(&encoded)).unwrap();
        let restored = if let w::Ask::ReadLists(row) = decoded {
            c::Ask::ReadLists { provider: row.provider }
        } else {
            let w::Ask::ChangeModel(row) = decoded else { panic!("model request") };
            c::Ask::ChangeModel(
                jig_client_protocol_link::translate::settings::restore_change_model(&row, &limits).unwrap(),
            )
        };
        assert_eq!(restored, ask);
        let digest: [u8; 32] = crate::sign_in::digest(&encoded).expose().try_into().unwrap();
        let keyed = w::Keyed {
            key: [5; 16],
            owner: w::Owner::Jig,
            version: jig_client_protocol_wire::VERSION,
            request: encoded.clone(),
            value: None,
        };
        let mut bytes = skein_lib::Writer::new(
            usize::try_from(keyed.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
        );
        keyed.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).unwrap();
        let mut exchange = fixtures::Exchange::new();
        exchange.send(Message::Request(bytes.finish()));
        exchange.authenticate();
        let Some(Request::Party(event)) = exchange.out.pop() else { panic!("core entrance") };
        let jig_domain_core_vocabulary::engine::party::In::Act { act, carrying, models } = *event else {
            panic!("party act")
        };
        let Actor::Party { sign_in, key, .. } = act.by else { panic!("party actor") };
        assert!(!act.compound);
        assert!(models.is_empty());
        let [op] = act.ops.as_slice() else { panic!("single operation") };
        match (ask, act.scope, op, carrying) {
            (
                c::Ask::ReadLists { provider },
                ApplicationScope::Own,
                Op::AccountChange { holder, change: p::AccountChange::ReadLists { provider: got } },
                None,
            ) => {
                assert_eq!((sign_in, key, *holder, *got), (41, [5; 16], p::AccountHolder::Own, provider));
                assert_eq!(encoded.as_ref(), &[33, 0, 0, 0, 3]);
                assert_eq!(digest, skein_lib::sha256::digest(&[33, 0, 0, 0, 3]));
                for count in [0, u32::MAX] {
                    let answer = crate::translate::answers::answer(
                        &p::Reply::Outcome(p::Outcome::AccountReading { count }),
                        &[],
                        limits.wire(),
                    )
                    .unwrap();
                    assert_eq!(
                        jig_client_protocol_link::translate::answers::answer(answer, &limits).unwrap(),
                        c::Answer::Done(c::Outcome::Account(c::AccountAnswer::Reading { count }))
                    );
                }
            }
            (
                c::Ask::ChangeModel(c::ChangeModel { act: c::ModelAct::Picker { number, on } }),
                ApplicationScope::Deployment,
                Op::ChangeSettings { against: 0, digest: got, projects },
                Some(jig_domain_core_vocabulary::Carrying::Model(ModelAct::Picker { number: set, on: value })),
            ) => {
                assert!(projects.is_empty());
                assert_eq!((sign_in, key, *got, number, on), (41, [5; 16], digest, set, value));
            }
            (
                c::Ask::ChangeModel(c::ChangeModel { act: c::ModelAct::Add { provider, name } }),
                ApplicationScope::Deployment,
                Op::ChangeSettings { against: 0, digest: got, projects },
                Some(jig_domain_core_vocabulary::Carrying::Model(ModelAct::Add { provider: set, name: added })),
            ) => {
                assert!(projects.is_empty());
                assert_eq!((sign_in, key, *got, provider, name.bytes()), (41, [5; 16], digest, set, added.as_ref()));
            }
            other => panic!("changed model request: {other:?}"),
        }
        assert!(exchange.out.is_empty());
    }
}
