//! A held change's requester replies to its person before parking (temper/docs/design/domain/forge/change/repairs.md).
use super::*;
use jig_domain_core::reads;

const CHANNEL: Token = Token::new(7);
// The chat and its producer were assigned before the hold wakes the chat.
const CHAT_AND_PRODUCER: usize = 2;
const STEPS: u32 = 200; // The world's durable-round-trip allowance.
const REASON: &[u8] = b"the repository has no search UI; no files changed";

fn change_row(world: &World, task: u64) -> forge_top::ChangeRow {
    world.store.change(task).expect("durable change")
}

fn delegate_count(world: &World, task: u64) -> usize {
    world
        .store
        .rows
        .values()
        .filter(|record| {
            matches!(record,
        Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row) | tasks::Stored::Ended(row)))
            if row.requester == tasks::Party::Task(task))
        })
        .count()
}

#[test]
#[expect(clippy::too_many_lines, reason = "one race follows a hold before reads through release and landing")]
fn a_change_held_for_effects_before_its_producer_asks_its_producer_once_released() {
    let mut world = change_tool::coordinated(World::configured(true, true));
    world.send(protocol::hello_slots(CHANNEL, 2, Box::new([])));
    let coordinator = change_tool::coordinator(&mut world, 92, 250);
    let engine::CallAnswer::Delegated(made) = change_tool::change(&mut world, &coordinator, 93, None, b"Small fix")
    else {
        panic!("change delegated")
    };
    let task = made[0].task;
    let mut first_read = None;
    for _ in 0..STEPS {
        if let Some(index) = world.events.iter().position(|event| {
            matches!(event,
            engine::Event::Forge(event) if matches!(event.as_ref(),
                forge_top::Event::Client(skein_forge_client::Event::Answered { .. })))
        }) {
            first_read = world.events.remove(index);
            break;
        }
        world.tick();
    }
    let first_read = first_read.expect("first read has not returned to the change");
    assert!(matches!(
        change_row(&world, task).change.state,
        temper_engine_domain_forge_change::State::Producing { requested: false }
    ));
    assert_eq!(delegate_count(&world, task), 0);
    let tasks::Executor::Procedure { connector, code } = live_task(&world, task).executor() else {
        panic!("change procedure")
    };
    world.send(engine::Event::Party(engine::PartyInput::ProcedureStep {
        task,
        step: live_task(&world, task).attempt + 1,
        connector,
        code,
        decision: engine::ProcedureStep::new(engine::StepEnd::Hold(tasks::Hold::Effects)),
    }));
    for _ in 0..STEPS {
        world.tick();
        if matches!(live_task(&world, task).phase, tasks::Phase::Held { why: tasks::Hold::Effects, .. }) {
            break;
        }
    }
    assert!(matches!(live_task(&world, task).phase, tasks::Phase::Held { why: tasks::Hold::Effects, .. }));
    assert!(change_row(&world, task).delegate.is_none());
    assert_eq!(delegate_count(&world, task), 0);
    world.send(first_read);
    world.advance_ticks(STEPS);
    assert!(matches!(live_task(&world, task).phase, tasks::Phase::Held { why: tasks::Hold::Effects, .. }));
    assert!(change_row(&world, task).delegate.is_none());
    assert_eq!(delegate_count(&world, task), 0, "returning reads cannot make a producer while held");
    let revision = live_task(&world, task).revisions.hold;
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Release { task, revision, again: None },
            );
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(94)),
                    sign_in: world.signed_in.expect("owner signed in"),
                    key: [94; 16],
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
    for _ in 0..STEPS {
        world.tick();
        if delegate_count(&world, task) != 0 {
            break;
        }
    }
    assert_eq!(delegate_count(&world, task), 1, "release asks exactly one producer");
    let producer = super::reviews::next_assignment(&mut world, 1);
    assert_eq!(live_task(&world, producer.task).requester, tasks::Party::Task(task));
    assert_eq!(
        change_row(&world, task).delegate,
        Some((producer.task, temper_engine_domain_forge_change::Delegate::Produce))
    );
    let branch = change_row(&world, task).branch.clone();
    let head = world.worker_commit(world.main_tip(), b"file", b"fixed");
    world.run_push(&producer, &branch, head, 1);
    let event = world.protocol.answer(
        CHANNEL,
        producer.task,
        producer.attempt,
        5,
        tasks::End::Finished {
            result: tasks::TaskResult::Change {
                raised: Box::new([]),
                title: tasks::ChangeTitle::new(b"Small fix".as_slice().into()),
                connector,
                kind: 2,
                resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
                words: b"pushed".as_slice().into(),
            },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    world.send(event);
    for _ in 0..STEPS {
        world.tick();
        if matches!(change_row(&world, task).change.state, temper_engine_domain_forge_change::State::Landed { .. }) {
            break;
        }
    }
    assert!(matches!(change_row(&world, task).change.state, temper_engine_domain_forge_change::State::Landed { .. }));
    assert_eq!(world.merges, 1);
    assert_eq!(delegate_count(&world, task), 1, "landing keeps the single producer");
    world.close();
}

#[test]
fn a_lagging_pull_head_waits_without_drift_then_goes_on_at_the_branch_head() {
    use temper_engine_domain_forge_change::State;
    let configured = World::configured(true, true);
    let (mut world, task, head, _) = super::light_rules::pushed_change_in(configured, false, b"main");
    world.lagging_pull_head = Some(translate::commit(1));
    for _ in 0..STEPS {
        world.tick();
        if matches!(change_row(&world, task).change.state, State::Opening { requested: true } | State::Held { .. }) {
            break;
        }
    }
    world.advance_ticks(STEPS);
    if let tasks::Phase::Held { source: Some(source), .. } = &live_task(&world, task).phase {
        let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("hold account") };
        panic!("unexpected hold: {}", core::str::from_utf8(words).expect("hold UTF-8"));
    }
    assert_eq!(change_row(&world, task).change.state, State::Opening { requested: true });
    assert_eq!(change_row(&world, task).change.last_head, Some(translate::commit(head)));
    let since = change_row(&world, task).change.since;
    world.advance_ticks(20);
    assert_eq!(change_row(&world, task).change.since, since, "waiting counts the opening stall");
    world.lagging_pull_head = None;
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint {
        hint: skein_forge::api::Hint {
            repository: forge_world::REPO,
            change: skein_forge::api::Change::Item(change_row(&world, task).pull.expect("open pull")),
            key: None,
        },
    })));
    for _ in 0..STEPS {
        world.tick();
        if matches!(change_row(&world, task).change.state, State::Landed { .. }) {
            break;
        }
    }
    assert!(matches!(change_row(&world, task).change.state, State::Landed { .. }));
    assert_eq!(world.merges, 1);
    world.close();
}

#[test]
fn a_chat_tells_its_person_why_its_change_holds_before_waiting() {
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
            result_bytes: Some(tasks::HOLD_ACCOUNT_BYTES),
            // The chat's live delegate and landing subscription keep inbox room;
            // the hold's Words need ordinary inbox room beside both.
            message_inbox_bytes: Some(3 * tasks::HOLD_ACCOUNT_BYTES),
            ..StoryLimits::default()
        },
    );
    let mut world = temper_engine_domain_world::starting::adopted(world);
    world.send(protocol::hello_slots(CHANNEL, 2, Box::new([])));
    let (chat, change) = change_tool::accept_change_offer(&mut world, b"Fix widget's empty search state");
    let producer = reviews::producer_for(&mut world, change);
    let terminal = world.protocol.answer(
        CHANNEL,
        producer.task,
        producer.attempt,
        5,
        tasks::End::Finished { result: tasks::TaskResult::Failure { reason: REASON.into() }, cancel_delegates: false },
        engine::Parts::none(),
    );
    world.send(terminal);
    let resumed = super::reviews::next_assignment(&mut world, CHAT_AND_PRODUCER);
    assert_eq!(resumed.task, chat.task);
    let notice = resumed
        .messages
        .iter()
        .find(|word| word.from == tasks::Party::Task(change) && word.kind == tasks::MessageKind::Words)
        .expect("the hold wakes its requester with its words");
    assert_eq!(notice.words.as_ref(), REASON);
    // The scripted worker chooses to report the hold before waiting.
    let reply = format!(
        "The change holds: {}. You decide: release it to go on, or cancel it.",
        core::str::from_utf8(&notice.words).expect("hold words")
    );
    let read = resumed.messages.iter().map(|word| word.number).max();
    world.send(protocol::turn(CHANNEL, resumed.task, resumed.attempt, 1, 0, read, reply.as_bytes()));
    park_after_turn(&mut world, &resumed, read, 1);
    world.advance_ticks(STEPS);
    assert!(matches!(live_task(&world, chat.task).phase, tasks::Phase::Active(tasks::Active::Idle)));
    let reads::Answer::Ended(past) =
        world.party_read(reads::Read::Turn { task: chat.task, attempt: resumed.attempt, turn: 1 })
    else {
        panic!("person reads the reply after the chat waits")
    };
    let reads::EndedValue::Turn(turn) = past.value else { panic!("chat turn") };
    assert_eq!(turn.transcript.as_ref(), reply.as_bytes());
    assert!(turn.transcript.windows(REASON.len()).any(|bytes| bytes == REASON));
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one story fills six entries with eight changes, then drains the wait without a release"
)]
fn eight_changes_open_through_a_six_entry_outbox_without_a_persons_release() {
    const CHANGES: usize = 8;
    let mut world = World::configured_limits(
        true,
        true,
        false,
        1000,
        Gate::default(),
        None,
        StoryLimits {
            slots: Some(8),
            tasks: Some(24),
            authority_batch: Some(8),
            tasks_batch: Some(8),
            task_delegates: Some(8),
            tree_tasks: Some(24),
            inbox_messages: Some(16),
            forge_branches: Some(16),
            forge_entries: Some(6),
            forge_holds: Some(24),
            forge_pending: Some(16),
            forge_calls: Some(4),
            forge_rate: Some(1000),
            ..StoryLimits::default()
        },
    );
    world.fake_env.limits.latency_min = Duration::ZERO;
    world.fake_env.limits.latency_max = Duration::ZERO;
    world = change_tool::coordinated(world);
    world.send(protocol::hello_slots(CHANNEL, 8, Box::new([])));
    let coordinator = change_tool::coordinator(&mut world, 92, 1000);
    let event = world.protocol.call(
        CHANNEL,
        coordinator.task,
        coordinator.attempt,
        93,
        engine::Call {
            completion: 93,
            position: 1,
            tool: engine::Tool::Change {
                changes: vec![engine::ChangeCall::words(b"Independent fix".as_slice().into(), None); CHANGES]
                    .into_boxed_slice(),
            },
        },
    );
    world.send(event);
    world.until(Until::Delegated);
    let Some(engine::CallAnswer::Delegated(made)) = world.answers.last() else {
        panic!("eight changes admitted: {:?}", world.answers)
    };
    let changes: Vec<_> = made.iter().map(|member| member.task).collect();
    assert_eq!(changes.len(), CHANGES);
    let finished = world.protocol.answer(
        CHANNEL,
        coordinator.task,
        coordinator.attempt,
        5,
        tasks::End::Finished {
            result: tasks::TaskResult::Report {
                raised: Box::new([]),
                words: b"Requested eight fixes".as_slice().into(),
            },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    world.send(finished);
    let producers: Vec<_> = changes.iter().map(|task| super::reviews::producer_for(&mut world, *task)).collect();
    world.hold_write_answers = Some(HoldWrite::All);
    for (task, producer) in changes.iter().zip(&producers) {
        let branch = change_row(&world, *task).branch;
        super::reviews::produce(&mut world, producer, &branch);
        world.fake.reclaim();
    }
    for _ in 0..1000 {
        world.tick();
        if changes.iter().filter(|task| world.store.change_hot(**task).expect("durable change").room.is_some()).count()
            == 2
        {
            break;
        }
    }
    assert_eq!(
        changes.iter().filter(|task| world.store.change_hot(**task).expect("durable change").room.is_some()).count(),
        2,
        "six entries are kept and two changes wait: {:?}; writes {:?}",
        changes
            .iter()
            .map(|task| (task, change_row(&world, *task).change.state, live_task(&world, *task).phase.clone()))
            .collect::<Vec<_>>(),
        world.writes
    );
    for task in &changes {
        assert!(!matches!(live_task(&world, *task).phase, tasks::Phase::Held { .. }));
    }
    world.release_write_answers();
    world.tick_interval = Duration::from_millis(10);
    for _ in 0..1000 {
        world.tick();
        for task in &changes {
            assert!(
                !matches!(live_task(&world, *task).phase, tasks::Phase::Held { .. }),
                "change {task} held: {:?}; row {:?}",
                live_task(&world, *task).phase,
                change_row(&world, *task).change.state
            );
        }
        if changes.iter().all(|task| {
            let row = world.store.change_hot(*task).expect("durable change");
            row.pull.is_some() && row.room.is_none()
        }) {
            break;
        }
    }
    let pulls: std::collections::BTreeSet<_> = changes
        .iter()
        .map(|task| {
            let row = world.store.change_hot(*task).expect("durable change");
            assert_eq!(row.room, None);
            row.pull.unwrap_or_else(|| {
                panic!(
                    "change {task}: {:?}, task {:?}, writes {:?}",
                    row.change.state,
                    live_task(&world, *task).phase,
                    world.writes
                )
            })
        })
        .collect();
    assert_eq!(pulls.len(), CHANGES, "one distinct pull per change");
}
