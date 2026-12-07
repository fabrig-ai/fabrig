use super::*;
use skein_lib::{Env, Queue, Time, Wall};

#[test]
fn stock_needs_only_ask_person_owners_and_keep_the_first_eight_projects() {
    use jig_domain_contract::{ops::Role, settings::Member};
    const PROJECTS: u32 = 9;
    const METHOD_COMMIT: skein_forge::api::Commit = [0xab; 32];
    const SINCE: Wall = Wall::from_nanos(42);
    let mut limits = temper_engine_step_kit::start::limits();
    limits.forge.repositories = PROJECTS;
    limits.forge.client.repositories = PROJECTS;
    limits.forge.judge_projects = PROJECTS;
    let room = skein_lib::usize_of(limits.journal.result_bytes.max(limits.journal.transcript_bytes));
    let env = Env { limits: limits.forge, now: Time::ZERO, wall: SINCE };
    let mut forge = forge::Domain::new(
        &env.limits,
        7,
        forge::Config { push: None, namespace: b"test".as_slice().into(), writers: Box::new([]) },
        &[],
        &temper_limits_fixtures::start_forge::configured_forges(),
        false,
    )
    .expect("forge fixture");
    forge.restore_begin(SINCE);
    let mut requests = Queue::uncapped();
    let mut rosters = List::with_capacity(PROJECTS);
    for project in 1..=PROJECTS {
        let name = skein_lib::Decimal::of(u64::from(project));
        let mut home = temper_limits_fixtures::start_forge::repository();
        home.project = project;
        home.home = true;
        home.role = forge::Role::Owned;
        home.provider.repository = project;
        home.name = name.as_bytes().into();
        let revision = forge::DotTemperRevision {
            project,
            home: home.provider,
            number: 3,
            commit: Some(METHOD_COMMIT),
            method: true,
            delivery_hook: false,
            files: Box::new([forge::DotTemperFile {
                path: b".temper/ways.toml".as_slice().into(),
                bytes: b"offer = ['missing']\n".as_slice().into(),
            }]),
            roles: Box::default(),
            observed: 3,
            refused: None,
        };
        for record in [forge::Stored::Repository(home), forge::Stored::DotTemperRevision(revision)] {
            forge::step(&mut forge, &env, forge::Event::Restore { record }, &mut requests);
        }
        rosters
            .push(Roster {
                scope: project,
                members: Box::new(
                    [
                        (1, PartyKind::Person, Role::Owner),
                        (2, PartyKind::Person, Role::Maintainer),
                        (3, PartyKind::Service, Role::Owner),
                    ]
                    .map(|(number, kind, role)| Member {
                        number,
                        kind,
                        role,
                        identity: forge::user_key(1, number),
                    }),
                ),
            })
            .expect("one roster per project");
    }
    forge::step(
        &mut forge,
        &env,
        forge::Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic },
        &mut requests,
    );
    let (owner, _) = stock_needs(&forge, 1, rosters.as_slice(), room);
    assert_eq!(owner.len(), 8);
    for (row, project) in owner.iter().zip(1..=8) {
        let forge::InForce::Stock(cause) = forge.temper_in_force(project) else { panic!("faulting method") };
        assert_eq!((row.project, row.commit, &row.words, row.since), (project, METHOD_COMMIT, &cause.words, SINCE));
    }
    for party in [2, 3, 4] {
        assert!(stock_needs(&forge, party, rosters.as_slice(), room).0.is_empty(), "party {party}");
    }
}
