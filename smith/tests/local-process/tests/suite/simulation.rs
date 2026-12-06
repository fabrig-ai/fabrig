use skein_fake_llm_domain::api;
use skein_io::kernel;
use smith_events::{AnswerClass, Event};
use smith_local_process_world::fixture::contains;

#[test]
fn an_interrupt_mid_turn_and_a_second_drop_the_run() {
    for placement in smith_local_process_world::fixture::PLACEMENTS {
        let files = Files::new();
        let mut world = World::dropped(12, &files, placement);
        world.settle();
        assert_eq!(world.exit(), Some(kernel::Exit::Code(130)));
        let errors = String::from_utf8_lossy(world.errors());
        assert!(errors.ends_with("smith: interrupted: the run was dropped before it answered\n"));
    }
}

#[test]
fn a_dropped_inline_run_completes_as_cancelled_and_dropped() {
    let files = Files::new();
    let mut world = World::dropped(12, &files, Placement::InProcess);
    world.scenario.launch.traced = true;
    world.settle();
    let records = world.records();
    let completed = super::run_completed(&records);
    assert_eq!(completed.len(), 1);
    assert_eq!(completed[0].status, smith_events::Status::Failed);
    let failure = completed[0].failure.as_ref().expect("dropped run");
    assert_eq!(failure.class, AnswerClass::Cancelled);
    assert_eq!(failure.dropped, Some(true));
    assert!(!completed[0].wind_down);
    assert!(completed[0].result.is_none());
    assert_eq!(completed[0].turns, 0);
    assert_eq!(completed[0].spent, 0);
}
use smith_local_process_world::{
    Files, Placement, World,
    referee::{CheckoutRead, Ending},
};

#[test]
fn a_store_failure_completes_as_host_store_with_its_turn() {
    let files = Files::new();
    let mut first = World::new(6, &files, Placement::InProcess, b"First answer");
    first.settle();
    let mut world = World::failed_store_before_answer(7, &files, Placement::InProcess);
    world.scenario.launch.traced = true;
    world.settle();
    let records = world.records();
    let completed = super::run_completed(&records);
    assert_eq!(completed.len(), 1);
    let failure = completed[0].failure.as_ref().expect("host failure");
    assert_eq!(failure.class, AnswerClass::Host);
    assert_eq!(failure.reason.as_deref(), Some(b"store".as_slice()));
    assert_eq!(failure.turn, Some(2));
    assert_eq!(completed[0].status, smith_events::Status::Failed);
    assert!(completed[0].result.is_none());
    assert_eq!(completed[0].turns, 1);
    assert_eq!(completed[0].read, Some(2));
    assert!(!completed[0].wind_down);
}

#[test]
fn a_cancelled_answer_completes_with_dropped_false() {
    let files = Files::new();
    let mut world = World::interrupted(4, &files, Placement::InProcess);
    world.scenario.launch.traced = true;
    world.settle();
    let records = world.records();
    let completed = super::run_completed(&records);
    assert_eq!(completed.len(), 1);
    let failure = completed[0].failure.as_ref().expect("cancelled answer");
    assert_eq!(failure.class, AnswerClass::Cancelled);
    assert_eq!(failure.dropped, Some(false));
}

#[test]
fn a_chat_resumes_from_its_files_across_runs_of_the_binary() {
    let files = Files::new();
    let mut first = first_report(&files, Placement::Spawned);
    assert_eq!(first.exit(), Some(kernel::Exit::Code(0)));
    assert_eq!(first.turns(), 1);
    let first_messages = first.queries()[0].messages.len();
    drop(first);
    let mut second = World::new(2, &files, Placement::Spawned, b"Second answer");
    second.settle();
    assert_eq!(second.exit(), Some(kernel::Exit::Code(0)));
    assert_eq!(second.turns(), 2);
    assert!(second.queries()[0].messages.len() > first_messages, "saved conversation reached the provider");
    previous_finish_position(&second.queries()[0]);
}

fn first_report(files: &Files, placement: Placement) -> World {
    let mut world = World::new(1, files, placement, b"First answer");
    world.settle();
    world
}

fn previous_finish_position(query: &api::Query) -> usize {
    query
        .messages
        .iter()
        .flat_map(|message| message.parts.iter())
        .position(|part| {
            matches!(part, api::Part::ToolCall { name, arguments, .. }
                if name.as_ref() == b"finish" && contains(arguments, b"First answer"))
        })
        .expect("the provider saw the previous finish result")
}

#[test]
fn a_report_chat_resumes_as_a_delivered_change() {
    for placement in smith_local_process_world::fixture::PLACEMENTS {
        let files = Files::new();
        let first = first_report(&files, placement);
        assert_eq!(first.exit(), Some(kernel::Exit::Code(0)));
        drop(first);
        let mut second = World::changed(2, &files, placement);
        let before = second.head().expect("initial head");
        second.settle();
        assert_delivered_change(&second, before);
        previous_finish_position(&second.queries()[0]);
    }
}

#[test]
fn a_resumed_chat_replays_its_reasoning_verbatim() {
    let reasoning = br#"{"type":"reasoning","id":"rs_live_twin","encrypted_content":"opaque-twin","summary":[]}"#;
    for placement in smith_local_process_world::fixture::PLACEMENTS {
        let files = Files::new();
        let mut first = World::reasoning(1, &files, placement, b"First answer", reasoning);
        first.settle();
        assert_eq!(first.exit(), Some(kernel::Exit::Code(0)));
        drop(first);
        let mut second = World::new(2, &files, placement, b"Second answer");
        second.settle();
        assert_eq!(second.exit(), Some(kernel::Exit::Code(0)));
        let queries = second.queries();
        let query = &queries[0];
        let opaque: Vec<_> = query
            .messages
            .iter()
            .flat_map(|message| message.parts.iter())
            .enumerate()
            .filter_map(
                |(index, part)| {
                    if let api::Part::Opaque { bytes } = part { Some((index, bytes.as_ref())) } else { None }
                },
            )
            .collect();
        assert_eq!(opaque.len(), 1, "the one reasoning item survived resume");
        assert_eq!(opaque[0].1, reasoning, "the provider's reasoning bytes stayed unchanged");
        assert!(opaque[0].0 < previous_finish_position(query), "reasoning precedes the saved finish call");
    }
}

#[test]
fn a_chat_runs_the_same_with_its_agent_in_process() {
    let first_files = Files::new();
    let second_files = Files::new();
    let mut spawned = World::new(3, &first_files, Placement::Spawned, b"First answer");
    let mut colocated = World::new(3, &second_files, Placement::InProcess, b"First answer");
    spawned.settle();
    colocated.settle();
    assert_eq!(spawned.exit(), colocated.exit());
    assert_eq!(spawned.shown(), colocated.shown());
    let mut spawned_queries = spawned.queries().to_vec();
    let mut colocated_queries = colocated.queries().to_vec();
    // Until the local host supplies its durable chat identity (08.4), each
    // child kind mints from its own RNG path. Each activation still
    // has one scope; every other native provider field must remain equal.
    for queries in [&mut spawned_queries, &mut colocated_queries] {
        let key = match &queries.first().expect("native request").caching {
            skein_fake_llm_domain::api::Caching::Scope(key) => *key,
            skein_fake_llm_domain::api::Caching::Unscoped | skein_fake_llm_domain::api::Caching::Marks(_) => {
                panic!("public Responses run affinity is rendered")
            }
        };
        for query in queries {
            assert_eq!(query.caching, skein_fake_llm_domain::api::Caching::Scope(key));
            query.caching = skein_fake_llm_domain::api::Caching::Scope([0; 16]);
        }
    }
    assert_eq!(spawned_queries, colocated_queries);
    assert_eq!(spawned.turns(), colocated.turns());
}

#[test]
fn an_interrupt_in_the_middle_of_a_turn_cancels_the_run() {
    for placement in smith_local_process_world::fixture::PLACEMENTS {
        let files = Files::new();
        let mut world = World::interrupted(4, &files, placement);
        world.settle();
        assert!(contains(world.shown(), b"interrupted: the run was cancelled"));
        assert_eq!(world.exit(), Some(kernel::Exit::Code(0)));
        assert_eq!(world.queries().len(), 1);
    }
}

#[test]
fn a_store_failure_stops_the_chat_and_tells_the_person() {
    for placement in smith_local_process_world::fixture::PLACEMENTS {
        let files = Files::new();
        let mut first = World::new(6, &files, placement, b"First answer");
        first.settle();
        assert_eq!(first.exit(), Some(kernel::Exit::Code(0)));
        assert_eq!(first.turns(), 1);
        let kept = files.path().join("chat/0000000001.turn");
        let original = std::fs::read(&kept).expect("first durable turn");
        let mut failed = World::failed_store(7, &files, placement);
        failed.settle();
        assert_eq!(failed.exit(), Some(kernel::Exit::Code(1)));
        let shown = String::from_utf8_lossy(failed.shown());
        assert!(shown.contains("run failed: chat main: turn 2 could not be kept: write failed"), "{shown}");
        assert!(!failed.queries().is_empty());
        let fault = failed.scenario.launch.state_directory.join("0000000002.turn");
        assert!(std::fs::metadata(&fault).expect("failed turn target").is_dir());
        std::fs::remove_dir(fault).expect("remove only the test's rename fault");
        assert_eq!(failed.turns(), 1, "failed turn was never made durable");
        let mut resumed = World::new(8, &files, placement, b"Second answer");
        resumed.settle();
        assert_eq!(resumed.exit(), Some(kernel::Exit::Code(0)));
        assert_eq!(resumed.turns(), 2, "resume starts from the last durable transcript");
        assert_eq!(std::fs::read(kept).expect("kept turn after recovery"), original);
    }
}

#[test]
fn a_change_is_committed_in_place_with_its_fields_as_the_message() {
    for placement in smith_local_process_world::fixture::PLACEMENTS {
        let files = Files::new();
        let mut world = World::changed(5, &files, placement);
        let before = world.head().expect("initial head");
        world.settle();
        assert_delivered_change(&world, before);
    }
}

fn assert_delivered_change(world: &World, before: Vec<u8>) {
    world.assert_ended(Ending::Change { before });
    assert_eq!(world.exit(), Some(kernel::Exit::Code(0)));
    let message = std::str::from_utf8(world.commit_message()).expect("commit UTF-8");
    assert!(message.starts_with("Updated result\n\nCreated the result file"), "{message}");
    assert!(message.contains("Smith-Delivery:"), "{message}");
    assert_eq!(world.commit_files().get(b"result.txt".as_slice()).expect("committed file"), b"new\n");
    assert!(!world.git_commands().iter().any(|args| args[0].as_ref() == b"push"));
}

#[test]
fn a_follow_up_sent_as_the_run_finishes_is_read_once_in_both_placements() {
    use skein_lib::Token;
    use smith_local_domain::Fact;
    for placement in smith_local_process_world::fixture::PLACEMENTS {
        let files = Files::new();
        let mut world = World::finishing(19, &files, placement);
        world.settle();
        world.assert_ended(Ending::Report(b"Second answer".to_vec()));
        let reads = world
            .facts()
            .iter()
            .filter(|fact| matches!(fact, Fact::Answered { read: Some(name), .. } if *name == Token::new(2)))
            .count();
        assert_eq!(reads, 1, "the follow-up ends read once");
        assert_eq!(world.exit(), Some(kernel::Exit::Code(0)));
    }
}

#[test]
fn a_follow_up_typed_as_the_run_finishes_is_read_next() {
    let files = Files::new();
    let mut world = World::finishing(49, &files, Placement::InProcess);
    world.interactive();
    world.settle();
    world.assert_ended(Ending::Report(b"Second answer".to_vec()));
    assert_eq!(world.exit(), Some(kernel::Exit::Code(0)));
    assert_eq!(
        world
            .facts()
            .iter()
            .filter(|fact| matches!(fact,
        smith_local_domain::Fact::Answered { read: Some(name), .. } if name.raw() == 2))
            .count(),
        1
    );
}

#[test]
fn lines_then_end_of_input_answer_then_exit_0() {
    use smith_local_process_world::terminal::Action;
    let files = Files::new();
    let mut world = World::finishing(51, &files, Placement::InProcess);
    world.interactive();
    world.scenario.ending = Ending::Report(b"Third answer".to_vec());
    world.scenario.commands = vec![
        Action::Send(b"hello\n".as_slice().into()),
        Action::Wait(b"Finishing now".as_slice().into()),
        Action::Send(b"follow-up\nlast line\n".as_slice().into()),
        Action::Eof,
    ];
    world.settle();
    world.assert_ended(Ending::Report(b"Third answer".to_vec()));
    assert_eq!(world.exit(), Some(kernel::Exit::Code(0)));
    assert_eq!(world.facts().iter().filter(|fact| matches!(fact, smith_local_domain::Fact::Started { .. })).count(), 2);
    assert_eq!(world.queries().len(), 3);
}

#[test]
fn an_interrupt_with_a_line_unread_shows_it_not_delivered() {
    use smith_local_process_world::terminal::Action;
    let files = Files::new();
    let mut world = World::interrupted(53, &files, Placement::InProcess);
    world.interactive();
    world.scenario.commands = vec![
        Action::Send(b"hello\nfollow-up\n".as_slice().into()),
        Action::Wait(b"interrupted: the run was cancelled".as_slice().into()),
        Action::Eof,
    ];
    world.settle();
    world.assert_ended(Ending::Cancelled);
    assert!(contains(world.shown(), b"Line 2 not delivered"));
    assert_eq!(world.facts().iter().filter(|fact| matches!(fact, smith_local_domain::Fact::Started { .. })).count(), 1);
}

#[test]
fn slash_new_starts_a_chat_and_slash_resume_reopens_it() {
    use smith_local_process_world::terminal::Action;
    let files = Files::new();
    let mut world = World::new(55, &files, Placement::InProcess, b"Second answer");
    world.interactive();
    world.scenario.commands = vec![
        Action::Send(b"main hello\n".as_slice().into()),
        Action::Wait(b"First answer".as_slice().into()),
        Action::Send(b"/new\nnew hello\n".as_slice().into()),
        Action::Wait(b"Waiting for a message".as_slice().into()),
        Action::Send(b"/resume main\nhello\n".as_slice().into()),
        Action::Wait(b"Second answer".as_slice().into()),
        Action::Eof,
    ];
    world.settle();
    world.assert_ended(Ending::Report(b"Second answer".to_vec()));
    assert_eq!(world.exit(), Some(kernel::Exit::Code(0)));
    assert!(!world.chat_files(b"56").is_empty());
    assert!(!world.chat_files(b"main").is_empty());
    let queries = world.queries();
    assert_eq!(queries.len(), 3);
    let calls: Vec<_> = queries[2]
        .messages
        .iter()
        .flat_map(|message| message.parts.iter())
        .filter_map(|part| {
            if let skein_fake_llm_domain::api::Part::ToolCall { name, arguments, .. } = part {
                (name.as_ref() == b"finish").then_some(arguments.as_ref())
            } else {
                None
            }
        })
        .collect();
    assert!(calls.iter().any(|call| contains(call, b"First answer")));
    assert!(!calls.iter().any(|call| contains(call, b"Second answer")));
    assert!(queries[2].messages.iter().flat_map(|message| message.parts.iter()).any(|part| {
        matches!(part, skein_fake_llm_domain::api::Part::Text { text } if contains(text, b"main hello"))
    }));
    assert!(!queries[2].messages.iter().flat_map(|message| message.parts.iter()).any(|part| {
        matches!(part, skein_fake_llm_domain::api::Part::Text { text } if contains(text, b"new hello"))
    }));
    assert!(
        !queries
            .iter()
            .flat_map(|query| query.messages.iter())
            .flat_map(|message| message.parts.iter())
            .any(|part| matches!(part, skein_fake_llm_domain::api::Part::Text { text }
            if text.starts_with(b"/new") || text.starts_with(b"/resume")))
    );
}

#[test]
fn an_interrupt_with_a_line_unread_starts_nothing_in_both_placements() {
    use smith_local_domain::Fact;
    use smith_local_process_world::terminal::Action;
    for placement in smith_local_process_world::fixture::PLACEMENTS {
        let files = Files::new();
        let mut world = World::interrupted(21, &files, placement);
        world.scenario.commands = vec![
            Action::Send(b"hello\nfollow-up\n".as_slice().into()),
            Action::Wait(b"interrupted: the run was cancelled".as_slice().into()),
            Action::Eof,
        ];
        world.settle();
        world.assert_ended(Ending::Cancelled);
        assert_eq!(world.facts().iter().filter(|fact| matches!(fact, Fact::Started { .. })).count(), 1);
    }
}

#[test]
fn no_waiting_notice_shows_while_a_line_is_unread_in_both_placements() {
    for placement in smith_local_process_world::fixture::PLACEMENTS {
        let files = Files::new();
        let mut world = World::waiting(23, &files, placement);
        world.settle();
        world.assert_ended(Ending::Report(b"Read follow-up".to_vec()));
        let read = skein_lib::bytes::find(world.shown(), b"Read follow-up").expect("follow-up read");
        assert!(!contains(&world.shown()[..read], b"Waiting for a message"));
        assert!(world.facts().iter().any(|fact| {
            matches!(fact, smith_local_domain::Fact::Answered { read: Some(name), .. } if name.raw() == 2)
        }));
    }
}

fn assert_crossing_wait_records(records: &[smith_events::Record]) {
    let position = |predicate: fn(&Event) -> bool| records.iter().position(|record| predicate(&record.event)).unwrap();
    let wait = position(|event| matches!(event, Event::ToolStarted(tool) if tool.tool.as_ref() == b"wait"));
    let received = position(|event| matches!(event, Event::MessageReceived(message) if message.name == 2));
    let read = position(|event| matches!(event, Event::MessageRead(message) if message.name == 1));
    let resumed = position(|event| matches!(event, Event::ResponseStarted(response) if response.response == 2));
    assert!(wait < received && received < read && read < resumed);
    assert!(records.iter().any(|record| matches!(&record.event,
        Event::MessageRead(message) if message.name == 2)));
}

#[test]
fn a_turn_saved_while_a_line_crosses_a_wait_releases_the_next_response() {
    use smith_local_process_world::terminal::Action;
    for placement in smith_local_process_world::fixture::PLACEMENTS {
        let files = Files::new();
        let mut world = World::waiting(37, &files, placement);
        world.scenario.launch.traced = true;
        world.scenario.ending = Ending::Report(b"Answer after crossing".to_vec());
        world.scenario.scripts = Some(smith_local_process_world::world::crossing_scripts(b"Answer after crossing"));
        world.scenario.line_on_wait = Some(b"follow-up\n".as_slice().into());
        world.scenario.commands = vec![
            Action::Send(b"hello\n".as_slice().into()),
            Action::Wait(b"Answer after crossing".as_slice().into()),
            Action::Eof,
        ];
        world.settle();
        world.assert_ended(Ending::Report(b"Answer after crossing".to_vec()));
        assert_eq!(world.queries().len(), 2);
        assert_eq!(world.exit(), Some(kernel::Exit::Code(0)));
        assert_eq!(world.turns(), 2);
        let records = match placement {
            Placement::Spawned => world.agent_records(),
            Placement::InProcess => world.records(),
        };
        assert_crossing_wait_records(&records);
    }
}

fn assert_start_message_records(records: &[smith_events::Record]) {
    let received: Vec<_> = records
        .iter()
        .filter_map(|record| match &record.event {
            Event::MessageReceived(message) => Some(message.name),
            _ => None,
        })
        .collect();
    assert_eq!(received, [1, 2]);
    assert_eq!(
        records
            .iter()
            .filter(|record| matches!(&record.event, Event::MessageRead(message) if message.name == 2))
            .count(),
        1
    );
}

#[test]
fn a_line_typed_while_the_run_starts_reaches_it_as_a_message() {
    use smith_local_process_world::terminal::Action;
    for placement in smith_local_process_world::fixture::PLACEMENTS {
        let files = Files::new();
        let mut world = World::waiting(37, &files, placement);
        world.scenario.launch.traced = true;
        world.scenario.ending = Ending::Report(b"Answer after startup".to_vec());
        world.scenario.scripts = Some(smith_local_process_world::world::crossing_scripts(b"Answer after startup"));
        world.scenario.commands = vec![
            Action::Send(b"hello\nfollow-up\n".as_slice().into()),
            Action::Wait(b"Answer after startup".as_slice().into()),
            Action::Eof,
        ];
        world.settle();
        world.assert_ended(Ending::Report(b"Answer after startup".to_vec()));
        assert_eq!(world.exit(), Some(kernel::Exit::Code(0)));
        let records = match placement {
            Placement::Spawned => world.agent_records(),
            Placement::InProcess => world.records(),
        };
        assert_start_message_records(&records);
        assert_eq!(
            world.facts().iter().filter(|fact| matches!(fact, smith_local_domain::Fact::Started { .. })).count(),
            1
        );
    }
}

#[test]
fn an_accepted_answer_after_several_tools_reaches_the_host_before_teardown() {
    let files = Files::new();
    let mut world = World::reading(137, &files, Placement::Spawned);
    world.settle();
    assert_eq!(world.exit(), Some(kernel::Exit::Code(0)));
    assert_eq!(world.queries().len(), 4);
    assert!(!contains(world.shown(), b"Agent process failed"));
    let records = world.agent_records();
    assert!(records.iter().any(
        |record| matches!(&record.event, Event::RunCompleted(end) if end.status == smith_events::Status::Accepted)
    ));
    assert!(
        matches!(&records.last().expect("agent terminal").event, Event::SessionEnded(end) if end.answered && end.exit == 0)
    );
}

#[test]
fn a_chat_writes_session_ended_after_its_last_word() {
    for placement in smith_local_process_world::fixture::PLACEMENTS {
        let files = Files::new();
        let mut world = World::traced(37, &files, placement, b"First answer");
        world.settle();
        assert_eq!(world.exit(), Some(kernel::Exit::Code(0)));
        let records = world.records();
        let answer = records.iter().position(|record| matches!(record.event, Event::RunCompleted(_))).expect("answer");
        assert!(answer < records.len() - 1);
        assert!(matches!(&records.last().expect("terminal").event,
            Event::SessionEnded(end) if end.answered && end.exit == 0 && !end.aborted));
        assert_eq!(records.iter().filter(|record| matches!(record.event, Event::SessionEnded(_))).count(), 1);
    }
}

#[test]
fn a_termination_signal_while_closing_aborts_and_says_so() {
    for placement in smith_local_process_world::fixture::PLACEMENTS {
        let files = Files::new();
        let mut world = World::traced(37, &files, placement, b"First answer");
        world.scenario.terminate_on_output_end = true;
        world.settle();
        assert_eq!(world.exit(), Some(kernel::Exit::Code(0)));
        let records = world.records();
        let notice = records
            .iter()
            .position(|record| {
                matches!(&record.event,
            Event::Notice(notice) if notice.kind == smith_events::NoticeKind::TeardownAborted)
            })
            .expect("abort notice");
        assert!(notice < records.len() - 1);
        assert!(matches!(&records.last().expect("terminal").event,
            Event::SessionEnded(end) if end.answered && end.exit == 0 && end.aborted));
        assert_eq!(records.iter().filter(|record| matches!(record.event, Event::SessionEnded(_))).count(), 1);
        assert!(records.last().expect("terminal").t_ms - records[notice].t_ms < 5_000);
    }
}

#[test]
fn a_forced_exit_after_an_accepted_answer_is_shown_as_a_warning() {
    for placement in [Placement::InProcess, Placement::Spawned] {
        let files = Files::new();
        let mut world = World::new(51, &files, placement, b"First answer");
        world.scenario.linger_agent = placement == Placement::Spawned;
        world.scenario.launch.headless = true;
        world.scenario.commands = vec![
            smith_local_process_world::terminal::Action::Wait(b"First answer".as_slice().into()),
            smith_local_process_world::terminal::Action::Eof,
        ];
        world.settle();
        assert_eq!(world.exit(), Some(kernel::Exit::Code(0)));
        assert!(contains(world.shown(), b"First answer"));
        assert_eq!(
            contains(world.errors(), b"warning: agent forced to exit after answering"),
            placement == Placement::Spawned
        );
    }
}

#[test]
fn a_forced_exit_after_a_failed_answer_keeps_its_code_and_last_line() {
    for placement in [Placement::InProcess, Placement::Spawned] {
        let files = Files::new();
        let mut world = World::reading(52, &files, placement);
        world.scenario.launch.headless = true;
        world.scenario.launch.budget_failure = true;
        world.scenario.linger_agent = placement == Placement::Spawned;
        world.scenario.commands = vec![
            smith_local_process_world::terminal::Action::Wait(b"run failed: out of turns".as_slice().into()),
            smith_local_process_world::terminal::Action::Eof,
        ];
        world.scenario.ending = smith_local_process_world::referee::Ending::Budget;
        world.settle();
        assert_eq!(world.exit(), Some(kernel::Exit::Code(4)));
        let errors = String::from_utf8_lossy(world.errors());
        let last = match placement {
            Placement::InProcess => "smith: run failed: out of turns: used 3 of 3\n",
            Placement::Spawned => "smith: run failed: out of turns: used 3 of 3: iled: out of turns: used 3 of 3\n",
        };
        assert!(errors.ends_with(last));
        assert_eq!(errors.contains("warning: agent forced to exit after answering"), placement == Placement::Spawned);
    }
}

#[test]
fn slash_model_applies_from_the_next_activation() {
    use smith_local_process_world::terminal::Action;
    let files = Files::new();
    let mut world = World::finishing(57, &files, Placement::InProcess);
    world.interactive();
    world.scenario.launch.choices = true;
    world.scenario.ending = Ending::Report(b"First answer".to_vec());
    world.scenario.commands = vec![
        Action::Send(b"hello\n".as_slice().into()),
        Action::Wait(b"Finishing now".as_slice().into()),
        Action::Send(b"/model main/alternate\nnext\n".as_slice().into()),
        Action::Eof,
    ];
    world.settle();
    world.assert_ended(Ending::Report(b"First answer".to_vec()));
    let queries = world.queries();
    let [first, resumed] = queries.as_slice() else { panic!("expected two queries with no summary in between") };
    assert_eq!(first.model.as_ref(), b"fake");
    assert_eq!(resumed.model.as_ref(), b"alternate");
    assert!(resumed.messages.starts_with(&first.messages), "the alternate model sees the original prompt");
    previous_finish_position(resumed);
    let appended = &resumed.messages[first.messages.len()..];
    assert!(
        appended.iter().filter(|message| message.role == api::Role::User).any(|message| {
            message.parts.iter().any(|part| matches!(part, api::Part::Text { text } if contains(text, b"next")))
        }),
        "the follow-up reaches the alternate model: {appended:?}"
    );
    assert_eq!(world.exit(), Some(kernel::Exit::Code(0)));
}

#[test]
fn slash_model_on_another_endpoint_is_refused_and_the_chat_kept() {
    use smith_local_process_world::terminal::Action;
    let files = Files::new();
    let mut world = World::new(59, &files, Placement::InProcess, b"Second answer");
    world.interactive();
    world.scenario.launch.choices = true;
    world.scenario.commands = vec![
        Action::Send(b"hello\n".as_slice().into()),
        Action::Wait(b"First answer".as_slice().into()),
        Action::Send(b"/model elsewhere/model\nnext\n".as_slice().into()),
        Action::Wait(b"Second answer".as_slice().into()),
        Action::Eof,
    ];
    world.settle();
    world.assert_ended(Ending::Report(b"Second answer".to_vec()));
    assert!(contains(world.shown(), b"smith --chat main -m elsewhere/model"));
    assert_eq!(world.queries().len(), 2);
    assert!(!world.chat_files(b"main").is_empty());
}

#[test]
fn slash_effort_outside_the_models_efforts_is_refused_naming_them() {
    use smith_local_process_world::terminal::Action;
    let files = Files::new();
    let mut world = World::new(61, &files, Placement::InProcess, b"First answer");
    world.interactive();
    world.scenario.launch.choices = true;
    world.scenario.commands = vec![
        Action::Send(b"/effort mystery\n".as_slice().into()),
        Action::Wait(b"Effort mystery is not declared; accepted: low, high".as_slice().into()),
        Action::Send(b"hello\n".as_slice().into()),
        Action::Eof,
    ];
    world.settle();
    world.assert_ended(Ending::Report(b"First answer".to_vec()));
    assert_eq!(world.queries().len(), 1);
    assert_eq!(world.exit(), Some(kernel::Exit::Code(0)));
}

#[test]
fn slash_model_drops_an_effort_the_new_model_does_not_declare() {
    use smith_local_process_world::terminal::Action;
    let files = Files::new();
    let mut world = World::new(63, &files, Placement::InProcess, b"First answer");
    world.interactive();
    world.scenario.launch.choices = true;
    world.scenario.commands = vec![
        Action::Send(b"/effort high\n/model main/alternate\n".as_slice().into()),
        Action::Wait(b"Effort high dropped for the provider default; accepted: low".as_slice().into()),
        Action::Send(b"hello\n".as_slice().into()),
        Action::Eof,
    ];
    world.settle();
    world.assert_ended(Ending::Report(b"First answer".to_vec()));
    assert_eq!(world.queries().len(), 1);
    assert_eq!(world.queries()[0].model.as_ref(), b"alternate");
    assert_eq!(world.exit(), Some(kernel::Exit::Code(0)));
}

#[test]
fn an_exec_chat_crosses_from_direct_to_a_program_and_back() {
    use smith_fake_claude::{Step, Story, Turn, observations};

    let files = Files::new();
    let mut first = World::traced(1, &files, Placement::InProcess, b"First answer");
    first.exec(b"Begin the chat", b"First answer");
    first.settle();
    super::events::assert_run_started(&super::events::assert_exec_accepted(&mut first), false);

    let mut middle = World::traced(2, &files, Placement::Spawned, b"Program answer");
    middle.exec(b"Continue the chat", b"Program answer");
    middle.on_program(Story {
        summary: "portable summary".into(),
        turns: vec![Turn::new(vec![Step::Outcome {
            input: serde_json::json!({"outcome":{"form":"report","text":"Program answer","fields":{}}}),
        }])],
        ..Story::default()
    });
    middle.settle();
    let product = super::events::assert_exec_accepted(&mut middle);
    let agent = middle.agent_records();
    super::events::assert_run_started(&agent, true);
    assert!(!product.iter().any(|record| matches!(record.event, Event::RunStarted(_))));
    let program_log = middle.program_log();
    let calls = observations(&program_log);
    let print: Vec<_> = calls.iter().filter(|call| call.arguments.first().is_some_and(|arg| arg == "-p")).collect();
    assert_eq!(print.len(), 2, "the program compacts then opens the window");
    let with_mcp = |call: &smith_fake_claude::Observation| call.arguments.iter().any(|arg| arg == "--mcp-config");
    assert!(!with_mcp(print[0]), "the summary offers no MCP tools");
    assert!(with_mcp(print[1]), "the new window offers MCP tools");

    let mut last = World::traced(3, &files, Placement::InProcess, b"Direct again");
    last.exec(b"Return to Direct", b"Direct again");
    last.direct_carry_over(b"The conversation is kept", "Direct again");
    last.settle();
    super::events::assert_run_started(&super::events::assert_exec_accepted(&mut last), true);
    assert_eq!(last.program_log(), program_log, "the Direct leg leaves the account's log unchanged");
}

#[test]
fn standard_profile_runs_a_large_coding_write_and_the_following_checks() {
    let files = Files::new();
    let mut world = World::standard_coding_change(37, &files);
    let before = world.head().expect("initial head");
    world.settle();
    world.assert_ended(Ending::Change { before });
    let tree = world.commit_files();
    assert_eq!(tree[b"result.txt".as_slice()], b"new\n");
    assert_eq!(tree[b"original.txt".as_slice()], b"edited\n");
    assert_eq!(tree[b"checks-ran.txt".as_slice()], b"checked\n");
}
