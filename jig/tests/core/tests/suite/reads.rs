use crate::read_support::conversation;
use crate::read_support::request;
use crate::read_support::world;
use jig_core_world::reads::Fence;
use jig_core_world::reads::ask;
use jig_core_world::reads::complete;
use jig_core_world::reads::latest;
use jig_core_world::world::Cut;
use jig_core_world::world::{Setup, World};
use jig_domain_contract as jig;
use jig_domain_contract::ops;
use jig_domain_core::engine::store as engine_store;
use jig_domain_core::{self as core, documents, reads};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_test_domain as root;
use jig_test_domain::test_support as domain_test;
use skein_lib::{Duration, Wall, length::len_u64};
use smith_channel::Record;

fn a_read_waits_for_the_commit_in_flight_before_it() {
    assert_eq!(Fence(7).answered(6), Err("read preceded its durable prerequisite"));
    assert_eq!(Fence(7).restarted(6), Err("crash retracted an observed read"));
    let mut world = world(761);
    let task = world.assigned.as_ref().expect("chat").task;
    let number = world.store.applied + 1;
    world.store.fault(jig_core_world::Fault::Hold { commits: 1 });
    world.cut = Some(Cut::Submitted(number));
    request(
        &mut world,
        1,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Message {
                task,
                words: b"not yet acknowledged".as_slice().into(),
                kind: jig_domain_contract::ops::MessageKind::Words,
            },
        ),
    );
    assert_eq!(world.reached_cut, Some(Cut::Submitted(number)));
    assert!(world.store.applied < number);
    ask(&mut world, 1, reads::Read::Task { task });
    assert_eq!(world.reads.as_ref().expect("party").receipts.len(), 0);
    let acknowledged = world.store.release_held().expect("one held commit completion");
    world.send(root::Event::Committed { number: acknowledged, fill: 0 });
    let receipt = &world.reads.as_ref().expect("party").receipts[0];
    assert_eq!(receipt.1, number);
    assert!(matches!(receipt.2, reads::Answer::Document(_)));
    world.restart(761, false);
    assert_eq!(world.reads.as_ref().expect("party").receipts.len(), 1, "the party keeps the read across a crash");
}

fn a_task_read_after_it_ended_says_how_and_by_whom() {
    let mut world = world(762);
    let task = world.assigned.as_ref().expect("chat").task;
    request(
        &mut world,
        2,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Cancel { task, reason: b"withdrawn".as_slice().into(), grace: None },
        ),
    );
    world.end(tasks::End::Parked, 0);
    ask(&mut world, 2, reads::Read::Task { task });
    let reads::Answer::Ended(value) = latest(&world) else { panic!("retained task") };
    assert_eq!(value.by, Some(tasks::Party::Person(1)));
    assert!(value.at.is_some());
    let reads::EndedValue::Task { document, result } = &value.value else { panic!("full retained task") };
    assert_eq!(document.chip.number, task);
    let documents::Ending::Cancelled { by, at, reason, .. } = &result.ending else { panic!("cancellation") };
    assert_eq!(*by, tasks::Party::Person(1));
    assert!(*at > skein_lib::Wall::EPOCH);
    assert_eq!(reason.bytes.as_ref(), b"withdrawn");
}

fn a_conversation_reads_whole_from_its_end_after_its_words_were_taken() {
    let mut world = world(763);
    let task = world.assigned.as_ref().expect("chat").task;
    let message = world.say(42);
    world.turn(1, 1, Some(message), b"took the complete words");
    world.end(
        tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: b"finished".as_slice().into() },
            cancel_delegates: false,
        },
        1,
    );
    let first = conversation(&mut world, task, 10);
    assert!(first.windows(2).all(|rows| rows[0].position > rows[1].position));
    let line = first
        .iter()
        .find(|line| matches!(line.line, tasks::Line::Words { message: number, .. } if number == message))
        .expect("the original words survived their unread entry");
    let tasks::Line::Words { words, .. } = &line.line else { panic!() };
    assert_eq!(words.as_ref(), [42]);
    world.restart(763, false);
    assert_eq!(
        conversation(&mut world, task, 50),
        first,
        "a crash cannot retract the immutable conversation the party read"
    );
}

fn an_inbox_longer_than_the_engine_holds_pages_from_the_store() {
    let mut world = world(764);
    let mut tasks = Vec::new();
    for number in 0..3 {
        if number != 0 {
            let proposed_goal = jig_core_world::fixtures::chat(&world, 1, b"next chat".as_slice().into());
            request(&mut world, 10 + number, proposed_goal);
        }
        tasks.push(world.assigned.as_ref().expect("chat").task);
        crate::parking::finish_and_close(&mut world, 0, b"result", 59 + number);
    }
    let mut from = None;
    let mut found = Vec::new();
    for page in 0..8 {
        ask(
            &mut world,
            100 + page,
            reads::Read::Inbox {
                group: reads::Group::Updates,
                filter: reads::Filter { project: Some(1), goal: None },
                from: from.take(),
            },
        );
        let reads::Answer::Page(value) = latest(&world) else { panic!("inbox page") };
        assert!(value.rows.len() <= 2);
        for row in &value.rows {
            let reads::PageRow::Inbox(entry) = row else { panic!("inbox owner row") };
            assert_eq!(entry.project, Some(1));
            assert!(entry.at.is_some());
            assert_eq!(entry.bound, None, "a result is an update, not a wait");
            let documents::TaskLink::Retained { chip, .. } = &entry.task else { panic!("kept ended identity") };
            found.push(chip.number);
        }
        from.clone_from(&value.next);
        if from.is_none() {
            break;
        }
    }
    tasks.reverse();
    assert_eq!(
        found, tasks,
        "the visible cached reference is joined and older results are neither omitted nor repeated"
    );
}

fn a_read_waits_while_loads_are_full_until_the_queue_is_full() {
    let mut world = world(765);
    world.reads.as_mut().expect("party").hold_loads = true;
    ask(&mut world, 200, reads::Read::Task { task: 1000 });
    assert_eq!(world.reads.as_ref().expect("party").loads.len(), 1);
    ask(&mut world, 201, reads::Read::Turn { task: 1001, attempt: 1, turn: 1 });
    let parties = world.reads.as_ref().expect("party");
    assert!(parties.receipts.is_empty(), "the second read waits unanswered");
    assert_eq!(parties.loads.len(), 1, "the second read has not loaded yet");
    ask(&mut world, 202, reads::Read::Task { task: 1002 });
    assert_eq!(latest(&world), &reads::Answer::None(reads::Why::Busy));
    assert_eq!(world.reads.as_ref().expect("party").loads.len(), 1, "busy sends no load");
    let task = world.assigned.as_ref().expect("chat").task;
    ask(&mut world, 203, reads::Read::Task { task });
    assert!(matches!(latest(&world), reads::Answer::Document(_)), "a live read never waits for a slot");
    complete(&mut world);
    assert_eq!(latest(&world), &reads::Answer::None(reads::Why::Unknown));
    let parties = world.reads.as_ref().expect("party");
    assert_eq!(parties.loads.len(), 1);
    assert_eq!(parties.loads[0].1.scope, reads::Scope::Turn { task: 1001, attempt: 1, turn: 1 });
    complete(&mut world);
    assert_eq!(latest(&world), &reads::Answer::None(reads::Why::Unknown));
    assert_eq!(world.reads.as_ref().expect("party").receipts.len(), 4);
    ask(&mut world, 204, reads::Read::Task { task: 1003 });
    assert_eq!(world.reads.as_ref().expect("party").loads.len(), 1, "the terminal freed its load slot");
    complete(&mut world);
}

#[test]
fn five_independent_read_stories_fit_the_shared_process_budget() {
    a_read_waits_for_the_commit_in_flight_before_it();
    a_task_read_after_it_ended_says_how_and_by_whom();
    a_conversation_reads_whole_from_its_end_after_its_words_were_taken();
    an_inbox_longer_than_the_engine_holds_pages_from_the_store();
    a_read_waits_while_loads_are_full_until_the_queue_is_full();
    a_read_after_the_sign_in_ended_is_answered_signed_out();
    a_read_whose_sign_in_ends_while_it_loads_is_signed_out();
    crate::read_support::a_backward_wall_correction_keeps_reply_paging_whole_after_restart();
}

#[test]
fn updates_page_from_the_index_newest_first_after_restart() {
    let mut world = world(780);
    let task = world.assigned.as_ref().expect("chat").task;
    world.turn(1, 1, None, b"first reply");
    world.advance(skein_lib::Duration::from_secs(1));
    world.turn(2, 2, None, b"second reply");
    world.restart(780, false);
    let group = reads::Group::Updates;
    let filter = reads::Filter { project: Some(1), goal: None };
    let mut from = Some(reads::Cursor::Store { scope: reads::Scope::Inbox { group, filter }, after: None });
    let mut found = Vec::new();
    for page in 0..4 {
        ask(&mut world, 700 + page, reads::Read::Inbox { group, filter, from: from.take() });
        let reads::Answer::Page(value) = latest(&world) else { panic!("updates page") };
        for row in &value.rows {
            let reads::PageRow::Inbox(entry) = row else { panic!("update") };
            assert!(matches!(entry.task, documents::TaskLink::Retained { ref chip, .. } if chip.number == task));
            let documents::InboxObject::Reply { message } = entry.object else { panic!("reply") };
            found.push(message);
        }
        from.clone_from(&value.next);
        if from.is_none() {
            break;
        }
    }
    assert_eq!(found, [2, 1]);
}

#[test]
fn a_forgotten_chats_result_leaves_the_updates_index() {
    let mut world = crate::read_support::forgettable_world(781);
    let task = world.assigned.as_ref().expect("chat").task;
    world.turn(1, 1, None, b"reply");
    let inbox = project_inbox(&mut world);
    let reply = inbox.updates.get(0).expect("chat reply");
    assert!(reply.reply.is_some());
    assert_eq!(reply.card, None);
    request(
        &mut world,
        71,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Own,
            jig_domain_contract::ops::Op::Seen { seen: people::Seen::Conversation { task, through: 1 } },
        ),
    );
    crate::parking::finish_and_close(&mut world, 1, b"done", 59);
    let inbox = project_inbox(&mut world);
    let result = inbox.updates.get(0).expect("retained result row");
    assert!(matches!(result.object, documents::InboxObject::Result { .. }));
    assert_eq!(result.card, None, "the result's read loads the ended row");
    let key = world.store.rows.keys().find(|key| matches!(key, root::Key::Core(core::Key::Tasks(tasks::Key::Update { task: number, object: tasks::UpdateObject::Result, .. })) if number.value() == task)).expect("result index").clone();
    let root::Record::Core(core::Record::Tasks(tasks::Stored::Ended(ended))) =
        &world.store.rows[&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(task)))]
    else {
        panic!("ended chat")
    };
    let through = ended.result_position;
    let reply = world.store.rows.keys().find(|key| matches!(key, root::Key::Core(core::Key::Tasks(tasks::Key::Update { task: number, object: tasks::UpdateObject::Reply { .. }, .. })) if number.value() == task)).expect("reply index").clone();
    request(
        &mut world,
        70,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Own,
            jig_domain_contract::ops::Op::Seen { seen: people::Seen::Results { through } },
        ),
    );
    assert!(!world.store.rows.contains_key(&key));
    assert!(world.store.rows.contains_key(&reply));
    let group = reads::Group::Updates;
    let filter = reads::Filter { project: Some(1), goal: None };
    let scope = reads::Scope::Inbox { group, filter };
    ask(&mut world, 730, reads::Read::Inbox { group, filter, from: Some(reads::Cursor::Store { scope, after: None }) });
    let reads::Answer::Page(page) = latest(&world) else { panic!("forgotten updates page") };
    assert_eq!(page.rows.len(), 0);
    assert_eq!(page.next, None);
}

#[test]
fn the_results_group_pages_results_only_from_the_index() {
    let mut world = world(782);
    world.turn(1, 1, None, b"reply");
    crate::parking::finish_and_close(&mut world, 1, b"done", 59);
    world.restart(782, false);
    let scope =
        reads::Scope::Inbox { group: reads::Group::Results, filter: reads::Filter { project: Some(1), goal: None } };
    ask(
        &mut world,
        720,
        reads::Read::Inbox {
            group: reads::Group::Results,
            filter: reads::Filter { project: Some(1), goal: None },
            from: Some(reads::Cursor::Store { scope, after: None }),
        },
    );
    let reads::Answer::Page(value) = latest(&world) else { panic!("results page") };
    assert_eq!(value.rows.len(), 1);
    let reads::PageRow::Inbox(entry) = value.rows.get(0).expect("result") else { panic!("inbox result") };
    assert!(matches!(entry.object, documents::InboxObject::Result { .. }));
}

fn a_read_after_the_sign_in_ended_is_answered_signed_out() {
    let mut world = crate::read_support::forgettable_world(784);
    end_sign_in(&mut world);
    ask(&mut world, 800, reads::Read::Frame);
    assert_eq!(latest(&world), &reads::Answer::None(reads::Why::SignedOut));
}

fn a_read_whose_sign_in_ends_while_it_loads_is_signed_out() {
    let mut world = world(785);
    world.reads.as_mut().expect("party").hold_loads = true;
    ask(&mut world, 801, reads::Read::Task { task: 1000 });
    assert_eq!(world.reads.as_ref().expect("party").loads.len(), 1);
    end_sign_in(&mut world);
    complete(&mut world);
    assert_eq!(latest(&world), &reads::Answer::None(reads::Why::SignedOut));
    assert_eq!(world.reads.as_ref().expect("party").loads.len(), 0);
}

fn end_sign_in(world: &mut jig_core_world::world::World) {
    world.send(root::Event::Engine(core::Event::Party(core::engine::party::In::SignOut {
        reply_to: skein_lib::ReplyTo::new(skein_lib::Token::new(80_000)),
        sign_in: world.sign_in.expect("original sign-in"),
    })));
}

pub(super) fn chat_task(world: &jig_core_world::world::World) -> u64 {
    world.assigned.as_ref().expect("chat").task
}

fn message(
    world: &mut jig_core_world::world::World,
    source: u64,
    target: u64,
    completion: u32,
    kind: tasks::MessageKind,
    words: &[u8],
) -> u64 {
    world.send(world.run_act(
        run_key(world, source, completion),
        skein_lib::ReplyTo::new(skein_lib::Token::new(40_000 + u64::from(completion))),
        ops::Op::Message { task: target, kind, words: words.into() },
        None,
    ));
    match world.answers.last() {
        Some((_, _, core::CallPart::Sent { message, deferred: false, .. })) => *message,
        other => panic!("message admitted: {other:?}"),
    }
}

pub(super) fn question(world: &mut jig_core_world::world::World, target: u64, completion: u32) -> u64 {
    message(world, chat_task(world), target, completion, tasks::MessageKind::Question, b"original question?")
}

fn finish_chat(world: &mut jig_core_world::world::World, task: u64) {
    let key = run_key(world, task, 0);
    world.send(root::Event::Answer {
        read: None,
        refused: Box::new([]),
        channel: skein_lib::Token::new(7),
        task,
        attempt: key.attempt,
        cumulative: 0,
        end: tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: b"done".as_slice().into() },
            cancel_delegates: false,
        },
    });
}

fn past(world: &jig_core_world::world::World) -> &reads::EndedValue {
    let reads::Answer::Ended(value) = latest(world) else { panic!("retained document: {:?}", latest(world)) };
    &value.value
}

#[test]
fn a_question_read_after_its_task_ended_finds_both_lines_by_key() {
    let (mut world, task) = question_world(791, None);
    let sender = chat_task(&world);
    let message = question(&mut world, task, 1);
    request(
        &mut world,
        91,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Message {
                task,
                words: b"the answer".as_slice().into(),
                kind: jig_domain_contract::ops::MessageKind::Answer { question: message },
            },
        ),
    );
    // The person answers the recipient today; its requester answer releases
    // the asking task before both runs finish (domain/tasks/lifecycle-endings.md, 1).
    self::message(&mut world, task, sender, 2, tasks::MessageKind::Answer { question: message }, b"the answer");
    finish_chat(&mut world, sender);
    let run = (task, run_key(&world, task, 0).attempt);
    finish_chat(&mut world, task);
    crate::parking::close(&mut world, run, 59);
    ask(&mut world, 901, reads::Read::Question { task, message });
    let reads::EndedValue::Question { question, answer, ending } = past(&world) else { panic!("question") };
    assert_eq!(question.words.bytes.as_ref(), b"original question?");
    let answer = answer.as_ref().expect("answer by key");
    assert!(matches!(&answer.line, tasks::Line::Words { kind: tasks::MessageKind::Answer { question }, words, .. }
        if *question == message && words.as_ref() == b"the answer"));
    assert!(ending.is_some());
}

#[test]
fn an_escalation_read_shows_its_latest_decision_and_its_hold() {
    let mut world = world(792);
    let task = chat_task(&world);
    world.send(root::Event::Engine(jig_domain_core::Event::Connector(
        jig_domain_contract::Connector(1),
        jig_domain_contract::Up::Resources(jig_domain_contract::resources::Up::Hold {
            fence: None,
            task,
            why: tasks::Hold::Stalled,
            source: None,
        }),
    )));
    world.end(tasks::End::Parked, 0);
    request(
        &mut world,
        93,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::DecideEscalation {
                task,
                revision: 1,
                decision: people::EscalationDecision::Reject { reason: b"stay stopped".as_slice().into() },
            },
        ),
    );
    request(
        &mut world,
        94,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Cancel { task, reason: b"end".as_slice().into(), grace: None },
        ),
    );
    ask(&mut world, 902, reads::Read::Escalation { task });
    let reads::EndedValue::Escalation { decision, hold, .. } = past(&world) else { panic!("escalation") };
    assert_eq!(decision.revision, 1);
    assert_eq!(decision.decision, people::EscalationDecision::Reject { reason: b"stay stopped".as_slice().into() });
    assert!(hold.is_some());
}

#[test]
fn an_escalation_at_the_last_holder_keeps_its_overdue_bound_and_can_be_decided() {
    use skein_lib::{Duration, Wall};
    const SEED: u64 = 817;
    let (configuration, mut limits) = jig_core_world::faults::plan_fixture(SEED);
    let stall = Duration::from_secs(2);
    limits.engine.tasks.escalation_stall = stall;
    let mut world = jig_core_world::world::World::new(Setup {
        seed: SEED,
        configuration: Some(configuration),
        limits,
        ..Setup::default()
    });
    world.reads = Some(jig_core_world::reads::Parties::new(world.store.applied));
    let task = chat_task(&world);
    world.send(root::Event::Engine(jig_domain_core::Event::Connector(
        jig_domain_contract::Connector(1),
        jig_domain_contract::Up::Resources(jig_domain_contract::resources::Up::Hold {
            fence: None,
            task,
            why: tasks::Hold::Stalled,
            source: None,
        }),
    )));
    world.end(tasks::End::Parked, 0);
    let first = inbox_needs(&mut world, 983, reads::Group::Escalations);
    let [first] = first.as_slice() else { panic!("one escalation") };
    let Some(core::Bound::At { at: pass_up, then: core::AtBound::PassUp }) = first.bound else {
        panic!("the policy covers the first holder: {first:?}")
    };
    let (now, wall) = world.clocks();
    world.fire_due(now.saturating_add(Duration::from_nanos(pass_up.as_nanos() - wall.as_nanos())), pass_up);
    let rows = inbox_needs(&mut world, 984, reads::Group::Escalations);
    let [entry] = rows.as_slice() else { panic!("one escalation at policy: {rows:?}") };
    let watched = inbox_card(&mut world, task, entry.object);
    ask(&mut world, 988, reads::Read::Escalation { task });
    let reads::Answer::Document(card) = latest(&world) else { panic!("live escalation") };
    let documents::Document::Escalation(card) = card.as_ref() else { panic!("escalation document") };
    assert_eq!(watched, Some(documents::Card::Escalation(Box::new(card.clone()))));
    assert!(card.task.hold.is_some());
    let due = Wall::from_nanos(pass_up.as_nanos() + stall.as_nanos());
    assert_eq!(entry.at, Some(pass_up));
    assert_eq!(entry.bound, Some(core::Bound::At { at: due, then: core::AtBound::Overdue }));
    assert_eq!(entry.cursor, documents::Cursor::Inbox { task, object: entry.object, at: Some(pass_up) });

    world.advance(stall.saturating_add(Duration::from_millis(1)));
    assert!(world.clocks().1 > due);
    assert_eq!(inbox_needs(&mut world, 985, reads::Group::Escalations), rows);
    world.restart_with(jig_core_world::faults::plan_fixture(SEED).0);
    assert_eq!(inbox_needs(&mut world, 986, reads::Group::Escalations), rows);
    let documents::InboxObject::Escalation { revision } = entry.object else { panic!("escalation object") };
    request(
        &mut world,
        97,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::DecideEscalation {
                task,
                revision,
                decision: people::EscalationDecision::Reject { reason: b"stay stopped".as_slice().into() },
            },
        ),
    );
    assert_eq!(inbox_needs(&mut world, 987, reads::Group::Escalations).as_slice(), &[]);
}

#[test]
fn a_task_proposal_read_finds_its_history_row_by_key() {
    let mut world = world(793);
    let task = chat_task(&world);
    let proposal = world.propose(1);
    world.decide_proposal(proposal, false, 95);
    finish_chat(&mut world, task);
    ask(&mut world, 903, reads::Read::Proposal { proposer: documents::Proposer::Task(task), proposal });
    let reads::EndedValue::Proposal(value) = past(&world) else { panic!("proposal") };
    assert_eq!(value.number, proposal);
    assert!(matches!(&value.state, documents::ProposalHistoryState::Rejected { by, reason }
        if *by == tasks::Party::Person(1) && reason.bytes.as_ref() == b"not now"));
}

#[test]
fn a_question_older_than_the_kept_lines_reads_as_gone() {
    let bound = 2;
    let (mut world, sender) = question_world(794, Some(bound));
    let task = chat_task(&world);
    let oldest = message(&mut world, sender, task, 2, tasks::MessageKind::Question, b"original question?");
    let answer = reply(&mut world, task, sender, oldest, bound + 2);
    take_message(&mut world, task, 1, oldest);
    take_message(&mut world, sender, 1, answer);
    for number in 2..=bound + 1 {
        let message =
            message(&mut world, sender, task, number + 1, tasks::MessageKind::Question, b"original question?");
        let answer = reply(&mut world, task, sender, message, number + bound + 1);
        take_message(&mut world, task, number, message);
        take_message(&mut world, sender, number, answer);
    }
    ask(&mut world, 904, reads::Read::Question { task, message: oldest });
    assert_eq!(latest(&world), &reads::Answer::None(reads::Why::Gone));
}

fn reply(world: &mut jig_core_world::world::World, source: u64, target: u64, question: u64, completion: u32) -> u64 {
    message(world, source, target, completion, tasks::MessageKind::Answer { question }, b"answer")
}

pub(super) fn run_key(world: &jig_core_world::world::World, task: u64, completion: u32) -> core::CallKey {
    let (_, attempt) = world.assignments.iter().rev().find(|(number, _)| *number == task).expect("assigned task");
    core::CallKey { task, attempt: *attempt, completion, position: 0 }
}

fn take_message(world: &mut jig_core_world::world::World, task: u64, turn: u32, message: u64) {
    world.send(root::Event::Turn {
        opens_window: turn == 1,
        refused: Box::new([]),
        channel: skein_lib::Token::new(7),
        task,
        attempt: run_key(world, task, 0).attempt,
        turn,
        cumulative: 0,
        read: Some(message),
        transcript: b"took the message".as_slice().into(),
    });
}

fn question_world(seed: u64, bound: Option<u32>) -> (jig_core_world::world::World, u64) {
    question_world_with_text_bound(seed, bound, None)
}

fn question_world_with_text_bound(
    seed: u64,
    bound: Option<u32>,
    text: Option<u32>,
) -> (jig_core_world::world::World, u64) {
    question_world_with_switch(seed, bound, text, false)
}

fn restart_with_person_answers(world: &mut jig_core_world::world::World, seed: u64) {
    let (mut configuration, _) = jig_core_world::faults::plan_fixture(seed);
    configuration.core.person_answers = true;
    world.restart_with(configuration);
}

fn question_world_with_switch(
    seed: u64,
    bound: Option<u32>,
    text: Option<u32>,
    enabled: bool,
) -> (jig_core_world::world::World, u64) {
    question_world_with_obligation(seed, bound, text, enabled, false, None, Box::new([]))
}

pub(super) fn question_conversation(
    seed: u64,
    mut configuration: root::Config,
    mut limits: root::Limits,
    enabled: bool,
    answering_charters: Box<[u32]>,
) -> (World, u64) {
    configuration.core.person_answers = enabled;
    configuration.core.answering_charters = answering_charters;
    jig_core_world::peers::journal(&mut limits);
    let mut world = jig_core_world::world::World::new(Setup {
        seed,
        configuration: Some(configuration),
        limits,
        ..Setup::default()
    });
    world.reads = Some(jig_core_world::reads::Parties::new(world.store.applied));
    let parent = chat_task(&world);
    (world, parent)
}

pub(super) fn question_world_with_obligation(
    seed: u64,
    bound: Option<u32>,
    text: Option<u32>,
    enabled: bool,
    asks: bool,
    party_wait: Option<Duration>,
    answering_charters: Box<[u32]>,
) -> (World, u64) {
    let (configuration, mut limits) = jig_core_world::faults::plan_fixture(seed);
    if let Some(party_wait) = party_wait {
        limits.engine.waits.party = party_wait;
        limits.engine.waits.question = party_wait;
    }
    if let Some(text) = text {
        limits.engine.documents.text_bytes = text;
    }
    if let Some(bound) = bound {
        limits.engine.tasks.inbox_messages = bound;
        limits.engine.tasks.run_inbox = bound;
    }
    let (mut world, parent) = question_conversation(seed, configuration, limits, enabled, answering_charters);
    let mut authority = world.assigned.as_ref().expect("parent").run.authority.clone();
    authority.budget.spend = 20;
    authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    world.send(world.run_act(
        run_key(&world, parent, 1),
        skein_lib::ReplyTo::new(skein_lib::Token::new(49_001)),
        ops::Op::Create {
            batch: ops::Batch::Tasks(Box::new([core::Delegate {
                wake_mark: false,
                recipe: None,
                recipes: None,
                charter: None,
                charter_scope: tasks::CharterScope::Project,
                deadline: jig_domain_tasks::Deadline::Named,
                label: 0,
                flags: jig_domain_tasks::Flags::PLAIN,
                tracked: None,
                budget: jig_domain_people::Budget::Named,
                executor: tasks::Executor::Agent { charter: 1 },
                spec: tasks::Spec {
                    job: None,
                    asks,
                    words: b"ask the parent".as_slice().into(),
                    parameters: Box::new([]),
                    inputs: Box::new([]),
                },
                contract: tasks::Contract::Report { words: 128 },
                authority,
                llm: None,
                symbolic_grants: Box::new([]),
                dependencies: Box::new([]),
                wake: Some(tasks::WakePolicy::DEFAULT),
            }])),
        },
        None,
    ));
    assert_ne!(chat_task(&world), parent, "the delegate runs");
    (world, parent)
}

#[test]
fn a_question_answered_by_its_task_reads_the_line_in_the_delegates_activity() {
    let (mut world, task) = question_world(795, None);
    let delegate = chat_task(&world);
    let message = question(&mut world, task, 1);
    let sent = reply(&mut world, task, delegate, message, 2);
    finish_chat(&mut world, delegate);
    finish_chat(&mut world, task);
    ask(&mut world, 905, reads::Read::Question { task, message });
    let reads::EndedValue::Question { answer, .. } = past(&world) else { panic!("question") };
    let answer = answer.as_ref().expect("delegate's answer by key");
    assert_eq!(answer.task, delegate);
    assert!(
        matches!(&answer.line, tasks::Line::Words { message: number, kind: tasks::MessageKind::Answer { question }, words, .. }
        if *number == sent && *question == message && words.as_ref() == b"answer")
    );
}

fn live_task(world: &jig_core_world::world::World, task: u64) -> &tasks::TaskRecord {
    let root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row))) =
        &world.store.rows[&root::Key::Core(core::Key::Tasks(tasks::Key::Live(task)))]
    else {
        panic!("live task")
    };
    row
}

fn ended_delegate_world(seed: u64) -> (jig_core_world::world::World, u64, u64) {
    let mut world = world(seed);
    let chat = chat_task(&world);
    let run = (chat, run_key(&world, chat, 0).attempt);
    finish_chat(&mut world, chat);
    crate::parking::close(&mut world, run, 59);
    let ask = jig_core_world::fixtures::goal(
        &world,
        1,
        b"goal with a delegate".as_slice().into(),
        people::TaskExecutor::Agent { charter: 1 },
        jig_test_profile::fixtures::Goal { budget: 300, priority: 1, ..Default::default() },
    );
    request(&mut world, 124, ask);
    let goal = chat_task(&world);
    world.delegate();
    world.observed(13);
    let delegate = world.procedure.expect("ended delegate");
    let message = live_task(&world, goal).inbox.last().expect("delegate result").number;
    take_message(&mut world, goal, 1, message);
    finish_chat(&mut world, goal);
    (world, goal, delegate)
}

#[test]
fn ended_delegates_page_from_the_index() {
    let (mut world, goal, delegate) = ended_delegate_world(800);
    world.restart(800, false);
    ask(&mut world, 950, reads::Read::EndedDelegates { task: goal, from: None });
    let reads::Answer::Page(page) = latest(&world) else { panic!("ended delegates") };
    assert_eq!(page.rows.len(), 1);
    let reads::PageRow::EndedDelegate(row) = page.rows.get(0).expect("one delegate") else { panic!("delegate") };
    assert_eq!(row.chip.number, delegate);
    assert!(matches!(row.ended, documents::Ending::Done(_)));
    assert!(page.next.is_none());
}

fn seed_history(world: &mut jig_core_world::world::World, task: u64) {
    let row = tasks::History {
        task,
        revision: 1,
        by: tasks::Party::Person(1),
        change: tasks::Change::Amended,
        reason: Box::new([]),
        proposal: None,
        at: skein_lib::Wall::EPOCH,
        amendment: None,
    };
    world.seed(Box::new([root::Record::Core(core::Record::Tasks(tasks::Stored::History(row)))]));
}

fn subtree_history(world: &mut jig_core_world::world::World, task: u64) -> Vec<(u8, u64, u64)> {
    let mut from = None;
    let mut rows = Vec::new();
    for number in 0..24 {
        ask(world, 960 + number, reads::Read::History { task, subtree: true, from: from.take() });
        let reads::Answer::Page(page) = latest(world) else { panic!("history") };
        assert!(page.rows.len() <= 2);
        for row in &page.rows {
            match row {
                reads::PageRow::History(line) => rows.push((0, line.task, line.revision)),
                reads::PageRow::Attempt(line) => rows.push((1, line.task, line.attempt)),
                reads::PageRow::Hold(line) => rows.push((2, line.task, line.position)),
                reads::PageRow::EndedDelegate(_)
                | reads::PageRow::Activity { .. }
                | reads::PageRow::Inbox(_)
                | reads::PageRow::Line(_)
                | reads::PageRow::Note(_)
                | reads::PageRow::Spend(_) => panic!("history family"),
            }
        }
        from.clone_from(&page.next);
        if from.is_none() {
            return rows;
        }
    }
    panic!("bounded history exhausted");
}

#[test]
fn a_subtree_history_reads_each_delegates_rows_found_by_index() {
    let (mut world, goal, delegate) = ended_delegate_world(801);
    world.restart(801, false);
    seed_history(&mut world, goal);
    seed_history(&mut world, delegate);
    let rows = subtree_history(&mut world, goal);
    assert!(rows.iter().any(|row| row.1 == goal));
    assert!(rows.iter().any(|row| row.1 == delegate));
    assert_eq!(&rows[..2], &[(0, goal, 1), (1, goal, 2)]);
    let mut members: Vec<_> = rows.iter().map(|row| row.1).collect();
    members.dedup();
    assert_eq!(members, [goal, delegate]);
    assert!(rows.windows(2).all(|pair| pair[0].1 != pair[1].1 || (pair[0].0, pair[0].2) < (pair[1].0, pair[1].2)));
    assert!(
        world
            .erase(root::Key::Core(core::Key::Tasks(tasks::Key::Delegate { requester: goal, task: delegate })))
            .is_some()
    );
    let without_edge = subtree_history(&mut world, goal);
    assert_ne!(without_edge.len(), 0);
    assert!(without_edge.iter().all(|row| row.1 == goal));
}

#[test]
fn a_turn_past_the_read_bound_reports_its_size() {
    use crate::read_support::{LARGE_TURN_BYTES, TURN_READ_BYTES, world_with_large_turn};
    let mut world = world_with_large_turn(802);
    let task = world.assigned.as_ref().expect("chat").task;
    let body = vec![b'x'; skein_lib::length::usize_of(LARGE_TURN_BYTES)];
    assert!(len_u64(body.len()) > u64::from(TURN_READ_BYTES));
    world.turn(1, 1, None, &body);
    ask(&mut world, 980, reads::Read::Turn { task, attempt: 1, turn: 1 });
    assert_eq!(latest(&world), &reads::Answer::None(reads::Why::TooLarge { bytes: u64::from(LARGE_TURN_BYTES) }));
    assert_eq!(world.reads.as_ref().expect("party").receipts.len(), 1);
}

#[test]
fn a_turn_load_preserves_the_gone_terminal() {
    let mut world = world(803);
    world.reads.as_mut().expect("party").hold_loads = true;
    let task = chat_task(&world);
    ask(&mut world, 981, reads::Read::Turn { task, attempt: 1, turn: 1 });
    let (load, _) = world.reads.as_mut().expect("party").loads.pop().expect("one turn load");
    world.send(root::Event::Store(engine_store::In::Loaded {
        load,
        result: engine_store::Answer::Failed(engine_store::Failure::Gone),
    }));
    assert_eq!(latest(&world), &reads::Answer::None(reads::Why::Gone));
    assert_eq!(world.reads.as_ref().expect("party").receipts.len(), 1);
}

#[test]
fn with_the_switch_off_the_asked_task_answers_as_before() {
    let (mut world, director) = question_world(796, None);
    let delegate = chat_task(&world);
    let message = question(&mut world, director, 1);
    let original_at = jig_core_world::fixtures::live_row(&world, director).inbox[0].at;
    take_message(&mut world, director, 1, message);
    assert!(jig_core_world::fixtures::live_row(&world, director).inbox.is_empty());
    for restart in [false, true] {
        if restart {
            world.restart_with(jig_core_world::faults::plan_fixture(796).0);
        }
        ask(
            &mut world,
            906,
            reads::Read::Inbox {
                group: reads::Group::Questions,
                filter: reads::Filter { project: Some(1), goal: None },
                from: None,
            },
        );
        let reads::Answer::Page(page) = latest(&world) else { panic!("questions inbox") };
        assert_eq!(page.rows.len(), 1);
        let reads::PageRow::Inbox(entry) = page.rows.get(0).expect("one question entry") else {
            panic!("question entry")
        };
        assert_eq!(entry.object, documents::InboxObject::Question { message });
        assert_eq!(entry.at, Some(original_at));
        ask(&mut world, 907, reads::Read::Question { task: director, message });
        let reads::Answer::Document(frame) = latest(&world) else { panic!("live question: {:?}", latest(&world)) };
        let documents::Document::Question(question) = frame.as_ref() else { panic!("question document") };
        assert_eq!(question.words.bytes.as_ref(), b"original question?");
        assert_eq!(question.at, original_at);
        assert!(
            question
                .acts
                .as_slice()
                .iter()
                .any(|offer| offer.act == core::acts::Act::Answer && offer.admission == core::acts::Admission::Allowed)
        );
    }
    request(
        &mut world,
        96,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Message {
                task: director,
                words: b"the person's answer".as_slice().into(),
                kind: jig_domain_contract::ops::MessageKind::Answer { question: message },
            },
        ),
    );
    let row = jig_core_world::fixtures::live_row(&world, director);
    assert!(row.inbox.iter().any(|word| word.kind == tasks::MessageKind::Answer { question: message }
        && word.words.as_ref() == b"the person's answer"));
    assert!(row.question_lines[0].answer.is_some());
    assert!(!row.inbox.iter().any(|word| matches!(word.kind, tasks::MessageKind::QuestionAnswered { .. })));
    assert_eq!(
        jig_core_world::fixtures::live_row(&world, delegate).questions[0].answerer,
        tasks::Party::Task(director)
    );
    assert_eq!(
        jig_core_world::fixtures::live_row(&world, delegate).questions.len(),
        1,
        "the delegate still has its reserved answer credit"
    );
    ask(
        &mut world,
        908,
        reads::Read::Inbox {
            group: reads::Group::Questions,
            filter: reads::Filter { project: Some(1), goal: None },
            from: None,
        },
    );
    let reads::Answer::Page(page) = latest(&world) else { panic!("questions inbox") };
    assert!(page.rows.is_empty());
    ask(&mut world, 909, reads::Read::Question { task: director, message });
    let reads::EndedValue::Question { question, answer, .. } = past(&world) else { panic!("ended question") };
    assert!(question.acts.is_empty());
    assert!(answer.is_some());
    reply(&mut world, director, delegate, message, 2);
    assert!(jig_core_world::fixtures::live_row(&world, delegate).questions.is_empty());
}

#[test]
fn a_stored_question_past_the_text_bound_is_cut_and_marked() {
    stored_cut_question(b"plan?", 4, b"plan");
}

#[test]
fn a_stored_question_is_cut_before_a_character_straddling_the_text_bound() {
    stored_cut_question("plané?".as_bytes(), 5, b"plan");
}

fn stored_cut_question(words: &[u8], bound: u32, expected: &[u8]) {
    let (mut world, task) = question_world_with_text_bound(799, None, Some(bound));
    let sender = chat_task(&world);
    let message = message(&mut world, sender, task, 1, tasks::MessageKind::Question, words);
    let Some(documents::Card::Question(card)) =
        inbox_card(&mut world, task, documents::InboxObject::Question { message })
    else {
        panic!("live question card")
    };
    assert_eq!(card.words.bytes.as_ref(), expected);
    assert!(card.words.cut);
    ask(&mut world, 902, reads::Read::Activity { task: sender, before: None });
    let reads::Answer::Page(activity) = latest(&world) else { panic!("asking task activity") };
    assert!(activity.rows.iter().any(|row| match row {
        reads::PageRow::Activity { line, .. } => matches!(&line.line,
            tasks::Line::Words { kind: tasks::MessageKind::Question, words: kept, .. } if kept.as_ref() == words),
        _ => false,
    }));
    request(
        &mut world,
        91,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Message {
                task,
                words: b"Go ahead.".as_slice().into(),
                kind: jig_domain_contract::ops::MessageKind::Answer { question: message },
            },
        ),
    );
    finish_chat(&mut world, sender);
    finish_chat(&mut world, task);
    ask(&mut world, 901, reads::Read::Question { task, message });
    let reads::EndedValue::Question { question, answer, .. } = past(&world) else { panic!("stored question") };
    assert_eq!(question.words.bytes.as_ref(), expected);
    assert!(question.words.cut);
    assert!(answer.is_some(), "the full stored question remains answerable");
}

#[test]
fn the_persons_answer_reaches_the_asking_task() {
    let seed = 811;
    let (mut world, director) = question_world_with_switch(seed, None, None, true);
    let delegate = chat_task(&world);
    let question = question(&mut world, director, 1);
    assert_eq!(jig_core_world::fixtures::live_row(&world, delegate).questions[0].answerer, tasks::Party::Person(1));
    take_message(&mut world, director, 1, question);
    finish_chat(&mut world, delegate);
    assert_eq!(jig_core_world::fixtures::live_row(&world, delegate).questions.len(), 1);
    restart_with_person_answers(&mut world, seed);
    request(
        &mut world,
        99,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Message {
                task: director,
                words: b"proceed".as_slice().into(),
                kind: jig_domain_contract::ops::MessageKind::Answer { question },
            },
        ),
    );
    let row = jig_core_world::fixtures::live_row(&world, delegate);
    assert!(row.questions.is_empty());
    assert!(row.inbox.iter().any(|word| word.from == tasks::Party::Task(director)
        && word.kind == tasks::MessageKind::Answer { question }
        && word.words.as_ref() == b"proceed"));
    let row = jig_core_world::fixtures::live_row(&world, director);
    assert!(row.inbox.iter().any(
        |word| word.kind == tasks::MessageKind::QuestionAnswered { question } && word.words.as_ref() == b"proceed"
    ));
    assert_eq!(row.question_lines[0].answer.expect("first answer retained").task, delegate);
    ask(&mut world, 910, reads::Read::Question { task: director, message: question });
    let reads::EndedValue::Question { answer, .. } = past(&world) else { panic!("answered question") };
    assert!(answer.is_some());
}

const PASSED_QUESTION_SEED: u64 = 816;
const PARTY_WAIT: Duration = Duration::from_secs(1);
const ONE_QUESTION: u32 = 1; // One message even if two links can answer it.
const REQUESTER: u64 = jig_core_world::fixtures::PARTY;
const QUESTION_PROJECT: u32 = jig_core_world::fixtures::PROJECT;
const OTHER_OWNER: &[u8] = b"owner2";
const INBOX_WATCH: u64 = 4;

struct QuestionStory {
    world: World,
    asked: u64,
    asker: u64,
    message: u64,
}

impl QuestionStory {
    fn new(direct: bool) -> Self {
        let (mut world, director) = question_world_with_obligation(
            PASSED_QUESTION_SEED,
            None,
            None,
            direct,
            false,
            Some(PARTY_WAIT),
            Box::new([]),
        );
        let asker = chat_task(&world);
        let message = question(&mut world, director, 1);
        Self { world, asked: director, asker, message }
    }

    fn wait(&mut self, request: u64) -> core::Wait {
        ask(&mut self.world, request, reads::Read::Task { task: self.asker });
        let reads::Answer::Document(task) = latest(&self.world) else { panic!("asking task's document") };
        let documents::Document::Task(task) = task.as_ref() else { panic!("asking task") };
        task.waits
            .iter()
            .find(|wait| match wait.object {
                core::WaitObject::Entry { kind: people::EntryKind::Question { message }, .. }
                | core::WaitObject::Question { number: message, .. } => message == self.message,
                _ => false,
            })
            .expect("one wait on the question")
            .clone()
    }

    fn pass_up(&mut self, wait: &core::Wait) -> Wall {
        let core::Bound::At { at, then: core::AtBound::PassUp } = wait.bound else {
            panic!("the question can pass: {wait:?}");
        };
        let (now, wall) = self.world.clocks();
        let remaining = Duration::from_nanos(at.as_nanos().checked_sub(wall.as_nanos()).expect("bound not past"));
        self.world.fire_due(now.saturating_add(remaining), at);
        at
    }

    fn pass_first_wait(&mut self) -> Wall {
        let first = self.wait(979);
        self.pass_up(&first)
    }

    fn open_inbox_watch(&mut self) {
        let sign_in = self.world.sign_in.expect("person signed in");
        self.world.watches =
            Some(jig_core_world::watches::Parties::new(PASSED_QUESTION_SEED, self.world.store.applied, true, sign_in));
        jig_core_world::watches::open(
            &mut self.world,
            INBOX_WATCH,
            documents::Watched::Inbox { project: Some(QUESTION_PROJECT), parts: skein_lib::List::with_capacity(0) },
        );
    }

    fn cursor(&self, task: u64, at: Wall) -> documents::Cursor {
        documents::Cursor::Inbox {
            task,
            object: documents::InboxObject::Question { message: self.message },
            at: Some(at),
        }
    }

    fn one_question(&mut self, request: u64) -> documents::InboxEntry {
        let rows = inbox_needs(&mut self.world, request, reads::Group::Questions);
        let [row] = rows.try_into().expect("only one question");
        row
    }

    fn assert_me_has_one_question(&mut self) {
        ask(&mut self.world, 985, reads::Read::Frame);
        let reads::Answer::Document(frame) = latest(&self.world) else { panic!("me") };
        let documents::Document::Frame(frame) = frame.as_ref() else { panic!("me document") };
        assert_eq!(frame.needs, ONE_QUESTION);
        assert_eq!(frame.need_counts.questions, ONE_QUESTION);
    }

    fn answer_through(&mut self, task: u64) {
        request(
            &mut self.world,
            97,
            people::PartyIntent::one(
                jig::requests::ApplicationScope::Project(QUESTION_PROJECT),
                ops::Op::Message {
                    task,
                    words: b"Go ahead.".as_slice().into(),
                    kind: ops::MessageKind::Answer { question: self.message },
                },
            ),
        );
    }
}

#[test]
fn an_inbox_reads_and_watches_the_questions_current_party_wait() {
    let mut story = QuestionStory::new(true);
    let first = story.wait(979);
    let original = story.one_question(980);
    assert_inbox_wait(&original, &first);
    let pass_up = story.pass_up(&first);
    let final_wait = story.wait(981);
    assert_eq!(pass_up, Wall::from_nanos(first.since.as_nanos() + PARTY_WAIT.as_nanos()));
    assert_eq!(final_wait.since, pass_up, "the offer starts a new wait at the role");
    assert!(matches!(final_wait.bound, core::Bound::At { then: core::AtBound::Overdue, .. }));

    story.open_inbox_watch();
    let documents::Document::Inbox(inbox) = jig_core_world::watches::latest(&story.world, INBOX_WATCH) else {
        panic!("inbox watch")
    };
    assert_eq!(inbox.cached_needs, ONE_QUESTION);
    let [row] = inbox.needs.as_slice() else { panic!("only the first holder's question is shown") };
    assert_eq!(row.cursor, story.cursor(story.asked, pass_up));
    assert_inbox_wait(row, &final_wait);
    let mut row = row.clone();
    ask(&mut story.world, 982, reads::Read::Question { task: story.asked, message: story.message });
    let reads::Answer::Document(card) = latest(&story.world) else { panic!("live question") };
    let documents::Document::Question(card) = card.as_ref() else { panic!("question document") };
    assert_eq!(row.card.take(), Some(documents::Card::Question(Box::new(card.clone()))));
    assert_eq!(story.one_question(984), row);
    assert_eq!(project_inbox(&mut story.world).cached_needs, ONE_QUESTION);
    let cached = story
        .world
        .domain
        .core()
        .people
        .cached_waiting(&story.world.env().limits.engine.people, REQUESTER)
        .expect("requester's waiting prefix");
    let [link] = cached.as_ref() else { panic!("one question in the prefix: {cached:?}") };
    assert_eq!((link.task, link.kind), (story.asked, people::EntryKind::Question { message: story.message }));
    story.assert_me_has_one_question();
    assert_eq!(story.world.need_arrivals, [(REQUESTER, QUESTION_PROJECT, story.asked, ONE_QUESTION)]);
}

#[test]
fn a_named_offer_folds_to_the_first_link_across_restart() {
    let mut story = QuestionStory::new(false);
    let at = story.pass_first_wait();
    let ticket = story.world.domain.core().tasks.question_ticket(story.asker, story.message).expect("open question");
    assert_eq!(ticket.first, tasks::QuestionAnswerer::Task(story.asked));
    assert_eq!(ticket.holder, Some(tasks::EscalationHolder::Person(REQUESTER)));
    let expected = story.cursor(story.asked, at);
    assert_eq!(story.one_question(984).cursor, expected);
    story.assert_me_has_one_question();
    story.world.restart_with(jig_core_world::faults::plan_fixture(PASSED_QUESTION_SEED).0);
    assert_eq!(story.one_question(986).cursor, expected);
    story.assert_me_has_one_question();
}

#[test]
fn another_role_holder_sees_only_the_offers_link() {
    let mut story = QuestionStory::new(true);
    let signed = jig_core_world::fixtures::second_party(&mut story.world, OTHER_OWNER, people::Role::Owner);
    let Some(people::Reply::SignedIn { person, .. }) = story.world.people_answers.last() else { panic!("other owner") };
    let person = *person;
    let at = story.pass_first_wait();
    story.world.sign_in = Some(signed);
    assert_eq!(story.one_question(984).cursor, story.cursor(story.asker, at));
    story.assert_me_has_one_question();
    assert_eq!(
        story.world.need_arrivals,
        [
            (REQUESTER, QUESTION_PROJECT, story.asked, ONE_QUESTION),
            (person, QUESTION_PROJECT, story.asker, ONE_QUESTION),
        ]
    );
}

#[test]
fn moving_the_first_link_reveals_the_still_open_offer() {
    let mut story = QuestionStory::new(true);
    let requester = story.world.sign_in;
    let other = jig_core_world::fixtures::second_party(&mut story.world, OTHER_OWNER, people::Role::Owner);
    let at = story.pass_first_wait();
    let arrivals = story.world.need_arrivals.clone();
    story.world.sign_in = Some(other);
    request(
        &mut story.world,
        98,
        people::PartyIntent::one(
            jig::requests::ApplicationScope::Project(QUESTION_PROJECT),
            ops::Op::Move { task: story.asked, reason: b"Continue the chat".as_slice().into() },
        ),
    );
    story.world.sign_in = requester;
    assert_eq!(story.one_question(984).cursor, story.cursor(story.asker, at));
    story.assert_me_has_one_question();
    assert_eq!(story.world.need_arrivals, arrivals, "revealing the offer is not a new arrival");
}

#[test]
fn either_link_answers_the_same_passed_up_question() {
    let links: [fn(&QuestionStory) -> u64; 2] = [|story| story.asked, |story| story.asker];
    for link in links {
        let mut story = QuestionStory::new(true);
        story.pass_first_wait();
        let task = link(&story);
        story.answer_through(task);
        let asker = live_task(&story.world, story.asker);
        assert!(
            asker.questions.is_empty(),
            "task {task}’s link settles the same credit: {:?}",
            story.world.people_answers.last()
        );
        assert!(asker.inbox.iter().any(|entry| entry.kind == tasks::MessageKind::Answer { question: story.message }));
        assert_eq!(inbox_needs(&mut story.world, 984, reads::Group::Questions), []);
    }
}

fn project_inbox(world: &mut jig_core_world::world::World) -> documents::Inbox {
    let env = world.env();
    let documents::Document::Inbox(inbox) = documents::make(
        domain_test::core_mut(&mut world.domain),
        &env.limits.engine,
        1,
        &documents::Subject::Inbox { party: 1, project: Some(1), parts: skein_lib::List::with_capacity(0) },
        &documents::Window { rows: env.limits.engine.documents.rows, after: None },
        env.wall,
    )
    .expect("visible inbox") else {
        panic!("inbox document")
    };
    inbox
}

fn inbox_card(
    world: &mut jig_core_world::world::World,
    task: u64,
    object: documents::InboxObject,
) -> Option<documents::Card> {
    let inbox = project_inbox(world);
    inbox
        .needs
        .iter()
        .chain(inbox.updates.iter())
        .find(|row| {
            row.object == object && matches!(row.cursor, documents::Cursor::Inbox { task: shown, .. } if shown == task)
        })
        .expect("matching row")
        .card
        .clone()
}

fn assert_inbox_wait(row: &documents::InboxEntry, wait: &core::Wait) {
    assert_eq!(row.at, Some(wait.since));
    assert_eq!(row.bound, Some(wait.bound));
    let documents::Cursor::Inbox { at, .. } = row.cursor else { panic!("inbox cursor") };
    assert_eq!(at, row.at);
}

pub(super) fn inbox_needs(
    world: &mut jig_core_world::world::World,
    request: u64,
    group: reads::Group,
) -> Vec<documents::InboxEntry> {
    ask(
        world,
        request,
        reads::Read::Inbox { group, filter: reads::Filter { project: Some(1), goal: None }, from: None },
    );
    let reads::Answer::Page(page) = latest(world) else { panic!("needs page: {:?}", latest(world)) };
    assert!(page.next.is_none(), "this fixture's needs fit one page");
    page.rows
        .as_slice()
        .iter()
        .map(|row| {
            let reads::PageRow::Inbox(row) = row else { panic!("inbox row") };
            row.clone()
        })
        .collect()
}

#[test]
fn a_question_to_a_persons_tracked_task_is_the_tasks_to_answer() {
    let seed = 815;
    let (mut configuration, limits) = jig_core_world::faults::plan_fixture(seed);
    configuration.core.person_answers = true;
    let creating = jig_test_profile::fixtures::Creating::new(&configuration.core, limits.engine.tasks.tree_tasks);
    let intent = jig_test_profile::fixtures::create_chat(&creating, 1, 0, b"coordinate work".as_slice().into());
    let project = intent.project();
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(mut batch) }) =
        intent.ops.into_boxed().into_iter().next()
    else {
        panic!("task creation")
    };
    batch[0].flags.conversation = false;
    batch[0].flags.listed = true;
    batch[0].tracked = Some(1);
    let mut world = jig_core_world::world::World::new(Setup {
        seed,
        configuration: Some(configuration),
        limits,
        initial: Some(jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) },
        )),
        ..Setup::default()
    });
    world.reads = Some(jig_core_world::reads::Parties::new(world.store.applied));
    let task = chat_task(&world);
    let row = live_task(&world, task);
    assert_eq!(row.requester, tasks::Party::Person(1));
    assert_eq!(row.tracked, Some(1));
    assert!(!row.flags.conversation);
    let member = jig_core_world::fixtures::member(&world, tasks::Executor::Agent { charter: 1 }, b"ask the task");
    let key = run_key(&world, task, 1);
    let child = jig_core_world::fixtures::delegate(&mut world, (task, key.attempt), 1, member);
    let question = message(&mut world, child, task, 1, tasks::MessageKind::Question, b"proceed?");
    assert_eq!(live_task(&world, child).questions[0].answerer, tasks::Party::Task(task));
    ask(
        &mut world,
        911,
        reads::Read::Inbox {
            group: reads::Group::Questions,
            filter: reads::Filter { project: Some(1), goal: None },
            from: None,
        },
    );
    let reads::Answer::Page(page) = latest(&world) else { panic!("questions inbox") };
    assert!(page.rows.is_empty());
    let answer = reply(&mut world, task, child, question, 2);
    let row = live_task(&world, child);
    assert!(row.questions.is_empty());
    assert!(row.inbox.iter().any(|word| word.number == answer
        && word.from == tasks::Party::Task(task)
        && word.kind == tasks::MessageKind::Answer { question }
        && word.words.as_ref() == b"answer"));
}

#[test]
fn a_task_answering_for_its_person_is_refused_by_name() {
    let (mut world, director) = question_world_with_switch(812, None, None, true);
    let delegate = chat_task(&world);
    let question = question(&mut world, director, 1);
    let input = format!(r#"{{"target":{delegate},"form":"answer","question":{question},"words":"proceed"}}"#);
    let key = run_key(&world, director, 2);
    let name = smith_channel::CallName { activation: key.attempt, completion: key.completion, position: 0 };
    let encoded = name.encode(&smith_channel::CEILINGS).expect("fixed call name");
    let commits = world.store.applied;
    world.relay_call_from(director, key.attempt, &encoded, b"message", input.as_bytes(), true);
    let answer = &world.host_answers.last().expect("host refusal").1.answer;
    assert_eq!(
        answer,
        &core::SettledAnswer::Host {
            error: true,
            body: format!("Refused: your person answers question {question} in their inbox").into_bytes().into(),
        }
    );
    assert!(world.store.applied > commits, "the refusal is committed");
    assert_eq!(jig_core_world::fixtures::live_row(&world, delegate).questions.len(), 1);
}

pub(super) const APPLICATION_ANSWER: &[u8] = b"proceed with the work";

pub(super) fn application_answer(
    world: &mut jig_core_world::world::World,
    key: core::CallKey,
    asker: u64,
    question: u64,
) -> core::CallPart {
    let reply_to = skein_lib::ReplyTo::new(skein_lib::Token::new(52_000 + u64::from(key.completion)));
    let event = world
        .domain
        .core()
        .run_answer(key, reply_to, asker, question, APPLICATION_ANSWER.into())
        .expect("live call task");
    world.send(root::Event::Engine(core::Event::Hosting(event)));
    let (_, answered, part) = world.answers.last().expect("named call answer");
    assert_eq!(*answered, key);
    part.clone()
}

fn application_question_world(seed: u64) -> (jig_core_world::world::World, u64, u64, u64) {
    let (mut world, director) = question_world_with_switch(seed, None, None, true);
    let delegate = chat_task(&world);
    let question = question(&mut world, director, 1);
    (world, director, delegate, question)
}

#[test]
fn an_application_answers_as_the_conversation_even_across_restart() {
    const SEED: u64 = 819;
    let (mut world, director, delegate, question) = application_question_world(SEED);
    let needs = inbox_needs(&mut world, 991, reads::Group::Questions);
    assert!(needs.iter().any(|entry| entry.object == documents::InboxObject::Question { message: question }));
    let key = run_key(&world, director, 2);
    let env = world.env();
    let connector = jig::Connector(1);
    let request = skein_lib::Token::new(51_000);
    let event = core::Event::Connector(connector, jig::Up::Requests(jig::requests::Up::Reserve { request, key }));
    let mut out = skein_lib::Queue::uncapped();
    core::engine::step(world.domain.engine_mut(), &env.with(env.limits.engine), event, &mut out);
    assert!(matches!(
        out.pop(),
        Some(core::Request::Ask(source, jig::Ask::Requests(jig::requests::Ask::Reserved { request: got, reserved: true })))
        if source == connector && got == request
    ));
    let core::CallPart::Sent { message, deferred: false, passed: None, subject: None } =
        application_answer(&mut world, key, delegate, question)
    else {
        panic!("application answer: {:?}", world.answers.last());
    };
    assert!(live_task(&world, delegate).questions.is_empty());
    assert!(live_task(&world, delegate).inbox.iter().any(|word| word.number == message
        && word.from == tasks::Party::Task(director)
        && word.eligible
        && word.kind == tasks::MessageKind::Answer { question }
        && word.words.as_ref() == APPLICATION_ANSWER));
    assert!(!live_task(&world, director).inbox.iter().any(|word| matches!(
        word.kind,
        tasks::MessageKind::QuestionAnswered { .. } | tasks::MessageKind::PassedAnswer { .. }
    )));

    restart_with_person_answers(&mut world, SEED);
    assert_eq!(inbox_needs(&mut world, 992, reads::Group::Questions), []);
    let resolution = live_task(&world, director).question_lines[0].resolution.as_ref().expect("retained resolution");
    assert_eq!(resolution.by, tasks::QuestionAnswerer::Task(director));
    assert_eq!(resolution.notice, None);
    ask(&mut world, 993, reads::Read::Question { task: director, message: question });
    let reads::EndedValue::Question { answer: Some(answer), .. } = past(&world) else { panic!("retained answer") };
    assert_eq!(answer.task, delegate);
    assert_eq!(
        answer.line,
        tasks::Line::Words {
            message,
            by: tasks::Party::Task(director),
            kind: tasks::MessageKind::Answer { question },
            words: APPLICATION_ANSWER.into(),
        }
    );
}

#[test]
fn the_applications_answer_refuses_both_later_answerers() {
    let (mut world, director, delegate, question) = application_question_world(820);
    let first = run_key(&world, director, 2);
    assert!(matches!(application_answer(&mut world, first, delegate, question), core::CallPart::Sent { .. }));
    let before = world.commits.len();
    let again = run_key(&world, director, 3);
    assert_eq!(
        application_answer(&mut world, again, delegate, question),
        core::CallPart::MessageRefused(tasks::Problem::new(
            Some(delegate),
            tasks::Refusal::QuestionAnswered { question, by: tasks::QuestionAnswerer::Task(director) }
        ))
    );
    request(
        &mut world,
        101,
        people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            ops::Op::Message {
                task: director,
                kind: ops::MessageKind::Answer { question },
                words: b"late answer".as_slice().into(),
            },
        ),
    );
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::refused(people::Refusal::QuestionAnswered {
            question,
            by: people::QuestionAnswerer::Task(director)
        })))
    );
    assert!(
        !world.commits[before..]
            .iter()
            .flatten()
            .any(|write| matches!(write, root::Write::Save(root::Record::Core(core::Record::Tasks(_))))),
        "neither refusal writes task state or activity"
    );
}

#[test]
fn the_application_cannot_answer_as_a_non_conversation_when_person_answers_is_on() {
    let (mut world, director, delegate, to_director) = application_question_world(821);
    let to_delegate = task_only_question(&mut world, director, delegate);
    let refused = core::CallPart::MessageRefused(tasks::Problem::new(Some(director), tasks::Refusal::Reference));
    for (completion, question) in [(2, to_director), (3, to_delegate)] {
        let key = run_key(&world, delegate, completion);
        assert_eq!(application_answer(&mut world, key, director, question), refused);
    }
    reply(&mut world, delegate, director, to_delegate, 4);
}

fn task_only_question(world: &mut jig_core_world::world::World, director: u64, delegate: u64) -> u64 {
    message(world, director, delegate, 2, tasks::MessageKind::Question, b"task-only question?")
}

#[test]
fn with_the_switch_off_the_application_uses_the_ordinary_answer() {
    let (mut world, director) = question_world(822, None);
    let delegate = chat_task(&world);
    let question = task_only_question(&mut world, director, delegate);
    let key = run_key(&world, delegate, 1);
    let core::CallPart::Sent { message, deferred: false, passed: None, subject: None } =
        application_answer(&mut world, key, director, question)
    else {
        panic!("ordinary answer: {:?}", world.answers.last());
    };
    assert!(live_task(&world, director).inbox.iter().any(|word| word.number == message
        && word.from == tasks::Party::Task(delegate)
        && word.kind == tasks::MessageKind::Answer { question }));
}

#[test]
fn enabling_direct_answers_accepts_an_open_relay_question_after_restart() {
    let seed = 813;
    let (mut world, director) = question_world(seed, None);
    let delegate = chat_task(&world);
    let question = question(&mut world, director, 1);
    assert_eq!(
        jig_core_world::fixtures::live_row(&world, delegate).questions[0].answerer,
        tasks::Party::Task(director)
    );
    // The application applies its startup setting to the replacement core.
    restart_with_person_answers(&mut world, seed);
    request(
        &mut world,
        100,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Message {
                task: director,
                words: b"proceed".as_slice().into(),
                kind: jig_domain_contract::ops::MessageKind::Answer { question },
            },
        ),
    );
    assert!(jig_core_world::fixtures::live_row(&world, delegate).questions.is_empty());
}

#[test]
fn an_owing_delegates_early_finish_commits_the_reminder_and_resumes() {
    let (mut world, parent) = question_world_with_obligation(809, None, None, true, true, None, Box::new([]));
    let delegate = chat_task(&world);
    world.turn(1, 1, None, b"prepared a plan");
    let attempt = run_key(&world, delegate, 0).attempt;
    world.send(root::Event::Answer {
        read: None,
        refused: Box::new([]),
        channel: skein_lib::Token::new(7),
        task: delegate,
        attempt,
        cumulative: 1,
        end: tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: b"plan ready".as_slice().into() },
            cancel_delegates: false,
        },
    });
    let assigned = world.assigned.as_ref().expect("immediate next run");
    assert_eq!(assigned.task, delegate);
    assert!(assigned.attempt > attempt);
    assert!(assigned.messages.iter().any(|word| word.kind == tasks::MessageKind::QuestionOwed
        && word.words.as_ref()
            == b"You owe your requester a question: ask your plan with message, as a question, and wait."));
    let transcript = world
        .assignment_transcripts
        .iter()
        .rev()
        .find(|transcript| transcript.task == delegate)
        .expect("resumed delegate transcript");
    assert_eq!(transcript.turns.as_ref(), [Box::<[u8]>::from(b"prepared a plan".as_slice())]);
    let question = message(&mut world, delegate, parent, 1, tasks::MessageKind::Question, b"proceed with this plan?");
    request(
        &mut world,
        99,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Message {
                task: parent,
                words: b"proceed".as_slice().into(),
                kind: jig_domain_contract::ops::MessageKind::Answer { question },
            },
        ),
    );
    finish_chat(&mut world, delegate);
    world.restart(809, false);
}

#[test]
fn parking_with_nothing_awaited_commits_the_notice_and_resumes() {
    let (mut world, _) = question_world(814, None);
    let task = chat_task(&world);
    world.turn(1, 1, None, b"waiting after work");
    let attempt = run_key(&world, task, 0).attempt;
    world.send(root::Event::Answer {
        read: None,
        refused: Box::new([]),
        channel: skein_lib::Token::new(7),
        task,
        attempt,
        cumulative: 1,
        end: tasks::End::Parked,
    });
    let assigned = world.assigned.as_ref().expect("immediate next run");
    assert_eq!(assigned.task, task);
    assert!(assigned.attempt > attempt);
    assert!(assigned.messages.iter().any(|word| word.kind == tasks::MessageKind::NothingAwaited
        && word.words.as_ref()
            == b"Nothing more will come: your delegates have ended and no question waits. Finish with your result."));
    finish_chat(&mut world, task);
    world.restart(814, false);
}

fn closer_configuration(seed: u64) -> (root::Config, root::Limits) {
    use jig_domain_authority::Executor;
    let (mut configuration, limits) = jig_core_world::faults::plan_fixture(seed);
    let kinds: Box<[Executor]> = Box::new([Executor::Charter(1), Executor::Procedure(6)]);
    configuration.core.defaults.rules.ceiling.delegation.kinds.clone_from(&kinds);
    let policy = &mut configuration.core.seed_projects[0].policy.policy;
    policy.ceiling.delegation.kinds.clone_from(&kinds);
    policy.roles[0].authority.delegation.kinds = kinds;
    configuration.first.procedures[0].number = 6;
    (configuration, limits)
}

fn closer_world(seed: u64, tools: u64) -> World {
    let (configuration, limits) = closer_configuration(seed);
    let mut member = jig_test_profile::fixtures::conversation_member(false);
    member.flags.conversation = false;
    member.flags.ended_by = people::EndedBy::Closer(people::Closer { connector: 1, code: 6 });
    member.authority.tools |= tools;
    member.authority.delegation.kinds = Box::new([people::Executor::Charter(1), people::Executor::Procedure(6)]);
    let mut world = jig_core_world::world::World::new(Setup {
        seed,
        configuration: Some(configuration),
        limits,
        initial: Some(jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(Box::new([member])) },
        )),
        ..Setup::default()
    });
    world.hold_procedures = true;
    world
}

#[test]
fn a_finish_parked_for_its_closer_makes_it_and_numbers_no_notice() {
    use jig_core_world::fixtures::live_row;
    let seed = 815;
    let mut world = closer_world(seed, 0);
    let assigned = world.assigned.as_ref().expect("closer-ended agent assigned");
    let task = assigned.task;
    let attempt = assigned.attempt;
    let before = world.assignments.len();
    let messages = world.domain.core().counters.deployment().messages;
    let tasks = world.domain.core().counters.deployment().tasks;
    let result = tasks::TaskResult::Report { raised: Box::new([]), words: b"delivered".as_slice().into() };
    world.end(tasks::End::Finished { result: result.clone(), cancel_delegates: false }, 0);
    let parent = live_row(&world, task);
    assert_eq!(parent.parked_result(), Some(&result));
    let closer = parent.closer.expect("core numbered and made the closer");
    assert_eq!(world.domain.core().counters.deployment().tasks, tasks + 1);
    assert_eq!(parent.phase, tasks::Phase::Active(tasks::Active::Idle));
    assert_eq!(parent.tries(), tasks::Tries::NONE);
    assert_eq!(parent.last_message, 0);
    assert_eq!(world.domain.core().counters.deployment().messages, messages);
    assert_eq!(parent.attempt, attempt);
    assert_eq!(parent.delegates.as_ref(), [closer]);
    let row = live_row(&world, closer);
    assert_eq!(row.executor(), tasks::Executor::Procedure { connector: 1, code: 6 });
    assert_eq!(row.requester, tasks::Party::Task(task));
    assert_eq!(row.spec.words.as_ref(), tasks::CLOSER_WORDS);
    assert_eq!(world.assignments.len(), before);
    assert!(
        world
            .procedure_inputs
            .iter()
            .any(|(_, connector, code, context)| *connector == 1 && *code == 6 && context.task == closer)
    );
    let (step, connector, code, _) = world.procedure_inputs.last().expect("closer offered");
    world.send(root::Event::connector_up(
        *connector,
        jig::Up::Procedures(jig::procedures::Up::Step {
            task: closer,
            step: *step,
            code: u32::from(*code),
            decision: core::ProcedureStep::new(core::StepEnd::Result(tasks::TaskResult::Report {
                raised: Box::new([]),
                words: b"closed".as_slice().into(),
            })),
        }),
    ));
    assert!(world.domain.core().tasks.task(task).is_none());
    assert_eq!(world.assignments.len(), before);
    world.restart(seed, false);
}

#[test]
fn core_start_makes_the_closer_for_a_restored_idle_task() {
    use jig_core_world::fixtures::live_row;
    use skein_lib::{ReplyTo, Token};

    const SEED: u64 = 816;
    const TIMER_DELAY: Duration = Duration::from_secs(60 * 60);
    let mut world = closer_world(SEED, core::ToolFamilies::JIG.subscribe.0);
    let call = world.call_key(1);
    let task = call.task;
    let at = Wall::from_nanos(world.wall_time().as_nanos() + TIMER_DELAY.as_nanos());
    let kind = tasks::SubscriptionKind::Timer { at, period: None };
    world.send(world.run_act(call, ReplyTo::new(Token::new(1)), ops::Op::Subscribe { kind }, None));
    let (_, _, core::CallPart::Subscribed { subscription }) = world.answers.last().expect("timer call answered") else {
        panic!("timer was not admitted: {:?}", world.answers.last())
    };
    let number = *subscription;
    world.end(tasks::End::Parked, 0);

    // Keep an old build's idle row: it counted a watch of its own end as a wait.
    let mut parked = live_row(&world, task).clone();
    assert_eq!(parked.phase, tasks::Phase::Active(tasks::Active::Idle));
    assert_eq!(parked.closer, None);
    assert_eq!(parked.subscriptions.as_ref(), [tasks::Subscription { number, kind }]);
    let kind = tasks::SubscriptionKind::Task { target: task, held: false, result: true };
    parked.subscriptions = Box::new([tasks::Subscription { number, kind }]);
    let counters = world.domain.core().counters.deployment();
    let (before_tasks, before_messages) = (counters.tasks, counters.messages);
    let before_assignments = world.assignments.len();
    let (attempt, tries) = (parked.attempt, parked.tries());
    world.store.seed(Box::new([root::Record::Core(core::Record::Tasks(tasks::Stored::Live(Box::new(parked))))]));

    world.restart_with(closer_configuration(SEED).0);
    assert!(world.domain.ready());
    let parent = live_row(&world, task);
    let closer = parent.closer.expect("core numbered the restored task's closer");
    assert_eq!(parent.phase, tasks::Phase::Active(tasks::Active::Idle));
    assert_eq!(parent.delegates.as_ref(), [closer]);
    assert_eq!((parent.attempt, parent.tries()), (attempt, tries));
    let counters = world.domain.core().counters.deployment();
    assert_eq!((counters.tasks, counters.messages), (before_tasks + 1, before_messages));
    assert_eq!(world.assignments.len(), before_assignments);
    assert_eq!(live_row(&world, closer).requester, tasks::Party::Task(task));
    assert!(
        world
            .procedure_inputs
            .iter()
            .any(|(_, connector, code, context)| { *connector == 1 && *code == 6 && context.task == closer })
    );
}
