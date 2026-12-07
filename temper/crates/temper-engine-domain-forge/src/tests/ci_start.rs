//! Taking CI and landing files at the start (temper/docs/design/domain/landing-settings.md, 1.4–1.5).
#![expect(clippy::disallowed_methods, clippy::disallowed_types, reason = "ordinary forge world setup and assertions")]
mod project_file;
use super::ci_checks::{GATE_A, GATE_B};
use super::repository_revision::{MAIN, adopted_row};
use super::temper_revision::{PROJECT, World, file};
use super::*;
use crate::settings::{Edit, ProjectGates, ProjectLanding, SettingKey, SettingRow, SettingSlot, SizedValue, Value};
use skein_forge::api;
use temper_engine_domain_forge_landing as policy;
use temper_protocol_temper_dir::CI_TOML;

const STAMP: u64 = 7;
const TIP: api::Commit = [0xab; 32];
pub(crate) const CHECKS: ChecksRevision = ChecksRevision { number: STAMP, commit: TIP };
const ONE_GATE: Limits = Limits { gates: 1, ..LIMITS };
const STOCK: &[u8] = b"stock";
const ALPHA: &[u8] = b"alpha";
const BETA: &[u8] = b"beta";
const BROWSER: &[u8] = b"browser";
const TIER: &str = "[[tiers]]\nname = 'browser'\nworkflow = 'tier.yml'\nartifact = 'report'\nformat = 'lines'\n";
pub(crate) const EMPTY_CI: &[u8] = b"format = 1\n";

pub(super) fn setting(kind: u32, value: Value) -> Stored {
    Stored::Setting(SettingRow {
        key: SettingKey { kind, scope: PROJECT, number: 1, slot: SettingSlot::Change },
        edit: Edit::Set(SizedValue { value, size: 0 }),
    })
}

pub(crate) fn stored_gates(tiers: Box<[Tier]>) -> Stored {
    setting(
        5,
        Value::Gates(ProjectGates {
            repositories: Box::new([RepositoryGates {
                repository: REPO,
                gates: Box::new([policy::Gate {
                    name: STOCK.into(),
                    workflow: b"stock.yml".as_slice().into(),
                    ignored: Box::new([]),
                    blocking: true,
                    base: false,
                    report: None,
                }]),
                tiers,
            }]),
        }),
    )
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

pub(super) fn restore_ci(d: &mut Domain, file: &[u8], landing: ProjectLanding, tiers: Box<[Tier]>) {
    restore_ci_at(d, file, landing, tiers, CHECKS);
}

pub(super) fn restore_ci_at(
    d: &mut Domain,
    file: &[u8],
    landing: ProjectLanding,
    tiers: Box<[Tier]>,
    checks: ChecksRevision,
) {
    for record in [setting(4, Value::Landing(landing)), stored_gates(tiers), revision_at(Some(file), checks)] {
        outputs(d, Event::Restore { record });
    }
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
    for record in [Stored::Repository(adopted), stored_gates(Box::new([]))].into_iter().chain(stored) {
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
    let body = [GATE_A, GATE_B, TIER].concat();
    let mut d = stored_config(&LIMITS, adopted(), Some(revision(Some(body.as_bytes()))));
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(fixtures::opening_row())) });
    start(&mut d, &env());
    assert_eq!(gates(&d), [ALPHA, BETA]);
    let member = d.forming_member(fixtures::CHANGE, LIMITS.gates).expect("train member");
    assert_eq!(member.gates.len(), [ALPHA, BETA].len());
    let configured = crate::tiers::configured_all(&d, REPO);
    assert_eq!(configured.iter().map(|tier| tier.name.as_ref()).collect::<Vec<_>>(), [BROWSER]);
    assert_eq!(d.checks_revision(REPO), Some(CHECKS));
}

#[test]
fn absent_or_unread_ci_leaves_kind_five_in_force() {
    for stored in [None, Some(revision(None))] {
        let mut d = stored_config(&LIMITS, adopted(), stored);
        start(&mut d, &env());
        assert_eq!(gates(&d), [STOCK]);
        assert_eq!(d.checks_revision(REPO), None);
    }
}

#[test]
fn a_read_only_repository_does_not_take_its_file() {
    let mut read_only = adopted();
    read_only.kinds.push = false;
    let mut d = stored_config(&LIMITS, read_only, Some(revision(Some(EMPTY_CI))));
    start(&mut d, &env());
    assert_eq!(gates(&d), [STOCK]);
    assert_eq!(d.checks_revision(REPO), None);
}

#[test]
fn a_file_past_the_start_bound_warns_once_and_falls_back() {
    let body = [GATE_A, GATE_B].concat();
    let mut d = stored_config(&ONE_GATE, adopted(), Some(revision(Some(body.as_bytes()))));
    let out = start(&mut d, &env().with(ONE_GATE));
    assert_eq!(gates(&d), [STOCK]);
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
fn a_saved_read_waits_for_the_next_start() {
    let mut w = World::with_branch(
        19,
        vec![file(CI_TOML, GATE_A.as_bytes()), file(b".forgejo/workflows/alpha.yml", b"on: workflow_dispatch\n")],
        MAIN,
        env(),
    );
    let records = || vec![Stored::Repository(adopted_row(REPO, false)), stored_gates(Box::new([]))];
    w.restart_rows(&records());
    w.settle();
    let saved = w.saved_repositories.last().expect("read saved").clone();
    assert_eq!(saved.ci(), Some(GATE_A.as_bytes()));
    assert_eq!(gates(&w.d), [STOCK]);
    assert_eq!(w.d.checks_revision(REPO), None);
    let expected = ChecksRevision { number: saved.number, commit: saved.commit.expect("a last good commit") };
    let mut rows = records();
    rows.push(Stored::RepositoryRevision(saved));
    w.restart_rows(&rows);
    assert_eq!(gates(&w.d), [ALPHA]);
    assert_eq!(w.d.checks_revision(REPO), Some(expected));
}
