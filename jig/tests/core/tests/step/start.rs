//! Direct Core mechanics only. Real journal/store release, crash recovery and
//! the durable readback oracle belong to the reference-root integration.
use jig_core_kit::fixtures::start::{Exchange, Start};
use jig_domain_accounts as accounts;
use jig_domain_contract::{Ask, lifecycle};
use jig_domain_core::test_access;
use jig_domain_core::{
    self as core,
    engine::{Peer, application},
    start::{Failure, LiveSet, Phase},
};
use jig_domain_people as people;
use skein_lib::{Env, Time, Wall};
use skein_world::domain::heap::Meter;

fn start(seed: u64, pending: bool, stored: bool) -> Start {
    let limits = jig_test_profile::limits().engine;
    let engine = jig_test_profile::new_engine(jig_test_profile::config(seed).core, &limits).expect("configured engine");
    let mut start = Start::new(engine, Env { now: Time::ZERO, wall: Wall::from_nanos(10), limits }, pending);
    if stored {
        let mut header = test_access::core(&start.engine).counters.deployment();
        header.commits = 1;
        start.deployment(header);
    }
    start
}

fn account(number: u32) -> accounts::Stored {
    accounts::Stored::Account {
        list: None,
        number,
        provider: 1,
        holder: accounts::Holder::Deployment,
        place: number,
        uses: None,
        subject: Box::new([]),
        display: Box::new([]),
    }
}

#[test]
fn stored_account_bound_keeps_its_detail_for_active_and_pending_starts() {
    for pending in [false, true] {
        let mut h = start(201, pending, true);
        let count = h.env.limits.accounts.accounts.checked_add(1).expect("small fixture account bound");
        for number in 1..=count {
            h.record(core::Record::Accounts(account(number)));
            assert!(h.out.len() <= 1);
        }
        let expected = Failure::AccountsPastLimit {
            failure: accounts::RestoreLimit {
                key: accounts::Key::Account { number: count },
                set: accounts::RestoreSet::Accounts,
                limit: h.env.limits.accounts.accounts,
            },
        };
        assert_eq!(test_access::core(&h.engine).start_failure(), Some(expected.clone()));
        h.refused(Phase::LoadCore, &expected);
        assert!(h.out.is_empty());
    }
}

#[test]
fn stored_people_bytes_keep_the_outer_key_and_bound() {
    let mut h = start(202, false, true);
    let limit = h.env.limits.people.identity_bytes;
    let held = limit.checked_add(1).expect("small fixture identity bound");
    let record = people::Stored::Person {
        number: 41,
        identity: people::Identity {
            key: people::IdentityKey {
                provider: 0,
                subject: vec![b'x'; skein_lib::length::usize_of(held)].into_boxed_slice(),
            },
            login: Box::new([]),
            name: Box::new([]),
        },
    };
    h.record(core::Record::People(record));
    assert_eq!(
        test_access::core(&h.engine).start_failure(),
        Some(Failure::LiveSet {
            set: LiveSet::PeopleBound(people::RestoreBound::IdentityBytes),
            key: core::Key::People(people::Key::Person(41)),
            held: u64::from(held),
            limit: u64::from(limit),
        })
    );
}

#[test]
fn cleanup_acknowledgement_resumes_sweep_and_held_account_outputs_are_metered() {
    let mut h = start(203, false, true);
    let meter = Meter::new();
    meter.start();
    h.record(core::Record::Accounts(account(1)));
    assert!(h.out.len() <= 1);
    h.record(core::Record::Accounts(accounts::Stored::Source {
        account: 1,
        number: 2,
        place: 0,
        kind: accounts::Kind::Key,
        name: Box::new([]),
        held: None,
    }));
    assert!(h.out.len() <= 1);
    h.link();
    assert!(matches!(h.next, Some(Exchange::Commit(_))), "counter cleanup requires a commit");
    let captured = meter.end();
    meter.check(captured, 18_000, &h.env.limits);
    assert!(captured.held() > 0);
    println!("started account loading and held outputs: peak={} held={}", captured.peak(), captured.held());
    let mut saved_counter = false;
    for _ in 0..h.out.len() {
        let number = match h.out.pop().expect("cleanup output") {
            core::Request::Write(core::Write::Save(core::Record::Accounts(accounts::Stored::Next { number }))) => {
                number
            }
            core::Request::Now(Peer::Application(
                application::Out::Workers(_)
                | application::Out::Providers(_)
                | application::Out::SettingsRestored { .. }
                | application::Out::SettingsBrought(_),
            )) => {
                continue;
            }
            other => panic!("only cleanup writes before durable Wires: {other:?}"),
        };
        assert_eq!(number, 3);
        saved_counter = true;
    }
    assert!(saved_counter);
    assert!(h.out.is_empty());
    h.advance();
    h.assert_phase(Phase::Sweep);
    h.advance();
    h.assert_phase(Phase::Switch);
    h.advance();
    h.assert_phase(Phase::Wires);
    assert!(matches!(h.next, Some(Exchange::Commit(_))), "Wires requires release");
    assert!(matches!(h.out.pop(), Some(core::Request::Write(core::Write::Wires))));
    assert!(h.out.is_empty());
    assert!(test_access::core(&h.engine).tasks.checked());
    meter.start();
    h.advance();
    assert!(h.phases.contains(&Some(Phase::AdoptRuns)));
    let released = meter.end();
    meter.check(released, 18_000, &h.env.limits);
    println!("started account release including owned outputs: peak={} held={}", released.peak(), released.held());
    assert!(!test_access::core(&h.engine).tasks.checked());
    assert!(
        h.out
            .into_boxed()
            .iter()
            .any(|out| !matches!(out, core::Request::Ask(_, Ask::Lifecycle(lifecycle::Ask::CatchUp))))
    );
}

#[test]
fn an_empty_start_store_seeds_before_opening() {
    let configured = jig_test_profile::config(204).core;
    let owners = configured.owners.clone();
    let mut h = start(204, false, false);
    h.advance();
    assert!(matches!(h.next, Some(Exchange::Commit(_))), "empty seed requires a commit");
    assert!(!test_access::core(&h.engine).people.ready());
    let mut policy = false;
    let mut deployment_roles = false;
    let mut project_roles = false;
    let mut settings = false;
    for _ in 0..h.out.len() {
        let record = match h.out.pop().expect("seed output") {
            core::Request::Write(core::Write::Save(record)) => record,
            core::Request::Now(Peer::Application(
                application::Out::Catalogue { .. } | application::Out::Workers(_) | application::Out::Providers(_),
            )) => continue,
            other => panic!("unexpected seed output: {other:?}"),
        };
        match record {
            core::Record::People(people::Stored::Deletion { .. } | people::Stored::Policy { .. }) => policy = true,
            core::Record::People(people::Stored::Roles { project, .. }) => {
                if project == people::DEPLOYMENT {
                    deployment_roles = true;
                } else {
                    project_roles = true;
                }
            }
            core::Record::Core(core::CoreRecord::Settings(_)) => settings = true,
            core::Record::People(people::Stored::Person { .. }) => {}
            _ => panic!("unexpected seed family"),
        }
    }
    assert!(policy && deployment_roles && project_roles && settings);
    h.advance();
    h.open();
    assert_eq!(test_access::core(&h.engine).start_phase(), None);
    assert!(test_access::core(&h.engine).people.ready());
    for owner in owners {
        let (person, role) =
            test_access::core(&h.engine).people.role_for_identity(owner.identity, owner.project).expect("seed owner");
        assert_eq!(role, people::Role::Owner);
        assert_eq!(test_access::core(&h.engine).people.role(person, people::DEPLOYMENT), Some(people::Role::Owner));
        assert!(test_access::core(&h.engine).authority.policy(owner.project).is_some());
    }
    assert!(test_access::core(&h.engine).charter(1).is_some());
}
