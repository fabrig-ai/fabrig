//! Round-trip the shared host laying, including a reused account's selected source.
#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "ordinary in-memory codec and selection tests"
)]
use crate::{laid, whiteboard};
use jig_domain_accounts::{self as accounts, Event, Holder, Kind, Stored, Use};
use jig_domain_contract::settings::Budgets;
use jig_domain_core::{self as jig, CoreRecord, Record as JigRecord, tasks};
use jig_domain_core_vocabulary::numbers::{Counters, Deployment};
use jig_protocol_config as config;
use skein_forge::api::Repository;
use skein_lib::{Duration, Env, Queue, Reader, Time, Wall};
use smith_transcript::v8::{self as transcript, Record as _};
use temper_engine_domain::Record;
use temper_engine_domain_forge::{Playground, PlaygroundState, Stored as ForgeRecord, change_way as change};
use temper_engine_domain_settings::playground::{
    laying::{PersonPool, Site, Standing},
    person,
};
use temper_engine_domain_ways::{
    Resolving, WorkValues, resolve, resolve_chat,
    work::offers::{self, Catalog},
};
use temper_protocol_temper_dir as method;

const PROJECT: u32 = 7;
const PERSON: u64 = 11;
const ACCOUNT: u32 = 13;
const FORGE: u16 = 15;
const SOURCE: u32 = 27;
const LATER_SOURCE: u32 = 30;
const WALL: Wall = Wall::from_nanos(Duration::from_secs(3600).as_nanos());

fn engine() -> config::Engine {
    let document = config::document(
        &temper_config_shell::init_document(false),
        &config::DocumentLimits { bytes: 1_048_576, depth: 32, tokens: 16_384 },
    )
    .unwrap();
    let at = config::read::Object::new(&document, 0).unwrap().member(&document, b"engine").unwrap();
    temper_engine_service_startup::startup::engine(&document, at, &config::Directories::working()).unwrap()
}

fn selected_source(core: &jig::Config, limits: &jig::Limits) -> u32 {
    let provider = core.settings.models[0].provider;
    let env = Env { now: Time::ZERO, wall: WALL, limits: limits.accounts };
    let mut domain = accounts::Domain::new(&env.limits, core.settings.llm_providers.clone());
    let mut out = Queue::uncapped();
    let account = Stored::Account {
        number: ACCOUNT,
        provider,
        holder: Holder::Deployment,
        place: 0,
        uses: Some(Box::new([Use::Project(PROJECT)])),
        subject: Box::new([]),
        display: Box::new([]),
        list: None,
    };
    accounts::step(&mut domain, &env, Event::Restore { record: account }, &mut out);
    accounts::step(&mut domain, &env, Event::Restore { record: Stored::Next { number: LATER_SOURCE + 1 } }, &mut out);
    for (number, place) in [(SOURCE, 0), (LATER_SOURCE, 1)] {
        let record =
            Stored::Source { account: ACCOUNT, number, place, kind: Kind::Key, name: Box::new([]), held: None };
        accounts::step(&mut domain, &env, Event::Restore { record }, &mut out);
    }
    accounts::step(&mut domain, &env, Event::Want, &mut out);
    for number in [SOURCE, LATER_SOURCE] {
        accounts::step(
            &mut domain,
            &env,
            Event::Component(accounts::FromComponent::Granted {
                account: number,
                generation: 1,
                valid: Duration::from_secs(60),
                form: jig_domain_link::Form::Credential(jig_domain_link::Scheme::Bearer),
            }),
            &mut out,
        );
    }
    let accounts::Selection::Chosen { account: ACCOUNT, source } = domain.select(
        Use::Project(PROJECT),
        provider,
        accounts::Ways { program: false, direct: true },
        Some(ACCOUNT),
        None,
        &[accounts::Coverage { account: ACCOUNT, serves: true }],
        &[],
        Time::ZERO,
    ) else {
        panic!("the worker selects a source from the reused account")
    };
    assert_eq!(source, SOURCE, "selection uses the account's order, not the last credential's number");
    source
}

fn site(core: &jig::Config, limits: &jig::Limits, source: u32) -> Site {
    let defaults = &core.defaults;
    let deployment: Box<[_]> =
        defaults.charters.iter().filter_map(|row| Some((row.name.clone()?, row.number))).collect();
    let template = |number| defaults.templates.iter().find(|row| row.number == number).unwrap().clone();
    let mut inputs = Resolving {
        ways: None,
        stock: true,
        name: Box::from(b"chat".as_slice()),
        source: Box::from(b"stock".as_slice()),
        revision: 0,
        values: &WorkValues::EMPTY,
        charters: &[],
        composed: &[],
        deployment: &deployment,
        shapes: &defaults.templates,
        text_bytes: limits.tasks.spec_bytes,
        requester: tasks::PersonAddress::Person(PERSON),
        forge: 1,
    };
    let mut ways = vec![resolve_chat(&inputs, &method::stock_chat()).unwrap()];
    for name in [b"milestone".as_slice(), b"goal", b"change", b"land"] {
        inputs.name = name.into();
        let way = offers::named(b"whiteboard", &Catalog::Stock, name).unwrap();
        ways.push(resolve(&inputs, &way).unwrap());
    }
    let policy = &defaults.policies.get(&1).unwrap().policy;
    let mut authority = jig::task_authority(&policy.ceiling);
    authority.budget.spend = policy.roles[0].authority.budget.spend;
    Site {
        forge: FORGE,
        account: ACCOUNT,
        host: b"localhost".as_slice().into(),
        owner: b"playground".as_slice().into(),
        name: b"whiteboard".as_slice().into(),
        adoption_facts: None,
        repository: Repository { forge: FORGE, repository: 1 },
        project: PROJECT,
        landing: b"main".as_slice().into(),
        person: PERSON,
        connector: 1,
        settings: 1,
        charters: 0,
        authority,
        last_decision: 0,
        ask: template(5),
        funding: tasks::FundingRecord {
            period: None,
            funder: tasks::Funder::Period { project: PROJECT, period: 1 },
            parent: None,
            numbers: tasks::Numbers { budget: policy.period_spend, spent: 0, spent_below: 0, reserved: 0 },
            made: 0,
            closed: false,
        },
        triager: Some(Standing {
            template: template(person::ROLE_TEMPLATE),
            wake: defaults.charters.iter().find(|row| row.number == person::STANDING_CHARTER).unwrap().wake,
            funding: PersonPool::Unopened { budget: policy.roles[0].period_spend },
        }),
        transcript_endpoint: 3,
        transcript_source: Some(source),
        limits: limits.tasks,
        ways: ways.into_boxed_slice(),
        checking: Some(Box::new(change::ChangeWay {
            producer: None,
            producer_recipe: None,
            producer_doing: None,
            gates: Box::new([]),
            rules: Box::new([]),
            way: None,
            priority: None,
            share: None,
            landing: change::WayRequirements { ci: true, up_to_date: true, approvals: Box::new([]) },
        })),
        review_charter: 4,
    }
}

#[test]
fn shared_laying_numbers_and_encodes_whiteboard_for_the_given_site() {
    let screenplay = whiteboard::load().expect("Whiteboard");
    let document = screenplay.forge(([127, 0, 0, 1], 0).into(), b"/whiteboard/admin-token").unwrap();
    let (mut domain, limits) = document.seed_domain(55);
    let env = Env { now: Time::ZERO, wall: WALL, limits };
    let engine = engine();
    let core = config::core(&engine, [1; 16], 55);
    let source = selected_source(&core, &engine.limits.core);
    let site = site(&core, &engine.limits.core, source);
    let deployment = Deployment {
        tasks: 40,
        runs: 200,
        messages: 400,
        commits: 18,
        people: PERSON,
        projects: u64::from(PROJECT),
        ..Counters::bootstrap([1; 16], Budgets::On).deployment()
    };
    let laid = laid::playground(&mut domain, &env, &deployment, site, WALL).unwrap();
    assert_eq!(laid.deployment.commits, deployment.commits + 1);
    assert!(laid.deployment.tasks > deployment.tasks);
    assert!(laid.deployment.runs > deployment.runs);
    assert!(laid.deployment.messages > deployment.messages);
    let names = jig_protocol_store::codec::names(&core.settings.models);
    let codec = jig_protocol_store::codec::limits(&engine.limits.core).unwrap();
    let round_trip = |row: &JigRecord| {
        let bytes = jig_protocol_store::codec::encode(row, &codec, &names).expect("encode jig record");
        assert_eq!(jig_protocol_store::codec::decode(&row.key(), &bytes, &codec, &names).as_ref(), Some(row));
    };
    round_trip(&JigRecord::Core(CoreRecord::Deployment(laid.deployment)));
    let forge = temper_limits_fixtures::small().forge;
    let bounds = temper_protocol_store::bounds(&forge, engine.limits.core.tasks.spec_bytes).unwrap();
    let mut opener = None;
    let mut playground = None;
    let mut first_task = u64::MAX;
    for row in &laid.rows {
        match row {
            Record::Core(JigRecord::Core(CoreRecord::Turn(turn))) => {
                let decoded =
                    transcript::Turn::decode(&transcript::CEILINGS, &mut Reader::new(&turn.transcript)).unwrap();
                if let Some(opening) = decoded.opening {
                    opener = opening.account;
                    assert_eq!(opener, Some(source));
                }
            }
            Record::Core(JigRecord::Tasks(tasks::Stored::Live(task))) => {
                first_task = first_task.min(task.number);
                let expected = tasks::Stored::Live(task.clone());
                let hot = jig_protocol_store::codec::tasks::encode(&expected, &codec.tasks, &names).unwrap();
                let cold = laid
                    .rows
                    .iter()
                    .find_map(|row| match row {
                        Record::Core(JigRecord::Tasks(cold @ tasks::Stored::LiveCold { number, .. }))
                            if *number == task.number =>
                        {
                            Some(cold)
                        }
                        Record::Core(_) | Record::Forge { .. } => None,
                    })
                    .expect("each live task has its cold row");
                let cold = jig_protocol_store::codec::tasks::encode(cold, &codec.tasks, &names).unwrap();
                assert_eq!(
                    jig_protocol_store::codec::tasks::decode_live(&hot, &cold, &codec.tasks, &names).unwrap(),
                    expected
                );
            }
            Record::Core(JigRecord::Tasks(tasks::Stored::LiveCold { .. })) => {}
            Record::Core(record) => round_trip(record),
            Record::Forge { row } => {
                let bytes = temper_protocol_store::records::encode(row);
                let decoded = temper_protocol_store::records::decode(&bytes, &bounds).expect("decode forge record");
                assert_eq!(&decoded, row.as_ref());
                if let ForgeRecord::Playground(row) = decoded {
                    playground = Some(row);
                }
            }
        }
    }
    assert_eq!(opener, Some(source));
    assert_eq!(first_task, deployment.tasks + 1);
    assert_eq!(
        playground,
        Some(Playground { state: PlaygroundState::Laid, forge: FORGE, project: Some(PROJECT), account: Some(ACCOUNT) })
    );
}

#[test]
fn a_laying_from_a_held_screenplay_gives_the_laying_that_expands_its_own() {
    let screenplay = whiteboard::load().expect("Whiteboard");
    let engine = engine();
    let core = config::core(&engine, [1; 16], 55);
    let source = selected_source(&core, &engine.limits.core);
    let site = || site(&core, &engine.limits.core, source);
    let deployment = Deployment {
        tasks: 40,
        runs: 200,
        messages: 400,
        commits: 18,
        ..Counters::bootstrap([1; 16], Budgets::On).deployment()
    };
    let lay = |held: bool| {
        let document = screenplay.forge(([127, 0, 0, 1], 0).into(), b"/whiteboard/admin-token").unwrap();
        let (mut domain, limits) = document.seed_domain(55);
        let env = Env { now: Time::ZERO, wall: WALL, limits };
        let laid = if held {
            laid::playground_from(&screenplay, &mut domain, &env, &deployment, site(), WALL)
        } else {
            laid::playground(&mut domain, &env, &deployment, site(), WALL)
        }
        .unwrap();
        (laid, domain.image().unwrap())
    };
    let (own, own_image) = lay(false);
    let (held, held_image) = lay(true);
    assert_eq!(held.deployment, own.deployment);
    assert_eq!(format!("{:?}", held.rows), format!("{:?}", own.rows));
    assert_eq!(held_image, own_image);
    // The held screenplay is lent, not consumed: a second laying from it gives the same rows.
    let (again, _) = lay(true);
    assert_eq!(format!("{:?}", again.rows), format!("{:?}", held.rows));
}
