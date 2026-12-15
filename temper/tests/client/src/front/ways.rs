//! Stock ways at the client/engine boundary (temper/docs/design/client/pages/settings.md, 2).
use super::{EngineSetup, Joint, client, core_rows, engine, engine_limits, fixtures};
use crate::app::{Root, Temper, View};
use jig_client_kit::harness::{ClientId, World};
use jig_domain_authority as authority;
use jig_domain_core::settings as s;
use jig_domain_people as people;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain_forge as forge;
use temper_engine_domain_world::{
    direct::Driver,
    forge_stand::ForgeStand,
    kinds,
    oracle::config::{self, ProjectFiles},
    store::Store,
};

pub(super) fn show_path_rules(event: &mut super::Event, rules: &temper_client_protocol_wire::v1::PathRules) {
    use temper_client_protocol_wire::{self as wire, v1 as w};
    if let super::Event::Root(super::RootEvent::Client {
        event: jig_client::Event::Up { up: jig_client::Up::FamilyDelivered { record, .. } },
    }) = event
        && record.family == wire::FORGE
        && let Some(mut panel) = wire::decode_ways_panel(&record.bytes, &w::CEILINGS)
    {
        panel.rules = rules.clone();
        record.bytes = wire::ways_panel(&panel);
    }
}

#[derive(Clone, Copy)]
pub enum Reader {
    Owner,
    BoxOwner,
    Member,
}

#[derive(Clone, Copy)]
pub enum Repository {
    CiAndTiers,
    Neither,
    Yours,
}

/// Room for the four offered stock paths over a home repository in one ways document
/// and its stream envelope (temper/docs/design/draft/ways-only.md, 3.2).
#[must_use]
pub fn limits() -> client::Limits {
    const WAYS_DOCUMENT_BYTES: u64 = 96 * 1024;
    let mut limits = fixtures::domain_limits();
    limits.client.domain.document_bytes = WAYS_DOCUMENT_BYTES;
    limits
}

/// Start a person with the same ways document allowance as the front.
pub fn person(world: &mut World<Temper, Joint>, party: u64, address: client::Address) -> ClientId {
    let limits = limits();
    world.front().next_client_limits(limits);
    world.client_with(party, address, limits, person_root)
}

fn person_root(seed: u64) -> (Root, View) {
    let limits = limits();
    let words = fixtures::phrasebooks(&limits);
    let bounds = fixtures::view_bounds(&limits, &words);
    (
        Root::Person(Box::new(client::unlinked(&limits, seed))),
        View::Person(Box::new(temper_client_view::View::new(&bounds, &limits, words, fixtures::FORGE))),
    )
}

/// The stock's kinds, with the world's short agent charters.
#[must_use]
pub fn fixture(seed: u64, limits: &client::Limits, reader: Reader) -> Joint {
    with_repository(seed, limits, reader, None)
}

/// Keep existing callers' repositories; path stories adopt CI and both tiers or neither.
#[must_use]
pub fn with_repository(seed: u64, limits: &client::Limits, reader: Reader, repository: Option<Repository>) -> Joint {
    configured(seed, limits, reader, repository, false)
}
/// A follow's target and a separately owned source project (client/pages/settings.md, 2).
#[must_use]
pub fn follows(seed: u64, limits: &client::Limits) -> Joint {
    configured(seed, limits, Reader::Owner, None, true)
}
#[expect(clippy::too_many_lines, reason = "the fixture joins stock, policy, projects and reader identity")]
fn configured(
    seed: u64,
    limits: &client::Limits,
    reader: Reader,
    repository: Option<Repository>,
    projects: bool,
) -> Joint {
    let mut engine_limits = engine_limits();
    engine_limits.tasks.charters = kinds::STOCK_CHARTER_NUMBER;
    engine_limits.tasks.spec_bytes = engine_limits.tasks.spec_bytes.max(512);
    engine_limits.tasks.parameters = 4;
    engine_limits.people.amendment_bytes = 8192;
    engine_limits.people.requests = 12;
    engine_limits.people.people = 6; // Box owner, forge collaborators and the deployment service.
    engine_limits.people.initial_owners = 2;
    engine_limits.people.holdings = 4;
    // Draft first adds the closer procedure and close job to four executor places.
    engine_limits.authority.executors = 6;
    // Draft first adds the closer procedure and close job to four executor places.
    engine_limits.tasks.executor_kinds = 6;
    // Draft first adds the closer procedure and close job to four executor places.
    engine_limits.documents.executors = 6;
    engine_limits.authority.roles = 2;
    let mut config = kinds::configuration(&engine_limits);
    config.core.seed = seed;
    config.core.connectors = Box::new([fixtures::FORGE]);
    config.core.kinds = temper_engine_service_stock::stock::kinds(&engine_limits, fixtures::FORGE);
    let models = config
        .core
        .settings
        .models
        .iter()
        .enumerate()
        .map(|(at, model)| s::CatalogueModel {
            first_read: None,
            number: u32::try_from(at).expect("fixture models") + 1,
            model: model.clone(),
            shown: None,
            description: None,
            picker: true,
            withdrawn: false,
            source: s::ModelSource::Stock,
            estimated: false,
        })
        .collect();
    let stock = temper_engine_service_stock::stock::with_models(models, engine_limits.tasks.result_bytes);
    let mut charters = config.core.defaults.charters.into_vec();
    if projects {
        // Follow changes resolve the stock ways, but use this world's short, scripted agents.
        let mut templates = config.core.defaults.templates.into_vec();
        templates.push(stock.templates.iter().find(|template| template.number == 8).expect("stock milestone").clone());
        config.core.defaults.templates = templates.into_boxed_slice();
        for charter in &mut charters {
            if let Some(named) = stock.charters.iter().find(|named| named.number == charter.number) {
                charter.name.clone_from(&named.name);
            }
        }
    }
    let mut coordinator = charters[0].clone();
    coordinator.number = 5;
    coordinator.name = None;
    charters.push(coordinator);
    config.core.defaults.charters = charters.into_boxed_slice();
    config.core.defaults.rules.ceiling.delegation.kinds = Box::new([
        authority::Executor::Charter(1),
        authority::Executor::Charter(5),
        authority::Executor::Role(0),
        authority::Executor::Job(3),
        authority::Executor::Procedure(6),
        authority::Executor::Job(4),
    ]);
    let project = &mut config.core.seed_projects[0].policy;
    project.permissions = Box::new([]);
    let mut member = project.policy.roles[0].clone();
    member.number = people::Role::Member.number();
    project.policy.roles = Box::new([project.policy.roles[0].clone(), member]);
    let identity = people::Identity {
        key: match reader {
            Reader::BoxOwner => people::IdentityKey { provider: 3, subject: b"box-owner".as_slice().into() },
            Reader::Owner | Reader::Member => temper_engine_domain_forge::user_key(1, 7),
        },
        login: b"person".as_slice().into(),
        name: b"Person".as_slice().into(),
    };
    let owner = match reader {
        Reader::Owner | Reader::BoxOwner => identity.key.clone(),
        Reader::Member => temper_engine_domain_forge::user_key(1, 8),
    };
    config.core.owners = Box::new([
        people::InitialOwner { project: 0, identity: owner.clone() },
        people::InitialOwner { project: 1, identity: owner },
    ]);
    if projects {
        super::first_run_projects(&mut config, &mut engine_limits);
    }
    let bootstrap = config::copy(&config);
    let accounts = temper_engine_domain_world::fixtures::account_rows(&config.core.settings.llm_providers);
    let mut cold = Driver::cold(Store::with_limits(&engine_limits), bootstrap, &engine_limits);
    cold.settle();
    let mut store = cold.take_store();
    store.seed(accounts, Box::new([]));
    let component = crate::component::Composition::build(
        &config,
        limits.client.domain,
        Some(&engine_limits.people),
        false,
        None,
        None,
        identity.key.provider,
    );
    let restart = config::copy(&config);
    let repository_config = config::copy(&config);
    let mut joint = Joint::with_engine(seed, limits, store, [config, restart], &engine_limits, 1);
    joint.component = component;
    joint.sign_in_identity = Some(identity.clone());
    if matches!(reader, Reader::Member) {
        joint.caller = fixtures::asking_member(&mut joint.engine);
    } else {
        joint.engine.send(engine::Event::Party(engine::PartyInput::SignedIn {
            until: None,
            held: None,
            reply_to: ReplyTo::new(Token::new(700)),
            identity: identity.clone(),
        }));
        joint.engine.settle();
    }
    if matches!(reader, Reader::BoxOwner) || repository.is_some() {
        let mut adoption = temper_engine_domain_world::fixtures::adoption(1);
        adoption.owner = b"acme".as_slice().into();
        adoption.name = b"shop".as_slice().into();
        joint.engine.send(engine::Event::Party(engine::PartyInput::Application {
            scope: people::ApplicationScope::Project(1),
            reply_to: ReplyTo::new(Token::new(701)),
            sign_in: joint.engine.session(),
            key: [71; 16],
            digest: [71; 32],
            carried: None,
            request: engine::Application::Forge(temper_engine_domain_forge::Ask::Adopt(adoption)),
        }));
        joint.engine.settle();
    }
    if let Some(repository) = repository {
        let mut store = joint.engine.take_store();
        if matches!(repository, Repository::Neither) {
            // Adoption requires checks; this story reopens the home without any.
            let saved = store
                .rows
                .values()
                .find_map(|record| match record {
                    engine::Record::Forge { row } => match row.as_ref() {
                        temper_engine_domain_forge::Stored::Repository(row) => {
                            let mut row = row.clone();
                            row.ci = false;
                            Some(engine::Record::Forge {
                                row: Box::new(temper_engine_domain_forge::Stored::Repository(row)),
                            })
                        }
                        _ => None,
                    },
                    engine::Record::Core(_) => None,
                })
                .expect("adopted repository");
            store.seed(Box::new([saved]), Box::new([]));
        }
        let restart = config::copy(&repository_config);
        let component = crate::component::Composition::build(
            &repository_config,
            limits.client.domain,
            Some(&engine_limits.people),
            false,
            None,
            None,
            identity.key.provider,
        );
        joint = Joint::with_engine_setup(
            seed,
            limits,
            store,
            [repository_config, restart],
            &engine_limits,
            1,
            EngineSetup { forge: Some(repository_forge(repository)), ..EngineSetup::default() },
        );
        joint.component = component;
        joint.sign_in_identity = Some(identity.clone());
        if matches!(reader, Reader::Member) {
            joint.caller = fixtures::asking_member(&mut joint.engine);
        } else {
            joint.engine.send(engine::Event::Party(engine::PartyInput::SignedIn {
                until: None,
                held: None,
                reply_to: ReplyTo::new(Token::new(702)),
                identity,
            }));
            joint.engine.settle();
        }
        joint.engine.send(engine::Event::Credential {
            number: 1,
            generation: 1,
            valid: skein_lib::Duration::from_secs(3600),
        });
        // The restored home's queued base reads wait for a connected forge.
        joint.engine.connect_forges();
        joint.engine.settle();
    }
    joint.last_commit = joint.engine.store.header().commits;
    joint.truth = jig_client_kit::joint::truth::Truth::after(core_rows(&joint.engine));
    joint
}

/// The reopened engine reads the adopted home's files from the fake base.
fn repository_forge(repository: Repository) -> ForgeStand {
    const HOME: skein_forge::api::Repository = skein_forge::api::Repository { forge: fixtures::FORGE, repository: 7 };
    if matches!(repository, Repository::Neither) {
        return ForgeStand::with(fixtures::REPOSITORIES);
    }
    let mut files = ProjectFiles::default();
    let tiers = [(b"slow".as_slice(), forge::Follows::Landing), (b"goal".as_slice(), forge::Follows::Goals)].map(
        |(name, follows)| temper_landing_fixtures::TierCheck {
            name: name.into(),
            workflow: name.into(),
            ignored: Box::new([]),
            artifact: b"tests".as_slice().into(),
            format: temper_engine_domain_forge_tiers::Format::Lines,
            follows,
            span_ms: 0,
            description: Box::default(),
        },
    );
    files.set_landing(temper_landing_fixtures::ProjectLanding {
        gate_retries: 2,
        batch: 1,
        combine_main: engine::Combine::Merge,
        combine_other: engine::Combine::Squash,
        gate_timeout: skein_lib::Duration::from_millis(3_600_000),
        landing_attempts: engine::LANDING_ATTEMPTS,
        by: temper_landing_fixtures::Way::Queue,
        repositories: Box::new([temper_landing_fixtures::RepositoryChecks {
            repository: HOME,
            gates: Box::new([]),
            tiers: Box::new(tiers),
        }]),
        tier_retries: 0,
        verification_bound_ms: 7_200_000,
        wait: temper_engine_domain_forge_change::Wait::Cleared,
    });
    if matches!(repository, Repository::Yours) {
        files.rules = Box::new([engine::LandingRule {
            connector: fixtures::FORGE,
            kind: 4,
            sets: Box::new([]),
            pattern: authority::Pattern {
                segments: Box::new([b"branch".as_slice().into()]),
                last: authority::Last::Open(Box::new([])),
            },
            enforce: true,
            ci: false,
            up_to_date: true,
            pull_request: true,
            gates: Box::new([engine::Gate { number: 1, blocking: true, freshness: engine::Freshness::Clean }]),
            approvals: Box::new([]),
        }]);
    }
    let tree = files.home_tree(HOME);
    let seeded: Vec<_> = tree.iter().map(|file| (HOME.repository, file.path.as_ref(), file.content.as_ref())).collect();
    ForgeStand::with_checks_and_files(fixtures::REPOSITORIES, &[], &seeded)
}
