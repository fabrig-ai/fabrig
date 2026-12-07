//! Finding reads use the tiers taken at start (temper/docs/design/domain/after-landing-runs.md, 1).
use super::step_start_fixture::{self, StartStore};
use skein_forge::api::Repository;
use skein_lib::{Env, Time, Wall};
use temper_engine_domain::{self as engine, Domain, Event, Record};
use temper_engine_domain::{finding_read, findings_document};
use temper_engine_domain_forge::{
    self as forge, BlameStrength, Filer, Finding, FindingBlame, FindingCleared, FindingKind, FindingSignature,
    FindingState, Holder, Severity, settings as s,
};

const PROJECT: u32 = 1;
const NIGHTLY: &[u8] = b"nightly";
const SMOKE: &[u8] = b"smoke";
const TRIAGER_KIND: u32 = 15;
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
fn ci_revision(repository: Repository, nightly: bool, primary: bool) -> Record {
    const HEAD: skein_forge::api::Commit = [5; 32];
    const NIGHTLY_TIER: &[u8] =
        b"[[tiers]]\nname = 'nightly'\nworkflow = 'tier.yml'\nartifact = 'report'\nformat = 'lines'\n";
    const SMOKE_TIER: &[u8] =
        b"[[tiers]]\nname = 'smoke'\nworkflow = 'tier.yml'\nartifact = 'report'\nformat = 'lines'\n";
    const GATE: &[u8] = b"[[gates]]\nname = 'preflight'\nworkflow = 'gate.yml'\nblocking = true\n";
    let file = skein_lib::bytes::concat(&[
        b"format = 1\n",
        if nightly { NIGHTLY_TIER } else { b"" },
        if primary { SMOKE_TIER } else { b"" },
        if primary { GATE } else { b"" },
    ]);
    kept(forge::Stored::RepositoryRevision(forge::RepositoryRevision {
        repository,
        project: PROJECT,
        number: 1,
        commit: Some(HEAD),
        observed: 1,
        files: Box::new([forge::DotTemperFile { path: b".temper/ci.toml".as_slice().into(), bytes: file }]),
        refused: None,
    }))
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

fn open(mut store: StartStore) -> Domain {
    let mut config = step_start_fixture::config(7);
    config.kinds_stock = Box::new([]);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: step_start_fixture::limits() };
    let mut domain = Domain::new(config, &env.limits).expect("fixture configuration");
    engine::step(&mut domain, &env, Event::Restart { pending: false });
    store.run(&mut domain, &env, false);
    assert!(domain.ready());
    domain
}

fn store(nightly: bool, cases: &[Case]) -> StartStore {
    let mut store = StartStore::new();
    let mut repo = temper_limits_fixtures::start_forge::repository();
    repo.role = forge::Role::Owned;
    repo.kinds.push = true;
    let other = Repository { repository: 2, ..repo.provider };
    let other_repo = forge::Repository { provider: other, name: b"other".as_slice().into(), ..repo.clone() };
    for row in [
        ci_revision(repo.provider, nightly, true),
        ci_revision(other, true, false),
        kept(forge::Stored::Repository(repo)),
        kept(forge::Stored::Repository(other_repo)),
        settings_row(
            TRIAGER_KIND,
            s::SizedValue {
                value: s::Value::ProjectTriager(s::ProjectTriager { owner: s::AreaOwner::Role(1) }),
                size: 1,
            },
        ),
    ] {
        store.keep(row);
    }
    for (finding, _) in cases {
        store.keep(kept(forge::Stored::Finding(finding.clone())));
    }
    store
}

#[test]
fn a_tier_missing_on_restart_does_not_change_the_finding_or_holder() {
    let repository = temper_limits_fixtures::start_forge::repository().provider;
    let other = Repository { repository: 2, ..repository };
    let cases = cases(repository, other);
    for (nightly, removed) in [(true, false), (false, true)] {
        let domain = open(store(nightly, &cases));
        assert_rows(&domain, &cases, removed);
    }
}
