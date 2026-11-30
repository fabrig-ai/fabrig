//! The gates read joins the forge's in-force settings and CI file reader.
use super::*;
use skein_forge_client::RecoveryClock;
use skein_lib::{Duration, Env, Queue, Time, Wall};
use temper_engine_domain_forge::settings::{
    Edit, ProjectGates, ProjectLanding, SettingKey, SettingRow, SettingSlot, SizedValue, Value,
};
use temper_engine_domain_forge::{Config, DotTemperFile, Event, Follows, RepositoryRevision, Role, Stored, Tier, step};
use temper_engine_domain_forge_landing::{Gate, GateReport};
use temper_engine_domain_forge_tiers::Format;
use temper_limits_fixtures::{small, start_forge};
use temper_protocol_temper_dir::{CI_TOML, read_ci};

const COMMIT: api::Commit = [0xab; 32];

fn checks(repository: api::Repository) -> RepositoryGates {
    RepositoryGates {
        repository,
        gates: Box::new([
            Gate {
                name: b"unit".as_slice().into(),
                workflow: b"unit.yml".as_slice().into(),
                ignored: Box::new([b"docs".as_slice().into()]),
                blocking: true,
                base: false,
                report: Some(GateReport {
                    artifact: b"report".as_slice().into(),
                    format: Format::Junit,
                    fuzzy: Some(b"Fuzzy".as_slice().into()),
                    matched: None,
                    rest: None,
                }),
            },
            Gate {
                name: b"base".as_slice().into(),
                workflow: b"base.yml".as_slice().into(),
                ignored: Box::default(),
                blocking: false,
                base: true,
                report: None,
            },
        ]),
        tiers: Box::new([Tier {
            name: b"nightly".as_slice().into(),
            workflow: b"nightly.yml".as_slice().into(),
            ignored: Box::default(),
            artifact: b"tests".as_slice().into(),
            format: Format::Lines,
            follows: Follows::Goals,
            span: Some(Duration::from_millis(60_000)),
            description: b"Extended cases".as_slice().into(),
        }]),
    }
}

fn setting(kind: u32, scope: u32, value: Value) -> Stored {
    Stored::Setting(SettingRow {
        key: SettingKey { kind, scope, number: 1, slot: SettingSlot::Change },
        edit: Edit::Set(SizedValue { value, size: 0 }),
    })
}

fn start(repository: &Repository, settings: RepositoryGates, file: Option<Box<[u8]>>) -> Domain {
    let limits = small().forge;
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut out = Queue::uncapped();
    let config = Config { namespace: b"see".as_slice().into(), writers: Box::default(), push: None };
    let mut forge = Domain::new(&limits, 7, config, &[], &start_forge::configured_forges(), false).unwrap();
    forge.restore_begin(env.wall);
    let scope = repository.project;
    for record in [
        Stored::Repository(repository.clone()),
        setting(4, scope, Value::Landing(ProjectLanding { gate_retries: 3, ..ProjectLanding::default() })),
        setting(5, scope, Value::Gates(ProjectGates { repositories: Box::new([settings]) })),
    ] {
        step(&mut forge, &env, Event::Restore { record }, &mut out);
    }
    if let Some(bytes) = file {
        let record = Stored::RepositoryRevision(RepositoryRevision {
            repository: repository.provider,
            project: scope,
            number: 1,
            commit: Some(COMMIT),
            files: Box::new([DotTemperFile { path: CI_TOML.into(), bytes }]),
            observed: 1,
            refused: None,
        });
        step(&mut forge, &env, Event::Restore { record }, &mut out);
    }
    step(&mut forge, &env, Event::Restored { clock: RecoveryClock::Monotonic }, &mut out);
    forge
}

#[test]
fn written_settings_become_the_file_checks_at_the_next_start() {
    let mut repository = start_forge::repository();
    repository.role = Role::Owned;
    repository.kinds.read = true;
    repository.kinds.push = true;
    let context = 2;
    repository.contexts = Box::new([context]);
    let expected = checks(repository.provider);

    let forge = start(&repository, expected.clone(), None);
    let answer = gates(&forge, repository.project, &repository);
    assert_eq!(answer.repository.name.as_ref(), b"owner/repo");
    assert_eq!(answer.repository.checks, expected);
    let SeeChecks::Settings(bytes) = answer.source else { panic!("kind 5 should be written out") };
    assert!(bytes.starts_with(b"[[gates]]\n"), "the file omits its top-level format");
    let file = read_ci(&bytes).expect("the written kind 5 entry parses");
    assert_eq!(file.gates.len(), 2);
    assert_eq!(file.tiers.len(), 1);
    for gate in &file.gates {
        assert_eq!((gate.gate_retries, gate.gate_timeout_ms), (Some(3), None));
    }
    assert_eq!(file.tiers[0].tier_retries, None);

    // A distinct kind 5 entry makes falling back detectable: the exported file
    // must go through the forge's real read_ci and ci_checks on restore.
    let empty = RepositoryGates { repository: repository.provider, gates: Box::default(), tiers: Box::default() };
    let forge = start(&repository, empty, Some(bytes));
    let answer = gates(&forge, repository.project, &repository);
    assert_eq!(answer.source, SeeChecks::File(COMMIT));
    assert_eq!(answer.repository.checks, expected);

    let context_answer = gates(&forge, context, &repository);
    assert_eq!(context_answer.source, SeeChecks::None);
    assert!(context_answer.repository.checks.gates.is_empty());
    assert!(context_answer.repository.checks.tiers.is_empty());
}
