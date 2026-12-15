//! Inbox need parts through the same watch and load seam as query parts.
use super::*;

const PROJECT: u32 = 1;
const WATCHER: u64 = 610;

fn needs_world(seed: u64) -> (World, [u64; 2]) {
    let (mut config, mut limits) = crate::person_support::person_world_fixture(seed);
    config.core.parts = root::parts::kinds();
    jig_test_profile::admit_person_reports(&mut limits, 2);
    limits.engine.load_slots = 2;
    let creating = jig_test_profile::fixtures::Creating::new(&config.core, limits.engine.tasks.tree_tasks);
    let initial = jig_test_profile::fixtures::create_report(&creating, PROJECT, 0, b"first report".as_slice().into());
    let mut world =
        World::new(Setup { seed, configuration: Some(config), limits, initial: Some(initial), ..Setup::default() });
    world.client_peer = Some(ClientPeer::default());
    world.end(
        tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: b"first result".as_slice().into() },
            cancel_delegates: false,
        },
        0,
    );
    let chat = fixtures::chat(&world, PROJECT, b"two person needs".as_slice().into());
    request(&mut world, 40, chat);
    let run = *world.assignments.last().expect("new parent run");
    let executor = tasks::Executor::Person(tasks::PersonAddress::Person(1));
    let mut member = fixtures::member(&world, executor, b"review this");
    member.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    let first = fixtures::delegate(&mut world, run, 1, member.clone());
    let second = fixtures::delegate(&mut world, run, 2, member);
    world.domain.script_parts();
    (world, [first, second])
}

fn watch(world: &mut World, watcher: u64, project: Option<u32>, kinds: &[u32]) {
    world.send(root::Event::Engine(core::Event::Party(core::engine::party::In::Watch {
        watcher: Token::new(watcher),
        sign_in: world.sign_in.expect("inbox party"),
        subject: d::Watched::Inbox { project, parts: query(kinds, true).parts },
        window: d::Window { rows: 4, after: None },
    })));
}

fn inbox(world: &World, name: u64) -> &d::Inbox {
    deliveries(world)
        .iter()
        .rev()
        .find_map(|(_, delivery)| {
            let root::Delivery::Party(core::engine::party::Out::Delivery { watcher, document }) = delivery else {
                return None;
            };
            if watcher.raw() != name {
                return None;
            }
            let d::Document::Inbox(inbox) = document.as_ref() else { panic!("inbox document") };
            Some(inbox)
        })
        .expect("inbox watch delivered")
}

fn task(row: &d::InboxEntry) -> u64 {
    let d::TaskLink::Live(chip) = &row.task else { panic!("live need") };
    chip.number
}

fn call(world: &mut World, run: (u64, u64), completion: u32, op: jig::ops::Op) {
    world.send(world.run_act(
        core::CallKey { task: run.0, attempt: run.1, completion, position: 0 },
        ReplyTo::new(Token::new(7000 + u64::from(completion))),
        op,
        None,
    ));
}

fn ask_question(world: &mut World, run: (u64, u64), completion: u32, to: u64, words: &[u8]) -> u64 {
    call(
        world,
        run,
        completion,
        jig::ops::Op::Message { task: to, kind: tasks::MessageKind::Question, words: words.into() },
    );
    let Some((_, _, core::CallPart::Sent { message, deferred: false, .. })) = world.answers.last() else {
        panic!("a question sent to the conversation: {:?}", world.answers.last());
    };
    *message
}

#[test]
fn each_question_to_the_same_conversation_has_its_own_sender_and_chain() {
    const SEED: u64 = 1235;
    const LIVE_TASKS: u32 = 3;
    let (mut config, mut limits) = jig_core_world::peers::fixture(SEED, 0);
    config.core.parts = root::parts::kinds();
    config.core.person_answers = true;
    config.core.seed_projects[0].policy.policy.roles[0].authority.budget.spend = 100;
    limits.engine.fleet.slots = LIVE_TASKS;
    limits.engine.tasks.inbox_messages = 8;
    limits.engine.tasks.inbox_bytes = 1024;
    jig_core_world::peers::journal(&mut limits);
    let mut world = World::new(Setup { seed: SEED, configuration: Some(config), limits, ..Setup::default() });
    world.client_peer = Some(ClientPeer::default());
    let chat = world.assignments[0];
    let agent = tasks::Executor::Agent { charter: 1 };
    let mut first = fixtures::member(&world, agent, b"First sender");
    first.authority.budget.spend = 40;
    let first = fixtures::delegate(&mut world, chat, 1, first);
    let first_run = world.assignments.iter().find(|run| run.0 == first).copied().expect("first sender assigned");
    let mut second = fixtures::member(&world, agent, b"Second sender");
    second.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    let second = fixtures::delegate(&mut world, first_run, 1, second);
    let second_run = world.assignments.iter().find(|run| run.0 == second).copied().expect("second sender assigned");
    call(&mut world, first_run, 2, jig::ops::Op::Introduce { left: chat.0, right: second });
    let direct = ask_question(&mut world, first_run, 3, chat.0, b"A direct question?");
    let nested = ask_question(&mut world, second_run, 1, chat.0, b"A nested question?");

    world.domain.script_parts();
    watch(&mut world, WATCHER, Some(PROJECT), &[4]);
    let (connector, ask) = world.domain.take_parts().expect("one parts ask");
    assert_eq!(ask.rows.iter().map(|line| line.chip.number).collect::<Vec<_>>(), [chat.0, chat.0]);
    assert_eq!(ask.facts.len(), 2);
    answer(&mut world, connector, &ask);
    let doc = inbox(&world, WATCHER);
    assert_eq!(doc.needs.len(), 2);
    for (row, facts) in doc.needs.iter().zip(&ask.facts) {
        assert_eq!(task(row), chat.0);
        let d::InboxObject::Question { message } = row.object else { panic!("question need") };
        let question = facts.question.as_ref().expect("question's own facts");
        assert_eq!(question.message, message);
        let chain = question.requester_chain.iter().map(|row| row.number).collect::<Vec<_>>();
        if message == direct {
            assert_eq!(question.sender.number, first);
            assert_eq!(chain, [chat.0]);
        } else {
            assert_eq!(message, nested);
            assert_eq!(question.sender.number, second);
            assert_eq!(chain, [first, chat.0]);
        }
    }
    close(&mut world, WATCHER);
}

#[test]
fn inbox_batches_only_live_needs_per_connector_and_puts_parts_back_in_subject_order() {
    let (mut world, tasks) = needs_world(1231);
    watch(&mut world, WATCHER, Some(PROJECT), &[4, 2, 99, 1]);
    let (first, one) = world.domain.take_parts().expect("first connector");
    let (second, two) = world.domain.take_parts().expect("second connector");
    assert_eq!((first, second), (1, 2));
    for ask in [&one, &two] {
        let lines: Vec<_> = ask.rows.iter().map(|row| (row.chip.number, row.project, row.ended_at)).collect();
        assert_eq!(lines, tasks.map(|number| (number, PROJECT, None)));
        assert!(ask.facts.iter().all(|facts| facts.question.is_none()), "person tasks have no question facts");
    }
    assert_eq!(one.kinds.iter().map(|kind| kind.kind).collect::<Vec<_>>(), [2, 1]);
    assert_eq!(two.kinds.iter().map(|kind| kind.kind).collect::<Vec<_>>(), [4]);
    assert!(world.domain.take_parts().is_none(), "only one ask per connector");
    answer(&mut world, second, &two);
    assert_eq!(count(&world, WATCHER), 0, "needs wait for both connectors");
    answer(&mut world, first, &one);
    let doc = inbox(&world, WATCHER);
    assert_eq!(doc.needs.len(), 2);
    assert!(!doc.updates.is_empty(), "the ended report task has a result row");
    assert!(doc.updates.iter().all(|row| row.parts.is_empty()));
    for row in &doc.needs {
        assert_eq!(
            row.parts.as_slice(),
            [
                core::RowPart::Made(Box::from(12_u64.to_le_bytes())),
                core::RowPart::Failed(core::PartFailure::TooLarge),
                core::RowPart::Unknown,
                core::RowPart::Made(Box::from(task(row).to_le_bytes())),
            ]
        );
    }
    close(&mut world, WATCHER);
}

#[test]
fn a_settings_proposal_without_a_live_task_has_nothing_for_each_part() {
    let (mut config, limits) = crate::settings_support::configuration();
    config.core.parts = root::parts::kinds();
    let mut world = World::new(Setup {
        configuration: Some(config),
        limits,
        boot: jig_core_world::world::Boot::Empty,
        ..Setup::default()
    });
    world.client_peer = Some(ClientPeer::default());
    let signed = crate::settings_support::sign_in(&mut world);
    world.sign_in = Some(signed);
    let item = crate::settings_support::run_charter(&world, b"new instructions");
    let reply = crate::settings_support::propose(&mut world, signed, 53, 1, Box::new([item]));
    let proposal = crate::settings_support::proposed(&reply);
    world.domain.script_parts();
    watch(&mut world, WATCHER, None, &[1, 4]);
    let [need] = inbox(&world, WATCHER).needs.as_slice() else { panic!("one settings proposal") };
    assert_eq!(need.object, d::InboxObject::Proposal { proposer: d::Proposer::Party(1), number: proposal });
    assert_eq!(need.parts.as_slice(), [core::RowPart::Nothing, core::RowPart::Nothing]);
    assert!(world.domain.take_parts().is_none());
    close(&mut world, WATCHER);
}

#[test]
fn notes_and_connector_records_remake_only_inbox_needs_with_those_inputs() {
    let (mut world, [first, _]) = needs_world(1232);
    watch(&mut world, WATCHER, Some(PROJECT), &[1]);
    let (own, initial) = world.domain.take_parts().expect("initial making");
    answer(&mut world, own, &initial);
    ack(&mut world, WATCHER);
    watch(&mut world, WATCHER + 1, Some(PROJECT), &[99]);
    ack(&mut world, WATCHER + 1);

    note(&mut world, first, 700, None);
    let (connector, remade) = world.domain.take_parts().expect("note marks the need");
    let mut parts = root::parts::make(&remade);
    *parts.get_mut(0).expect("first need") = core::MadePart::Made(Box::from([71]));
    world.send(root::Event::connector_up(
        connector,
        jig::Up::Parts(jig::parts::Up::Lines { token: remade.token, parts }),
    ));
    assert_eq!(inbox(&world, WATCHER).needs.get(0).unwrap().parts.as_slice(), [core::RowPart::Made(Box::from([71]))]);
    ack(&mut world, WATCHER);

    let tasks = List::from_boxed(Box::new([first]));
    world.send(root::Event::connector_up(2, jig::Up::Parts(jig::parts::Up::Marked { tasks: tasks.clone() })));
    assert!(world.domain.take_parts().is_none(), "wrong connector's record");
    world.send(root::Event::connector_up(own, jig::Up::Parts(jig::parts::Up::Marked { tasks })));
    let (connector, remade) = world.domain.take_parts().expect("record marks the need");
    answer(&mut world, connector, &remade);
    assert_eq!(
        inbox(&world, WATCHER).needs.get(0).unwrap().parts.as_slice(),
        [core::RowPart::Made(Box::from(first.to_le_bytes()))]
    );
    assert_eq!(count(&world, WATCHER), 3);
    assert_eq!(count(&world, WATCHER + 1), 1, "the other watch named no inputs");
    close(&mut world, WATCHER);
    close(&mut world, WATCHER + 1);
}

#[test]
fn an_inbox_watch_busy_for_a_core_slot_is_made_again_when_the_slot_frees() {
    let (mut world, _) = needs_world(1233);
    read(&mut world, 500, query(&[1], true));
    read(&mut world, 501, query(&[1], true));
    let (source, first) = world.domain.take_parts().expect("first read slot");
    let (_, second) = world.domain.take_parts().expect("second read slot");
    watch(&mut world, WATCHER, Some(PROJECT), &[1]);
    for need in &inbox(&world, WATCHER).needs {
        assert_eq!(need.parts.as_slice(), [core::RowPart::Failed(core::PartFailure::Busy)]);
    }
    ack(&mut world, WATCHER);
    assert!(world.domain.take_parts().is_none(), "no ask while slots are full");
    let commits = world.domain.core().counters.deployment().commits;
    answer(&mut world, source, &first);
    let (source, retried) = world.domain.take_parts().expect("freed slot marks the watch");
    answer(&mut world, source, &retried);
    assert_eq!(count(&world, WATCHER), 2);
    for need in &inbox(&world, WATCHER).needs {
        assert_eq!(need.parts.as_slice(), [core::RowPart::Made(Box::from(task(need).to_le_bytes()))]);
    }
    ack(&mut world, WATCHER);
    answer(&mut world, source, &second);
    assert!(world.domain.take_parts().is_none());
    assert_eq!(world.domain.core().counters.deployment().commits, commits);
    close(&mut world, WATCHER);
}
