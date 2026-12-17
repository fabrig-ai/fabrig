//! Both roots and Smith's domain share every durable and process crossing.
use jig_domain_tasks as tasks;
use temper_engine_domain::{Key, Record};
use temper_system_world::composed::{World, crossed_script, report_script, text_script};

#[test]
fn a_committed_chat_runs_through_the_worker_and_smith_and_returns_a_report() {
    let mut world = World::chat(910, report_script(false));
    world.run();
    let observed = &world.observed;
    assert_eq!(observed.assignments, 1);
    assert_eq!(observed.spawns, 1);
    assert_eq!(observed.answers, 1);
    assert_eq!(observed.gone, 1);
    assert_eq!(observed.turns, observed.turn_acks);
    assert!(observed.turns > 0);
    let task = world.assignment().task;
    assert!(matches!(world.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(task)))),
        Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row))))
        if matches!(row.phase, tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report { .. })))));
}

#[test]
fn an_open_chats_text_reply_ends_its_turn_after_one_call() {
    use jig_domain_core::{CoreRecord, Record as CoreRecordRow};
    use skein_lib::Duration;

    let reply = b"Hello there.";
    let mut world = World::open_chat(917, text_script(reply));
    world.run();
    let task = world.assignment().task;
    let attempt = world.assignment().attempt;
    let idle = world.assignment().run.policy.waiting;
    for elapsed in [Duration::ZERO, idle.saturating_add(Duration::from_secs(1))] {
        world.advance(elapsed);
        assert_eq!(world.agent().prompts().len(), 1, "a text reply needs no finite-run nudge");
        assert_eq!(world.observed.assignments, 1, "idle time starts no new attempt");
        assert_eq!(world.observed.answers, 1);
        let mut replies = 0;
        let mut terminals = 0;
        for row in world.store.rows.values() {
            match row {
                Record::Core(CoreRecordRow::Core(CoreRecord::Turn(turn))) if turn.task == task => {
                    replies += turn.transcript.windows(reply.len()).filter(|bytes| *bytes == reply).count();
                }
                Record::Core(CoreRecordRow::Core(CoreRecord::Terminal(terminal))) if terminal.task == task => {
                    assert_eq!(terminal.attempt, attempt);
                    assert!(!matches!(terminal.end, tasks::End::Failed(_)), "no failed run");
                    assert_eq!(terminal.end, tasks::End::Parked, "the Open reply parks its run");
                    terminals += 1;
                }
                Record::Core(_) | Record::Forge { .. } => {}
            }
        }
        assert_eq!(replies, 1, "the reply is committed once in this chat's conversation");
        assert_eq!(terminals, 1, "one committed activation terminal");
        let Some(Record::Core(CoreRecordRow::Tasks(tasks::Stored::Live(live)))) =
            world.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(task))))
        else {
            panic!("the chat remains live");
        };
        assert_eq!(live.tries(), tasks::Tries::NONE);
        assert_eq!(live.phase, tasks::Phase::Active(tasks::Active::Idle), "the chat waits for words");
        assert_eq!(live.attempt, attempt);
        assert_eq!(live.last_answer(), Some(attempt));
        assert!(!world.store.rows.contains_key(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(task)))));
    }
}

#[test]
fn an_open_chat_reads_then_replies_and_waits() {
    use jig_domain_core::{CoreRecord, Record as CoreRecordRow};
    use skein_fake_llm_domain::api::{Finish, Line, Part, Script, Turn};
    use temper_system_world::composed::call;

    let reply = b"Hello there.";
    let script = Script {
        pace: None,
        cue: b"Complete the task within its authority.".as_slice().into(),
        turns: Box::new([
            call(b"read", br#"{"path":"README.md"}"#),
            Turn {
                lines: Box::new([
                    Line::Text { text: reply.as_slice().into() },
                    Line::Call { name: b"wait".as_slice().into(), arguments: b"{}".as_slice().into() },
                ]),
                finish: Finish::ToolCalls,
                tokens: 20,
            },
        ]),
    };
    let mut world = World::open_chat_with_repository(957, script);
    world.run();
    assert_eq!(world.assignment().task, 1);
    let [_, answer] = world.agent().prompts() else { panic!("one read, then one reply with wait") };
    let read_content = format!("content: {:?}", b"The answer is 42.\n");
    assert!(
        answer.messages.iter().flat_map(|message| &message.parts).any(|part| {
            matches!(part, Part::ToolOutput { output, is_error: false, .. }
            if output.windows(read_content.len()).any(|bytes| bytes == read_content.as_bytes()))
        }),
        "the read result reaches the replying model"
    );
    assert_eq!(world.observed.turns, 2);
    assert_eq!(world.observed.turn_acks, 2);
    let mut turns: Vec<_> = world
        .store
        .rows
        .values()
        .filter_map(|row| match row {
            Record::Core(CoreRecordRow::Core(CoreRecord::Turn(turn))) if turn.task == 1 => Some(turn),
            _ => None,
        })
        .collect();
    turns.sort_by_key(|turn| turn.turn);
    assert_eq!(turns.len(), 2, "both turns are committed");
    assert_eq!(turns[1].turn, 2);
    assert!(turns[1].transcript.windows(reply.len()).any(|bytes| bytes == reply), "the reply is committed");
    let Some(Record::Core(CoreRecordRow::Tasks(tasks::Stored::Live(live)))) =
        world.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(1))))
    else {
        panic!("task 1 remains live");
    };
    assert_eq!(live.phase, tasks::Phase::Active(tasks::Active::Idle));
    assert_eq!(live.tries(), tasks::Tries::NONE);
}

#[test]
fn a_finite_chats_text_reply_is_nudged_and_finishes_with_its_report() {
    use jig_domain_core::{CoreRecord, Record as CoreRecordRow};
    use skein_fake_llm_domain::api::Part;

    let reply = b"Hello there.";
    let mut script = text_script(reply);
    let mut turns = script.turns.to_vec();
    turns.extend(report_script(false).turns);
    script.turns = turns.into_boxed_slice();
    let mut world = World::chat(919, script);
    world.run();

    let prompts = world.agent().prompts();
    assert_eq!(prompts.len(), 2, "a Finite reply is followed by one nudged call");
    // smith's prompt::render_nudge, Mode::Finite and Stop::EndTurn.
    let nudge = b"You stopped without calling `finish`, so the work is not done. Carry on with the work, and call `finish` when it is done. This is reminder ";
    assert!(
        prompts[1].messages.iter().any(|message| message.parts.iter().any(|part| {
            matches!(part, Part::Text { text } if text.windows(nudge.len()).any(|bytes| bytes == nudge))
        })),
        "the second prompt carries smith's Finite nudge"
    );
    assert_eq!(world.observed.assignments, 1);
    assert_eq!(world.observed.spawns, 1);
    assert_eq!(world.observed.answers, 1);

    let task = world.assignment().task;
    let attempt = world.assignment().attempt;
    let Some(Record::Core(CoreRecordRow::Tasks(tasks::Stored::Ended(ended)))) =
        world.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(task))))
    else {
        panic!("the Finite task ended");
    };
    assert_eq!(
        ended.phase,
        tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report {
            raised: Box::new([]),
            words: Box::from(&b"The composed run answered."[..]),
        }))
    );
    assert_eq!(ended.tries(), tasks::Tries::NONE, "the nudge spends no try");
    let mut replies = 0;
    let mut terminals = 0;
    for row in world.store.rows.values() {
        match row {
            Record::Core(CoreRecordRow::Core(CoreRecord::Turn(turn))) if turn.task == task => {
                replies += turn.transcript.windows(reply.len()).filter(|bytes| *bytes == reply).count();
            }
            Record::Core(CoreRecordRow::Core(CoreRecord::Terminal(terminal))) if terminal.task == task => {
                assert_eq!(terminal.attempt, attempt);
                assert!(!matches!(terminal.end, tasks::End::Failed(_)), "no failed run");
                terminals += 1;
            }
            Record::Core(_) | Record::Forge { .. } => {}
        }
    }
    assert_eq!(terminals, 1, "one committed activation terminal");
    assert_eq!(replies, 1, "the text reply is committed once in this chat's conversation");
}

#[test]
fn an_open_chats_reply_reaches_its_run_watch_in_pieces_before_its_turn_commits() {
    use jig_domain_core::{CoreRecord, Record as CoreRecordRow};
    use skein_fake_llm_domain::api::{Finish, Line, Script, Turn};

    // The process face plays the service's live producer; the world plays
    // the party's run watch (testing/tiers.md, 1.1).
    let reply = b"Hello there.";
    let pieces = 3;
    let mut world = World::open_chat_in_pieces(
        918,
        Script {
            pace: None,
            cue: Box::from(&b"Complete the task within its authority."[..]),
            turns: Box::new([Turn {
                lines: Box::new([Line::Text { text: reply.as_slice().into() }]),
                finish: Finish::Stop,
                tokens: 20,
            }]),
        },
        pieces,
    );
    for piece in 1..=pieces {
        let prefix = &reply[..reply.len() * piece / pieces];
        world.until_reply(prefix);
        let watch = world.run_watch.as_ref().expect("the party's run watch");
        assert_eq!(watch.text, prefix);
        assert_eq!(watch.turn, Some((world.assignment().attempt, 1, 0)));
        assert_eq!(world.observed.pieces, piece);
        assert_eq!(world.observed.turns, 0, "the reply turn is still behind its pieces");
        let task = world.assignment().task;
        assert!(
            !world.store.rows.values().any(|row| matches!(
                row,
                Record::Core(CoreRecordRow::Core(CoreRecord::Turn(turn))) if turn.task == task
            )),
            "no turn is committed while its reply is held"
        );
        world.release_reply();
    }
    world.run();
    assert_eq!(world.observed.pieces, pieces);
    assert_eq!(world.observed.turns, 1);
    assert_eq!(world.observed.turn_acks, 1);
    assert_eq!(world.run_watch.as_ref().expect("the party's run watch").text, reply);
    let task = world.assignment().task;
    let turns = world
        .store
        .rows
        .values()
        .filter_map(|row| match row {
            Record::Core(CoreRecordRow::Core(CoreRecord::Turn(turn))) if turn.task == task => Some(turn),
            Record::Core(_) | Record::Forge { .. } => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(turns.len(), 1, "one committed reply turn");
    assert_eq!(turns[0].attempt, world.assignment().attempt);
    assert!(turns[0].transcript.windows(reply.len()).any(|bytes| bytes == reply));
}

#[test]
fn smiths_host_call_and_its_durable_reply_traverse_the_worker_process_channel() {
    let mut world = World::chat(911, report_script(true));
    world.run();
    assert_eq!(world.observed.relays, 1);
    assert_eq!(world.observed.replies, 1);
    assert_eq!(world.agent().host_submissions().len(), 1);
    assert_eq!(world.agent().host_terminals().len(), 1);
    assert_eq!(world.observed.turns, world.observed.turn_acks);
}

#[test]
fn a_persons_words_reach_smith_through_the_live_worker_channel() {
    let mut world = World::chat(912, crossed_script());
    world.until_call();
    world.act(
        jig_fake_parties::Ask::Say {
            task: jig_fake_parties::Task::Last,
            words: Box::from(&b"continue with these words"[..]),
            release: None,
        },
        [42; 16],
    );
    world.run();
    assert!(world.observed.messages.iter().any(|(_, words)| words.as_ref() == b"continue with these words"));
    assert!(
        world
            .agent()
            .messages_seen()
            .iter()
            .any(|(_, seen)| matches!(seen, smith_agent_world::messages_referee::Seen::Input { .. }))
    );
}

#[test]
fn a_persons_stop_crosses_the_worker_and_cancels_smith_before_the_task_answers() {
    let mut world = World::chat(913, report_script(true));
    world.until_call();
    world.act(
        jig_fake_parties::Ask::Stop {
            task: jig_fake_parties::Task::Last,
            reason: Box::from(b"Parking the task".as_slice()),
        },
        [43; 16],
    );
    world.run();
    assert_eq!(world.observed.cancels, 1);
    assert!(matches!(
        world.agent().answer(),
        smith_domain_run::Answer::Failed { failure: smith_domain_run::RunFailure::Cancelled, .. }
    ));
    assert_eq!(world.observed.answers, 1);
    assert_eq!(world.observed.gone, 1);
}

#[test]
fn an_adopted_repository_is_prepared_by_the_worker_and_mounted_in_smith() {
    let mut world = World::with_repository(914, report_script(false));
    world.run();
    assert!(world.observed.checkouts >= 4);
    assert_eq!(world.assignment().workspace.repositories.len(), 1);
    let repository = &world.assignment().workspace.repositories[0];
    assert!(repository.push.is_none(), "inspection keeps the mount read only");
    assert_eq!(
        world.agent().disk().files().get(b"repo/src/lib.rs".as_slice()),
        Some(&b"pub fn answer() -> u32 { 42 }\n".as_slice())
    );
    assert_eq!(world.observed.answers, 1);
}

#[test]
fn a_parked_smith_run_resumes_from_the_prefix_restored_through_both_roots() {
    use skein_fake_llm_domain::api::{Finish, Line, Script, Turn};
    let mut world = World::open_chat(
        915,
        Script {
            pace: None,
            cue: Box::from(&b"Complete the task within its authority."[..]),
            turns: Box::new([
                Turn {
                    lines: Box::new([Line::Call { name: Box::from(&b"wait"[..]), arguments: Box::from(&b"{}"[..]) }]),
                    finish: Finish::ToolCalls,
                    tokens: 20,
                },
                Turn {
                    lines: Box::new([Line::Text { text: Box::from(&b"Waiting for the person."[..]) }]),
                    finish: Finish::Stop,
                    tokens: 20,
                },
                Turn {
                    lines: Box::new([Line::Call { name: Box::from(&b"wait"[..]), arguments: Box::from(&b"{}"[..]) }]),
                    finish: Finish::ToolCalls,
                    tokens: 20,
                },
            ]),
        },
    );
    world.run();
    assert!(matches!(world.agent().answer(), smith_domain_run::Answer::Parked { .. }));
    let previous = world.agent().turns().last().expect("committed conversation").sequence;
    let attempt = world.assignment().attempt;
    world.resume(b"continue", report_script(false));
    world.run();
    assert!(world.assignment().attempt > attempt);
    assert!(world.agent().turns().first().expect("resumed output").sequence > previous);
    assert_eq!(world.observed.assignments, 2);
    assert_eq!(world.observed.spawns, 2);
    assert_eq!(world.observed.answers, 2);
}

#[test]
fn dropping_a_held_host_relay_names_the_open_call_and_its_missing_match() {
    use temper_system_world::composed::restarts::Point;

    let point = Point::HostCall(1);
    let mut world = World::mid_turn_chat(925, report_script(true), b"Check the plan.", point);
    world.until_mid_turn(point);
    let finding = world.without_held_host_relay().expect_err("smith's call has no matching relay");
    assert!(finding.contains("smith a run's host calls task 1 attempt 1 completion 1 position 0"), "{finding}");
    assert!(finding.contains("holds an open call, matched by none of jig's a call record"), "{finding}");
    assert!(finding.contains("links' a relay in flight"), "{finding}");
}

#[test]
fn an_answered_producer_delivers_again_after_its_first_delivery() {
    let mut world = World::questioning_producer(924);
    world.continue_delivered_producer();
}

#[test]
fn a_withheld_store_commit_holds_the_party_reply_and_worker_assignment() {
    let mut world = World::chat(916, report_script(false));
    world.store.fault(temper_engine_domain_world::store::Fault::Hold { commits: 1 });
    for _ in 0..200 {
        world.tick();
    }
    assert!(world.store.applied > 0);
    assert!(world.party.replies.is_empty(), "the sign-in reply waits for durability acknowledgement");
    assert_eq!(world.observed.assignments, 0);
    assert_eq!(world.observed.spawns, 0);
    world.release_commits();
    world.run();
    assert_eq!(world.observed.answers, 1);
}

// This system world is the lowest one with real engine, worker and smith tool choice.
#[test]
fn an_agreed_goals_question_parks_at_the_stock_turn_boundary() {
    agreed_goal_walk(920, true);
}

#[test]
fn an_agreed_goals_earlier_wait_parks_and_resumes_with_stock_turns() {
    agreed_goal_walk(921, false);
}

#[test]
fn an_agreed_goals_repeated_delegation_receives_the_plan_refusal_then_asks_and_waits() {
    use skein_fake_llm_domain::api::Part;
    use temper_system_world::composed::call;
    const REQUEST: &[u8] = br#"{"words":"Add CSV export to widget."}"#;
    const REFUSAL: &[u8] =
        b"this work is to be agreed: ask your requester your plan with message, as a question, and wait";
    let mut script = plan_script(false);
    // The repeated goal call is the observed transcript; asking and waiting are the repair oracle.
    let mut turns = script.turns.into_vec();
    turns.insert(0, call(b"start", REQUEST));
    script.turns = turns.into_boxed_slice();
    let mut world = World::agreed_goal(922, script);
    world.run();
    assert!(
        world
            .agent()
            .prompts()
            .iter()
            .flat_map(|prompt| &prompt.messages)
            .flat_map(|message| &message.parts)
            .any(|part| matches!(part,
            Part::ToolOutput { output, is_error: true, .. } if output.as_ref() == REFUSAL))
    );
    assert!(matches!(world.agent().answer(), smith_domain_run::Answer::Parked { spent, .. } if spent.turns == 3));
    world.pending_plan();
    world.hold_goal(skein_lib::Duration::from_secs(121));
    world.pending_plan();
}

fn plan_script(reads: bool) -> skein_fake_llm_domain::api::Script {
    use temper_system_world::composed::call;
    let mut turns = Vec::new();
    if reads {
        turns.push(call(b"read_forge", br#"{"what":"branch","repository":".","branch":"main"}"#));
        turns.push(call(b"read_forge", br#"{"what":"branch","branch":"main"}"#));
        for path in [".", "src", "README.md", "src/main.rs"] {
            turns.push(call(
                b"read_forge",
                format!(r#"{{"what":"file","commit":"0000000000000000000000000000000000000001","path":"{path}","max_bytes":4096}}"#)
                    .as_bytes(),
            ));
        }
        // Keep the question and wait at the stock chat's last two completions.
        for _ in 6..62 {
            turns.push(call(b"read_forge", br#"{"what":"branch","branch":"main"}"#));
        }
    }
    turns
        .push(call(b"message", br#"{"target":1,"form":"question","words":"Add CSV export with a header. Go ahead?"}"#));
    turns.push(call(b"wait", b"{}"));
    skein_fake_llm_domain::api::Script {
        pace: None,
        cue: b"Help the person with their work.".as_slice().into(),
        turns: turns.into_boxed_slice(),
    }
}

fn agreed_goal_walk(seed: u64, reads: bool) {
    use skein_fake_llm_domain::api::Script;
    use temper_system_world::composed::call;
    let mut world = World::agreed_goal(seed, plan_script(reads));
    world.run();
    assert_eq!(world.assignment().task, 2);
    assert_eq!((world.assignment().run.policy.turns, world.assignment().run.policy.reserve_turns), (64, 1));
    assert!(
        matches!(world.agent().answer(), smith_domain_run::Answer::Parked { spent, .. } if spent.turns == if reads { 64 } else { 2 }),
        "{:?}",
        world.agent().answer()
    );
    if reads {
        assert_plan_reads(&world);
    }
    world.pending_plan();
    world.hold_goal(skein_lib::Duration::from_secs(121));
    world.pending_plan();
    world.next_script(Script {
        pace: None,
        cue: b"Run only what your change needs".as_slice().into(),
        turns: Box::new([
            call(b"write", br#"{"path":"export.csv","content":"fruit,count\n"}"#),
            call(b"finish", br#"{"title":"Add CSV export","body":"Add the agreed header."}"#),
        ]),
    });
    world.answer_goal(
        b"Go ahead. The CSV's first line must be the header fruit,count.",
        Script {
            pace: None,
            cue: b"You run one goal.".as_slice().into(),
            turns: Box::new([
                call(b"start", br#"{"words":"Add export.csv containing fruit,count and a newline"}"#),
                call(b"wait", b"{}"),
                call(b"finish", br#"{"report":"The agreed CSV export landed."}"#),
            ]),
        },
    );
    world.finish_goal();
    world.assert_goal_landed();
}

fn assert_plan_reads(world: &World) {
    use smith_domain_session::llm::{Block, Returned};
    let outcomes = world
        .agent()
        .turns()
        .iter()
        .take(6)
        .map(|turn| {
            turn.messages
                .iter()
                .flat_map(|message| &message.content)
                .filter_map(|block| match block {
                    Block::ToolResult { result: Returned::Text { error, .. }, .. } => Some(*error),
                    Block::Opaque { .. }
                    | Block::Refusal { .. }
                    | Block::Text { .. }
                    | Block::ToolCall(_)
                    | Block::ToolResult { .. } => None,
                })
                .next_back()
                .expect("each read has a result")
        })
        .collect::<Vec<_>>();
    assert_eq!(outcomes, [true, false, false, false, false, false]);
}

#[test]
fn an_unfinished_review_is_retried_at_the_same_head() {
    use temper_engine_domain_forge_change::{ReviewEvidence, Status};

    let mut world = World::review_change(923, vec![approve_review(), unfinished_review(), approve_review()]);
    world.until_review_or_terminal(0);
    let floor = world.assignment().task;
    let head = world.review_gate(1);
    assert_eq!(review_started(&mut world), head);
    world.until_review_or_terminal(floor);
    let named = temper_engine_domain_forge::change_way::way_gate_number(0);
    let first = world.assignment().task;
    assert!(first > floor);
    assert_eq!(world.review_gate(named), head);
    world.until_review_or_terminal(first);
    let retry = world.assignment().task;
    assert!(retry > first, "a failed review needs a fresh task");
    assert_eq!(world.review_gate(named), head);
    world.assert_review_ci();
    let row = world.reviewed_change();
    let [approval] = row.verdicts.as_ref() else { panic!("only the floor has a verdict: {:?}", row.verdicts) };
    assert_eq!((approval.number, approval.head, approval.status), (1, head, Status::Passed));
    let [cap] = row.change.capped_reviews.as_ref() else { panic!("one capped review") };
    assert_eq!((cap.number, cap.spent, cap.evidence), (named, 0, ReviewEvidence::None));
    assert_retry_brief(&world, b"without a verdict");
    assert_no_person_escalation(&world);
    assert_review_failed(&world, first);
    assert_unfinished_reads(world.review_agent(first));
    world.until_review_or_terminal(retry);
    let landed = world.reviewed_change();
    assert!(matches!(landed.change.state, temper_engine_domain_forge_change::State::Landed { .. }), "{landed:?}");
    let [floor_approval, named_approval] = landed.verdicts.as_ref() else { panic!("two approvals") };
    assert_eq!((floor_approval.number, floor_approval.head, floor_approval.status), (1, head, Status::Passed));
    assert_eq!((named_approval.number, named_approval.head, named_approval.status), (named, head, Status::Passed));
    assert!(landed.change.review_finished(named, landed.spec_revision, head));
    assert_eq!(landed.change.capped_reviews[0].spent, 1);
    assert_eq!(landed.change.repairs, 0);
}

#[test]
fn a_review_model_failure_is_retried_and_three_failures_hold_the_change() {
    let mut world = World::review_change(924, vec![failed_review_model(); 3]);
    world.until_review_or_terminal(0);
    let first = world.assignment().task;
    let head = review_started(&mut world);
    world.until_review_or_terminal(first);
    let second = world.assignment().task;
    assert!(second > first, "model failure needs a fresh review task");
    assert_eq!(review_started(&mut world), head);
    assert_retry_brief(&world, b"model call failed");
    assert_no_person_escalation(&world);
    assert_review_failed(&world, first);
    let agent = world.review_agent(first);
    assert!(matches!(
        agent.answer(),
        smith_domain_run::Answer::Failed { failure: smith_domain_run::RunFailure::Model(_), .. }
    ));
    assert!(agent.host_submissions().is_empty(), "no transcript of tool calls in the model-failure sighting");
    world.until_review_or_terminal(second);
    let third = world.assignment().task;
    assert!(third > second, "a second model failure still needs a fresh review task");
    assert_eq!(review_started(&mut world), head);
    assert_no_person_escalation(&world);
    assert_review_failed(&world, second);
    world.until_review_or_terminal(third);
    world.run();
    assert_review_failed(&world, third);
    assert_failed_review_hold(&world);
}

fn assert_failed_review_hold(world: &World) {
    let reviews = world
        .store
        .rows
        .values()
        .filter(|row| {
            matches!(row,
        Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)))
            if row.requester == tasks::Party::Task(world.reviewed_change().task) && matches!(row.contract, tasks::Contract::Verdict { .. }))
        })
        .count();
    assert_eq!(reviews, 3, "no fourth review");
    assert!(matches!(
        world.reviewed_change().change.state,
        temper_engine_domain_forge_change::State::Held {
            hold: temper_engine_domain_forge_change::Hold {
                cause: temper_engine_domain_forge_change::Cause::Failed,
                ..
            },
            ..
        }
    ));
    assert_eq!(world.reviewed_change().change.repairs, 0);
    assert!(world.reviewed_change().verdicts.is_empty());
    let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(change)))) =
        world.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(world.reviewed_change().task))))
    else {
        panic!("held change")
    };
    assert!(matches!(change.phase, tasks::Phase::Held { why: tasks::Hold::EffectFailed, .. }));
    assert!(
        matches!(&change.phase, tasks::Phase::Held { source: Some(source), .. }
        if matches!(source.as_ref(), tasks::HoldSource::Account { words, .. }
            if words.windows(b"model call failed".len()).any(|bytes| bytes == b"model call failed"))),
        "the hold names the failed review: {:?}",
        change.phase
    );
    assert!(
        world
            .reviewed_change()
            .gate_remarks
            .iter()
            .any(|remark| remark.words.windows(b"model call failed".len()).any(|bytes| bytes == b"model call failed"))
    );
}

fn unfinished_review() -> skein_fake_llm_domain::api::Script {
    use temper_system_world::composed::call;
    // Only the two abbreviated-hash reads and the missing verdict are recorded
    // in the sighting; the other four reads use the brief's full head.
    let mut turns = vec![
        call(b"read_forge", br#"{"what":"compare","repository":"org/repo","before":"f471720","after":"$HEAD"}"#),
        call(b"read_forge", br#"{"what":"file","repository":"org/repo","commit":"f471720","path":"README.md"}"#),
    ];
    for _ in 0..4 {
        turns.push(call(
            b"read_forge",
            br#"{"what":"file","repository":"org/repo","commit":"$HEAD","path":"README.md"}"#,
        ));
    }
    turns.push(skein_fake_llm_domain::api::Turn {
        lines: Box::default(),
        finish: skein_fake_llm_domain::api::Finish::Stop,
        tokens: 0,
    });
    skein_fake_llm_domain::api::Script {
        pace: None,
        cue: b"Way gate `review` reviews separately".as_slice().into(),
        turns: turns.into_boxed_slice(),
    }
}

fn approve_review() -> skein_fake_llm_domain::api::Script {
    use temper_system_world::composed::call;
    skein_fake_llm_domain::api::Script {
        pace: None,
        cue: b"Review the change".as_slice().into(),
        turns: Box::new([call(b"finish", br#"{"verdict":"1","body":"The CSV header is correct."}"#)]),
    }
}

fn failed_review_model() -> skein_fake_llm_domain::api::Script {
    use skein_fake_llm_domain::api::{Error, Finish, Line, Report, Script, Turn};
    Script {
        pace: None,
        cue: b"Review the change".as_slice().into(),
        turns: Box::new([Turn {
            lines: Box::new([Line::Fail {
                error: Error::InvalidRequest,
                report: Report::none(),
                credentials: Box::default(),
            }]),
            finish: Finish::Stop,
            tokens: 0,
        }]),
    }
}

fn review_started(world: &mut World) -> [u8; 32] {
    world.assert_review_ci();
    let row = world.reviewed_change();
    let head = row.change.last_head.expect("review head");
    assert!(row.verdicts.is_empty());
    assert_eq!(row.change.repairs, 0);
    head
}

fn assert_retry_brief(world: &World, reason: &[u8]) {
    assert!(
        world.assignment().sections.iter().any(|section| matches!(&section.body,
        temper_engine_domain::BriefBody::Text(text) if text.windows(reason.len()).any(|bytes| bytes == reason))),
        "retry brief must name {}",
        String::from_utf8_lossy(reason)
    );
}

fn assert_no_person_escalation(world: &World) {
    assert!(world.store.rows.values().all(|row| !matches!(row,
        Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))
            if matches!(row.phase, tasks::Phase::Held { .. })
                || !matches!(row.escalation, tasks::Escalation::Unheld { revision: 0 }))));
}

fn assert_review_failed(world: &World, task: u64) {
    let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)))) =
        world.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(task))))
    else {
        panic!("review task {task} must end failed");
    };
    assert!(matches!(row.phase, tasks::Phase::Ended(tasks::Ending::Failed { .. })));
}

fn assert_unfinished_reads(agent: &smith_agent_world::World<temper_system_world::composed::provider::Provider>) {
    use smith_domain_session::llm::{Block, Returned};
    assert!(matches!(
        agent.answer(),
        smith_domain_run::Answer::Failed {
            failure: smith_domain_run::RunFailure::Policy(smith_domain_run::Policy::Unfinished { rejected: 0, .. }),
            ..
        }
    ));
    let reminder = b"Submit the verdict by calling `finish` with form `verdict`. Choose a label from `1`, `2`";
    assert!(agent.prompts().iter().any(|prompt| prompt.messages.iter().any(|message| message.parts.iter().any(|part| {
        matches!(part, skein_fake_llm_domain::api::Part::Text { text } if text.windows(reminder.len()).any(|bytes| bytes == reminder))
    }))));
    let refused = agent
        .turns()
        .iter()
        .take(6)
        .map(|turn| {
            turn.messages
                .iter()
                .flat_map(|message| &message.content)
                .find_map(|block| match block {
                    Block::ToolResult { result: Returned::Text { error, .. }, .. } => Some(*error),
                    Block::Opaque { .. }
                    | Block::Refusal { .. }
                    | Block::Text { .. }
                    | Block::ToolCall(_)
                    | Block::ToolResult { .. } => None,
                })
                .expect("each read is answered")
        })
        .collect::<Vec<_>>();
    assert_eq!(refused, [true, true, false, false, false, false]);
}

#[test]
fn a_long_chat_recovers_from_unusable_resume_history() {
    World::recover_long_chat(0);
    // Modes 1 and 2 share one history; mode 2 recovers from a copy of the world.
    World::recover_long_chat_pair();
}

#[test]
fn forge_reads_fit_the_receiving_agents_reply_bound() {
    use temper_system_world::composed::call;
    let mut content = vec![b'x'; 19_336];
    content[..6].copy_from_slice(b"Intro\n");
    content[9000..9019].copy_from_slice(b"## Family numbers\n\n");
    // Tabs require escaping, so fitting must count more than the raw prefix.
    content[100..104].copy_from_slice(b"\t\t\t\t");
    let mut turns = vec![
        call(b"read_forge", br#"{"what":"compare","before":"$BEFORE","after":"$HEAD"}"#),
        call(b"read_issues", br#"{"what":"pull_files","number":1,"commit":"$HEAD"}"#),
    ];
    for maximum in [None, Some(16000), Some(12000), Some(8000)] {
        let bound = maximum.map_or_else(String::new, |value| format!(",\"max_bytes\":{value}"));
        turns.push(call(
            b"read_forge",
            format!(r#"{{"what":"file","commit":"$HEAD","path":"docs/design/formats.md"{bound}}}"#).as_bytes(),
        ));
    }
    turns.extend(report_script(false).turns);
    let script = skein_fake_llm_domain::api::Script {
        pace: None,
        cue: b"@system".as_slice().into(),
        turns: turns.into_boxed_slice(),
    };
    for refused in [false, true] {
        let mut world = World::forge_reads(956, script.clone(), &content, refused);
        world.run();
        assert_forge_read_feedback(&world, refused);
    }
}

fn assert_forge_read_feedback(world: &World, refused: bool) {
    use skein_fake_llm_domain::api::Part;
    let outputs: Vec<_> = world
        .agent()
        .prompts()
        .last()
        .expect("next model turn")
        .messages
        .iter()
        .flat_map(|message| &message.parts)
        .filter_map(|part| match part {
            Part::ToolOutput { output, is_error, .. } => Some((String::from_utf8_lossy(output), *is_error)),
            _ => None,
        })
        .collect();
    assert_eq!(outputs.len(), 6);
    assert_eq!(world.observed.replays, 6, "every read replays its settled body");
    for (output, _) in &outputs {
        assert!(!output.contains("answer-not-shown"), "forge feedback was destroyed: {output}");
        assert!(output.len() <= 8192);
    }
    assert!(!outputs[0].1, "names-only compare fits without the file's contents");
    assert!(outputs[0].0.contains("Changed files: 1\ndocs/design/formats.md\n"));
    if refused {
        let (pull_files, pull_files_error) = &outputs[1];
        assert!(pull_files_error);
        assert!(pull_files.contains("Forge read failed: too large: past an unnamed bound."));
        for (output, error) in &outputs {
            if *error {
                assert!(output.contains("read_forge what=file") && output.contains("max_bytes"));
            }
        }
        return;
    }
    assert!(outputs[1].0.contains("[omitted]"));
    assert_eq!(outputs[2].0.len(), 8192, "metadata and escaping share the exact receiving bound");
    assert!(outputs[2].0.contains("\\x09"));
    for (index, (output, error)) in outputs[2..].iter().enumerate() {
        assert!(!error);
        assert!(output.contains("Intro"));
        assert!(output.contains("[file truncated]"));
        if index < 3 {
            assert!(output.contains("8192"), "effective bound: {output}");
            assert!(output.contains("agents setting declared.tool_payload"));
        }
        assert!(!output.contains("Family numbers"));
    }
}

#[test]
fn a_chat_commits_its_reply_after_hearing_the_landed_result() {
    temper_system_world::composed::assert_committed_landing_reply();
}

#[test]
fn advancing_a_frozen_world_visits_its_deadlines_and_not_every_millisecond() {
    use skein_lib::Duration;

    let mut world = World::open_chat(917, text_script(b"Hello there."));
    world.run();
    let idle = world.assignment().run.policy.waiting;
    let before = world.iterations();
    world.advance(idle.saturating_add(Duration::from_secs(1)));
    let visited = world.iterations() - before;
    assert!(visited < 100, "an idle world at rest is driven at its deadlines: {visited} iterations");
    assert_eq!(world.observed.assignments, 1, "idle time starts no new attempt");
}
