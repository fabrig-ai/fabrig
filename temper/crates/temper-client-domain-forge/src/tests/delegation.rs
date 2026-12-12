use super::fixtures::{self, chat as f};
use crate::delegation::{self, Facts, Kind, Said, State, Tag};
use jig_client::contract as c;
use skein_lib::{List, Wall};
const MERGE: &[u8] = b"abcdef0123456789abcdef0123456789abcdef0123";
const TASKS: u32 = 2; // The two task numbers in a call's acknowledgement.
const ANSWERER: u64 = 9;
const GOAL: &[u8] = b"goal";
const FIRST_STARTED: u64 = 7;
const SECOND_STARTED: u64 = 8;

#[test]
fn a_work_root_is_named_for_its_way_first() {
    let mut task = f::change();
    let mut line = f::line();
    for executor in [task.chip.executor.clone(), c::ChipExecutor::Party { party: ANSWERER }] {
        task.chip.executor = executor.clone();
        line.chip.executor = executor;
        let recipes = c::WorkRecipes {
            name: Box::from(GOAL),
            source: Box::from(*b"project"),
            revision: 1,
            shown: Box::from(*b"Goal"),
        };
        task.recipes = Some(recipes.clone());
        line.recipes = Some(recipes);
        assert_eq!(delegation::tag(&task), Tag::Way(GOAL));
        assert_eq!(delegation::line_tag(&line), Tag::Way(GOAL));
    }
}

#[test]
fn a_persons_task_without_a_way_is_a_question() {
    let mut task = f::change();
    let mut line = f::line();
    task.chip.executor = c::ChipExecutor::Party { party: ANSWERER };
    line.chip.executor = task.chip.executor.clone();
    assert_eq!(delegation::tag(&task), Tag::Question { party: ANSWERER });
    assert_eq!(delegation::line_tag(&line), Tag::Question { party: ANSWERER });
}

#[test]
fn a_document_falls_back_to_its_contract_kind() {
    let mut task = f::change();
    task.result_contract = c::TaskContractDocument::Report { words: 64 };
    task.recipe = Some(Box::from(*b"review"));
    assert_eq!(delegation::tag(&task), Tag::Contract(Kind::Report));
}

#[test]
fn a_line_without_a_way_or_person_is_a_task() {
    let mut line = f::line();
    line.recipe = Some(Box::from(*b"review"));
    assert_eq!(delegation::line_tag(&line), Tag::Task);
}

#[test]
fn a_result_names_its_tasks_by_temper_words() {
    for (summary, expected) in [
        (f::WAKE_SUMMARY, [2].as_slice()),
        ("Begin…\n\n3: Result from task 7:\nok\n4: Result from task 9:\nwords".as_bytes(), &[7, 9]),
        (b"Result from task 5:\nx", &[5]),
        (b"she said Result from task 2:", &[]),
        (b"Result from task x:", &[]),
        (b"9: Result from task 18446744073709551616:", &[]),
        (b"Result from task 2:\n3: Result from task 2:\nResult from task 7:", &[2, 7]),
        (b"x: Result from task 2:\nResult from task  2:\nResult from task 2 :", &[]),
    ] {
        let mut tasks = List::with_capacity(TASKS);
        delegation::results(summary, &mut tasks);
        assert_eq!(tasks.as_slice(), expected);
    }
    let mut tasks = List::with_capacity(1);
    tasks.push(7).expect("full receiver");
    delegation::results(f::WAKE_SUMMARY, &mut tasks);
    assert_eq!(tasks.as_slice(), [7]);
}

#[test]
fn a_delegate_call_names_its_tasks_by_its_objects() {
    let mut call = f::delegate_call(2);
    call.objects = List::with_capacity(3);
    for object in [c::ObjectKey::Task(7), c::ObjectKey::Proposal(fixtures::acts::PROPOSAL), c::ObjectKey::Task(5)] {
        call.objects.push(object).expect("object");
    }
    let mut tasks = List::with_capacity(TASKS);
    delegation::delegated(&call, &mut tasks);
    assert_eq!(tasks.as_slice(), [7, 5], "objects take precedence over the acknowledgement");
}
#[test]
fn a_delegate_call_names_its_tasks_by_its_acknowledgement() {
    let mut call = f::delegate_call(2);
    call.objects.clear();
    let mut tasks = List::with_capacity(TASKS);
    delegation::delegated(&call, &mut tasks);
    assert_eq!(tasks.as_slice(), [2, 3]);
}
#[test]
fn a_failed_delegate_call_names_no_task() {
    let mut call = f::delegate_call(2);
    call.failed = true;
    let mut tasks = List::with_capacity(TASKS);
    delegation::delegated(&call, &mut tasks);
    assert!(tasks.is_empty());
}
#[test]
fn another_tool_names_no_task() {
    let mut call = f::delegate_call(2);
    call.tool = fixtures::acts::text(b"message");
    let mut tasks = List::with_capacity(TASKS);
    delegation::delegated(&call, &mut tasks);
    assert!(tasks.is_empty());
}
fn start_call() -> c::Call {
    let mut call = f::delegate_call(FIRST_STARTED);
    call.tool = fixtures::acts::text(b"start");
    call.outcome = Some(fixtures::acts::text(b"Delegated tasks: 7, 8"));
    call
}

#[test]
fn a_start_call_reads_its_acknowledgement_without_task_objects() {
    let mut call = start_call();
    call.objects.clear();
    let mut tasks = List::with_capacity(TASKS);
    delegation::started(&call, &mut tasks);
    assert_eq!(tasks.as_slice(), [FIRST_STARTED, SECOND_STARTED]);
}

#[test]
fn a_failed_start_call_names_no_task() {
    let mut call = start_call();
    call.failed = true;
    let mut tasks = List::with_capacity(TASKS);
    delegation::started(&call, &mut tasks);
    assert!(tasks.is_empty());
}

#[test]
fn a_delegate_call_is_not_a_start_call() {
    let call = f::delegate_call(FIRST_STARTED);
    let mut tasks = List::with_capacity(TASKS);
    delegation::started(&call, &mut tasks);
    assert!(tasks.is_empty());
    delegation::delegated(&call, &mut tasks);
    assert_eq!(tasks.as_slice(), [FIRST_STARTED]);
}

#[test]
fn a_start_call_is_not_a_delegate_card_anchor() {
    let mut tasks = List::with_capacity(TASKS);
    delegation::delegated(&start_call(), &mut tasks);
    assert!(tasks.is_empty());
}

#[test]
fn a_delegates_bad_acknowledgement_numbers_are_skipped() {
    let mut call = f::delegate_call(2);
    call.objects.clear();
    call.outcome =
        Some(c::Text::new(Box::from(*b"Delegated tasks: x, 2, 18446744073709551616, 3x, , 3"), 128).expect("ack"));
    let mut tasks = List::with_capacity(TASKS);
    delegation::delegated(&call, &mut tasks);
    assert_eq!(tasks.as_slice(), [2, 3]);
}
#[test]
fn a_delegates_tasks_stop_at_the_receivers_bound() {
    for objects in [true, false] {
        let mut call = f::delegate_call(2);
        if !objects {
            call.objects.clear();
        }
        let mut tasks = List::with_capacity(1);
        delegation::delegated(&call, &mut tasks);
        delegation::delegated(&call, &mut tasks);
        assert_eq!(tasks.as_slice(), [2]);
    }
}
#[test]
fn delegation_watches_leave_room_for_the_chats_other_watches() {
    let mut limits = fixtures::limits();
    // The browser and terminal have the same room beside their session and page watches.
    for (reads, watches, launchpad, expected) in [
        (16, 18, 0, 11),
        (2, 18, 0, 2),
        (16, 5, 0, 0),
        (16, 4, 0, 0),
        (32, 31, 0, 24),
        (32, 48, 17, 24),
        (32, 24, 17, 0),
        (32, 23, 17, 0),
    ] {
        limits.client.domain.reads = reads;
        limits.client.domain.watches = watches;
        limits.launchpad = launchpad;
        assert_eq!(delegation::bound(&limits), expected, "reads={reads}, watches={watches}, launchpad={launchpad}");
    }
}
#[test]
fn a_running_change_has_no_steps_done() {
    let task = f::change();
    assert_eq!(
        delegation::facts(&task),
        Facts {
            task: f::TASK,
            kind: Kind::Change,
            goal: false,
            state: State::Running,
            title: task.chip.title.bytes(),
            said: None,
            steps: Some(0)
        }
    );
}
#[test]
fn a_held_change_is_held() {
    let mut task = f::change();
    f::phase(&mut task, c::ChipPhase::Held { reason: c::HoldCategory::Stopped, revision: 1 });
    let facts = delegation::facts(&task);
    assert_eq!(facts.state, State::Held);
    assert_eq!(facts.steps, Some(0));
    assert_eq!(facts.said, None);
}
#[test]
fn a_landed_change_says_its_merge_commit() {
    let mut task = f::change();
    task.result = Some(c::TaskResult::Ending(Box::new(c::ChipEnding::Done(f::change_value(MERGE)))));
    let facts = delegation::facts(&task);
    assert_eq!(facts.state, State::Landed);
    assert_eq!(facts.said, Some(Said::Merge(b"abcdef0")));
    assert_eq!(facts.steps, Some(4));
}
#[test]
fn a_change_ended_at_landing_is_landed_with_its_merge() {
    let mut task = f::change();
    let ending = b"\nEnded at landing; after landing judges it later.\npull request #1\n";
    let mut words = skein_lib::Writer::new(MERGE.len().checked_add(ending.len()).unwrap());
    words.put(MERGE).unwrap();
    words.put(ending).unwrap();
    task.result = Some(c::TaskResult::Ending(Box::new(c::ChipEnding::Done(f::change_value(&words.finish())))));
    let facts = delegation::facts(&task);
    assert_eq!(facts.state, State::Landed);
    assert_eq!(facts.said, Some(Said::Merge(b"abcdef0")));
    assert_eq!(facts.steps, Some(4));
}

#[test]
fn a_failed_change_says_its_reason() {
    let mut task = f::change();
    task.result = Some(c::TaskResult::Ending(Box::new(c::ChipEnding::Failed(f::document_text(b"CI failed")))));
    let facts = delegation::facts(&task);
    assert_eq!(facts.state, State::Failed);
    assert_eq!(facts.said, Some(Said::Words(b"CI failed")));
    assert_eq!(facts.steps, Some(0));
}
#[test]
fn a_cancelled_task_is_cancelled() {
    let mut task = f::change();
    task.result = Some(c::TaskResult::Ending(Box::new(c::ChipEnding::Cancelled {
        reason: f::document_text(b"No longer needed"),
        result: None,
        by: c::Requester::Person(fixtures::PARTY),
        at: Wall::EPOCH,
    })));
    let facts = delegation::facts(&task);
    assert_eq!(facts.state, State::Cancelled);
    assert_eq!(facts.said, Some(Said::Words(b"No longer needed")));
    assert_eq!(facts.steps, Some(0));
}
#[test]
fn a_done_report_says_its_words() {
    let mut task = f::change();
    task.result_contract = c::TaskContractDocument::Report { words: 64 };
    task.result = Some(c::TaskResult::Document(Box::new(f::result(
        &task,
        c::Ending::Done,
        Some(c::ResultValue::Report(f::document_text(b"Found it"))),
    ))));
    let facts = delegation::facts(&task);
    assert_eq!(facts.kind, Kind::Report);
    assert_eq!(facts.state, State::Done);
    assert_eq!(facts.said, Some(Said::Words(b"Found it")));
    assert_eq!(facts.steps, None);
}
#[test]
fn a_landed_change_without_a_commit_id_says_its_words() {
    for words in [b"Landed".as_slice(), b"ABCDEF0123456789", b"This change landed"] {
        let mut task = f::change();
        task.result = Some(c::TaskResult::Ending(Box::new(c::ChipEnding::Done(f::change_value(words)))));
        assert_eq!(delegation::facts(&task).said, Some(Said::Words(words)));
    }
}
#[test]
fn the_tasks_result_precedes_its_chip_ending_and_hold() {
    let mut task = f::change();
    f::phase(&mut task, c::ChipPhase::Held { reason: c::HoldCategory::Stopped, revision: 1 });
    let c::ChipPhaseFacts { details, .. } = task.chip.details.as_mut();
    details.ending = Some(c::ChipEnding::Failed(f::document_text(b"Old failure")));
    task.result =
        Some(c::TaskResult::Document(Box::new(f::result(&task, c::Ending::Done, Some(f::change_value(MERGE))))));
    assert_eq!(delegation::facts(&task).state, State::Landed);
    assert_eq!(delegation::facts(&task).said, Some(Said::Merge(b"abcdef0")));
}
#[test]
fn a_chips_owner_ending_supplies_the_result() {
    let mut task = f::change();
    let c::ChipPhaseFacts { details, .. } = task.chip.details.as_mut();
    details.ending = Some(c::ChipEnding::Done(f::change_value(MERGE)));
    assert_eq!(delegation::facts(&task).state, State::Landed);
}
#[test]
fn an_ended_chip_supplies_its_state_and_reason() {
    for (ending, state, words) in [
        (c::ChipEnding::Done(c::ResultValue::Report(f::document_text(b"Done"))), State::Done, b"Done".as_slice()),
        (c::ChipEnding::Failed(f::document_text(b"Failed")), State::Failed, b"Failed".as_slice()),
        (
            c::ChipEnding::Cancelled {
                by: c::Requester::Person(fixtures::PARTY),
                reason: f::document_text(b"Cancelled"),
                result: None,
                at: Wall::EPOCH,
            },
            State::Cancelled,
            b"Cancelled".as_slice(),
        ),
    ] {
        let mut task = f::change();
        task.chip.details.phase = c::ChipPhase::Ended;
        task.chip.details.details.ending = Some(ending);
        let facts = delegation::facts(&task);
        assert_eq!(facts.state, state);
        assert_eq!(facts.said, Some(Said::Words(words)));
        assert_eq!(facts.steps, Some(0));
    }
}

#[test]
fn merge_commits_are_whole_lowercase_hex_ids_of_at_least_seven_bytes() {
    for (words, expected) in [
        (MERGE, Some(MERGE)),
        (
            b"abc1234\npull request #7 of acme/app on github.com: https://github.com/acme/app/pull/7",
            Some(b"abc1234".as_slice()),
        ),
        (b"abc1234".as_slice(), Some(b"abc1234".as_slice())),
        (b"abc123", None),
        (b"ABC1234", None),
        (b"abc123g", None),
        (b"landed it", None),
        (b"", None),
    ] {
        assert_eq!(delegation::merge_commit(words), expected);
    }
}

#[test]
fn a_push_result_keeps_its_words_and_never_becomes_a_landed_card() {
    let mut task = f::change();
    task.result_contract = c::TaskContractDocument::Change { connector: 0, kind: 2, words: 128 };
    let mut value = f::change_value(MERGE);
    let c::ResultValue::Change { kind, .. } = &mut value else { panic!("change result") };
    *kind = 2;
    task.result = Some(c::TaskResult::Ending(Box::new(c::ChipEnding::Done(value))));
    let facts = delegation::facts(&task);
    assert_eq!(facts.state, State::Done);
    assert_eq!(facts.said, Some(Said::Words(MERGE)));
}

#[test]
fn a_cleared_or_uncleared_change_keeps_its_verification_words() {
    for (words, state) in [
        (b"abcdef0\nCleared by fast run 2.".as_slice(), State::Cleared),
        (b"abcdef0\nNot cleared: no verdict within the verification bound.".as_slice(), State::Uncleared),
    ] {
        let mut task = f::change();
        task.result = Some(c::TaskResult::Ending(Box::new(c::ChipEnding::Done(f::change_value(words)))));
        let facts = delegation::facts(&task);
        assert_eq!(facts.state, state);
        assert_eq!(facts.said, Some(Said::Words(words)));
        assert_eq!(facts.steps, Some(4));
    }
}

#[test]
fn only_an_agents_tracked_task_is_a_goal() {
    let mut task = f::change();
    assert!(!delegation::facts(&task).goal);
    task.chip.executor = c::ChipExecutor::Procedure { connector: 1, kind: 1 };
    task.priority = Some(0);
    assert!(!delegation::facts(&task).goal, "a procedure is not an agent goal");
    task.chip.executor = c::ChipExecutor::Agent { charter: 1, scope: None, kind: None };
    assert!(delegation::facts(&task).goal);
    task.priority = None;
    assert!(!delegation::facts(&task).goal);
}
