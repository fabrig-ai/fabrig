//! Forge setting reads show what is in force, with a write-out for kind 14.
use super::*;
use skein_forge_client::RecoveryClock;
use skein_lib::{Env, Queue, Time, Wall};
use temper_engine_domain_forge::settings::{Edit, SettingKey, SettingRow, SettingSlot, SizedValue, Value};
use temper_engine_domain_forge::{
    Config, DotTemperFile, DotTemperRevision, Event, RepositoryRevision, Role, Stored, step,
};
use temper_limits_fixtures::{small, start_forge};
use temper_protocol_temper_dir::{CI_TOML, LANDING_TOML};

const COMMIT: api::Commit = [0xab; 32];

fn owned_repository() -> Repository {
    let mut repository = start_forge::repository();
    repository.role = Role::Owned;
    repository.kinds.read = true;
    repository.kinds.push = true;
    repository
}

fn setting(kind: u32, scope: u32, value: Value) -> Stored {
    Stored::Setting(SettingRow {
        key: SettingKey { kind, scope, number: 1, slot: SettingSlot::Change },
        edit: Edit::Set(SizedValue { value, size: 0 }),
    })
}

fn start(repository: &Repository, revision: Option<Stored>) -> Domain {
    let limits = small().forge;
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut out = Queue::uncapped();
    let config = Config { namespace: b"see".as_slice().into(), writers: Box::default(), push: None };
    let mut forge = Domain::new(&limits, 7, config, &[], &start_forge::configured_forges(), false).unwrap();
    forge.restore_begin(env.wall);
    for record in [Stored::Repository(repository.clone())].into_iter().chain(revision) {
        step(&mut forge, &env, Event::Restore { record }, &mut out);
    }
    step(&mut forge, &env, Event::Restored { clock: RecoveryClock::Monotonic }, &mut out);
    forge
}

#[test]
fn repositories_name_the_forge_host_the_owner_and_name_and_the_landing_branch_of_their_project() {
    let repository = owned_repository();
    let forge = start(&repository, None);
    let identities = repositories(&forge, repository.project);
    let [identity] = &*identities else { panic!("one repository, found {}", identities.len()) };
    assert_eq!(identity.host.as_ref(), repository.host.as_ref());
    assert_eq!((identity.owner.as_ref(), identity.name.as_ref()), (b"owner".as_slice(), b"repo".as_slice()));
    assert_eq!(identity.landing.as_ref(), b"main");
    assert!(repositories(&forge, repository.project + 1).is_empty(), "another project's repository is not named");
}

#[test]
fn landing_reads_the_home_file_values_and_commit() {
    use temper_engine_domain_forge_change::Way;
    const FILE: &[u8] = b"[landing]\nby = 'turn'\ntier_retries = 4\n";
    const FILE_TIER_RETRIES: u32 = 4;
    let mut repository = owned_repository();
    repository.home = true;
    let revision = Stored::DotTemperRevision(DotTemperRevision {
        project: repository.project,
        home: repository.provider,
        number: 1,
        commit: Some(COMMIT),
        method: true,
        delivery_hook: false,
        files: Box::new([DotTemperFile { path: LANDING_TOML.into(), bytes: FILE.into() }]),
        roles: Box::default(),
        observed: 1,
        refused: None,
    });
    let forge = start(&repository, Some(revision));
    let answer = landing(&forge, repository.project);
    assert_eq!(answer.file_commit, Some(COMMIT));
    assert_eq!(answer.by, Way::Turn);
    assert_eq!(answer.after.expect("file landing settings").verdict.retries, FILE_TIER_RETRIES);
}

#[test]
fn gates_read_the_repository_file_or_none() {
    let repository = owned_repository();
    let forge = start(&repository, None);
    let answer = gates(&forge, repository.project, &repository);
    assert_eq!(answer.repository.name.as_ref(), b"owner/repo");
    assert_eq!(answer.source, SeeChecks::None);
    assert!(answer.repository.checks.gates.is_empty());
    assert!(answer.repository.checks.tiers.is_empty());

    let revision = Stored::RepositoryRevision(RepositoryRevision {
        repository: repository.provider,
        project: repository.project,
        number: 1,
        commit: Some(COMMIT),
        files: Box::new([DotTemperFile {
            path: CI_TOML.into(),
            bytes: b"[[gates]]\nname = 'unit'\nworkflow = 'unit.yml'\nblocking = true\n".as_slice().into(),
        }]),
        observed: 1,
        refused: None,
    });
    let forge = start(&repository, Some(revision));
    let answer = gates(&forge, repository.project, &repository);
    assert_eq!(answer.source, SeeChecks::File(COMMIT));
    assert_eq!(answer.repository.checks.gates[0].name.as_ref(), b"unit");
    let other = gates(&forge, repository.project + 1, &repository);
    assert_eq!(other.source, SeeChecks::None);
    assert!(other.repository.checks.gates.is_empty());
    assert!(other.repository.checks.tiers.is_empty());
}

#[test]
fn see_areas_lists_file_owners_and_writes_kind_14_for_a_landing() {
    use temper_engine_domain_forge::AreaInForce;
    use temper_engine_domain_forge::settings::{Area, AreaOwner, ProjectAreas};
    use temper_protocol_temper_dir::{AREAS_TOML, read_areas};
    let mut repository = owned_repository();
    repository.home = true;
    let project = repository.project;
    let ignored =
        Area { name: b"old".as_slice().into(), words: b"Old area".as_slice().into(), owner: AreaOwner::Party(2) };
    let stored = Box::new([
        ignored.clone(),
        Area {
            name: b"store".as_slice().into(),
            words: "The \"café\" store".as_bytes().into(),
            owner: AreaOwner::Role(0),
        },
    ]);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: small().forge };
    let mut out = Queue::uncapped();
    let config = Config { namespace: b"see".as_slice().into(), writers: Box::default(), push: None };
    let mut forge = Domain::new(&env.limits, 7, config, &[], &start_forge::configured_forges(), false).unwrap();
    forge.restore_begin(env.wall);
    for record in [
        Stored::Repository(repository.clone()),
        setting(14, project, Value::ProjectAreas(ProjectAreas { areas: stored.clone() })),
    ] {
        step(&mut forge, &env, Event::Restore { record }, &mut out);
    }
    // The latest settings can supply owners even before a home method file takes over.
    let answer = areas(&forge, project);
    assert_eq!(answer.areas.len(), stored.len());
    let SeeAreaSource::Settings(file) = answer.source else { panic!("kind 14 should be written out") };
    assert!(file.starts_with(b"[[areas]]\n"), "no top-level format");
    let read_back = read_areas(&file).expect("the written kind 14 parses");
    assert_eq!(read_back.areas.len(), stored.len());
    for ((shown, written), stored) in answer.areas.iter().zip(&read_back.areas).zip(&stored) {
        assert_eq!(
            (&shown.name, &shown.words, shown.owner.as_ref()),
            (&stored.name, &stored.words, Some(&stored.owner))
        );
        assert_eq!((&written.name, &written.words), (&stored.name, &stored.words));
    }

    let record = Stored::DotTemperRevision(DotTemperRevision {
        project,
        home: repository.provider,
        number: 4,
        commit: Some(COMMIT),
        method: true,
        delivery_hook: false,
        files: Box::new([DotTemperFile {
            path: AREAS_TOML.into(),
            bytes: b"[[areas]]\nname = 'store'\nwords = 'Current store'\n[[areas]]\nname = 'ci'\nwords = 'Checks'\n"
                .as_slice()
                .into(),
        }]),
        roles: Box::default(),
        observed: 4,
        refused: None,
    });
    step(&mut forge, &env, Event::Restore { record }, &mut out);
    step(&mut forge, &env, Event::Restored { clock: RecoveryClock::Monotonic }, &mut out);
    assert_eq!(
        areas(&forge, project),
        SeeAreas {
            areas: Box::new([
                AreaInForce {
                    name: b"store".as_slice().into(),
                    words: b"Current store".as_slice().into(),
                    owner: Some(AreaOwner::Role(0))
                },
                AreaInForce { name: b"ci".as_slice().into(), words: b"Checks".as_slice().into(), owner: None },
            ]),
            source: SeeAreaSource::File { commit: COMMIT, ignored: Box::new([ignored]) },
        }
    );
}
