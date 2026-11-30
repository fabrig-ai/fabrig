//! End a conversation by its requester after its Finite run parks (jig/docs/design/domain/hosts/charters.md, 4).
use jig_core_world::{fixtures, world::World};
use jig_domain_core as core;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_test_domain as root;

pub(super) fn assert_parked(world: &World, (task, attempt): (u64, u64)) {
    let key = root::Key::Core(core::Key::Tasks(tasks::Key::Attempt { task, attempt }));
    assert!(matches!(world.store.rows.get(&key),
        Some(root::Record::Core(core::Record::Tasks(tasks::Stored::Attempt(row))))
        if row.end == Some(tasks::EndKind::Parked) && row.ended.is_some()));
    assert!(!world.store.rows.contains_key(&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(task)))));
}

pub(super) fn cancel_event(world: &World, task: u64, key: u8) -> root::Event {
    let live = root::Key::Core(core::Key::Tasks(tasks::Key::Live(task)));
    let root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row))) = &world.store.rows[&live] else {
        panic!("live conversation")
    };
    assert!(row.flags.conversation);
    fixtures::party_ask(
        52_000,
        world.sign_in.expect("requester signed in"),
        key,
        people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(row.project),
            jig_domain_contract::ops::Op::Cancel { task, reason: Box::new([]), grace: None },
        ),
    )
}

pub(super) fn close(world: &mut World, run: (u64, u64), key: u8) {
    assert_parked(world, run);
    let cancellations = world.cancellations.len();
    world.send(cancel_event(world, run.0, key));
    // A notice left unread by the finishing run can already have woken the chat.
    // Its host still owes that later attempt's cancellation acknowledgement.
    if let [(task, attempt)] = &world.cancellations[cancellations..] {
        assert_eq!(*task, run.0);
        assert_ne!(*attempt, run.1);
        world.send(root::Event::Answer {
            read: None,
            refused: Box::new([]),
            channel: skein_lib::Token::new(7),
            task: *task,
            attempt: *attempt,
            cumulative: 0,
            end: tasks::End::Parked,
        });
    }
    assert!(matches!(world.store.rows.get(&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(run.0)))),
        Some(root::Record::Core(core::Record::Tasks(tasks::Stored::Ended(row))))
        if matches!(row.phase, tasks::Phase::Ended(tasks::Ending::Cancelled { .. }))));
}

pub(super) fn finish_and_close(world: &mut World, spent: u64, words: &[u8], key: u8) {
    let run = (world.task(), world.attempt());
    fixtures::finish_chat(world, spent, words);
    close(world, run, key);
}

/// A fixture that requires a successful or failed report rather than a conversation.
pub(super) fn as_report(mut ask: people::PartyIntent) -> people::PartyIntent {
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) }) =
        ask.ops.get_mut(0)
    else {
        unreachable!("report creation")
    };
    batch[0].flags.ended_by = people::EndedBy::Result;
    batch[0].flags.conversation = false;
    ask
}

/// Start a report with the ordinary chat fixture's charter, terms and words.
pub(super) fn report_setup(mut setup: jig_core_world::world::Setup) -> jig_core_world::world::Setup {
    let config = setup.configuration.as_ref().expect("configured report fixture");
    let creating = jig_test_profile::fixtures::Creating::new(&config.core, setup.limits.engine.tasks.tree_tasks);
    let ask = jig_test_profile::fixtures::create_chat(&creating, 1, 0, b"make an effect".as_slice().into());
    setup.initial = Some(as_report(ask));
    setup
}
