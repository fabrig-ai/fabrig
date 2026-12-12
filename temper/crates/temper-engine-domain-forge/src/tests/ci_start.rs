//! Taking CI and landing files at the start (temper/docs/design/domain/landing-settings.md, 1.4–1.5).
#![expect(clippy::disallowed_methods, clippy::disallowed_types, reason = "ordinary forge world setup and assertions")]
pub(crate) mod project_file;
use super::ci_checks::{GATE_A, GATE_B};
use super::repository_revision::{MAIN, adopted_row};
use super::temper_revision::{PROJECT, World, file};
use super::*;
use crate::settings::{Edit, SettingKey, SettingRow, SettingSlot, SizedValue, Value};
use skein_forge::api;
use temper_protocol_temper_dir::CI_TOML;

const STAMP: u64 = 7;
const TIP: api::Commit = [0xab; 32];
pub(crate) const CHECKS: ChecksRevision = ChecksRevision { number: STAMP, commit: TIP };
const ONE_GATE: Limits = Limits { gates: 1, ..LIMITS };
const ALPHA: &[u8] = b"alpha";
const BETA: &[u8] = b"beta";
const BROWSER: &[u8] = b"browser";
const TIER: &str = "[[tiers]]\nname = 'browser'\nworkflow = 'tier.yml'\nartifact = 'report'\nformat = 'lines'\n";
const RESULTS: &str = "results = 'results'\n";
pub(crate) const EMPTY_CI: &[u8] = b"format = 1\n";

pub(super) fn setting(kind: u32, value: Value) -> Stored {
    Stored::Setting(SettingRow {
        key: SettingKey { kind, scope: PROJECT, number: 1, slot: SettingSlot::Change },
        edit: Edit::Set(SizedValue { value, size: 0 }),
    })
}

pub(crate) fn revision(file: Option<&[u8]>) -> Stored {
    revision_at(file, CHECKS)
}

pub(super) fn revision_at(file: Option<&[u8]>, checks: ChecksRevision) -> Stored {
    Stored::RepositoryRevision(RepositoryRevision {
        repository: REPO,
        project: PROJECT,
        number: checks.number,
        commit: Some(checks.commit),
        observed: checks.number,
        files: match file {
            Some(bytes) => Box::new([DotTemperFile { path: CI_TOML.into(), bytes: bytes.into() }]),
            None => Box::new([]),
        },
        refused: None,
    })
}

pub(super) fn restore_ci(d: &mut Domain, file: &[u8]) {
    outputs(d, Event::Restore { record: revision(Some(file)) });
}

fn start(d: &mut Domain, clock: &Env<Limits>) -> Box<[Request]> {
    let mut out = Queue::uncapped();
    step(d, clock, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic }, &mut out);
    collected(out)
}

fn stored_config(limits: &Limits, adopted: Repository, stored: Option<Stored>) -> Domain {
    let mut d = domain_with_limits(limits);
    let clock = env().with(*limits);
    d.restore_begin(clock.wall);
    for record in [Stored::Repository(adopted)].into_iter().chain(stored) {
        step(&mut d, &clock, Event::Restore { record }, &mut Queue::uncapped());
    }
    d
}

fn gates(d: &Domain) -> Vec<&[u8]> {
    d.repository_gates(PROJECT, REPO)
        .expect("configured repository")
        .gates
        .iter()
        .map(|gate| gate.name.as_ref())
        .collect()
}

#[test]
fn start_takes_only_the_files_checks_in_order() {
    let body = [GATE_A, GATE_B, TIER, RESULTS].concat();
    let mut d = stored_config(&LIMITS, adopted(), Some(revision(Some(body.as_bytes()))));
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(fixtures::opening_row())) });
    start(&mut d, &env());
    assert_eq!(gates(&d), [ALPHA, BETA]);
    let member = d.forming_member(fixtures::CHANGE, LIMITS.gates).expect("train member");
    assert_eq!(member.gates.len(), [ALPHA, BETA].len());
    let configured = crate::tiers::configured_all(&d, REPO);
    assert_eq!(configured.iter().map(|tier| tier.name.as_ref()).collect::<Vec<_>>(), [BROWSER]);
    assert_eq!(configured[0].results.as_deref(), Some(b"results".as_slice()));
    assert_eq!(d.checks_revision(REPO), Some(CHECKS));
}

#[test]
fn absent_or_unread_ci_has_no_checks() {
    for stored in [None, Some(revision(None))] {
        let mut d = stored_config(&LIMITS, adopted(), stored);
        start(&mut d, &env());
        assert_eq!(d.repository_gates(PROJECT, REPO), None);
        assert_eq!(d.checks_revision(REPO), None);
    }
}

#[test]
fn a_read_only_repository_does_not_take_its_file() {
    let mut read_only = adopted();
    read_only.kinds.push = false;
    let mut d = stored_config(&LIMITS, read_only, Some(revision(Some(EMPTY_CI))));
    start(&mut d, &env());
    assert_eq!(d.repository_gates(PROJECT, REPO), None);
    assert_eq!(d.checks_revision(REPO), None);
}

#[test]
fn a_file_past_the_start_bound_warns_once_and_falls_back() {
    let body = [GATE_A, GATE_B].concat();
    let mut d = stored_config(&ONE_GATE, adopted(), Some(revision(Some(body.as_bytes()))));
    let out = start(&mut d, &env().with(ONE_GATE));
    assert_eq!(d.repository_gates(PROJECT, REPO), None);
    assert_eq!(d.checks_revision(REPO), None);
    let fault = b".temper/ci.toml:5: gates: passes forge.gates";
    let line = [b"org/repo: .temper/ci.toml at abababababab is not taken at this start: ".as_slice(), fault].concat();
    assert_eq!(warnings(&out), [line.as_slice()]);
    assert_eq!(
        d.checks_not_taken(REPO),
        Some(&DotTemperRefusal { commit: Some(TIP), observed: STAMP, words: fault.as_slice().into() })
    );

    let mut next = stored_config(&LIMITS, adopted(), Some(revision(Some(body.as_bytes()))));
    start(&mut next, &env());
    assert_eq!(next.checks_revision(REPO), Some(CHECKS));
    assert!(next.checks_not_taken(REPO).is_none());
}

fn warnings(out: &[Request]) -> Vec<&[u8]> {
    out.iter()
        .filter_map(|request| if let Request::StartupWarning { line } = request { Some(line.as_ref()) } else { None })
        .collect()
}

#[test]
fn a_saved_read_takes_the_repository_checks_at_once() {
    let mut w = World::with_branch(
        19,
        vec![file(CI_TOML, GATE_A.as_bytes()), file(b".forgejo/workflows/alpha.yml", b"on: workflow_dispatch\n")],
        MAIN,
        env(),
    );
    let records = || vec![Stored::Repository(adopted_row(REPO, false))];
    w.restart_rows(&records());
    w.settle();
    let saved = w.saved_repositories.last().expect("read saved").clone();
    assert_eq!(saved.ci(), Some(GATE_A.as_bytes()));
    let expected = ChecksRevision { number: saved.number, commit: saved.commit.expect("a last good commit") };
    assert_eq!(gates(&w.d), [ALPHA]);
    assert_eq!(w.d.checks_revision(REPO), Some(expected));
}

#[test]
fn a_results_only_revision_keeps_the_tier_key() {
    let mut w = World::with_branch(
        19,
        vec![file(CI_TOML, TIER.as_bytes()), file(b".forgejo/workflows/tier.yml", b"on: workflow_dispatch\n")],
        MAIN,
        env(),
    );
    w.restart_rows(&[Stored::Repository(adopted_row(REPO, false))]);
    w.settle();
    let tier = &crate::tiers::configured_all(&w.d, REPO)[0];
    assert_eq!(tier.results, None);
    let key = tiers::definition_key(tier);
    assert!(matches!(key, temper_engine_domain_forge_landing::Keyed::Key(_)));

    let with_results = [TIER, RESULTS].concat();
    for (body, results) in [(with_results.as_bytes(), Some(b"results".as_slice())), (TIER.as_bytes(), None)] {
        let tip = w.push(MAIN, CI_TOML, body);
        w.trigger_repository(REPO, MAIN, Some(tip));
        w.settle();
        let tier = &crate::tiers::configured_all(&w.d, REPO)[0];
        assert_eq!(tier.results.as_deref(), results);
        assert_eq!(tiers::definition_key(tier), key);
    }
}
