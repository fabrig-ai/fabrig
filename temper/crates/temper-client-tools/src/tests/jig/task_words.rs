use crate::tests::fixtures as f;
use jig_client::contract as c;
use jig_domain_core::test_access;
use skein_lib::{List, Wall};
const FORGE: u16 = temper_client_protocol_wire::number(temper_client_protocol_wire::Owner::Forge);
const DELEGATE: u64 = 2;
const BRANCH_SEGMENTS: u32 = 3;
const ACTIVITY_ROWS: u32 = 3;
const MERGE: &[u8] = b"1d0b14e4db018fed000000000000000300000000";
const INSTRUCTIONS: &[u8] =
    b"Answer on port 8080 unless the store's file names another one, and keep the /health endpoint small.";
const FAILURE_BRIEF: &[u8] = concat!("xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx", "é CI failed: missing artifact").as_bytes();
const REPORT: &[u8] = b"widget --csv prints the table\nand preserves its column order";
fn contract(connector: u16, kind: u16) -> c::TaskContractDocument {
    c::TaskContractDocument::Change { connector, kind, words: f::LONG_WORDS }
}
fn delegate() -> c::Task {
    let mut task = f::goal(DELEGATE, c::WaitsOn::Nothing);
    task.label = 0;
    task.goal = None;
    task.priority = None;
    task.result_contract = contract(FORGE, 1);
    task.requester = c::Requester::Task(1);
    task.spec.specification.words = f::document_text(b"Export widget's table as CSV");
    task.budget.numbers.spent = 0;
    task.budget.numbers.budget = 10;
    task.acts = List::with_capacity(0);
    task
}
fn part() -> c::Part {
    let mut path = List::with_capacity(BRANCH_SEGMENTS);
    for segment in [&1_u16.to_be_bytes()[..], &1_u32.to_be_bytes(), b"temper/1/c2"] {
        path.push(Box::from(segment)).expect("three segments");
    }
    c::Part { connector: FORGE, kind: c::PartKind::Resource, key: c::PartKey::Path(path) }
}
fn ended(mut task: c::Task, ending: c::Ending, value: Option<c::ResultValue>) -> c::ReadResult {
    task.chip.phase = c::Phase::Ended;
    let result = c::Result {
        task: task.chip.clone(),
        ending,
        value,
        raised: c::Text::empty(),
        at: None,
        details: None,
        acts: List::with_capacity(0),
    };
    task.result = Some(c::TaskResult::Document(Box::new(result.clone())));
    c::ReadResult::Value(c::ReadValue::Ended(Box::new(c::Ended {
        key: c::ObjectKey::Task(task.chip.task),
        value: c::EndedValue::Task { document: Box::new(task), result: Box::new(result) },
        at: None,
        by: None,
    })))
}
fn assert_golden(name: &str, printed: crate::jig::Printed) {
    assert_eq!(printed.status, 0);
    f::check_golden(name, &printed.stdout);
}
fn delegate_answer(result: c::ReadResult) -> crate::jig::Printed {
    let (mut root, call) = f::read_call(&["task", "show", "2"]);
    let mut me = f::me(f::PARTY);
    me.projects.get_mut(0).expect("project").name = jig_client::contract::DocumentText::complete(
        jig_client::contract::Text::new(b"project 1".as_slice().into(), 64).expect("project name"),
    );
    root.deliver(c::Delivery::Me(Box::new(me)));
    root.serve(call, result);
    root.answer(call).expect("delegate answered")
}
fn header(task: c::Task, expected: &[u8]) {
    let printed = f::read_answer(f::TASK_CALL, f::task_result(task));
    let end = skein_lib::bytes::find(&printed.stdout, b"\n").expect("header line");
    assert_eq!(&printed.stdout[..end], expected);
}
fn untracked(contract: c::TaskContractDocument) -> c::Task {
    let mut task = f::goal(f::TASK, c::WaitsOn::Nothing);
    task.goal = None;
    task.priority = None;
    task.result_contract = contract;
    task
}
#[test]
fn a_chat_header_names_the_conversation() {
    let mut task = f::goal(f::TASK, c::WaitsOn::Nothing);
    task.flags.conversation = true;
    header(task, b"task 41 \xc2\xb7 chat \xc2\xb7 Running \xc2\xb7 shop \xc2\xb7 priority 2");
}
#[test]
fn a_goal_header_names_its_own_goal() {
    header(
        f::goal(f::TASK, c::WaitsOn::Nothing),
        b"task 41 \xc2\xb7 goal \xc2\xb7 Running \xc2\xb7 shop \xc2\xb7 priority 2",
    );
}
#[test]
fn an_approval_header_names_the_contract() {
    header(
        untracked(c::TaskContractDocument::Approval { state: Box::from(*b"ready"), part: part() }),
        b"task 41 \xc2\xb7 approval \xc2\xb7 Running \xc2\xb7 shop \xc2\xb7 untracked",
    );
}
#[test]
fn a_report_header_names_the_contract() {
    header(
        untracked(c::TaskContractDocument::Report { words: f::LONG_WORDS }),
        b"task 41 \xc2\xb7 report \xc2\xb7 Running \xc2\xb7 shop \xc2\xb7 untracked",
    );
}
#[test]
fn a_verdict_header_names_the_contract() {
    header(
        untracked(c::TaskContractDocument::Verdict { choices: List::with_capacity(0), cut: false }),
        b"task 41 \xc2\xb7 verdict \xc2\xb7 Running \xc2\xb7 shop \xc2\xb7 untracked",
    );
}
#[test]
fn a_change_header_names_the_forge_change() {
    header(untracked(contract(FORGE, 1)), b"task 41 \xc2\xb7 change \xc2\xb7 Running \xc2\xb7 shop \xc2\xb7 untracked");
}
#[test]
fn another_change_kind_uses_the_forges_words() {
    for (kind, expected) in [
        (2, b"task 41 \xc2\xb7 change, push \xc2\xb7 Running \xc2\xb7 shop \xc2\xb7 untracked".as_slice()),
        (99, b"task 41 \xc2\xb7 change, kind 99 \xc2\xb7 Running \xc2\xb7 shop \xc2\xb7 untracked"),
    ] {
        header(untracked(contract(FORGE, kind)), expected);
    }
}
#[test]
fn another_connectors_change_keeps_its_connector_and_kind() {
    header(
        untracked(contract(7, 2)),
        b"task 41 \xc2\xb7 change, connector 7 kind 2 \xc2\xb7 Running \xc2\xb7 shop \xc2\xb7 untracked",
    );
}
#[test]
fn a_landed_delegate_names_the_pull_before_the_whole_merge_commit() {
    let line =
        b"\npull request #1 of qa/pilot-20261026 on localhost:3000: http://localhost:3000/qa/pilot-20261026/pulls/1";
    let mut words = skein_lib::Writer::new(MERGE.len() + line.len());
    words.put(MERGE).unwrap();
    words.put(line).unwrap();
    let mut task = delegate();
    let branch = part();
    task.resources = List::with_capacity(1);
    task.resources
        .push(c::ResourceLine {
            part: branch.clone(),
            kind: 1,
            taken: false,
            holder: None,
            writer: None,
            writer_lost: false,
        })
        .expect("branch resource");
    let result = ended(
        task,
        c::Ending::Task(Box::new(c::ChipEnding::Done(c::ResultValue::Change {
            kind: 1,
            part: c::Part {
                connector: FORGE,
                kind: c::PartKind::Resource,
                key: c::PartKey::Path({
                    let mut path = List::with_capacity(6);
                    for segment in [b"forge".as_slice(), b"localhost:3000", b"qa", b"pilot-20261026", b"pull", b"1"] {
                        path.push(Box::from(segment)).unwrap();
                    }
                    path
                }),
            },
            words: f::document_text(&words.finish()),
        }))),
        None,
    );
    assert_golden("task_change_landed", delegate_answer(result));
}
#[test]
fn a_landed_delegate_omits_a_pull_address_when_its_document_words_are_cut() {
    for line in [
        b"\npull request #1 of work/hello on forge.example: https://forge.example/work/hello/pulls/1".as_slice(),
        b"\npull request #1 of work/hello on forge.example: https://forge.example/work/hello/pulls".as_slice(),
    ] {
        let mut bytes = skein_lib::Writer::new(MERGE.len() + line.len());
        bytes.put(MERGE).unwrap();
        bytes.put(line).unwrap();
        let mut words = f::document_text(&bytes.finish());
        words.cut = true;
        result_text(
            c::Ending::Done,
            Some(c::ResultValue::Change {
                kind: 1,
                part: c::Part { connector: FORGE, kind: c::PartKind::Resource, key: c::PartKey::Number(1) },
                words,
            }),
            b"result: Landed \xc2\xb7 pull request #1 \xc2\xb7 merge commit 1d0b14e4db018fed000000000000000300000000\n",
        );
    }
}

const PULL: &[u8] = b"pull request #1 of work/hello on forge.example: https://forge.example/work/hello/pulls/1";
const ADDRESS: &[u8] = b"https://forge.example/work/hello/pulls/1";
const EVIDENCE: &[u8] = b"checks at abc1234: / check (pull_request): passed\nrepairs: 1: CI failed\nreviews: approved";
fn landing_words(pull: &[u8]) -> Box<[u8]> {
    let separator: &[u8] = if pull.is_empty() { b"" } else { b"\n" };
    let length = MERGE
        .len()
        .checked_add(1)
        .expect("merge separator")
        .checked_add(pull.len())
        .expect("pull line")
        .checked_add(separator.len())
        .expect("pull separator")
        .checked_add(EVIDENCE.len())
        .expect("bounded landing fixture");
    let mut out = skein_lib::Writer::new(length);
    for bytes in [MERGE, b"\n", pull, separator, EVIDENCE] {
        out.put(bytes).unwrap();
    }
    out.finish()
}
#[test]
fn a_landed_results_address_is_its_second_lines_alone() {
    let words = landing_words(PULL);
    for cut in [false, true] {
        assert_eq!(crate::forge::landing_lines(&words, cut), (Some(ADDRESS), EVIDENCE));
    }
    // An addressless second line must not borrow the checks line's colon.
    let words = landing_words(b"pull request #1 of work/hello on forge.example");
    assert_eq!(crate::forge::landing_lines(&words, false), (None, EVIDENCE));
    let words = landing_words(PULL);
    let second_end = MERGE.len() + 1 + PULL.len();
    for end in [second_end - 1, second_end] {
        assert_eq!(crate::forge::landing_lines(&words[..end], true), (None, b"".as_slice()));
    }
}
#[test]
fn a_landed_result_keeps_its_checks_when_the_pull_line_did_not_fit() {
    let words = landing_words(b"");
    for cut in [false, true] {
        assert_eq!(crate::forge::landing_lines(&words, cut), (None, EVIDENCE));
    }
    result_text(
        c::Ending::Done,
        Some(c::ResultValue::Change {
            kind: 1,
            part: c::Part { connector: FORGE, kind: c::PartKind::Resource, key: c::PartKey::Number(1) },
            words: f::document_text(&words),
        }),
        b"result: Landed \xc2\xb7 pull request #1 \xc2\xb7 merge commit 1d0b14e4db018fed000000000000000300000000\nchecks at abc1234: / check (pull_request): passed\nrepairs: 1: CI failed\nreviews: approved\n",
    );
}
#[test]
fn a_landed_delegate_prints_its_evidence_after_its_whole_address() {
    for cut in [false, true] {
        let mut words = f::document_text(&landing_words(PULL));
        words.cut = cut;
        result_text(
            c::Ending::Done,
            Some(c::ResultValue::Change {
                kind: 1,
                part: c::Part { connector: FORGE, kind: c::PartKind::Resource, key: c::PartKey::Number(1) },
                words,
            }),
            b"result: Landed \xc2\xb7 pull request #1 \xc2\xb7 merge commit 1d0b14e4db018fed000000000000000300000000\npull request: https://forge.example/work/hello/pulls/1\nchecks at abc1234: / check (pull_request): passed\nrepairs: 1: CI failed\nreviews: approved\n",
        );
    }
}
#[test]
fn a_landed_delegates_address_prints_only_when_it_fits_whole() {
    let words = f::document_text(&landing_words(PULL));
    let resource = c::Part { connector: FORGE, kind: c::PartKind::Resource, key: c::PartKey::Number(1) };
    for (room, shown) in [(MERGE.len() + ADDRESS.len() - 1, false), (MERGE.len() + ADDRESS.len(), true)] {
        let mut measure = crate::jig::render::Text::with_room(room);
        crate::forge::change(1, &resource, &words, &mut measure);
        let mut out = measure.writing(u32::try_from(room + 64).unwrap(), 0);
        crate::forge::change(1, &resource, &words, &mut out);
        let printed = out.finish();
        assert_eq!(skein_lib::bytes::find(&printed, b"\npull request: ").is_some(), shown);
        assert_eq!(skein_lib::bytes::find(&printed, ADDRESS).is_some(), shown);
        assert!(skein_lib::bytes::find(&printed, b"bytes left\n").is_some());
    }
}
#[test]
fn a_landed_delegates_evidence_is_cut_and_marked_within_ctls_text_budget() {
    let words = f::document_text(&landing_words(PULL));
    let resource = c::Part { connector: FORGE, kind: c::PartKind::Resource, key: c::PartKey::Number(1) };
    let room = MERGE.len() + ADDRESS.len() + 1 + EVIDENCE.len() - 1;
    let mut measure = crate::jig::render::Text::with_room(room);
    crate::forge::change(1, &resource, &words, &mut measure);
    let mut out = measure.writing(u32::try_from(room + 64).unwrap(), 0);
    crate::forge::change(1, &resource, &words, &mut out);
    let printed = out.finish();
    assert!(skein_lib::bytes::find(&printed, b"\nreviews: approve\n1 bytes left\n").is_some());
    assert!(skein_lib::bytes::find(&printed, ADDRESS).is_some());
}

#[test]
fn an_ended_report_indents_every_line_of_its_words() {
    let mut task = delegate();
    task.result_contract = c::TaskContractDocument::Report { words: f::LONG_WORDS };
    assert_golden(
        "task_report_ended",
        delegate_answer(ended(task, c::Ending::Done, Some(c::ResultValue::Report(f::document_text(REPORT))))),
    );
}
#[test]
fn a_tracked_goal_shows_its_deadline_and_instruction_preview() {
    let mut task = f::goal(f::TASK, f::waiting_on_me());
    task.budget.deadline = Some(Wall::from_nanos(1_792_861_200_000_000_000));
    task.instructions = Some(f::document_text(INSTRUCTIONS));
    assert_golden("task_goal_tracked", f::read_answer(f::TASK_CALL, f::task_result(task)));
}
#[test]
fn a_tasks_dependencies_show_their_states_and_added_facts() {
    assert_golden("task_dependencies", f::read_answer(f::TASK_CALL, f::task_result(f::goal_with_dependencies())));
}
#[test]
fn a_tasks_json_keeps_dependency_facts_in_document_order() {
    let printed = f::read_answer(f::TASK_JSON_CALL, f::task_result(f::goal_with_dependencies()));
    assert_eq!(printed.status, 0);
    let from = skein_lib::bytes::find(&printed.stdout, b"\"dependency_facts\":").expect("dependency facts");
    assert_eq!(&printed.stdout[from - 2..from], b"],");
    let tail = &printed.stdout[from..];
    let to = skein_lib::bytes::find(tail, b",\"references\":").expect("next field");
    assert_eq!(
        &tail[..to],
        concat!(
            "\"dependency_facts\":[",
            "{\"number\":45,\"pending\":true,\"added\":{\"at\":1792645800000000000,\"by\":{\"task\":7}},\"keeps\":false,\"status\":null},",
            "{\"number\":43,\"pending\":false,\"added\":null,\"keeps\":false,\"status\":\"done\"},",
            "{\"number\":44,\"pending\":true,\"added\":{\"at\":1792645800000000000,\"by\":{\"person\":73}},\"keeps\":true,\"status\":null}]",
        )
        .as_bytes(),
    );
}
#[test]
fn a_task_without_dependencies_has_no_dependencies_line() {
    let printed = f::read_answer(f::TASK_CALL, f::task_result(f::goal(f::TASK, c::WaitsOn::Nothing)));
    assert_eq!(printed.status, 0);
    assert!(skein_lib::bytes::find(&printed.stdout, b"dependencies:").is_none());
}
#[test]
fn a_tasks_json_always_carries_dependency_facts() {
    let printed = f::read_answer(f::TASK_JSON_CALL, f::task_result(f::goal(f::TASK, c::WaitsOn::Nothing)));
    assert_eq!(printed.status, 0);
    assert!(skein_lib::bytes::find(&printed.stdout, b"\"dependencies\":[],\"dependency_facts\":[]").is_some());
}
fn dependency_text(task: c::Task, expected: &[u8]) {
    let printed = f::read_answer(f::TASK_CALL, f::task_result(task));
    assert_eq!(printed.status, 0);
    let from = skein_lib::bytes::find(&printed.stdout, b"dependencies:").expect("dependency lines");
    let tail = &printed.stdout[from..];
    let to = skein_lib::bytes::find(tail, b"\nwaiting on:").expect("next field");
    assert_eq!(&tail[..to], expected);
}
#[test]
fn stored_dependencies_use_only_their_supplied_status() {
    for (status, expected) in [
        (None, b"dependencies:\n  task 43".as_slice()),
        (Some(c::TaskStatus::Done), "dependencies:\n  task 43 · Completed".as_bytes()),
        (Some(c::TaskStatus::Failed), "dependencies:\n  task 43 · Failed".as_bytes()),
        (Some(c::TaskStatus::Cancelled), "dependencies:\n  task 43 · Cancelled".as_bytes()),
    ] {
        let mut task = f::goal_with_dependencies();
        task.dependencies = List::with_capacity(1);
        task.dependencies.push(c::TaskLink::Stored { number: 43, status }).expect("stored dependency");
        dependency_text(task, expected);
    }
}
#[test]
fn added_dependencies_use_requester_words() {
    for (by, expected) in [
        (c::Requester::Person(3), "dependencies:\n  task 45 · Waiting · added by party 3 at 2026-10-22 05:10 UTC"),
        (
            c::Requester::Deployment { project: 1 },
            "dependencies:\n  task 45 · Waiting · added by deployment 1 at 2026-10-22 05:10 UTC",
        ),
    ] {
        let mut task = f::goal_with_dependencies();
        let link = task.dependencies.get(2).expect("retained dependency").clone();
        task.dependencies = List::with_capacity(1);
        task.dependencies.push(link).expect("one dependency");
        task.dependency_facts.get_mut(0).expect("added fact").added.as_mut().expect("amendment").by = by;
        dependency_text(task, expected.as_bytes());
    }
}
#[test]
fn dependency_facts_without_a_link_print_nothing() {
    let mut task = f::goal_with_dependencies();
    task.dependency_facts.get_mut(0).expect("added fact").number = 99;
    dependency_text(
        task,
        concat!(
            "dependencies:\n  task 43 · Completed",
            "\n  task 44 · Running · added by you at 2026-10-22 05:10 UTC · keeps task 41 from ending",
            "\n  task 45 · Waiting",
        )
        .as_bytes(),
    );
}
#[test]
fn dependency_keeps_is_independent_of_added() {
    let mut task = f::goal_with_dependencies();
    task.dependency_facts.get_mut(2).expect("keeping fact").added = None;
    dependency_text(
        task,
        concat!(
            "dependencies:\n  task 43 · Completed",
            "\n  task 44 · Running · keeps task 41 from ending",
            "\n  task 45 · Waiting · added by task 7 at 2026-10-22 05:10 UTC",
        )
        .as_bytes(),
    );
}
#[test]
fn dependency_lines_share_the_tasks_text_budget() {
    let printed = f::read_answer(f::TASK_CALL, f::task_result(f::goal_with_dependencies_and_long_specification()));
    assert_eq!(printed.status, 0);
    assert!(printed.stdout.len() <= usize::try_from(crate::limits::TEXT).expect("text limit fits"));
    assert!(skein_lib::bytes::find(&printed.stdout, b"bytes left\n").is_some());
    assert!(
        skein_lib::bytes::find(
            &printed.stdout,
            "task 44 · Running · added by you at 2026-10-22 05:10 UTC · keeps task 41 from ending".as_bytes(),
        )
        .is_some()
    );
}
#[test]
fn report_activity_names_phase_changes_without_history_positions() {
    let mut rows = List::with_capacity(ACTIVITY_ROWS);
    for (position, line) in [
        (3, c::Activity::Milestone { position: 15 }),
        (
            2,
            c::Activity::Words {
                message: 1,
                by: c::Requester::Task(1),
                kind: c::MessageKind::Words,
                words: f::document_text(b"widget --csv prints the table").bytes,
            },
        ),
        (1, c::Activity::Milestone { position: 1 }),
    ] {
        rows.push(jig_client::contract::DecodedActivityLine {
            source: Box::new(c::ActivityLine { task: DELEGATE, position, at: Wall::EPOCH, line }),
            decoded: None,
        })
        .expect("three activity rows");
    }
    let result = c::ReadResult::Value(c::ReadValue::Activity(Box::new(c::ActivityPage {
        rows,
        cut: false,
        before: None,
        after: None,
    })));
    assert_golden("activity_report", f::read_answer(&["task", "activity", "2"], result));
}
fn result_text(ending: c::Ending, value: Option<c::ResultValue>, expected: &[u8]) {
    let printed = delegate_answer(ended(delegate(), ending, value));
    let from = skein_lib::bytes::find(&printed.stdout, b"result: ").expect("result line");
    let tail = &printed.stdout[from..];
    let to = match skein_lib::bytes::find(tail, b"next: ") {
        Some(to) => to,
        None => skein_lib::bytes::find(tail, b"digest: ").expect("digest line"),
    };
    assert_eq!(&tail[..to], expected);
}
#[test]
fn completed_results_print_each_values_words() {
    for (value, expected) in [
        (None, b"result: Completed\n".as_slice()),
        (Some(c::ResultValue::Report(f::document_text(b"ready"))), b"result: Completed \xc2\xb7 ready\n"),
        (
            Some(c::ResultValue::OwnerVerdict {
                verdict: 1,
                words: f::document_text(b"sound"),
                fields: List::with_capacity(0),
            }),
            b"result: Completed \xc2\xb7 verdict 1 \xc2\xb7 sound\n",
        ),
        (
            Some(c::ResultValue::Verdict {
                verdict: 1,
                words: f::document_text(b"sound"),
                fields: List::with_capacity(0),
                tasks: List::with_capacity(0),
                proposal: None,
            }),
            b"result: Completed \xc2\xb7 verdict 1 \xc2\xb7 sound\n",
        ),
        (
            Some(c::ResultValue::Approved { state: Box::from(*b"ready"), words: Some(f::document_text(b"checked")) }),
            b"result: Completed \xc2\xb7 ready \xc2\xb7 checked\n",
        ),
        (
            Some(c::ResultValue::Approved { state: Box::from(*b"ready"), words: None }),
            b"result: Completed \xc2\xb7 ready\n",
        ),
        (
            Some(c::ResultValue::Choice { option: 2, by: party(), reason: f::document_text(b"smaller") }),
            b"result: Completed \xc2\xb7 option 2 \xc2\xb7 smaller\n",
        ),
        (
            Some(c::ResultValue::Failure(f::document_text(b"could not finish"))),
            b"result: Completed \xc2\xb7 could not finish\n",
        ),
        (Some(c::ResultValue::Words(f::document_text(b""))), b"result: Completed\n"),
        (Some(c::ResultValue::Words(f::document_text(b"one\ntwo"))), b"result: Completed\n  one\n  two\n"),
    ] {
        result_text(c::Ending::Done, value, expected);
    }
}
#[test]
fn connector_results_use_the_shared_part_words() {
    let c::PartKey::Path(path) = part().key else { panic!("branch path") };
    result_text(
        c::Ending::Done,
        Some(c::ResultValue::Connector {
            summary: f::document_text(b"ready"),
            part: c::ApplicationPart::Resource { connector: FORGE, path },
        }),
        b"result: Completed \xc2\xb7 ready \xc2\xb7 branch temper/1/c2 of repository 1 on forge 1\n",
    );
}
#[test]
fn changes_keep_non_commit_words_and_indent_multiline_words() {
    for (words, expected) in [
        (b"landed it".as_slice(), b"result: Landed \xc2\xb7 landed it\n".as_slice()),
        (b"one\ntwo", b"result: Landed\n  one\n  two\n"),
        (b"", b"result: Landed\n"),
    ] {
        result_text(
            c::Ending::Done,
            Some(c::ResultValue::Change { kind: 1, part: part(), words: f::document_text(words) }),
            expected,
        );
    }
}
#[test]
fn endings_print_their_states_and_supplied_reasons() {
    for (ending, expected) in [
        (c::Ending::Failed { reason: None }, b"result: Failed\n".as_slice()),
        (c::Ending::Failed { reason: Some(f::document_text(b"broken").bytes) }, b"result: Failed \xc2\xb7 broken\n"),
        (c::Ending::Cancelled { by: c::Actor::Task(1), reason: None, at: None }, b"result: Cancelled\n"),
        (
            c::Ending::Cancelled { by: c::Actor::Task(1), reason: Some(f::document_text(b"stopped").bytes), at: None },
            b"result: Cancelled \xc2\xb7 stopped\n",
        ),
        (c::Ending::Withdrawn { reason: f::document_text(b"one\ntwo").bytes }, b"result: Cancelled\n  one\n  two\n"),
        (c::Ending::Deleted, b"result: Ended\n"),
        (
            c::Ending::Decided {
                by: f::PARTY,
                party: None,
                how: Some(c::Decision::Rejected { reason: f::document_text(b"too large").bytes }),
                at: Wall::EPOCH,
            },
            b"result: Ended \xc2\xb7 rejected \xc2\xb7 too large\n",
        ),
        (
            c::Ending::Task(Box::new(c::ChipEnding::Done(c::ResultValue::Report(f::document_text(b"ready"))))),
            b"result: Completed \xc2\xb7 ready\n",
        ),
        (
            c::Ending::Task(Box::new(c::ChipEnding::Failed(f::document_text(b"broken")))),
            b"result: Failed \xc2\xb7 broken\n",
        ),
        (
            c::Ending::Task(Box::new(c::ChipEnding::Cancelled {
                reason: f::document_text(b"stopped"),
                result: None,
                by: c::Requester::Task(1),
                at: Wall::EPOCH,
            })),
            b"result: Cancelled \xc2\xb7 stopped\n",
        ),
    ] {
        result_text(ending, None, expected);
    }
}
#[test]
fn multiline_results_stay_within_the_text_window() {
    let mut words = skein_lib::Writer::new(usize::try_from(f::LONG_WORDS).expect("size fits"));
    for _ in 0..f::LONG_WORDS {
        words.put(b"\n").expect("fixture size");
    }
    let printed = delegate_answer(ended(
        delegate(),
        c::Ending::Done,
        Some(c::ResultValue::Report(f::document_text(&words.finish()))),
    ));
    assert!(printed.stdout.len() <= usize::try_from(crate::limits::TEXT).expect("limit fits"));
    assert!(skein_lib::bytes::find(&printed.stdout, b"bytes left\n").is_some());
}

fn party() -> c::Party {
    let party = f::me(f::PARTY).party;
    c::Party { number: party.number, kind: party.kind, name: party.name.bytes }
}
#[test]
fn a_compound_task_read_and_an_ended_wait_share_result_words() {
    let task = f::goal(f::TASK, c::WaitsOn::Nothing);
    let read = ended(task, c::Ending::Done, Some(c::ResultValue::Report(f::document_text(REPORT))));
    let expected = f::read_answer(f::TASK_CALL, read.clone());
    let (mut root, call) = f::plain_wait(f::UNTIL_ENDED);
    root.end(call, &f::task_watch(), c::WatchEnd::SubjectEnded);
    root.serve(call, read.clone());
    assert_eq!(root.answer(call).expect("ended wait").stdout, f::appended(&expected.stdout, b"met\n"));
    let (mut root, call) = f::read_call(&["task", "show", "41", "--activity", "1"]);
    root.serve(call, read);
    root.serve(call, f::activity_words());
    let printed = root.answer(call).expect("compound read");
    assert!(printed.stdout.starts_with(&expected.stdout));
}

fn instructions(words: &[u8], cut: bool, expected: &[u8]) {
    let mut task = f::goal(f::TASK, c::WaitsOn::Nothing);
    task.instructions = Some(c::DocumentText { bytes: f::document_text(words).bytes, cut });
    let printed = f::read_answer(f::TASK_CALL, f::task_result(task));
    let from = skein_lib::bytes::find(&printed.stdout, b"instructions: ").expect("instructions");
    let tail = &printed.stdout[from..];
    let to = skein_lib::bytes::find(tail, b"\n").expect("next line");
    assert_eq!(&tail[..to], expected);
}
#[test]
fn instructions_keep_short_words_and_name_held_cuts() {
    instructions(b"short", false, b"instructions: short");
    instructions(b"short", true, b"instructions: short (5 bytes held, cut; --json prints what is held)");
    instructions(b"first\nsecond", false, "instructions: first… (12 bytes; --json prints them whole)".as_bytes());
    instructions(
        b"first\nsecond",
        true,
        "instructions: first… (12 bytes held, cut; --json prints what is held)".as_bytes(),
    );
}
#[test]
fn instruction_previews_count_characters_and_keep_utf8_whole() {
    instructions(
        "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxé".as_bytes(),
        false,
        "instructions: xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxé".as_bytes(),
    );
    instructions("xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxéZ".as_bytes(), false,
        "instructions: xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxé… (82 bytes; --json prints them whole)".as_bytes());
}

#[test]
fn a_held_task_that_awaits_nothing_else_waits_on_its_hold() {
    let task = f::held_task(f::goal(f::TASK, c::WaitsOn::Nothing), c::HoldCategory::Effects);
    let answer = f::read_answer(f::TASK_CALL, f::task_result(task));
    assert_eq!(answer.status, 0);
    assert!(f::has(&answer, b"\nwaiting on: held\n"), "{answer:?}");
    assert!(!f::has(&answer, b"Nothing awaited"), "{answer:?}");
}

#[test]
fn a_task_no_account_serves_waits_on_an_account() {
    let mut task = task_without_account(c::WaitsOn::Nothing);
    task.chip.phase = c::Phase::Running;
    header(task.clone(), "task 41 · goal · Running · shop · priority 2".as_bytes());
    let answer = f::read_answer(f::TASK_CALL, f::task_result(task));
    assert_eq!(answer.status, 0);
    assert!(f::has(&answer, b"\nwaiting on: an account\n"), "{answer:?}");
    assert!(!f::has(&answer, b"Nothing awaited"), "{answer:?}");
}

fn task_without_account(wait: c::WaitsOn) -> c::Task {
    let mut task = f::goal(f::TASK, wait);
    task.chip.phase = c::Phase::Due;
    task.run_wait = Some(c::TaskRunWait::Account { account: None, source: None, why: c::TaskWaitWhy::Empty });
    task
}

#[test]
fn a_task_no_account_serves_says_so_in_its_header_and_json() {
    let task = task_without_account(c::WaitsOn::Nothing);
    let latest = jig_client::Latest::Jig(c::Delivery::Task(Box::new(task.clone())));
    assert_eq!(f::holds(crate::jig::subject::Condition::Phase(c::Phase::Due), &latest, None), Some(true));
    header(task.clone(), "task 41 · goal · Waiting for an account · shop · priority 2".as_bytes());
    let answer = f::read_answer(f::TASK_CALL, f::task_result(task.clone()));
    assert_eq!(answer.status, 0);
    assert!(f::has(&answer, b"\nwaiting on: an account\n"), "{answer:?}");
    assert!(!f::has(&answer, b"Due to run"), "{answer:?}");
    let answer = f::read_answer(f::TASK_JSON_CALL, f::task_result(task));
    assert_eq!(answer.status, 0);
    let json = crate::jig::json::document_depth(&answer.stdout, 32).expect("task JSON document");
    let wait = json.member(0, b"waits_on").expect("task wait member");
    assert_eq!(json.text(json.token(wait).expect("task wait token")), Some(b"account".as_slice()));
    let chip = json.member(0, b"chip").expect("task chip member");
    let phase = json.member(chip, b"phase").expect("chip phase member");
    assert_eq!(json.text(json.token(phase).expect("chip phase token")), Some(b"due".as_slice()));
    assert!(f::has(&answer, br#""run_wait":{"account":{"account":null,"source":null,"why":"empty"}}"#));
}

#[test]
fn a_held_task_no_account_serves_waits_on_its_hold() {
    let task = f::held_task(task_without_account(c::WaitsOn::Nothing), c::HoldCategory::Effects);
    header(task.clone(), "task 41 · goal · Held · shop · priority 2".as_bytes());
    let answer = f::read_answer(f::TASK_CALL, f::task_result(task.clone()));
    assert_eq!(answer.status, 0);
    assert!(f::has(&answer, b"\nwaiting on: held\n"), "{answer:?}");
    assert!(!f::has(&answer, b"waiting on: an account"), "{answer:?}");
    let answer = f::read_answer(f::TASK_JSON_CALL, f::task_result(task));
    assert_eq!(answer.status, 0);
    assert!(f::has(&answer, br#""waits_on":"nothing""#), "{answer:?}");
}

#[test]
fn a_task_no_account_serves_keeps_its_delegates_wait() {
    let task = task_without_account(c::WaitsOn::Delegates);
    header(task.clone(), "task 41 · goal · Due to run · shop · priority 2".as_bytes());
    let answer = f::read_answer(f::TASK_CALL, f::task_result(task.clone()));
    assert_eq!(answer.status, 0);
    assert!(f::has(&answer, b"\nwaiting on: Waiting for delegates\n"), "{answer:?}");
    let answer = f::read_answer(f::TASK_JSON_CALL, f::task_result(task));
    assert_eq!(answer.status, 0);
    assert!(f::has(&answer, br#""waits_on":"delegates""#), "{answer:?}");
}

#[test]
fn a_task_pinned_to_an_empty_account_keeps_its_phase_and_wait() {
    let mut task = task_without_account(c::WaitsOn::Nothing);
    task.run_wait = Some(c::TaskRunWait::Account { account: Some(43), source: None, why: c::TaskWaitWhy::Empty });
    header(task.clone(), "task 41 · goal · Due to run · shop · priority 2".as_bytes());
    let answer = f::read_answer(f::TASK_CALL, f::task_result(task.clone()));
    assert_eq!(answer.status, 0);
    assert!(f::has(&answer, b"\nwaiting on: Nothing awaited\n"), "{answer:?}");
    let answer = f::read_answer(f::TASK_JSON_CALL, f::task_result(task));
    assert_eq!(answer.status, 0);
    assert!(f::has(&answer, br#""waits_on":"nothing""#), "{answer:?}");
}

#[test]
fn a_task_that_awaits_something_else_keeps_its_word() {
    for (wait, expected) in [
        (c::WaitsOn::Delegates, b"\nwaiting on: Waiting for delegates\n".as_slice()),
        (c::WaitsOn::News, b"\nwaiting on: Waiting for news\n"),
        (f::waiting_on_me(), "\nwaiting on: you: question of task 42 · 1 waiting\n".as_bytes()),
        (
            c::WaitsOn::Dependencies { pending: List::with_capacity(0), count: 2 },
            b"\nwaiting on: Kept by its dependencies\n".as_slice(),
        ),
    ] {
        let mut task = f::goal(f::TASK, wait);
        task.run_wait = Some(c::TaskRunWait::Account { account: None, source: None, why: c::TaskWaitWhy::Empty });
        let answer = f::read_answer(f::TASK_CALL, f::task_result(task));
        assert_eq!(answer.status, 0);
        assert!(f::has(&answer, expected), "{answer:?}");
    }
}

#[test]
fn every_other_run_wait_keeps_nothing_awaited() {
    for (wait, expected) in [
        (c::TaskRunWait::Host, b"\nnext run: host\n".as_slice()),
        (c::TaskRunWait::Credential, b"\nnext run: credential\n"),
        (
            c::TaskRunWait::Account {
                account: Some(43),
                source: Some(17),
                why: c::TaskWaitWhy::Source(c::TaskSourceState::Limited { until: None }),
            },
            b"\nnext run: account 43 source 17: limited until unknown\n".as_slice(),
        ),
        (
            c::TaskRunWait::Account { account: None, source: Some(17), why: c::TaskWaitWhy::Empty },
            b"\nnext run: account unknown source 17: empty\n".as_slice(),
        ),
    ] {
        let mut task = f::goal(f::TASK, c::WaitsOn::Nothing);
        task.run_wait = Some(wait);
        let answer = f::read_answer(f::TASK_CALL, f::task_result(task));
        assert_eq!(answer.status, 0);
        assert!(f::has(&answer, b"\nwaiting on: Nothing awaited\n"), "{answer:?}");
        assert!(f::has(&answer, expected), "{answer:?}");
    }
}

#[test]
fn a_held_task_a_delegate_keeps_prints_its_delegates() {
    for (wait, expected) in [
        (c::WaitsOn::Delegates, b"\nwaiting on: Waiting for delegates\n".as_slice()),
        (f::waiting_on_me(), "\nwaiting on: you: question of task 42 · 1 waiting\n".as_bytes()),
    ] {
        let task = f::held_task(f::goal(f::TASK, wait), c::HoldCategory::Effects);
        let answer = f::read_answer(f::TASK_CALL, f::task_result(task));
        assert_eq!(answer.status, 0);
        assert!(f::has(&answer, expected), "{answer:?}");
    }
}

#[test]
fn a_task_with_no_hold_keeps_nothing_awaited() {
    let answer = f::read_answer(f::TASK_CALL, f::task_result(f::goal(f::TASK, c::WaitsOn::Nothing)));
    assert_eq!(answer.status, 0);
    assert!(f::has(&answer, b"\nwaiting on: Nothing awaited\n"), "{answer:?}");
}

#[test]
fn a_held_tasks_json_keeps_its_wait() {
    let task = f::goal(f::TASK, c::WaitsOn::Nothing);
    for task in [task.clone(), f::held_task(task, c::HoldCategory::Effects)] {
        let answer = f::read_answer(f::TASK_JSON_CALL, f::task_result(task));
        assert_eq!(answer.status, 0);
        let json = crate::jig::json::document_depth(&answer.stdout, 32).expect("task JSON document");
        let wait = json.member(0, b"waits_on").expect("task wait member");
        let wait = json.token(wait).expect("task wait token");
        assert_eq!(wait.kind, skein_json::Kind::String);
        assert_eq!(json.text(wait), Some(b"nothing".as_slice()));
    }
}

#[test]
fn a_held_tasks_text_names_its_reason_and_release_revision() {
    for (reason, words) in [
        (c::HoldCategory::Effects, b"Effects need a decision".as_slice()),
        (c::HoldCategory::Placed { hold: 7 }, b"Held by a placed hold 7".as_slice()),
        (
            c::HoldCategory::Exceeded(c::Exceeded { bound: c::Bound::Items, value: 4 }),
            b"configured allowance of 4".as_slice(),
        ),
    ] {
        let task = f::held_task(f::goal(f::TASK, c::WaitsOn::Nothing), reason);
        let answer = f::read_answer(f::TASK_CALL, f::task_result(task));
        assert_eq!(answer.status, 0);
        assert!(skein_lib::bytes::find(&answer.stdout, words).is_some());
        assert!(skein_lib::bytes::find(&answer.stdout, b"task release 41 --hold 9").is_some());
    }
}

#[test]
fn a_hold_for_failed_runs_says_where_to_look() {
    for class in [
        c::HoldFailure::Transient,
        c::HoldFailure::Permanent,
        c::HoldFailure::Run,
        c::HoldFailure::Agent,
        c::HoldFailure::Lost,
        c::HoldFailure::Invalid,
    ] {
        let task = f::held_task(f::goal(f::TASK, c::WaitsOn::Nothing), c::HoldCategory::Failures { class });
        let answer = f::read_answer(f::TASK_CALL, f::task_result(task));
        assert_eq!(answer.status, 0);
        assert!(
            f::has(
                &answer,
                b"\nway out: the engine's log names each failure (temper help hold), then task release 41 --hold 9; or cancel it: task cancel 41 REASON\n",
            ),
            "{class:?}: {answer:?}"
        );
    }
}

#[test]
fn a_held_tasks_text_keeps_the_effect_source_supplied_by_the_read() {
    let mut task = f::held_task(f::goal(f::TASK, c::WaitsOn::Nothing), c::HoldCategory::EffectFailed);
    let Some(hold) = task.hold.as_mut() else { panic!("owner hold") };
    hold.source = Some(part());
    let answer = f::read_answer(f::TASK_CALL, f::task_result(task));
    assert_eq!(answer.status, 0);
    assert!(skein_lib::bytes::find(&answer.stdout, b"source: ").is_some());
    assert!(skein_lib::bytes::find(&answer.stdout, b"temper/1/c2").is_some());
    assert!(
        skein_lib::bytes::find(&answer.stdout, b"review and resolve the effects, then task release 41 --hold 9")
            .is_some()
    );
}

#[test]
fn push_results_never_label_a_head_as_a_landed_merge() {
    for words in [b"branch temper/1/c2 at abcdef".as_slice(), MERGE] {
        let answer = delegate_answer(ended(
            delegate(),
            c::Ending::Done,
            Some(c::ResultValue::Change { kind: 2, part: part(), words: f::document_text(words) }),
        ));
        assert!(skein_lib::bytes::find(&answer.stdout, b"result: Pushed").is_some());
        assert!(skein_lib::bytes::find(&answer.stdout, b"Landed").is_none());
        assert!(skein_lib::bytes::find(&answer.stdout, b"merge commit").is_none());
        assert!(skein_lib::bytes::find(&answer.stdout, words).is_some());
    }
}

#[test]
fn an_items_hold_names_the_call_declaration_and_other_bounds_keep_their_way_out() {
    for bound in [c::Bound::Items, c::Bound::History] {
        let task = f::held_task(
            f::goal(f::TASK, c::WaitsOn::Nothing),
            c::HoldCategory::Exceeded(c::Exceeded { bound, value: 4 }),
        );
        let answer = f::read_answer(f::TASK_CALL, f::task_result(task));
        let expected = if bound == c::Bound::Items {
            b"way out: reduce calls per response or raise agent.json's calls_per_response, then task release 41 --hold 9".as_slice()
        } else {
            b"way out: reduce the request or raise its configured allowance, then task release 41 --hold 9"
        };
        assert!(skein_lib::bytes::find(&answer.stdout, expected).is_some());
    }
}

#[test]
fn core_cut_task_words_offer_reads_and_preserve_the_failure_suffix() {
    let words = FAILURE_BRIEF;
    let (engine, limits, row) = f::source_task(words);
    let summary = f::source_summary(test_access::core(&engine), &limits, &row);
    assert!(summary.spec.specification.words.cut);
    assert!(summary.instructions.as_ref().unwrap().cut);
    for argv in [&["task", "show", "1"][..], &["task", "show", "1", "--json"][..]] {
        let (answer, _) = f::source_show(words, &crate::limits::tools(), argv.len() == 4);
        assert_eq!(answer.status, 0);
        assert!(skein_lib::bytes::find(&answer.stdout, b"task text 1 --field specification --from 0").is_some());
        assert!(skein_lib::bytes::find(&answer.stdout, b"task text 1 --field instructions --from 0").is_some());
    }
    for (field, name) in [
        (jig_domain_core::reads::TaskTextField::Specification, "specification"),
        (jig_domain_core::reads::TaskTextField::Instructions, "instructions"),
    ] {
        let mut whole = skein_lib::Writer::new(words.len());
        for (offset, from) in [("0", 0), ("127", 127)] {
            let page = f::source_chunk(test_access::core(&engine), &limits, &row, field, from);
            let (mut root, call) = f::read_call(&["task", "text", "1", "--field", name, "--from", offset]);
            root.limits.tools.part = u32::try_from(page.text.bytes().len()).unwrap();
            root.serve(call, c::ReadResult::Value(c::ReadValue::TaskText(Box::new(page.clone()))));
            let answer = root.answer(call).unwrap();
            assert_eq!(answer.status, 0);
            assert!(skein_lib::bytes::is_utf8(&answer.stdout));
            assert!(skein_lib::bytes::find(&answer.stdout, page.text.bytes()).is_some());
            whole.put(page.text.bytes()).unwrap();
            if from == 0 {
                assert_eq!(page.next, Some(127));
                assert!(skein_lib::bytes::find(&answer.stdout, b"--from 127").is_some());
            } else {
                assert_eq!(page.next, None);
            }
        }
        assert_eq!(whole.finish().as_ref(), words);
    }
}

#[test]
fn core_task_text_json_keeps_utf8_suffix_and_terminal_offset() {
    let words = FAILURE_BRIEF;
    let (engine, limits, row) = f::source_task(words);
    let page = f::source_chunk(
        test_access::core(&engine),
        &limits,
        &row,
        jig_domain_core::reads::TaskTextField::Specification,
        127,
    );
    let answer = f::read_answer(
        &["task", "text", "1", "--field", "specification", "--from", "127", "--json"],
        c::ReadResult::Value(c::ReadValue::TaskText(Box::new(page))),
    );
    assert_eq!(answer.status, 0);
    assert!(skein_lib::bytes::find(&answer.stdout, "é CI failed: missing artifact".as_bytes()).is_some());
    assert!(skein_lib::bytes::find(&answer.stdout, b"\"next\":null").is_some());
    f::unique_keys(&answer.stdout).unwrap();
}

#[test]
fn task_activity_points_to_the_brief_outside_its_event_log() {
    let answer = f::read_answer(
        &["task", "activity", "1"],
        c::ReadResult::Value(c::ReadValue::Activity(Box::new(c::ActivityPage {
            rows: List::with_capacity(0),
            cut: false,
            before: None,
            after: None,
        }))),
    );
    assert_eq!(answer.status, 0);
    assert!(skein_lib::bytes::find(&answer.stdout, b"brief: task text 1 --field specification --from 0").is_some());
}

#[test]
fn task_text_render_cuts_at_its_own_window_and_never_repeats_an_offset() {
    let (engine, limits, row) = f::source_task("éZ CI failed".as_bytes());
    for (part, status, expected) in [(3, 0, b"--from 3".as_slice()), (1, 1, b"result limit".as_slice())] {
        let mut root = f::signed_in(f::PARTY);
        root.limits.tools.part = part;
        let call = root.submit(&["task", "text", "1"]);
        let page = f::source_chunk(
            test_access::core(&engine),
            &limits,
            &row,
            jig_domain_core::reads::TaskTextField::Specification,
            0,
        );
        root.serve(call, c::ReadResult::Value(c::ReadValue::TaskText(Box::new(page))));
        let answer = root.answer(call).unwrap();
        assert_eq!(answer.status, status);
        let printed = if status == 0 { &answer.stdout } else { &answer.stderr };
        assert!(skein_lib::bytes::find(printed, expected).is_some());
        assert!(skein_lib::bytes::is_utf8(&answer.stdout));
    }
}

#[test]
fn task_show_names_the_tier_execution_and_its_forge_link_without_json() {
    let words = b"Tier slow run 1\nRepository: org/repo\nJudged run: commit 8f059a9000000000000000000000000000000000000000000000000000000000, branch temper/tier/slow.1, forge run 4 http://forge/org/repo/actions/runs/4\n";
    let (printed, _) = f::source_show(words, &crate::limits::tools(), false);
    assert_eq!(printed.status, 0);
    assert!(skein_lib::bytes::find(&printed.stdout, words).is_some());
    assert!(skein_lib::bytes::find(&printed.stdout, b"asked: Tier slow run 1").is_some());
}

const CLEARING: &str = "Cleared by slow run 2.";
fn cleared_words() -> Box<[u8]> {
    Box::from(
        concat!(
            "1d0b14e4db018fed000000000000000300000000\n",
            "pull request #1 of work/hello on forge.example: ",
            "https://forge.example/work/a-repository-with-a-long-name-and-a-long-pull-request-address/pulls/1\n",
            "Landed: pull request #1 merged into main as 1d0b14e4db01.\n",
            "Cleared by slow run 2.\n",
        )
        .as_bytes(),
    )
}
fn cleared_read(words: c::DocumentText) -> c::ReadResult {
    ended(
        delegate(),
        c::Ending::Done,
        Some(c::ResultValue::Change {
            kind: 1,
            part: c::Part { connector: FORGE, kind: c::PartKind::Result, key: c::PartKey::Number(1) },
            words,
        }),
    )
}
#[test]
fn repair_task_json_keeps_the_spec_and_landed_evidence_and_the_ended_wait_keeps_the_verdict() {
    use serde_json::{Value, json};

    let spec = "Repair CI at 975835de1c97: / changes (pull_request)\n\
                This change's current spec and rulings: keep CSV export.";
    let landed = "1d0b14e4db018fed000000000000000300000000\n\
                  pull request #2 of playground/widget on forge.example: http://forge.example/playground/widget/pulls/2\n\
                  Landed: pull request #2 merged into main as 1d0b14e4db01.\n\
                  repairs: 1: CI failed: / changes (pull_request)\n\
                  successful repair task 41: added changes/2.md, then CI passed at 975835de1c97\n\
                  [192 bytes cut]\n";
    let change = |kind, words: &str| c::ResultValue::Change {
        kind,
        part: c::Part { connector: FORGE, kind: c::PartKind::Result, key: c::PartKey::Number(2) },
        words: f::document_text(words.as_bytes()),
    };
    let mut repair = f::goal(f::TASK, c::WaitsOn::Nothing);
    repair.requester = c::Requester::Task(DELEGATE);
    repair.spec.specification.words = f::document_text(spec.as_bytes());
    let cases = [
        (delegate(), change(1, landed), Some(1_u16), landed),
        (repair, change(2, "Added changes/2.md."), Some(2), "Added changes/2.md."),
        (
            f::goal(f::TASK, c::WaitsOn::Nothing),
            c::ResultValue::Verdict {
                verdict: 1,
                words: f::document_text(b"Approve."),
                fields: List::with_capacity(0),
                tasks: List::with_capacity(0),
                proposal: None,
            },
            None,
            "Approve.",
        ),
    ];
    for (task, result, kind, words) in cases {
        let waited = kind != Some(1);
        let read = ended(task, c::Ending::Done, Some(result));
        let printed = if waited {
            let (mut root, call) = f::waiting_call(f::WAIT_TASK, f::UNTIL_ENDED);
            root.end(call, &f::task_watch(), c::WatchEnd::SubjectEnded);
            root.serve(call, read);
            assert!(root.reads.is_empty(), "no repeated read after the terminal document");
            root.answer(call).expect("ended wait answered")
        } else {
            f::read_answer(&["task", "show", "2", "--json"], read)
        };
        assert_eq!(printed.status, 0);
        let value: Value = serde_json::from_slice(&printed.stdout).expect("task JSON");
        let document = if waited {
            assert_eq!(value["met"], true);
            &value["task"]
        } else {
            &value
        };
        assert_eq!(document["chip"]["phase"], "ended");
        let result = &document["result"]["value"];
        if let Some(kind) = kind {
            assert_eq!(result["change"]["kind"], kind);
            assert_eq!(result["change"]["part"]["key"]["number"].as_u64(), Some(2));
            assert_eq!(result["change"]["words"], json!({"bytes": words, "cut": false}));
            if kind == 2 {
                assert_eq!(document["requester"]["task"], DELEGATE);
                assert_eq!(document["spec"]["specification"]["words"], json!({"bytes": spec, "cut": false}));
            }
        } else {
            assert_eq!(result["verdict"]["words"], json!({"bytes": words, "cut": false}));
        }
    }
}

#[test]
fn task_show_keeps_clearing_words_beyond_byte_128_in_text_and_json() {
    let words = cleared_words();
    assert!(skein_lib::bytes::find(&words, CLEARING.as_bytes()).unwrap() > 128);
    for argv in [["task", "show", "2"].as_slice(), &["task", "show", "2", "--json"]] {
        let printed = f::read_answer(argv, cleared_read(f::document_text(&words)));
        assert_eq!(printed.status, 0);
        assert!(f::has(&printed, CLEARING.as_bytes()), "{printed:?}");
    }
}
#[test]
fn task_show_preserves_the_clearing_verdict_before_spending_its_budget_on_the_pull_address() {
    let (mut root, call) = f::read_call(&["task", "show", "2"]);
    root.limits.tools.text = 550;
    root.serve(call, cleared_read(f::document_text(&cleared_words())));
    let printed = root.answer(call).unwrap();
    assert_eq!(printed.status, 0);
    assert!(f::has(&printed, CLEARING.as_bytes()), "{printed:?}");
}

#[test]
fn task_show_keeps_the_ended_at_landing_line_whole_before_an_optional_pull_address() {
    const ENDED: &str = "Ended at landing; after landing judges it later.";
    for leading in [false, true] {
        let original = cleared_words();
        let at = skein_lib::bytes::find(&original, CLEARING.as_bytes()).unwrap();
        let original = original.get(..at).unwrap();
        let mut words = skein_lib::Writer::new(original.len().checked_add(ENDED.len() + 1).unwrap());
        if leading {
            let at = skein_lib::bytes::find(original, b"\n").unwrap().checked_add(1).unwrap();
            for part in [original.get(..at).unwrap(), ENDED.as_bytes(), b"\n", original.get(at..).unwrap()] {
                words.put(part).unwrap();
            }
        } else {
            for part in [original, ENDED.as_bytes(), b"\n"] {
                words.put(part).unwrap();
            }
        }
        let words = words.finish();
        let (mut root, call) = f::read_call(&["task", "show", "2"]);
        root.limits.tools.text = 550;
        root.serve(call, cleared_read(f::document_text(&words)));
        let printed = root.answer(call).unwrap();
        assert_eq!(printed.status, 0);
        assert!(f::has(&printed, ENDED.as_bytes()), "{printed:?}");
    }
}

#[test]
fn task_result_document_cut_and_ctl_json_budget_are_independent() {
    let words = cleared_words();
    let (engine, mut limits, mut row) = f::source_task(b"Make a change");
    row.phase = jig_domain_tasks::Phase::Ended(jig_domain_tasks::Ending::Done(jig_domain_tasks::TaskResult::Change {
        raised: Box::new([]),
        connector: FORGE,
        kind: 1,
        resource: 1,
        title: jig_domain_tasks::ChangeTitle::new(b"Change".as_slice().into()),
        words: words.clone(),
    }));
    for upstream_bound in [128, 4096] {
        limits.documents.text_bytes = upstream_bound;
        let result =
            jig_domain_core::documents::result_from_row(test_access::core(&engine), &limits, 1, &row, Wall::EPOCH)
                .unwrap();
        let jig_domain_core::documents::Ending::Done(jig_domain_core::documents::ResultValue::Change { words, .. }) =
            result.ending
        else {
            panic!("change result")
        };
        assert_eq!(words.cut, upstream_bound == 128);
        assert_eq!(words.bytes.len(), if upstream_bound == 128 { 128 } else { cleared_words().len() });
        let document = c::DocumentText { bytes: c::Text::new(words.bytes, 4096).unwrap(), cut: words.cut };
        for ctl_bound in [128, crate::limits::TEXT] {
            let (mut root, call) = f::read_call(&["task", "show", "1", "--json"]);
            root.limits.tools.text = ctl_bound;
            root.serve(call, cleared_read(document.clone()));
            let printed = root.answer(call).unwrap();
            assert_eq!(printed.status, 0);
            assert_eq!(f::has(&printed, CLEARING.as_bytes()), upstream_bound > 128 && ctl_bound > 128);
            assert_eq!(f::has(&printed, b"\"cut\":true"), upstream_bound == 128);
        }
    }
}

#[test]
fn landing_lines_find_the_pull_after_verification_and_keep_both_evidence_parts() {
    let length = landing_words(PULL).len().checked_add(CLEARING.len() + 1).unwrap();
    let mut words = skein_lib::Writer::new(length);
    for part in [MERGE, b"\n", CLEARING.as_bytes(), b"\n", PULL, b"\n", EVIDENCE] {
        words.put(part).unwrap();
    }
    let words = words.finish();
    for cut in [false, true] {
        assert_eq!(crate::forge::landing_lines(&words, cut), (Some(ADDRESS), EVIDENCE));
    }
    for argv in [["task", "show", "2"].as_slice(), &["task", "show", "2", "--json"]] {
        let printed = f::read_answer(argv, cleared_read(f::document_text(&words)));
        for part in [CLEARING.as_bytes(), ADDRESS, &EVIDENCE[..skein_lib::bytes::find(EVIDENCE, b"\n").unwrap()]] {
            assert!(f::has(&printed, part), "{printed:?}");
        }
    }
    let (mut root, call) = f::read_call(&["task", "show", "2"]);
    root.limits.tools.text = 550;
    root.serve(call, cleared_read(f::document_text(&words)));
    assert!(f::has(&root.answer(call).unwrap(), CLEARING.as_bytes()));
    let cut = c::DocumentText { bytes: c::Text::new(words[..128].into(), 128).unwrap(), cut: true };
    assert_eq!(crate::forge::landing_lines(&words[..128], true), (None, b"".as_slice()));
    let printed = f::read_answer(&["task", "show", "2"], cleared_read(cut));
    assert!(f::has(&printed, CLEARING.as_bytes()), "{printed:?}");
    assert!(!f::has(&printed, b"pull request: "), "{printed:?}");
}

const KEPT_REPORT: &[u8] = concat!(
    "Landed into g1: changes 2, 3, 4. ",
    "The report keeps the acceptance evidence and all the decisions made while finishing this goal. ",
    "é Distinctive suffix beyond the overview: every kept word is readable through ctl. ",
    "Follow the continuation to reach the final report sentence."
)
.as_bytes();

#[test]
fn ended_report_is_readable_beyond_task_show_preview() {
    let (engine, limits, mut row) = f::source_task(b"Finish the goal");
    row.phase = jig_domain_tasks::Phase::Ended(jig_domain_tasks::Ending::Done(jig_domain_tasks::TaskResult::Report {
        raised: Box::new([]),
        words: Box::from(KEPT_REPORT),
    }));
    row.ended_at = Some(Wall::EPOCH);
    let summary = f::source_summary(test_access::core(&engine), &limits, &row);
    let Some(c::TaskResult::Ending(ending)) = summary.result.clone() else { panic!("kept report ending") };
    let c::ChipEnding::Done(c::ResultValue::Report(preview)) = ending.as_ref() else { panic!("typed report") };
    assert_eq!(preview.bytes().len(), 128);
    assert!(preview.cut);
    for argv in [["task", "show", "1"].as_slice(), &["task", "show", "1", "--json"]] {
        let printed = f::read_answer(argv, ended(summary.clone(), c::Ending::Task(ending.clone()), None));
        assert_eq!(printed.status, 0);
        assert!(f::has(&printed, b"Landed into g1: changes 2, 3, 4"));
        assert!(!f::has(&printed, b"final report sentence"));
        assert!(f::has(&printed, b"task text 1 --field result --from 0"));
        if argv.len() == 4 {
            assert!(f::has(&printed, b"\"cut\":true"));
        }
    }
    assert_eq!(report_chunks(test_access::core(&engine), &limits, &row).as_ref(), KEPT_REPORT);
}

#[expect(clippy::disallowed_methods, reason = "test argv converts decimal bytes into command arguments")]
fn report_chunks(
    core: &jig_domain_core::Core,
    limits: &jig_domain_core::Limits,
    row: &jig_domain_tasks::TaskRecord,
) -> Box<[u8]> {
    let mut whole = skein_lib::Writer::new(KEPT_REPORT.len());
    let mut from = 0;
    for _ in 0..KEPT_REPORT.len() {
        let offset = skein_lib::Decimal::of(from);
        let offset = core::str::from_utf8(offset.as_bytes()).unwrap();
        let (mut root, call) = f::read_call(&["task", "text", "1", "--field", "result", "--from", offset]);
        let Some((_, c::Read::TaskText { task: 1, field: c::TaskTextField::Result, from: requested })) =
            root.reads.get(&call)
        else {
            panic!("result field starts a bounded read")
        };
        assert_eq!(*requested, from);
        let page = f::source_chunk(core, limits, row, jig_domain_core::reads::TaskTextField::Result, from);
        root.limits.tools.part = u32::try_from(page.text.bytes().len()).unwrap();
        root.serve(call, c::ReadResult::Value(c::ReadValue::TaskText(Box::new(page.clone()))));
        let printed = root.answer(call).unwrap();
        assert_eq!(printed.status, 0);
        let start =
            skein_lib::bytes::find(&printed.stdout, b"bytes:\n").unwrap().checked_add(b"bytes:\n".len()).unwrap();
        let end = start.checked_add(page.text.bytes().len()).unwrap();
        whole.put(&printed.stdout[start..end]).unwrap();
        match page.next {
            Some(next) => {
                assert!(next > from);
                let prefix = b"task text 1 --field result --from ";
                let offset = skein_lib::Decimal::of(next);
                let mut continuation =
                    skein_lib::Writer::new(prefix.len().checked_add(offset.as_bytes().len()).unwrap());
                continuation.put(prefix).unwrap();
                continuation.put(offset.as_bytes()).unwrap();
                assert!(f::has(&printed, &continuation.finish()));
                from = next;
            }
            None => {
                assert!(f::has(&printed, b"no more"));
                break;
            }
        }
    }
    whole.finish()
}

#[test]
fn activity_job_results_print_the_job_kind_and_empty_words_in_json() {
    let word = c::Word {
        number: 1,
        from: c::Requester::Task(DELEGATE),
        kind: c::MessageKind::Result(c::WordResult::Job),
        words: f::document_text(b"").bytes,
        at: Wall::EPOCH,
        hits: 1,
        eligible: true,
    };
    let mut rows = List::with_capacity(1);
    rows.push(c::DecodedActivityLine {
        source: Box::new(c::ActivityLine {
            task: DELEGATE,
            position: 1,
            at: Wall::EPOCH,
            line: c::Activity::Heard(word),
        }),
        decoded: None,
    })
    .unwrap();
    let result = c::ReadResult::Value(c::ReadValue::Activity(Box::new(c::ActivityPage {
        rows,
        cut: false,
        before: None,
        after: None,
    })));
    let printed = f::read_answer(&["task", "activity", "2", "--json"], result);
    assert_eq!(printed.status, 0, "{printed:?}");
    assert!(f::has(&printed, b"\"kind\":{\"result\":\"job\"}"), "{printed:?}");
    assert!(f::has(&printed, b"\"words\":\"\""), "{printed:?}");
}

#[test]
fn activity_verdicts_name_the_code_with_the_reason() {
    let word = c::Word {
        number: 1,
        from: c::Requester::Task(DELEGATE),
        kind: c::MessageKind::Result(c::WordResult::Verdict { code: 2, fields: List::with_capacity(0) }),
        words: f::document_text(b"bold").bytes,
        at: Wall::EPOCH,
        hits: 1,
        eligible: true,
    };
    for line in [c::Activity::Heard(word.clone()), c::Activity::Notified { recipient: c::Requester::Task(1), word }] {
        let mut rows = List::with_capacity(1);
        rows.push(c::DecodedActivityLine {
            source: Box::new(c::ActivityLine { task: DELEGATE, position: 1, at: Wall::EPOCH, line }),
            decoded: None,
        })
        .expect("one result line");
        let result = c::ReadResult::Value(c::ReadValue::Activity(Box::new(c::ActivityPage {
            rows,
            cut: false,
            before: None,
            after: None,
        })));
        let printed = f::read_answer(&["task", "activity", "2"], result);
        assert!(skein_lib::bytes::find(&printed.stdout, "1 · verdict 2 · bold\n".as_bytes()).is_some(), "{printed:?}");
    }
}

fn person_details(chosen_by: Option<u64>) -> Box<c::ResultDetails> {
    let person = f::person_document();
    Box::new(c::ResultDetails {
        contract: person.contract,
        requester: person.requester,
        executor: c::Executor::Person(person.address),
        chosen_by,
        delegates: List::with_capacity(0),
        followups: None,
        proposal: None,
        cut: false,
    })
}
fn ended_person(mut person: c::PersonTask, details: Option<Box<c::ResultDetails>>) -> c::ReadResult {
    person.task.phase = c::Phase::Ended;
    person.acts = List::with_capacity(0);
    let result = c::Result {
        raised: c::Text::empty(),
        task: person.task.clone(),
        ending: c::Ending::Done,
        value: None,
        at: None,
        details,
        acts: List::with_capacity(0),
    };
    c::ReadResult::Value(c::ReadValue::Ended(Box::new(c::Ended {
        key: c::ObjectKey::PersonTask(person.task.task),
        value: c::EndedValue::PersonTask { document: Box::new(person), result: Box::new(result) },
        at: None,
        by: None,
    })))
}
fn person_shown(argv: &[&str], page: c::ReadResult) -> Box<[u8]> {
    let c::ReadResult::Value(value) = &page else { panic!("person value") };
    let person = crate::jig::render::person_task(value).expect("person document");
    let mut task = f::goal(f::TASK, c::WaitsOn::Nothing);
    task.chip.phase = person.task.phase;
    task.person_revision = Some(person.revision);
    let (mut root, call) = f::read_call(argv);
    root.serve(call, f::task_result(task));
    root.serve(call, page);
    let printed = root.answer(call).expect("person task answered");
    assert_eq!(printed.status, 0, "{printed:?}");
    printed.stdout
}
#[test]
fn a_person_tasks_bounded_amend_prints_no_authority() {
    for beyond in
        [c::Beyond::Proposed { to: c::Recipient::Party(f::PARTY) }, c::Beyond::Refused(c::Refusal::NotOffered)]
    {
        let mut person = f::person_document();
        person.acts.clear();
        person
            .acts
            .push(c::Offered { act: c::ActKind::Amend, admission: f::bounded_offer(beyond), effect: None })
            .expect("amend offer");
        let shown = person_shown(f::TASK_CALL, c::ReadResult::Value(c::ReadValue::PersonTask(Box::new(person))));
        assert!(skein_lib::bytes::find(&shown, b"\n  task amend 41 --key KEY\n").is_some());
        assert!(skein_lib::bytes::find(&shown, b"authority {").is_none());
    }
}
#[test]
#[expect(clippy::disallowed_methods, reason = "printed-byte assertions decode the renderer's UTF-8")]
fn an_answered_person_task_names_who_answered() {
    for (party, expected) in [(f::PARTY, "answered by: you"), (f::RECIPIENT, "answered by: party 91")] {
        let mut person = f::person_document();
        person.taken_by = None;
        let page = ended_person(person, Some(person_details(Some(party))));
        let shown = person_shown(f::TASK_CALL, page);
        let shown = core::str::from_utf8(&shown).expect("task text");
        assert!(shown.contains(expected), "{shown}");
        assert!(!shown.contains("taken by:"), "{shown}");
    }
    let page = ended_person(f::person_document(), Some(person_details(Some(f::RECIPIENT))));
    let shown = person_shown(f::TASK_CALL, page);
    let shown = core::str::from_utf8(&shown).expect("task text");
    assert!(shown.contains("answered by: party 91"), "answerer precedes holder: {shown}");
    assert!(!shown.contains("taken by:"), "{shown}");
}
#[test]
#[expect(clippy::disallowed_methods, reason = "printed-byte assertions decode the renderer's UTF-8")]
fn a_closing_person_task_with_no_holder_says_nothing_of_who_took_it() {
    let mut person = f::person_document();
    person.task.phase = c::Phase::Closing;
    person.taken_by = None;
    let shown = person_shown(f::TASK_CALL, c::ReadResult::Value(c::ReadValue::PersonTask(Box::new(person))));
    let shown = core::str::from_utf8(&shown).expect("task text");
    assert!(!shown.contains("answered by:"), "{shown}");
    assert!(!shown.contains("taken by:"), "{shown}");
}
#[test]
#[expect(clippy::disallowed_methods, reason = "printed-byte assertions decode the renderer's UTF-8")]
fn a_person_task_nobody_answered_keeps_its_holder_line() {
    for (phase, holder, details) in [
        (c::Phase::Running, Some(f::PARTY), None),
        (c::Phase::Running, None, None),
        (c::Phase::Closing, Some(f::PARTY), None),
        (c::Phase::Ended, Some(f::PARTY), None),
        (c::Phase::Ended, None, None),
        (c::Phase::Ended, Some(f::PARTY), Some(person_details(None))),
        (c::Phase::Ended, None, Some(person_details(None))),
    ] {
        let mut person = f::person_document();
        person.task.phase = phase;
        person.taken_by = holder;
        let page = if phase == c::Phase::Ended {
            ended_person(person, details)
        } else {
            c::ReadResult::Value(c::ReadValue::PersonTask(Box::new(person)))
        };
        let shown = person_shown(f::TASK_CALL, page);
        let shown = core::str::from_utf8(&shown).expect("task text");
        let expected = if holder.is_some() { "taken by: you" } else { "taken by: none" };
        assert!(shown.contains(expected), "{shown}");
        assert!(!shown.contains("answered by:"), "{shown}");
    }
}
#[test]
#[expect(clippy::disallowed_methods, reason = "printed-byte assertions decode the renderer's UTF-8")]
fn an_answered_person_tasks_json_keeps_taken_by() {
    let mut person = f::person_document();
    person.taken_by = None;
    let page = ended_person(person, Some(person_details(Some(f::PARTY))));
    let shown = person_shown(f::TASK_JSON_CALL, page);
    let shown = core::str::from_utf8(&shown).expect("task JSON");
    assert!(shown.contains("\"taken_by\":null"), "{shown}");
    let json = crate::jig::json::document_depth(shown.as_bytes(), 32).expect("task JSON document");
    let person = json.member(0, b"person_task").expect("person task member");
    let holder = json.member(person, b"taken_by").expect("person holder member");
    assert_eq!(json.token(holder).expect("holder token").kind, skein_json::Kind::Null);
    assert!(!shown.contains("answered by:"), "{shown}");
}

#[test]
fn an_own_question_wait_prints_its_words_and_kind_named_json() {
    let task = f::goal(f::TASK, c::WaitsOn::Question { number: 7 });
    let text = f::read_answer(f::TASK_CALL, f::task_result(task.clone()));
    assert_eq!(text.status, 0);
    assert!(f::has(&text, b"\nwaiting on: Waiting for an answer to its question 7\n"), "{text:?}");
    let json = f::read_answer(f::TASK_JSON_CALL, f::task_result(task));
    assert_eq!(json.status, 0);
    assert!(f::has(&json, br#""waits_on":{"question":{"number":7}}"#), "missing question wait object");
}

#[test]
fn task_show_prints_the_same_mcp_source_reads_in_both_forms() {
    const CALLS: &[(&str, &str)] = &[
        ("result", r#"read {"tool":"task text","arguments":{"task":41,"field":"result","from":0}}"#),
        ("specification", r#"read {"tool":"task text","arguments":{"task":41,"field":"specification","from":0}}"#),
        ("instructions", r#"read {"tool":"task text","arguments":{"task":41,"field":"instructions","from":0}}"#),
    ];
    for json in [false, true] {
        let argv = if json { f::TASK_JSON_CALL } else { f::TASK_CALL };
        let (mut root, call) = f::read_call_with_style(argv, crate::root::CallStyle::Mcp);
        let mut task = f::waiting_goal();
        task.spec.specification.words.cut = true;
        let mut instructions = f::document_text(b"Keep the tests small.");
        instructions.cut = true;
        task.instructions = Some(instructions);
        let mut report = f::document_text(KEPT_REPORT);
        report.cut = true;
        root.serve(call, ended(task, c::Ending::Done, Some(c::ResultValue::Report(report))));
        if root.copy_requested(call).is_some() {
            root.serve_no_copy(call);
        }
        if !json {
            // Complete the asked words; the bounded overview still links all three stored sources.
            const TAIL: &[u8] = b" The rest of the specification.";
            let Some((_, c::Read::TaskText { task, field, from })) = root.reads.get(&call) else {
                panic!("cut specification needs its tail");
            };
            let text = f::document_text(TAIL).bytes;
            let total = from.checked_add(skein_lib::len_u64(TAIL.len())).expect("fixture length");
            root.serve(
                call,
                c::ReadResult::Value(c::ReadValue::TaskText(Box::new(c::TaskText {
                    task: *task,
                    field: *field,
                    from: *from,
                    total,
                    text,
                    next: None,
                }))),
            );
        }
        let answer = root.answer(call).expect("task show answered");
        if json {
            let record: serde_json::Value = serde_json::from_slice(&answer.stdout).expect("task record");
            for (field, read) in CALLS {
                assert_eq!(record["text_reads"][field], *read);
            }
        } else {
            for (field, read) in CALLS {
                let expected = skein_lib::bytes::concat(&[b"read ", field.as_bytes(), b": ", read.as_bytes()]);
                assert!(f::has(&answer, &expected), "missing {field}");
            }
        }
        super::mcp_calls::assert_printed_reads(&answer.stdout, CALLS.len());
    }
}
