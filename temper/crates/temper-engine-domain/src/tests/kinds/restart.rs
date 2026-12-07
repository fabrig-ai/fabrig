//! What waits for the next start (temper/docs/design/domain/landing-settings.md, 1.4).

use super::*;
use crate::{ForgeRead, ForgeReadAnswer, RestartAnswer, RestartRow};
use jig_domain_core::reads::{Answer, Why};
use jig_domain_people::{ApplicationScope, DEPLOYMENT, Role};

const EMPTY: &[u8] = b"format = 1\n";
const PAST_GATE_BOUND: &[u8] = b"[[gates]]\nname = 'alpha'\nworkflow = 'alpha.yml'\nblocking = true\n\n[[gates]]\nname = 'beta'\nworkflow = 'beta.yml'\nblocking = true\n";

fn owner(repositories: u32) -> (Domain, Env<RootLimits>) {
    let mut limits = resume_fixture::limits();
    limits.forge.repositories = repositories;
    limits.forge.client.repositories = repositories;
    limits.forge.gates = 1;
    let (mut domain, env) = ready_reader(
        root_with_limits(&limits),
        Some(Role::Owner),
        DEPLOYMENT,
        jig_domain_people::IdentityKey { provider: 0, subject: b"reader".as_slice().into() },
    );
    domain.forge.restore_begin(env.wall);
    (domain, env)
}

fn read_restart(domain: &mut Domain, env: &Env<RootLimits>) -> RestartAnswer {
    let reply = read_forge(domain, env, READ_SIGN_IN, ApplicationScope::Deployment, ForgeRead::Restart);
    let Delivery::ForgeRead { reply: READ_REPLY, answer: ForgeReadAnswer::Restart(answer) } = reply else {
        panic!("the deployment owner's restart read: {reply:?}");
    };
    answer
}

fn adopted(project: u32, number: u32, name: &[u8]) -> forge::Repository {
    let mut repo = owned_repository(1);
    repo.project = project;
    repo.home = false;
    repo.provider.repository = number;
    repo.name = name.into();
    repo
}

fn seed(domain: &mut Domain, env: &Env<RootLimits>, record: forge::Stored) {
    forge::step(
        &mut domain.forge,
        &env.with(env.limits.forge),
        forge::Event::Restore { record },
        &mut Queue::uncapped(),
    );
}

fn save_revision(
    domain: &mut Domain,
    env: &Env<RootLimits>,
    repo: &forge::Repository,
    number: u8,
    file: Option<&[u8]>,
) {
    seed(
        domain,
        env,
        forge::Stored::RepositoryRevision(forge::RepositoryRevision {
            repository: repo.provider,
            project: repo.project,
            number: u64::from(number),
            commit: Some([number; 32]),
            files: match file {
                Some(file) => {
                    Box::new([forge::DotTemperFile { path: b".temper/ci.toml".as_slice().into(), bytes: file.into() }])
                }
                None => Box::new([]),
            },
            observed: u64::from(number),
            refused: None,
        }),
    );
}

fn take_at_start(domain: &mut Domain, env: &Env<RootLimits>) {
    forge::step(
        &mut domain.forge,
        &env.with(env.limits.forge),
        forge::Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic },
        &mut Queue::uncapped(),
    );
}

fn row(name: &[u8], number: u8) -> RestartRow {
    RestartRow {
        name: name.into(),
        revision: forge::ChecksRevision { number: u64::from(number), commit: [number; 32] },
    }
}

#[test]
fn only_the_deployment_owner_reads_restart() {
    let (mut domain, env) = reader(Some(Role::Owner));
    assert_eq!(read_restart(&mut domain, &env), RestartAnswer { rows: Box::new([]), more: 0 });
    for (role, held, sign_in, scope, why) in [
        (Role::Observer, DEPLOYMENT, READ_SIGN_IN, ApplicationScope::Deployment, Why::Unknown),
        (Role::Owner, DEPLOYMENT, READ_SIGN_IN, ApplicationScope::Project(PROJECT), Why::Unknown),
        (Role::Owner, PROJECT, READ_SIGN_IN, ApplicationScope::Project(PROJECT), Why::Unknown),
        (Role::Owner, PROJECT, READ_SIGN_IN, ApplicationScope::Deployment, Why::Unknown),
        (Role::Owner, DEPLOYMENT, READ_SIGN_IN + 1, ApplicationScope::Deployment, Why::SignedOut),
    ] {
        let (mut domain, env) = reader_in(Some(role), held);
        assert_eq!(
            read_forge(&mut domain, &env, sign_in, scope, ForgeRead::Restart),
            Delivery::Read { reply: READ_REPLY, answer: Answer::None(why) },
            "{role:?} of {held}, reading {scope:?}",
        );
    }
}

#[test]
fn restart_names_only_the_added_changed_and_removed_files() {
    let (mut domain, env) = owner(8);
    let [changed, added, removed, equal, unread, absent, refused, mut read_only] = [
        (1, b"changed".as_slice()),
        (2, b"added"),
        (3, b"removed"),
        (4, b"equal"),
        (5, b"unread"),
        (6, b"absent"),
        (7, b"refused"),
        (8, b"read-only"),
    ]
    .map(|(number, name)| adopted(PROJECT, number, name));
    for repo in [&changed, &added, &removed, &equal, &unread, &absent, &refused, &read_only] {
        seed(&mut domain, &env, forge::Stored::Repository(repo.clone()));
    }
    for repo in [&changed, &removed, &equal, &read_only] {
        save_revision(&mut domain, &env, repo, 1, Some(EMPTY));
    }
    save_revision(&mut domain, &env, &absent, 1, None);
    save_revision(&mut domain, &env, &refused, 1, Some(PAST_GATE_BOUND));
    take_at_start(&mut domain, &env);
    keep_landing(&mut domain, &env, settings::ProjectLanding { temper_dir_sign_off: false, ..Default::default() });
    domain.forge.keep_settings(
        &env.with(env.limits.forge),
        3,
        None,
        &[settings::Asked {
            kind: 5,
            scope: PROJECT,
            number: 1,
            edit: settings::Edit::Set(settings::SizedValue {
                size: 0,
                value: settings::Value::Gates(settings::ProjectGates {
                    repositories: Box::new([forge::RepositoryGates {
                        repository: absent.provider,
                        gates: Box::new([]),
                        tiers: Box::new([]),
                    }]),
                }),
            }),
        }],
        &mut Queue::uncapped(),
    );
    assert_eq!(read_restart(&mut domain, &env), RestartAnswer { rows: Box::new([]), more: 0 });

    save_revision(&mut domain, &env, &changed, 2, Some(b"format = 1\n# revised\n"));
    save_revision(&mut domain, &env, &added, 1, Some(EMPTY));
    save_revision(&mut domain, &env, &removed, 2, None);
    save_revision(&mut domain, &env, &read_only, 2, None);
    read_only.kinds.push = false;
    seed(&mut domain, &env, forge::Stored::Repository(read_only));
    assert_eq!(
        read_restart(&mut domain, &env),
        RestartAnswer {
            rows: Box::new([row(b"org/changed", 2), row(b"org/added", 1), row(b"org/removed", 2)]),
            more: 0
        },
    );

    // A valid replacement isn't the same revision this start refused.
    save_revision(&mut domain, &env, &refused, 2, Some(EMPTY));
    assert_eq!(
        read_restart(&mut domain, &env),
        RestartAnswer {
            rows: Box::new([
                row(b"org/changed", 2),
                row(b"org/added", 1),
                row(b"org/removed", 2),
                row(b"org/refused", 2)
            ]),
            more: 0,
        },
    );
}

#[test]
fn restart_keeps_32_in_project_then_repository_order() {
    const COUNT: u32 = 35;
    let (mut domain, env) = owner(COUNT);
    take_at_start(&mut domain, &env);
    for number in (1..=COUNT).rev() {
        let project = if number <= 2 { PROJECT + 1 } else { PROJECT };
        let repo = adopted(project, number, skein_lib::Decimal::of(u64::from(number)).as_bytes());
        seed(&mut domain, &env, forge::Stored::Repository(repo.clone()));
        save_revision(&mut domain, &env, &repo, u8::try_from(number).unwrap(), Some(EMPTY));
    }
    let answer = read_restart(&mut domain, &env);
    assert_eq!(answer.rows.len(), 32);
    assert_eq!(answer.more, 3);
    for (index, number) in (3_u8..=34).enumerate() {
        let digits = skein_lib::Decimal::of(u64::from(number));
        let name = skein_lib::bytes::concat(&[b"org/", digits.as_bytes()]);
        assert_eq!(answer.rows.get(index), Some(&row(&name, number)), "row {index}");
    }
}
