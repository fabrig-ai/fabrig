use jig_conformance::referee::Promise;
use jig_conformance_world::SendStory;
use jig_conformance_world::{
    Config, actions,
    negative::{Fault, world},
};

#[test]
fn a_named_person_executor_uses_its_stored_project_role() {
    use jig_domain_core as core;
    use jig_domain_people as people;
    use jig_domain_tasks as tasks;
    use jig_test_domain as root;
    use std::collections::BTreeMap;

    let mut world = jig_conformance_world::world(Config::new(31, false, 2, None), 31);
    world.drain().expect("faithful startup");
    let mut records: BTreeMap<_, _> = world
        .store
        .rows
        .iter()
        .filter_map(|(key, record)| match (key, record) {
            (root::Key::Core(key), root::Record::Core(record)) => Some((key.clone(), record.clone())),
            _ => None,
        })
        .collect();
    let mut task = records
        .values()
        .find_map(|record| match record {
            core::Record::Tasks(tasks::Stored::Live(row)) => Some(row.as_ref().clone()),
            _ => None,
        })
        .expect("live caller");
    task.part = tasks::ExecutorPart::new(tasks::Executor::Person(tasks::PersonAddress::Person(3)));
    records.insert(
        core::Key::People(people::Key::Roles(task.project)),
        core::Record::People(people::Stored::Roles {
            project: task.project,
            holdings: Box::new([people::Holding { person: 3, role: people::Role::Member }]),
        }),
    );
    let borrowed = records.iter().map(|(key, record)| (key.clone(), record)).collect();
    assert_eq!(jig_conformance::core::task(&task, &borrowed).executor, (2, people::Role::Member.number()));
    task.part =
        tasks::ExecutorPart::new(tasks::Executor::Person(tasks::PersonAddress::Role(people::Role::Observer.number())));
    assert_eq!(jig_conformance::core::task(&task, &borrowed).executor, (2, people::Role::Observer.number()));
    task.part = tasks::ExecutorPart::new(tasks::Executor::Person(tasks::PersonAddress::Person(4)));
    assert_eq!(
        jig_conformance::core::task(&task, &borrowed).executor,
        (2, u32::MAX),
        "an absent role is never the owner"
    );
    task.part = tasks::ExecutorPart::new(tasks::Executor::Person(tasks::PersonAddress::Person(3)));
    let number = task.number;
    let project = task.project;
    let record = core::Record::Tasks(tasks::Stored::Live(Box::new(task)));
    records.insert(record.key(), record);
    let mut projection = jig_conformance::core::Projection::default();
    let borrowed = records.iter().map(|(key, record)| (key.clone(), record)).collect();
    assert_eq!(projection.snapshot(1, &borrowed).tasks[&number].executor, (2, people::Role::Member.number()));
    let changed = core::Record::People(people::Stored::Roles {
        project,
        holdings: Box::new([people::Holding { person: 3, role: people::Role::Observer }]),
    });
    projection.submitted(&jig_conformance::core::Commit {
        number: 2,
        writes: vec![jig_conformance::core::Write::Save(&changed)],
    });
    records.insert(changed.key(), changed);
    let borrowed = records.iter().map(|(key, record)| (key.clone(), record)).collect();
    let updated = projection.snapshot(2, &borrowed);
    assert_eq!(updated.tasks[&number].executor, (2, people::Role::Observer.number()));
    assert_eq!(updated, jig_conformance::core::snapshot(&borrowed));
}

#[test]
fn a_task_requested_work_root_projects_only_its_person_funder() {
    use jig_conformance::{Durable, core as evidence, referee::Source};
    use jig_domain_core as core;
    use jig_domain_tasks as tasks;
    use std::collections::BTreeMap;

    let mut world = actions::world(31, false);
    world.drain().expect("faithful startup");
    let store = world.store.view(true);
    let mut task = store
        .rows
        .iter()
        .find_map(|(_, row)| match row {
            core::Record::Tasks(tasks::Stored::Live(task)) => Some(task.clone()),
            _ => None,
        })
        .expect("live caller");
    let requester = task.number;
    let person = 3;
    task.number += 1;
    task.work = task.number;
    task.requester = tasks::Party::Task(requester);
    for (funder, party_work) in [
        (tasks::Funder::Pool { project: task.project, person, period: 1 }, BTreeMap::from([(task.number, person)])),
        (tasks::Funder::Task(requester), BTreeMap::new()),
    ] {
        task.funder = funder;
        let row = core::Record::Tasks(tasks::Stored::Live(task.clone()));
        let records = BTreeMap::from([(row.key(), &row)]);
        let snapshot = evidence::Projection::default().snapshot(1, &records);
        assert_eq!(snapshot.tasks[&task.number].source, Source::Task(requester));
        assert_eq!(snapshot.party_work, party_work, "{funder:?}");
        assert_eq!(snapshot, evidence::snapshot(&records));
    }
}

#[test]
fn an_observer_finding_reaches_the_harness_with_seed_and_trace() {
    use jig_domain_core as core;
    use jig_domain_tasks as tasks;
    use jig_test_domain as root;

    let mut world = jig_conformance_world::traced_world(Config::new(31, false, 2, None), 31, true);
    world.drain().expect("faithful startup");
    let line = world
        .store
        .rows
        .values_mut()
        .find_map(|record| match record {
            root::Record::Core(core::Record::Tasks(tasks::Stored::Activity(line))) => Some(line),
            root::Record::Core(_) | root::Record::Connector { .. } => None,
        })
        .expect("durable activity");
    line.at = skein_lib::Wall::from_nanos(line.at.as_nanos() + 1);
    world.store.applied += 1;
    let failure = world.drain().expect_err("observer finding must leave the adapter");
    assert_eq!(failure.promise, Promise::Commit);
    assert!(failure.why.contains("seed 31: immutable activity row changed"), "{failure:?}");
    assert!(failure.why.contains("output "), "trace accompanies the finding: {failure:?}");
}

#[test]
fn an_ordered_commit_view_refuses_an_overdrawn_funding_row() {
    use jig_conformance::{Durable, core as evidence};
    use jig_domain_core as core;
    use jig_domain_tasks as tasks;
    use jig_test_domain as root;

    let mut world = actions::world(31, false);
    world.drain().expect("faithful startup");
    let (key, ledger) = world
        .store
        .rows
        .iter()
        .find_map(|(key, row)| match row {
            root::Record::Core(core::Record::Tasks(tasks::Stored::Ledger(ledger))) => Some((key.clone(), *ledger)),
            _ => None,
        })
        .expect("funding ledger");
    let mut overdrawn = ledger;
    overdrawn.numbers.spent = ledger.numbers.budget + 1;
    let row = core::Record::Tasks(tasks::Stored::Ledger(overdrawn));
    let applied = world.store.applied + 1;
    world
        .peers
        .observer
        .submitted(
            Some(evidence::Commit { number: applied, writes: vec![evidence::Write::Save(&row)] }),
            Vec::new(),
            || world.store.view(true),
        )
        .expect("submit funding row");
    world.store.rows.insert(key, root::Record::Core(row));
    world.store.applied = applied;
    let mut view = world.store.view(false);
    view.rows = evidence::Rows::ordered(world.store.rows.iter().filter_map(|(key, row)| match (key, row) {
        (root::Key::Core(key), root::Record::Core(row)) => Some((key, row)),
        _ => None,
    }));
    let now = world.clock().now;
    world.peers.observer.durable(now, &view).expect("translate the written ledger");
    let failure = world
        .peers
        .observer
        .take()
        .into_iter()
        .try_for_each(|observed| world.referee.observe(now, observed))
        .expect_err("the commit overdrew a funding period");
    assert_eq!(failure.promise, Promise::Spend);
    assert_eq!(failure.why, "a funding period or person pool overdraws its allotment");
}

#[test]
fn a_removed_holder_cannot_authorize_a_new_task() {
    use jig_domain_core as core;
    use jig_domain_people as people;
    use jig_domain_tasks as tasks;
    use jig_test_domain as root;

    let mut world = actions::world(31, false);
    world.drain().expect("faithful startup");
    let mut task = world
        .store
        .rows
        .values()
        .find_map(|row| match row {
            root::Record::Core(core::Record::Tasks(tasks::Stored::Live(task))) => Some(task.clone()),
            _ => None,
        })
        .expect("live caller");
    let roles = root::Key::Core(core::Key::People(people::Key::Roles(task.project)));
    let Some(root::Record::Core(core::Record::People(people::Stored::Roles { holdings, .. }))) =
        world.store.rows.get_mut(&roles)
    else {
        panic!("the caller's project roles")
    };
    task.requester = tasks::Party::Person(holdings.first().expect("project holder").person);
    *holdings = Box::new([]);
    // The broken root writes a new admission using its view of the old role.
    let number = task.number + 1;
    task.number = number;
    let row = root::Record::Core(core::Record::Tasks(tasks::Stored::Live(task)));
    world.store.rows.insert(row.key(), row);
    world.store.applied += 1;
    let failure = world.iterate().expect_err("a removed role cannot grant new authority");
    assert_eq!(failure.promise, Promise::Authority);
    assert_eq!(failure.why, format!("task {number} exceeds policy or its authority source"));
}

#[test]
fn every_broken_root_is_caught_from_durable_rows_and_outside_deliveries() {
    for (fault, promise) in [
        (Fault::EarlyOutput, Promise::Commit),
        (Fault::SplitDecision, Promise::Spend),
        (Fault::AdmissionAfterMutation, Promise::Spend),
        (Fault::WrongRestart, Promise::Order),
        (Fault::UncheckedEffect, Promise::Spend),
        (Fault::WrongKind, Promise::Authority),
    ] {
        let mut world = world(fault);
        let failure = if matches!(fault, Fault::EarlyOutput | Fault::WrongRestart) {
            world.drain().expect_err("the root corruption must be visible")
        } else {
            world.drain().expect("fault waits for an effect");
            actions::effect(&mut world, 1);
            world.drain().expect_err("the root corruption must be visible")
        };
        assert_eq!(failure.promise, promise, "{fault:?}: {failure:?}");
    }
}

#[test]
fn every_broken_connector_is_caught_from_fake_systems_and_durable_attempts() {
    for fault in [Fault::RepeatedEffect, Fault::StaleVerdict, Fault::ForgottenDeadline, Fault::DifferentDecision] {
        let mut world = world(fault);
        world.drain().expect("faithful startup");
        if fault == Fault::StaleVerdict {
            world.advance(61_000_000_000);
            world.drain().expect("the recorded judge fact ages past its freshness");
        }
        if matches!(fault, Fault::ForgottenDeadline | Fault::DifferentDecision) {
            world.systems.hold_writes = true;
        }
        actions::effect(&mut world, 1);
        let failure = if matches!(fault, Fault::ForgottenDeadline | Fault::DifferentDecision) {
            world.drain().expect("initial decision is faithful and uncertain");
            let (number, pending) = world.systems.pending_writes[0].clone();
            world.crash().expect("cold store retains the initial decision");
            world.drain().expect("reconstructed connector awaits the retained system response");
            let event = world.systems.fakes[usize::from(number - 1)].answer(pending, jig_test_system::Fault::Late);
            world.send_story(jig_test_domain::Event::Connector {
                number,
                event: jig_test_connector::Event::System(event),
            });
            world.drain().expect_err("a second step must preserve decision and deadline")
        } else {
            world.drain().expect_err("the connector corruption must be visible")
        };
        let promise = if fault == Fault::StaleVerdict { Promise::Authority } else { Promise::Once };
        assert_eq!(failure.promise, promise, "{fault:?}: {failure:?}");
    }
}

#[test]
fn the_same_boundaries_accept_a_faithful_root_and_connector_across_restart() {
    let mut world = world(Fault::None);
    world.drain().expect("faithful startup");
    world.systems.hold_writes = true;
    actions::effect(&mut world, 1);
    world.drain().expect("faithful initial decision");
    world.crash().expect("faithful cold store");
    world.drain().expect("deadline and decision survive");
    world.systems.hold_writes = false;
    world.advance(2_000_000_000);
    world.drain().expect("faithful retry");
    assert_eq!(world.systems.fakes[0].observed().iter().filter(|effect| effect.applied).count(), 1);
}
