//! Finding reads use the tiers taken at start (temper/docs/design/domain/after-landing-runs.md, 1).
use super::*;
use crate::tests::resume_fixture::{StartStore, config, limits};
use forge::settings as s;
use forge::{
    BlameStrength, Finding, FindingBlame, FindingCleared, FindingKind, FindingSignature, FindingState, Severity,
};
use skein_forge::api::Repository;
use skein_lib::{Time, Wall};
use temper_client_protocol_wire::v1::Record;

const PROJECT: u32 = 1;
const NIGHTLY: &[u8] = b"nightly";
const SMOKE: &[u8] = b"smoke";
const TRIAGER: Holder = Holder::Role(1);
const FILTER: forge::FindingsFilter = forge::FindingsFilter::Triage { state: None, mine: false };

fn kept(row: forge::Stored) -> crate::Record {
    crate::Record::Forge { row: Box::new(row) }
}
fn settings_row(kind: u32, value: s::SizedValue) -> crate::Record {
    kept(forge::Stored::Setting(s::SettingRow {
        key: s::SettingKey { kind, scope: PROJECT, number: 1, slot: s::SettingSlot::Change },
        edit: s::Edit::Set(value),
    }))
}
fn start(store: &mut StartStore, env: &Env<Limits>) -> Domain {
    let mut domain = Domain::new(config(7), &env.limits).unwrap();
    crate::step(&mut domain, env, crate::Event::Restart { pending: false });
    store.run(&mut domain, env, false);
    assert!(domain.ready());
    domain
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
    let size = s::gates_record(&value).measure(&temper_client_protocol_wire::v1::CEILINGS).unwrap();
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
    let listed = document(domain, PROJECT, 0, FILTER, None);
    assert_eq!(listed.rows.len(), cases.len());
    for ((finding, [before, after]), row) in cases.iter().rev().zip(&listed.rows) {
        let expected = if removed { *after } else { *before };
        assert_eq!(row.number, finding.number);
        assert_eq!(row.no_longer_run.as_deref(), expected, "finding {}", row.number);
        assert_eq!(row.holder, TRIAGER);
        assert_eq!(read(domain, PROJECT, finding.number, None).unwrap().row, *row);
        assert_eq!(domain.forge.finding(PROJECT, finding.number), Some(finding));
    }
}

#[test]
fn a_restart_names_a_removed_tier_without_changing_the_finding_or_holder() {
    let env = Env { limits: limits(), now: Time::ZERO, wall: Wall::EPOCH };
    let mut store = StartStore::new();
    let repo = temper_limits_fixtures::start_forge::repository();
    let repository = repo.provider;
    let other = Repository { repository: 2, ..repository };
    let other_repo = forge::Repository { provider: other, name: b"other".as_slice().into(), ..repo.clone() };
    store.keep(kept(forge::Stored::Repository(repo)));
    store.keep(kept(forge::Stored::Repository(other_repo)));
    store.keep(settings_row(
        15,
        s::SizedValue { value: s::Value::ProjectTriager(s::ProjectTriager { owner: AreaOwner::Role(1) }), size: 1 },
    ));
    store.keep(settings_row(5, gates(repository, other, true)));
    let cases = cases(repository, other);
    for (finding, _) in &cases {
        store.keep(kept(forge::Stored::Finding(finding.clone())));
    }
    let mut live = start(&mut store, &env);
    assert_rows(&live, &cases, false);

    let replacement = gates(repository, other, false);
    setting(&mut live, &env, 5, replacement.value.clone());
    assert_rows(&live, &cases, false);
    store.keep(settings_row(5, replacement));
    let restarted = start(&mut store, &env);
    assert_rows(&restarted, &cases, true);
}
