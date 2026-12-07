//! The plan face's landing tail below the process boundary (temper/docs/design/testing/process-tier.md).
use super::*;
use crate::accounts_restart::{connect_plan, plan_provider, plan_sign_in, plan_source};
use jig_domain_core::{documents, reads};
use jig_domain_link::{Form, Scheme};
use temper_engine_domain_forge_change::{Delegate, GateKind, State};
use temper_engine_domain_world::tier_runs::{LANDING_TICKS, restart_cut, task, until, until_with_peer};

const CHANNEL: Token = Token::new(7);
const OFFERED: &[u8] = b"Here is the work";
const LANDED: &[u8] = b"The change landed.";
const REOPENED: &[u8] = b"The change is still on main.";
const CLOSED: &[u8] = b"The chat is now closed.";

#[test]
fn a_landed_chats_reply_is_committed_once_and_nothing_reruns_after_a_restart() {
    let world = World::configured_limits(
        true,
        true,
        false,
        1000,
        Gate::default(),
        None,
        StoryLimits {
            scripted_ways: true,
            goal_files: change_tool::CHANGE_FILES,
            task_holdings: Some(3),
            ..StoryLimits::default()
        },
    )
    .with_personal_plan(plan_provider());
    let mut world = temper_engine_domain_world::starting::adopted(world);
    let source = connect(&mut world);
    let (chat, change, producer, reviewer) = land(&mut world, source);
    let reply = reviews::next_assignment(&mut world, 3);
    assert_eq!(reply.task, chat);
    assert_plan_grant(&reply, source);
    assert!(reply.messages.iter().any(|word| word.from == tasks::Party::Task(change)
        && matches!(word.kind, tasks::MessageKind::Result(tasks::ResultKind::Change { .. }))));
    let read = reply.messages.last().map(|word| word.number);
    world.send(protocol::turn(CHANNEL, chat, reply.attempt, 1, 0, read, LANDED));
    park_after_turn(&mut world, &reply, read, 1);
    world.oracle_settle();
    assert_eq!(task(&world, chat).phase, tasks::Phase::Active(tasks::Active::Idle));
    assert_replies(&mut world, chat, &[OFFERED, LANDED]);
    assert_delegates(&mut world, chat, change, producer, reviewer);
    let before = world.assigned.len();
    let writes = world.writes.len();
    assert_eq!(world.assigned.iter().map(|run| run.task).collect::<Vec<_>>(), [chat, producer, reviewer, chat]);
    assert!(restart_cut(&world));
    world.restart_same();
    world.signed_in = None;
    world.sign_in();
    assert_delegates(&mut world, chat, change, producer, reviewer);
    assert_replies(&mut world, chat, &[OFFERED, LANDED]);
    assert_eq!(world.assigned.len(), before, "idle chat and ended delegates do not rerun");

    let continued = continue_chat(&mut world, chat, before, source);
    assert_eq!(world.writes.len(), writes, "restart did not repeat the landing");
    close_chat(&mut world, &continued);
    assert_copy_cleanup(&world, &continued, writes);
    assert_replies(&mut world, chat, &[OFFERED, LANDED, REOPENED, CLOSED]);
    assert_delegates(&mut world, chat, change, producer, reviewer);
    assert_eq!(world.assigned.len(), before + 1, "no producer or reviewer assigned after restart");
    assert_eq!(world.merges, 1, "closing the copy did not repeat the landing");
    assert_closed(&mut world, chat, change, producer, reviewer);
    world.close();
}

fn assert_copy_cleanup(world: &World, run: &engine::Assignment, writes: usize) {
    let item = &run.workspace.repositories[0];
    let copy = item.push.as_deref().expect("copy branch");
    let offer = &item.copy.as_ref().expect("copy checkout").offer;
    let deleted = world.writes[writes..].iter().map(|write| match write {
        skein_forge::api::Write::DeleteBranch { branch } => branch.as_ref(),
        other => panic!("closing the chat only drops its refs: {other:?}"),
    });
    let mut deleted: Vec<_> = deleted.collect();
    deleted.sort_unstable();
    let mut expected = [copy, offer.as_ref()];
    expected.sort_unstable();
    assert_eq!(deleted, expected);
}

fn connect(world: &mut World) -> u32 {
    world.send(connect_plan(world.signed_in.expect("owner's session")));
    world.oracle_settle();
    let source = plan_source(&world.protocol);
    world.protocol.sign_in_sources.insert(source);
    for event in plan_sign_in(source) {
        world.send(event);
        world.oracle_settle();
    }
    source
}

fn land(world: &mut World, source: u32) -> (u64, u64, u64, u64) {
    world.send(protocol::hello_slots(CHANNEL, 2, Box::new([])));
    let (chat, change) = change_tool::accept_change_offer(world, b"Update the file");
    assert_plan_grant(&chat, source);
    let producer = reviews::next_assignment(world, 1);
    assert_eq!(task(world, producer.task).requester, tasks::Party::Task(change));
    assert_plan_grant(&producer, source);
    let branch = producer.workspace.repositories[0].push.as_deref().expect("producer's branch");
    let base = world.main_tip();
    change_tool::deliver_change_from(world, &producer, branch, b"Small fix", base);
    let head = translate::commit(world.fake.branch(b"org/repo", branch).expect("producer pushed"));
    let verdict =
        tasks::TaskResult::Verdict { code: 1, fields: Box::new([]), words: b"Approved for landing.".as_slice().into() };
    let mut reviewer = None;
    until_with_peer(
        world,
        LANDING_TICKS,
        "change ended with a landing",
        |world| {
            if reviewer.is_none()
                && let Some(run) = world.assigned.get(2).cloned()
            {
                let row = world.store.change(change).expect("the accepted change");
                assert_eq!(row.change.state, State::Gating { head, asked: Box::new([1]) });
                assert_eq!(row.delegate, Some((run.task, Delegate::Gate { number: 1, head })));
                let [gate] = row.change.gates.as_ref() else { panic!("one stock review: {:?}", row.change.gates) };
                assert_eq!((gate.number, gate.kind, gate.blocking), (1, GateKind::Agent, true));
                assert_eq!(run.charter, 4, "the deployment's review charter");
                let review = task(world, run.task);
                assert_eq!(review.requester, tasks::Party::Task(change));
                assert!(matches!(review.contract, tasks::Contract::Verdict { .. }));
                assert_eq!(world.merges, 0, "the review is required before landing");
                reviews::finish_review(world, &run, verdict.clone());
                reviewer = Some(run.task);
            }
        },
        |world| {
            matches!(
                task(world, change).phase,
                tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Change { .. }))
            )
        },
    );
    let reviewer = reviewer.expect("answered the full stock review");
    assert_eq!(task(world, reviewer).phase, tasks::Phase::Ended(tasks::Ending::Done(verdict)));
    assert_eq!(world.merges, 1);
    (chat.task, change, producer.task, reviewer)
}

fn assert_plan_grant(run: &engine::Assignment, source: u32) {
    let credentials = run.grants.iter().filter(|grant| matches!(grant.form, Form::Credential(_)));
    assert_eq!(
        credentials.map(|grant| (grant.account, grant.form)).collect::<Vec<_>>(),
        [(source, Form::Credential(Scheme::Bearer))],
        "the party's plan is the only model grant"
    );
}

fn continue_chat(world: &mut World, task: u64, index: usize, source: u32) -> engine::Assignment {
    ask(
        world,
        94,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Message {
                task,
                words: b"Did it stay landed?".as_slice().into(),
                kind: jig_domain_contract::ops::MessageKind::Words,
            },
        ),
    );
    let run = reviews::next_assignment(world, index);
    assert_eq!(run.task, task);
    assert_plan_grant(&run, source);
    let read = run.messages.last().map(|word| word.number);
    world.send(protocol::turn(CHANNEL, task, run.attempt, 1, 0, read, REOPENED));
    world.oracle_settle();
    assert_replies(world, task, &[OFFERED, LANDED, REOPENED]);
    run
}

fn close_chat(world: &mut World, run: &engine::Assignment) {
    ask(
        world,
        95,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Cancel {
                task: run.task,
                reason: b"Close chat".as_slice().into(),
                grace: Some(Duration::from_secs(5)),
            },
        ),
    );
    until(world, LANDING_TICKS, "close asks the run to finish", |world| {
        matches!(task(world, run.task).phase, tasks::Phase::Closing(_))
    });
    let read = run.messages.last().map(|word| word.number);
    world.send(protocol::turn(CHANNEL, run.task, run.attempt, 2, 0, read, CLOSED));
    park_after_turn(world, run, read, 2);
    until(world, LANDING_TICKS, "chat ended", |world| {
        matches!(&task(world, run.task).phase,
            tasks::Phase::Ended(tasks::Ending::Cancelled { reason, result: None, .. }) if reason.as_ref() == b"Close chat")
    });
}

fn ask(world: &mut World, key: u8, ask: jig_domain_people::PartyIntent) {
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = ask;
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(u64::from(key))),
                    sign_in: world.signed_in.expect("owner session"),
                    key: [key; 16],
                },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
}

fn assert_replies(world: &mut World, chat: u64, expected: &[&[u8]]) {
    let mut turns = world
        .store
        .rows
        .values()
        .filter_map(|row| {
            if let Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Turn(turn))) = row
                && turn.task == chat
            {
                Some((turn.attempt, turn.turn))
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    turns.sort_unstable();
    assert_eq!(turns.len(), expected.len(), "each reply was committed once");
    for ((attempt, turn), words) in turns.into_iter().zip(expected) {
        let reads::Answer::Ended(past) = world.party_read(reads::Read::Turn { task: chat, attempt, turn }) else {
            panic!("the party reads the committed turn {attempt}/{turn}")
        };
        let reads::EndedValue::Turn(turn) = past.value else { panic!("committed turn") };
        assert_eq!(turn.transcript.as_ref(), *words);
    }
}

fn assert_delegates(world: &mut World, chat: u64, change: u64, producer: u64, reviewer: u64) {
    for (parent, expected) in [(chat, [change].as_slice()), (change, [producer, reviewer].as_slice())] {
        let reads::Answer::Page(page) = world.party_read(reads::Read::EndedDelegates { task: parent, from: None })
        else {
            panic!("ended delegates")
        };
        assert!(!page.cut && page.next.is_none());
        let mut ended: Vec<_> = page
            .rows
            .iter()
            .map(|row| {
                let reads::PageRow::EndedDelegate(row) = row else { panic!("ended delegate row") };
                row.chip.number
            })
            .collect();
        ended.sort_unstable();
        assert_eq!(ended, expected);
    }
}

fn assert_closed(world: &mut World, chat: u64, change: u64, producer: u64, reviewer: u64) {
    let query = documents::TaskQuery { project: Some(1), requester: None, ..jig_test_profile::fixtures::own_tasks() };
    let reads::Answer::Tasks(page) = world.party_read(reads::Read::Tasks { query, live: None, ended: None }) else {
        panic!("project task query")
    };
    assert!(page.live.is_empty() && page.live_next.is_none(), "no task left live");
    let mut ended = world
        .store
        .rows
        .keys()
        .filter_map(|key| {
            if let Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(task))) = key { Some(*task) } else { None }
        })
        .collect::<Vec<_>>();
    ended.sort_unstable();
    assert_eq!(ended, [chat, change, producer, reviewer], "exact task tree, no duplicate delegate");
    assert!(matches!(
        world.party_read(reads::Read::Task { task: reviewer + 1 }),
        reads::Answer::None(reads::Why::Unknown)
    ));
}
