use crate::read_support::{world, world_with_asking_run};
use jig_core_world::reads::ask;
use jig_core_world::reads::latest;
use jig_core_world::world::Cut;
use jig_domain_core::{self as core, engine::store, reads};
use jig_test_domain as root;
use skein_lib::{Duration, ReplyTo, Rng, Token};
use skein_world::{sweep::cases, this_test};
use std::convert::Infallible;

const QUERY_READ: u64 = 4;

#[test]
fn seeded_reads_wait_for_prior_commits_and_keep_receipts_across_restart_cuts() {
    cases(this_test!("seeded_reads_wait_for_prior_commits_and_keep_receipts_across_restart_cuts"), 801..=812, |seed| {
        let mut rng = Rng::new(seed);
        let mut world = world(seed);
        let task = world.assigned.as_ref().expect("chat").task;
        world.store_delay = u32::try_from(rng.below(6)).expect("bounded delay");
        let number = world.store.applied + 1;
        world.store.fault(jig_core_world::Fault::Hold { commits: 1 });
        world.cut = Some(Cut::Submitted(number));
        world.send(root::Event::Engine(core::Event::Party(core::engine::party::In::Act {
            act: Box::new(jig_domain_contract::ops::Act::one(
                jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(30_001)),
                    sign_in: world.sign_in.expect("signed in"),
                    key: [1; 16],
                },
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Message {
                    task,
                    words: b"before the cut".as_slice().into(),
                    kind: jig_domain_contract::ops::MessageKind::Words,
                },
            )),
            carrying: None,
            models: Box::new([]),
        })));
        ask(&mut world, 1, reads::Read::Task { task });
        assert_eq!(world.reads.as_ref().expect("party").receipts.len(), 0);
        if rng.below(2) == 0 {
            let number = world.store.release_held().expect("the deciding commit completion");
            world.send(root::Event::Committed { number, fill: 0 });
            assert_eq!(world.reads.as_ref().expect("party").receipts.len(), 1);
        }
        let observed = world.reads.as_ref().expect("party").receipts.len();
        world.restart(seed, false);
        assert_eq!(world.reads.as_ref().expect("party").receipts.len(), observed);
        ask(&mut world, 2, reads::Read::Task { task });
        assert!(matches!(latest(&world), reads::Answer::Document(_)));
        ask(&mut world, 3, reads::Read::Activity { task, before: None });
        let reads::Answer::Page(page) = latest(&world) else { panic!("durable owner page") };
        assert!(page.rows.len() <= 2);
        ask(
            &mut world,
            QUERY_READ,
            reads::Read::Tasks { query: jig_test_profile::fixtures::own_tasks(), live: None, ended: None },
        );
        assert_eq!(jig_core_world::fixtures::query_numbers(&world), [task]);
        assert_eq!(world.reads.as_ref().expect("party").receipts.len(), observed + 3);
        Ok::<(), Infallible>(())
    })
    .unwrap_or_else(|case| panic!("{case}"));
}

const READ_SLOTS: u32 = 2;
const ABSENT_TASK: u64 = 10_000;
const PARTY_REPLY_BASE: u64 = 20_000;
const RUN_REPLY_BASE: u32 = 700;

#[test]
fn mixed_readers_wait_in_order_under_shuffled_store_completions() {
    cases(this_test!("mixed_readers_wait_in_order_under_shuffled_store_completions"), 813..=820, |seed| {
        let mut rng = Rng::new(seed);
        let mut world = world_with_asking_run(seed, READ_SLOTS);
        world.reads.as_mut().expect("parties").hold_loads = true;
        let horizon = READ_SLOTS * 2;
        let count = u32::try_from(rng.below(u64::from(horizon + 2))).expect("bounded burst") + 1;
        let mut replies = Vec::new();
        for index in 0..count {
            let read = reads::Read::Task { task: ABSENT_TASK + u64::from(index) };
            let reply = if rng.below(2) == 0 {
                ask(&mut world, u64::from(index), read);
                PARTY_REPLY_BASE + u64::from(index)
            } else {
                world.person_read_at(RUN_REPLY_BASE + index, read).raw()
            };
            assert!(world.answers.is_empty(), "read {index} must be admitted by the tool gate: {:?}", world.answers);
            replies.push(reply);
            let receipts = &world.reads.as_ref().expect("parties").receipts;
            if index < horizon {
                assert!(receipts.is_empty(), "read {index} loads or waits without answering");
            } else {
                let (answered, _, answer) = receipts.last().expect("immediate overflow refusal");
                assert_eq!((*answered, answer), (reply, &reads::Answer::None(reads::Why::Busy)));
            }
        }
        let parties = world.reads.as_ref().expect("parties");
        let loading = usize::try_from(READ_SLOTS.min(count)).expect("bounded lane");
        assert_eq!(parties.loads.len(), loading);
        for (index, (_, range)) in parties.loads.iter().enumerate() {
            assert_eq!(range.scope, reads::Scope::Task { task: ABSENT_TASK + u64::try_from(index).expect("lane") });
        }
        let admitted = count.min(horizon);
        let mut next_waiting = READ_SLOTS;
        for _ in 0..admitted {
            world.advance(Duration::from_millis(rng.below(5)));
            let parties = world.reads.as_mut().expect("parties");
            assert!(!parties.loads.is_empty(), "at least one outstanding admitted load");
            let index = rng.below(u64::try_from(parties.loads.len()).expect("bounded lane"));
            let (load, range) = parties.loads.remove(usize::try_from(index).expect("held load index"));
            let still_loading = parties.loads.iter().map(|(load, _)| *load).collect::<Vec<_>>();
            world.store.ask(jig_test_store::StoreOut::Engine(store::Out::Load {
                load,
                range: store::Range::Read(Box::new(range)),
            }));
            world.drain();
            let parties = world.reads.as_ref().expect("parties");
            let started = parties
                .loads
                .iter()
                .filter(|(load, _)| !still_loading.contains(load))
                .map(|(_, range)| &range.scope)
                .collect::<Vec<_>>();
            if next_waiting < admitted {
                assert_eq!(started, [&reads::Scope::Task { task: ABSENT_TASK + u64::from(next_waiting) }]);
                next_waiting += 1;
            } else {
                assert!(started.is_empty(), "only the admitted reads load");
            }
        }
        let parties = world.reads.as_ref().expect("parties");
        assert!(parties.loads.is_empty(), "all held loads complete");
        assert_eq!(parties.receipts.len(), replies.len());
        for (index, reply) in (0..count).zip(replies) {
            let mut matching = parties.receipts.iter().filter(|(answered, _, _)| *answered == reply);
            let (_, _, answer) = matching.next().expect("one terminal for each read");
            let expected = if index < admitted { reads::Why::Unknown } else { reads::Why::Busy };
            assert_eq!(*answer, reads::Answer::None(expected));
            assert!(matching.next().is_none(), "no duplicate terminal");
        }
        Ok::<(), Infallible>(())
    })
    .unwrap_or_else(|case| panic!("{case}"));
}

#[test]
fn seeded_ended_queries_fill_pages_in_index_order() {
    use crate::ended_indexes::tracked_query;
    use crate::person_reads::{end_project_task, projects_with_rows};

    cases(this_test!("seeded_ended_queries_fill_pages_in_index_order"), 820..=827, |seed| {
        const TASKS: u8 = 6;
        let mut rng = Rng::new(seed);
        let rows = u32::try_from(rng.below(3) + 1).expect("tiny window");
        let project = match rng.below(3) {
            0 => None,
            number => Some(u32::try_from(number).expect("one of two projects")),
        };
        let tracked = match rng.below(3) {
            0 => None,
            value => Some(value == 1),
        };
        let (mut world, signed) = projects_with_rows(seed, Some(rows));
        let mut expected = Vec::new();
        let tracked_project = project.unwrap_or(1);
        let mut tracked_expected = Vec::new();
        // Same label, one task in each project per pair, and strictly increasing end times.
        for pair in 0..TASKS / 2 {
            let first_project = u32::try_from(rng.below(2) + 1).expect("one of two projects");
            for (offset, candidate) in [first_project, 3 - first_project].into_iter().enumerate() {
                let selected = rng.below(2) == 1;
                let key = 110 + 2 * pair + u8::try_from(offset).expect("two projects");
                let task = end_project_task(&mut world, signed, candidate, key, selected);
                if project.is_none_or(|project| candidate == project)
                    && tracked.is_none_or(|tracked| selected == tracked)
                {
                    expected.push(task);
                }
                if selected && candidate == tracked_project {
                    tracked_expected.push(task);
                }
            }
        }
        expected.reverse();
        tracked_expected.reverse();

        let party = core::documents::TaskQuery { project, tracked, ..jig_test_profile::fixtures::own_tasks() };
        assert_ended_query(&mut world, signed, rows, &party, &expected);
        assert_ended_query(&mut world, signed, rows, &tracked_query(tracked_project), &tracked_expected);
        Ok::<(), Infallible>(())
    })
    .unwrap_or_else(|case| panic!("{case}"));
}

fn assert_ended_query(
    world: &mut jig_core_world::world::World,
    signed: u64,
    rows: u32,
    query: &core::documents::TaskQuery,
    expected: &[u64],
) {
    use crate::ended_indexes::{page_numbers, party_ended_page};
    use core::reads::{Cursor, Position};

    let mut actual = Vec::new();
    let mut from = None;
    for _ in 0..=expected.len() {
        let page = party_ended_page(world, signed, query, from.take());
        assert!(page.rows.len() <= rows);
        actual.extend(page_numbers(&page));
        from = page.next;
        if from.is_none() {
            break;
        }
        // Six small, unlinked owners cannot hit this world's byte, join or key bound.
        assert_eq!(page.rows.len(), rows, "a continuing page with budget left must fill");
        assert!(!page.cut);
        if query.requester.is_none() {
            assert!(matches!(
                &from,
                Some(Cursor::Store { after: Some(Position::Owner(core::Key::Tasks(
                    jig_domain_tasks::Key::EndedTrackedByProject { project, .. }
                ))), .. }) if Some(*project) == query.project
            ));
        }
    }
    assert_eq!(from, None);
    assert_eq!(actual, expected);
}
