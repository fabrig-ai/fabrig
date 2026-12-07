//! Finding reads use the tiers taken at start (temper/docs/design/domain/after-landing-runs.md, 1).
use super::step_start_fixture::{self, StartStore};
use jig_domain_contract::{ops, requests::ApplicationScope};
use jig_domain_core::{Carrying, settings};
use jig_domain_people::{self as people, Outcome, Reply};
use skein_forge::api::Repository;
use skein_lib::{Env, ReplyTo, Time, Token, Wall};
use temper_client_protocol_wire::v1::{CEILINGS, Record as WireRecord};
use temper_engine_domain::{
    self as engine, Delivery, Domain, Event, KindValue, Limits, PartyInput, PartyRequest, Record, Request,
};
use temper_engine_domain::{finding_read, findings_document};
use temper_engine_domain_forge::{
    self as forge, BlameStrength, Filer, Finding, FindingBlame, FindingCleared, FindingKind, FindingSignature,
    FindingState, Holder, Severity, settings as s,
};

const PROJECT: u32 = 1;
const NIGHTLY: &[u8] = b"nightly";
const SMOKE: &[u8] = b"smoke";
const GATES: u32 = 5;
const TRIAGER_KIND: u32 = 15;
const REMOVE_TIER: u8 = 110;
const TRIAGER: Holder = Holder::Role(1);
const FILTER: forge::FindingsFilter = forge::FindingsFilter::Triage { state: None, mine: false };

fn kept(row: forge::Stored) -> Record {
    Record::Forge { row: Box::new(row) }
}
fn settings_row(kind: u32, value: s::SizedValue) -> Record {
    kept(forge::Stored::Setting(s::SettingRow {
        key: s::SettingKey { kind, scope: PROJECT, number: 1, slot: s::SettingSlot::Change },
        edit: s::Edit::Set(value),
    }))
}
fn tier(name: &[u8]) -> forge::Tier {
    forge::Tier {
        name: name.into(),
        workflow: b"tier.yml".as_slice().into(),
        ignored: Box::new([]),
        artifact: b"report".as_slice().into(),
        format: temper_engine_domain_forge_tiers::Format::Lines,
        follows: forge::Follows::Landing,
        span: None,
        description: Box::default(),
    }
}
fn gates(repository: Repository, other: Repository, nightly: bool) -> s::SizedValue {
    let tiers: Box<[forge::Tier]> =
        if nightly { Box::new([tier(NIGHTLY), tier(SMOKE)]) } else { Box::new([tier(SMOKE)]) };
    let value = s::ProjectGates {
        repositories: Box::new([
            forge::RepositoryGates {
                repository,
                gates: Box::new([temper_engine_domain_forge_landing::Gate {
                    name: b"preflight".as_slice().into(),
                    workflow: b"gate.yml".as_slice().into(),
                    ignored: Box::new([]),
                    blocking: true,
                    base: false,
                    report: None,
                }]),
                tiers,
            },
            forge::RepositoryGates { repository: other, gates: Box::new([]), tiers: Box::new([tier(NIGHTLY)]) },
        ]),
    };
    let size = s::gates_record(&value).measure(&CEILINGS).expect("fixture gates");
    s::SizedValue { value: s::Value::Gates(value), size }
}
fn signature(repository: Repository, source: &[u8]) -> FindingSignature {
    FindingSignature {
        repository,
        source: source.into(),
        ids: Box::new([b"test pkg::boot".as_slice().into()]),
        first: Box::default(),
        many: false,
    }
}
fn red(number: u32, repository: Repository, source: &[u8]) -> Finding {
    Finding {
        filed_tests: None,
        proof: None,
        claims: 0,
        claim: None,
        rate: None,
        trials: None,
        ask: None,
        proved: None,
        project: PROJECT,
        number,
        kind: FindingKind::Red,
        severity: Severity::High,
        area: None,
        state: FindingState::New,
        title: b"A red test".as_slice().into(),
        body: b"Its evidence".as_slice().into(),
        filer: Filer::Task(7),
        at: Wall::EPOCH,
        why: None,
        hander: None,
        goal: None,
        reason: None,
        signature: Some(signature(repository, source)),
        seen: None,
        blame: Some(FindingBlame { strength: BlameStrength::Unblamed, landings: Box::new([]), moved: None }),
        cleared: None,
        repair: None,
        escalation: None,
        holding: None,
    }
}
type Case = (Finding, [Option<&'static [u8]>; 2]); // The marker before and after restart.

fn cases(repository: Repository, other: Repository) -> [Case; 9] {
    let absent = Repository { repository: 3, ..repository };
    [
        (red(1, repository, NIGHTLY), [None, Some(NIGHTLY)]),
        (
            Finding { cleared: Some(FindingCleared { run: 8, at: Wall::EPOCH }), ..red(2, repository, NIGHTLY) },
            [None; 2],
        ),
        (red(3, repository, SMOKE), [None; 2]),
        (red(4, other, NIGHTLY), [None; 2]),
        (Finding { kind: FindingKind::Flake, blame: None, ..red(5, repository, b"preflight") }, [None; 2]),
        (Finding { kind: FindingKind::Qa, blame: None, ..red(6, repository, NIGHTLY) }, [None; 2]),
        (Finding { signature: None, blame: None, ..red(7, repository, NIGHTLY) }, [None; 2]),
        (red(8, absent, NIGHTLY), [Some(NIGHTLY); 2]),
        (
            Finding {
                kind: FindingKind::Flake,
                title: b"Flake in a delivery's check: test pkg::boot".as_slice().into(),
                blame: None,
                ..red(9, repository, b"check")
            },
            [None; 2],
        ),
    ]
}
fn assert_rows(domain: &Domain, cases: &[Case], removed: bool) {
    let listed = findings_document(domain, PROJECT, 0, FILTER, None);
    assert_eq!(listed.rows.len(), cases.len());
    for ((finding, [before, after]), row) in cases.iter().rev().zip(&listed.rows) {
        let expected = if removed { *after } else { *before };
        assert_eq!(row.number, finding.number);
        assert_eq!(row.no_longer_run.as_deref(), expected, "finding {}", row.number);
        assert_eq!(row.holder, TRIAGER);
        assert_eq!(finding_read(domain, PROJECT, finding.number, None).expect("finding read").row, *row);
        assert_eq!(domain.forge().finding(PROJECT, finding.number), Some(finding));
    }
}

fn configuration() -> engine::Config {
    let mut config = step_start_fixture::config(7);
    config.kinds_stock = Box::new([]);
    let owner = config.core.owners.first().expect("fixture owner").identity.clone();
    config.core.owners = Box::new([
        people::InitialOwner { project: people::DEPLOYMENT, identity: owner.clone() },
        people::InitialOwner { project: PROJECT, identity: owner },
    ]);
    config.core.kinds = Box::new([settings::Kind {
        number: GATES,
        scope: settings::KindScope::Project,
        connector: config.core.connectors[0],
        value_bytes: s::CARRIER,
        per_scope: 1,
        charters: 0,
    }]);
    config
}

fn open(config: engine::Config, mut store: StartStore) -> (Domain, Env<Limits>) {
    let mut limits = step_start_fixture::limits();
    limits.people.initial_owners = 2; // The fixture grants both deployment and project ownership.
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut domain = Domain::new(config, &env.limits).expect("fixture configuration");
    engine::step(&mut domain, &env, Event::Restart { pending: false });
    store.run(&mut domain, &env, false);
    assert!(domain.ready());
    (domain, env)
}

fn sign_in(domain: &mut Domain, env: &Env<Limits>, key: people::IdentityKey) -> u64 {
    engine::step(
        domain,
        env,
        Event::Party(PartyInput::SignedIn {
            until: None,
            held: None,
            reply_to: ReplyTo::new(Token::new(1)),
            identity: people::Identity { key, login: Box::default(), name: Box::default() },
        }),
    );
    let requests = step_start_fixture::settle(domain, env);
    for request in &requests {
        if let Request::Party(PartyRequest::Deliver(Delivery::WebReply {
            reply: Reply::SignedIn { sign_in, .. },
            ..
        })) = request
        {
            return *sign_in;
        }
    }
    panic!("fixture owner did not sign in: {requests:?}");
}

fn gate_edit(sign_in: u64, against: u32, replacement: s::SizedValue) -> Event {
    let s::Value::Gates(gates) = &replacement.value else { panic!("a gates fixture") };
    let value = s::gates_record(gates).encode(&CEILINGS).expect("fixture gates");
    let change = Box::new(settings::Change {
        against,
        items: Box::new([settings::Item {
            setting: settings::Setting::Application { kind: GATES, scope: PROJECT, number: 1 },
            edit: settings::Edit::Set(settings::Value::Application(value)),
        }]),
        running: settings::Running::Stays,
    });
    Event::Party(PartyInput::Act {
        act: Box::new(ops::Act::one(
            ops::Actor::Party {
                reply: ReplyTo::new(Token::new(u64::from(REMOVE_TIER))),
                sign_in,
                key: [REMOVE_TIER; 16],
            },
            ApplicationScope::Deployment,
            ops::Op::ChangeSettings {
                against,
                digest: [REMOVE_TIER; 32],
                projects: settings::application::projects(&change.items),
            },
        )),
        carrying: Some(Carrying::Settings(change)),
        models: Box::new([]),
        kinds: Box::new([KindValue { kind: GATES, scope: PROJECT, number: 1, value: replacement }]),
    })
}

fn store(gates: s::SizedValue, cases: &[Case]) -> StartStore {
    let mut store = StartStore::new();
    let repo = temper_limits_fixtures::start_forge::repository();
    let other = Repository { repository: 2, ..repo.provider };
    let other_repo = forge::Repository { provider: other, name: b"other".as_slice().into(), ..repo.clone() };
    for row in [
        kept(forge::Stored::Repository(repo)),
        kept(forge::Stored::Repository(other_repo)),
        settings_row(
            TRIAGER_KIND,
            s::SizedValue {
                value: s::Value::ProjectTriager(s::ProjectTriager { owner: s::AreaOwner::Role(1) }),
                size: 1,
            },
        ),
        settings_row(GATES, gates),
    ] {
        store.keep(row);
    }
    for (finding, _) in cases {
        store.keep(kept(forge::Stored::Finding(finding.clone())));
    }
    store
}

#[test]
fn removing_a_tier_names_it_at_once_without_changing_the_finding_or_holder() {
    let repository = temper_limits_fixtures::start_forge::repository().provider;
    let other = Repository { repository: 2, ..repository };
    let cases = cases(repository, other);
    let config = configuration();
    let owner = config.core.owners.first().expect("fixture owner").identity.clone();
    let (mut live, env) = open(config, store(gates(repository, other, true), &cases));
    assert_rows(&live, &cases, false);

    let replacement = gates(repository, other, false);
    let sign_in = sign_in(&mut live, &env, owner);
    let against = live.settings_revision();
    engine::step(&mut live, &env, gate_edit(sign_in, against, replacement.clone()));
    let requests = step_start_fixture::settle(&mut live, &env);
    let revised = against.checked_add(1).expect("next fixture revision");
    assert!(
        requests.iter().any(|request| {
            if let Request::Party(PartyRequest::Deliver(Delivery::WebReply {
                reply: Reply::Outcome(Outcome::SettingsChanged { revision }),
                ..
            })) = request
            {
                *revision == revised
            } else {
                false
            }
        }),
        "gate edit did not settle: {requests:?}"
    );
    assert_rows(&live, &cases, true);

    let (restarted, _) = open(configuration(), store(replacement, &cases));
    assert_rows(&restarted, &cases, true);
}
