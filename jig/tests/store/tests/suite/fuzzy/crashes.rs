use jig_store_world::{
    World,
    referee::Referee,
    root::{self, LIVE},
};
use skein_lib::Rng;
use skein_world::{
    sweep::{Case, cases},
    this_test,
};
use std::convert::Infallible;

fn history_world() -> World {
    World::history_world()
}
#[test]
fn history_commits_crashed_at_every_file_operation_recover_whole() {
    for number in [2, 3] {
        let mut reference = history_world();
        if number == 3 {
            assert_eq!(reference.commit(root::history_commit(2)), Some(2));
        }
        assert_eq!(reference.commit(root::history_commit(number)), Some(number));
        let operations = reference.operation_count();
        for cut in 0..=operations {
            let mut world = history_world();
            if number == 3 {
                assert_eq!(world.commit(root::history_commit(2)), Some(2));
            }
            world.cut_at(cut);
            let acknowledged = world.commit(root::history_commit(number));
            assert!(world.reached_cut(), "cut {cut} of {operations}");
            world.crash(u64::from(cut));
            let restored = world.reopen();
            Referee::check(&world.model, &restored)
                .unwrap_or_else(|error| panic!("history commit {number}, cut {cut}: {error:?}"));
            if acknowledged.is_some() {
                assert_eq!(restored.last, number);
            }
            let inventory = world.retained();
            assert!(inventory.keys().all(|key| jig_protocol_store::keys::logged(key).is_none()));
        }
    }
}

#[test]
fn a_crash_at_each_file_operation_of_a_turn_keeps_a_whole_prefix() {
    use super::super::crashes::{checked_cut, operations};
    let count = operations(root::turn_commit(2, LIVE, 1, b"one turn"));
    for cut in 0..=count {
        let label = "whole turns-log prefix";
        let (restored, acknowledged) = checked_cut(cut, root::turn_commit(2, LIVE, 1, b"one turn"), label);
        assert!(restored.last == 1 || restored.last == 2, "{label}, cut {cut}");
        if acknowledged.is_some() {
            assert_eq!(restored.last, 2, "acknowledged turn, cut {cut}");
        }
        let expected = if restored.last == 2 { vec![root::turn(LIVE, 1, 1, b"one turn")] } else { Vec::new() };
        assert_eq!(restored.turns(LIVE), expected, "{label}, cut {cut}");
    }
}

#[test]
fn random_commits_and_crashes_keep_the_referees_promises() -> Result<(), Case<Infallible>> {
    for (test, linked) in [
        (this_test!("random_commits_and_crashes_keep_the_referees_promises", "unlinked"), false),
        (this_test!("random_commits_and_crashes_keep_the_referees_promises", "linked"), true),
    ] {
        cases(test, 0..64, |seed| {
            random_commits_and_crashes(seed, linked);
            Ok(())
        })?;
    }
    Ok(())
}

fn random_commits_and_crashes(seed: u64, linked: bool) {
    let mut random = Rng::new(seed);
    let mut world = World::output_world(seed, root::OUTPUT_SETS, linked);
    let mut next = 3;
    let mut turn = 1;
    let mut output = 0;
    for round in 0..8 {
        let kind = random.below(4);
        let mut writes = match kind {
            0 => root::plain_commit(next),
            1 => root::turn_commit(next, LIVE, turn, b"seeded turn"),
            2 => root::history_commit(next),
            3 => root::output_commit(next, output, false),
            _ => unreachable!("four commit kinds"),
        }
        .into_vec();
        if linked {
            let person_missing = !world.model.prefixes[&world.model.acknowledged]
                .rows
                .contains_key(&root::person(root::LINKED_PERSON).key());
            writes.extend(root::linked_commit(next, person_missing || round % 2 == 0).into_iter().skip(1));
        }
        // First appends include creation and directory syncs; choose cuts well
        // past the map sync in each case so whole log commits can survive too.
        let cuts = match kind {
            2 => 32,
            3 => 23,
            _ => 13,
        };
        let cut = u32::try_from(random.below(cuts)).expect("file operation cut fits in u32");
        world.cut_at(cut);
        let acknowledged = world.commit(writes.into_boxed_slice());
        world.crash(random.next_u64());
        if linked {
            let second = u32::try_from(random.below(8)).expect("early restart operation");
            world.cut_at(second);
            assert_eq!(world.open(), None, "second kill, seed {seed}, operation {second}");
            assert!(world.reached_cut(), "second cut reached, seed {seed}");
            world.crash(random.next_u64());
        }
        let restored = world.reopen();
        Referee::check(&world.model, &restored)
            .unwrap_or_else(|error| panic!("whole random prefix, seed {seed}, cut {cut}: {error:?}, {restored:?}"));
        if linked {
            let jig_domain_core::Record::Tasks(jig_domain_tasks::Stored::Live(task)) =
                &restored.rows[&root::live_task(LIVE).key()]
            else {
                panic!("linked live task")
            };
            let jig_domain_tasks::Party::Person(person) = task.requester else { panic!("person requester") };
            assert!(restored.rows.contains_key(&root::person(person).key()), "linked prefix, seed {seed}");
        }
        if acknowledged.is_some() {
            assert_eq!(restored.last, next, "acknowledged prefix, seed {seed}, cut {cut}");
        }
        if restored.last == next {
            if kind == 1 {
                turn += 1;
            }
            if kind == 3 {
                output += 1;
            }
        }
        next = restored.last + 1;
        world.accept_recovery(restored.last);
    }
}
