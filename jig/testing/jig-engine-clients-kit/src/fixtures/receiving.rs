//! A receiving core with the small profile's document admission bounds.
use core::engine::{self, Engine, Peer, application, party, store};
use jig_domain_authority as authority;
use jig_domain_core as core;
use jig_domain_people as people;
use skein_lib::{Duration, Env, Map, Queue, ReplyTo, Time, Token, Wall};

/// The one configured model, which the charter names.
fn model() -> core::Model {
    core::Model {
        provider: 1,
        dialect: 3,
        endpoint: 1,
        program: None,
        name: Box::from(b"scripted".as_slice()),
        cache_life_ms: 0,
        window: 8192,
        output: 1024,
        input_price: 1,
        cached_price: 1,
        cache_write_price: None,
        output_price: 1,
        price_unit: 1_000_000,
        efforts: Box::default(),
        effort: None,
        speeds: Box::default(),
        speed: None,
    }
}

/// The configured models as the client side names them, mirroring the core's.
#[must_use]
pub fn models() -> Box<[jig_protocol_engine_clients::Model]> {
    let model = model();
    Box::new([jig_protocol_engine_clients::Model {
        new_until: None,
        number: 1,
        source: jig_domain_core::settings::ModelSource::Stock,
        estimated: false,
        effort: model.default_effort().map(skein_lib::bytes::copy_of),
        shown: None,
        picker: true,
        name: model.name,
        provider: None,
        window: model.window,
        output: model.output,
        efforts: model.efforts,
        prices: jig_protocol_engine_clients::Prices {
            input: model.input_price,
            cached: model.cached_price,
            cache_write: model.cache_write_price,
            output: model.output_price,
            unit: model.price_unit,
        },
        description: None,
        speeds: Box::default(),
        speed: None,
    }])
}

#[expect(clippy::too_many_lines, reason = "the receiving fixture configures the whole engine")]
fn configuration(limits: &core::Limits) -> core::Config {
    let rules = authority::Rules {
        ceiling: authority::Authority {
            tools: authority::Tools(1023),
            models: authority::Models::ALL,
            grants: Box::new([]),
            delegation: authority::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 },
            budget: authority::Budget { spend: 100, deadline: None },
            notes: authority::Scopes(0),
            note_resources: Box::new([]),
        },
        period_spend: 100,
        minimum_run_spend: 1,
        maximum_run_spend: 100,
        implies: authority::Implies::new(Box::new([]), 0).expect("empty implications"),
        requirements: Box::new([]),
    };
    core::Config {
        fixed_providers: Box::new([]),
        parts: Box::new([]),
        jobs: Box::new([]),
        charter_capabilities: None,
        charter_room: None,
        charter_admission: None,
        budgets: jig_domain_core::settings::Budgets::On,
        kept_starts: Box::new([]),
        procedure_takes: Box::new([]),
        person_answers: false,
        answering_charters: Box::new([]),

        deployment: [31; 16],
        seed: 31,
        build: "test-build".into(),
        workers_in_process: false,
        own_worker: None,
        hub_turns: 2,
        owners: Box::new([]),
        grants: Box::new([]),
        reserved: &[],
        seed_projects: Box::new([]),
        connectors: Box::new([]),
        settings: core::Settings {
            agent_kind_marks: Box::new([]),
            agent_run_names: Box::new([]),
            endpoints: Box::new([core::EndpointFacts {
                direct: Box::new([]),
                providers: Box::new([]),
                number: 1,
                dialect: 3,
                program: None,
            }]),
            deployment_provider: 2,
            models: Box::new([model()]),
            resume_bytes: 256,
            tail_bytes: 128,
            private_tools: Box::new([]),
            tools: core::ToolFamilies::JIG,
            key_bytes: 256,
            redirect_bytes: 4096,
            llm_providers: jig_domain_accounts::Providers {
                providers: Box::new([jig_domain_accounts::Provider {
                    list: None,
                    number: 1,
                    name: b"Fake".as_slice().into(),
                    signed_in_plan: false,
                    manage_usage: None,
                    offers: jig_domain_accounts::Offers { sign_in: false, key: false, programs: Box::new([]) },
                }]),
            },
        },
        kinds: Box::default(),
        defaults: core::settings::Defaults {
            brought: Box::new([]),
            limits: Box::default(),
            providers: Box::new([provider_setting(1, b"Fake", 1)]),
            workers: Box::new([]),
            models: Box::default(),
            charters: Box::new([core::Charter {
                name: None,
                parts: Box::new([]),
                rest: false,
                wake: jig_domain_tasks::WakePolicy::DEFAULT,
                documents: Box::new([]),
                number: 1,
                hosts: jig_domain_fleet::Kinds::Workers,
                spend: 100,
                policy: core::RunPolicy {
                    instructions: Box::new([]),
                    waiting: Duration::from_secs(1),
                    resume: true,
                    turns: 8,
                    time: Duration::from_secs(60),
                    reserve_turns: 1,
                    reserve_time: Duration::from_secs(10),
                    model: model(),
                    alternatives: Box::new([]),
                    subagents: None,
                    later: None,
                    inspect: true,
                    modify: true,
                    shell: true,
                    agents: true,
                    call_timeout: Duration::from_secs(10),
                    tools: core::RunPolicy::EVERY_FAMILY,
                },
            }]),
            templates: Box::new([]),
            policies: Map::with_capacity(0),
            rules: (authority::Domain::new(rules, limits.authority).expect("bounded authority")).rules().clone(),
        },
    }
}

/// Start an empty receiving engine through its store, then sign in its owner.
#[must_use]
pub fn signed_small_engine() -> (Engine, Env<core::Limits>, u64) {
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: jig_protocol_config_fixtures::small().core };
    let mut engine = Engine::new(configuration(&env.limits), &[], &env.limits).expect("fixture core configuration");
    let mut out = Queue::uncapped();
    let mut next = Some(core::Event::Store(store::In::Opened { pending: false }));
    let mut opened = false;
    // Bound the exchanges, not the writes and notices a decision emits.
    for _ in 0_u16..32 {
        let Some(input) = next.take() else { break };
        engine::step(&mut engine, &env, input, &mut out);
        while let Some(request) = out.pop() {
            let answer = match request {
                core::Request::Held(Peer::Store(store::Out::Load { load, range: store::Range::Start { .. } })) => {
                    core::Event::Store(store::In::Loaded {
                        load,
                        result: store::Answer::Rows(store::Rows::Start { items: Box::new([]), next: None }),
                    })
                }
                core::Request::Held(Peer::Store(store::Out::Switch)) => core::Event::Store(store::In::Switched),
                core::Request::Held(Peer::Resume(resume)) => core::Event::Resume(resume),
                core::Request::Now(Peer::Application(application::Out::Start { phase: None })) => {
                    opened = true;
                    continue;
                }
                core::Request::Write(_)
                | core::Request::Now(
                    Peer::Application(
                        application::Out::Start { phase: Some(_) }
                        | application::Out::Workers(_)
                        | application::Out::Providers(_)
                        | application::Out::Catalogue { .. }
                        | application::Out::FundingPolicy { .. }
                        | application::Out::SoleOwner { .. }
                        | application::Out::FundingPeriod { .. }
                        | application::Out::SettingsRestored { .. }
                        | application::Out::SettingsBrought(_),
                    )
                    | Peer::Account(jig_domain_accounts::Request::Signing(jig_domain_accounts::Signing::Restored)),
                ) => continue,
                other => panic!("unexpected empty store start output: {other:?}"),
            };
            assert!(next.replace(answer).is_none(), "start has one outstanding exchange");
        }
    }
    assert!(opened && next.is_none() && out.is_empty(), "fixture start opens and drains its outputs");
    engine::step(
        &mut engine,
        &env,
        core::Event::Party(party::In::SignIn {
            until: None,
            held: None,
            reply_to: ReplyTo::new(Token::new(90)),
            identity: super::first_owner(),
        }),
        &mut out,
    );
    let sign_in = out
        .iter()
        .find_map(|request| match request {
            core::Request::Held(Peer::Party(party::Out::Reply {
                reply: people::Reply::SignedIn { sign_in, .. },
                ..
            })) => Some(*sign_in),
            _ => None,
        })
        .expect("small engine signs in");
    (engine, env, sign_in)
}

fn provider_setting(number: u32, name: &[u8], endpoint: u32) -> jig_domain_core::settings::ProviderSetting {
    use jig_domain_core::settings::{Endpoint, EndpointAddress, Provider, ProviderSetting, Transport};
    ProviderSetting {
        provider: Provider {
            number,
            name: name.into(),
            endpoint: Some(name.into()),
            direct: None,
            list: None,
            signed_in_plan: false,
            manage_usage: None,
            sign_in: None,
            keys: false,
            programs: Box::new([]),
        },
        endpoints: Box::new([Endpoint {
            number: endpoint,
            name: name.into(),
            provider: name.into(),
            dialect: 3,
            program: None,
            address: EndpointAddress::Socket(::core::net::SocketAddr::from(([127, 0, 0, 1], 8080))),
            transport: Transport::Plaintext,
            headers: Box::new([]),
            connect: Duration::from_millis(10000),
            handshake: Duration::from_millis(10000),
        }]),
        withdrawn: false,
    }
}
