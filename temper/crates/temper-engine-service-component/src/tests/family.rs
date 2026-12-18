use super::fixtures;
use crate::family;
use jig_domain_people as people;
use jig_protocol_engine_clients as kit;
use skein_lib::{ReplyTo, Token};
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_engine_domain_forge as forge;
const REPLY: ReplyTo = ReplyTo::new(Token::new(19));
fn read_input(scope: people::ApplicationScope) -> kit::ToApplication {
    kit::ToApplication::Read {
        reply: REPLY,
        sign_in: 3,
        family: wire::FORGE,
        version: wire::CLIENT_VERSION,
        record: wire::reading(&w::Reading { read: w::Read::Playground }),
        scope,
        window: jig_domain_core::documents::Window { rows: 2, after: None },
    }
}

#[test]
fn the_deployment_read_stays_answered_before_any_party() {
    let service = fixtures::demo_service();
    let demo = service.engine.as_ref().unwrap().demo.as_ref().unwrap();
    let row =
        forge::Playground { state: forge::PlaygroundState::Running, forge: 1, project: Some(1), account: Some(1) };
    for deployment in [
        &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
        &family::Deployment { welcome: false, owned: true, program_login: None, push: None },
        &family::Deployment { welcome: true, owned: false, program_login: None, push: None },
        &family::Deployment { welcome: true, owned: true, program_login: None, push: Some([4; 65]) },
    ] {
        for (demo, playground) in [(None, None), (Some(demo), None), (None, Some(&row)), (Some(demo), Some(&row))] {
            let mut input = read_input(people::ApplicationScope::Deployment);
            if let kit::ToApplication::Read { record, sign_in, .. } = &mut input {
                *sign_in = 0;
                *record = wire::reading(&w::Reading { read: w::Read::Deployment });
            }
            let Err(answer) = family::to_root(
                &jig_protocol_config::Directories::working(),
                input,
                &fixtures::forge_table(&[]),
                demo,
                deployment,
                playground,
                &w::CEILINGS,
            ) else {
                panic!("deployment read answers directly")
            };
            let kit::Event::Application(kit::FromApplication::Read { reply, family, record }) = *answer else {
                panic!("deployment answer")
            };
            assert_eq!((reply, family), (REPLY, wire::FORGE));
            let answer = wire::decode_deployment_answer(&record.expect("every deployment answers"), &w::CEILINGS)
                .expect("deployment record");
            assert_eq!((answer.welcome, answer.owned), (deployment.welcome, deployment.owned));
            assert_eq!(answer.push, deployment.push);
        }
    }
}

fn deployment_facts(service: &mut crate::Service) -> (bool, bool) {
    let engine = service.engine.as_mut().unwrap();
    crate::engine::iterate(engine, skein_lib::Time::ZERO, skein_lib::Wall::EPOCH);
    let mut input = read_input(people::ApplicationScope::Deployment);
    if let kit::ToApplication::Read { record, sign_in, .. } = &mut input {
        *sign_in = 0;
        *record = wire::reading(&w::Reading { read: w::Read::Deployment });
    }
    let Err(answer) = family::to_root(
        &jig_protocol_config::Directories::working(),
        input,
        &fixtures::forge_table(&[]),
        engine.demo.as_ref(),
        &engine.clients.deployment,
        engine.domain.playground(),
        &w::CEILINGS,
    ) else {
        panic!("deployment read")
    };
    let kit::Event::Application(kit::FromApplication::Read { record: Some(record), .. }) = *answer else {
        panic!("deployment answer")
    };
    let answer = wire::decode_deployment_answer(&record, &w::CEILINGS).unwrap();
    (answer.welcome, answer.owned)
}

#[test]
fn deployment_reads_follow_the_box_default_and_committed_welcome_changes() {
    use forge::settings as f;
    use jig_domain_core::settings as s;
    use temper_engine_domain::{self as root, KindValue};
    for (under_box, welcome_without_box, welcome) in [(true, false, true), (false, false, false), (false, true, true)] {
        let mut config = fixtures::engine();
        config.welcome_without_box = welcome_without_box;
        let mut owner = config.jig.owners[0].clone();
        owner.project = people::DEPLOYMENT;
        let identity = owner.identity.clone();
        config.jig.owners = Box::new([config.jig.owners[0].clone(), owner]);
        config.jig.limits.core.people.initial_owners = 2;
        let mut service = fixtures::start_configured(config, &[(1, 100)], None, false, under_box);
        fixtures::restart(&mut service);
        assert_eq!(deployment_facts(&mut service), (welcome, under_box), "fresh deployment default and ownership");
        service.engine.as_mut().unwrap().step(root::Event::Party(root::PartyInput::SignedIn {
            until: None,
            held: None,
            reply_to: REPLY,
            identity: people::Identity {
                key: identity,
                login: b"owner".as_slice().into(),
                name: b"Owner".as_slice().into(),
            },
        }));
        fixtures::settle_root(&mut service, &mut skein_lib::Queue::uncapped());
        let value = f::Value::Welcome(f::Welcome { shown: !welcome });
        let bytes = temper_engine_smith::kinds::encode(&value);
        for (against, edit, expected) in
            [(1, s::Edit::Set(s::Value::Application(bytes)), !welcome), (2, s::Edit::Reset, welcome)]
        {
            let kinds: Box<[KindValue]> = if against == 1 {
                Box::new([KindValue {
                    kind: 20,
                    scope: 0,
                    number: 1,
                    value: f::SizedValue { size: temper_engine_smith::kinds::size(&value), value: value.clone() },
                }])
            } else {
                Box::default()
            };
            service.engine.as_mut().unwrap().step(root::Event::Party({
                let change = Box::new(s::Change {
                    against,
                    items: Box::new([s::Item {
                        setting: s::Setting::Application { kind: 20, scope: 0, number: 1 },
                        edit,
                    }]),
                    running: s::Running::Stays,
                });
                root::PartyInput::Act {
                    act: Box::new(jig_domain_contract::ops::Act::one(
                        jig_domain_contract::ops::Actor::Party {
                            reply: REPLY,
                            sign_in: 1,
                            key: [u8::try_from(against).unwrap(); 16],
                        },
                        jig_domain_contract::requests::ApplicationScope::Deployment,
                        jig_domain_contract::ops::Op::ChangeSettings {
                            against: change.against,
                            digest: [u8::try_from(against).unwrap(); 32],
                            projects: jig_domain_core::settings::application::projects(&change.items),
                        },
                    )),
                    carrying: Some(jig_domain_core::Carrying::Settings(change)),
                    models: Box::new([]),
                    kinds,
                }
            }));
            fixtures::settle_root(&mut service, &mut skein_lib::Queue::uncapped());
            assert_eq!(
                deployment_facts(&mut service),
                (expected, under_box),
                "fresh reads use the live setting with no restart"
            );
        }
    }
}
